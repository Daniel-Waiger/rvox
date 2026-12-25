//! "Find all like these": blob detection tuned by the selected examples.

use crate::region::Region;
use crate::view::Voxels;
use rayon::prelude::*;
use rvox_core::{CancelToken, Error, Result, Volume, VoxelBox, gaussian_radius};
use std::collections::HashMap;

/// Largest typical example radius accepted, voxels (limits memory and time).
const MAX_RADIUS: f64 = 128.0;
/// The search box is worked through in cubes of at least this edge length.
const TILE: u32 = 96;

/// Where and how strictly to search.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FindOptions {
    /// Where to look (volume coordinates).
    pub search: VoxelBox,
    /// 0..1 relative to the weakest example (default 0.5).
    pub min_score: f32,
    pub max_results: usize,
}

impl FindOptions {
    /// The default strictness (0.5) and result limit (100 000) for a search box.
    pub fn new(search: VoxelBox) -> Self {
        Self { search, min_score: 0.5, max_results: 100_000 }
    }
}

/// One object found by [`find_similar`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    /// Centre of the blob.
    pub voxel: [u32; 3],
    /// Blob strength relative to the weakest example, at most 1.
    pub score: f32,
    /// Raw value at the centre.
    pub value: u32,
}

/// A voxel that passed the tests of one tile.
#[derive(Clone, Copy)]
struct Peak {
    voxel: [u32; 3],
    response: f32,
    value: u32,
}

fn zeros(n: usize) -> Result<Vec<f32>> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).map_err(|_| Error::other("not enough memory to search for similar objects; use a smaller search box"))?;
    v.resize(n, 0.0);
    Ok(v)
}

