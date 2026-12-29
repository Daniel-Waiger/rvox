//! The run log: one file for each run of the program.
//!
//! * [`RunFile`] is the file of the running program. Each line goes to the operating system in
//!   one call, so that it is in the file when the program is killed. A thread asks the disk to
//!   store step, job and error lines at once (`sync_data`), so that they also survive a crash of
//!   the computer as far as the operating system allows.
//! * A second file `<name>.lock` is locked as long as the program runs. So another program knows
//!   that the run is alive: it is not "crashed" and its file is not deleted.
//! * [`retain`] deletes old runs, [`adopt_old_log`] takes over the single log of older versions,
//!   [`failed_run`] finds a run that did not end normally.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

/// Start of the file name of a run log.
pub const PREFIX: &str = "rvox-run_";
/// The last line of a run that ended normally holds these words.
pub const END_MARK: &str = "RVox ended normally";
/// The header line of a run with a window. Only such a run is reported as not ended normally.
pub const WINDOW_MARK: &str = "mode: window";
/// The folder of the run logs, when set: instead of the folder of the user. For tests and tours.
pub const ENV_DIR: &str = "RVOX_LOG_DIR";
/// Logs older than this are deleted at start.
pub const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
/// All logs together stay below this; the oldest go first.
pub const MAX_TOTAL_BYTES: u64 = 200 * 1024 * 1024;
/// One run stops writing plain information above this size (steps, warnings and errors go on).
pub const MAX_RUN_BYTES: u64 = 50 * 1024 * 1024;

/// The file of the running program.
pub struct RunFile {
    path: PathBuf,
    file: Arc<File>,
    /// Held for the life of the program: it says that the run is alive.
    _lock: Option<File>,
    wanted: Arc<AtomicBool>,
    syncer: Option<std::thread::Thread>,
    size: AtomicU64,
}

/// `rvox-run_2026-01-31_14-03-05_1234.log`; `stamp` is `2026-01-31 14:03:05.000`.
pub fn file_name(stamp: &str, who: &str) -> String {
    let date: String = stamp.chars().take(19).map(|c| if c == ' ' { '_' } else if c == ':' { '-' } else { c }).collect();
    format!("{PREFIX}{date}_{who}.log")
}

fn lock_path(log: &Path) -> PathBuf {
    log.with_extension("lock")
}

fn seen_path(log: &Path) -> PathBuf {
    log.with_extension("seen")
}

impl RunFile {
    /// Make `dir/name` and hold its lock.
    pub fn create(dir: &Path, name: &str) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(name);
        // The lock first: a log without a held lock counts as a run that is over.
        let lock = OpenOptions::new().create(true).truncate(false).write(true).open(lock_path(&path))?;
        let lock = lock.try_lock().is_ok().then_some(lock);
        let file = Arc::new(OpenOptions::new().create(true).append(true).open(&path)?);
        let wanted = Arc::new(AtomicBool::new(false));
        let (f, w) = (file.clone(), wanted.clone());
        let syncer = std::thread::Builder::new()
            .name("rvox-log-sync".into())
            .spawn(move || {
                loop {
                    std::thread::park();
                    while w.swap(false, Ordering::SeqCst) {
                        let _ = f.sync_data();
                    }
                }
            })
            .ok()
            .map(|h| h.thread().clone());
        let size = AtomicU64::new(file.metadata().map(|m| m.len()).unwrap_or(0));
        Ok(Self { path, file, _lock: lock, wanted, syncer, size })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn file(&self) -> &File {
        &self.file
    }

    pub fn size(&self) -> u64 {
        self.size.load(Ordering::Relaxed)
    }

    /// Write one line (the newline is added) in one call. `keep`: ask the disk to store it at once.
    pub fn line(&self, text: &str, keep: bool) {
        let mut bytes = Vec::with_capacity(text.len() + 2);
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(b'\n');
        if (&*self.file).write_all(&bytes).is_ok() {
            self.size.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        }
        if keep {
            self.wanted.store(true, Ordering::SeqCst);
            match &self.syncer {
                Some(t) => t.unpark(),
                None => self.sync(),
            }
        }
    }

    /// Wait until the disk has all lines (for errors and the end of the program).
    pub fn sync(&self) {
        let _ = self.file.sync_data();
    }
}

