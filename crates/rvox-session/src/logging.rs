//! File + stderr logging with rotation, panic hook and an in-memory tail.

use log::{Level, LevelFilter, Log, Metadata, Record};
use rvox_core::{Error, Result};
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Log file name.
pub const LOG_FILE: &str = "rvox.log";
/// Rotate when the log reaches this size.
pub const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
/// Number of rotated files kept (`rvox.log.1` .. `rvox.log.3`).
pub const KEEP_OLD: usize = 3;
const RING: usize = 1000;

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

/// `YYYY-MM-DD HH:MM:SS.mmm` (UTC) for milliseconds since the Unix epoch.
pub fn format_timestamp(unix_millis: i64) -> String {
    let days = unix_millis.div_euclid(86_400_000);
    let ms_of_day = unix_millis.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    let s = ms_of_day / 1000;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}.{:03}", s / 3600, (s / 60) % 60, s % 60, ms_of_day % 1000)
}

/// Format one log line (without newline): `2026-12-21 14:03:05.123 INFO  module: message`.
pub fn format_line(unix_millis: i64, level: Level, target: &str, msg: &str) -> String {
    format!("{} {:<5} {}: {}", format_timestamp(unix_millis), level, target, msg)
}

fn now_millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn rotated(path: &Path, n: usize) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(format!(".{n}"));
    PathBuf::from(s)
}

/// Rotating log file writer (also usable directly, e.g. in tests).
pub struct LogWriter {
    path: PathBuf,
    file: Option<File>,
    size: u64,
    max_bytes: u64,
    keep: usize,
}

impl LogWriter {
    /// Open (append) `path`, rotating at `max_bytes` and keeping `keep` old files.
    pub fn open(path: &Path, max_bytes: u64, keep: usize) -> Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path).map_err(|e| Error::io(path, e))?;
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        Ok(Self { path: path.to_path_buf(), file: Some(file), size, max_bytes, keep })
    }

    fn rotate(&mut self) {
        self.file = None; // close first (required on Windows)
        if self.keep == 0 {
            let _ = std::fs::remove_file(&self.path);
        } else {
            let _ = std::fs::remove_file(rotated(&self.path, self.keep));
            for n in (1..self.keep).rev() {
                let from = rotated(&self.path, n);
                if from.exists() {
                    let _ = std::fs::rename(&from, rotated(&self.path, n + 1));
                }
            }
            let _ = std::fs::rename(&self.path, rotated(&self.path, 1));
        }
        self.file = OpenOptions::new().create(true).append(true).open(&self.path).ok();
        self.size = 0;
    }

    /// Append a line (newline added), rotating first if it would exceed the limit.
    pub fn write_line(&mut self, line: &str, flush: bool) {
        let len = line.len() as u64 + 1;
        if self.size > 0 && self.size + len > self.max_bytes {
            self.rotate();
        }
        if let Some(f) = &mut self.file {
            if writeln!(f, "{line}").is_ok() {
                self.size += len;
            }
            if flush {
                let _ = f.flush();
            }
        }
    }

    fn flush(&mut self) {
        if let Some(f) = &mut self.file {
            let _ = f.flush();
        }
    }
}

type State = (LogWriter, VecDeque<String>);

struct Logger {
    path: PathBuf,
    level: LevelFilter,
    inner: Mutex<State>,
}

impl Logger {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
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
        let line = format_line(now_millis(), r.level(), r.target(), &r.args().to_string());
        let important = r.level() <= Level::Warn;
        {
            let mut g = self.lock();
            g.0.write_line(&line, important);
            if g.1.len() >= RING {
                g.1.pop_front();
            }
            g.1.push_back(line.clone());
        }
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    }
    fn flush(&self) {
        self.lock().0.flush();
    }
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

/// Default log directory: per-user local data dir, `rvox/logs`.
pub fn default_log_dir() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|b| b.data_local_dir().join("rvox").join("logs"))
}

