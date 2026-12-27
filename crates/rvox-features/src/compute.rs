//! The features of a tile.

use crate::block::tile_input;
use crate::eigen::{eigenvalues_sym2, eigenvalues_sym3};
use crate::filter::{Field, smooth};
use crate::reduced::{block_of, enlarge, levels, reduced_input};
use rayon::prelude::*;
use rvox_core::{
    BlockF32, CancelToken, Error, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow, Result, Volume, VoxelBox,
};

/// Largest accepted sigma in voxels. Far above any useful value; it keeps the halo
/// arithmetic in range.
pub const MAX_SIGMA: f32 = 10_000.0;

/// Every sigma must be finite, above 0 and not above [`MAX_SIGMA`].
pub(crate) fn check_set(set: &FeatureSet) -> Result<()> {
    for f in &set.features {
        if !(f.sigma_vox.is_finite() && f.sigma_vox > 0.0 && f.sigma_vox <= MAX_SIGMA) {
            return Err(Error::invalid(format!(
                "feature {:?}: sigma must be above 0 and at most {MAX_SIGMA} voxels, got {}",
                f.kind, f.sigma_vox
            )));
        }
    }
    Ok(())
}

/// The box of `size` voxels that starts `off` voxels into `block`. It must fit.
fn crop(block: &BlockF32, off: [u32; 3], size: [u32; 3]) -> BlockF32 {
    let mut out = BlockF32::new(size);
    let [sx, sy, _] = size.map(|s| s as usize);
    out.data.par_chunks_mut(sx).enumerate().for_each(|(row, line)| {
        let (y, z) = ((row % sy) as u32, (row / sy) as u32);
        let start = block.index(off[0], off[1] + y, off[2] + z);
        line.copy_from_slice(&block.data[start..start + sx]);
    });
    out
}

/// Fill several output blocks of the same size at once: `value(x, y, z)` gives the value
/// of every channel at one voxel (only the first `out.len()` entries are used).
fn fill(
    out: &mut [BlockF32],
    cancel: &CancelToken,
    value: impl Fn(usize, usize, usize) -> [f32; 3] + Sync,
) -> Result<()> {
    let Some(first) = out.first() else { return Ok(()) };
    let [sx, sy, sz] = first.size.map(|s| s as usize);
    let mut rows: Vec<Vec<&mut [f32]>> = (0..sy * sz).map(|_| Vec::with_capacity(out.len())).collect();
    for block in out.iter_mut() {
        for (row, line) in block.data.chunks_mut(sx).enumerate() {
            rows[row].push(line);
        }
    }
    rows.into_par_iter().enumerate().try_for_each(|(row, mut lines)| {
        cancel.check()?;
        for x in 0..sx {
            let v = value(x, row % sy, row / sy);
            for (line, &v) in lines.iter_mut().zip(&v) {
                line[x] = v;
            }
        }
        Ok(())
    })
}

/// Features that need only the smoothed image `s = G(sigma) * input`, at the voxel `p`
/// of `s`. `dims` is 2 (x, y) or 3 (x, y, z).
fn from_smoothed(kind: FeatureKind, sigma: f32, dims: usize, s: Field<'_>, value: f32, p: [usize; 3]) -> [f32; 3] {
    // sigma^2 ("scale normalisation"): smoothing with a wider bell curve flattens the
    // image, so second derivatives get smaller. Multiplying by sigma^2 makes values of
    // different sigmas comparable, and the strongest answer then tells the size of the
    // structure.
    let s2 = sigma * sigma;
    match kind {
        // The grey value after smoothing: the local brightness with less noise.
        FeatureKind::Smoothed => [value, 0.0, 0.0],
        FeatureKind::GradientMagnitude => {
            // Edge strength = sqrt(dx^2 + dy^2 + dz^2)
            //   dx, dy, dz = first derivatives of the smoothed image (change of grey value
            //                per voxel along each axis; dz only in 3-D)
            // It is the length of the arrow that points "uphill"; the direction of the
            // edge does not matter. Example: dx = 3, dy = 4, dz = 0 gives 5.
            let sum: f32 = (0..dims).map(|a| s.first(p, a)).map(|d| d * d).sum();
            [sum.sqrt(), 0.0, 0.0]
        }
        FeatureKind::LaplacianOfGaussian => {
            // Blob measure = sigma^2 * (dxx + dyy + dzz)
            //   dxx, dyy, dzz = second derivatives of the smoothed image (dzz only in 3-D)
            // A bright round spot curves downwards in all directions, so the value is
            // strongly negative in its middle; a dark spot gives a positive value. The
            // strongest answer comes when the spot radius is about sigma * sqrt(dims).
            // Example: sigma = 2, dxx = dyy = -0.1 gives 4 * (-0.2) = -0.8.
            let sum: f32 = (0..dims).map(|a| s.second(p, a)).sum();
            [s2 * sum, 0.0, 0.0]
        }
        FeatureKind::HessianEigenvalues => {
            // Hessian matrix: all second derivatives of the smoothed image,
            //   H = [[dxx, dxy, dxz], [dxy, dyy, dyz], [dxz, dyz, dzz]]
            // Its eigenvalues are the curvatures along the three natural directions of
            // the local shape; each is multiplied by sigma^2 (see above). For bright
            // structures: one strongly negative value = plate, two = ridge or tube,
            // three = blob.
            // Example: f = x^2 + 2*y^2 has dxx = 2, dyy = 4, so sigma^2 * (4, 2, 0).
            if dims == 2 {
                let [l1, l2] = eigenvalues_sym2(s.second(p, 0), s.mixed(p, 0, 1), s.second(p, 1));
                [s2 * l1, s2 * l2, 0.0]
            } else {
                let h = [s.second(p, 0), s.second(p, 1), s.second(p, 2), s.mixed(p, 0, 1), s.mixed(p, 0, 2), s.mixed(p, 1, 2)];
                eigenvalues_sym3(h).map(|l| s2 * l)
            }
        }
        // Computed in `structure_tensor`.
        FeatureKind::StructureTensorEigenvalues => [0.0; 3],
    }
}

