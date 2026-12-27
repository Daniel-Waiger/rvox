//! Rays through the volume: what is visible, what a click hits, what a brush paints.

use rayon::prelude::*;
use rvox_core::glam::Vec3;
use rvox_core::volume::world_to_uvw;
use rvox_core::{ClipBox, ClipPlane, TfLut, Volume};

/// Largest number of samples along one ray (a safety limit for absurd input).
const MAX_STEPS: u64 = 1 << 20;
/// Largest number of brush grid steps from the centre to the rim.
const MAX_BRUSH_STEPS: f32 = 512.0;

/// A ray in world space (the space of rvox-core: volume centred on the origin, longest
/// physical edge 1.0). `dir` does not need to have length 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

/// What counts as visible, taken from the current render settings.
#[derive(Clone, Copy, Debug)]
pub struct Visibility<'a> {
    /// Intensity window, as `RenderSettings::window`.
    pub window: [f32; 2],
    /// `None`: every value above `window[0]` is visible.
    pub lut: Option<&'a TfLut>,
    /// A sample is visible when its lookup-table alpha is >= this (default 0.1).
    pub min_alpha: f32,
    pub clip_box: ClipBox,
    /// Give the plane only when it is enabled (a disabled plane is ignored).
    pub clip_plane: Option<ClipPlane>,
}

impl Default for Visibility<'_> {
    fn default() -> Self {
        Self { window: [0.0, 1.0], lut: None, min_alpha: 0.1, clip_box: ClipBox::default(), clip_plane: None }
    }
}

/// The first visible voxel along a ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickHit {
    /// The voxel that contains the hit sample.
    pub voxel: [u32; 3],
    /// Distance along the ray, world units.
    pub t: f32,
    pub world: Vec3,
    /// Raw value of that voxel.
    pub value: u32,
}

/// Raw voxel values of a volume in memory or memory-mapped.
#[derive(Clone, Copy)]
pub(crate) struct Voxels<'a> {
    data: Data<'a>,
    pub dims: [u32; 3],
}

#[derive(Clone, Copy)]
enum Data<'a> {
    U8(&'a [u8]),
    U16(&'a [u16]),
}

impl<'a> Voxels<'a> {
    pub fn new(volume: &'a Volume) -> Self {
        let data = match volume.as_u8() {
            Some(d) => Data::U8(d),
            // A volume is either 8-bit or 16-bit.
            None => Data::U16(volume.as_u16().unwrap_or(&[])),
        };
        Self { data, dims: volume.dims().as_array() }
    }

    /// Raw value of a voxel; the coordinates must be inside the volume.
    #[inline]
    pub fn get(&self, x: u32, y: u32, z: u32) -> u32 {
        let i = x as usize + self.dims[0] as usize * (y as usize + self.dims[1] as usize * z as usize);
        match self.data {
            Data::U8(d) => d[i] as u32,
            Data::U16(d) => d[i] as u32,
        }
    }
}

/// One volume with one visibility rule, ready to send rays through.
struct Scene<'a> {
    voxels: Voxels<'a>,
    max_value: f32,
    world_size: Vec3,
    /// Distance between two samples on a ray, world units.
    step: f32,
    /// Smallest voxel edge, world units.
    voxel_edge: f32,
    lo: f32,
    inv_range: f32,
    vis: Visibility<'a>,
}

/// The part of a ray inside the clipped volume, cut into samples.
struct March {
    origin: Vec3,
    dir: Vec3,
    t0: f32,
    t1: f32,
    step: f32,
    samples: u64,
}

impl March {
    /// Distance of sample `k` from the ray origin. The path from the entry `t0` to the exit
    /// `t1` is cut into pieces of length `step` (the last one can be shorter) and the sample
    /// is the middle of piece `k`: `(start + end) / 2`. The middle keeps a sample away from
    /// the box faces, where rounding could put it in a voxel outside. Example: t0 = 1,
    /// step = 0.2, sample 2 is at 1.5.
    fn t(&self, k: u64) -> f32 {
        let start = self.t0 + k as f32 * self.step;
        0.5 * (start + (start + self.step).min(self.t1))
    }
}

