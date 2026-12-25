//! 3-D magic wand (flood fill) and spray selection.

use crate::view::{Ray, Visibility, Voxels, pick_all};
use rvox_core::{BlockU8, CancelToken, Error, Result, Volume, VoxelBox};
use std::collections::HashMap;

/// Largest smoothing radius of the wand, voxels (as the 2-D wand).
pub const MAX_SMOOTH: u32 = 10;

/// Edge length of the cubes in which smoothed values are computed and remembered.
const BRICK: u32 = 32;

/// Settings of the 3-D magic wand. The tolerance is in raw values: the default 16 suits
/// 8-bit data; 16-bit data needs a much larger number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WandOptions {
    /// A voxel joins when `|value - seed value| <= tolerance` (raw values).
    pub tolerance: u32,
    /// Growth stops at this distance from the seed (voxels); `<= 0` = no limit.
    pub max_radius_vox: f32,
    /// `false`: 6 neighbours (faces only). `true`: 26 (also edges and corners).
    pub twenty_six_connected: bool,
    /// 0 = off, else compare box-smoothed values (radius in voxels, at most [`MAX_SMOOTH`]).
    pub smooth: u32,
    /// Growth stops here.
    pub max_voxels: u64,
    /// `false`: a voxel joins when its value is within `tolerance` of the seed value, above
    /// or below (the rule of the 2-D wand). `true`: every voxel that is not more than
    /// `tolerance` DARKER than the seed joins, however bright it is. Use `true` for bright
    /// objects whose inside is brighter than the place that was clicked.
    pub brighter_too: bool,
    /// [`spray`] only: start each region at the brightest voxel within this many voxels
    /// behind the surface hit (see [`pick_peak`](crate::pick_peak)). 0 = start at the hit.
    pub seed_depth_vox: f32,
    /// [`spray`] only: the `drop` of [`pick_peak`](crate::pick_peak), in raw values.
    pub seed_drop: u32,
}

impl Default for WandOptions {
    fn default() -> Self {
        Self {
            tolerance: 16,
            max_radius_vox: 0.0,
            twenty_six_connected: false,
            smooth: 0,
            max_voxels: 2_000_000,
            brighter_too: false,
            seed_depth_vox: 4.0,
            seed_drop: 8,
        }
    }
}

/// A selected set of connected voxels.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// Smallest box around the region, volume coordinates.
    pub bbox: VoxelBox,
    /// Size of `bbox`; 1 = selected.
    pub mask: BlockU8,
    /// Number of selected voxels.
    pub voxels: u64,
    pub seed: [u32; 3],
    /// The value the others were compared with: the raw value of the seed voxel, or its
    /// smoothed value when `smooth > 0`.
    pub seed_value: u32,
    /// True when `max_voxels` or `max_radius_vox` stopped the growth.
    pub hit_limit: bool,
}

impl Region {
    /// True when `voxel` (volume coordinates) is selected.
    pub fn contains(&self, voxel: [u32; 3]) -> bool {
        if !self.bbox.contains(voxel) {
            return false;
        }
        let [x, y, z]: [u32; 3] = std::array::from_fn(|a| voxel[a] - self.bbox.origin[a]);
        x < self.mask.size[0] && y < self.mask.size[1] && z < self.mask.size[2] && self.mask.data.get(self.mask.index(x, y, z)) == Some(&1)
    }

    /// Mean voxel-centre position of the selected voxels, in voxels of the volume (the centre
    /// of voxel `i` is at `i + 0.5`). `[0, 0, 0]` for an empty region.
    pub fn centroid_vox(&self) -> [f64; 3] {
        let [sx, sy, _] = self.mask.size.map(|s| (s as usize).max(1));
        let mut sum = [0.0f64; 3];
        let mut n = 0u64;
        for (i, _) in self.mask.data.iter().enumerate().filter(|(_, m)| **m != 0) {
            let p = [i % sx, i / sx % sy, i / sx / sy];
            for a in 0..3 {
                sum[a] += p[a] as f64;
            }
            n += 1;
        }
        if n == 0 {
            return [0.0; 3];
        }
        // Centroid = average position. Per axis: box corner + average index inside the box
        // + 0.5 (to the middle of a voxel). Example: voxels 3 and 4 give (3 + 4) / 2 + 0.5 = 4,
        // the face between them.
        std::array::from_fn(|a| self.bbox.origin[a] as f64 + sum[a] / n as f64 + 0.5)
    }

