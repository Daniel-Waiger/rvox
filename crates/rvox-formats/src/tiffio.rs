//! Multi-page grey TIFF reader (pages = z slices), decoded in parallel.

use crate::io::{Samples, build_volume};
use rayon::prelude::*;
use rvox_core::{CancelToken, Dims, Error, Progress, Result, Volume, VoxelType};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use tiff::ColorType;
use tiff::decoder::{Decoder, DecodingResult, Limits};

type Dec = Decoder<BufReader<File>>;

fn terr(path: &Path, e: tiff::TiffError) -> Error {
    match e {
        tiff::TiffError::IoError(io) => {
            if io.kind() == std::io::ErrorKind::UnexpectedEof {
                Error::invalid(format!("{} is truncated", path.display()))
            } else {
                Error::io(path, io)
            }
        }
        tiff::TiffError::UnsupportedError(u) => Error::unsupported(format!("{}: {u}", path.display())),
        other => Error::invalid(format!("{}: {other}", path.display())),
    }
}

fn open(path: &Path) -> Result<Dec> {
    let f = File::open(path).map_err(|e| Error::io(path, e))?;
    let d = Decoder::new(BufReader::with_capacity(1 << 20, f)).map_err(|e| terr(path, e))?;
    Ok(d.with_limits(Limits::unlimited()))
}

/// Cheap check: is this a readable TIFF with more than one page?
pub(crate) fn is_multipage(path: &Path) -> bool {
    open(path).is_ok_and(|d| d.more_images())
}

trait Sample: Copy + Default + Send + Sync {
    fn extract(r: DecodingResult) -> Option<Vec<Self>>;
}
impl Sample for u8 {
    fn extract(r: DecodingResult) -> Option<Vec<u8>> {
        if let DecodingResult::U8(v) = r { Some(v) } else { None }
    }
}
impl Sample for u16 {
    fn extract(r: DecodingResult) -> Option<Vec<u16>> {
        if let DecodingResult::U16(v) = r { Some(v) } else { None }
    }
}

fn decode_pages<T: Sample>(
    path: &Path,
    (w, h): (u32, u32),
    ct: ColorType,
    pages: usize,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<Vec<T>> {
    let sl = w as usize * h as usize;
    let mut out = vec![T::default(); sl * pages];
    let per_task = (pages / (rayon::current_num_threads() * 4)).max(1);
    out.par_chunks_mut(sl * per_task).enumerate().try_for_each(|(ti, chunk)| {
        let first = ti * per_task;
        let mut dec = open(path)?;
        if first > 0 {
            dec.seek_to_image(first).map_err(|e| terr(path, e))?;
        }
        for (k, dst) in chunk.chunks_mut(sl).enumerate() {
            cancel.check()?;
            if k > 0 {
                dec.next_image().map_err(|e| terr(path, e))?;
            }
            let dims = dec.dimensions().map_err(|e| terr(path, e))?;
            if dims != (w, h) || dec.colortype().map_err(|e| terr(path, e))? != ct {
                return Err(Error::invalid(format!("{}: page {} differs in size or type from page 0", path.display(), first + k)));
            }
            let img = dec.read_image().map_err(|e| terr(path, e))?;
            let v = T::extract(img).ok_or_else(|| Error::invalid("unexpected sample type"))?;
            if v.len() != sl {
                return Err(Error::invalid(format!("{}: page {} has wrong sample count", path.display(), first + k)));
            }
            dst.copy_from_slice(&v);
            progress.add((sl * size_of::<T>()) as u64);
        }
        Ok(())
    })?;
    Ok(out)
}

/// Read a multi-page 8/16-bit grey TIFF; each page becomes one z slice.
pub fn read_tiff_stack(path: &Path, cancel: &CancelToken, progress: &Progress) -> Result<Volume> {
    cancel.check()?;
    let mut dec = open(path)?;
    let (w, h) = dec.dimensions().map_err(|e| terr(path, e))?;
    let ct = dec.colortype().map_err(|e| terr(path, e))?;
    let voxel = match ct {
        ColorType::Gray(8) => VoxelType::U8,
        ColorType::Gray(16) => VoxelType::U16,
        other => return Err(Error::unsupported(format!("TIFF colour type {other:?} (only 8/16-bit grey)"))),
    };
    if w == 0 || h == 0 {
        return Err(Error::invalid("TIFF has zero size"));
    }
    let mut pages = 1usize;
    while dec.more_images() {
        dec.next_image().map_err(|e| terr(path, e))?;
        pages += 1;
        if pages > 1 << 20 {
            return Err(Error::invalid("TIFF has an implausible number of pages"));
        }
    }
    drop(dec);
    let dims = Dims::new(w, h, pages as u32);
    let total = crate::io::payload_bytes(dims, voxel)?;
    progress.set_total(total);
    progress.set_done(0);
    let samples = match voxel {
        VoxelType::U8 => Samples::U8(decode_pages::<u8>(path, (w, h), ct, pages, cancel, progress)?),
        VoxelType::U16 => Samples::U16(decode_pages::<u16>(path, (w, h), ct, pages, cancel, progress)?),
    };
    build_volume(samples, dims, [1.0; 3], false, path)
}
