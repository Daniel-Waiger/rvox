//! The advisory lock file of a project folder.

use crate::files::{atomic_write, unique_token};
use crate::store::ProjectStore;
use crate::time::{rfc3339_from_unix, unix_now};
use rvox_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Write};
use std::path::Path;

const LOCK_FILE: &str = "lock";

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
        .unwrap_or_else(|| "unknown host".to_string())
}

fn read_lock(path: &Path) -> Option<LockFile> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn to_json(lock: &LockFile) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(lock).map_err(|e| Error::other(e.to_string()))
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
    /// A program that crashed leaves its lock: it is taken over after `stale_hours`, or
    /// the user deletes the file `lock`.
    pub fn lock(&mut self, owner: &str, stale_hours: f64) -> Result<()> {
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
        // Second round after an old lock was removed.
        for _ in 0..2 {
            match std::fs::File::create_new(&path) {
                Ok(mut file) => {
                    if let Err(e) = file.write_all(&json).and_then(|()| file.sync_all()) {
                        drop(file);
                        let _ = std::fs::remove_file(&path);
                        return Err(Error::io(&path, e));
                    }
                    self.lock_token = Some(token);
                    return Ok(());
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => self.remove_stale_lock(&path, stale_hours)?,
                Err(e) => return Err(Error::io(&path, e)),
            }
        }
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
        if !is_stale(unix_now().saturating_sub(refreshed), stale_hours) {
            return Err(Error::other(format!(
                "the project is {who}. If that program is no longer running, delete the file {}",
                path.display()
            )));
        }
        // Remove only the lock that was judged old.
        if std::fs::read(path).is_ok_and(|now| now == seen) {
            std::fs::remove_file(path).map_err(|e| Error::io(path, e))?;
            self.warn(format!("took over an old lock: the project was {who}"));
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
        let path = self.folder.join(LOCK_FILE);
        let ours = match (&self.lock_token, read_lock(&path)) {
            (Some(token), Some(lock)) if &lock.token == token => lock,
            _ => return Err(Error::other("this program does not hold the project lock")),
        };
        atomic_write(&path, &to_json(&LockFile { refreshed_unix: unix_now(), ..ours })?)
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
        let Some(token) = &self.lock_token else {
            return Ok(());
        };
        let path = self.folder.join(LOCK_FILE);
        if read_lock(&path).is_some_and(|l| &l.token == token) {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(Error::io(&path, e)),
                _ => {}
            }
        }
        self.lock_token = None;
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
