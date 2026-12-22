//! # rvox-decode: fastest-possible single-slice decoders
//!
//! One call decodes one slice file (BMP / TIFF / PNG / JPEG) into a caller
//! supplied output buffer, optionally cropping to a region of interest (ROI)
//! and decimating in X/Y while reading. Built to be called from many threads,
//! one slice per call, writing straight into a pre-allocated volume.
//!
//! ## Usage
//! ```no_run
//! use rvox_decode::*;
//! use std::path::Path;
//! # fn main() -> rvox_core::Result<()> {
//! let path = Path::new("slice_0000.bmp");
//! let info = probe(path)?;                                   // header only, ~1 read
//! // Full resolution, whole slice:
//! let plan = DecodePlan::new(info, None, 1, XyFilter::Point)?;
//! // Or: ROI [x0,y0,x1,y1) half-open, 2x box-filtered:
//! // let plan = DecodePlan::new(info, Some([100, 100, 900, 700]), 2, XyFilter::Box)?;
//! let mut scratch = Scratch::default();                      // one per thread, reuse it
//! let mut out = vec![0u8; plan.out_len()];                   // out_width * out_height
//! decode_u8(path, &plan, &mut scratch, &mut out)?;
//! # Ok(()) }
//! ```
//! The plan is immutable (`Sync`) and shared by all threads; each thread owns a
//! [`Scratch`] (all internal buffers, grown once and then reused: no heap
//! allocation per call, except a 256-byte LUT for non-identity palettes).
//! `decode_u8_from_bytes` / `decode_u16_from_bytes` take an in-memory file instead.
//!
//! ## Output semantics (other crates rely on these)
//! * Row 0 of `out` is the TOP image row, regardless of BMP orientation.
//!   `out.len()` must equal `plan.out_len()` (`out_width * out_height`) or
//!   `Error::Invalid` is returned. `out_width = ceil(roi_w / step)`, same for
//!   height ([`rvox_core::Dims::decimated`] rule).
//! * [`XyFilter::Point`]: `out(ox,oy) = src(x0 + ox*step, y0 + oy*step)`.
//! * [`XyFilter::Box`]: `out(ox,oy)` = rounded mean (`(sum + n/2) / n`) of source
//!   pixels with x in `[x0+ox*step, min(x0+(ox+1)*step, x1))` and the same for y;
//!   partial edge blocks average only the pixels that exist. `Box` with
//!   `step == 1` equals `Point`.
//! * `decode_u8`: 16-bit sources give the HIGH byte (`v >> 8`); `decode_u16`:
//!   8-bit sources give `v * 257`. For `Box` the mean is taken over the samples
//!   already converted to the requested type.
//! * Colour (24/32-bit BMP, RGB images) is converted to grey with
//!   `(77 R + 150 G + 29 B + 128) >> 8` on the fast path (fallback formats use
//!   the `image` crate's luma). Non-identity BMP palettes are applied as a grey LUT;
//!   TIFF MinIsWhite is inverted so that output is always "0 = black".
//!
//! ## Fast paths and fallback
//! Hand-written, no generic decoder: uncompressed BMP (8-bit paletted,
//! 24/32-bit; bottom-up and top-down) and uncompressed 8/16-bit greyscale
//! TIFF (any strip layout, both endiannesses, MinIsBlack/MinIsWhite). Everything
//! else (PNG, JPEG, compressed or tiled TIFF, RLE BMP, BigTIFF, RGB TIFF ...) goes
//! through the `image` crate, then through the same ROI/decimation code.
//!
//! Performance notes: a whole-row, step-1 decode of an identity-palette BMP or
//! native-endian 16-bit TIFF is a single positioned read directly into `out`.
//! `Point` with a large step (see [`ReadStrategy`]; `Sparse` forces it) reads only the
//! rows/bytes needed, one positioned read each; everything else streams 2 MiB windows.
//! On the dev machine a positioned read costs ~35 us even when cached, so with small
//! gaps (e.g. step 8 on 2000 px rows) the default streams instead.
//! Truncated or corrupt files return `Err`, never panic. Little-endian hosts are
//! assumed fast; big-endian hosts are correct but not tuned.

mod conv;
mod parse;
mod run;
mod source;

