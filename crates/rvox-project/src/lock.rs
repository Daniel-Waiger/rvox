//! The advisory lock file of a project folder.

use crate::files::{atomic_write, unique_token};
use crate::store::ProjectStore;
use crate::time::{rfc3339_from_unix, unix_now};
use rvox_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

const LOCK_FILE: &str = "lock";
/// Start of the name of the marker file of a holder; its token follows.
const ALIVE_PREFIX: &str = "lock.alive-";
const NO_HOST: &str = "unknown host";

/// Who has a project open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockInfo {
    pub owner: String,
    pub host: String,
    pub pid: u32,
    /// Time the lock was taken, RFC 3339 UTC.
    pub since: String,
}

/// Content of the lock file.
#[derive(Serialize, Deserialize)]
struct LockFile {
    #[serde(flatten)]
    info: LockInfo,
    /// Tells the store that wrote the file apart from every other one.
    token: String,
    /// Time of taking or of the last refresh, seconds since 1970.
    refreshed_unix: u64,
}

fn host_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .chain(std::fs::read_to_string("/etc/hostname").ok())
        .map(|s| s.trim().to_string())
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| NO_HOST.to_string())
}

fn read_lock(path: &Path) -> Option<LockFile> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn to_json(lock: &LockFile) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(lock).map_err(|e| Error::other(e.to_string()))
}

/// The marker file of the holder with this token. The holder keeps it open with a lock of
/// the operating system, which ends when its program ends, also when it crashes.
fn alive_path(folder: &Path, token: &str) -> PathBuf {
    folder.join(format!("{ALIVE_PREFIX}{token}"))
}

/// Make and hold the marker of a new holder. `None` when the place cannot hold such a lock
/// (then only the age of the lock says if the holder is gone).
fn hold_marker(path: &Path) -> Option<std::fs::File> {
    let file = std::fs::File::options().read(true).write(true).create(true).truncate(false).open(path).ok()?;
    match file.try_lock() {
        Ok(()) => Some(file),
        Err(e) => {
            log::warn!("{}: no lock of the operating system: {e}", path.display());
            drop(file);
            let _ = std::fs::remove_file(path);
            None
        }
    }
}

/// True when the program that held this marker does not run any more: the marker is there
/// and nobody holds it. False when it is held, and when this cannot be said.
fn holder_is_gone(marker: &Path) -> bool {
    let Ok(file) = std::fs::File::options().read(true).write(true).open(marker) else { return false };
    file.try_lock().is_ok()
}

/// The thread that says at fixed times that the holder is still there. Dropping it stops the
/// thread and waits for it, so that no write can come after the release of the lock.
#[derive(Debug)]
pub(crate) struct Heartbeat {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Heartbeat {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Restart the age of the lock at `path` when it is still the one with `token`.
fn touch_lock(path: &Path, token: &str) -> Result<()> {
    let ours = match read_lock(path) {
        Some(lock) if lock.token == token => lock,
        _ => return Err(Error::other("this program does not hold the project lock")),
    };
    atomic_write(path, &to_json(&LockFile { refreshed_unix: unix_now(), ..ours })?)
}

/// Is a lock of this age (seconds) old enough to take over?
///
/// Formula: `age >= stale_hours * 3600` (one hour has 3600 seconds). Example:
/// `stale_hours = 12` means 43200 seconds. A limit that is not a number never matches.
fn is_stale(age_seconds: u64, stale_hours: f64) -> bool {
    age_seconds as f64 >= stale_hours * 3600.0
}

impl ProjectStore {
    /// Who holds the lock of a project folder, if anyone (`None` also for an unreadable
    /// lock file).
    pub fn lock_info(folder: &Path) -> Option<LockInfo> {
        read_lock(&folder.join(LOCK_FILE)).map(|l| l.info)
    }

