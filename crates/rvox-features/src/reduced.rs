//! Large scales on a reduced copy of the volume (feature sets of version 1 and later; the
//! definition is in `rvox_core::analysis`, "Large scales on a reduced copy").
//!
//! A set is split into [`Level`]s: one for each reduction factor. The features of a level are
//! computed with the ordinary code on a block of the reduced copy, then enlarged to the
//! voxels of the core. Every value depends only on the volume and the position of the voxel,
//! so a region that is cut into tiles gives the same numbers as the whole region. The CPU and
//! the graphics card share this split, the reduced copy and the positions.

use crate::block::{RawBlock, tile_input_raw};
use crate::compute::check_set;
use rayon::prelude::*;
use rvox_core::{Block, BlockF32, Dims, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow, Result, Volume, VoxelBox};

/// The features of a set that are computed with one reduction factor.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    /// 1 = the full volume.
    pub factor: u32,
    /// The features of this level, with their scale on the copy (version 0: a plain set).
    pub set: FeatureSet,
    /// The channel of the whole set for each channel of `set`.
    pub channels: Vec<usize>,
    /// Factor of each channel of `set` that turns its value into units of the full volume.
    pub gain: Vec<f32>,
}

/// The sigma on the reduced copy: `sqrt(sigma^2 - (f^2 - 1) / 12 - f^2 / 6) / f`. The mean
/// over `f` voxels has the variance `(f^2 - 1) / 12`, the linear enlargement `f^2 / 6`;
/// the Gaussian on the copy adds the rest, so that the whole width stays `sigma`. Example:
/// sigma 8 and factor 2 give `sqrt(64 - 0.25 - 0.667) / 2 = 3.97`.
fn reduced_sigma(sigma: f32, factor: u32) -> f32 {
    let f = f64::from(factor);
    let s = f64::from(sigma);
    let own = (f * f - 1.0) / 12.0 + f * f / 6.0;
    ((s * s - own).max(0.0).sqrt() / f) as f32
}

/// The factor that turns a value measured per reduced voxel into units of the full volume.
fn gain(spec: FeatureSpec, factor: u32) -> f32 {
    if factor == 1 {
        return 1.0;
    }
    let f = factor as f32;
    match spec.kind {
        FeatureKind::Smoothed => 1.0,
        // A slope per reduced voxel is `f` times the slope per full voxel.
        FeatureKind::GradientMagnitude => 1.0 / f,
        // Computed on the copy as `sigma_r^2 * curvature per reduced voxel^2`; wanted is
        // `sigma^2 * curvature per full voxel^2`.
        FeatureKind::LaplacianOfGaussian | FeatureKind::HessianEigenvalues => {
            let sr = reduced_sigma(spec.sigma_vox, factor);
            (spec.sigma_vox / (sr * f)).powi(2)
        }
        // Products of two slopes.
        FeatureKind::StructureTensorEigenvalues => 1.0 / (f * f),
    }
}

/// The levels of a set: the full volume first (when a feature uses it), then the reduced
/// copies, the smallest factor first. Features keep their order inside a level.
pub fn levels(set: &FeatureSet) -> Vec<Level> {
    let mut out: Vec<Level> = Vec::new();
    let mut channel = 0;
    for &spec in &set.features {
        let factor = spec.reduction(set.version);
        let n = spec.kind.channels(set.neighbourhood);
        let at = match out.iter().position(|l| l.factor == factor) {
            Some(i) => i,
            None => {
                let plain = FeatureSet { version: 0, neighbourhood: set.neighbourhood, features: Vec::new() };
                out.push(Level { factor, set: plain, channels: Vec::new(), gain: Vec::new() });
                out.len() - 1
            }
        };
        let level = &mut out[at];
        let sigma_vox = if factor == 1 { spec.sigma_vox } else { reduced_sigma(spec.sigma_vox, factor) };
        level.set.features.push(FeatureSpec { kind: spec.kind, sigma_vox });
        level.channels.extend(channel..channel + n);
        level.gain.extend(std::iter::repeat_n(gain(spec, factor), n));
        channel += n;
    }
    out.sort_by_key(|l| l.factor);
    out
}

/// The factor on each axis: z is not reduced in 2-D.
pub fn factors(set: &FeatureSet, factor: u32) -> [u32; 3] {
    let z = if set.neighbourhood.dimensions() == 3 { factor } else { 1 };
    [factor, factor, z]
}

