//! Cutting blocks out of a volume: normalised intensities ([`extract_block`], [`tile_input`])
//! or the raw values in the bit depth of the scan ([`extract_raw_block`], [`tile_input_raw`]),
//! which the GPU code uploads and normalises itself. [`normalise`] turns raw into normalised.

use crate::compute::check_set;
use rayon::prelude::*;
use rvox_core::{Block, BlockF32, FeatureSet, IntensityWindow, Volume, VoxelBox};

/// A tile in the bit depth of the scan, not yet normalised: 1 byte per voxel for an 8-bit
/// scan, 2 bytes for a 16-bit scan. Layout as in [`Block`].
#[derive(Clone, Debug, PartialEq)]
pub enum RawBlock {
    /// Grey values of an 8-bit scan.
    U8(Block<u8>),
    /// Grey values of a 16-bit scan.
    U16(Block<u16>),
}

impl RawBlock {
    /// Size in voxels (x, y, z).
    pub fn size(&self) -> [u32; 3] {
        match self {
            RawBlock::U8(b) => b.size,
            RawBlock::U16(b) => b.size,
        }
    }

    /// Number of values held (for a sound block `size.x * size.y * size.z`).
    pub fn voxels(&self) -> usize {
        match self {
            RawBlock::U8(b) => b.voxels(),
            RawBlock::U16(b) => b.voxels(),
        }
    }

    /// Bytes of the values: 1 per voxel (8 bit) or 2 per voxel (16 bit).
    pub fn bytes(&self) -> usize {
        match self {
            RawBlock::U8(b) => b.voxels(),
            // A slice in memory is never longer than isize::MAX bytes, so this cannot overflow.
            RawBlock::U16(b) => b.voxels() * 2,
        }
    }

    /// Largest value of the voxel type (255 or 65535), the divisor of the normalisation.
    pub fn max_value(&self) -> u32 {
        match self {
            RawBlock::U8(_) => u32::from(u8::MAX),
            RawBlock::U16(_) => u32::from(u16::MAX),
        }
    }
}

/// An empty block, used when a requested block cannot be made.
fn empty_block() -> BlockF32 {
    BlockF32 { size: [0; 3], data: Vec::new() }
}

/// `total` zeros, or `None` when there is not enough memory for them.
fn zeros<T: Clone + Default>(total: usize) -> Option<Vec<T>> {
    let mut data: Vec<T> = Vec::new();
    data.try_reserve_exact(total).ok()?;
    data.resize(total, T::default());
    Some(data)
}

/// Zeros for a box of `size` voxels, or `None` (with a log line) when the box does not fit
/// in the memory.
fn alloc_box<T: Clone + Default>(size: [u32; 3]) -> Option<Vec<T>> {
    let total = size.iter().try_fold(1usize, |n, &s| n.checked_mul(s as usize));
    let data = total.and_then(zeros);
    if data.is_none() {
        log::warn!("not enough memory for a block of {size:?} voxels");
    }
    data
}

/// Fill `out` (a box of `size` voxels) from `voxels`, a volume of size `dims`: the box starts
/// at `origin`, a voxel outside the volume takes the value of the nearest voxel inside, and
/// `value` turns each raw value into the output value.
fn copy_box<T: Copy + Sync, O: Send>(
    voxels: &[T],
    dims: [usize; 3],
    origin: [i64; 3],
    size: [u32; 3],
    out: &mut [O],
    value: impl Fn(T) -> O + Sync,
) {
    if out.is_empty() {
        return;
    }
    let [sx, sy, _] = size.map(|s| s as usize);
    // Clamp to edge: a position left of the volume reads the first voxel, a position
    // right of it reads the last one. Example with 5 voxels (0..=4): -2 -> 0, 7 -> 4.
    let clamp = |axis: usize, i: usize| origin[axis].saturating_add(i as i64).clamp(0, dims[axis] as i64 - 1) as usize;
    let xs: Vec<usize> = (0..sx).map(|i| clamp(0, i)).collect();
    out.par_chunks_mut(sx).enumerate().for_each(|(row, out)| {
        let start = dims[0] * (clamp(1, row % sy) + dims[1] * clamp(2, row / sy));
        let line = &voxels[start..start + dims[0]];
        for (o, &x) in out.iter_mut().zip(&xs) {
            *o = value(line[x]);
        }
    });
}

