//! The logger of the program: it writes the run log ([`crate::runlog`]) and stderr, keeps the
//! last lines for the Log window, and records panics.

use crate::os;
use crate::runlog::{self, RunFile};
use log::{Level, LevelFilter, Log, Metadata, Record};
use rvox_core::{Error, Result};
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const RING: usize = 1000;
/// Lines that are written although they repeat the line before.
const SHOWN_REPEATS: u64 = 2;
/// The log target of a step of the user. Its lines are stored on the disk at once.
pub const STEP: &str = "step";
/// The log target of the start and the end of a background job.
pub const JOB: &str = "job";

/// Convert days since 1970-01-01 to (year, month 1-12, day 1-31).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `YYYY-MM-DD HH:MM:SS.mmm` for milliseconds since the Unix epoch.
pub fn format_timestamp(unix_millis: i64) -> String {
    let days = unix_millis.div_euclid(86_400_000);
    let ms_of_day = unix_millis.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    let s = ms_of_day / 1000;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}.{:03}", s / 3600, (s / 60) % 60, s % 60, ms_of_day % 1000)
}

/// Format one log line (without newline): `2026-12-21 14:03:05.123 INFO  module: message`.
/// The lines of the targets [`STEP`] and [`JOB`] carry that word instead of the level.
pub fn format_line(unix_millis: i64, level: Level, target: &str, msg: &str) -> String {
    let at = format_timestamp(unix_millis);
    // One event, one line.
    let msg = msg.replace('\r', "").replace('\n', " | ");
    match target {
        STEP => format!("{at} STEP  {msg}"),
        JOB => format!("{at} JOB   {msg}"),
        _ => format!("{at} {level:<5} {target}: {msg}"),
    }
}

fn offset() -> i64 {
    static OFFSET: OnceLock<i64> = OnceLock::new();
    *OFFSET.get_or_init(os::local_offset_millis)
}

/// Words of local time for a time of the system.
pub fn local_stamp(t: SystemTime) -> String {
    let ms = t.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    format_timestamp(ms + offset())
}

fn now_millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) + offset()
}

#[derive(Default)]
struct State {
    ring: VecDeque<String>,
    /// The last message and how often it came again.
    last: (String, u64),
    full: bool,
}

/// The first error lines of this run, for [`error_lines`].
static ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());
const KEPT_ERRORS: usize = 20;

/// The messages of the error lines that were logged since the program started (the first 20).
/// A tour fails when there is one that it did not expect.
pub fn error_lines() -> Vec<String> {
    ERRORS.lock().map(|e| e.clone()).unwrap_or_default()
}

struct Logger {
    file: RunFile,
    level: LevelFilter,
    state: Mutex<State>,
}

impl Logger {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn put(&self, state: &mut State, line: String, keep: bool) {
        self.file.line(&line, keep);
        if state.ring.len() >= RING {
            state.ring.pop_front();
        }
        state.ring.push_back(line);
    }

    fn repeats(&self, state: &mut State) {
        let n = std::mem::take(&mut state.last.1).saturating_sub(SHOWN_REPEATS);
        if n > 0 {
            let line = format_line(now_millis(), Level::Info, "log", &format!("the line before came {n} more times"));
            self.put(state, line, false);
        }
    }
}

impl Log for Logger {
    fn enabled(&self, m: &Metadata) -> bool {
        m.level() <= self.level
    }
    fn log(&self, r: &Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let msg = r.args().to_string();
        if r.level() == Level::Error
            && let Ok(mut errors) = ERRORS.lock()
            && errors.len() < KEPT_ERRORS
        {
            errors.push(msg.clone());
        }
        let kept = matches!(r.target(), STEP | JOB) || r.level() <= Level::Warn;
        let line = format_line(now_millis(), r.level(), r.target(), &msg);
        {
            let mut s = self.lock();
            // A message that comes in every frame is written three times and then counted.
            if r.target() != STEP && s.last.0 == msg {
                s.last.1 += 1;
                if s.last.1 > SHOWN_REPEATS {
                    if (s.last.1 - SHOWN_REPEATS).is_multiple_of(1000) {
                        self.repeats(&mut s);
                    }
                    return;
                }
            } else {
                self.repeats(&mut s);
                s.last.0 = msg;
            }
            if !kept && self.file.size() > runlog::MAX_RUN_BYTES {
                if !s.full {
                    s.full = true;
                    let note = format_line(now_millis(), Level::Warn, "log", "this log is large: from here only steps, jobs, warnings and errors");
                    self.put(&mut s, note, true);
                }
                return;
            }
            self.put(&mut s, line.clone(), kept);
        }
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    }
    fn flush(&self) {
        self.file.sync();
    }
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

/// Default log directory: per-user local data dir, `rvox/logs`; [`runlog::ENV_DIR`] instead
/// when it is set.
pub fn default_log_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os(runlog::ENV_DIR).filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    directories::BaseDirs::new().map(|b| b.data_local_dir().join("rvox").join("logs"))
}

