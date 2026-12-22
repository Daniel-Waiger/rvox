use crate::still::{check_frame, rgb_of};
use image::ExtendedColorType;
use image::ImageEncoder;
use image::codecs::jpeg::JpegEncoder;
use rvox_core::{Error, Frame, Result};
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Result of a finished movie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AviInfo {
    pub frames: u32,
    pub bytes: u64,
}

/// Practical AVI 1.0 limit (RIFF sizes are u32).
const MAX_BYTES: u64 = 1_900_000_000;
const MOVI_FOURCC_POS: u64 = 220;
const FIRST_CHUNK_POS: u64 = 224;

/// Streaming MJPEG AVI writer. Frames are cropped to even dimensions.
pub struct AviWriter {
    path: PathBuf,
    out: BufWriter<File>,
    width: u32,
    height: u32,
    quality: u8,
    /// (offset relative to the `movi` fourcc, chunk data size)
    index: Vec<(u32, u32)>,
    pos: u64,
    max_chunk: u32,
    finished: bool,
}

fn w32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn w16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}

impl AviWriter {
    /// Create the file and write placeholder headers. `quality` is JPEG 1..=100.
    /// `width`/`height` are the frame size you will pass; they are cropped to even.
    pub fn create(path: &Path, width: u32, height: u32, fps: f32, quality: u8) -> Result<Self> {
        if width < 2 || height < 2 {
            return Err(Error::invalid(format!("AVI frame size {width}x{height} too small")));
        }
        if !fps.is_finite() || fps <= 0.0 || fps > 1000.0 {
            return Err(Error::invalid(format!("AVI fps {fps} out of range")));
        }
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        if width > 65534 || height > 65534 {
            return Err(Error::unsupported("AVI frame dimensions above 65534"));
        }
        let file = File::create(path).map_err(|e| Error::io(path, e))?;
        let mut me = Self {
            path: path.to_path_buf(),
            out: BufWriter::with_capacity(1 << 20, file),
            width,
            height,
            quality: quality.clamp(1, 100),
            index: Vec::new(),
            pos: 0,
            max_chunk: 0,
            finished: false,
        };
        let (ew, eh) = (width & !1, height & !1);
        let micro = (1_000_000.0 / fps as f64).round() as u32;
        let rate = (fps as f64 * 1000.0).round().max(1.0) as u32;
        let mut h = Vec::with_capacity(224);
        h.extend_from_slice(b"RIFF");
        w32(&mut h, 0);
        h.extend_from_slice(b"AVI ");
        h.extend_from_slice(b"LIST");
        w32(&mut h, 192);
        h.extend_from_slice(b"hdrl");
        h.extend_from_slice(b"avih");
        w32(&mut h, 56);
        w32(&mut h, micro);
        w32(&mut h, 0); // max bytes/sec (patched)
        w32(&mut h, 0);
        w32(&mut h, 0x10); // AVIF_HASINDEX
        w32(&mut h, 0); // total frames (patched)
        w32(&mut h, 0);
        w32(&mut h, 1);
        w32(&mut h, 0); // suggested buffer (patched)
        w32(&mut h, ew);
        w32(&mut h, eh);
        for _ in 0..4 {
            w32(&mut h, 0);
        }
        h.extend_from_slice(b"LIST");
        w32(&mut h, 116);
        h.extend_from_slice(b"strl");
        h.extend_from_slice(b"strh");
        w32(&mut h, 56);
        h.extend_from_slice(b"vidsMJPG");
        w32(&mut h, 0); // flags
        w16(&mut h, 0);
        w16(&mut h, 0);
        w32(&mut h, 0); // initial frames
        w32(&mut h, 1000); // scale
        w32(&mut h, rate);
        w32(&mut h, 0); // start
        w32(&mut h, 0); // length (patched)
        w32(&mut h, 0); // suggested buffer (patched)
        w32(&mut h, 10000); // quality
        w32(&mut h, 0); // sample size
        w16(&mut h, 0);
        w16(&mut h, 0);
        w16(&mut h, ew as u16);
        w16(&mut h, eh as u16);
        h.extend_from_slice(b"strf");
        w32(&mut h, 40);
        w32(&mut h, 40);
        w32(&mut h, ew);
        w32(&mut h, eh);
        w16(&mut h, 1);
        w16(&mut h, 24);
        h.extend_from_slice(b"MJPG");
        w32(&mut h, ew.saturating_mul(eh).saturating_mul(3));
        for _ in 0..4 {
            w32(&mut h, 0);
        }
        h.extend_from_slice(b"LIST");
        w32(&mut h, 4); // movi size (patched)
        h.extend_from_slice(b"movi");
        debug_assert_eq!(h.len() as u64, FIRST_CHUNK_POS);
        me.put(&h)?;
        Ok(me)
    }

