//! The folders of the program and the small state file.
//!
//! ```text
//! <program folder>/rvox.exe, manual/, licence and note files    the current version
//! <program folder>/versions/previous/...                       the version before, complete
//! <program folder>/versions/staging/...                        download and unpack area
//! <program folder>/versions/state.json                         which version is where
//! ```

use crate::EXE_NAME;
use crate::names;
use crate::version::Version;
use rvox_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The files and folders that a download of RVox has, besides what the state file records.
pub const SHIPPED: [&str; 6] = ["LICENSE.txt", "START HERE.txt", "THIRD-PARTY-LICENSES.txt", "manual", "rvox.pdb", EXE_NAME];

/// The places inside one program folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    root: PathBuf,
}

impl Layout {
    pub fn new(root: impl Into<PathBuf>) -> Layout {
        Layout { root: root.into() }
    }
    /// The program folder.
    pub fn root(&self) -> &Path {
        &self.root
    }
    /// The program file of the current version.
    pub fn exe(&self) -> PathBuf {
        self.root.join(EXE_NAME)
    }
    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }
    pub fn previous(&self) -> PathBuf {
        self.versions().join("previous")
    }
    pub fn staging(&self) -> PathBuf {
        self.versions().join("staging")
    }
    /// Old files that wait to be deleted.
    pub fn trash(&self) -> PathBuf {
        self.versions().join("trash")
    }
    pub fn state_file(&self) -> PathBuf {
        self.versions().join("state.json")
    }
    pub fn lock_file(&self) -> PathBuf {
        self.versions().join("update.lock")
    }
    /// True when an earlier version is stored that one can go back to.
    pub fn has_previous(&self) -> bool {
        self.previous().join(EXE_NAME).is_file()
    }

    /// Refuse to work when one of the update folders is a link to another place: nothing
    /// outside the program folder may be moved or deleted.
    pub(crate) fn check_folders(&self) -> Result<()> {
        for dir in [self.versions(), self.previous(), self.staging(), self.trash()] {
            match dir.symlink_metadata() {
                Ok(m) if m.is_symlink() || !m.is_dir() => {
                    return Err(Error::other(format!("{} is not a plain folder. Remove it, then try again.", dir.display())));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// One version that is on the disk.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Installed {
    /// Such as `"0.2.0"`; `None` when it is not known.
    pub version: Option<String>,
    /// The names of its files and folders directly in the program folder.
    pub files: Vec<String>,
    /// Size of its program file in bytes, and its time of change in seconds since 1970.
    /// They tell whether this record still describes the file that is there.
    pub exe_bytes: u64,
    pub exe_time: u64,
}

/// The size and time of change of a file (0 and 0 when it cannot be read).
pub(crate) fn mark_of(path: &Path) -> (u64, u64) {
    match std::fs::metadata(path) {
        Ok(m) => (m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())),
        Err(_) => (0, 0),
    }
}

impl Installed {
    /// The version, when the record still describes the program file `exe`. A person can
    /// unpack a download over the folder by hand; then the record is out of date.
    pub(crate) fn version_of(&self, exe: &Path) -> Option<Version> {
        (mark_of(exe) == (self.exe_bytes, self.exe_time)).then(|| self.version.as_deref().and_then(Version::parse)).flatten()
    }
}

/// The content of `versions/state.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub current: Option<Installed>,
    pub previous: Option<Installed>,
    /// When the folder was changed last, seconds since 1970.
    pub changed: u64,
}

impl State {
    /// Read the state file. A missing or damaged file gives an empty state (a damaged one
    /// is logged): the program can do without it.
    pub fn load(layout: &Layout) -> State {
        let path = layout.state_file();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    log::warn!("cannot read {}: {e}", path.display());
                }
                return State::default();
            }
        };
        let mut state: State = match serde_json::from_str(&text) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("{} is damaged and not used: {e}", path.display());
                return State::default();
            }
        };
        // A name that could lead out of the folder is never used.
        for i in [&mut state.current, &mut state.previous].into_iter().flatten() {
            i.files.retain(|f| names::is_safe_top(f));
        }
        state
    }

    /// Write the state file: first a temporary file, then a rename over the old one.
    pub fn save(&self, layout: &Layout) -> Result<()> {
        let path = layout.state_file();
        let tmp = layout.versions().join("state.json.new");
        std::fs::create_dir_all(layout.versions()).map_err(|e| Error::io(layout.versions(), e))?;
        let text = serde_json::to_string_pretty(self).map_err(|e| Error::other(e.to_string()))?;
        std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, &path)).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            Error::io(&path, e)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_stay_inside_the_folder() {
        let l = Layout::new("p");
        for p in [l.exe(), l.versions(), l.previous(), l.staging(), l.trash(), l.state_file(), l.lock_file()] {
            assert!(p.starts_with("p"), "{p:?}");
        }
        assert!(!l.has_previous());
    }

    #[test]
    fn state_round_trip_and_damage() {
        let d = tempfile::tempdir().unwrap();
        let l = Layout::new(d.path());
        assert_eq!(State::load(&l), State::default());
        let s = State {
            current: Some(Installed { version: Some("0.2.0".into()), files: vec!["rvox.exe".into()], exe_bytes: 3, exe_time: 4 }),
            previous: Some(Installed { version: None, files: vec![], exe_bytes: 0, exe_time: 0 }),
            changed: 99,
        };
        s.save(&l).unwrap();
        s.save(&l).unwrap();
        assert_eq!(State::load(&l), s);
        assert!(!l.versions().join("state.json.new").exists());
        for damaged in ["", "{", "[1]", "{\"current\": 5}"] {
            std::fs::write(l.state_file(), damaged).unwrap();
            assert_eq!(State::load(&l), State::default(), "{damaged:?}");
        }
        // Names that could leave the folder are dropped.
        std::fs::write(l.state_file(), r#"{"current":{"files":["../x","a/b","versions","manual","C:"]},"extra":1}"#).unwrap();
        assert_eq!(State::load(&l).current.unwrap().files, ["manual"]);
    }

    #[test]
    fn a_record_counts_only_for_the_file_it_describes() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("rvox.exe");
        std::fs::write(&exe, b"abc").unwrap();
        let (exe_bytes, exe_time) = mark_of(&exe);
        assert_eq!(exe_bytes, 3);
        let i = Installed { version: Some("1.0.0".into()), files: vec![], exe_bytes, exe_time };
        assert_eq!(i.version_of(&exe), Some(Version::new(1, 0, 0)));
        std::fs::write(&exe, b"abcd").unwrap();
        assert_eq!(i.version_of(&exe), None);
        assert_eq!(mark_of(&d.path().join("no")), (0, 0));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_update_folder_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let l = Layout::new(d.path());
        assert!(l.check_folders().is_ok());
        std::os::unix::fs::symlink(other.path(), l.versions()).unwrap();
        assert!(l.check_folders().is_err());
    }
}
