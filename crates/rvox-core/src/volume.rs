use crate::dataset::Roi;
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Volume dimensions in voxels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Dims {
    pub x: u32,
    pub y: u32,
    pub z: u32,
}

impl Dims {
    pub const fn new(x: u32, y: u32, z: u32) -> Self {
        Self { x, y, z }
    }
    /// Total voxel count.
    pub fn voxels(&self) -> usize {
        self.x as usize * self.y as usize * self.z as usize
    }
    /// Voxels in one z-slice.
    pub fn slice_len(&self) -> usize {
        self.x as usize * self.y as usize
    }
    pub fn max_dim(&self) -> u32 {
        self.x.max(self.y).max(self.z)
    }
    pub fn as_array(&self) -> [u32; 3] {
        [self.x, self.y, self.z]
    }
    /// Dimensions after decimating every axis by `step` (ceiling division,
    /// never below 1). This is THE rule every crate uses for decimated sizes.
    pub fn decimated(&self, step: u32) -> Dims {
        let s = step.max(1);
        Dims::new(self.x.div_ceil(s).max(1), self.y.div_ceil(s).max(1), self.z.div_ceil(s).max(1))
    }
    #[inline]
    pub fn index(&self, x: u32, y: u32, z: u32) -> usize {
        x as usize + self.x as usize * (y as usize + self.y as usize * z as usize)
    }
}

/// Voxel sample type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VoxelType {
    U8,
    U16,
}

impl VoxelType {
    pub const fn bytes(&self) -> usize {
        match self {
            VoxelType::U8 => 1,
            VoxelType::U16 => 2,
        }
    }
    pub const fn max_value(&self) -> u32 {
        match self {
            VoxelType::U8 => 255,
            VoxelType::U16 => 65535,
        }
    }
}

/// Externally owned voxel bytes (e.g. a memory-mapped cache file).
/// For `U16` volumes the slice must be 2-byte aligned and native-endian
/// (RVox only targets little-endian hosts).
pub trait ByteSource: Send + Sync + 'static {
    fn bytes(&self) -> &[u8];
}

#[derive(Clone)]
enum Storage {
    U8(Arc<Vec<u8>>),
    U16(Arc<Vec<u16>>),
    Mapped(Arc<dyn ByteSource>, VoxelType),
}

/// Descriptive metadata carried with a volume.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct VolumeMeta {
    /// Display name (dataset prefix or file stem).
    pub name: String,
    /// Folder or file the volume was loaded from.
    pub source: Option<PathBuf>,
    /// Dimensions of the full-resolution source data (before ROI/decimation).
    pub source_dims: Option<Dims>,
    /// Decimation step applied on load (1 = full resolution).
    pub decimation: u32,
    /// Region of the source that was loaded (source voxel coordinates).
    pub roi: Option<Roi>,
    /// False when the voxel size was not found and `spacing_um` is a guess.
    pub spacing_known: bool,
    /// True for the quick low-resolution preview pass.
    pub is_preview: bool,
    /// Free-form properties (e.g. entries of the SkyScan reconstruction log).
    pub properties: BTreeMap<String, String>,
}

/// A 3-D scalar volume. Cheap to clone (voxel data is reference-counted).
#[derive(Clone)]
pub struct Volume {
    dims: Dims,
    spacing_um: [f64; 3],
    storage: Storage,
    pub meta: VolumeMeta,
}

impl std::fmt::Debug for Volume {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Volume")
            .field("dims", &self.dims)
            .field("spacing_um", &self.spacing_um)
            .field("voxel", &self.voxel_type())
            .field("meta", &self.meta)
            .finish()
    }
}

fn check_spacing(spacing_um: [f64; 3]) -> Result<()> {
    if spacing_um.iter().all(|s| s.is_finite() && *s > 0.0) {
        Ok(())
    } else {
        Err(Error::invalid(format!("voxel spacing must be positive and finite, got {spacing_um:?}")))
    }
}

impl Volume {
    /// Build from 8-bit voxels. `spacing_um` is the voxel size in micrometres
    /// along x, y, z *of this volume* (i.e. already multiplied by decimation).
    pub fn from_u8(dims: Dims, spacing_um: [f64; 3], data: Vec<u8>) -> Result<Self> {
        check_spacing(spacing_um)?;
        if data.len() != dims.voxels() || data.is_empty() {
            return Err(Error::invalid(format!("u8 volume: {} voxels given for dims {dims:?}", data.len())));
        }
        Ok(Self { dims, spacing_um, storage: Storage::U8(Arc::new(data)), meta: VolumeMeta { decimation: 1, ..Default::default() } })
    }

    /// Build from 16-bit voxels.
    pub fn from_u16(dims: Dims, spacing_um: [f64; 3], data: Vec<u16>) -> Result<Self> {
        check_spacing(spacing_um)?;
        if data.len() != dims.voxels() || data.is_empty() {
            return Err(Error::invalid(format!("u16 volume: {} voxels given for dims {dims:?}", data.len())));
        }
        Ok(Self { dims, spacing_um, storage: Storage::U16(Arc::new(data)), meta: VolumeMeta { decimation: 1, ..Default::default() } })
    }

