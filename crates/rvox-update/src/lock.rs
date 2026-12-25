//! Only one program at a time may change the program folder.

use crate::layout::Layout;
use rvox_core::{Error, Result};
use std::fs::{File, TryLockError};

/// Held while the folder is changed. The operating system releases it when the value is
/// dropped, and also when the program ends in any other way, so no lock is left behind.
#[derive(Debug)]
pub struct UpdateLock {
    _file: File,
}

impl UpdateLock {
    pub fn take(layout: &Layout) -> Result<UpdateLock> {
        layout.check_folders()?;
        std::fs::create_dir_all(layout.versions()).map_err(|e| Error::io(layout.versions(), e))?;
        let path = layout.lock_file();
        let file = File::options().read(true).append(true).create(true).open(&path).map_err(|e| Error::io(&path, e))?;
        match file.try_lock() {
            Ok(()) => Ok(UpdateLock { _file: file }),
            Err(TryLockError::WouldBlock) => Err(Error::other("another RVox is changing the program folder right now. Try again in a minute.")),
            Err(TryLockError::Error(e)) => Err(Error::io(&path, e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_at_a_time() {
        let d = tempfile::tempdir().unwrap();
        let layout = Layout::new(d.path());
        let first = UpdateLock::take(&layout).unwrap();
        let err = UpdateLock::take(&layout).unwrap_err().to_string();
        assert!(err.contains("another RVox"), "{err}");
        drop(first);
        assert!(UpdateLock::take(&layout).is_ok());
        assert!(UpdateLock::take(&Layout::new(layout.lock_file())).is_err(), "not a folder");
    }
}
