use crate::volume::{Dims, VoxelType};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// File format of one slice image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SliceFormat {
    Bmp,
    Tiff,
    Png,
    Jpeg,
}

impl SliceFormat {
    /// Detect from a file extension (case-insensitive, without the dot).
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "bmp" => Some(Self::Bmp),
            "tif" | "tiff" => Some(Self::Tiff),
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            _ => None,
        }
    }
}

/// Geometry and sample type shared by every slice of a stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SliceInfo {
    pub width: u32,
    pub height: u32,
    /// Sample type the slices decode to (colour images are converted to grey).
    pub voxel: VoxelType,
    pub format: SliceFormat,
}

/// Scan / reconstruction parameters parsed from a SkyScan log file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScanInfo {
    /// Path of the log file the values came from.
    pub log_path: Option<PathBuf>,
    /// Isotropic voxel size of the reconstructed slices in micrometres.
    pub pixel_size_um: Option<f64>,
    pub scanner: Option<String>,
    pub source_voltage_kv: Option<f64>,
    pub source_current_ua: Option<f64>,
    pub filter: Option<String>,
    /// All `key=value` pairs of the log, in case the UI wants to show them.
    pub properties: BTreeMap<String, String>,
}

/// A stack of slice images forming one dataset, in z order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliceStack {
    /// Folder containing the slices.
    pub dir: PathBuf,
    /// Display name (the common file-name prefix, e.g. `bone_rec`).
    pub name: String,
    /// Slice files in z order (index 0 = first slice). Absolute paths.
    pub files: Vec<PathBuf>,
    pub info: SliceInfo,
    pub scan: ScanInfo,
}

impl SliceStack {
    /// Full-resolution dimensions of the stack.
    pub fn dims(&self) -> Dims {
        Dims::new(self.info.width, self.info.height, self.files.len() as u32)
    }
    /// Voxel size in micrometres (1.0 when unknown) and whether it is known.
    pub fn spacing_um(&self) -> ([f64; 3], bool) {
        match self.scan.pixel_size_um {
            Some(p) if p.is_finite() && p > 0.0 => ([p; 3], true),
            _ => ([1.0; 3], false),
        }
    }
}

/// Axis-aligned region of interest in source voxel coordinates, half-open:
/// `x0..x1`, `y0..y1`, `z0..z1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Roi {
    pub x0: u32,
    pub y0: u32,
    pub z0: u32,
    pub x1: u32,
    pub y1: u32,
    pub z1: u32,
}

impl Roi {
    /// The whole volume.
    pub fn full(dims: Dims) -> Self {
        Self { x0: 0, y0: 0, z0: 0, x1: dims.x, y1: dims.y, z1: dims.z }
    }
    pub fn dims(&self) -> Dims {
        Dims::new(self.x1.saturating_sub(self.x0), self.y1.saturating_sub(self.y0), self.z1.saturating_sub(self.z0))
    }
    /// Clamp to `dims`; returns `None` when the result is empty.
    pub fn clamped(&self, dims: Dims) -> Option<Roi> {
        let r = Roi {
            x0: self.x0.min(dims.x),
            y0: self.y0.min(dims.y),
            z0: self.z0.min(dims.z),
            x1: self.x1.min(dims.x),
            y1: self.y1.min(dims.y),
            z1: self.z1.min(dims.z),
        };
        (r.x1 > r.x0 && r.y1 > r.y0 && r.z1 > r.z0).then_some(r)
    }
}