/// Voxels of `volume` as f32: raw value / max value of the voxel type, then `window.apply`.
/// The box starts at `origin` (may be negative or reach past the volume) and has `size`.
/// A voxel outside the volume takes the value of the nearest voxel inside (clamp to edge).
///
/// A `size` with a 0 gives a block without voxels. A `size` too large for the memory
/// gives a block of size `[0, 0, 0]`.
pub fn extract_block(volume: &Volume, origin: [i64; 3], size: [u32; 3], window: IntensityWindow) -> BlockF32 {
    let Some(mut data) = alloc_box::<f32>(size) else {
        return empty_block();
    };
    let dims = volume.dims().as_array().map(|d| d as usize);
    // Normalised intensity: v = window(raw / max). `raw` is the stored grey value, `max`
    // is the largest value of the voxel type (255 for 8 bit, 65535 for 16 bit), so that
    // v is between 0 and 1 for both. The window then stretches the range [lo, hi] to
    // [0, 1] so that scans with different grey scales can be compared.
    // Example: raw 128 of 255 is 0.502; with lo 0.2 and hi 0.6 it becomes
    // (0.502 - 0.2) / 0.4 = 0.755.
    let max = volume.voxel_type().max_value() as f32;
    if let Some(voxels) = volume.as_u8() {
        copy_box(voxels, dims, origin, size, &mut data, |raw| window.apply(raw as f32 / max));
    } else if let Some(voxels) = volume.as_u16() {
        copy_box(voxels, dims, origin, size, &mut data, |raw| window.apply(raw as f32 / max));
    }
    BlockF32 { size, data }
}

/// The box of raw values out of `voxels`; a block of size `[0, 0, 0]` when it is too large.
fn raw_box<T: Copy + Default + Send + Sync>(
    voxels: &[T],
    volume: &Volume,
    origin: [i64; 3],
    size: [u32; 3],
) -> Block<T> {
    let Some(mut data) = alloc_box::<T>(size) else {
        return Block { size: [0; 3], data: Vec::new() };
    };
    let dims = volume.dims().as_array().map(|d| d as usize);
    copy_box(voxels, dims, origin, size, &mut data, |raw| raw);
    Block { size, data }
}

/// As [`extract_block`], but the raw values (clamp to edge), without normalisation and window.
///
/// The block has the bit depth of the volume. A `size` with a 0 gives a block without voxels,
/// a `size` too large for the memory gives a block of size `[0, 0, 0]`.
pub fn extract_raw_block(volume: &Volume, origin: [i64; 3], size: [u32; 3]) -> RawBlock {
    match volume.as_u16() {
        Some(voxels) => RawBlock::U16(raw_box(voxels, volume, origin, size)),
        // A volume that is not 16 bit is 8 bit.
        None => RawBlock::U8(raw_box(volume.as_u8().unwrap_or_default(), volume, origin, size)),
    }
}

