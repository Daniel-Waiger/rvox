//! Cutting blocks of normalised intensities out of a volume.

use crate::compute::check_set;
use rayon::prelude::*;
use rvox_core::{BlockF32, FeatureSet, IntensityWindow, Volume, VoxelBox};

/// An empty block, used when a requested block cannot be made.
fn empty_block() -> BlockF32 {
    BlockF32 { size: [0; 3], data: Vec::new() }
}

/// Voxels of `volume` as f32: raw value / max value of the voxel type, then `window.apply`.
/// The box starts at `origin` (may be negative or reach past the volume) and has `size`.
/// A voxel outside the volume takes the value of the nearest voxel inside (clamp to edge).
///
/// A `size` with a 0 gives a block without voxels. A `size` too large for the memory
/// gives a block of size `[0, 0, 0]`.
pub fn extract_block(volume: &Volume, origin: [i64; 3], size: [u32; 3], window: IntensityWindow) -> BlockF32 {
    let [sx, sy, sz] = size.map(|s| s as usize);
    let Some(total) = sx.checked_mul(sy).and_then(|n| n.checked_mul(sz)) else {
        log::warn!("extract_block: block {size:?} is too large");
        return empty_block();
    };
    let mut data: Vec<f32> = Vec::new();
    if data.try_reserve_exact(total).is_err() {
        log::warn!("extract_block: not enough memory for block {size:?}");
        return empty_block();
    }
    data.resize(total, 0.0);
    if total == 0 {
        return BlockF32 { size, data };
    }

    let dims = volume.dims().as_array().map(|d| d as usize);
    // Clamp to edge: a position left of the volume reads the first voxel, a position
    // right of it reads the last one. Example with 5 voxels (0..=4): -2 -> 0, 7 -> 4.
    let clamp = |axis: usize, i: usize| origin[axis].saturating_add(i as i64).clamp(0, dims[axis] as i64 - 1) as usize;
    let xs: Vec<usize> = (0..sx).map(|i| clamp(0, i)).collect();

    // Normalised intensity: v = window(raw / max). `raw` is the stored grey value, `max`
    // is the largest value of the voxel type (255 for 8 bit, 65535 for 16 bit), so that
    // v is between 0 and 1 for both. The window then stretches the range [lo, hi] to
    // [0, 1] so that scans with different grey scales can be compared.
    // Example: raw 128 of 255 is 0.502; with lo 0.2 and hi 0.6 it becomes
    // (0.502 - 0.2) / 0.4 = 0.755.
    let max = volume.voxel_type().max_value() as f32;
    let (bytes, words) = (volume.as_u8(), volume.as_u16());
    data.par_chunks_mut(sx).enumerate().for_each(|(row, out)| {
        let start = dims[0] * (clamp(1, row % sy) + dims[1] * clamp(2, row / sy));
        if let Some(voxels) = bytes {
            let line = &voxels[start..start + dims[0]];
            for (o, &x) in out.iter_mut().zip(&xs) {
                *o = window.apply(line[x] as f32 / max);
            }
        } else if let Some(voxels) = words {
            let line = &voxels[start..start + dims[0]];
            for (o, &x) in out.iter_mut().zip(&xs) {
                *o = window.apply(line[x] as f32 / max);
            }
        }
    });
    BlockF32 { size, data }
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
    let halo = set.halo();
    // Block around the core: starts `halo` voxels before it and is `2 * halo` longer
    // (one halo on each side). Example: core at 10, size 32, halo 4 -> start 6, size 40.
    // The extra voxels are the neighbours the filters need at the tile border.
    let mut origin = [0i64; 3];
    let mut size = [0u32; 3];
    for a in 0..3 {
        origin[a] = core.origin[a] as i64 - halo[a] as i64;
        size[a] = core.size[a].saturating_add(2 * halo[a]);
    }
    extract_block(volume, origin, size, window)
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
}