use parse::{Kind, Layout, Parsed};
use rvox_core::{Error, Result, SliceFormat, SliceInfo, VoxelType};
use run::{Bufs, run};
use source::{FileSrc, MemSrc, Source};
use std::path::Path;

/// Horizontal/vertical decimation filter (see crate docs for exact semantics).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XyFilter {
    /// Take every `step`-th pixel.
    Point,
    /// Rounded mean of each `step x step` block.
    Box,
}

/// How rows are fetched from a file (in-memory sources ignore this).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadStrategy {
    /// Sparse per-row reads only when the unread gap between needed rows is
    /// at least 64 KiB (a positioned read costs about as much as copying that
    /// much cached data) or the ROI is a narrow column band; otherwise stream
    /// 2 MiB windows.
    #[default]
    Auto,
    /// Always read just the needed bytes of each needed row (one read each).
    /// Best for cold disks / slow shares when `step` is large.
    Sparse,
    /// Always stream whole contiguous windows.
    Dense,
}

/// Immutable description of what to decode; share between threads.
#[derive(Clone, Debug)]
pub struct DecodePlan {
    pub(crate) info: SliceInfo,
    pub(crate) roi: [u32; 4],
    pub(crate) step: u32,
    pub(crate) filter: XyFilter,
    pub(crate) strategy: ReadStrategy,
    pub(crate) ow: u32,
    pub(crate) oh: u32,
}

/// Largest supported decimation step.
const SPARSE_GAP: u64 = 64 * 1024;
pub const MAX_STEP: u32 = 4096;

impl DecodePlan {
    /// `roi_xy = [x0, y0, x1, y1]` half-open in source pixels (`None` = whole slice).
    pub fn new(info: SliceInfo, roi_xy: Option<[u32; 4]>, step: u32, filter: XyFilter) -> Result<Self> {
        let roi = roi_xy.unwrap_or([0, 0, info.width, info.height]);
        let [x0, y0, x1, y1] = roi;
        if x0 >= x1 || y0 >= y1 || x1 > info.width || y1 > info.height {
            return Err(Error::invalid(format!("ROI {roi:?} is empty or outside {}x{}", info.width, info.height)));
        }
        if step == 0 || step > MAX_STEP {
            return Err(Error::invalid(format!("decimation step {step} out of range 1..={MAX_STEP}")));
        }
        Ok(Self { info, roi, step, filter, strategy: ReadStrategy::Auto, ow: (x1 - x0).div_ceil(step), oh: (y1 - y0).div_ceil(step) })
    }
    pub fn out_width(&self) -> u32 {
        self.ow
    }
    pub fn out_height(&self) -> u32 {
        self.oh
    }
    /// Required length of the output slice, `out_width * out_height`.
    pub fn out_len(&self) -> usize {
        self.ow as usize * self.oh as usize
    }
    /// Override the file read strategy (default [`ReadStrategy::Auto`]).
    pub fn with_read_strategy(mut self, strategy: ReadStrategy) -> Self {
        self.strategy = strategy;
        self
    }
    /// Sparse row reads are likely: open the file without OS read-ahead.
    pub(crate) fn sparse_hint(&self) -> bool {
        match self.strategy {
            ReadStrategy::Sparse => true,
            ReadStrategy::Dense => false,
            ReadStrategy::Auto => self.filter == XyFilter::Point && self.step >= 4 && self.info.width as u64 * 2 * (self.step as u64 - 1) >= SPARSE_GAP,
        }
    }
    pub fn info(&self) -> SliceInfo {
        self.info
    }
}

/// Reusable per-thread buffers. `Scratch::default()` is cheap; buffers grow on first use.
#[derive(Default)]
pub struct Scratch {
    hdr: parse::HdrBufs,
    strips: Vec<u64>,
    bufs: Bufs,
}

fn sniff_format(head: &[u8]) -> Option<SliceFormat> {
    if head.starts_with(b"BM") {
        Some(SliceFormat::Bmp)
    } else if head.starts_with(b"II") || head.starts_with(b"MM") {
        Some(SliceFormat::Tiff)
    } else if head.starts_with(b"\x89PNG") {
        Some(SliceFormat::Png)
    } else if head.starts_with(&[0xFF, 0xD8]) {
        Some(SliceFormat::Jpeg)
    } else {
        None
    }
}

