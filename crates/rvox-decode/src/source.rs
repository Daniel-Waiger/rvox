//! Byte sources: a file opened for positioned reads, or an in-memory buffer.

use rvox_core::{Error, Result};
use std::fs::File;
use std::io;
use std::path::Path;

pub(crate) trait Source {
    fn len(&self) -> u64;
    /// The whole file when it is already in memory (no copy needed).
    fn as_mem(&self) -> Option<&[u8]>;
    /// Fill `dst` from absolute offset `off`; short data is a "truncated" error.
    fn read_at(&self, off: u64, dst: &mut [u8]) -> Result<()>;
    /// Generic (slow) decode of the whole file with the `image` crate.
    fn load_image(&self) -> Result<image::DynamicImage>;
}

pub(crate) fn truncated(what: &str) -> Error {
    Error::invalid(format!("{what}: file truncated"))
}

pub(crate) fn img_err(e: image::ImageError) -> Error {
    match e {
        image::ImageError::Unsupported(u) => Error::unsupported(u.to_string()),
        image::ImageError::IoError(io) => Error::other(format!("image decode: {io}")),
        other => Error::invalid(other.to_string()),
    }
}

pub(crate) struct FileSrc<'a> {
    file: File,
    path: &'a Path,
    len: u64,
}

impl<'a> FileSrc<'a> {
    pub fn open(path: &'a Path, random: bool) -> Result<Self> {
        #[cfg(not(windows))]
        let _ = random;
        let mut oo = std::fs::OpenOptions::new();
        oo.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_FLAG_RANDOM_ACCESS (no read-ahead) for sparse row reads, else FILE_FLAG_SEQUENTIAL_SCAN.
            oo.custom_flags(if random { 0x1000_0000 } else { 0x0800_0000 });
        }
        let file = oo.open(path).map_err(|e| Error::io(path, e))?;
        let len = file.metadata().map_err(|e| Error::io(path, e))?.len();
        Ok(Self { file, path, len })
    }
}

#[cfg(windows)]
fn read_exact_at(f: &File, mut off: u64, mut buf: &mut [u8]) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        match f.seek_read(buf, off) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                buf = &mut buf[n..];
                off += n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(unix)]
fn read_exact_at(f: &File, off: u64, buf: &mut [u8]) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    f.read_exact_at(buf, off)
}

#[cfg(not(any(windows, unix)))]
fn read_exact_at(f: &File, off: u64, buf: &mut [u8]) -> io::Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = f;
    f.seek(SeekFrom::Start(off))?;
    f.read_exact(buf)
}

impl Source for FileSrc<'_> {
    fn len(&self) -> u64 {
        self.len
    }
    fn as_mem(&self) -> Option<&[u8]> {
        None
    }
    fn read_at(&self, off: u64, dst: &mut [u8]) -> Result<()> {
        if off.checked_add(dst.len() as u64).is_none_or(|e| e > self.len) {
            return Err(truncated(&self.path.display().to_string()));
        }
        read_exact_at(&self.file, off, dst).map_err(|e| {
            if e.kind() == io::ErrorKind::UnexpectedEof {
                truncated(&self.path.display().to_string())
            } else {
                Error::io(self.path, e)
            }
        })
    }
    fn load_image(&self) -> Result<image::DynamicImage> {
        image::ImageReader::open(self.path)
            .map_err(|e| Error::io(self.path, e))?
            .with_guessed_format()
            .map_err(|e| Error::io(self.path, e))?
            .decode()
            .map_err(img_err)
    }
}

pub(crate) struct MemSrc<'a>(pub &'a [u8]);

impl Source for MemSrc<'_> {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }
    fn as_mem(&self) -> Option<&[u8]> {
        Some(self.0)
    }
    fn read_at(&self, off: u64, dst: &mut [u8]) -> Result<()> {
        let s = usize::try_from(off).ok().and_then(|o| self.0.get(o..o.checked_add(dst.len())?));
        dst.copy_from_slice(s.ok_or_else(|| truncated("<memory>"))?);
        Ok(())
    }
    fn load_image(&self) -> Result<image::DynamicImage> {
        image::load_from_memory(self.0).map_err(img_err)
    }
}
