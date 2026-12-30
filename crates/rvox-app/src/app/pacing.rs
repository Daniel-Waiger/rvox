//! How the window shows its pictures: with the refresh of the screen, or without waiting for it.
//!
//! With `Fifo` (vertical sync) each picture of the window waits for the screen, and every wait of
//! the program for the card waits with it. With `Mailbox` or `Immediate` it does not. Then nothing
//! holds the number of pictures any more, so [`Pacing::begin`] does: it sleeps BEFORE a picture is
//! made. At that moment no work of the window is on the card, so no other wait gets longer.
//!
//! On battery, and after an error of the card, the window waits for the screen whatever the
//! setting says.

use crate::system::{Link, Pace, fast_mode};
use rvox_system::{Power, System};
use std::time::{Duration, Instant};

/// Pictures per second when the refresh rate of the screen is not known.
const USUAL_RATE: u32 = 60;
/// How often the power supply is asked for.
const LOOK: Duration = Duration::from_secs(10);

pub(super) struct Pacing {
    /// The way of the window at the start.
    usual: Option<egui_wgpu::SurfaceConfig>,
    /// The program draws without waiting now.
    fast: bool,
    /// An error of the card came while it did: not again in this run.
    failed: bool,
    rate: u32,
    last: Instant,
    battery: bool,
    looked: Option<Instant>,
}

impl Default for Pacing {
    fn default() -> Self {
        Self { usual: None, fast: false, failed: false, rate: USUAL_RATE, last: Instant::now(), battery: false, looked: None }
    }
}

/// How long to wait before the next picture, `since` the last one began, for `rate` a second.
fn pause(since: Duration, rate: u32) -> Duration {
    Duration::from_secs_f64(1.0 / f64::from(rate.max(1))).saturating_sub(since)
}

impl Pacing {
    /// The screens of the computer give the rate: that of the fastest one.
    pub(super) fn screens(&mut self, s: &System) {
        self.rate = s.displays.iter().filter_map(|d| d.refresh).max().map_or(USUAL_RATE, |r| r.clamp(24, 240));
    }

    /// The card reported an error. When the window did not wait for the screen, it does from now on.
    pub(super) fn error(&mut self) -> bool {
        let was = self.fast;
        self.failed |= was;
        was
    }

    /// First thing in a frame. `wish`: the setting. `test`: the measurement that runs.
    pub(super) fn begin(&mut self, frame: &mut eframe::Frame, wish: bool, test: Option<&Link>) {
        let Some(now) = frame.wgpu_surface_config() else { return };
        let usual = *self.usual.get_or_insert(now);
        if wish && self.looked.is_none_or(|t| t.elapsed() > LOOK) {
            let battery = rvox_system::power() == Power::Battery;
            if battery != self.battery && self.looked.is_some() {
                log::info!("power: {}", if battery { "battery, the window waits for the screen" } else { "mains" });
            }
            (self.battery, self.looked) = (battery, Some(Instant::now()));
        }
        let fast = match test.map(Link::pace) {
            Some(Pace::Waiting) => false,
            Some(Pace::Fast) => true,
            _ => wish && !self.failed && !self.battery,
        };
        let mode = fast_mode().filter(|_| fast);
        let want = mode.map_or(usual, |present_mode| egui_wgpu::SurfaceConfig { present_mode, ..usual });
        if want != now {
            log::info!("pictures of the window: {:?}{}", want.present_mode, if mode.is_some() { format!(", at most {} a second", self.rate) } else { String::new() });
            frame.set_wgpu_surface_config(want);
        }
        self.fast = mode.is_some();
        if self.fast {
            std::thread::sleep(pause(self.last.elapsed(), self.rate));
        }
        self.last = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_system::Display;

    #[test]
    fn the_program_holds_the_rate() {
        assert_eq!(pause(Duration::from_millis(100), 60), Duration::ZERO);
        let p = pause(Duration::from_millis(4), 50);
        assert_eq!(p, Duration::from_millis(16));
        let mut s = Pacing::default();
        assert_eq!(s.rate, 60);
        let d = |refresh| Display { refresh, ..Default::default() };
        s.screens(&System { displays: vec![d(None), d(Some(144)), d(Some(60))], ..Default::default() });
        assert_eq!(s.rate, 144);
        s.screens(&System { displays: vec![d(Some(1000))], ..Default::default() });
        assert_eq!(s.rate, 240);
        s.screens(&System::default());
        assert_eq!(s.rate, 60);
    }

    #[test]
    fn an_error_counts_only_while_the_window_does_not_wait() {
        let mut s = Pacing::default();
        assert!(!s.error() && !s.failed);
        s.fast = true;
        assert!(s.error() && s.failed);
    }
}