/// Eigenvalues of the structure tensor into `out` (2 or 3 blocks of the core size).
/// `sub` is the core plus `spec.halo()` on the filtered axes; `off` is that halo.
///
/// Structure tensor: `T = G(sigma) * (g_a * g_b)` for every pair of axes a, b.
///   g_a = first derivative along axis a of `G(inner) * input`,
///         inner = max(sigma / 2, 0.5) (a small smoothing against noise)
///   G(sigma) * ... = the products are averaged over the neighbourhood with a bell curve
/// Why: the products keep the direction of edges but not their sign, so the average says
/// which directions have edges nearby. One large eigenvalue = edges in one direction
/// (a flat surface or stripes); several large ones = corners or grainy texture; all near
/// 0 = flat area. Example: a ramp f = 0.5*x has g = (0.5, 0, 0) everywhere, so the
/// eigenvalues are 0.25, 0, 0.
fn structure_tensor(
    sub: BlockF32,
    spec: FeatureSpec,
    off: [u32; 3],
    three_d: bool,
    out: &mut [BlockF32],
    cancel: &CancelToken,
) -> Result<()> {
    let core = out[0].size;
    let smoothed = smooth(sub, spec.inner_sigma(), three_d, cancel)?;
    let g = Field::new(&smoothed);
    let [sx, sy, _] = smoothed.size.map(|s| s as usize);
    // The entries of the symmetric matrix, in the order of `eigenvalues_sym3`
    // (xx, yy, zz, xy, xz, yz); in 2-D the order xx, yy, xy.
    let pairs: &[(usize, usize)] =
        if three_d { &[(0, 0), (1, 1), (2, 2), (0, 1), (0, 2), (1, 2)] } else { &[(0, 0), (1, 1), (0, 1)] };
    // One product at a time, so that only one full-size product block exists at once.
    let mut entries = Vec::with_capacity(pairs.len());
    for &(a, b) in pairs {
        let mut product = BlockF32::new(smoothed.size);
        product.data.par_chunks_mut(sx).enumerate().try_for_each(|(row, line)| {
            cancel.check()?;
            for (x, o) in line.iter_mut().enumerate() {
                let p = [x, row % sy, row / sy];
                *o = g.first(p, a) * g.first(p, b);
            }
            Ok::<(), Error>(())
        })?;
        let mean = smooth(product, spec.sigma_vox, three_d, cancel)?;
        entries.push(crop(&mean, off, core));
    }
    let [cx, cy, _] = core.map(|s| s as usize);
    fill(out, cancel, |x, y, z| {
        let i = x + cx * (y + cy * z);
        if three_d {
            eigenvalues_sym3(std::array::from_fn(|k| entries[k].data[i]))
        } else {
            let [l1, l2] = eigenvalues_sym2(entries[0].data[i], entries[2].data[i], entries[1].data[i]);
            [l1, l2, 0.0]
        }
    })
}

