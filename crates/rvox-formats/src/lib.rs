//! # rvox-formats - single-file volume import and volume export
//!
//! Slice-stack folders are handled elsewhere; this crate reads volumes stored
//! as ONE file and writes volumes out.
//!
//! ## Import
//!
//! ```no_run
//! use rvox_core::{CancelToken, Progress};
//! use std::path::Path;
//! let (cancel, progress) = (CancelToken::new(), Progress::default());
//! let path = Path::new("scan.nrrd");
//! if rvox_formats::is_volume_file(path) {
//!     let volume = rvox_formats::read_volume(path, &cancel, &progress)?;
//!     println!("{:?}", volume.dims());
//! }
//! # Ok::<(), rvox_core::Error>(())
//! ```
//!
//! * [`is_volume_file`]: cheap extension check (`nrrd nhdr raw vol mhd mha`,
//!   and `tif/tiff` only when the file has more than one page).
//! * [`read_volume`]: dispatch on extension. `.raw` / `.vol` need a guessable
//!   file name (see [`guess_raw_spec`]); otherwise it returns `Invalid` and the
//!   UI should ask for dimensions and call [`read_raw`] with a [`RawSpec`].
//! * Format specific: [`read_nrrd`] (`.nrrd`, `.nhdr`), [`read_mhd`]
//!   (`.mhd`, `.mha`), [`read_tiff_stack`], [`read_raw`].
//! * Supported: 8/16-bit unsigned, 3-D, uncompressed. Gzip/bzip2/ascii NRRD,
//!   compressed MetaImage, other sample types -> `Error::Unsupported`.
//!   Truncated files -> `Error::Invalid`. Big-endian 16-bit is swapped to
//!   native on read.
//! * Reads are chunked (8 MiB) and parallel with rayon on the global pool,
//!   check `cancel` between chunks (`Error::Cancelled`) and report bytes via
//!   `progress` (the total is set by the reader). Multi-page TIFF pages are
//!   decoded in parallel groups.
//! * Spacing is returned in micrometres. NRRD: `space directions` lengths or
//!   `spacings`, x1000 when units say mm, otherwise assumed micrometres.
//!   MetaImage: millimetres. TIFF and unguessable raw: `1.0` with
//!   `meta.spacing_known = false`. Meta carries name (file stem), source,
//!   source_dims, decimation = 1.
//!
//! ## Export
//!
//! * [`write_raw`] -> [`RawSpec`] (little-endian, no header).
//! * [`write_nrrd`]: attached, raw, little endian, `space units: "microns"`.
//! * [`write_mhd`]: `.mhd` + sibling `<stem>.raw`, returns the raw path.
//! * [`write_tiff_stack`]: `prefix0000.tif` ... uncompressed grey, parallel.
//! * [`write_bmp_stack`]: `prefix0000.bmp`, 8-bit paletted grey (8-bit volumes only).
//! * [`write_tiff_gray8`], [`create_nrrd_u8`] (and the 16- and 32-bit ones): one picture, or
//!   an NRRD file that the caller fills slice by slice, for volumes that are not in memory as a
//!   whole.
//!
//! The stack writers take `cancel` and `progress` (bytes) and return the
//! written paths in slice order.

mod export;
mod io;
mod mhd;
mod nrrd;
mod raw;
mod tiffio;

pub use export::{
    create_nrrd_u8, create_nrrd_u16, create_nrrd_u32, write_bmp_stack, write_mhd, write_nrrd, write_raw, write_tiff_gray8,
    write_tiff_gray16, write_tiff_gray32, write_tiff_stack,
};
pub use mhd::read_mhd;
pub use nrrd::read_nrrd;
pub use raw::{RawSpec, guess_raw_spec, read_raw};
pub use tiffio::read_tiff_stack;

use rvox_core::{CancelToken, Error, Progress, Result, Volume};
use std::path::Path;

fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Cheap check whether `path` looks like a single-file volume this crate can read.
pub fn is_volume_file(path: &Path) -> bool {
    match ext(path).as_str() {
        "nrrd" | "nhdr" | "raw" | "vol" | "mhd" | "mha" => true,
        "tif" | "tiff" => tiffio::is_multipage(path),
        _ => false,
    }
}

/// Read a single-file volume, dispatching on the file extension.
pub fn read_volume(path: &Path, cancel: &CancelToken, progress: &Progress) -> Result<Volume> {
    log::debug!("reading single-file volume {}", path.display());
    match ext(path).as_str() {
        "nrrd" | "nhdr" => read_nrrd(path, cancel, progress),
        "mhd" | "mha" => read_mhd(path, cancel, progress),
        "tif" | "tiff" => read_tiff_stack(path, cancel, progress),
        "raw" | "vol" => {
            let spec = guess_raw_spec(path).ok_or_else(|| {
                Error::invalid(format!(
                    "{}: cannot infer raw dimensions from the file name (expected e.g. name_512x512x300_u16.raw); specify them manually",
                    path.display()
                ))
            })?;
            let mut v = read_raw(path, &spec, cancel, progress)?;
            v.meta.spacing_known = spec.spacing_um != [1.0; 3];
            Ok(v)
        }
        other => Err(Error::unsupported(format!("file type {other:?}"))),
    }
}

#[cfg(test)]
mod tests;