    /// Radius in voxels of the ball with the same number of voxels.
    pub fn equivalent_radius_vox(&self) -> f64 {
        // A ball of radius r has the volume V = 4/3 * pi * r^3, so r = (3 V / (4 pi))^(1/3).
        // V = number of voxels. Example: 268 voxels give a radius of 4.
        (3.0 * self.voxels as f64 / (4.0 * std::f64::consts::PI)).cbrt()
    }
}

/// The values the wand compares: raw, or box-smoothed. Smoothed values are computed for one
/// cube of [`BRICK`] voxels at a time when first asked for, so only the parts of a large
/// volume near the region are ever read.
struct Values<'a> {
    raw: Voxels<'a>,
    radius: u32,
    index: HashMap<[u32; 3], usize>,
    bricks: Vec<Vec<u16>>,
    last: Option<([u32; 3], usize)>,
}

impl<'a> Values<'a> {
    fn new(volume: &'a Volume, radius: u32) -> Self {
        Self { raw: Voxels::new(volume), radius: radius.min(MAX_SMOOTH), index: HashMap::new(), bricks: Vec::new(), last: None }
    }

    fn at(&mut self, p: [u32; 3]) -> u32 {
        if self.radius == 0 {
            return self.raw.get(p[0], p[1], p[2]);
        }
        let key = p.map(|c| c / BRICK);
        let i = match self.last {
            Some((k, i)) if k == key => i,
            _ => {
                let i = match self.index.get(&key) {
                    Some(&i) => i,
                    None => {
                        let brick = box_mean(&self.raw, key.map(|k| k * BRICK), self.radius);
                        self.bricks.push(brick);
                        self.index.insert(key, self.bricks.len() - 1);
                        self.bricks.len() - 1
                    }
                };
                self.last = Some((key, i));
                i
            }
        };
        let origin = key.map(|k| k * BRICK);
        let size: [usize; 3] = std::array::from_fn(|a| BRICK.min(self.raw.dims[a] - origin[a]) as usize);
        let [x, y, z]: [usize; 3] = std::array::from_fn(|a| (p[a] - origin[a]) as usize);
        self.bricks[i][x + size[0] * (y + size[1] * z)] as u32
    }
}

/// Box mean of the cube of radius `r` around every voxel of the brick at `origin`. Outside the
/// volume the nearest voxel is repeated (clamp to edge).
fn box_mean(raw: &Voxels, origin: [u32; 3], r: u32) -> Vec<u16> {
    let r = r as usize;
    let size: [usize; 3] = std::array::from_fn(|a| BRICK.min(raw.dims[a] - origin[a]) as usize);
    let w = 2 * r + 1;
    // The brick plus r voxels on each side.
    let mut n = size.map(|s| s + 2 * r);
    let clamp = |a: usize, i: usize| (origin[a] as i64 + i as i64 - r as i64).clamp(0, raw.dims[a] as i64 - 1) as u32;
    let mut data = Vec::with_capacity(n[0] * n[1] * n[2]);
    for z in 0..n[2] {
        for y in 0..n[1] {
            for x in 0..n[0] {
                data.push(raw.get(clamp(0, x), clamp(1, y), clamp(2, z)));
            }
        }
    }
    // Add up along x, then y, then z. After three passes every entry is the sum of the whole
    // (2r+1) x (2r+1) x (2r+1) cube. The largest sum, 65535 * 21^3, fits in 32 bits.
    for axis in 0..3 {
        let stride: usize = n[..axis].iter().product();
        let outer: usize = n[axis + 1..].iter().product();
        let len = n[axis];
        let out_len = len - 2 * r;
        let mut out = vec![0u32; stride * out_len * outer];
        for o in 0..outer {
            for s in 0..stride {
                let at = |i: usize| data[s + stride * (i + len * o)];
                let mut sum: u32 = (0..w).map(at).sum();
                for i in 0..out_len {
                    out[s + stride * (i + out_len * o)] = sum;
                    if i + 1 < out_len {
                        sum = sum + at(i + w) - at(i);
                    }
                }
            }
        }
        data = out;
        n[axis] = out_len;
    }
    // Box mean = sum of the cube / number of voxels in it, rounded to the nearest whole
    // number. Example, radius 1: 27 voxels, 26 of value 100 and one of 200 give
    // 2800 / 27 = 103.7, stored as 104. This removes single noisy voxels from the comparison.
    let count = (w * w * w) as u32;
    data.into_iter().map(|s| ((s + count / 2) / count) as u16).collect()
}

