//! The end of a tour when the window cannot end it.
//!
//! The tour engine works in the frames of the window. When no frame comes (nothing asks for one, the
//! window is not drawn, a call of the graphics driver does not return) it can neither notice a
//! time-out nor close the window. This thread does not need frames. It ends the PROCESS, with an
//! error code:
//!
//! * [`Limits::after_failure`] or [`Limits::after_success`] after the tour ended, when the program is
//!   still there;
//! * after [`Limits::total`] (`--tour-timeout`);
//! * when the window gave no sign of life for [`Limits::silence`].

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Start value of `--tour-timeout` in seconds. The longest tours, which record the tutorials, take
/// several minutes.
pub const DEFAULT_TIMEOUT: u64 = 3600;
/// Exit code of a program that the watchdog ended.
const EXIT_CODE: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Longest time of the whole tour; zero = no limit.
    pub total: Duration,
    /// Time that the program has to close its window and to end after a tour that failed.
    pub after_failure: Duration,
    /// The same after a tour that passed: work in the background may have to end.
    pub after_success: Duration,
    /// Longest time between two frames.
    pub silence: Duration,
}

impl Limits {
    pub fn new(total_seconds: u64) -> Self {
        Self {
            total: Duration::from_secs(total_seconds),
            after_failure: Duration::from_secs(15),
            after_success: Duration::from_secs(60),
            silence: Duration::from_secs(300),
        }
    }
}

struct State {
    started: Instant,
    /// The last frame, and the line of the script that it worked on.
    frame: Instant,
    at: String,
    /// When the tour ended, and why it failed.
    ended: Option<(Instant, Option<String>)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with(change: impl FnOnce(&mut State)) {
    if let Some(s) = STATE.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        change(s);
    }
}

/// The window works on a frame. `at`: the line of the script.
pub fn beat(at: impl FnOnce() -> String) {
    with(|s| {
        s.frame = Instant::now();
        s.at = at();
    });
}

/// The tour ended. `error`: why it failed.
pub fn ended(error: Option<&str>) {
    with(|s| {
        s.ended.get_or_insert_with(|| (Instant::now(), error.map(str::to_string)));
    });
}

/// Why the process must be ended now, when it must.
fn verdict(s: &State, limits: &Limits, now: Instant) -> Option<String> {
    let since = |t: Instant| now.saturating_duration_since(t);
    if let Some((at, error)) = &s.ended {
        return match error {
            Some(e) if since(*at) >= limits.after_failure => Some(format!("{e} (the window did not close, so the program was stopped)")),
            None if since(*at) >= limits.after_success => {
                Some(format!("the tour ran to its end, but the program did not end within {} s", limits.after_success.as_secs()))
            }
            _ => None,
        };
    }
    if since(s.frame) >= limits.silence {
        return Some(format!("tour failed at {}: the window did not work on a frame for {} s", s.at, limits.silence.as_secs()));
    }
    if !limits.total.is_zero() && since(s.started) >= limits.total {
        return Some(format!("tour failed at {}: it took longer than {} s (--tour-timeout)", s.at, limits.total.as_secs()));
    }
    None
}

/// Watch the tour of this process from now on.
pub fn start(limits: Limits) {
    let now = Instant::now();
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(State { started: now, frame: now, at: "the start".into(), ended: None });
    let watch = move || {
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let why = STATE.lock().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(|s| verdict(s, &limits, Instant::now()));
            let Some(why) = why else { continue };
            // The thread that hangs may hold a lock of the log: do not wait long for the last lines.
            let (done, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                rvox_session::end_log(Err(&why));
                eprintln!("[tour] {why}");
                let _ = done.send(());
            });
            let _ = wait.recv_timeout(Duration::from_secs(5));
            rvox_session::end_process(EXIT_CODE);
        }
    };
    if let Err(e) = std::thread::Builder::new().name("rvox-tour-watchdog".into()).spawn(watch) {
        log::warn!("the watchdog of the tour could not start: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tour_that_does_not_end_is_ended() {
        let limits = Limits::new(100);
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut s = State { started: t0, frame: t0, at: "line 7".into(), ended: None };
        assert_eq!(verdict(&s, &limits, at(99)), None);
        assert!(verdict(&s, &limits, at(100)).unwrap().contains("line 7: it took longer than 100 s"));
        // No limit for the whole tour, but still one for a window that does nothing.
        let free = Limits::new(0);
        assert_eq!(verdict(&s, &free, at(299)), None);
        assert!(verdict(&s, &free, at(300)).unwrap().contains("did not work on a frame"));
        s.frame = at(5000);
        assert_eq!(verdict(&s, &free, at(5200)), None);
        // It failed: a short time to close. The first reason stays.
        s.ended = Some((at(10), Some("tour failed at line 7: no".into())));
        assert_eq!(verdict(&s, &limits, at(24)), None);
        assert!(verdict(&s, &limits, at(25)).unwrap().starts_with("tour failed at line 7: no"));
        // It passed: a longer one, also past the limit of the whole tour.
        s.ended = Some((at(90), None));
        assert_eq!(verdict(&s, &limits, at(149)), None);
        assert!(verdict(&s, &limits, at(150)).unwrap().contains("did not end"));
    }

    /// The child of the test below: a program whose window thread hangs after its tour failed.
    #[test]
    fn hanging_program() {
        if std::env::var_os("RVOX_TEST_HANG").is_none() {
            return;
        }
        start(Limits { after_failure: Duration::from_millis(300), ..Limits::new(0) });
        ended(Some("tour failed: on purpose"));
        std::thread::sleep(Duration::from_secs(120));
    }

    #[test]
    fn the_process_ends_with_an_error_without_any_frame() {
        let started = Instant::now();
        let test = "app::tour::watchdog::tests::hanging_program";
        let out = std::process::Command::new(std::env::current_exe().unwrap()).args([test, "--exact", "--nocapture"]).env("RVOX_TEST_HANG", "1").output().unwrap();
        assert_eq!(out.status.code(), Some(EXIT_CODE));
        assert!(String::from_utf8_lossy(&out.stderr).contains("tour failed: on purpose"));
        assert!(started.elapsed() < Duration::from_secs(30), "{:?}", started.elapsed());
    }
}