impl<'a> Scene<'a> {
    /// `None` when nothing can be visible (non-finite settings or an empty clip box).
    fn new(volume: &'a Volume, vis: &Visibility<'a>) -> Option<Self> {
        let [lo, hi] = vis.window;
        if !lo.is_finite() || !hi.is_finite() || !vis.clip_box.min.is_finite() || !vis.clip_box.max.is_finite() {
            return None;
        }
        let clip = vis.clip_box.normalized();
        if clip.min.cmpge(clip.max).any() {
            return None;
        }
        let world_size = volume.world_size();
        let d = volume.dims();
        // Size of one voxel in world units = box edge / number of voxels, per axis.
        // Example: an edge of 1.0 with 500 voxels gives voxels of 0.002.
        let voxel_edge = (world_size / Vec3::new(d.x as f32, d.y as f32, d.z as f32)).min_element();
        if !(voxel_edge > 0.0 && voxel_edge.is_finite()) {
            return None;
        }
        // The window factor of the renderer: 1 / (width of the window), negative when the
        // window is given upside down. A width of 0 is taken as a very small width.
        let inv_range = 1.0 / (hi - lo).abs().max(1e-6) * if hi < lo { -1.0 } else { 1.0 };
        let mut vis = *vis;
        vis.clip_box = clip;
        if !vis.min_alpha.is_finite() {
            vis.min_alpha = 0.1;
        }
        Some(Self {
            voxels: Voxels::new(volume),
            max_value: volume.voxel_type().max_value() as f32,
            world_size,
            // Step of half the smallest voxel edge: a ray cannot jump over a voxel except at
            // its very corner.
            step: 0.5 * voxel_edge,
            voxel_edge,
            lo,
            inv_range,
            vis,
        })
    }

    /// Is a voxel with this raw value visible? The same mapping as the renderer.
    fn visible(&self, raw: u32) -> bool {
        // Window mapping: v is the value as a share of the largest possible value (0..1),
        // t = (v - lo) / (hi - lo), cut to 0..1. Values below the window become 0, above it 1.
        // Example: window 0.2..0.6 and v = 0.3 gives t = 0.25.
        let v = raw as f32 / self.max_value;
        let t = ((v - self.lo) * self.inv_range).clamp(0.0, 1.0);
        let Some(lut) = self.vis.lut else { return t > 0.0 };
        let n = lut.rgba.len();
        if n < 2 {
            // The renderer shows a grey ramp (alpha = t) for an unusable table.
            return t >= self.vis.min_alpha;
        }
        // Lookup table: entry i belongs to t = i / (n - 1). Between two entries the renderer
        // blends them: alpha = a[i] * (1 - f) + a[i + 1] * f, with f the share of the way to
        // the next entry. Example: n = 3, t = 0.75 is at position 1.5, halfway from entry 1
        // to entry 2.
        let pos = t * (n - 1) as f32;
        let i = (pos.floor() as usize).min(n - 2);
        let f = pos - i as f32;
        let alpha = |k: usize| lut.rgba[k][3].clamp(0.0, 1.0);
        alpha(i) * (1.0 - f) + alpha(i + 1) * f >= self.vis.min_alpha
    }