/// Start the run log in `dir` and install the global logger. Takes over the single log of older
/// versions and deletes old runs. A second call returns the path without changing anything.
pub fn init_logging(dir: Option<&Path>, level: LevelFilter) -> Result<PathBuf> {
    if let Some(l) = LOGGER.get() {
        return Ok(l.file.path().to_path_buf());
    }
    let dir = match dir {
        Some(d) => d.to_path_buf(),
        None => default_log_dir().ok_or_else(|| Error::other("no per-user data directory for logs"))?,
    };
    let now = SystemTime::now();
    let name = runlog::file_name(&local_stamp(now), &std::process::id().to_string());
    let file = RunFile::create(&dir, &name).map_err(|e| Error::io(&dir, e))?;
    let path = file.path().to_path_buf();
    let logger = LOGGER.get_or_init(|| Logger { file, level, state: Mutex::new(State::default()) });
    if logger.file.path() != path {
        return Ok(logger.file.path().to_path_buf()); // lost a race with another thread
    }
    log::set_logger(logger).map_err(|e| Error::other(format!("a logger is already installed: {e}")))?;
    log::set_max_level(level);
    os::install_exception_handler(logger.file.file());
    runlog::adopt_old_log(&dir, local_stamp);
    for gone in runlog::retain(&dir, Some(&path), now, runlog::MAX_AGE, runlog::MAX_TOTAL_BYTES) {
        log::info!("old run log deleted: {}", gone.display());
    }
    Ok(path)
}

/// The first lines of a run log: what runs, on what, and with which command line.
pub fn log_header(version: &str, build: &str, mode: &str, args: &[String], settings: Option<&Path>) {
    let m = os::machine();
    let memory = m.memory_bytes.map_or("unknown".to_string(), |b| format!("{:.1} GB", b as f64 / 1_073_741_824.0));
    let off = offset() / 60_000;
    log::info!(target: "run", "RVox {version}, build {build}, process {}", std::process::id());
    log::info!(target: "run", "{mode}");
    log::info!(target: "run", "system: {}, memory {memory}, {} processor threads", m.os, std::thread::available_parallelism().map_or(0, |n| n.get()));
    log::info!(target: "run", "times are local: UTC{}{:02}:{:02}", if off < 0 { '-' } else { '+' }, off.abs() / 60, off.abs() % 60);
    log::info!(target: "run", "command line: {}", args.join(" "));
    log::info!(target: "run", "settings: {}", settings.map_or("-".to_string(), |p| p.display().to_string()));
}

/// The last line of a run. `Err`: the program ends with an error.
pub fn end_log(result: std::result::Result<(), &str>) {
    let Some(l) = LOGGER.get() else { return };
    match result {
        Ok(()) => log::info!(target: "run", "{}", runlog::END_MARK),
        Err(e) => log::error!(target: "run", "RVox ended with an error: {e}"),
    }
    l.file.sync();
    runlog::release(l.file.path());
}

/// Path of the active log file, if logging was initialised.
pub fn log_path() -> Option<PathBuf> {
    LOGGER.get().map(|l| l.file.path().to_path_buf())
}

/// The last `n` log lines (oldest first) from this process, for an in-app viewer.
pub fn recent_log_lines(n: usize) -> Vec<String> {
    match LOGGER.get() {
        Some(l) => {
            let s = l.lock();
            let skip = s.ring.len().saturating_sub(n);
            s.ring.iter().skip(skip).cloned().collect()
        }
        None => Vec::new(),
    }
}

/// One background job: a line at its start and one at its end, with the time it took.
pub struct Job {
    name: String,
    start: Instant,
    done: bool,
}

impl Job {
    /// `name`: what runs, with its sizes or paths.
    pub fn start(name: impl Into<String>) -> Job {
        let name = name.into();
        log::info!(target: JOB, "start: {name}");
        Job { name, start: Instant::now(), done: false }
    }

    fn end(&mut self, how: &str, level: Level) {
        self.done = true;
        log::log!(target: JOB, level, "{how}: {} ({:.3} s)", self.name, self.start.elapsed().as_secs_f64());
    }

    pub fn ok(mut self, result: impl std::fmt::Display) {
        let how = format!("done, {result}");
        self.end(&how, Level::Info);
    }

    /// A job that was cancelled did not fail: its line is no error.
    pub fn failed(mut self, error: impl std::fmt::Display) {
        if error.to_string() == rvox_core::Error::Cancelled.to_string() {
            self.end("cancelled", Level::Info);
            return;
        }
        let how = format!("failed, {error}");
        self.end(&how, Level::Error);
    }

