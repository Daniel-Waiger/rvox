//! The actions that the program offers: check, install, go back, status.

use crate::download::download;
use crate::feed::{CHANGES_ASSET, MAX_JSON_BYTES, Offer, RELEASES_URL, find_update, offer_notes, package_name, parse_releases};
use crate::layout::{Layout, State};
use crate::lock::UpdateLock;
use crate::policy::{Blocked, Facts, NO_UPDATE_ENV, NO_UPDATES_FILE, blocked_change, blocked_install};
use crate::swap::{Disk, Incoming, Mover, Swapped, swap};
use crate::transport::Transport;
use crate::unpack::{LIMITS, unpack};
use crate::version::Version;
use crate::changes::Changes;
use rvox_core::{CancelToken, Error, Progress, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The answer of a check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    /// The version to offer, if any.
    pub offer: Option<Offer>,
    /// The newest version that the list has for this platform.
    pub newest: Option<Version>,
}

/// Ask for the list of releases and pick the version to offer. `skipped` is the version the
/// user does not want to hear of; pass `None` for a check that the user starts.
pub fn check(transport: &dyn Transport, current: Version, skipped: Option<&str>, cancel: &CancelToken) -> Result<Checked> {
    let text = transport.get_text(RELEASES_URL, MAX_JSON_BYTES, cancel)?;
    let releases = parse_releases(&text)?;
    let newest = releases.iter().map(|r| r.version).max();
    let mut offer = find_update(current, &releases, skipped);
    if let Some(o) = &mut offer
        && let Some(url) = releases.iter().find(|r| r.version == o.version).and_then(|r| r.changes_url.as_deref())
    {
        // The bulletins file is an extra: without it the text of the releases is shown.
        match transport.get_text(url, MAX_JSON_BYTES, cancel).and_then(|t| Changes::parse(&t)) {
            Ok(c) => o.notes = offer_notes(current, o.version, &releases, Some(&c.sanitized())),
            Err(e) => log::warn!("{CHANGES_ASSET} of {} is not used: {e}", o.version),
        }
    }
    Ok(Checked { offer, newest })
}

/// The steps of an installation, for the progress display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Downloading,
    Unpacking,
    /// The files are exchanged. This step cannot be cancelled.
    Installing,
}

/// How an installation ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The new version is in the program folder; the running program is still the old one.
    Installed { version: Version },
    /// Someone else installed it (or a newer one) in this folder already.
    AlreadyInstalled { version: Version },
}

/// What is in the program folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub root: PathBuf,
    pub running: Version,
    pub from_previous: bool,
    /// The version in the program folder, when the state file knows it.
    pub installed: Option<Version>,
    /// Is an earlier version stored to go back to?
    pub has_previous: bool,
    pub previous: Option<Version>,
    pub install_blocked: Option<Blocked>,
    pub change_blocked: Option<Blocked>,
}