/// Gaussian weights for a blur of width `sigma`.
fn weights(sigma: f64) -> Vec<f32> {
    let r = gaussian_radius(sigma as f32) as i64;
    // Weight of the neighbour i voxels away = exp(-i^2 / (2 sigma^2)); all weights are divided
    // by their sum so that they add up to 1. Near voxels count more than far ones; sigma says
    // how far the blur reaches. Example, sigma = 1: the neighbour 1 voxel away counts 0.61 as
    // much as the voxel itself, 2 voxels away 0.14, and beyond 3 voxels nothing.
    let w: Vec<f64> = (-r..=r).map(|i| (-((i * i) as f64) / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f64 = w.iter().sum();
    w.iter().map(|v| (v / sum) as f32).collect()
}

/// Blur `data` (size `n`) along one axis, repeating the border value outside.
fn blur_axis(data: &[f32], out: &mut [f32], n: [usize; 3], axis: usize, w: &[f32], cancel: &CancelToken) -> Result<()> {
    let r = w.len() / 2;
    let slice = n[0] * n[1];
    out.par_chunks_mut(slice).enumerate().try_for_each(|(z, out)| {
        cancel.check()?;
        out.fill(0.0);
        for (k, &wk) in w.iter().enumerate() {
            let at = |i: usize, len: usize| (i + k).saturating_sub(r).min(len - 1);
            match axis {
                0 => {
                    for (y, row) in out.chunks_exact_mut(n[0]).enumerate() {
                        let src = &data[z * slice + y * n[0]..][..n[0]];
                        for (x, o) in row.iter_mut().enumerate() {
                            *o += wk * src[at(x, n[0])];
                        }
                    }
                }
                1 => {
                    for (y, row) in out.chunks_exact_mut(n[0]).enumerate() {
                        let src = &data[z * slice + at(y, n[1]) * n[0]..][..n[0]];
                        for (o, &s) in row.iter_mut().zip(src) {
                            *o += wk * s;
                        }
                    }
                }
                _ => {
                    let src = &data[at(z, n[2]) * slice..][..slice];
                    for (o, &s) in out.iter_mut().zip(src) {
                        *o += wk * s;
                    }
                }
            }
        }
        Ok(())
    })
}

/// Blob response for the box with corner `origin` and size `size` (it may reach outside the
/// volume, where the nearest voxel is repeated). Layout x fastest.
fn response(volume: &Volume, origin: [i64; 3], size: [usize; 3], sigma: f64, cancel: &CancelToken) -> Result<Vec<f32>> {
    cancel.check()?;
    let voxels = Voxels::new(volume);
    let max_value = volume.voxel_type().max_value() as f32;
    let w = weights(sigma);
    // Extra voxels around the box: the blur needs r of them, the second difference 1 more.
    let pad = w.len() / 2 + 1;
    let n = size.map(|s| s + 2 * pad);
    let total = n[0] * n[1] * n[2];
    let mut a = zeros(total)?;
    let mut b = zeros(total)?;
    let clamp = |axis: usize, i: usize| (origin[axis] + i as i64 - pad as i64).clamp(0, voxels.dims[axis] as i64 - 1) as u32;
    a.par_chunks_mut(n[0] * n[1]).enumerate().try_for_each(|(z, slice)| {
        cancel.check()?;
        let vz = clamp(2, z);
        for (y, row) in slice.chunks_exact_mut(n[0]).enumerate() {
            let vy = clamp(1, y);
            for (x, o) in row.iter_mut().enumerate() {
                // Normalised intensity: raw value / largest possible value, 0..1.
                *o = voxels.get(clamp(0, x), vy, vz) as f32 / max_value;
            }
        }
        Ok::<(), Error>(())
    })?;
    // A 3-D Gaussian blur is the same as one blur along x, then y, then z.
    blur_axis(&a, &mut b, n, 0, &w, cancel)?;
    blur_axis(&b, &mut a, n, 1, &w, cancel)?;
    blur_axis(&a, &mut b, n, 2, &w, cancel)?;
    let mut out = zeros(size[0] * size[1] * size[2])?;
    let (dy, dz) = (n[0], n[0] * n[1]);
    let s2 = (sigma * sigma) as f32;
    out.par_chunks_mut(size[0] * size[1]).enumerate().try_for_each(|(z, slice)| {
        cancel.check()?;
        for (y, row) in slice.chunks_exact_mut(size[0]).enumerate() {
            for (x, o) in row.iter_mut().enumerate() {
                let i = (x + pad) + n[0] * ((y + pad) + n[1] * (z + pad));
                // Blob response = -sigma^2 * (Laplacian of the blurred intensity f).
                // The Laplacian is the sum over x, y, z of the second difference
                // f[i+1] - 2 f[i] + f[i-1]: how much the voxel differs from its two
                // neighbours. At the top of a bright blob it is negative, so the minus sign
                // makes bright blobs positive. Times sigma^2 makes blobs of different sizes
                // comparable. Example on one axis: 0.2, 0.8, 0.2 gives -1.2.
                let second = |step: usize| b[i + step] - 2.0 * b[i] + b[i - step];
                *o = -s2 * (second(1) + second(dy) + second(dz));
            }
        }
        Ok::<(), Error>(())
    })?;
    Ok(out)
}

/// The middle value (mean of the two middle values for an even count). `v` is not empty.
fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let m = v.len() / 2;
    if v.len() % 2 == 1 { v[m] } else { 0.5 * (v[m - 1] + v[m]) }
}

/// "Find all like these": blob detection tuned by the examples.
///
/// 1. radius `r` = median equivalent radius of the examples (voxels), `sigma = r / sqrt(3)`;
/// 2. response = `-sigma^2 *` Laplacian of the Gaussian-smoothed normalised intensity;
/// 3. reference = the smallest response at the example centroids. A candidate is a local
///    maximum of the response among its 26 neighbours (of exactly equal neighbours the first
///    one in the volume wins) with response `>= min_score * reference` and a raw value inside
///    the `[min, max]` of the examples' seed values widened by `value_tolerance`;
/// 4. taken from strongest to weakest, a candidate closer than `r` to one already kept is
///    dropped; then candidates inside an example are dropped.
///
/// Score = response / reference, capped at 1. Sorted by strength, strongest first. Errors:
/// no examples, an example that is empty or not from this volume, examples larger than 128
/// voxels in radius, or examples that are not bright blobs (reference not above 0).
///
/// The intensity window is not applied: the response uses the stored values. An example grown
/// from a click on the surface has a dim edge value as its seed value, while the centres that
/// are looked for are bright: give a `value_tolerance` wide enough to cover the difference.
pub fn find_similar(
    volume: &Volume,
    examples: &[Region],
    value_tolerance: u32,
    opts: &FindOptions,
    cancel: &CancelToken,
) -> Result<Vec<Candidate>> {
    find_tiled(volume, examples, value_tolerance, opts, TILE, cancel)
}

fn find_tiled(
    volume: &Volume,
    examples: &[Region],
    value_tolerance: u32,
    opts: &FindOptions,
    min_tile: u32,
    cancel: &CancelToken,
) -> Result<Vec<Candidate>> {
    cancel.check()?;
    let dims = volume.dims();
    let d = dims.as_array();
    if examples.is_empty() {
        return Err(Error::invalid("find similar: select at least one example first"));
    }
    if examples.iter().any(|e| e.voxels == 0 || e.bbox.is_empty() || (0..3).any(|a| e.bbox.origin[a] as u64 + e.bbox.size[a] as u64 > d[a] as u64)) {
        return Err(Error::invalid("find similar: an example is empty or does not belong to this volume"));
    }
    if opts.min_score.is_nan() {
        return Err(Error::invalid("find similar: min_score is not a number"));
    }
    let r = median(examples.iter().map(Region::equivalent_radius_vox).collect());
    if r > MAX_RADIUS {
        return Err(Error::invalid(format!("find similar: the examples are too large (radius {r:.0} voxels, at most {MAX_RADIUS})")));
    }
    // Width of the blur: sigma = r / sqrt(3). For a bright ball of radius r the response at its
    // centre is strongest (in size) at exactly this width: a smaller sigma sees only the flat
    // inside, a larger one blurs the ball away. Example: r = 4 voxels gives sigma = 2.3.
    let sigma = r / 3f64.sqrt();

    // Reference: the weakest response at the centre of an example.
    let mut reference = f32::INFINITY;
    for e in examples {
        let c = e.centroid_vox();
        let at: [i64; 3] = std::array::from_fn(|a| (c[a].floor() as i64).clamp(0, d[a] as i64 - 1));
        reference = reference.min(response(volume, at, [1; 3], sigma, cancel)?[0]);
    }
    if !(reference > 0.0 && reference.is_finite()) {
        return Err(Error::invalid(
            "find similar: an example is not a bright blob at its size; select whole, compact objects that are brighter than their surroundings",
        ));
    }

    let search = opts.search.intersect(&VoxelBox::of_dims(dims));
    if search.is_empty() {
        return Ok(Vec::new());
    }
    // Candidate threshold = min_score * reference. Example: reference 0.4 and min_score 0.5
    // keep responses of 0.2 and more.
    let threshold = opts.min_score.max(0.0) * reference;
    let lo = examples.iter().map(|e| e.seed_value).min().unwrap_or(0).saturating_sub(value_tolerance);
    let hi = examples.iter().map(|e| e.seed_value).max().unwrap_or(0).saturating_add(value_tolerance);

    let voxels = Voxels::new(volume);
    // Cubes not smaller than the blur, so that the border around a cube stays small beside it.
    let edge = min_tile.max(gaussian_radius(sigma as f32));
    let mut peaks: Vec<Peak> = Vec::new();
    let search_dims = rvox_core::Dims::new(search.size[0], search.size[1], search.size[2]);
    for tile in VoxelBox::tiles(search_dims, [edge; 3]) {
        let origin: [u32; 3] = std::array::from_fn(|a| search.origin[a] + tile.origin[a]);
        // One voxel more on each side, so that voxels at the tile border see all neighbours.
        let size: [usize; 3] = std::array::from_fn(|a| tile.size[a] as usize + 2);
        let from: [i64; 3] = std::array::from_fn(|a| origin[a] as i64 - 1);
        let resp = response(volume, from, size, sigma, cancel)?;
        let found: Vec<Vec<Peak>> = (0..tile.size[2])
            .into_par_iter()
            .map(|tz| {
                cancel.check()?;
                let mut out = Vec::new();
                for ty in 0..tile.size[1] {
                    for tx in 0..tile.size[0] {
                        let p = [origin[0] + tx, origin[1] + ty, origin[2] + tz];
                        let i = (tx as usize + 1) + size[0] * ((ty as usize + 1) + size[1] * (tz as usize + 1));
                        let v = resp[i];
                        if !(v >= threshold && v > 0.0) {
                            continue;
                        }
                        let value = voxels.get(p[0], p[1], p[2]);
                        if value >= lo && value <= hi && is_local_maximum(&resp, size, i, p, d) {
                            out.push(Peak { voxel: p, response: v, value });
                        }
                    }
                }
                Ok(out)
            })
            .collect::<Result<_>>()?;
        peaks.extend(found.into_iter().flatten());
    }
    // Strongest first; equal strengths in volume order (z, then y, then x).
    peaks.sort_by(|a, b| {
        b.response.total_cmp(&a.response).then_with(|| [a.voxel[2], a.voxel[1], a.voxel[0]].cmp(&[b.voxel[2], b.voxel[1], b.voxel[0]]))
    });
    let kept = keep_apart(&peaks, r, cancel)?;
    log::debug!("find similar: radius {r:.2} voxels, reference {reference}, {} peaks, {} kept", peaks.len(), kept.len());
    Ok(kept
        .into_iter()
        .filter(|p| !examples.iter().any(|e| e.contains(p.voxel)))
        .take(opts.max_results)
        // Score = response / reference, at most 1: 1 means as blob-like as the weakest example.
        .map(|p| Candidate { voxel: p.voxel, score: (p.response / reference).min(1.0), value: p.value })
        .collect())
}

/// Is the response at `i` (voxel `p`) larger than at all 26 neighbours inside the volume? Of
/// exactly equal values the voxel that comes first in the volume counts as larger, so a blob
/// whose centre lies between two voxels is found once and not lost.
fn is_local_maximum(resp: &[f32], size: [usize; 3], i: usize, p: [u32; 3], dims: [u32; 3]) -> bool {
    let v = resp[i];
    for dz in -1i64..=1 {
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                let step = [dx, dy, dz];
                if step == [0; 3] || (0..3).any(|a| !(0..dims[a] as i64).contains(&(p[a] as i64 + step[a]))) {
                    continue;
                }
                let other = resp[(i as i64 + dx + size[0] as i64 * (dy + size[1] as i64 * dz)) as usize];
                // (dz, dy, dx) below (0, 0, 0) means: the neighbour comes earlier in the volume.
                let earlier = [dz, dy, dx] < [0, 0, 0];
                if other > v || (other == v && earlier) {
                    return false;
                }
            }
        }
    }
    true
}