/// Voxels of the reduced copy on each axis: `ceil(n / f)`.
pub fn reduced_dims(volume: &Volume, factor: [u32; 3]) -> [u32; 3] {
    reduced_dims_of(volume.dims(), factor)
}

/// [`reduced_dims`] for a volume of this size.
pub fn reduced_dims_of(dims: Dims, factor: [u32; 3]) -> [u32; 3] {
    let d = dims.as_array();
    [0, 1, 2].map(|a| d[a].div_ceil(factor[a]).max(1))
}

/// The box of the reduced copy whose values the enlargement reads for the voxels of `core`.
///
/// Formula: voxel `x` of the full volume lies at `u = (x + 0.5) / f - 0.5` of the copy, and
/// the value is read from `floor(u)` and `floor(u) + 1`, kept inside the copy. Example, f = 4:
/// the voxels 10 to 17 lie at 2.125 to 3.875 of the copy, so the box is 2 to 4.
pub fn reduced_core(volume: &Volume, core: VoxelBox, factor: [u32; 3]) -> VoxelBox {
    reduced_core_of(volume.dims(), core, factor)
}

/// [`reduced_core`] for a volume of this size.
pub fn reduced_core_of(dims: Dims, core: VoxelBox, factor: [u32; 3]) -> VoxelBox {
    let dims = reduced_dims_of(dims, factor);
    let mut origin = [0u32; 3];
    let mut size = [0u32; 3];
    for a in 0..3 {
        let f = f64::from(factor[a]);
        let at = |x: f64| ((x + 0.5) / f - 0.5).floor() as i64;
        let last = i64::from(dims[a]) - 1;
        let first = at(f64::from(core.origin[a])).clamp(0, last);
        // The linear interpolation of a factor of 1 reads the voxel itself only.
        let step = i64::from(factor[a] > 1);
        let end = (at(f64::from(core.origin[a]) + f64::from(core.size[a].max(1)) - 1.0) + step).clamp(first, last);
        origin[a] = first as u32;
        size[a] = (end - first + 1) as u32;
    }
    VoxelBox::new(origin, size)
}

/// The voxels that the features of `core` read, as a box whose faces lie on the blocks of the
/// reduced copies of the set, or on the faces of the volume. The features computed on this box
/// alone, as if it were a whole volume, are those of the volume, bit for bit. (For images that
/// exist for a part of a scan only.)
pub fn input_box(dims: Dims, core: VoxelBox, set: &FeatureSet) -> VoxelBox {
    let end = dims.as_array().map(i64::from);
    let core_end = core.end();
    let mut low = core.origin.map(i64::from);
    let mut high = core_end.map(i64::from);
    let mut step = [1i64; 3];
    for level in levels(set) {
        let factor = factors(&level.set, level.factor);
        // With a factor of 1 this is the core itself.
        let inner = reduced_core_of(dims, core, factor);
        let halo = level.set.halo();
        for a in 0..3 {
            let f = i64::from(factor[a]);
            let halo = i64::from(halo[a]);
            low[a] = low[a].min((i64::from(inner.origin[a]) - halo) * f);
            high[a] = high[a].max((i64::from(inner.end()[a]) + halo) * f);
            // The factors are powers of 2, so the largest one is a multiple of the others.
            step[a] = step[a].max(f);
        }
    }
    let low = [0, 1, 2].map(|a| (low[a].max(0) / step[a] * step[a]) as u32);
    let high = [0, 1, 2].map(|a| ((high[a] + step[a] - 1) / step[a] * step[a]).min(end[a]) as u32);
    VoxelBox::new(low, [0, 1, 2].map(|a| high[a] - low[a]))
}