fn out_of_memory(what: &str) -> Error {
    Error::other(format!("not enough memory for the {what}; use a smaller limit"))
}

/// 3-D magic wand: flood fill from `seed`. Starting at the seed, every neighbour whose value
/// is within the tolerance of the seed value joins, then the neighbours of those, and so on.
pub fn grow_region(volume: &Volume, seed: [u32; 3], opts: &WandOptions, cancel: &CancelToken) -> Result<Region> {
    cancel.check()?;
    let dims = volume.dims().as_array();
    if (0..3).any(|a| seed[a] >= dims[a]) {
        return Err(Error::invalid(format!("wand seed {seed:?} is outside the volume {dims:?}")));
    }
    if opts.max_voxels == 0 {
        return Err(Error::invalid("wand: max_voxels must be at least 1"));
    }
    if opts.max_radius_vox.is_nan() {
        return Err(Error::invalid("wand: max_radius_vox is not a number"));
    }
    let radius = (opts.max_radius_vox > 0.0 && opts.max_radius_vox.is_finite()).then_some(opts.max_radius_vox as f64);

    // The visited bitmap covers only the box that the radius allows.
    let reach = radius.map(|r| r.floor().min(u32::MAX as f64) as u32);
    let lo: [u32; 3] = std::array::from_fn(|a| reach.map_or(0, |r| seed[a].saturating_sub(r)));
    let size: [usize; 3] =
        std::array::from_fn(|a| (reach.map_or(dims[a] - 1, |r| seed[a].saturating_add(r).min(dims[a] - 1)) - lo[a] + 1) as usize);
    let words = (size[0] * size[1] * size[2]).div_ceil(64);
    // One bit per voxel. Pages of a large zeroed allocation cost nothing until they are used.
    let mut visited = vec![0u64; words];
    let bit = |p: [u32; 3]| {
        let [x, y, z]: [usize; 3] = std::array::from_fn(|a| (p[a] - lo[a]) as usize);
        let i = x + size[0] * (y + size[1] * z);
        (i / 64, 1u64 << (i % 64))
    };

    let offsets: Vec<[i64; 3]> = (-1..=1)
        .flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| [x, y, z])))
        .filter(|o: &[i64; 3]| {
            let changed = o.iter().filter(|&&v| v != 0).count();
            changed == 1 || (changed > 1 && opts.twenty_six_connected)
        })
        .collect();

    let mut values = Values::new(volume, opts.smooth);
    let seed_value = values.at(seed);
    // Tolerance rule (the same as the 2-D wand): a voxel joins when
    // |its value - seed value| <= tolerance. Example: seed 120 and tolerance 16 accept 104..136.
    // With `brighter_too` only the lower limit is used: value >= seed value - tolerance.
    // Example: seed 120 and tolerance 16 then accept 104 and everything above.
    let matches = |v: u32| {
        if opts.brighter_too { v.saturating_add(opts.tolerance) >= seed_value } else { v.abs_diff(seed_value) <= opts.tolerance }
    };

    // The queue is also the list of all selected voxels.
    let mut queue = vec![seed];
    let (w, b) = bit(seed);
    visited[w] |= b;
    let mut hit_limit = false;
    let mut head = 0;
    'grow: while head < queue.len() {
        if head % 4096 == 0 {
            cancel.check()?;
        }
        let p = queue[head];
        head += 1;
        for o in &offsets {
            let q: [i64; 3] = std::array::from_fn(|a| p[a] as i64 + o[a]);
            if (0..3).any(|a| q[a] < 0 || q[a] >= dims[a] as i64) {
                continue;
            }
            let q = q.map(|c| c as u32);
            if let Some(r) = radius {
                // Distance from the seed in voxels (Pythagoras in 3-D):
                // d^2 = dx^2 + dy^2 + dz^2. The voxel is too far when d^2 > radius^2.
                // Example: 2, 2, 1 voxels away is a distance of 3.
                let d2: f64 = (0..3).map(|a| (q[a] as f64 - seed[a] as f64).powi(2)).sum();
                if d2 > r * r {
                    hit_limit = hit_limit || matches(values.at(q));
                    continue;
                }
            }
            let (w, b) = bit(q);
            if visited[w] & b != 0 {
                continue;
            }
            if !matches(values.at(q)) {
                visited[w] |= b;
                continue;
            }
            if queue.len() as u64 >= opts.max_voxels {
                hit_limit = true;
                break 'grow;
            }
            visited[w] |= b;
            if queue.len() == queue.capacity() {
                queue.try_reserve(queue.len()).map_err(|_| out_of_memory("wand"))?;
            }
            queue.push(q);
        }
    }

    let (mut min, mut max) = (seed, seed);
    for p in &queue {
        for a in 0..3 {
            min[a] = min[a].min(p[a]);
            max[a] = max[a].max(p[a]);
        }
    }
    let bbox = VoxelBox::new(min, std::array::from_fn(|a| max[a] - min[a] + 1));
    let mut data: Vec<u8> = Vec::new();
    data.try_reserve_exact(bbox.voxels()).map_err(|_| out_of_memory("selection mask"))?;
    data.resize(bbox.voxels(), 0);
    let mut mask = BlockU8 { size: bbox.size, data };
    for p in &queue {
        mask.set(p[0] - min[0], p[1] - min[1], p[2] - min[2], 1);
    }
    Ok(Region { bbox, mask, voxels: queue.len() as u64, seed, seed_value, hit_limit })
}