    /// Take the lock for this store. Error with a text that names the holder when another
    /// lock exists and is younger than `stale_hours`; an older one is taken over. The age
    /// counts from the last [`save`](Self::save) or [`refresh_lock`](Self::refresh_lock)
    /// of the holder, so a long session that saves stays protected. Calling it again
    /// refreshes the own lock.
    ///
    /// The lock is **advisory**: a small file that well-behaved programs look at. It does
    /// not protect against:
    /// * a program or person that does not call `lock`, or that edits or deletes files;
    /// * a holder that was idle longer than `stale_hours` (its next save then fails);
    /// * two computers that take over the same old lock in the same instant;
    /// * network shares or sync tools that show a new file late;
    /// * computers whose clocks differ by hours.
    ///
    /// A program that crashed leaves its lock. On the computer of the holder (the same host
    /// name) it is taken over at once: the holder keeps a marker file `lock.alive-...` open
    /// with a lock of the operating system, which ends with the program. From another
    /// computer, or without the marker, it is taken over after `stale_hours`, or the user
    /// deletes the file `lock`. [`start_heartbeat`](Self::start_heartbeat) keeps a lock young
    /// while its program runs.
    pub fn lock(&mut self, owner: &str, stale_hours: f64) -> Result<()> {
        if self.read_only {
            return Err(Error::other("the project is open read-only: it takes no lock"));
        }
        let path = self.folder.join(LOCK_FILE);
        if let Some(token) = &self.lock_token {
            if read_lock(&path).is_some_and(|l| &l.token == token) {
                return self.refresh_lock();
            }
            self.lock_token = None;
        }
        let token = unique_token();
        let now = unix_now();
        let lock = LockFile {
            info: LockInfo {
                owner: owner.to_string(),
                host: host_name(),
                pid: std::process::id(),
                since: rfc3339_from_unix(now),
            },
            token: token.clone(),
            refreshed_unix: now,
        };
        let json = to_json(&lock)?;
        // The marker comes first, so that a lock is never seen without it.
        let marker = alive_path(&self.folder, &token);
        let alive = hold_marker(&marker);
        let give_up = |alive: Option<std::fs::File>| {
            drop(alive);
            let _ = std::fs::remove_file(&marker);
        };
        // Second round after an old lock was removed.
        for _ in 0..2 {
            match std::fs::File::create_new(&path) {
                Ok(mut file) => {
                    if let Err(e) = file.write_all(&json).and_then(|()| file.sync_all()) {
                        drop(file);
                        let _ = std::fs::remove_file(&path);
                        give_up(alive);
                        return Err(Error::io(&path, e));
                    }
                    self.lock_token = Some(token);
                    self.alive = alive;
                    return Ok(());
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    if let Err(e) = self.remove_stale_lock(&path, stale_hours) {
                        give_up(alive);
                        return Err(e);
                    }
                }
                Err(e) => {
                    give_up(alive);
                    return Err(Error::io(&path, e));
                }
            }
        }
        give_up(alive);
        Err(Error::other("the lock changed while it was taken; try again"))
    }

    /// Remove an existing lock when it is old enough, else say who holds it.
    fn remove_stale_lock(&mut self, path: &Path, stale_hours: f64) -> Result<()> {
        let seen = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(Error::io(path, e)),
        };
        let holder = serde_json::from_slice::<LockFile>(&seen).ok();
        let refreshed = match &holder {
            Some(l) => l.refreshed_unix,
            // Unreadable (perhaps being written right now): use the time of the file.
            None => std::fs::metadata(path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or_else(unix_now, |d| d.as_secs()),
        };
        let who = match &holder {
            Some(LockFile { info: i, .. }) => {
                format!("open by {} on {} (process {}) since {}", i.owner, i.host, i.pid, i.since)
            }
            None => "locked (the lock file cannot be read)".to_string(),
        };
        // A holder on this computer whose program has ended.
        let marker = holder.as_ref().map(|l| alive_path(&self.folder, &l.token));
        let gone = holder.as_ref().is_some_and(|l| l.info.host != NO_HOST && l.info.host == host_name())
            && marker.as_deref().is_some_and(holder_is_gone);
        if !gone && !is_stale(unix_now().saturating_sub(refreshed), stale_hours) {
            return Err(Error::other(format!(
                "the project is {who}. If that program is no longer running, delete the file {}",
                path.display()
            )));
        }
        // Remove only the lock that was judged old.
        if std::fs::read(path).is_ok_and(|now| now == seen) {
            std::fs::remove_file(path).map_err(|e| Error::io(path, e))?;
            // Gone holders leave their marker; one that runs keeps it (then this fails).
            if let Some(marker) = &marker
                && holder_is_gone(marker)
            {
                let _ = std::fs::remove_file(marker);
            }
            let kind = if gone { "a lock of a program that has ended" } else { "an old lock" };
            self.warn(format!("took over {kind}: the project was {who}"));
        }
        Ok(())
    }

