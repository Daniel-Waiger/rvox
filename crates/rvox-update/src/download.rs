//! Download a release into the staging folder and check it.

use crate::feed::{Asset, MAX_ZIP_BYTES};
use crate::transport::Transport;
use rvox_core::{CancelToken, Error, Progress, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Name of the downloaded file in the staging folder.
pub const DOWNLOAD_NAME: &str = "download.zip";

/// The SHA-256 of a file as 64 lower-case hexadecimal digits.
///
/// SHA-256 is a fingerprint of 32 bytes. It is computed from all bytes of the file; one
/// changed byte gives a different fingerprint. The list of releases says which fingerprint
/// the download must have, so a damaged or exchanged file is noticed.
pub fn sha256_of_file(path: &Path, cancel: &CancelToken) -> Result<String> {
    let mut file = std::fs::File::open(path).map_err(|e| Error::io(path, e))?;
    let mut hash = Sha256::new();
    let mut block = vec![0u8; 256 * 1024];
    loop {
        cancel.check()?;
        let n = file.read(&mut block).map_err(|e| Error::io(path, e))?;
        if n == 0 {
            break;
        }
        hash.update(&block[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Download `asset` into `dir` and check its size and SHA-256. A file that does not match
/// is deleted, and nothing of it is used.
pub fn download(transport: &dyn Transport, asset: &Asset, dir: &Path, progress: &Progress, cancel: &CancelToken) -> Result<PathBuf> {
    let wanted = asset.sha256.to_ascii_lowercase();
    if wanted.len() != 64 || !wanted.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::other("the list of versions gives no SHA-256 for this download, so it is not installed"));
    }
    if asset.size == 0 || asset.size > MAX_ZIP_BYTES {
        return Err(Error::other(format!("the list of versions gives a size of {} bytes, which is not accepted", asset.size)));
    }
    let dest = dir.join(DOWNLOAD_NAME);
    if dest.symlink_metadata().is_ok() {
        std::fs::remove_file(&dest).map_err(|e| Error::io(&dest, e))?;
    }
    progress.set_total(asset.size);
    progress.set_done(0);
    transport.download(&asset.url, &dest, asset.size, progress, cancel)?;
    let check = || -> Result<()> {
        let got = dest.metadata().map_err(|e| Error::io(&dest, e))?.len();
        if got != asset.size {
            return Err(Error::other(format!("the download is not complete: {got} of {} bytes arrived", asset.size)));
        }
        if sha256_of_file(&dest, cancel)? != wanted {
            return Err(Error::other("the download does not match its SHA-256 checksum, so it was not installed. Try again."));
        }
        Ok(())
    };
    if let Err(e) = check() {
        let _ = std::fs::remove_file(&dest);
        return Err(e);
    }
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A transport that "downloads" fixed bytes, in pieces, and can cancel half way.
    struct Fake {
        data: Vec<u8>,
        cancel_half_way: bool,
        fail: bool,
    }

    impl Transport for Fake {
        fn get_text(&self, _: &str, _: u64, _: &CancelToken) -> Result<String> {
            unreachable!()
        }
        fn download(&self, _: &str, dest: &Path, max: u64, progress: &Progress, cancel: &CancelToken) -> Result<()> {
            if self.data.len() as u64 > max {
                return Err(Error::other("the download is larger than expected"));
            }
            if self.cancel_half_way {
                std::fs::write(dest, &self.data[..self.data.len() / 2]).unwrap();
                cancel.cancel();
                let _ = std::fs::remove_file(dest);
                return Err(Error::Cancelled);
            }
            if self.fail {
                return Err(Error::other("the connection broke"));
            }
            std::fs::write(dest, &self.data).unwrap();
            progress.set_done(self.data.len() as u64);
            Ok(())
        }
    }

    fn fake(data: &[u8]) -> Fake {
        Fake { data: data.to_vec(), cancel_half_way: false, fail: false }
    }

    /// SHA-256 of the three bytes "abc" (the example of the standard).
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn asset(size: u64, sha256: &str) -> Asset {
        Asset { url: "https://github.com/x".into(), size, sha256: sha256.into() }
    }

    #[test]
    fn a_good_download_is_kept() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(DOWNLOAD_NAME), b"left over").unwrap();
        let p = Progress::default();
        let path = download(&fake(b"abc"), &asset(3, &ABC.to_ascii_uppercase()), d.path(), &p, &CancelToken::new()).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"abc");
        assert_eq!((p.done(), p.total()), (3, 3));
    }

    #[test]
    fn bad_downloads_are_refused_and_removed() {
        let d = tempfile::tempdir().unwrap();
        let p = Progress::default();
        let c = CancelToken::new();
        let fails = |t: &Fake, a: Asset| {
            let e = download(t, &a, d.path(), &p, &c).unwrap_err().to_string();
            assert!(!d.path().join(DOWNLOAD_NAME).exists(), "{e}");
            e
        };
        assert!(fails(&fake(b"abd"), asset(3, ABC)).contains("SHA-256"));
        assert!(fails(&fake(b"ab"), asset(3, ABC)).contains("not complete"));
        assert!(fails(&fake(b"abcd"), asset(3, ABC)).contains("larger"));
        assert!(fails(&Fake { fail: true, ..fake(b"abc") }, asset(3, ABC)).contains("broke"));
        assert!(fails(&fake(b"abc"), asset(3, "")).contains("no SHA-256"));
        assert!(fails(&fake(b"abc"), asset(3, &"g".repeat(64))).contains("no SHA-256"));
        assert!(fails(&fake(b"abc"), asset(0, ABC)).contains("not accepted"));
        assert!(fails(&fake(b"abc"), asset(MAX_ZIP_BYTES + 1, ABC)).contains("not accepted"));
        let cancel = CancelToken::new();
        let r = download(&Fake { cancel_half_way: true, ..fake(b"abc") }, &asset(3, ABC), d.path(), &p, &cancel);
        assert!(matches!(r, Err(Error::Cancelled)));
    }

    #[test]
    fn hash_of_a_missing_file_and_a_cancelled_hash() {
        let d = tempfile::tempdir().unwrap();
        assert!(sha256_of_file(&d.path().join("no"), &CancelToken::new()).is_err());
        let f = d.path().join("f");
        std::fs::write(&f, b"abc").unwrap();
        assert_eq!(sha256_of_file(&f, &CancelToken::new()).unwrap(), ABC);
        let c = CancelToken::new();
        c.cancel();
        assert!(matches!(sha256_of_file(&f, &c), Err(Error::Cancelled)));
    }
}