/// The float block that [`tile_input`] would give for the same voxels: raw value / max value
/// of the voxel type, then the window. This is the CPU twin of the conversion on the GPU.
///
/// The result has the size of `raw`. When there is not enough memory it has size `[0, 0, 0]`.
pub fn normalise(raw: &RawBlock, window: IntensityWindow) -> BlockF32 {
    let Some(mut data) = zeros::<f32>(raw.voxels()) else {
        log::warn!("normalise: not enough memory for {} voxels", raw.voxels());
        return empty_block();
    };
    // Normalised intensity: v = window(raw / max). `raw` is the stored grey value, `max` is
    // 255 (8 bit) or 65535 (16 bit), so v is between 0 and 1 for both. The window is
    // `IntensityWindow::apply`: clamp((v - lo) / (hi - lo), 0, 1), or a step at `lo` when
    // hi - lo is not above 1e-12. It makes scans with different grey scales comparable.
    // Example: raw 32768 of 65535 is 0.50001; with lo 0.2 and hi 0.7 it becomes
    // (0.50001 - 0.2) / 0.5 = 0.60002.
    let max = raw.max_value() as f32;
    match raw {
        RawBlock::U8(b) => {
            data.par_iter_mut().zip(&b.data).for_each(|(o, &r)| *o = window.apply(r as f32 / max));
        }
        RawBlock::U16(b) => {
            data.par_iter_mut().zip(&b.data).for_each(|(o, &r)| *o = window.apply(r as f32 / max));
        }
    }
    BlockF32 { size: raw.size(), data }
}

/// The box of one tile: `core` plus `halo` on both sides of every axis, as origin and size.
fn halo_box(core: VoxelBox, halo: [u32; 3]) -> ([i64; 3], [u32; 3]) {
    // Block around the core: starts `halo` voxels before it and is `2 * halo` longer
    // (one halo on each side). Example: core at 10, size 32, halo 4 -> start 6, size 40.
    // The extra voxels are the neighbours the filters need at the tile border.
    let mut origin = [0i64; 3];
    let mut size = [0u32; 3];
    for a in 0..3 {
        origin[a] = core.origin[a] as i64 - halo[a] as i64;
        size[a] = core.size[a].saturating_add(halo[a].saturating_mul(2));
    }
    (origin, size)
}

/// Input block for one tile: the core box plus `set.halo()` on BOTH sides of every axis
/// (always the full halo, repeated edge voxels outside the volume). Size = core.size + 2*halo.
///
/// A set with a sigma that [`compute_features`](crate::compute_features) does not accept
/// gives a block of size `[0, 0, 0]` (and `compute_features` then reports the sigma).
pub fn tile_input(volume: &Volume, core: VoxelBox, set: &FeatureSet, window: IntensityWindow) -> BlockF32 {
    if check_set(set).is_err() {
        return empty_block();
    }
    let (origin, size) = halo_box(core, set.halo());
    extract_block(volume, origin, size, window)
}