    /// Error when this store took the lock and another one holds it now.
    pub(crate) fn check_lock_kept(&self) -> Result<()> {
        if let Some(token) = &self.lock_token
            && let Some(other) = read_lock(&self.folder.join(LOCK_FILE))
            && &other.token != token
        {
            return Err(Error::other(format!(
                "the lock was taken over by {} on {}; open the project again",
                other.info.owner, other.info.host
            )));
        }
        Ok(())
    }

    /// Say that the holder is still there (restarts the `stale_hours` clock of others).
    /// Error when this store does not hold the lock.
    pub fn refresh_lock(&mut self) -> Result<()> {
        let Some(token) = &self.lock_token else {
            return Err(Error::other("this program does not hold the project lock"));
        };
        touch_lock(&self.folder.join(LOCK_FILE), token)
    }

    /// Refresh the lock in a thread every `every`, until [`unlock`](Self::unlock) or drop, so
    /// that a program that is open but idle keeps its lock. Does nothing without the lock.
    pub fn start_heartbeat(&mut self, every: Duration) {
        let Some(token) = self.lock_token.clone() else { return };
        let path = self.folder.join(LOCK_FILE);
        let (stop, stopped) = channel::<()>();
        let thread = std::thread::Builder::new().name("rvox-project-lock".into()).spawn(move || {
            while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(every) {
                if let Err(e) = touch_lock(&path, &token) {
                    log::warn!("cannot refresh the project lock: {e}");
                }
            }
        });
        match thread {
            Ok(t) => self.heartbeat = Some(Heartbeat { stop: Some(stop), thread: Some(t) }),
            Err(e) => log::warn!("cannot keep the project lock young: {e}"),
        }
    }

    pub(crate) fn refresh_lock_time(&mut self) {
        if self.lock_token.is_some()
            && let Err(e) = self.refresh_lock()
        {
            log::warn!("cannot refresh the project lock: {e}");
        }
    }