    /// Build a zero-copy volume over externally owned bytes (mmap).
    pub fn from_mapped(dims: Dims, spacing_um: [f64; 3], voxel: VoxelType, source: Arc<dyn ByteSource>) -> Result<Self> {
        check_spacing(spacing_um)?;
        let bytes = source.bytes();
        if bytes.len() != dims.voxels() * voxel.bytes() || bytes.is_empty() {
            return Err(Error::invalid(format!("mapped volume: {} bytes given for dims {dims:?} {voxel:?}", bytes.len())));
        }
        if voxel == VoxelType::U16 && bytemuck::try_cast_slice::<u8, u16>(bytes).is_err() {
            return Err(Error::invalid("mapped u16 volume is not 2-byte aligned"));
        }
        Ok(Self { dims, spacing_um, storage: Storage::Mapped(source, voxel), meta: VolumeMeta { decimation: 1, ..Default::default() } })
    }

    pub fn with_meta(mut self, meta: VolumeMeta) -> Self {
        self.meta = meta;
        self
    }

    pub fn dims(&self) -> Dims {
        self.dims
    }
    /// Voxel size in micrometres along x, y, z.
    pub fn spacing_um(&self) -> [f64; 3] {
        self.spacing_um
    }
    pub fn set_spacing_um(&mut self, spacing_um: [f64; 3]) -> Result<()> {
        check_spacing(spacing_um)?;
        self.spacing_um = spacing_um;
        Ok(())
    }
    pub fn voxel_type(&self) -> VoxelType {
        match &self.storage {
            Storage::U8(_) => VoxelType::U8,
            Storage::U16(_) => VoxelType::U16,
            Storage::Mapped(_, v) => *v,
        }
    }
    /// True when the voxels live in a memory-mapped file.
    pub fn is_mapped(&self) -> bool {
        matches!(self.storage, Storage::Mapped(..))
    }
    /// Raw voxel bytes (native endian), `dims.voxels() * voxel_type().bytes()` long.
    pub fn as_bytes(&self) -> &[u8] {
        match &self.storage {
            Storage::U8(v) => v.as_slice(),
            Storage::U16(v) => bytemuck::cast_slice(v.as_slice()),
            Storage::Mapped(s, _) => s.bytes(),
        }
    }
    /// Voxels as `u8`, or `None` for a 16-bit volume.
    pub fn as_u8(&self) -> Option<&[u8]> {
        match &self.storage {
            Storage::U8(v) => Some(v.as_slice()),
            Storage::Mapped(s, VoxelType::U8) => Some(s.bytes()),
            _ => None,
        }
    }
    /// Voxels as `u16`, or `None` for an 8-bit volume.
    pub fn as_u16(&self) -> Option<&[u16]> {
        match &self.storage {
            Storage::U16(v) => Some(v.as_slice()),
            Storage::Mapped(s, VoxelType::U16) => Some(bytemuck::cast_slice(s.bytes())),
            _ => None,
        }
    }
    /// Raw voxel value at integer coordinates (panics when out of range).
    #[inline]
    pub fn get(&self, x: u32, y: u32, z: u32) -> u32 {
        let i = self.dims.index(x, y, z);
        match self.as_u8() {
            Some(d) => d[i] as u32,
            None => self.as_u16().expect("u16 volume")[i] as u32,
        }
    }
    /// Normalised intensity in `[0,1]` at integer coordinates.
    #[inline]
    pub fn get_norm(&self, x: u32, y: u32, z: u32) -> f32 {
        self.get(x, y, z) as f32 / self.voxel_type().max_value() as f32
    }
    /// Physical edge lengths in micrometres.
    pub fn physical_size_um(&self) -> [f64; 3] {
        [
            self.dims.x as f64 * self.spacing_um[0],
            self.dims.y as f64 * self.spacing_um[1],
            self.dims.z as f64 * self.spacing_um[2],
        ]
    }
    /// Micrometres per world unit (the longest physical edge maps to 1.0).
    pub fn um_per_world_unit(&self) -> f64 {
        let p = self.physical_size_um();
        p[0].max(p[1]).max(p[2])
    }
    /// Edge lengths of the volume box in world units; the longest is 1.0.
    pub fn world_size(&self) -> glam::Vec3 {
        let p = self.physical_size_um();
        let m = self.um_per_world_unit();
        glam::Vec3::new((p[0] / m) as f32, (p[1] / m) as f32, (p[2] / m) as f32)
    }
    /// Memory footprint of the voxel data in bytes.
    pub fn byte_len(&self) -> usize {
        self.dims.voxels() * self.voxel_type().bytes()
    }
}

/// Volume coordinates `[0,1]^3` -> world space for a box of `world_size`.
pub fn uvw_to_world(uvw: glam::Vec3, world_size: glam::Vec3) -> glam::Vec3 {
    (uvw - glam::Vec3::splat(0.5)) * world_size
}

/// World space -> volume coordinates `[0,1]^3`.
pub fn world_to_uvw(world: glam::Vec3, world_size: glam::Vec3) -> glam::Vec3 {
    world / world_size + glam::Vec3::splat(0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dims_and_world_size() {
        let v = Volume::from_u8(Dims::new(4, 2, 1), [10.0, 10.0, 20.0], vec![0; 8]).unwrap();
        assert_eq!(v.physical_size_um(), [40.0, 20.0, 20.0]);
        assert_eq!(v.world_size(), glam::Vec3::new(1.0, 0.5, 0.5));
        assert_eq!(Dims::new(5, 4, 1).decimated(2), Dims::new(3, 2, 1));
        assert!(Volume::from_u8(Dims::new(2, 2, 2), [1.0; 3], vec![0; 7]).is_err());
    }

    #[test]
    fn u16_bytes_roundtrip() {
        let v = Volume::from_u16(Dims::new(2, 1, 1), [1.0; 3], vec![1, 513]).unwrap();
        assert_eq!(v.as_bytes().len(), 4);
        assert_eq!(v.get(1, 0, 0), 513);
        assert!(v.as_u8().is_none());
    }
}