    /// Cut a ray to the clip box and the clip plane. `None` when it misses.
    fn march(&self, ray: &Ray) -> Option<March> {
        let dir = ray.dir.try_normalize()?;
        if !ray.origin.is_finite() || !dir.is_finite() {
            return None;
        }
        // Ray against box ("slab method"), in volume coordinates. A point of the ray is
        // o + t * d. For each axis the ray is between the two faces `min` and `max` for t
        // between (min - o) / d and (max - o) / d. The ray is inside the box where all three
        // ranges overlap: from the largest entry t0 to the smallest exit t1. t0 starts at 0,
        // so a ray that begins inside the box starts at its own origin.
        let o = world_to_uvw(ray.origin, self.world_size);
        let d = dir / self.world_size;
        let (min, max) = (self.vis.clip_box.min, self.vis.clip_box.max);
        let (mut t0, mut t1) = (0.0f32, f32::INFINITY);
        for a in 0..3 {
            if d[a].abs() < 1e-8 {
                if o[a] < min[a] || o[a] > max[a] {
                    return None;
                }
            } else {
                let ta = (min[a] - o[a]) / d[a];
                let tb = (max[a] - o[a]) / d[a];
                t0 = t0.max(ta.min(tb));
                t1 = t1.min(ta.max(tb));
            }
        }
        // Clip plane: points with dot(normal, p) > offset are removed. Along the ray that is
        // dof + t * dn > 0, with dn = dot(normal, dir) and dof = dot(normal, origin) - offset.
        // The plane is crossed at t = -dof / dn; when dn > 0 the ray goes into the removed
        // side there (that t is an exit), otherwise it comes out of it (an entry).
        if let Some(p) = self.vis.clip_plane.filter(|p| p.enabled && !p.offset.is_nan()) {
            let n = p.normal.normalize_or(Vec3::Z);
            let dn = n.dot(dir);
            let dof = n.dot(ray.origin) - p.offset;
            if dn.abs() < 1e-7 {
                if dof > 0.0 {
                    return None;
                }
            } else {
                let tc = -dof / dn;
                if dn > 0.0 {
                    t1 = t1.min(tc);
                } else {
                    t0 = t0.max(tc);
                }
            }
        }
        if !(t1 > t0 && t0.is_finite() && t1.is_finite()) {
            return None;
        }
        // Number of samples = length of the path / step, rounded up. The small amount taken off
        // avoids an extra piece of almost no length that comes only from rounding.
        let samples = (((t1 - t0) / self.step - 1e-3).ceil() as u64).clamp(1, MAX_STEPS);
        Some(March { origin: ray.origin, dir, t0, t1, step: self.step, samples })
    }

    /// The voxel that contains a world point.
    fn voxel_at(&self, p: Vec3) -> [u32; 3] {
        // World to voxel: uvw = p / world_size + 0.5 (0..1 across the box), then
        // voxel = floor(uvw * number of voxels). Example: uvw = 0.5 with 64 voxels is voxel 32.
        // A point exactly on the far face is given to the last voxel.
        let uvw = world_to_uvw(p, self.world_size);
        std::array::from_fn(|a| {
            let n = self.voxels.dims[a];
            ((uvw[a] * n as f32).floor().max(0.0) as u32).min(n - 1)
        })
    }

    /// The brightest sample within `depth_vox` voxels behind sample `k0` (see [`pick_peak`]).
    fn peak_behind(&self, m: &March, k0: u64, hit: PickHit, depth_vox: f32, drop: u32) -> PickHit {
        if !(depth_vox.is_finite() && depth_vox > 0.0) {
            return hit;
        }
        // Number of samples behind the hit = depth / step (the step is half a voxel, so a
        // depth of 4 voxels is 8 more samples).
        let extra = ((depth_vox * self.voxel_edge / self.step + 1e-3).floor() as u64).min(MAX_STEPS);
        let mut best = hit;
        for k in (k0 + 1)..m.samples.min(k0.saturating_add(extra).saturating_add(1)) {
            let t = m.t(k);
            let world = m.origin + m.dir * t;
            let voxel = self.voxel_at(world);
            let value = self.voxels.get(voxel[0], voxel[1], voxel[2]);
            if !self.visible(value) || value.saturating_add(drop) < best.value {
                break;
            }
            if value > best.value {
                best = PickHit { voxel, t, world, value };
            }
        }
        best
    }