/// A block of the reduced copy: `size` voxels of the copy from `origin` (in voxels of the
/// copy; it may reach past the copy, where the nearest voxel of the copy is repeated). Each
/// value is the mean of the input values, after the window, of its `f` voxels on each axis.
pub fn reduced_block(volume: &Volume, origin: [i64; 3], size: [u32; 3], factor: [u32; 3], window: IntensityWindow) -> BlockF32 {
    let empty = BlockF32 { size: [0; 3], data: Vec::new() };
    let total = size.iter().try_fold(1usize, |n, &s| n.checked_mul(s as usize));
    let mut data: Vec<f32> = Vec::new();
    let Some(total) = total.filter(|&t| data.try_reserve_exact(t).is_ok()) else {
        log::warn!("not enough memory for a reduced block of {size:?} voxels");
        return empty;
    };
    data.resize(total, 0.0);
    let dims = volume.dims().as_array().map(|d| d as usize);
    let reduced = reduced_dims(volume, factor);
    // For each place of the block, the full voxels of its copy voxel (clamped to the edge).
    let voxels = |a: usize, i: usize| -> Vec<usize> {
        let at = origin[a].saturating_add(i as i64).clamp(0, i64::from(reduced[a]) - 1) as usize;
        let f = factor[a] as usize;
        (at * f..at * f + f).map(|v| v.min(dims[a] - 1)).collect()
    };
    let [sx, sy, sz] = size.map(|s| s as usize);
    if total == 0 {
        return BlockF32 { size, data };
    }
    let xs: Vec<Vec<usize>> = (0..sx).map(|i| voxels(0, i)).collect();
    let ys: Vec<Vec<usize>> = (0..sy).map(|i| voxels(1, i)).collect();
    let zs: Vec<Vec<usize>> = (0..sz).map(|i| voxels(2, i)).collect();
    let max = volume.voxel_type().max_value() as f32;
    let count = (factor[0] * factor[1] * factor[2]) as f32;
    let value = |raw: f32| window.apply(raw / max);
    // Formula: mean = sum of window(raw / max) over the block / number of voxels of the block.
    let mean = |read: &(dyn Fn(usize) -> f32 + Sync), row: usize, line: &mut [f32]| {
        let (ys, zs) = (&ys[row % sy], &zs[row / sy]);
        for (o, xs) in line.iter_mut().zip(&xs) {
            let mut sum = 0.0f32;
            for &z in zs {
                for &y in ys {
                    let start = dims[0] * (y + dims[1] * z);
                    for &x in xs {
                        sum += value(read(start + x));
                    }
                }
            }
            *o = sum / count;
        }
    };
    if let Some(v) = volume.as_u16() {
        data.par_chunks_mut(sx).enumerate().for_each(|(row, line)| mean(&|i| f32::from(v[i]), row, line));
    } else {
        let v = volume.as_u8().unwrap_or_default();
        data.par_chunks_mut(sx).enumerate().for_each(|(row, line)| mean(&|i| f32::from(v[i]), row, line));
    }
    BlockF32 { size, data }
}

/// The input of one level: the box of the reduced copy that the enlargement reads, and that
/// box plus the halo of the level.
#[derive(Clone, Debug, PartialEq)]
pub struct ReducedInput {
    pub level: Level,
    /// Factor on each axis.
    pub factor: [u32; 3],
    /// Box of the reduced copy whose features are enlarged.
    pub core: VoxelBox,
    /// Voxels of the copy on each axis.
    pub copy: [u32; 3],
    /// `core` plus `level.set.halo()` on each side.
    pub input: BlockF32,
}

/// Everything that the features of one tile are computed from.
#[derive(Clone, Debug, PartialEq)]
pub struct TileLevels {
    pub core: VoxelBox,
    /// The level on the full volume: the raw tile (core plus its halo).
    pub full: Option<(Level, RawBlock)>,
    pub reduced: Vec<ReducedInput>,
}

/// The input block of the reduced level `level` for `core`.
pub(crate) fn reduced_input(volume: &Volume, core: VoxelBox, level: Level, window: IntensityWindow) -> ReducedInput {
    let factor = factors(&level.set, level.factor);
    let copy = reduced_dims(volume, factor);
    let inner = reduced_core(volume, core, factor);
    let halo = level.set.halo();
    let origin = [0, 1, 2].map(|a| i64::from(inner.origin[a]) - i64::from(halo[a]));
    let size = [0, 1, 2].map(|a| inner.size[a].saturating_add(halo[a].saturating_mul(2)));
    let input = reduced_block(volume, origin, size, factor, window);
    ReducedInput { level, factor, core: inner, copy, input }
}

/// The inputs of the features of the tile `core` (inside the volume), for the graphics card.
pub fn tile_levels(volume: &Volume, core: VoxelBox, set: &FeatureSet, window: IntensityWindow) -> Result<TileLevels> {
    check_set(set)?;
    let mut full = None;
    let mut reduced = Vec::new();
    for level in levels(set) {
        if level.factor == 1 {
            let raw = tile_input_raw(volume, core, &level.set);
            full = Some((level, raw));
        } else {
            reduced.push(reduced_input(volume, core, level, window));
        }
    }
    Ok(TileLevels { core, full, reduced })
}

