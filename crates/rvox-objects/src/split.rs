//! Splitting touching objects with a watershed on the distance map.

use crate::{Connectivity, check_block, check_spacing, distance_transform, find, label_components};
use rayon::prelude::*;
use rvox_core::{Block, BlockU8, BlockU32, CancelToken, Error, Result, gaussian_radius};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Options of [`split_touching`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplitOptions {
    /// A seed must be a distance maximum that stands at least this high above the saddle to
    /// a higher maximum (micrometres). Small values split more, large values split less.
    pub min_depth_um: f64,
    /// Gaussian smoothing (sigma in voxels) of the distance map before the maxima search,
    /// 0 = none. At most 64.
    pub smooth_vox: f32,
}

/// One connected component: its voxels (block indices, in scan order) and its box.
pub(crate) struct Component {
    pub(crate) voxels: Vec<usize>,
    pub(crate) min: [u32; 3],
    pub(crate) max: [u32; 3],
}

const OUTSIDE: u32 = u32::MAX;
/// How often long loops look at the cancel flag.
const CHECK_EVERY: usize = 1 << 16;

/// Smooth a box of values with a Gaussian, one axis after the other; outside the box is 0.
///
/// Formula: `out[i] = sum over k of w[k] * in[i + k]` with `w[k] = exp(-k^2 / (2 sigma^2))`
/// divided by the sum of all weights, for `k = -r..=r`, `r = ceil(3 sigma)`. `i` is a voxel,
/// `k` a step along the axis, `sigma` the width of the blur in voxels. Each voxel becomes a
/// weighted average of its neighbours (close ones count more). This removes the small bumps
/// of the voxel grid from the distance map, so they do not become false seeds.
fn smooth(values: &mut Vec<f32>, size: [usize; 3], sigma: f32, cancel: &CancelToken) -> Result<()> {
    let r = gaussian_radius(sigma) as isize;
    let s = sigma as f64;
    let mut w: Vec<f64> = (-r..=r).map(|k| (-((k * k) as f64) / (2.0 * s * s)).exp()).collect();
    let total: f64 = w.iter().sum();
    w.iter_mut().for_each(|v| *v /= total);
    let mut out = vec![0f32; values.len()];
    let mut stride = 1usize;
    for len in size {
        cancel.check()?;
        for (i, o) in out.iter_mut().enumerate() {
            if i % CHECK_EVERY == 0 {
                cancel.check()?;
            }
            let at = ((i / stride) % len) as isize;
            let lo = (-r).max(-at);
            let hi = r.min(len as isize - 1 - at);
            let mut sum = 0.0;
            for k in lo..=hi {
                sum += w[(k + r) as usize] * values[(i as isize + k * stride as isize) as usize] as f64;
            }
            *o = sum as f32;
        }
        std::mem::swap(values, &mut out);
        stride *= len;
    }
    Ok(())
}

/// Neighbour lookup inside the box of one component.
struct Grid {
    size: [usize; 3],
    /// Box index of each component voxel.
    at: Vec<usize>,
    /// Component voxel number of each box voxel, or `OUTSIDE`.
    cell: Vec<u32>,
}

impl Grid {
    /// Call `f` for every one of the 26 neighbours of voxel `k` that is in the component.
    fn neighbours(&self, k: u32, mut f: impl FnMut(u32)) {
        let [nx, ny, nz] = self.size;
        let i = self.at[k as usize];
        let p = [i % nx, (i / nx) % ny, i / (nx * ny)];
        for z in p[2].saturating_sub(1)..=(p[2] + 1).min(nz - 1) {
            for y in p[1].saturating_sub(1)..=(p[1] + 1).min(ny - 1) {
                for x in p[0].saturating_sub(1)..=(p[0] + 1).min(nx - 1) {
                    let j = x + nx * (y + ny * z);
                    let m = self.cell[j];
                    if j != i && m != OUTSIDE {
                        f(m);
                    }
                }
            }
        }
    }
}

/// Region number (0, 1, ...) of every voxel of one component. The result depends only on the
/// shape of the component, not on where it lies in the block or how large the block is.
pub(crate) fn split_component(
    comp: &Component,
    block: [u32; 3],
    spacing_um: [f64; 3],
    opts: &SplitOptions,
    cancel: &CancelToken,
) -> Result<Vec<u32>> {
    cancel.check()?;
    let count = comp.voxels.len();
    // Two seeds need two voxels that are not neighbours.
    if count < 3 {
        return Ok(vec![0; count]);
    }
    let size = [0, 1, 2].map(|a| (comp.max[a] - comp.min[a] + 1) as usize);
    let n = size[0] * size[1] * size[2];
    let (bx, by) = (block[0] as usize, block[1] as usize);
    let mut grid = Grid { size, at: Vec::with_capacity(count), cell: vec![OUTSIDE; n] };
    let mut mask = vec![0u8; n];
    for (k, &v) in comp.voxels.iter().enumerate() {
        let x = v % bx - comp.min[0] as usize;
        let y = (v / bx) % by - comp.min[1] as usize;
        let z = v / (bx * by) - comp.min[2] as usize;
        let i = x + size[0] * (y + size[1] * z);
        grid.at.push(i);
        grid.cell[i] = k as u32;
        mask[i] = 1;
    }
    // The nearest background voxel of a component voxel is the same in its box as in the
    // whole block (everything closer belongs to the same component), so the box is enough.
    let mask = Block { size: size.map(|v| v as u32), data: mask };
    let mut dist = distance_transform(&mask, spacing_um, true, cancel)?.data;
    if opts.smooth_vox > 0.0 {
        smooth(&mut dist, size, opts.smooth_vox, cancel)?;
    }
    let value: Vec<f32> = grid.at.iter().map(|&i| dist[i]).collect();

    // Voxels from the highest to the lowest value; equal values in scan order.
    let mut order: Vec<u32> = (0..count as u32).collect();
    order.sort_unstable_by(|&a, &b| value[b as usize].total_cmp(&value[a as usize]).then(a.cmp(&b)));
    let mut rank = vec![0u32; count];
    for (r, &k) in order.iter().enumerate() {
        rank[k as usize] = r as u32;
    }

    // Seeds. Think of the distance map as a landscape with water going down from the top:
    // every peak starts as an island, and islands join at saddles. When two islands join,
    // the one with the lower peak ends. Its depth is
    //     depth = peak height - saddle height
    // (both distances in um): how far one must go down from this peak before one can climb a
    // higher one. A peak with `depth >= min_depth_um` is a real object centre. Example: two
    // balls of radius 20 um joined by a neck of radius 12 um: depth = 20 - 12 = 8 um. The
    // highest peak of the component is always a seed.
    //
    // Depths of 0.1 % of a voxel edge or less are rounding noise on a flat top.
    let noise = 1e-3 * spacing_um.iter().copied().fold(f64::INFINITY, f64::min);
    let mut parent = vec![OUTSIDE; count];
    let mut seeds: Vec<u32> = Vec::new();
    for (step, &k) in order.iter().enumerate() {
        if step % CHECK_EVERY == 0 {
            cancel.check()?;
        }
        parent[k as usize] = k;
        let saddle = value[k as usize] as f64;
        grid.neighbours(k, |m| {
            if parent[m as usize] == OUTSIDE {
                return;
            }
            let a = find(&mut parent, k);
            let b = find(&mut parent, m);
            if a == b {
                return;
            }
            // The root of an island is always its highest voxel (its peak), because the
            // lower island is hung under the higher one.
            let (high, low) = if rank[a as usize] < rank[b as usize] { (a, b) } else { (b, a) };
            let depth = value[low as usize] as f64 - saddle;
            if depth > noise && depth >= opts.min_depth_um {
                seeds.push(low);
            }
            parent[low as usize] = high;
        });
    }
    seeds.push(order[0]);
    if seeds.len() == 1 {
        return Ok(vec![0; count]);
    }
    seeds.sort_unstable_by_key(|&k| rank[k as usize]);

    // Flooding: the unlabelled neighbours of labelled voxels wait in a queue. The one with
    // the largest distance goes first (equal ones: first come, first served), and it has
    // the label of the voxel that put it there. So the regions grow from the seeds downhill
    // and meet in the necks. (Distances are never negative, so the bit pattern of the f32
    // sorts like the number.)
    let mut label = vec![OUTSIDE; count];
    let mut queue: BinaryHeap<(u32, Reverse<u32>, u32)> = BinaryHeap::with_capacity(count);
    let mut turn = 0u32;
    for (s, &k) in seeds.iter().enumerate() {
        label[k as usize] = s as u32;
        queue.push((value[k as usize].to_bits(), Reverse(turn), k));
        turn += 1;
    }
    let mut step = 0usize;
    while let Some((_, _, k)) = queue.pop() {
        if step.is_multiple_of(CHECK_EVERY) {
            cancel.check()?;
        }
        step += 1;
        let own = label[k as usize];
        grid.neighbours(k, |m| {
            if label[m as usize] == OUTSIDE {
                label[m as usize] = own;
                queue.push((value[m as usize].to_bits(), Reverse(turn), m));
                turn += 1;
            }
        });
    }
    // A component is connected, so every voxel was reached.
    Ok(label)
}

/// The options must be usable numbers.
pub(crate) fn check_options(opts: &SplitOptions) -> Result<()> {
    if !(opts.min_depth_um >= 0.0 && opts.min_depth_um.is_finite()) {
        return Err(Error::invalid(format!("min_depth_um must be 0 or more, got {}", opts.min_depth_um)));
    }
    if !(0.0..=64.0).contains(&opts.smooth_vox) {
        return Err(Error::invalid(format!("smooth_vox must be between 0 and 64, got {}", opts.smooth_vox)));
    }
    Ok(())
}

/// Split touching objects: seeds = maxima of the (smoothed) distance map with the depth rule of
/// [`SplitOptions::min_depth_um`], then every foreground voxel joins the seed whose basin it
/// lies in (watershed by flooding from the seeds in order of decreasing distance, 26-connected,
/// inside the mask only). A component with only one seed keeps one id. Ids `1..=count` as in
/// [`label_components`]. Voxels outside the block count as background.
pub fn split_touching(
    mask: &BlockU8,
    spacing_um: [f64; 3],
    opts: &SplitOptions,
    cancel: &CancelToken,
) -> Result<(BlockU32, u32)> {
    let n = check_block(mask, "mask")?;
    check_spacing(spacing_um)?;
    check_options(opts)?;
    let (mut ids, found) = label_components(mask, Connectivity::TwentySix, cancel)?;
    let mut comps: Vec<Component> =
        (0..found).map(|_| Component { voxels: Vec::new(), min: [u32::MAX; 3], max: [0; 3] }).collect();
    if n > 0 {
        let [bx, by, _] = mask.size.map(|v| v as usize);
        for (i, &id) in ids.data.iter().enumerate() {
            if i % CHECK_EVERY == 0 {
                cancel.check()?;
            }
            if id == 0 {
                continue;
            }
            let c = &mut comps[id as usize - 1];
            let p = [(i % bx) as u32, ((i / bx) % by) as u32, (i / (bx * by)) as u32];
            for ((lo, hi), v) in c.min.iter_mut().zip(&mut c.max).zip(p) {
                *lo = (*lo).min(v);
                *hi = (*hi).max(v);
            }
            c.voxels.push(i);
        }
    }

    let regions: Vec<Vec<u32>> =
        comps.par_iter().map(|c| split_component(c, mask.size, spacing_um, opts, cancel)).collect::<Result<_>>()?;

    // Number all regions by their first voxel.
    let mut firsts: Vec<(usize, usize, u32)> = Vec::new();
    for (ci, (c, r)) in comps.iter().zip(&regions).enumerate() {
        let mut seen = vec![false; r.iter().max().map_or(0, |&m| m as usize + 1)];
        for (&v, &region) in c.voxels.iter().zip(r) {
            if !seen[region as usize] {
                seen[region as usize] = true;
                firsts.push((v, ci, region));
            }
        }
    }
    firsts.sort_unstable();
    let mut id_of: Vec<Vec<u32>> = regions.iter().map(|r| vec![0; r.iter().max().map_or(0, |&m| m as usize + 1)]).collect();
    for (i, &(_, ci, region)) in firsts.iter().enumerate() {
        id_of[ci][region as usize] = i as u32 + 1;
    }
    for (ci, (c, r)) in comps.iter().zip(&regions).enumerate() {
        cancel.check()?;
        for (&v, &region) in c.voxels.iter().zip(r) {
            ids.data[v] = id_of[ci][region as usize];
        }
    }
    let count = firsts.len() as u32;
    log::debug!("split_touching: {found} components, {count} objects");
    Ok((ids, count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{ball, cuboid};

    fn split(mask: &BlockU8, spacing: [f64; 3], depth: f64, smooth: f32) -> (BlockU32, u32) {
        split_touching(mask, spacing, &SplitOptions { min_depth_um: depth, smooth_vox: smooth }, &CancelToken::new()).unwrap()
    }

    fn sizes(ids: &BlockU32, count: u32) -> Vec<usize> {
        (1..=count).map(|id| ids.data.iter().filter(|&&v| v == id).count()).collect()
    }

    fn two_balls() -> BlockU8 {
        let mut m: BlockU8 = Block::new([36, 20, 20]);
        ball(&mut m, [10.0, 10.0, 10.0], 7.0);
        ball(&mut m, [21.0, 10.0, 10.0], 7.0);
        m
    }

    #[test]
    fn two_overlapping_balls_give_two_equal_objects() {
        let m = two_balls();
        assert_eq!(label_components(&m, Connectivity::TwentySix, &CancelToken::new()).unwrap().1, 1);
        for smooth in [0.0, 1.0] {
            let (ids, count) = split(&m, [2.0; 3], 2.0, smooth);
            assert_eq!(count, 2, "smooth {smooth}");
            let s = sizes(&ids, count);
            let foreground = m.data.iter().filter(|&&v| v != 0).count();
            assert_eq!(s[0] + s[1], foreground);
            assert!(s[0].abs_diff(s[1]) * 20 < foreground, "{s:?}");
            assert_eq!(ids.get(4, 10, 10), 1);
            assert_eq!(ids.get(27, 10, 10), 2);
        }
        // A depth larger than the neck gives one object again.
        assert_eq!(split(&m, [2.0; 3], 100.0, 1.0).1, 1);
    }

    #[test]
    fn anisotropic_two_balls() {
        // Balls of radius 12 um on a grid with 2 um in z: round in micrometres.
        let mut m: BlockU8 = Block::new([44, 28, 14]);
        for z in 0..14 {
            for y in 0..28 {
                for x in 0..44 {
                    let d = |cx: f64| {
                        ((x as f64 - cx).powi(2) + (y as f64 - 13.0).powi(2) + ((z as f64 - 6.0) * 2.0).powi(2)).sqrt()
                    };
                    if d(12.0) <= 12.0 || d(31.0) <= 12.0 {
                        m.set(x, y, z, 1);
                    }
                }
            }
        }
        let (ids, count) = split(&m, [1.0, 1.0, 2.0], 2.0, 1.0);
        assert_eq!(count, 2);
        let s = sizes(&ids, count);
        assert!(s[0].abs_diff(s[1]) * 20 < s[0] + s[1], "{s:?}");
    }

    #[test]
    fn single_shapes_stay_whole() {
        for r in [4.0, 6.5, 8.0] {
            let mut m: BlockU8 = Block::new([24, 24, 24]);
            ball(&mut m, [12.0, 11.5, 12.3], r);
            assert_eq!(split(&m, [1.0; 3], 1.0, 1.0).1, 1, "ball {r}");
        }
        let mut m: BlockU8 = Block::new([40, 12, 12]);
        cuboid(&mut m, [2, 3, 3], [30, 3, 3]);
        assert_eq!(split(&m, [1.0; 3], 1.0, 0.0).1, 1);
    }

    #[test]
    fn several_components_and_ids_in_scan_order() {
        let mut m = two_balls();
        m.set(35, 0, 0, 1); // first voxel of the block in scan order
        m.set(0, 19, 19, 1); // last
        m.set(1, 19, 19, 1);
        let (ids, count) = split(&m, [1.0; 3], 1.0, 1.0);
        assert_eq!(count, 4);
        assert_eq!(ids.get(35, 0, 0), 1);
        assert_eq!(ids.get(0, 19, 19), 4);
        let mut next = 1;
        for &v in &ids.data {
            assert!(v <= next, "id {v} before {next}");
            if v == next {
                next += 1;
            }
        }
    }

    #[test]
    fn does_not_depend_on_threads() {
        let mut m = two_balls();
        ball(&mut m, [31.0, 5.0, 5.0], 3.0);
        let run = |threads| {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            pool.install(|| split(&m, [1.0; 3], 0.5, 0.0))
        };
        assert_eq!(run(1), run(4));
    }

    #[test]
    fn empty_full_errors_and_cancel() {
        let empty: BlockU8 = Block::new([8, 8, 8]);
        assert_eq!(split(&empty, [1.0; 3], 1.0, 1.0).1, 0);
        let full = Block { size: [9, 9, 9], data: vec![1u8; 729] };
        assert_eq!(split(&full, [1.0; 3], 1.0, 1.0).1, 1);
        let none: BlockU8 = Block::new([0, 8, 8]);
        assert_eq!(split(&none, [1.0; 3], 1.0, 0.0).1, 0);

        let cancel = CancelToken::new();
        let ok = SplitOptions { min_depth_um: 1.0, smooth_vox: 1.0 };
        for bad in [
            SplitOptions { min_depth_um: f64::NAN, ..ok },
            SplitOptions { min_depth_um: -1.0, ..ok },
            SplitOptions { smooth_vox: f32::NAN, ..ok },
            SplitOptions { smooth_vox: 1e9, ..ok },
        ] {
            assert!(split_touching(&empty, [1.0; 3], &bad, &cancel).is_err(), "{bad:?}");
        }
        assert!(split_touching(&empty, [1.0, -1.0, 1.0], &ok, &cancel).is_err());
        cancel.cancel();
        assert!(matches!(split_touching(&full, [1.0; 3], &ok, &cancel), Err(Error::Cancelled)));
    }
}