/// True when another handle (of this or another program) holds the lock of this log.
pub fn is_running(log: &Path) -> bool {
    let Ok(f) = OpenOptions::new().write(true).open(lock_path(log)) else { return false };
    match f.try_lock() {
        Ok(()) => {
            let _ = f.unlock();
            false
        }
        Err(_) => true,
    }
}

/// One run log in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub path: PathBuf,
    pub modified: SystemTime,
    pub bytes: u64,
}

/// The run logs of a folder, the oldest first (the names start with date and time).
pub fn runs(dir: &Path) -> Vec<Run> {
    let mut out: Vec<Run> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if !name.starts_with(PREFIX) || !name.ends_with(".log") {
                return None;
            }
            let m = e.metadata().ok()?;
            Some(Run { path: e.path(), modified: m.modified().unwrap_or(SystemTime::UNIX_EPOCH), bytes: m.len() })
        })
        .collect();
    out.sort_by(|a, b| a.path.file_name().cmp(&b.path.file_name()));
    out
}

fn remove_run(log: &Path) -> bool {
    let ok = std::fs::remove_file(log).is_ok();
    if ok {
        let _ = std::fs::remove_file(lock_path(log));
        let _ = std::fs::remove_file(seen_path(log));
    }
    ok
}

/// Delete runs that are older than `max_age`; then, while the folder holds more than
/// `max_bytes`, the oldest ones. A run that is alive and `current` stay. Returns the deleted files.
pub fn retain(dir: &Path, current: Option<&Path>, now: SystemTime, max_age: Duration, max_bytes: u64) -> Vec<PathBuf> {
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    let mut total = 0;
    for run in runs(dir) {
        let protected = current == Some(run.path.as_path()) || is_running(&run.path);
        let old = now.duration_since(run.modified).is_ok_and(|age| age > max_age);
        if old && !protected && remove_run(&run.path) {
            removed.push(run.path);
        } else {
            total += run.bytes;
            kept.push((run, protected));
        }
    }
    for (run, protected) in kept {
        if total <= max_bytes {
            break;
        }
        if !protected && remove_run(&run.path) {
            total -= run.bytes;
            removed.push(run.path);
        }
    }
    removed
}

/// Give the single log of older versions (`rvox.log`, `rvox.log.1` to `.3`) a name of the
/// scheme, with the date of its last line, so that it ages out. `stamp` turns a time of the
/// system into the words of a file name.
pub fn adopt_old_log(dir: &Path, stamp: impl Fn(SystemTime) -> String) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for (old, who) in [("rvox.log", "old"), ("rvox.log.1", "old1"), ("rvox.log.2", "old2"), ("rvox.log.3", "old3")] {
        let from = dir.join(old);
        let Ok(modified) = std::fs::metadata(&from).and_then(|m| m.modified()) else { continue };
        let to = dir.join(file_name(&stamp(modified), who));
        if !to.exists() && std::fs::rename(&from, &to).is_ok() {
            out.push(to);
        }
    }
    out
}

fn read_part(log: &Path, from_end: bool, bytes: u64) -> Option<String> {
    let mut f = File::open(log).ok()?;
    if from_end {
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(bytes))).ok()?;
    }
    let mut buf = Vec::new();
    f.take(bytes).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// The last line of the file says that the run ended normally.
pub fn ended_normally(log: &Path) -> bool {
    read_part(log, true, 4096)
        .and_then(|t| t.lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.contains(END_MARK)))
        .unwrap_or(false)
}

fn had_window(log: &Path) -> bool {
    read_part(log, false, 4096).is_some_and(|t| t.contains(WINDOW_MARK))
}

/// The newest run with a window before this one that is over: its log, when it did not end
/// normally and no program has told the user yet.
pub fn failed_run(dir: &Path, current: Option<&Path>) -> Option<PathBuf> {
    let last = runs(dir)
        .into_iter()
        .rev()
        .find(|r| current != Some(r.path.as_path()) && !is_running(&r.path) && had_window(&r.path))?;
    (!ended_normally(&last.path) && !seen_path(&last.path).exists()).then_some(last.path)
}