/// Spray: pick along every ray; each hit that is not inside an earlier region of this call
/// starts a new region. Returns the regions in ray order. Rays that hit nothing are skipped.
///
/// Every region is grown by its own seed value, so two regions can share voxels when the
/// seeds of one object differ by more than the tolerance.
pub fn spray(volume: &Volume, rays: &[Ray], vis: &Visibility, opts: &WandOptions, cancel: &CancelToken) -> Result<Vec<Region>> {
    cancel.check()?;
    let mut regions: Vec<Region> = Vec::new();
    for hit in pick_all(volume, rays, vis, opts.seed_depth_vox, opts.seed_drop).into_iter().flatten() {
        cancel.check()?;
        if regions.iter().any(|r| r.contains(hit.voxel)) {
            continue;
        }
        regions.push(grow_region(volume, hit.voxel, opts, cancel)?);
    }
    log::debug!("spray: {} rays, {} regions", rays.len(), regions.len());
    Ok(regions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{in_ball, volume};
    use rvox_core::glam::Vec3;
    use rvox_core::phantom;

    fn grow(v: &Volume, seed: [u32; 3], opts: WandOptions) -> Region {
        grow_region(v, seed, &opts, &CancelToken::new()).unwrap()
    }

    fn exact() -> WandOptions {
        WandOptions { tolerance: 0, ..Default::default() }
    }

    /// A ball with a soft edge, as in a real scan: 200 inside radius 5, falling in a straight
    /// line to the background 10 at radius 9.
    fn soft_ball() -> Volume {
        volume([40, 40, 40], |x, y, z| {
            let d = |a: u32| (a as f64 - 20.0).powi(2);
            let r = (d(x) + d(y) + d(z)).sqrt();
            (10.0 + 190.0 * ((9.0 - r) / 4.0).clamp(0.0, 1.0)) as u8
        })
    }

    #[test]
    fn a_surface_click_on_a_soft_edge_selects_the_object_not_its_rim() {
        let v = soft_ball();
        // Through the middle of voxel row y = z = 20, coming from -x.
        let w = (20.5 / 40.0) - 0.5;
        let ray = Ray { origin: Vec3::new(-1.0, w, w), dir: Vec3::X };
        let vis = Visibility { window: [0.1, 1.0], ..Default::default() };

        // The plain hit is an edge voxel: darker than the inside.
        let hit = crate::pick(&v, &ray, &vis).unwrap();
        assert!(hit.value > 25 && hit.value < 120, "edge value {}", hit.value);
        let rim = grow(&v, hit.voxel, WandOptions::default());
        assert!(rim.voxels < 200, "{} voxels", rim.voxels);

        // The peak behind the hit is the inside of the ball.
        let peak = crate::pick_peak(&v, &ray, &vis, 6.0, 8).unwrap();
        assert_eq!(peak.value, 200);
        assert!(peak.voxel[0] > hit.voxel[0] && peak.voxel[1] == 20 && peak.voxel[2] == 20);
        // Depth 0 is the plain pick.
        assert_eq!(crate::pick_peak(&v, &ray, &vis, 0.0, 8).unwrap(), hit);

        // Spray starts at the peak. With the lower limit only, all voxels above
        // 200 - 100 = 100 join: the ball to about radius 7.1.
        let opts = WandOptions { tolerance: 100, brighter_too: true, seed_depth_vox: 6.0, ..Default::default() };
        let regions = spray(&v, &[ray], &vis, &opts, &CancelToken::new()).unwrap();
        assert_eq!(regions.len(), 1);
        let want = v.as_u8().unwrap().iter().filter(|&&x| x >= 100).count() as u64;
        assert_eq!((regions[0].voxels, regions[0].seed_value), (want, 200));
        assert!(want > 1000);
    }

    #[test]
    fn the_peak_walk_stops_at_the_first_object() {
        // Along x: background, a dim slab (value 120, x 10..14), a gap of 40, a bright slab (250).
        let v = volume([40, 8, 8], |x, _, _| match x {
            10..=13 => 120,
            14..=15 => 40,
            16..=30 => 250,
            _ => 0,
        });
        let w = (4.5 / 8.0 - 0.5) * (8.0 / 40.0);
        let ray = Ray { origin: Vec3::new(-1.0, w, w), dir: Vec3::X };
        let vis = Visibility { window: [0.1, 1.0], ..Default::default() };
        let peak = crate::pick_peak(&v, &ray, &vis, 20.0, 8).unwrap();
        assert_eq!((peak.value, peak.voxel[0]), (120, 10));
    }

    #[test]
    fn the_dense_ball_is_selected_whole() {
        let v = phantom::cube(64);
        let r = grow(&v, [47, 32, 32], exact());
        let radius = 0.09 * 64.0;
        let ideal = 4.0 / 3.0 * std::f64::consts::PI * f64::powi(radius, 3);
        assert!((r.voxels as f64 / ideal - 1.0).abs() < 0.05, "{} voxels, ideal {ideal:.0}", r.voxels);
        assert_eq!((r.seed, r.seed_value, r.hit_limit), ([47, 32, 32], 250, false));
        // exactly the voxels with the value of the ball, and nothing else
        let count = v.as_u8().unwrap().iter().filter(|&&x| x == 250).count();
        assert_eq!(r.voxels as usize, count);
        assert_eq!(r.mask.data.iter().filter(|&&m| m == 1).count(), count);
        assert!(r.contains([47, 32, 32]) && !r.contains([32, 32, 32]) && !r.contains([0, 0, 0]));
        let c = r.centroid_vox();
        for (got, want) in c.iter().zip([0.74 * 64.0, 32.0, 32.0]) {
            assert!((got - want).abs() < 0.3, "{c:?}");
        }
        assert!((r.equivalent_radius_vox() - radius).abs() < 0.1);
        // 16-bit data, tolerance in raw values
        let r16 = grow(&phantom::cube_u16(64), [47, 32, 32], exact());
        assert_eq!((r16.voxels, r16.seed_value), (r.voxels, 250 * 257));
    }

    #[test]
    fn region_helpers_on_small_sets() {
        let v = volume([8, 8, 8], |x, y, z| if (3..5).contains(&x) && y == 2 && z == 1 { 50 } else { 0 });
        let r = grow(&v, [3, 2, 1], exact());
        assert_eq!(r.bbox, VoxelBox::new([3, 2, 1], [2, 1, 1]));
        assert_eq!(r.centroid_vox(), [4.0, 2.5, 1.5]);
        let empty = Region { bbox: VoxelBox::default(), mask: BlockU8::new([0; 3]), voxels: 0, seed: [0; 3], seed_value: 0, hit_limit: false };
        assert_eq!((empty.centroid_vox(), empty.equivalent_radius_vox(), empty.contains([0; 3])), ([0.0; 3], 0.0, false));
        let one = grow(&volume([1, 1, 1], |_, _, _| 7), [0; 3], exact());
        assert_eq!((one.voxels, one.hit_limit, one.centroid_vox()), (1, false, [0.5; 3]));
    }

    #[test]
    fn limits_set_the_flag() {
        let v = phantom::cube(64);
        let seed = [47, 32, 32];
        let full = grow(&v, seed, exact()).voxels;
        let near = grow(&v, seed, WandOptions { max_radius_vox: 3.0, ..exact() });
        assert!(near.hit_limit);
        // 123 voxel positions are within 3 voxels of a voxel
        assert_eq!(near.voxels, 123);
        assert_eq!(near.bbox, VoxelBox::new([44, 29, 29], [7, 7, 7]));
        let wide = grow(&v, seed, WandOptions { max_radius_vox: 40.0, ..exact() });
        assert_eq!((wide.voxels, wide.hit_limit), (full, false));
        let tiny = grow(&v, seed, WandOptions { max_radius_vox: 0.5, ..exact() });
        assert_eq!((tiny.voxels, tiny.hit_limit), (1, true));
        let capped = grow(&v, seed, WandOptions { max_voxels: 10, ..exact() });
        assert_eq!((capped.voxels, capped.hit_limit), (10, true));
        let just = grow(&v, seed, WandOptions { max_voxels: full, ..exact() });
        assert_eq!((just.voxels, just.hit_limit), (full, false));
        let negative = grow(&v, seed, WandOptions { max_radius_vox: -1.0, ..exact() });
        assert_eq!((negative.voxels, negative.hit_limit), (full, false));
    }

    #[test]
    fn six_or_twenty_six_neighbours() {
        let v = volume([4, 4, 4], |x, y, z| if x == y && y == z && x < 3 { 100 } else { 0 });
        assert_eq!(grow(&v, [0; 3], exact()).voxels, 1);
        let r = grow(&v, [0; 3], WandOptions { twenty_six_connected: true, ..exact() });
        assert_eq!(r.voxels, 3);
        assert!(r.contains([2, 2, 2]) && !r.contains([1, 0, 0]));
    }

    #[test]
    fn smoothing_bridges_single_voxel_noise() {
        let noisy = |x: u32, y: u32, z: u32| (x, y, z) != (0, 0, 0) && x % 3 == 1 && y % 3 == 1 && z % 3 == 1;
        let v = volume([9, 9, 9], |x, y, z| if noisy(x, y, z) { 200 } else { 100 });
        let opts = WandOptions { tolerance: 20, ..Default::default() };
        assert_eq!(grow(&v, [0; 3], opts).voxels, 729 - 27);
        // every smoothed voxel is (26 * 100 + 200) / 27 = 104, so nothing is left out
        let r = grow(&v, [0; 3], WandOptions { smooth: 1, ..opts });
        assert_eq!((r.voxels, r.seed_value), (729, 104));
        // a noisy seed: compared with its smoothed value, not with 200
        assert_eq!(grow(&v, [1, 1, 1], opts).voxels, 1);
        assert_eq!(grow(&v, [1, 1, 1], WandOptions { smooth: 1, ..opts }).voxels, 729);
    }

    #[test]
    fn brick_box_means_match_a_direct_computation() {
        // larger than one brick on two axes, values from a fixed rule
        let d = [37u32, 34, 5];
        let v = volume(d, |x, y, z| ((x * 37 + y * 91 + z * 53 + x * y) % 251) as u8);
        for r in [1u32, 3] {
            let mut values = Values::new(&v, r);
            let direct = |p: [u32; 3]| {
                let mut sum = 0u64;
                let r = r as i64;
                for dz in -r..=r {
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let c = |a: usize, o: i64| (p[a] as i64 + o).clamp(0, d[a] as i64 - 1) as u32;
                            sum += v.get(c(0, dx), c(1, dy), c(2, dz)) as u64;
                        }
                    }
                }
                let n = ((2 * r + 1) as u64).pow(3);
                ((sum + n / 2) / n) as u32
            };
            for p in [[0, 0, 0], [31, 31, 0], [32, 31, 2], [36, 33, 4], [5, 32, 1], [33, 7, 3]] {
                assert_eq!(values.at(p), direct(p), "radius {r} at {p:?}");
            }
        }
        // a radius larger than the volume and larger than the limit
        let flat = volume([3, 2, 1], |_, _, _| 80);
        assert_eq!(grow(&flat, [0; 3], WandOptions { smooth: 1000, ..exact() }).voxels, 6);
    }

    #[test]
    fn bad_input_and_cancel() {
        let v = phantom::cube(16);
        let c = CancelToken::new();
        assert!(grow_region(&v, [16, 0, 0], &exact(), &c).is_err());
        assert!(grow_region(&v, [0; 3], &WandOptions { max_voxels: 0, ..exact() }, &c).is_err());
        assert!(grow_region(&v, [0; 3], &WandOptions { max_radius_vox: f32::NAN, ..exact() }, &c).is_err());
        c.cancel();
        assert!(matches!(grow_region(&v, [0; 3], &exact(), &c), Err(Error::Cancelled)));
        assert!(matches!(spray(&v, &[], &Visibility::default(), &exact(), &c), Err(Error::Cancelled)));
    }

    #[test]
    fn spray_gives_one_region_per_object() {
        let v = volume([32, 16, 16], |x, y, z| {
            if in_ball(x, y, z, [8, 8, 8], 4.0) || in_ball(x, y, z, [23, 8, 8], 4.0) { 200 } else { 0 }
        });
        // world size is (1.0, 0.5, 0.5); rays along +z through the voxel column (x, y)
        let ray = |x: u32, y: u32| Ray {
            origin: Vec3::new((x as f32 + 0.5) / 32.0 - 0.5, ((y as f32 + 0.5) / 16.0 - 0.5) * 0.5, -2.0),
            dir: Vec3::Z,
        };
        let vis = Visibility::default();
        let run = |rays: &[Ray]| spray(&v, rays, &vis, &exact(), &CancelToken::new()).unwrap();
        let one = run(&[ray(7, 8), ray(8, 8), ray(9, 9)]);
        assert_eq!(one.len(), 1);
        assert!(one[0].contains([8, 8, 8]));
        let two = run(&[ray(23, 8), ray(0, 0), ray(8, 8), ray(24, 8)]);
        assert_eq!(two.len(), 2);
        assert!(two[0].contains([23, 8, 8]) && two[1].contains([8, 8, 8]), "ray order");
        assert_eq!(two[0].voxels, two[1].voxels);
        assert!(run(&[ray(0, 0)]).is_empty());
        assert!(run(&[]).is_empty());
    }
}