    /// [`Self::ok`] with "ok", or [`Self::failed`].
    pub fn result<T, E: std::fmt::Display>(self, r: &std::result::Result<T, E>) {
        match r {
            Ok(_) => self.ok("ok"),
            Err(e) => self.failed(e),
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if !self.done {
            let how = if std::thread::panicking() { "stopped by a crash" } else { "ended" };
            self.end(how, Level::Info);
        }
    }
}

static HOOKED: AtomicBool = AtomicBool::new(false);

/// Record panics (message, location, thread, call stack) and then run the previous hook. It
/// works on every thread. Safe to call more than once.
pub fn install_panic_hook() {
    if HOOKED.swap(true, Ordering::SeqCst) {
        return;
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let msg = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "<non-string panic payload>".into());
        let loc = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_else(|| "?".into());
        let thread = std::thread::current();
        let head = format!("thread '{}' panicked at {loc}: {msg}", thread.name().unwrap_or("<unnamed>"));
        if let Some(l) = LOGGER.get() {
            // Straight to the file: a panic inside the logger would hold its lock.
            l.file.line(&format_line(now_millis(), Level::Error, "panic", &head), false);
            l.file.line(&format!("call stack addresses: {}", os::stack_addresses().join(" ")), true);
            l.file.line(&format!("call stack:\n{}", std::backtrace::Backtrace::force_capture()), false);
            l.file.sync();
            if let Ok(mut s) = l.state.try_lock() {
                s.ring.push_back(format_line(now_millis(), Level::Error, "panic", &head));
            }
        } else {
            log::error!(target: "panic", "{head}");
        }
        prev(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(format_timestamp(0), "1970-01-01 00:00:00.000");
        assert_eq!(format_timestamp(951_782_400_000), "2000-02-29 00:00:00.000"); // leap, div by 400
        assert_eq!(format_timestamp(951_868_800_000), "2000-03-01 00:00:00.000");
        assert_eq!(format_timestamp(4_107_542_400_000), "2100-03-01 00:00:00.000"); // 2100 not leap
        assert_eq!(format_timestamp(1_709_164_800_000 + 86_399_999), "2024-02-29 23:59:59.999");
        assert_eq!(format_timestamp(-1), "1969-12-31 23:59:59.999");
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(format_timestamp(1_797_861_785_123), "2026-12-21 14:03:05.123");
    }

    #[test]
    fn line_format() {
        let l = format_line(1_797_861_785_123, Level::Info, "rvox_loader", "hello");
        assert_eq!(l, "2026-12-21 14:03:05.123 INFO  rvox_loader: hello");
        let l = format_line(1_797_861_785_123, Level::Error, "m", "x\r\ny");
        assert_eq!(l, "2026-12-21 14:03:05.123 ERROR m: x | y");
        let l = format_line(1_797_861_785_123, Level::Info, STEP, "tab Slices");
        assert_eq!(l, "2026-12-21 14:03:05.123 STEP  tab Slices");
    }

    #[test]
    fn global_logger_panic_hook_and_end_mark() {
        let d = tempfile::tempdir().unwrap();
        let Ok(p) = init_logging(Some(d.path()), LevelFilter::Debug) else { return };
        let again = init_logging(Some(Path::new("elsewhere")), LevelFilter::Info).unwrap();
        assert_eq!(p, again);
        install_panic_hook();
        install_panic_hook();
        log::info!("hello from test");
        // The other tests of this crate log into the same logger, and a line of one of them
        // between two of these starts the count again: try until none came between.
        let counted = (0..50).any(|attempt| {
            let message = format!("again and again {attempt}.");
            for _ in 0..5 {
                log::info!("{message}");
            }
            log::info!("after {attempt}");
            let text = std::fs::read_to_string(&p).unwrap();
            text.matches(&message).count() == 3
        });
        Job::start("sum").ok("3");
        drop(Job::start("left"));
        let _ = std::thread::Builder::new().name("boom".into()).spawn(|| panic!("kaboom")).unwrap().join();
        let lines = recent_log_lines(1000);
        assert!(lines.iter().any(|l| l.contains("hello from test") && l.contains(" INFO ")));
        assert!(lines.iter().any(|l| l.contains("kaboom") && l.contains("'boom'")));
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("thread 'boom' panicked at") && text.contains("logging.rs") && text.contains("kaboom"), "{text}");
        assert!(text.contains("call stack addresses:") && text.contains("call stack:\n"), "{text}");
        assert!(!cfg!(windows) || text.contains(".exe+0x"), "{text}");
        assert!(counted && text.contains("came 2 more times"), "{text}");
        assert!(text.contains("JOB   done, 3: sum") && text.contains("JOB   ended: left"), "{text}");
        assert!(!runlog::ended_normally(&p) && runlog::is_running(&p));
        end_log(Ok(()));
        assert!(runlog::ended_normally(&p));
        assert_eq!(log_path(), Some(p));
    }
}