    /// The first visible sample: its number and the hit.
    fn first_visible(&self, m: &March) -> Option<(u64, PickHit)> {
        for k in 0..m.samples {
            let t = m.t(k);
            let world = m.origin + m.dir * t;
            let voxel = self.voxel_at(world);
            let value = self.voxels.get(voxel[0], voxel[1], voxel[2]);
            if self.visible(value) {
                return Some((k, PickHit { voxel, t, world, value }));
            }
        }
        None
    }
}

/// First visible voxel along the ray: march from the entry into the clipped volume box in
/// steps of half the smallest voxel edge (world units), read the nearest voxel, map it through
/// the window and the lookup table as the renderer does, stop at the first sample with
/// alpha >= `min_alpha`. `None` when the ray misses or nothing is visible.
pub fn pick(volume: &Volume, ray: &Ray, vis: &Visibility) -> Option<PickHit> {
    let scene = Scene::new(volume, vis)?;
    let march = scene.march(ray)?;
    scene.first_visible(&march).map(|(_, hit)| hit)
}

/// The brightest voxel just behind a surface hit: a better starting point for the 3-D wand
/// than the hit itself.
///
/// Why: the edge of an object in a CT scan is soft. Its grey values rise over a few voxels
/// from the background to the inside. A click on the rendered surface hits one of these
/// edge voxels, whose value is between the two. A wand that starts there selects only a thin
/// rim of similar edge voxels. This function goes on along the ray, at most `depth_vox`
/// voxels (smallest voxel edge) behind the hit, and returns the brightest voxel it meets.
///
/// It stops early when a sample is no longer visible (the ray left the object) or when the
/// value falls more than `drop` raw values below the brightest one so far (the ray is past
/// the first peak and must not run on into a second object behind it).
/// Example: values along the ray 41, 90, 160, 200, 198, 120 with `drop` = 8 give the voxel
/// with 200; the walk stops at 120 because 120 + 8 < 200.
///
/// `depth_vox` that is 0, negative or not finite gives the plain [`pick`] result.
pub fn pick_peak(volume: &Volume, ray: &Ray, vis: &Visibility, depth_vox: f32, drop: u32) -> Option<PickHit> {
    let scene = Scene::new(volume, vis)?;
    let march = scene.march(ray)?;
    scene.first_visible(&march).map(|(k, hit)| scene.peak_behind(&march, k, hit, depth_vox, drop))
}

/// Is a voxel visible: inside the clip box, on the kept side of the clip plane, and with a
/// value that the window and the lookup table show? The same rules as [`pick`] applies to the
/// samples of a ray, here for the centre of one voxel. False for a voxel outside the volume.
pub fn voxel_visible(volume: &Volume, vis: &Visibility, voxel: [u32; 3]) -> bool {
    let Some(scene) = Scene::new(volume, vis) else { return false };
    let d = scene.voxels.dims;
    if (0..3).any(|a| voxel[a] >= d[a]) {
        return false;
    }
    // The centre of voxel i of n lies at uvw = (i + 0.5) / n, in world space at
    // (uvw - 0.5) * box edge. Example: voxel 0 of 4 on an edge of 1.0 is at -0.375.
    let uvw = Vec3::from_array(std::array::from_fn(|a| (voxel[a] as f32 + 0.5) / d[a] as f32));
    let (min, max) = (scene.vis.clip_box.min, scene.vis.clip_box.max);
    if (0..3).any(|a| uvw[a] < min[a] || uvw[a] > max[a]) {
        return false;
    }
    if let Some(p) = scene.vis.clip_plane.filter(|p| p.enabled && !p.offset.is_nan()) {
        // Points with dot(normal, p) > offset are cut away.
        if p.normal.normalize_or(Vec3::Z).dot((uvw - 0.5) * scene.world_size) > p.offset {
            return false;
        }
    }
    scene.visible(scene.voxels.get(voxel[0], voxel[1], voxel[2]))
}