/// True when a file can be made in `dir`. The test file is removed at once.
fn writable(dir: &Path) -> bool {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let probe = dir.join(format!(".rvox-write-test-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed)));
    match std::fs::File::options().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// The running program and its folder. Make it once at start: after an update the path of
/// the running file is no longer the path of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub layout: Layout,
    pub exe: PathBuf,
    pub running: Version,
    /// The program was started from `versions/previous`; the program folder is two up.
    pub from_previous: bool,
}

impl Program {
    /// The program that runs now.
    pub fn locate(running: Version) -> Result<Program> {
        let exe = std::env::current_exe().map_err(|e| Error::other(format!("the place of the program is not known: {e}")))?;
        Ok(Program::at(&exe, running))
    }

    /// The program whose file is `exe`.
    pub fn at(exe: &Path, running: Version) -> Program {
        let dir = exe.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let is = |p: &Path, name: &str| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name));
        let above = dir.parent().filter(|p| is(dir, "previous") && is(p, "versions")).and_then(Path::parent);
        let (root, from_previous) = match above {
            Some(r) => (r, true),
            None => (dir, false),
        };
        Program { layout: Layout::new(root), exe: exe.to_path_buf(), running, from_previous }
    }

    /// What the policy decides from. Reads the environment and tries to write in the folder.
    pub fn facts(&self, platform_ok: bool) -> Facts {
        Facts {
            env_off: std::env::var_os(NO_UPDATE_ENV).is_some(),
            no_updates_file: self.layout.root().join(NO_UPDATES_FILE).exists(),
            writable: writable(self.layout.root()),
            exe_name: self.exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            platform_ok,
            from_previous: self.from_previous,
        }
    }

    pub fn status(&self, platform_ok: bool) -> Status {
        let facts = self.facts(platform_ok);
        let state = State::load(&self.layout);
        let installed = state.current.as_ref().and_then(|c| c.version_of(&self.layout.exe()));
        let previous = state.previous.as_ref().and_then(|p| p.version_of(&self.layout.previous().join(crate::EXE_NAME)));
        let has_previous = self.layout.has_previous();
        Status {
            root: self.layout.root().to_path_buf(),
            running: self.running,
            from_previous: self.from_previous,
            installed,
            has_previous,
            previous: if self.from_previous { Some(self.running) } else { previous }.filter(|_| has_previous),
            install_blocked: blocked_install(&facts),
            change_blocked: blocked_change(&facts),
        }
    }

    /// Download, check, unpack and install the offered version. The version in use now is
    /// kept in `versions/previous`. Nothing changes when a step fails.
    ///
    /// `platform_ok` says that the download runs on this system.
    pub fn install(&self, transport: &dyn Transport, offer: &Offer, platform_ok: bool, progress: &Progress, stage: &dyn Fn(Stage), cancel: &CancelToken) -> Result<Outcome> {
        self.install_with(&mut Disk, transport, offer, platform_ok, progress, stage, cancel)
    }

    #[allow(clippy::too_many_arguments)]
    fn install_with(&self, mover: &mut dyn Mover, transport: &dyn Transport, offer: &Offer, platform_ok: bool, progress: &Progress, stage: &dyn Fn(Stage), cancel: &CancelToken) -> Result<Outcome> {
        if let Some(why) = blocked_install(&self.facts(platform_ok)) {
            return Err(Error::other(why.to_string()));
        }
        if offer.version <= self.running {
            return Err(Error::other(format!("version {} is not newer than the running version {}", offer.version, self.running)));
        }
        let _lock = UpdateLock::take(&self.layout)?;
        let installed = State::load(&self.layout).current.and_then(|c| c.version_of(&self.layout.exe()));
        if let Some(v) = installed.filter(|v| *v >= offer.version) {
            return Ok(Outcome::AlreadyInstalled { version: v });
        }
        let staging = self.layout.staging();
        let clear = || {
            if staging.exists()
                && let Err(e) = std::fs::remove_dir_all(&staging)
            {
                log::warn!("cannot empty {}: {e}", staging.display());
            }
        };
        clear();
        let result = (|| -> Result<Swapped> {
            std::fs::create_dir_all(&staging).map_err(|e| Error::io(&staging, e))?;
            stage(Stage::Downloading);
            let zip = download(transport, &offer.asset, &staging, progress, cancel)?;
            stage(Stage::Unpacking);
            let unpacked = staging.join("unpacked");
            unpack(&zip, &unpacked, &package_name(offer.version), LIMITS, cancel)?;
            cancel.check()?;
            stage(Stage::Installing);
            swap(&self.layout, mover, Incoming::Staged(unpacked), Some(offer.version), Some(self.running))
        })();
        clear();
        result.map(|_| Outcome::Installed { version: offer.version })
    }

    /// Exchange the current version and the stored earlier one. Doing it twice gives the
    /// folder as it was. Also works from `versions/previous`, for a new version that does
    /// not start.
    pub fn revert(&self) -> Result<Swapped> {
        self.revert_with(&mut Disk)
    }

    fn revert_with(&self, mover: &mut dyn Mover) -> Result<Swapped> {
        if let Some(why) = blocked_change(&self.facts(true)) {
            return Err(Error::other(why.to_string()));
        }
        let _lock = UpdateLock::take(&self.layout)?;
        if !self.layout.has_previous() {
            return Err(Error::other("there is no earlier version to go back to"));
        }
        let state = State::load(&self.layout);
        let previous_exe = self.layout.previous().join(crate::EXE_NAME);
        let incoming = if self.from_previous { Some(self.running) } else { state.previous.and_then(|p| p.version_of(&previous_exe)) };
        let running = (!self.from_previous).then_some(self.running);
        swap(&self.layout, mover, Incoming::Previous, incoming, running)
    }
}

#[cfg(test)]
mod tests;