/// As [`tile_input`]: the core plus `set.halo()` on both sides of every axis, raw values.
///
/// `normalise(&tile_input_raw(volume, core, set), window)` is bit-identical to
/// `tile_input(volume, core, set, window)`. A set with a sigma that is not accepted gives a
/// block of size `[0, 0, 0]`.
pub fn tile_input_raw(volume: &Volume, core: VoxelBox, set: &FeatureSet) -> RawBlock {
    if check_set(set).is_err() {
        // A box without voxels, but of the right bit depth.
        return extract_raw_block(volume, [0; 3], [0; 3]);
    }
    let (origin, size) = halo_box(core, set.halo());
    extract_raw_block(volume, origin, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{Dims, FeatureKind, FeatureSpec, Neighbourhood};

    /// 3 x 2 x 2 volume with the values 0, 10, 20, ... in layout order.
    fn small_u8() -> Volume {
        Volume::from_u8(Dims::new(3, 2, 2), [1.0; 3], (0..12).map(|i| i * 10).collect()).unwrap()
    }

    #[test]
    fn extract_clamps_to_the_edges() {
        let v = small_u8();
        let b = extract_block(&v, [-2, -1, -1], [7, 4, 4], IntensityWindow::default());
        assert_eq!(b.size, [7, 4, 4]);
        for z in 0..4 {
            for y in 0..4 {
                for x in 0..7 {
                    let cx = (x as i64 - 2).clamp(0, 2) as u32;
                    let cy = (y as i64 - 1).clamp(0, 1) as u32;
                    let cz = (z as i64 - 1).clamp(0, 1) as u32;
                    assert_eq!(b.get(x, y, z), v.get_norm(cx, cy, cz));
                }
            }
        }
        // Far outside on every axis: the nearest corner voxel.
        let far = extract_block(&v, [1000, i64::MAX, i64::MIN], [2, 2, 2], IntensityWindow::default());
        assert!(far.data.iter().all(|&f| f == v.get_norm(2, 1, 0)));
    }

    #[test]
    fn extract_applies_the_window() {
        let v = Volume::from_u8(Dims::new(3, 1, 1), [1.0; 3], vec![0, 128, 255]).unwrap();
        let b = extract_block(&v, [0; 3], [3, 1, 1], IntensityWindow { lo: 0.2, hi: 0.6 });
        assert_eq!(b.data[0], 0.0);
        assert!((b.data[1] - (128.0 / 255.0 - 0.2) / 0.4).abs() < 1e-6);
        assert_eq!(b.data[2], 1.0);
    }

    #[test]
    fn extract_8_and_16_bit_agree() {
        let a = rvox_core::phantom::cube(12);
        let b = rvox_core::phantom::cube_u16(12);
        let w = IntensityWindow::default();
        assert_eq!(extract_block(&a, [-1; 3], [14; 3], w), extract_block(&b, [-1; 3], [14; 3], w));
        let c = Volume::from_u16(Dims::new(2, 1, 1), [1.0; 3], vec![13107, 65535]).unwrap();
        assert_eq!(extract_block(&c, [0; 3], [2, 1, 1], w).data, vec![0.2, 1.0]);
    }

    #[test]
    fn extract_empty_and_too_large() {
        let v = small_u8();
        let w = IntensityWindow::default();
        assert_eq!(extract_block(&v, [0; 3], [0, 4, 4], w).voxels(), 0);
        assert_eq!(extract_block(&v, [0; 3], [u32::MAX; 3], w).size, [0; 3]);
    }

    #[test]
    fn tile_input_adds_the_full_halo() {
        let v = small_u8();
        let w = IntensityWindow::default();
        let mut set = FeatureSet {
            version: 0,
            neighbourhood: Neighbourhood::Volume3D,
            features: vec![FeatureSpec { kind: FeatureKind::GradientMagnitude, sigma_vox: 1.0 }],
        };
        let core = VoxelBox::new([1, 0, 1], [2, 1, 1]);
        let b = tile_input(&v, core, &set, w);
        assert_eq!(b.size, [10, 9, 9]);
        assert_eq!(b, extract_block(&v, [-3, -4, -3], [10, 9, 9], w));
        set.neighbourhood = Neighbourhood::Slice2D;
        assert_eq!(tile_input(&v, core, &set, w).size, [10, 9, 1]);
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, 1e30] {
            set.features[0].sigma_vox = bad;
            assert_eq!(tile_input(&v, core, &set, w).size, [0; 3]);
        }
    }

    /// Grey values over the whole range of the type, so that every bit of a value matters.
    fn noise(dims: Dims, sixteen_bit: bool) -> Volume {
        let mut state = 11u32;
        let mut next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state >> 16
        };
        let n = dims.voxels();
        if sixteen_bit {
            let mut data: Vec<u16> = (0..n).map(|_| next() as u16).collect();
            data[..2].copy_from_slice(&[0, u16::MAX]);
            Volume::from_u16(dims, [1.0; 3], data).unwrap()
        } else {
            let mut data: Vec<u8> = (0..n).map(|_| (next() >> 8) as u8).collect();
            data[..2].copy_from_slice(&[0, u8::MAX]);
            Volume::from_u8(dims, [1.0; 3], data).unwrap()
        }
    }

    fn bits(b: &BlockF32) -> Vec<u32> {
        b.data.iter().map(|v| v.to_bits()).collect()
    }

    fn one_feature(neighbourhood: Neighbourhood) -> FeatureSet {
        FeatureSet {
            version: 0,
            neighbourhood,
            features: vec![FeatureSpec { kind: FeatureKind::GradientMagnitude, sigma_vox: 1.0 }],
        }
    }

    #[test]
    fn raw_block_of_both_depths() {
        let a = small_u8();
        let b = extract_raw_block(&a, [-1, 0, 0], [4, 1, 1]);
        assert_eq!(b, RawBlock::U8(Block { size: [4, 1, 1], data: vec![0, 0, 10, 20] }));
        assert_eq!((b.size(), b.voxels(), b.bytes(), b.max_value()), ([4, 1, 1], 4, 4, 255));
        let c = Volume::from_u16(Dims::new(2, 1, 1), [1.0; 3], vec![300, 65535]).unwrap();
        let d = extract_raw_block(&c, [0, -3, 5], [3, 1, 1]);
        assert_eq!(d, RawBlock::U16(Block { size: [3, 1, 1], data: vec![300, 65535, 65535] }));
        assert_eq!((d.size(), d.voxels(), d.bytes(), d.max_value()), ([3, 1, 1], 3, 6, 65535));
    }

    #[test]
    fn raw_block_empty_and_too_large() {
        let v = small_u8();
        let none = extract_raw_block(&v, [0; 3], [0, 4, 4]);
        assert_eq!((none.size(), none.voxels(), none.bytes()), ([0, 4, 4], 0, 0));
        let huge = extract_raw_block(&v, [0; 3], [u32::MAX; 3]);
        assert_eq!((huge.size(), huge.voxels()), ([0; 3], 0));
        let empty = normalise(&none, IntensityWindow::default());
        assert_eq!((empty.size, empty.voxels()), ([0, 4, 4], 0));
    }

    #[test]
    fn normalise_of_the_raw_tile_is_the_float_tile() {
        let windows =
            [(0.0, 1.0), (0.2, 0.7), (0.5, 0.5), (0.7, 0.2), (-1.0, 3.0), (f32::NAN, 1.0), (f32::NEG_INFINITY, 0.5)];
        for sixteen_bit in [false, true] {
            let v = noise(Dims::new(13, 9, 7), sixteen_bit);
            for n in [Neighbourhood::Slice2D, Neighbourhood::Volume3D] {
                let set = one_feature(n);
                for core in [VoxelBox::new([0; 3], [13, 9, 7]), VoxelBox::new([5, 2, 3], [3, 5, 2])] {
                    let raw = tile_input_raw(&v, core, &set);
                    for (lo, hi) in windows {
                        let w = IntensityWindow { lo, hi };
                        let want = tile_input(&v, core, &set, w);
                        let got = normalise(&raw, w);
                        assert_eq!(got.size, want.size);
                        assert_eq!(bits(&got), bits(&want), "16 bit {sixteen_bit}, {n:?}, window {lo} {hi}");
                    }
                }
            }
        }
    }

    #[test]
    fn normalise_hand_values() {
        let raw = RawBlock::U16(Block { size: [3, 1, 1], data: vec![0, 13107, 65535] });
        assert_eq!(normalise(&raw, IntensityWindow::default()).data, vec![0.0, 0.2, 1.0]);
        // A window without width is a step: above `lo` gives 1, `lo` itself gives 0.
        let raw = RawBlock::U8(Block { size: [3, 1, 1], data: vec![50, 51, 52] });
        assert_eq!(normalise(&raw, IntensityWindow { lo: 0.2, hi: 0.2 }).data, vec![0.0, 0.0, 1.0]);
    }

    #[test]
    fn raw_tile_of_a_bad_set_is_empty() {
        let mut set = one_feature(Neighbourhood::Volume3D);
        set.features[0].sigma_vox = f32::NAN;
        let core = VoxelBox::new([0; 3], [2; 3]);
        assert_eq!(tile_input_raw(&small_u8(), core, &set), RawBlock::U8(Block { size: [0; 3], data: Vec::new() }));
        let v = noise(Dims::new(3, 3, 3), true);
        assert_eq!(tile_input_raw(&v, core, &set), RawBlock::U16(Block { size: [0; 3], data: Vec::new() }));
    }
}