/// [`pick_peak`] for many rays at once, in ray order.
pub(crate) fn pick_all(volume: &Volume, rays: &[Ray], vis: &Visibility, depth_vox: f32, drop: u32) -> Vec<Option<PickHit>> {
    let Some(scene) = Scene::new(volume, vis) else { return vec![None; rays.len()] };
    rays.par_iter()
        .map(|r| {
            let m = scene.march(r)?;
            scene.first_visible(&m).map(|(k, hit)| scene.peak_behind(&m, k, hit, depth_vox, drop))
        })
        .collect()
}

/// Surface painting: for every ray the voxels along it from the hit to `depth_vox` voxels
/// behind the hit that are still visible. A voxel here is the smallest voxel edge. Sorted
/// (by x, then y, then z), no duplicates. A negative or non-finite depth counts as 0.
pub fn surface_voxels(volume: &Volume, rays: &[Ray], vis: &Visibility, depth_vox: f32) -> Vec<[u32; 3]> {
    let Some(scene) = Scene::new(volume, vis) else { return Vec::new() };
    let depth = if depth_vox.is_finite() { depth_vox.max(0.0) } else { 0.0 };
    // Number of samples behind the hit = depth / step. The step is half a voxel, so a depth of
    // 3 voxels is 6 more samples. The small extra guards against rounding.
    let extra = ((depth * scene.voxel_edge / scene.step + 1e-3).floor() as u64).min(MAX_STEPS);
    let mut out: Vec<[u32; 3]> = rays
        .par_iter()
        .flat_map_iter(|ray| {
            let mut found = Vec::new();
            if let Some(m) = scene.march(ray)
                && let Some((k, hit)) = scene.first_visible(&m)
            {
                found.push(hit.voxel);
                for k in (k + 1)..m.samples.min(k.saturating_add(extra).saturating_add(1)) {
                    let v = scene.voxel_at(m.origin + m.dir * m.t(k));
                    if found.last() != Some(&v) && scene.visible(scene.voxels.get(v[0], v[1], v[2])) {
                        found.push(v);
                    }
                }
            }
            found.into_iter()
        })
        .collect();
    out.par_sort_unstable();
    out.dedup();
    out
}

