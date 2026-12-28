//! The folder that an export makes: a new one with a mark that says "not complete" until all
//! files are written, so that half an export is never taken for a whole one. Shared by the
//! export of the prediction, the export of the object volume and the substacks of crop regions.

use rvox_core::{Error, Result};
use rvox_ui_analysis::size_text;
use std::path::{Path, PathBuf};

pub const MARKER_FILE: &str = "EXPORT-NOT-COMPLETE.txt";
/// Free space that must stay on the disk after the export, in bytes.
const SPARE_BYTES: u64 = 100 << 20;

/// Bytes that the user can still write into `folder`; `None` when the system does not say.
#[cfg(windows)]
pub fn free_bytes(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(directory: *const u16, free_to_caller: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }
    let wide: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut available = 0u64;
    // SAFETY: `wide` ends with a zero and lives through the call. The function writes one u64
    // to `available`; the two other results are not asked for (null is allowed for them).
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(available)
}

#[cfg(not(windows))]
pub fn free_bytes(_folder: &Path) -> Option<u64> {
    None
}

/// Refuse an export that does not fit on the disk. `free`: see [`free_bytes`].
pub fn check_space(need: u64, free: Option<u64>) -> Result<()> {
    match free {
        Some(free) if free < need.saturating_add(SPARE_BYTES) => Err(Error::other(format!(
            "there is not enough free space on the disk: the export needs about {}, {} is free",
            size_text(need),
            size_text(free)
        ))),
        _ => Ok(()),
    }
}

/// The folder of a running export. It is deleted unless [`Unfinished::keep`] is called.
pub struct Unfinished(Option<PathBuf>);

impl Unfinished {
    /// Make a new folder `name` in `parent` ("name-2", "name-3" and so on when it is taken)
    /// and mark it as not complete.
    pub fn create(parent: &Path, name: &str) -> Result<Self> {
        for n in 1..1000 {
            let path = parent.join(if n == 1 { name.to_string() } else { format!("{name}-{n}") });
            match std::fs::create_dir(&path) {
                Ok(()) => {
                    let folder = Self(Some(path.clone()));
                    let marker = path.join(MARKER_FILE);
                    std::fs::write(&marker, "The export did not end. The files in this folder are not complete.\n")
                        .map_err(|e| Error::io(&marker, e))?;
                    return Ok(folder);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(Error::io(&path, e)),
            }
        }
        Err(Error::other("the chosen folder has too many folders of earlier exports"))
    }

    pub fn path(&self) -> PathBuf {
        self.0.clone().unwrap_or_default()
    }

    /// The export is complete: take the mark away and keep the folder.
    pub fn keep(mut self) -> Result<PathBuf> {
        let path = self.path();
        let marker = path.join(MARKER_FILE);
        std::fs::remove_file(&marker).map_err(|e| Error::io(&marker, e))?;
        self.0 = None;
        Ok(path)
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        // Only a folder that this export made itself.
        if let Some(path) = &self.0 {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}