/// Do not report this run again.
pub fn mark_seen(log: &Path) {
    let _ = std::fs::write(seen_path(log), b"");
}

/// The run is over in an orderly way: remove its lock file.
pub fn release(log: &Path) {
    // Windows deletes a file that is open with shared access; the lock goes with the program.
    let _ = std::fs::remove_file(lock_path(log));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(dir: &Path, name: &str, text: &str, age_days: u64) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        let t = SystemTime::now() - Duration::from_secs(age_days * 86_400);
        File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        p
    }

    #[test]
    fn names() {
        assert_eq!(file_name("2026-01-31 14:03:05.123", "77"), "rvox-run_2026-01-31_14-03-05_77.log");
    }

    #[test]
    fn old_runs_go_and_the_running_one_stays() {
        let d = tempfile::tempdir().unwrap();
        let old = put(d.path(), "rvox-run_2026-01-01_00-00-00_1.log", "a", 8);
        let young = put(d.path(), "rvox-run_2026-01-05_00-00-00_2.log", "b", 6);
        let other = put(d.path(), "notes.txt", "keep", 100);
        let alive = RunFile::create(d.path(), "rvox-run_2025-01-01_00-00-00_3.log").unwrap();
        alive.line("still here", false);
        File::options().write(true).open(alive.path()).unwrap().set_modified(SystemTime::now() - Duration::from_secs(30 * 86_400)).unwrap();
        assert!(is_running(alive.path()));
        let gone = retain(d.path(), None, SystemTime::now(), MAX_AGE, MAX_TOTAL_BYTES);
        assert_eq!(gone, std::slice::from_ref(&old));
        assert!(!old.exists() && young.exists() && other.exists() && alive.path().exists());
    }

    #[test]
    fn the_size_limit_takes_the_oldest_first() {
        let d = tempfile::tempdir().unwrap();
        let mut all = Vec::new();
        for i in 1..=5 {
            all.push(put(d.path(), &format!("rvox-run_2026-01-0{i}_00-00-00_{i}.log"), &"x".repeat(100), 1));
        }
        let gone = retain(d.path(), Some(&all[0]), SystemTime::now(), MAX_AGE, 320);
        assert_eq!(gone, [all[1].clone(), all[2].clone()], "the current run stays although it is the oldest");
    }

    #[test]
    fn the_old_single_log_gets_a_name_of_the_scheme_and_ages_out() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "rvox.log", "new", 1);
        put(d.path(), "rvox.log.1", "old", 20);
        let made = adopt_old_log(d.path(), |_| "2026-01-02 03:04:05.000".into());
        assert_eq!(made.len(), 2);
        assert!(!d.path().join("rvox.log").exists() && made.iter().all(|p| p.exists()));
        assert_eq!(retain(d.path(), None, SystemTime::now(), MAX_AGE, MAX_TOTAL_BYTES).len(), 1);
        assert_eq!(runs(d.path()).len(), 1);
    }

    #[test]
    fn the_end_of_a_run_is_told_from_its_last_line() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        assert_eq!(failed_run(dir, None), None);
        let good = put(dir, "rvox-run_2026-01-01_00-00-00_1.log", &format!("{WINDOW_MARK}\nstep\nx {END_MARK}\n"), 0);
        assert!(ended_normally(&good));
        assert_eq!(failed_run(dir, None), None);
        let bad = put(dir, "rvox-run_2026-01-02_00-00-00_2.log", &format!("{WINDOW_MARK}\n{END_MARK}\nthen a crash\n"), 0);
        assert!(!ended_normally(&bad));
        assert_eq!(failed_run(dir, None), Some(bad.clone()));
        // A command without a window does not hide it.
        put(dir, "rvox-run_2026-01-03_00-00-00_3.log", "mode: command\n", 0);
        assert_eq!(failed_run(dir, None), Some(bad.clone()));
        // A run that is alive is not crashed, and hides nothing.
        let alive = RunFile::create(dir, "rvox-run_2026-01-04_00-00-00_4.log").unwrap();
        alive.line(WINDOW_MARK, false);
        assert_eq!(failed_run(dir, None), Some(bad.clone()));
        mark_seen(&bad);
        assert_eq!(failed_run(dir, None), None, "told once");
    }
}