/// Rays for a round brush: screen points inside a circle of `radius_px` around `centre_px`, on
/// a grid of `spacing_px` that has one point at the centre. Pure geometry; the caller turns
/// each point into a [`Ray`] with the camera crate. Row by row, top to bottom, left to right.
///
/// Empty for a negative or non-finite radius, a spacing that is not positive, or a non-finite
/// centre. A spacing finer than 1/512 of the radius is widened to that.
pub fn brush_points(centre_px: [f32; 2], radius_px: f32, spacing_px: f32) -> Vec<[f32; 2]> {
    let finite = centre_px.iter().all(|c| c.is_finite()) && radius_px.is_finite() && spacing_px.is_finite();
    if !finite || radius_px < 0.0 || spacing_px <= 0.0 {
        return Vec::new();
    }
    let s = spacing_px.max(radius_px / MAX_BRUSH_STEPS);
    let n = (radius_px / s + 1e-4).floor() as i32;
    // A grid point (i, j) steps from the centre is inside the circle when
    // (i * s)^2 + (j * s)^2 <= radius^2 (Pythagoras). Example: radius 2, spacing 1 gives
    // 13 points; (2, 0) is inside, (2, 1) is not because 4 + 1 > 4.
    let limit = radius_px * radius_px * (1.0 + 1e-5);
    let mut out = Vec::new();
    for j in -n..=n {
        for i in -n..=n {
            let (dx, dy) = (i as f32 * s, j as f32 * s);
            if dx * dx + dy * dy <= limit {
                out.push([centre_px[0] + dx, centre_px[1] + dy]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::volume;
    use rvox_core::{Dims, phantom};

    /// World coordinate of the centre of voxel `i` of `n` on a world edge of 1.0.
    fn centre(i: u32, n: u32) -> f32 {
        (i as f32 + 0.5) / n as f32 - 0.5
    }

    /// A ray along +x through the voxel row (y, z) = (32, 32) of a 64^3 cube.
    fn along_x() -> Ray {
        Ray { origin: Vec3::new(-2.0, centre(32, 64), centre(32, 64)), dir: Vec3::X }
    }

    fn plane(normal: Vec3, offset: f32) -> Option<ClipPlane> {
        Some(ClipPlane { enabled: true, normal, offset })
    }

    fn boxed(min: Vec3, max: Vec3) -> Visibility<'static> {
        Visibility { clip_box: ClipBox { min, max }, ..Default::default() }
    }

    #[test]
    fn a_ray_hits_the_skin_shell_first() {
        let v = phantom::cube(64);
        let expected = (0..64).find(|&x| v.get(x, 32, 32) > 0).unwrap();
        let hit = pick(&v, &along_x(), &Visibility::default()).unwrap();
        assert_eq!(expected, 4);
        assert_eq!((hit.voxel, hit.value), ([4, 32, 32], 140));
        // the hit sample is inside voxel 4, and t is the distance from the origin
        assert!((hit.world.x - (hit.t - 2.0)).abs() < 1e-5);
        assert!(hit.world.x > 4.0 / 64.0 - 0.5 && hit.world.x < 5.0 / 64.0 - 0.5);
        // the length of dir does not change t
        let long = Ray { dir: Vec3::X * 7.0, ..along_x() };
        assert_eq!(pick(&v, &long, &Visibility::default()).unwrap().voxel, [4, 32, 32]);
    }

    #[test]
    fn the_window_hides_skin_and_body() {
        let v = phantom::cube(64);
        let vis = Visibility { window: [210.0 / 255.0, 1.0], ..Default::default() };
        let expected = (0..64).find(|&x| v.get(x, 32, 32) == 250).unwrap();
        let hit = pick(&v, &along_x(), &vis).unwrap();
        assert_eq!((hit.voxel, hit.value), ([expected, 32, 32], 250));
        // 16-bit data is mapped through the same window
        let hit16 = pick(&phantom::cube_u16(64), &along_x(), &vis).unwrap();
        assert_eq!((hit16.voxel, hit16.value), ([expected, 32, 32], 250 * 257));
    }

    #[test]
    fn the_lookup_table_decides_what_is_visible() {
        let v = phantom::cube(64);
        // only the top fifth of the table is opaque
        let mut lut = TfLut { rgba: vec![[1.0, 1.0, 1.0, 0.0]; 256] };
        for c in lut.rgba.iter_mut().skip(204) {
            c[3] = 1.0;
        }
        let vis = Visibility { lut: Some(&lut), ..Default::default() };
        assert_eq!(pick(&v, &along_x(), &vis).unwrap().value, 250);
        // alpha between two entries is blended: n = 2, alpha = value / 255 * 0.4
        let ramp = TfLut { rgba: vec![[0.0; 4], [0.0, 0.0, 0.0, 0.4]] };
        let at = |min_alpha| pick(&v, &along_x(), &Visibility { lut: Some(&ramp), min_alpha, ..Default::default() }).map(|h| h.value);
        assert_eq!(at(0.1), Some(140)); // 140/255 * 0.4 = 0.22, the sphere (60) gives 0.094
        assert_eq!(at(0.09), Some(140));
        assert_eq!(at(0.3), Some(250)); // 250/255 * 0.4 = 0.39
        assert_eq!(at(0.5), None);
        assert_eq!(at(f32::NAN), Some(140)); // NaN counts as the default 0.1
        // an unusable table behaves like the renderer's grey ramp
        let empty = TfLut { rgba: Vec::new() };
        let vis = Visibility { lut: Some(&empty), min_alpha: 0.5, ..Default::default() };
        assert_eq!(pick(&v, &along_x(), &vis).unwrap().value, 140);
    }

    #[test]
    fn the_clip_box_moves_the_hit() {
        let v = phantom::cube(64);
        let hit = pick(&v, &along_x(), &boxed(Vec3::new(0.5, 0.0, 0.0), Vec3::ONE)).unwrap();
        assert_eq!((hit.voxel, hit.value), ([32, 32, 32], 60));
        // from the other side the cut face is at the max of the box: never a voxel outside
        let back = Ray { origin: Vec3::new(2.0, centre(32, 64), centre(32, 64)), dir: -Vec3::X };
        let hit = pick(&v, &back, &boxed(Vec3::ZERO, Vec3::new(0.5, 1.0, 1.0))).unwrap();
        assert_eq!(hit.voxel, [31, 32, 32]);
        // a box that does not contain the row, an empty box, a non-finite box
        assert!(pick(&v, &along_x(), &boxed(Vec3::new(0.0, 0.6, 0.0), Vec3::ONE)).is_none());
        assert!(pick(&v, &along_x(), &boxed(Vec3::new(0.5, 0.0, 0.0), Vec3::new(0.5, 1.0, 1.0))).is_none());
        assert!(pick(&v, &along_x(), &boxed(Vec3::splat(f32::NAN), Vec3::ONE)).is_none());
    }

    #[test]
    fn a_clip_plane_hides_the_near_half() {
        let v = phantom::cube(64);
        let hit_with = |clip_plane| pick(&v, &along_x(), &Visibility { clip_plane, ..Default::default() }).map(|h| h.voxel[0]);
        // removes dot((-1,0,0), p) > 0, that is x < 0
        assert_eq!(hit_with(plane(-Vec3::X, 0.0)), Some(32));
        // removes the far half: the near hit stays
        assert_eq!(hit_with(plane(Vec3::X, 0.0)), Some(4));
        // everything removed; a disabled plane changes nothing
        assert_eq!(hit_with(plane(Vec3::X, -1.0)), None);
        assert_eq!(hit_with(Some(ClipPlane { enabled: false, normal: Vec3::X, offset: -1.0 })), Some(4));
        // a plane parallel to the ray keeps or removes the whole ray
        assert_eq!(hit_with(plane(Vec3::Y, 0.5)), Some(4));
        assert_eq!(hit_with(plane(Vec3::Y, -0.5)), None);
        assert_eq!(hit_with(plane(Vec3::X, f32::NAN)), Some(4));
    }

    #[test]
    fn misses_and_rays_from_inside() {
        let v = phantom::cube(64);
        let vis = Visibility::default();
        let ray = |o: Vec3, dir: Vec3| Ray { origin: o, dir };
        assert!(pick(&v, &ray(Vec3::new(-2.0, 2.0, 0.0), Vec3::X), &vis).is_none(), "passes beside the box");
        assert!(pick(&v, &ray(along_x().origin, -Vec3::X), &vis).is_none(), "points away");
        assert!(pick(&v, &ray(Vec3::new(-2.0, centre(0, 64), 0.0), Vec3::X), &vis).is_none(), "only air");
        assert!(pick(&v, &ray(Vec3::ZERO, Vec3::ZERO), &vis).is_none());
        assert!(pick(&v, &ray(Vec3::splat(f32::NAN), Vec3::X), &vis).is_none());
        assert!(pick(&v, &ray(Vec3::splat(1e30), -Vec3::ONE), &vis).is_none());
        assert!(pick(&v, &along_x(), &Visibility { window: [f32::NAN, 1.0], ..Default::default() }).is_none());
        let inside = ray(Vec3::new(0.0, centre(32, 64), centre(32, 64)), Vec3::X);
        let hit = pick(&v, &inside, &vis).unwrap();
        assert_eq!((hit.voxel, hit.value), ([32, 32, 32], 60));
        assert!(hit.t > 0.0 && hit.t < 1.0 / 64.0);
    }

    #[test]
    fn anisotropic_voxels_and_one_voxel_volumes() {
        // voxels twice as long in z: world size (0.5, 0.5, 1.0)
        let v = phantom::generate(Dims::new(32, 32, 32), [10.0, 10.0, 20.0]);
        let ray = Ray { origin: Vec3::new(0.004, 0.004, -3.0), dir: Vec3::Z };
        let expected = (0..32).find(|&z| v.get(16, 16, z) > 0).unwrap();
        assert_eq!(pick(&v, &ray, &Visibility::default()).unwrap().voxel, [16, 16, expected]);
        let one = volume([1, 1, 1], |_, _, _| 9);
        let ray = Ray { origin: Vec3::new(-2.0, 0.0, 0.0), dir: Vec3::X };
        assert_eq!(pick(&one, &ray, &Visibility::default()).unwrap().voxel, [0, 0, 0]);
        assert_eq!(surface_voxels(&one, &[ray], &Visibility::default(), 100.0), vec![[0, 0, 0]]);
    }

    #[test]
    fn surface_voxels_follow_the_depth() {
        // a wall from x = 4 to x = 11 with an empty layer at x = 6
        let v = volume([16, 8, 8], |x, _, _| if (4..12).contains(&x) && x != 6 { 200 } else { 0 });
        let ray = |y: u32| Ray { origin: Vec3::new(-2.0, centre(y, 8) * 0.5, centre(4, 8) * 0.5), dir: Vec3::X };
        let vis = Visibility::default();
        let at = |d: f32| surface_voxels(&v, &[ray(3)], &vis, d);
        assert_eq!(at(0.0), vec![[4, 3, 4]]);
        assert_eq!(at(1.0), vec![[4, 3, 4], [5, 3, 4]]);
        assert_eq!(at(3.0), vec![[4, 3, 4], [5, 3, 4], [7, 3, 4]]); // x = 6 is not visible
        assert_eq!(at(100.0).len(), 7);
        assert_eq!(at(-1.0), at(0.0));
        assert_eq!(at(f32::NAN), at(0.0));
        // several rays: sorted by x, then y; the repeated ray adds nothing
        let many = surface_voxels(&v, &[ray(5), ray(2), ray(5)], &vis, 1.0);
        assert_eq!(many, vec![[4, 2, 4], [4, 5, 4], [5, 2, 4], [5, 5, 4]]);
        assert!(surface_voxels(&v, &[], &vis, 1.0).is_empty());
        let miss = Ray { origin: Vec3::splat(5.0), dir: Vec3::X };
        assert!(surface_voxels(&v, &[miss], &vis, 1.0).is_empty());
    }

    #[test]
    fn brush_points_count_and_symmetry() {
        assert_eq!(brush_points([0.0, 0.0], 1.0, 1.0).len(), 5);
        let p = brush_points([10.0, 20.0], 2.0, 1.0);
        assert_eq!(p.len(), 13);
        assert!(p.contains(&[10.0, 20.0]));
        for q in &p {
            assert!((q[0] - 10.0).powi(2) + (q[1] - 20.0).powi(2) <= 4.0 + 1e-4);
            assert!(p.contains(&[20.0 - q[0], q[1]]), "mirror x");
            assert!(p.contains(&[q[0], 40.0 - q[1]]), "mirror y");
            assert!(p.contains(&[10.0 + (q[1] - 20.0), 20.0 + (q[0] - 10.0)]), "swap axes");
        }
        // about pi * r^2 / s^2 points
        let n = brush_points([0.0, 0.0], 50.0, 1.0).len() as f32;
        assert!((n / (std::f32::consts::PI * 2500.0) - 1.0).abs() < 0.01);
        assert_eq!(brush_points([3.0, 4.0], 0.0, 1.0), vec![[3.0, 4.0]]);
        assert_eq!(brush_points([3.0, 4.0], 2.0, 5.0), vec![[3.0, 4.0]]);
        assert!(brush_points([0.0, 0.0], -1.0, 1.0).is_empty());
        assert!(brush_points([0.0, 0.0], 1.0, 0.0).is_empty());
        assert!(brush_points([f32::NAN, 0.0], 1.0, 1.0).is_empty());
        assert!(brush_points([0.0, 0.0], f32::INFINITY, 1.0).is_empty());
        assert!(brush_points([0.0, 0.0], 1e6, 1e-6).len() < 900_000);
    }
}