    fn put(&mut self, data: &[u8]) -> Result<()> {
        self.out.write_all(data).map_err(|e| Error::io(&self.path, e))?;
        self.pos += data.len() as u64;
        Ok(())
    }

    /// Append one frame (must equal the size given to `create`; odd sizes cropped).
    pub fn write_frame(&mut self, frame: &Frame) -> Result<()> {
        check_frame(frame)?;
        if self.finished {
            return Err(Error::other("AVI writer already finished"));
        }
        if (frame.width, frame.height) != (self.width, self.height) {
            return Err(Error::invalid(format!(
                "AVI frame is {}x{}, expected {}x{}",
                frame.width, frame.height, self.width, self.height
            )));
        }
        let (ew, eh) = (self.width & !1, self.height & !1);
        let mut rgb = rgb_of(frame);
        if (ew, eh) != (self.width, self.height) {
            let mut c = Vec::with_capacity(ew as usize * eh as usize * 3);
            for y in 0..eh as usize {
                let s = y * self.width as usize * 3;
                c.extend_from_slice(&rgb[s..s + ew as usize * 3]);
            }
            rgb = c;
        }
        let mut jpg = Vec::with_capacity(rgb.len() / 8);
        JpegEncoder::new_with_quality(&mut jpg, self.quality)
            .write_image(&rgb, ew, eh, ExtendedColorType::Rgb8)
            .map_err(|e| Error::other(format!("JPEG encoding: {e}")))?;
        let len = jpg.len() as u64;
        let padded = len + (len & 1);
        let after = self.pos + 8 + padded + 16 * (self.index.len() as u64 + 1) + 8;
        if after > MAX_BYTES {
            return Err(Error::unsupported(format!(
                "AVI size limit (~1.9 GB) reached after {} frames; finish the movie and start a new file",
                self.index.len()
            )));
        }
        let offset = (self.pos - MOVI_FOURCC_POS) as u32;
        let mut hdr = [0u8; 8];
        hdr[..4].copy_from_slice(b"00dc");
        hdr[4..].copy_from_slice(&(len as u32).to_le_bytes());
        self.put(&hdr)?;
        self.put(&jpg)?;
        if len & 1 == 1 {
            self.put(&[0])?;
        }
        self.index.push((offset, len as u32));
        self.max_chunk = self.max_chunk.max(len as u32);
        Ok(())
    }

    fn finalize(&mut self) -> Result<AviInfo> {
        let frames = self.index.len() as u32;
        if !self.finished {
            self.finished = true;
            let movi_end = self.pos;
            let mut idx = Vec::with_capacity(8 + 16 * self.index.len());
            idx.extend_from_slice(b"idx1");
            w32(&mut idx, 16 * frames);
            for &(off, len) in &self.index {
                idx.extend_from_slice(b"00dc");
                w32(&mut idx, 0x10); // AVIIF_KEYFRAME
                w32(&mut idx, off);
                w32(&mut idx, len);
            }
            self.put(&idx)?;
            let total = self.pos;
            let patch = |me: &mut Self, at: u64, v: u32| -> Result<()> {
                me.out.seek(SeekFrom::Start(at)).map_err(|e| Error::io(&me.path, e))?;
                me.out.write_all(&v.to_le_bytes()).map_err(|e| Error::io(&me.path, e))
            };
            patch(self, 4, (total - 8) as u32)?;
            patch(self, 48, frames)?;
            patch(self, 60, self.max_chunk)?;
            patch(self, 140, frames)?;
            patch(self, 144, self.max_chunk)?;
            patch(self, 216, (movi_end - MOVI_FOURCC_POS) as u32)?;
            self.out.flush().map_err(|e| Error::io(&self.path, e))?;
            log::debug!("AVI {} finalised: {frames} frames, {total} bytes", self.path.display());
        }
        Ok(AviInfo { frames, bytes: self.pos })
    }

    /// Write the index, patch sizes and frame count, and close the file.
    pub fn finish(mut self) -> Result<AviInfo> {
        self.finalize()
    }
}

impl Drop for AviWriter {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.finalize();
        }
    }
}