/// Largest input block of any level of a tile of `tile` voxels, in voxels. For planning the
/// size of tiles against the memory.
pub fn largest_input(set: &FeatureSet, tile: [u32; 3]) -> u128 {
    levels(set)
        .iter()
        .map(|level| {
            let factor = factors(&level.set, level.factor);
            let halo = level.set.halo();
            (0..3)
                .map(|a| {
                    // A tile of t voxels reads at most ceil(t / f) + 2 voxels of the copy.
                    let inner = if level.factor > 1 && factor[a] > 1 { tile[a].div_ceil(factor[a]) + 2 } else { tile[a] };
                    u128::from(inner) + 2 * u128::from(halo[a])
                })
                .product::<u128>()
        })
        .max()
        .unwrap_or(0)
}

/// Enlarge the values `coarse` of one channel (a block of the box `inner` of the copy) to the
/// voxels of `core`, times `gain`, into `out`.
///
/// Formula, on each axis: `u = (x + 0.5) / f - 0.5`, `i = floor(u)`, `t = u - i`, and the
/// value is `(1 - t) * c[i] + t * c[i + 1]` with `i` and `i + 1` kept inside the copy. The
/// graphics card shader computes the same.
pub(crate) fn enlarge(coarse: &BlockF32, inner: VoxelBox, copy: [u32; 3], core: VoxelBox, factor: [u32; 3], gain: f32, out: &mut BlockF32) {
    // For each voxel of the core on one axis: the two places in `coarse` and the share of
    // the second one.
    let places = |a: usize| -> Vec<(usize, usize, f32)> {
        (0..core.size[a])
            .map(|k| {
                let u = ((core.origin[a] + k) as f32 + 0.5) / factor[a] as f32 - 0.5;
                let i = u.floor() as i64;
                let t = u - i as f32;
                let local = |v: i64| (v.clamp(0, i64::from(copy[a]) - 1) - i64::from(inner.origin[a])).clamp(0, i64::from(inner.size[a]) - 1) as usize;
                (local(i), local(i + 1), t)
            })
            .collect()
    };
    let (xs, ys, zs) = (places(0), places(1), places(2));
    let (cx, cy) = (inner.size[0] as usize, inner.size[1] as usize);
    let sx = core.size[0] as usize;
    let sy = core.size[1] as usize;
    let at = |x: usize, y: usize, z: usize| coarse.data[x + cx * (y + cy * z)];
    out.data.par_chunks_mut(sx).enumerate().for_each(|(row, line)| {
        let (y0, y1, ty) = ys[row % sy];
        let (z0, z1, tz) = zs[row / sy];
        for (o, &(x0, x1, tx)) in line.iter_mut().zip(&xs) {
            let along_x = |y, z| at(x0, y, z) * (1.0 - tx) + at(x1, y, z) * tx;
            let near = along_x(y0, z0) * (1.0 - ty) + along_x(y1, z0) * ty;
            let far = along_x(y0, z1) * (1.0 - ty) + along_x(y1, z1) * ty;
            *o = gain * (near * (1.0 - tz) + far * tz);
        }
    });
}