fn probe_src<S: Source>(src: &S, scratch: &mut Scratch) -> Result<SliceInfo> {
    if let Parsed::Fast(mut l) = parse::parse(src, &mut scratch.hdr, &mut scratch.strips)? {
        scratch.strips = std::mem::take(&mut l.strips);
        return Ok(SliceInfo { width: l.width, height: l.height, voxel: l.voxel(), format: l.format });
    }
    let img = src.load_image()?;
    let wide = matches!(
        img,
        image::DynamicImage::ImageLuma16(_)
            | image::DynamicImage::ImageLumaA16(_)
            | image::DynamicImage::ImageRgb16(_)
            | image::DynamicImage::ImageRgba16(_)
    );
    let head = scratch.hdr.head.get(..8).unwrap_or(&[]);
    let format = src.as_mem().and_then(sniff_format).or_else(|| sniff_format(head)).unwrap_or(SliceFormat::Png);
    Ok(SliceInfo { width: img.width(), height: img.height(), voxel: if wide { VoxelType::U16 } else { VoxelType::U8 }, format })
}

/// Read only the header(s) of a slice file. Uncompressed BMP/TIFF cost one small read;
/// other formats are fully decoded once (they are the slow fallback anyway).
pub fn probe(path: &Path) -> Result<SliceInfo> {
    probe_src(&FileSrc::open(path, false)?, &mut Scratch::default())
}

/// [`probe`] for an in-memory file.
pub fn probe_bytes(bytes: &[u8]) -> Result<SliceInfo> {
    probe_src(&MemSrc(bytes), &mut Scratch::default())
}

fn decode_any<S: Source, T: conv::Sample>(src: &S, plan: &DecodePlan, scratch: &mut Scratch, out: &mut [T]) -> Result<()> {
    if out.len() != plan.out_len() {
        return Err(Error::invalid(format!("output buffer has {} samples, plan needs {}", out.len(), plan.out_len())));
    }
    let Scratch { hdr, strips, bufs } = scratch;
    match parse::parse(src, hdr, strips)? {
        Parsed::Fast(mut lay) => {
            let r = run(src, &lay, plan, bufs, out);
            *strips = std::mem::take(&mut lay.strips);
            r
        }
        Parsed::Fallback => {
            log::debug!("rvox-decode: generic fallback decode");
            let img = src.load_image()?;
            let (w, h) = (img.width(), img.height());
            let wide = matches!(
                img,
                image::DynamicImage::ImageLuma16(_)
                    | image::DynamicImage::ImageLumaA16(_)
                    | image::DynamicImage::ImageRgb16(_)
                    | image::DynamicImage::ImageRgba16(_)
            );
            if wide {
                let g = img.to_luma16().into_raw();
                let lay = Layout::packed(w, h, Kind::G16 { be: cfg!(target_endian = "big"), invert: false });
                run(&MemSrc(bytemuck::cast_slice(&g)), &lay, plan, bufs, out)
            } else {
                let g = img.to_luma8().into_raw();
                run(&MemSrc(&g), &Layout::packed(w, h, Kind::G8), plan, bufs, out)
            }
        }
    }
}

/// Decode one slice file to 8-bit (16-bit sources -> high byte).
pub fn decode_u8(path: &Path, plan: &DecodePlan, scratch: &mut Scratch, out: &mut [u8]) -> Result<()> {
    decode_any(&FileSrc::open(path, plan.sparse_hint())?, plan, scratch, out)
}

/// Decode one slice file to 16-bit (8-bit sources -> `v * 257`).
pub fn decode_u16(path: &Path, plan: &DecodePlan, scratch: &mut Scratch, out: &mut [u16]) -> Result<()> {
    decode_any(&FileSrc::open(path, plan.sparse_hint())?, plan, scratch, out)
}

/// [`decode_u8`] from an in-memory file.
pub fn decode_u8_from_bytes(bytes: &[u8], plan: &DecodePlan, scratch: &mut Scratch, out: &mut [u8]) -> Result<()> {
    decode_any(&MemSrc(bytes), plan, scratch, out)
}

/// [`decode_u16`] from an in-memory file.
pub fn decode_u16_from_bytes(bytes: &[u8], plan: &DecodePlan, scratch: &mut Scratch, out: &mut [u16]) -> Result<()> {
    decode_any(&MemSrc(bytes), plan, scratch, out)
}

#[cfg(test)]
mod tests;