/// Install the global logger (file `rvox.log` in `dir`, plus stderr).
/// A second call returns the existing log path without changing anything.
pub fn init_logging(dir: Option<&Path>, level: LevelFilter) -> Result<PathBuf> {
    if let Some(l) = LOGGER.get() {
        return Ok(l.path.clone());
    }
    let dir = match dir {
        Some(d) => d.to_path_buf(),
        None => default_log_dir().ok_or_else(|| Error::other("no per-user data directory for logs"))?,
    };
    let path = dir.join(LOG_FILE);
    let writer = LogWriter::open(&path, MAX_LOG_BYTES, KEEP_OLD)?;
    let logger = LOGGER.get_or_init(|| Logger {
        path: path.clone(),
        level,
        inner: Mutex::new((writer, VecDeque::with_capacity(RING))),
    });
    if logger.path != path {
        return Ok(logger.path.clone()); // lost a race with another thread
    }
    log::set_logger(logger).map_err(|e| Error::other(format!("a logger is already installed: {e}")))?;
    log::set_max_level(level);
    Ok(path)
}

/// Path of the active log file, if logging was initialised.
pub fn log_path() -> Option<PathBuf> {
    LOGGER.get().map(|l| l.path.clone())
}

/// The last `n` log lines (oldest first) from this process, for an in-app viewer.
pub fn recent_log_lines(n: usize) -> Vec<String> {
    match LOGGER.get() {
        Some(l) => {
            let g = l.lock();
            let skip = g.1.len().saturating_sub(n);
            g.1.iter().skip(skip).cloned().collect()
        }
        None => Vec::new(),
    }
}

static HOOKED: AtomicBool = AtomicBool::new(false);

/// Log panics (message, location, thread) and then run the previous hook.
/// Safe to call more than once.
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
        let t = std::thread::current();
        log::error!(target: "panic", "thread '{}' panicked at {loc}: {msg}", t.name().unwrap_or("<unnamed>"));
        log::logger().flush();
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
        let l = format_line(1_797_861_785_123, Level::Error, "m", "x");
        assert_eq!(l, "2026-12-21 14:03:05.123 ERROR m: x");
    }

    #[test]
    fn rotation_keeps_three() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(LOG_FILE);
        let mut w = LogWriter::open(&p, 100, 3).unwrap();
        for i in 0..40 {
            w.write_line(&format!("line number {i:04} padding padding"), false);
        }
        drop(w);
        assert!(p.exists());
        for n in 1..=3 {
            assert!(rotated(&p, n).exists(), "missing .{n}");
        }
        assert!(!rotated(&p, 4).exists());
        assert!(std::fs::metadata(&p).unwrap().len() <= 100);
        assert!(std::fs::read_to_string(&p).unwrap().contains("0039"));
        let mut w = LogWriter::open(&p, 100, 3).unwrap();
        w.write_line("again", true);
        assert!(std::fs::read_to_string(&p).unwrap().contains("again"));
    }

    #[test]
    fn global_logger_and_hook() {
        let d = tempfile::tempdir().unwrap();
        let Ok(p) = init_logging(Some(d.path()), LevelFilter::Debug) else { return };
        let again = init_logging(Some(Path::new("elsewhere")), LevelFilter::Info).unwrap();
        assert_eq!(p, again);
        install_panic_hook();
        install_panic_hook();
        log::info!("hello from test");
        let _ = std::thread::Builder::new().name("boom".into()).spawn(|| panic!("kaboom")).unwrap().join();
        let lines = recent_log_lines(10);
        assert!(lines.iter().any(|l| l.contains("hello from test") && l.contains(" INFO ")));
        assert!(lines.iter().any(|l| l.contains("kaboom") && l.contains("'boom'")));
        assert!(std::fs::read_to_string(&p).unwrap().contains("kaboom"));
        assert_eq!(log_path(), Some(p));
    }
}
