//! Small helpers for the two file formats: checksum, temporary file, reading numbers.

use rvox_core::{Dims, Error, Result};
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Longest axis and largest voxel count a file may declare (sanity limits).
const MAX_AXIS: u32 = 1 << 20;
const MAX_VOXELS: u64 = 1 << 40;

/// Number of voxels of `dims`, or an error when a size is 0 or not believable.
pub(crate) fn check_dims(dims: Dims, path: &Path) -> Result<u64> {
    let a = dims.as_array();
    let ok = a.iter().all(|n| (1..=MAX_AXIS).contains(n));
    // Voxel count = x * y * z, computed in 64 bits (a volume can have more than 2^32).
    let n = a.iter().try_fold(1u64, |n, &s| n.checked_mul(s as u64));
    match n {
        Some(n) if ok && n <= MAX_VOXELS => Ok(n),
        _ => Err(bad(path, format!("volume size {a:?} is not possible"))),
    }
}

/// "Invalid data" error that names the file.
pub(crate) fn bad(path: &Path, what: impl std::fmt::Display) -> Error {
    Error::invalid(format!("label file {}: {what}", path.display()))
}

/// The 64-bit FNV-1a checksum (a published standard method).
///
/// Formula: start with a fixed number `h`; for every byte `b`:
/// `h = (h XOR b) * 1099511628211` (cut to 64 bits). In words: each byte is mixed into
/// one running number, so a changed, missing or moved byte gives another result. It
/// finds accidental damage; it is no protection against someone who wants to cheat.
#[derive(Clone, Copy)]
pub(crate) struct Checksum(pub(crate) u64);

impl Checksum {
    pub(crate) fn new() -> Self {
        Checksum(0xCBF2_9CE4_8422_2325)
    }
    pub(crate) fn add(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
}

/// A file that is written next to its target and renamed at the end, so that the target
/// is never half written. Dropped without [`TempFile::commit`], it is removed.
pub(crate) struct TempFile {
    temp: PathBuf,
    pub(crate) target: PathBuf,
    done: bool,
}

impl TempFile {
    pub(crate) fn create(target: &Path) -> Result<(TempFile, File)> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let mut name = target.file_name().ok_or_else(|| bad(target, "the path has no file name"))?.to_owned();
        name.push(format!(".{}-{}.tmp", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        let temp = target.with_file_name(name);
        let file = OpenOptions::new().write(true).create_new(true).open(&temp).map_err(|e| Error::io(&temp, e))?;
        Ok((TempFile { temp, target: target.to_path_buf(), done: false }, file))
    }

    /// Make sure the data is on the disk, then give the file its real name.
    pub(crate) fn commit(mut self, file: File) -> Result<()> {
        file.sync_all().map_err(|e| Error::io(&self.temp, e))?;
        drop(file);
        std::fs::rename(&self.temp, &self.target).map_err(|e| Error::io(&self.target, e))?;
        self.done = true;
        Ok(())
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if !self.done
            && let Err(e) = std::fs::remove_file(&self.temp)
        {
            log::warn!("cannot remove {}: {e}", self.temp.display());
        }
    }
}

/// Fill `buf` from the file; a file that ends too early is "truncated".
pub(crate) fn read_exact(r: &mut impl Read, buf: &mut [u8], path: &Path) -> Result<()> {
    r.read_exact(buf).map_err(|e| {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            bad(path, "the file is truncated")
        } else {
            Error::io(path, e)
        }
    })
}

/// Little-endian 32-bit number at `at` (the caller makes sure the bytes exist).
pub(crate) fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Little-endian 64-bit number at `at`.
pub(crate) fn u64_at(b: &[u8], at: usize) -> u64 {
    u32_at(b, at) as u64 | (u32_at(b, at + 4) as u64) << 32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_known_values() {
        // Published FNV-1a 64 values.
        let mut c = Checksum::new();
        c.add(b"a");
        assert_eq!(c.0, 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn dims_limits_and_numbers() {
        let p = Path::new("x");
        assert_eq!(check_dims(Dims::new(2000, 2000, 1000), p).unwrap(), 4_000_000_000);
        assert!(check_dims(Dims::new(0, 1, 1), p).is_err());
        assert!(check_dims(Dims::new(u32::MAX, u32::MAX, u32::MAX), p).is_err());
        assert!(check_dims(Dims::new(1 << 20, 1 << 20, 2), p).is_err());
        assert_eq!(u64_at(&[1, 0, 0, 0, 2, 0, 0, 0], 0), 1 + (2u64 << 32));
    }

    #[test]
    fn temp_file_is_removed_unless_committed() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.bin");
        let (t, f) = TempFile::create(&target).unwrap();
        drop(f);
        drop(t);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        let (t, f) = TempFile::create(&target).unwrap();
        t.commit(f).unwrap();
        assert!(target.exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(TempFile::create(&dir.path().join("no").join("a")).is_err());
    }
}
