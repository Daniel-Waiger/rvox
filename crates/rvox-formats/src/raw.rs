//! Headerless raw volumes.

use crate::io::{build_volume, file_len, payload_bytes, read_samples};
use rvox_core::{CancelToken, Dims, Error, Progress, Result, Volume, VoxelType};
use std::path::Path;

/// Everything needed to interpret a raw voxel file.
#[derive(Clone, Debug, PartialEq)]
pub struct RawSpec {
    pub dims: Dims,
    pub voxel: VoxelType,
    /// 16-bit samples are big endian (swapped to native on read).
    pub big_endian: bool,
    /// Bytes to skip at the start of the file.
    pub header_bytes: u64,
    /// Voxel size in micrometres along x, y, z.
    pub spacing_um: [f64; 3],
}

/// Read a raw file described by `spec`.
pub fn read_raw(path: &Path, spec: &RawSpec, cancel: &CancelToken, progress: &Progress) -> Result<Volume> {
    if !crate::io::valid_spacing(spec.spacing_um) {
        return Err(Error::invalid(format!("invalid spacing {:?}", spec.spacing_um)));
    }
    let s = read_samples(path, spec.header_bytes, spec.dims, spec.voxel, spec.big_endian, cancel, progress)?;
    build_volume(s, spec.dims, spec.spacing_um, true, path)
}

/// Guess a [`RawSpec`] from a file name such as `scan_512x512x300_u16.raw`,
/// `scan_512x512x300_8bit.raw` or `scan_512x512x300_u16_be_10.5um.raw`, and
/// the file size. A name without a type token is accepted only when the file
/// size equals exactly 1 or 2 bytes per voxel. Returns `None` when the name
/// has no dimensions or the file is too small for them.
pub fn guess_raw_spec(path: &Path) -> Option<RawSpec> {
    let stem = path.file_stem()?.to_string_lossy().to_lowercase();
    let tokens: Vec<&str> = stem.split(['_', '-', ' ', '.', '(', ')']).filter(|t| !t.is_empty()).collect();
    let mut dims = None;
    let mut voxel = None;
    let mut big = false;
    let mut um = None;
    for t in &tokens {
        let parts: Vec<&str> = t.split('x').collect();
        if dims.is_none()
            && parts.len() == 3
            && let (Ok(x), Ok(y), Ok(z)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>(), parts[2].parse::<u32>())
        {
            dims = Some(Dims::new(x, y, z));
            continue;
        }
        match *t {
            "u16" | "uint16" | "16bit" | "16" | "ushort" | "16-bit" => voxel = Some(VoxelType::U16),
            "u8" | "uint8" | "8bit" | "8" | "uchar" | "8-bit" => voxel = Some(VoxelType::U8),
            "be" | "bigendian" | "big" | "msb" => big = true,
            _ => {
                if let Some(num) = t.strip_suffix("um").or_else(|| t.strip_suffix("\u{b5}m"))
                    && let Ok(v) = num.parse::<f64>()
                    && v.is_finite()
                    && v > 0.0
                {
                    um = Some(v);
                }
            }
        }
    }
    let dims = dims?;
    let size = file_len(path).ok()?;
    let spacing = um.map_or([1.0; 3], |v| [v; 3]);
    let mk = |voxel, header_bytes| RawSpec { dims, voxel, big_endian: big, header_bytes, spacing_um: spacing };
    match voxel {
        Some(v) => {
            let need = payload_bytes(dims, v).ok()?;
            (size >= need).then(|| mk(v, size - need))
        }
        None => {
            let n = payload_bytes(dims, VoxelType::U8).ok()?;
            if size == n {
                Some(mk(VoxelType::U8, 0))
            } else if size == n * 2 {
                Some(mk(VoxelType::U16, 0))
            } else {
                None
            }
        }
    }
}