    /// Release the lock. Does nothing when this store does not hold it; a lock that another
    /// store took over is left alone. Also done on drop.
    pub fn unlock(&mut self) -> Result<()> {
        // First the thread: it must not write the lock again after it was removed.
        self.heartbeat = None;
        let Some(token) = &self.lock_token else {
            return Ok(());
        };
        let path = self.folder.join(LOCK_FILE);
        let marker = alive_path(&self.folder, token);
        if read_lock(&path).is_some_and(|l| &l.token == token) {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(Error::io(&path, e)),
                _ => {}
            }
        }
        self.lock_token = None;
        self.alive = None;
        let _ = std::fs::remove_file(marker);
        Ok(())
    }
}

impl Drop for ProjectStore {
    fn drop(&mut self) {
        if let Err(e) = self.unlock() {
            log::warn!("cannot release the project lock: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::project_with;

    /// Make the lock file look as if it was not refreshed for `hours`.
    fn age_lock(folder: &Path, hours: u64) {
        let path = folder.join(LOCK_FILE);
        let mut lock = read_lock(&path).unwrap();
        lock.refreshed_unix -= hours * 3600;
        std::fs::write(path, to_json(&lock).unwrap()).unwrap();
    }

    #[test]
    fn second_lock_fails_and_unlock_frees() {
        let (_d, mut a) = project_with(&[]);
        let mut b = ProjectStore::open(a.folder()).unwrap();
        assert!(ProjectStore::lock_info(a.folder()).is_none());
        assert!(a.refresh_lock().is_err());
        a.lock("first", 12.0).unwrap();
        a.lock("first", 12.0).unwrap(); // again: fine
        let info = ProjectStore::lock_info(a.folder()).unwrap();
        assert_eq!((info.owner.as_str(), info.pid), ("first", std::process::id()));
        assert!(!info.host.is_empty() && info.since.ends_with('Z'));
        let e = b.lock("second", 12.0).unwrap_err().to_string();
        assert!(e.contains("first") && e.contains(&info.since), "{e}");
        assert!(b.lock("second", f64::NAN).is_err());
        b.unlock().unwrap(); // not the holder: leaves the lock
        assert!(a.folder().join(LOCK_FILE).exists());
        a.unlock().unwrap();
        a.unlock().unwrap();
        assert!(!a.folder().join(LOCK_FILE).exists());
        b.lock("second", 12.0).unwrap();
        let folder = b.folder().to_path_buf();
        drop(b);
        assert!(!folder.join(LOCK_FILE).exists());
    }

    #[test]
    fn stale_lock_is_taken_over() {
        let (_d, mut a) = project_with(&[]);
        let mut b = ProjectStore::open(a.folder()).unwrap();
        a.lock("first", 12.0).unwrap();
        age_lock(a.folder(), 11);
        assert!(b.lock("second", 12.0).is_err());
        // saving restarts the clock
        a.save().unwrap();
        assert!(read_lock(&a.folder().join(LOCK_FILE)).unwrap().refreshed_unix + 60 > unix_now());
        age_lock(a.folder(), 13);
        b.lock("second", 12.0).unwrap();
        assert!(b.warnings().iter().any(|w| w.contains("first")));
        assert_eq!(ProjectStore::lock_info(a.folder()).unwrap().owner, "second");
        // the old holder can no longer save, and does not remove the new lock
        assert!(a.save().unwrap_err().to_string().contains("second"));
        assert!(a.refresh_lock().is_err());
        assert!(a.lock("first", 12.0).is_err());
        a.unlock().unwrap();
        drop(a);
        assert_eq!(ProjectStore::lock_info(b.folder()).unwrap().owner, "second");
        b.save().unwrap();
    }

    /// Names of the marker files in a folder.
    fn markers(folder: &Path) -> Vec<String> {
        std::fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(ALIVE_PREFIX))
            .collect()
    }

    /// What a program that crashed leaves: its lock and its marker, which nobody holds.
    fn crash(mut store: ProjectStore) {
        store.alive = None;
        store.lock_token = None;
    }

    #[test]
    fn lock_of_an_ended_program_on_this_computer_is_taken_at_once() {
        let (_d, mut a) = project_with(&[]);
        let folder = a.folder().to_path_buf();
        a.lock("first", 12.0).unwrap();
        assert_eq!(markers(&folder).len(), 1);
        let mut b = ProjectStore::open(&folder).unwrap();
        // while the holder runs, its young lock is kept; the failed try leaves no marker
        assert!(b.lock("second", 12.0).is_err());
        assert_eq!(markers(&folder).len(), 1);
        crash(a);
        assert_eq!(ProjectStore::lock_info(&folder).unwrap().owner, "first");
        b.lock("second", 12.0).unwrap();
        assert!(b.warnings().iter().any(|w| w.contains("has ended") && w.contains("first")), "{:?}", b.warnings());
        assert_eq!(ProjectStore::lock_info(&folder).unwrap().owner, "second");
        assert_eq!(markers(&folder).len(), 1);
        b.unlock().unwrap();
        assert!(markers(&folder).is_empty() && !folder.join(LOCK_FILE).exists());
    }

    #[test]
    fn lock_of_another_computer_waits_for_its_age() {
        let (_d, mut a) = project_with(&[]);
        let folder = a.folder().to_path_buf();
        a.lock("first", 12.0).unwrap();
        crash(a);
        let path = folder.join(LOCK_FILE);
        let mut lock = read_lock(&path).unwrap();
        lock.info.host = "another computer".into();
        std::fs::write(&path, to_json(&lock).unwrap()).unwrap();
        let mut b = ProjectStore::open(&folder).unwrap();
        let e = b.lock("second", 1.0).unwrap_err().to_string();
        assert!(e.contains("another computer"), "{e}");
        age_lock(&folder, 2);
        b.lock("second", 1.0).unwrap();
    }

    #[test]
    fn heartbeat_keeps_the_lock_young_and_stops_with_the_release() {
        let (_d, mut a) = project_with(&[]);
        let folder = a.folder().to_path_buf();
        a.start_heartbeat(Duration::from_millis(5)); // without the lock: nothing
        a.lock("first", 12.0).unwrap();
        age_lock(&folder, 5);
        a.start_heartbeat(Duration::from_millis(5));
        let young = || read_lock(&folder.join(LOCK_FILE)).is_some_and(|l| l.refreshed_unix + 60 > unix_now());
        for _ in 0..1000 {
            if young() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(young());
        a.unlock().unwrap();
        std::thread::sleep(Duration::from_millis(30));
        assert!(!folder.join(LOCK_FILE).exists());
    }

    #[test]
    fn a_read_only_store_writes_nothing() {
        let (_d, mut a) = project_with(&["x"]);
        a.save().unwrap();
        let c = a.add_classifier(&crate::testutil::classifier("c")).unwrap();
        a.save().unwrap();
        a.lock("first", 12.0).unwrap();
        std::fs::remove_dir(a.folder().join("labels")).unwrap();
        let before = std::fs::read(a.folder().join("project.json")).unwrap();

        let mut r = ProjectStore::open_read_only(a.folder()).unwrap();
        assert!(r.is_read_only() && !a.is_read_only());
        assert!(!r.folder().join("labels").exists(), "a missing folder is not made");
        assert!(r.lock("second", 0.0).is_err());
        r.project_mut().name = "changed".into();
        let refused = [
            r.save().err(),
            r.add_classifier(&crate::testutil::classifier("c")).err(),
            r.begin_result("x", &c, "").err(),
            r.begin_pick_result("x", "").err(),
            r.set_review("x", rvox_core::ReviewStatus::Reviewed).err(),
        ];
        for e in refused {
            let e = e.expect("refused").to_string();
            assert!(e.contains("read-only"), "{e}");
        }
        drop(r);
        assert_eq!(std::fs::read(a.folder().join("project.json")).unwrap(), before);
        assert!(!a.folder().join("results").join("x").exists());
        assert_eq!(ProjectStore::lock_info(a.folder()).unwrap().owner, "first");
    }

    #[test]
    fn a_store_that_lost_its_lock_adds_nothing() {
        let (_d, mut a) = project_with(&["x"]);
        a.lock("first", 12.0).unwrap();
        age_lock(a.folder(), 13);
        let mut b = ProjectStore::open(a.folder()).unwrap();
        b.lock("second", 12.0).unwrap();
        assert!(a.add_classifier(&crate::testutil::classifier("c")).unwrap_err().to_string().contains("second"));
        assert!(a.begin_pick_result("x", "").is_err());
    }

    #[test]
    fn unreadable_lock() {
        let (_d, mut a) = project_with(&[]);
        std::fs::write(a.folder().join(LOCK_FILE), "").unwrap();
        assert!(ProjectStore::lock_info(a.folder()).is_none());
        assert!(a.lock("x", 1.0).unwrap_err().to_string().contains("cannot be read"));
        a.lock("x", 0.0).unwrap();
        assert_eq!(ProjectStore::lock_info(a.folder()).unwrap().owner, "x");
    }

    #[test]
    fn drop_after_the_folder_is_gone_does_not_panic() {
        let (d, mut a) = project_with(&[]);
        a.lock("x", 1.0).unwrap();
        std::fs::remove_dir_all(d.path().join("p.rvoxproj")).unwrap();
        drop(a);
    }

    #[test]
    fn stale_rule() {
        assert!(is_stale(43_200, 12.0) && !is_stale(43_199, 12.0));
        assert!(is_stale(0, 0.0));
        assert!(!is_stale(u64::MAX, f64::NAN) && !is_stale(u64::MAX, f64::INFINITY));
    }
}