/// All channels of `set` for the core of `input`. `input` is a block made by `tile_input`
/// (core + halo on each side, halo = set.halo()). Returns one block per channel, each of size
/// input.size - 2*halo, in the channel order of the contract. Err when the input is smaller
/// than 2*halo + 1 on an axis, when a sigma is not finite or <= 0, or when cancelled.
///
/// Err also when a sigma is above [`MAX_SIGMA`] or when `input.data` does not have the
/// length that `input.size` says. A set without features gives no blocks.
pub fn compute_features(input: &BlockF32, set: &FeatureSet, cancel: &CancelToken) -> Result<Vec<BlockF32>> {
    check_set(set)?;
    // Such a set needs the volume ([`compute_region`]): never compute it the old way.
    if set.is_reduced() {
        return Err(Error::invalid("this feature set uses a reduced copy of the volume: compute it from the volume"));
    }
    cancel.check()?;
    let [nx, ny, nz] = input.size.map(|s| s as usize);
    if nx.checked_mul(ny).and_then(|n| n.checked_mul(nz)) != Some(input.data.len()) {
        return Err(Error::invalid(format!("input block {:?} has {} values", input.size, input.data.len())));
    }
    let halo = set.halo();
    // Core size = input size - 2 * halo (one halo is cut off on each side).
    // Example: an input of 40 voxels with halo 4 has a core of 32.
    let mut core = [0u32; 3];
    for a in 0..3 {
        if (input.size[a] as u64) < 2 * halo[a] as u64 + 1 {
            return Err(Error::invalid(format!(
                "input block {:?} is too small for a halo of {halo:?} voxels on each side",
                input.size
            )));
        }
        core[a] = input.size[a] - 2 * halo[a];
    }

    let n = set.neighbourhood;
    let dims = n.dimensions();
    let three_d = dims == 3;
    let mut out: Vec<BlockF32> = (0..set.channels()).map(|_| BlockF32::new(core)).collect();

    // Give every feature its own slice of the output channels, in list order.
    let mut jobs: Vec<(FeatureSpec, &mut [BlockF32])> = Vec::with_capacity(set.features.len());
    let mut rest = out.as_mut_slice();
    for &spec in &set.features {
        let (mine, tail) = rest.split_at_mut(spec.kind.channels(n));
        jobs.push((spec, mine));
        rest = tail;
    }

    // Features with the same sigma share one smoothed image. Each step works on the core
    // plus only the halo it needs; this gives the same values as the whole input block,
    // because no voxel further away takes part in a core value.
    let cut = |h: u32| {
        let off = [h, h, if three_d { h } else { 0 }];
        let mut start = [0u32; 3];
        let mut size = [0u32; 3];
        for a in 0..3 {
            start[a] = halo[a] - off[a];
            size[a] = core[a] + 2 * off[a];
        }
        (crop(input, start, size), off)
    };
    let shares = |a: &FeatureSpec, b: &FeatureSpec| a.sigma_vox == b.sigma_vox;
    let plain = |s: &FeatureSpec| s.kind != FeatureKind::StructureTensorEigenvalues;

    for i in 0..jobs.len() {
        cancel.check()?;
        let spec = jobs[i].0;
        if !plain(&spec) {
            let (sub, off) = cut(spec.halo());
            structure_tensor(sub, spec, off, three_d, jobs[i].1, cancel)?;
            continue;
        }
        if jobs[..i].iter().any(|(s, _)| plain(s) && shares(s, &spec)) {
            continue; // done together with the earlier feature of this sigma
        }
        let same = |s: &FeatureSpec| plain(s) && shares(s, &spec);
        let h = jobs.iter().filter(|(s, _)| same(s)).map(|(s, _)| s.halo()).max().unwrap_or(0);
        let (sub, off) = cut(h);
        let smoothed = smooth(sub, spec.sigma_vox, three_d, cancel)?;
        let s = Field::new(&smoothed);
        let off = off.map(|v| v as usize);
        for (other, target) in jobs[i..].iter_mut() {
            if !same(other) {
                continue;
            }
            let kind = other.kind;
            fill(target, cancel, |x, y, z| {
                let p = [x + off[0], y + off[1], z + off[2]];
                let value = smoothed.data[smoothed.index(p[0] as u32, p[1] as u32, p[2] as u32)];
                from_smoothed(kind, spec.sigma_vox, dims, s, value, p)
            })?;
        }
    }
    Ok(out)
}

/// The features of one region of a volume: tile_input + compute_features, and for large
/// scales of a set of version 1 the features on a reduced copy (see [`crate::reduced`]).
///
/// The region should lie inside the volume; voxels past it repeat the edge voxels (with a
/// reduced copy the enlargement keeps to the edge of the copy). An empty region is an error.
pub fn compute_region(
    volume: &Volume,
    region: VoxelBox,
    set: &FeatureSet,
    window: IntensityWindow,
    cancel: &CancelToken,
) -> Result<Vec<BlockF32>> {
    check_set(set)?;
    cancel.check()?;
    if region.is_empty() {
        return Err(Error::invalid(format!("region {region:?} is empty")));
    }
    let too_large = || Error::invalid(format!("region {region:?} is too large for the memory"));
    if !set.is_reduced() {
        let plain = FeatureSet { version: 0, ..set.clone() };
        let input = tile_input(volume, region, &plain, window);
        if input.data.is_empty() {
            return Err(too_large());
        }
        return compute_features(&input, &plain, cancel);
    }
    let mut out: Vec<BlockF32> = (0..set.channels()).map(|_| block_of(region)).collect();
    for level in levels(set) {
        cancel.check()?;
        if level.factor == 1 {
            let input = tile_input(volume, region, &level.set, window);
            if input.data.is_empty() {
                return Err(too_large());
            }
            for (channel, block) in level.channels.iter().zip(compute_features(&input, &level.set, cancel)?) {
                out[*channel] = block;
            }
        } else {
            let r = reduced_input(volume, region, level, window);
            if r.input.data.is_empty() {
                return Err(too_large());
            }
            let blocks = compute_features(&r.input, &r.level.set, cancel)?;
            for ((&channel, &gain), block) in r.level.channels.iter().zip(&r.level.gain).zip(&blocks) {
                enlarge(block, r.core, r.copy, region, r.factor, gain, &mut out[channel]);
            }
        }
    }
    Ok(out)
}