/// An empty block of the size of `core`.
pub(crate) fn block_of(core: VoxelBox) -> BlockF32 {
    Block::new(core.size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{FEATURE_VERSION, Neighbourhood};

    fn spec(kind: FeatureKind, sigma_vox: f32) -> FeatureSpec {
        FeatureSpec { kind, sigma_vox }
    }

    #[test]
    fn only_large_scales_of_new_sets_are_reduced() {
        let factor = |s, v| spec(FeatureKind::Smoothed, s).reduction(v);
        assert_eq!([0.3, 2.0, 4.0, 4.01, 8.0, 8.1, 16.0, 64.0, 1000.0].map(|s| factor(s, 1)), [1, 1, 1, 2, 2, 4, 4, 16, 16]);
        assert_eq!(factor(64.0, 0), 1, "a stored old set keeps the full volume");
        assert_eq!(factor(f32::NAN, 1), 1);
    }

    #[test]
    fn levels_keep_the_channel_of_every_feature() {
        let set = FeatureSet {
            version: FEATURE_VERSION,
            neighbourhood: Neighbourhood::Volume3D,
            features: vec![
                spec(FeatureKind::Smoothed, 16.0),
                spec(FeatureKind::HessianEigenvalues, 1.0),
                spec(FeatureKind::GradientMagnitude, 8.0),
                spec(FeatureKind::Smoothed, 2.0),
            ],
        };
        let l = levels(&set);
        assert_eq!(l.iter().map(|l| l.factor).collect::<Vec<_>>(), [1, 2, 4]);
        assert_eq!(l[0].channels, [1, 2, 3, 5]);
        assert_eq!((l[1].channels.clone(), l[2].channels.clone()), (vec![4], vec![0]));
        assert_eq!(l[1].gain, [0.5]);
        assert!(l.iter().all(|l| l.set.version == 0 && !l.set.is_reduced()));
        let sigma = l[1].set.features[0].sigma_vox;
        assert!((sigma - (64.0f32 - 0.25 - 4.0 / 6.0).sqrt() / 2.0).abs() < 1e-6, "{sigma}");
        // A set of version 0 is one level with the set itself.
        let old = FeatureSet { version: 0, ..set.clone() };
        assert_eq!(levels(&old)[0].set, old);
        assert_eq!(levels(&old).len(), 1);
    }

    #[test]
    fn a_box_of_the_volume_is_enough_for_its_core() {
        let dims = Dims::new(61, 57, 50);
        let volume = rvox_core::phantom::cube(64);
        let of = |b: VoxelBox| {
            let v = volume.as_u8().unwrap();
            let line = |y: u32, z: u32| (b.origin[0]..b.end()[0]).map(move |x| v[(x + 64 * (y + 64 * z)) as usize]);
            let data = (b.origin[2]..b.end()[2]).flat_map(|z| (b.origin[1]..b.end()[1]).flat_map(move |y| line(y, z))).collect();
            Volume::from_u8(Dims::new(b.size[0], b.size[1], b.size[2]), [1.0; 3], data).unwrap()
        };
        let whole = of(VoxelBox::of_dims(dims));
        let cancel = rvox_core::CancelToken::new();
        for neighbourhood in [Neighbourhood::Volume3D, Neighbourhood::Slice2D] {
            let features = [1.0, 6.0, 9.0].map(|s| spec(FeatureKind::Smoothed, s)).to_vec();
            let set = FeatureSet { version: FEATURE_VERSION, neighbourhood, features };
            for core in [VoxelBox::new([30, 28, 27], [5, 3, 1]), VoxelBox::new([0, 50, 3], [2, 7, 4]), VoxelBox::new([59, 0, 49], [2, 1, 1])] {
                let at = input_box(dims, core, &set);
                if core.origin[0] == 30 && neighbourhood == Neighbourhood::Slice2D {
                    assert_eq!((at.origin[2], at.size[2]), (27, 1), "a slice needs its own slice only");
                }
                let inner = VoxelBox::new([0, 1, 2].map(|a| core.origin[a] - at.origin[a]), core.size);
                let w = IntensityWindow::default();
                let want = crate::compute_region(&whole, core, &set, w, &cancel).unwrap();
                let got = crate::compute_region(&of(at), inner, &set, w, &cancel).unwrap();
                assert_eq!(got, want, "{neighbourhood:?} {core:?} in {at:?}");
            }
        }
    }

    #[test]
    fn the_copy_is_the_mean_of_the_blocks() {
        // 5 x 2 x 1: the last copy voxel of x repeats the last value.
        let v = Volume::from_u8(Dims::new(5, 2, 1), [1.0; 3], vec![0, 10, 20, 30, 40, 100, 110, 120, 130, 140]).unwrap();
        let b = reduced_block(&v, [0, 0, 0], [3, 1, 1], [2, 2, 1], IntensityWindow::default());
        let want = [55.0, 75.0, 90.0].map(|g: f32| g / 255.0);
        for (got, want) in b.data.iter().zip(want) {
            assert!((got - want).abs() < 1e-6, "{:?}", b.data);
        }
        // Past the copy: its edge.
        let past = reduced_block(&v, [-2, 0, 0], [7, 1, 1], [2, 2, 1], IntensityWindow::default());
        assert_eq!(past.data[0], b.data[0]);
        assert_eq!(past.data[6], b.data[2]);
        assert_eq!(reduced_core(&v, VoxelBox::new([0, 0, 0], [5, 2, 1]), [2, 2, 1]), VoxelBox::new([0, 0, 0], [3, 1, 1]));
    }
}
