//! When the program may look for updates and when it may change its folder.

use crate::EXE_NAME;
use std::fmt;

/// With this file next to `rvox.exe`, updates are off.
pub const NO_UPDATES_FILE: &str = "no-updates.txt";
/// With this environment variable set (to any value), updates are off.
pub const NO_UPDATE_ENV: &str = "RVOX_NO_UPDATE";
/// Time between two automatic checks, in seconds: one day.
pub const CHECK_EVERY_SECONDS: u64 = 24 * 60 * 60;

/// Why the program folder may not be changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// `RVOX_NO_UPDATE` is set.
    EnvOff,
    /// `no-updates.txt` is there.
    NoUpdatesFile,
    /// The user cannot write in the program folder.
    NotWritable,
    /// The program file is not called `rvox.exe` (a developer build, or a renamed file).
    NotTheDownload(String),
    /// Not Windows on x64.
    WrongPlatform,
    /// The program runs from `versions/previous`.
    FromPrevious,
}

impl fmt::Display for Blocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Blocked::EnvOff => write!(f, "Updates are turned off by the environment variable {NO_UPDATE_ENV}."),
            Blocked::NoUpdatesFile => write!(f, "Updates are turned off by the file {NO_UPDATES_FILE} in the program folder."),
            Blocked::NotWritable => write!(f, "You cannot write in the program folder, so RVox cannot be changed from here. Ask your administrator."),
            Blocked::NotTheDownload(name) => write!(f, "The program file is named {name}, not {EXE_NAME}, so RVox does not change it."),
            Blocked::WrongPlatform => write!(f, "Updates from inside the program are for the Windows download only."),
            Blocked::FromPrevious => write!(f, "This program runs from versions\\previous. Make it the current version first."),
        }
    }
}

/// What the decision is made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub env_off: bool,
    pub no_updates_file: bool,
    pub writable: bool,
    /// File name of the running program.
    pub exe_name: String,
    /// The download of the releases runs on this system.
    pub platform_ok: bool,
    pub from_previous: bool,
}

/// Why nothing may be changed at all (no update and no going back), or `None`.
pub fn blocked_change(f: &Facts) -> Option<Blocked> {
    if f.env_off {
        Some(Blocked::EnvOff)
    } else if f.no_updates_file {
        Some(Blocked::NoUpdatesFile)
    } else if !f.exe_name.eq_ignore_ascii_case(EXE_NAME) {
        Some(Blocked::NotTheDownload(f.exe_name.clone()))
    } else if !f.writable {
        Some(Blocked::NotWritable)
    } else {
        None
    }
}

/// Why no update may be looked for automatically or installed, or `None`.
pub fn blocked_install(f: &Facts) -> Option<Blocked> {
    blocked_change(f).or(if !f.platform_ok {
        Some(Blocked::WrongPlatform)
    } else if f.from_previous {
        Some(Blocked::FromPrevious)
    } else {
        None
    })
}

/// True when the automatic check is due: it is switched on, and the last check is at least a
/// day old.
///
/// `now` and `last` are seconds since 1970. Example: last = 1000, now = 1000 + 86 400 is one
/// day later, so the check is due. A `last` in the future (the clock was set back) is due
/// too, so that a wrong clock cannot stop the checks for ever.
pub fn auto_check_due(enabled: bool, last: Option<u64>, now: u64) -> bool {
    enabled && last.is_none_or(|l| l > now || now - l >= CHECK_EVERY_SECONDS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> Facts {
        Facts { env_off: false, no_updates_file: false, writable: true, exe_name: "rvox.exe".into(), platform_ok: true, from_previous: false }
    }

    #[test]
    fn every_reason() {
        assert_eq!(blocked_install(&good()), None);
        assert_eq!(blocked_change(&good()), None);
        assert_eq!(blocked_install(&Facts { exe_name: "RVox.EXE".into(), ..good() }), None);
        for (f, why, change_too) in [
            (Facts { env_off: true, writable: false, ..good() }, Blocked::EnvOff, true),
            (Facts { no_updates_file: true, ..good() }, Blocked::NoUpdatesFile, true),
            (Facts { exe_name: "rvox".into(), ..good() }, Blocked::NotTheDownload("rvox".into()), true),
            (Facts { writable: false, ..good() }, Blocked::NotWritable, true),
            (Facts { platform_ok: false, ..good() }, Blocked::WrongPlatform, false),
            (Facts { from_previous: true, ..good() }, Blocked::FromPrevious, false),
        ] {
            assert_eq!(blocked_install(&f), Some(why.clone()), "{f:?}");
            assert_eq!(blocked_change(&f), change_too.then(|| why.clone()), "{f:?}");
            assert!(why.to_string().ends_with('.'), "{why}");
        }
    }

    #[test]
    fn once_a_day() {
        assert!(auto_check_due(true, None, 5));
        assert!(!auto_check_due(false, None, 5));
        assert!(!auto_check_due(true, Some(1000), 1000));
        assert!(!auto_check_due(true, Some(1000), 1000 + 86_399));
        assert!(auto_check_due(true, Some(1000), 1000 + 86_400));
        assert!(auto_check_due(true, Some(5000), 1000), "clock set back");
    }
}