/// Keep peaks (strongest first) that are at least `r` voxels from every stronger kept peak.
fn keep_apart(peaks: &[Peak], r: f64, cancel: &CancelToken) -> Result<Vec<Peak>> {
    // Kept peaks are sorted into cubes of edge r, so only the 27 cubes around a peak have
    // to be checked.
    let cell = r.max(1.0);
    let key = |p: [u32; 3]| p.map(|c| (c as f64 / cell).floor() as i64);
    let mut grid: HashMap<[i64; 3], Vec<[u32; 3]>> = HashMap::new();
    let mut kept = Vec::new();
    for (n, peak) in peaks.iter().enumerate() {
        if n % 4096 == 0 {
            cancel.check()?;
        }
        let k = key(peak.voxel);
        // Too close when the distance sqrt(dx^2 + dy^2 + dz^2) < r, written without the root
        // as dx^2 + dy^2 + dz^2 < r^2. Two peaks within one object radius are taken to be
        // the same object.
        let close = (0..27).any(|c| {
            let near = [k[0] + c % 3 - 1, k[1] + c / 3 % 3 - 1, k[2] + c / 9 - 1];
            grid.get(&near).is_some_and(|list| {
                list.iter().any(|q| (0..3).map(|a| (q[a] as f64 - peak.voxel[a] as f64).powi(2)).sum::<f64>() < r * r)
            })
        });
        if !close {
            grid.entry(k).or_default().push(peak.voxel);
            kept.push(*peak);
        }
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region::{WandOptions, grow_region};
    use crate::testutil::{in_ball, volume};

    const BALLS: [[u32; 3]; 5] = [[10, 10, 10], [30, 10, 12], [50, 12, 10], [12, 32, 11], [32, 32, 10]];
    const LARGE: [u32; 3] = [45, 44, 42];

    /// Five balls of radius 4, one of radius 11 and a thin rod, all of value 200.
    fn scene() -> Volume {
        volume([64, 64, 56], |x, y, z| {
            let ball = BALLS.iter().any(|&c| in_ball(x, y, z, c, 4.0)) || in_ball(x, y, z, LARGE, 11.0);
            let rod = (4..36).contains(&x) && (y as i32 - 52).pow(2) + (z as i32 - 30).pow(2) <= 1;
            if ball || rod { 200 } else { 10 }
        })
    }

    fn example(v: &Volume, seed: [u32; 3]) -> Region {
        grow_region(v, seed, &WandOptions { tolerance: 0, ..Default::default() }, &CancelToken::new()).unwrap()
    }

    fn find(v: &Volume, ex: &[Region], opts: FindOptions) -> Vec<Candidate> {
        find_similar(v, ex, 20, &opts, &CancelToken::new()).unwrap()
    }

    fn near(a: [u32; 3], b: [u32; 3]) -> bool {
        (0..3).all(|k| a[k].abs_diff(b[k]) <= 1)
    }

    #[test]
    fn one_ball_finds_the_other_four() {
        let v = scene();
        let ex = example(&v, BALLS[0]);
        let all = FindOptions::new(VoxelBox::of_dims(v.dims()));
        let found = find(&v, std::slice::from_ref(&ex), all);
        assert_eq!(found.len(), 4, "{found:?}");
        for c in &BALLS[1..] {
            assert_eq!(found.iter().filter(|f| near(f.voxel, *c)).count(), 1, "ball at {c:?}: {found:?}");
        }
        assert!(found.iter().all(|f| f.score > 0.9 && f.score <= 1.0 && f.value == 200));
        assert!(found.windows(2).all(|w| w[0].score >= w[1].score));
        // two examples: two fewer to find
        let two = find(&v, &[ex.clone(), example(&v, BALLS[1])], all);
        assert_eq!(two.len(), 3);
        assert_eq!(find(&v, std::slice::from_ref(&ex), FindOptions { max_results: 2, ..all }), found[..2]);
        assert!(find(&v, std::slice::from_ref(&ex), FindOptions { max_results: 0, ..all }).is_empty());
        // the value range comes from the examples
        let mut dim = ex.clone();
        dim.seed_value = 100;
        assert!(find(&v, &[dim], all).is_empty());
        // small tiles give the same answer
        let tiled = find_tiled(&v, std::slice::from_ref(&ex), 20, &all, 13, &CancelToken::new()).unwrap();
        assert_eq!(tiled, found);
    }

    #[test]
    fn the_search_box_limits_the_answer() {
        let v = scene();
        let ex = [example(&v, BALLS[0])];
        let left = find(&v, &ex, FindOptions::new(VoxelBox::new([0, 0, 0], [40, 64, 56])));
        assert_eq!(left.len(), 3, "{left:?}");
        // a box that ends just before a ball centre reports nothing on its face
        let cut = find(&v, &ex, FindOptions::new(VoxelBox::new([0, 0, 0], [28, 24, 24])));
        assert!(cut.is_empty(), "{cut:?}");
        // a box larger than the volume is cut to it, an outside box is empty
        let wide = find(&v, &ex, FindOptions::new(VoxelBox::new([0, 0, 0], [999, 999, 999])));
        assert_eq!(wide.len(), 4);
        assert!(find(&v, &ex, FindOptions::new(VoxelBox::new([100, 0, 0], [5, 5, 5]))).is_empty());
        assert!(find(&v, &ex, FindOptions::new(VoxelBox::default())).is_empty());
        // examples outside the search box still set the size and strength
        let other = find(&v, &ex, FindOptions::new(VoxelBox::new([24, 24, 2], [16, 16, 16])));
        assert_eq!(other.len(), 1);
        assert!(near(other[0].voxel, BALLS[4]));
    }

    #[test]
    fn a_centre_between_voxels_is_found_once() {
        // two balls of diameter 8: their centres lie between voxels in all three directions
        let v = volume([32, 16, 16], |x, y, z| {
            let d2 = |c: f64| (x as f64 - c).powi(2) + (y as f64 - 7.5).powi(2) + (z as f64 - 7.5).powi(2);
            if d2(7.5) <= 16.0 || d2(23.5) <= 16.0 { 220 } else { 0 }
        });
        let found = find(&v, &[example(&v, [7, 7, 7])], FindOptions::new(VoxelBox::of_dims(v.dims())));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(near(found[0].voxel, [23, 7, 7]));
    }

    #[test]
    fn errors_and_cancel() {
        let v = volume([16, 16, 16], |x, y, z| if in_ball(x, y, z, [8, 8, 8], 3.0) { 200 } else { 0 });
        let all = FindOptions::new(VoxelBox::of_dims(v.dims()));
        let c = CancelToken::new();
        let ex = example(&v, [8, 8, 8]);
        assert!(find_similar(&v, &[], 5, &all, &c).is_err());
        assert!(find_similar(&v, std::slice::from_ref(&ex), 5, &FindOptions { min_score: f32::NAN, ..all }, &c).is_err());
        let mut far = ex.clone();
        far.bbox.origin = [100, 0, 0];
        assert!(find_similar(&v, &[far], 5, &all, &c).is_err());
        let mut none = ex.clone();
        none.voxels = 0;
        assert!(find_similar(&v, &[none], 5, &all, &c).is_err());
        let mut huge = ex.clone();
        huge.voxels = 100_000_000;
        assert!(find_similar(&v, &[huge], 5, &all, &c).is_err());
        // a flat volume has no blobs
        let flat = volume([8, 8, 8], |_, _, _| 100);
        assert!(find_similar(&flat, &[example(&flat, [0; 3])], 5, &all, &c).is_err());
        c.cancel();
        assert!(matches!(find_similar(&v, &[ex], 5, &all, &c), Err(Error::Cancelled)));
    }

    #[test]
    fn filters_have_the_right_weights() {
        let w = weights(1.0);
        assert_eq!(w.len(), 7);
        assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!((w[4] / w[3] - (-0.5f32).exp()).abs() < 1e-6 && w[2] == w[4]);
        assert_eq!(median(vec![3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(vec![4.0, 1.0, 2.0, 3.0]), 2.5);
        // the response of a flat volume is exactly zero
        let flat = volume([4, 4, 4], |_, _, _| 77);
        let r = response(&flat, [0; 3], [4, 4, 4], 1.5, &CancelToken::new()).unwrap();
        assert!(r.iter().all(|&v| v == 0.0));
    }
}
