//! Painting: discs and strokes on a slice, balls, voxel lists, relabel.
//!
//! Every painting call is one undo step, unless a stroke is open (then it is part of
//! that stroke).

use crate::history::keep_before;
use crate::volume::{CHUNK_EDGE, Chunk, LabelVolume, SliceAxis, for_each_chunk, split};

/// Largest brush radius in voxels; larger values are cut to this.
pub const MAX_BRUSH_RADIUS: f32 = 256.0;

/// Below this radius a stroke also paints every voxel its line runs through. From a
/// radius of `sqrt(2) / 2` (0.707) on, the distance test already includes them all,
/// because no point of a voxel is farther than that from its centre.
const THIN_RADIUS: f64 = 0.75;

/// The brush radius that is used: not negative, not above [`MAX_BRUSH_RADIUS`].
fn brush_radius(radius: f32) -> Option<f64> {
    radius.is_finite().then(|| radius.clamp(0.0, MAX_BRUSH_RADIUS) as f64)
}

/// Squared distance from point `p` to the straight segment from `a` to `b`.
///
/// Formula: `t = ((p - a) . (b - a)) / |b - a|^2`, cut to `0..1`, then
/// `d^2 = |p - (a + t * (b - a))|^2`. `t` says how far along the segment the closest
/// point lies (0 = at `a`, 1 = at `b`); `.` is the dot product. Example: segment from
/// (0, 0) to (10, 0), point (4, 3): t = 0.4, closest point (4, 0), d^2 = 9. When `a`
/// and `b` are the same point this is the squared distance to that point.
fn dist2_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if len2 > 0.0 { (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let d = [p[0] - (a[0] + t * ab[0]), p[1] - (a[1] + t * ab[1])];
    d[0] * d[0] + d[1] * d[1]
}

/// First voxel and one past the last voxel whose centre can be in `min..max` on an axis
/// of `n` voxels. One voxel of margin on each side; the exact test comes later.
fn voxel_range(min: f64, max: f64, n: u32) -> (u32, u32) {
    let lo = (min - 1.0).floor().clamp(0.0, n as f64) as u32;
    let hi = (max + 1.0).ceil().clamp(0.0, n as f64) as u32;
    (lo, hi)
}

/// The part of the segment `a`-`b` that lies in the rectangle from `lo` to `hi`, or
/// `None` when it misses it. So a far away end point costs nothing and loses no
/// precision near the slice.
fn clip_segment(a: [f64; 2], b: [f64; 2], lo: [f64; 2], hi: [f64; 2]) -> Option<([f64; 2], [f64; 2])> {
    let d = [b[0] - a[0], b[1] - a[1]];
    // `t` = part of the way from `a` (0) to `b` (1). `enter` / `leave` also remember
    // which side of the rectangle was crossed there.
    let mut enter: (f64, Option<(usize, f64)>) = (0.0, None);
    let mut leave: (f64, Option<(usize, f64)>) = (1.0, None);
    for k in 0..2 {
        if d[k] == 0.0 {
            if a[k] < lo[k] || a[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (near, far) = if d[k] > 0.0 { (lo[k], hi[k]) } else { (hi[k], lo[k]) };
        // Where the segment reaches a side: t = (side - a) / (b - a) on that axis.
        let (t_near, t_far) = ((near - a[k]) / d[k], (far - a[k]) / d[k]);
        if t_near > enter.0 {
            enter = (t_near, Some((k, near)));
        }
        if t_far < leave.0 {
            leave = (t_far, Some((k, far)));
        }
    }
    if enter.0 > leave.0 {
        return None;
    }
    // The point at `t`. An end that was not cut stays exactly as given; a cut end lies
    // exactly on the side it was cut at.
    let at = |(t, side): (f64, Option<(usize, f64)>), end: [f64; 2]| match side {
        None => end,
        Some((k, value)) => {
            let mut p = [a[0] + t * d[0], a[1] + t * d[1]];
            p[k] = value;
            p
        }
    };
    Some((at(enter, a), at(leave, b)))
}

/// Call `f(i, j)` for every pixel of a `w` x `h` slice that the segment `a`-`b` runs
/// through (end points near the slice, see [`clip_segment`]). Two pixels after each
/// other always share an edge, so the line has no gaps.
fn walk_cells(a: [f64; 2], b: [f64; 2], w: u32, h: u32, mut f: impl FnMut(u32, u32)) {
    let mut cell = [a[0].floor() as i64, a[1].floor() as i64];
    let last = [b[0].floor() as i64, b[1].floor() as i64];
    let d = [b[0] - a[0], b[1] - a[1]];
    let mut left = [(last[0] - cell[0]).abs(), (last[1] - cell[1]).abs()];
    loop {
        if cell[0] >= 0 && cell[1] >= 0 && cell[0] < w as i64 && cell[1] < h as i64 {
            f(cell[0] as u32, cell[1] as u32);
        }
        // The part of the way at which the line crosses the next pixel edge of axis k:
        // (position of the edge - start) / (end - start) on that axis.
        let edge = |k: usize| (if d[k] > 0.0 { (cell[k] + 1) as f64 - a[k] } else { cell[k] as f64 - a[k] }) / d[k];
        // Go over the edge that comes first. An axis that reached its last pixel stops.
        let k = match (left[0] > 0, left[1] > 0) {
            (false, false) => break,
            (true, false) => 0,
            (false, true) => 1,
            (true, true) => usize::from(edge(1) < edge(0)),
        };
        cell[k] += if last[k] > cell[k] { 1 } else { -1 };
        left[k] -= 1;
    }
}

impl LabelVolume {
    /// Run `f` as one undo step; inside an open stroke it is part of that stroke.
    pub(crate) fn in_step<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let own = self.stroke.is_none();
        if own {
            self.begin_stroke();
        }
        let r = f(self);
        if own {
            self.end_stroke();
        }
        r
    }

    /// Write one voxel inside an open stroke; true when its value changed.
    fn write_in_stroke(&mut self, x: u32, y: u32, z: u32, label: u8) -> bool {
        if !self.inside(x, y, z) || self.get(x, y, z) == label {
            return false;
        }
        let (key, local) = split(x, y, z);
        keep_before(&mut self.stroke, key, self.chunks.get(&key));
        let chunk = self.chunks.entry(key).or_insert_with(Chunk::empty);
        chunk.write(local, label, &mut self.counts);
        if chunk.used == 0 {
            self.chunks.remove(&key);
        }
        true
    }

    /// Set every voxel of the range `lo..hi` for which `inside` is true. Chunks for
    /// which `near(centre of the chunk)` is false are skipped. Returns the voxels changed.
    fn fill(
        &mut self,
        lo: [u32; 3],
        hi: [u32; 3],
        label: u8,
        near: impl Fn([f64; 3]) -> bool,
        inside: impl Fn([u32; 3]) -> bool,
    ) -> u64 {
        if (0..3).any(|a| lo[a] >= hi[a]) {
            return 0;
        }
        let mut changed = 0;
        for_each_chunk(lo, hi, |key, from, to| {
            // Erasing where nothing was painted has nothing to do.
            if label == 0 && !self.chunks.contains_key(&key) {
                return;
            }
            // Centre of the chunk cube: chunk number * 32 + half an edge (16).
            let half = CHUNK_EDGE as f64 / 2.0;
            let centre = [key.2, key.1, key.0].map(|c| c as f64 * CHUNK_EDGE as f64 + half);
            if !near(centre) {
                return;
            }
            let mut chunk = self.chunks.remove(&key);
            let mut saved = false;
            for z in from[2]..to[2] {
                for y in from[1]..to[1] {
                    for x in from[0]..to[0] {
                        if !inside([x, y, z]) {
                            continue;
                        }
                        let local = split(x, y, z).1;
                        if chunk.as_ref().map_or(0, |c| c.data[local]) == label {
                            continue;
                        }
                        if !saved {
                            keep_before(&mut self.stroke, key, chunk.as_ref());
                            saved = true;
                        }
                        chunk.get_or_insert_with(Chunk::empty).write(local, label, &mut self.counts);
                        changed += 1;
                    }
                }
            }
            if let Some(c) = chunk.filter(|c| c.used > 0) {
                self.chunks.insert(key, c);
            }
        });
        changed
    }

    /// Paint all voxels of one slice whose centre is within `radius` of the segment
    /// `a`-`b`, plus (thin brush) the voxels the segment runs through.
    fn paint_segment(&mut self, axis: SliceAxis, index: u32, a: [f64; 2], b: [f64; 2], radius: f64, label: u8) -> u64 {
        let (ua, va, na) = axis.axes();
        let d = self.dims.as_array();
        if index >= d[na] {
            return 0;
        }
        // Parts of the segment farther than the radius from the slice cannot paint.
        let margin = radius + 1.0;
        let Some((a, b)) = clip_segment(a, b, [-margin; 2], [d[ua] as f64 + margin, d[va] as f64 + margin]) else {
            return 0;
        };
        let (mut lo, mut hi) = ([0u32; 3], [0u32; 3]);
        (lo[ua], hi[ua]) = voxel_range(a[0].min(b[0]) - radius, a[0].max(b[0]) + radius, d[ua]);
        (lo[va], hi[va]) = voxel_range(a[1].min(b[1]) - radius, a[1].max(b[1]) + radius, d[va]);
        (lo[na], hi[na]) = (index, index + 1);

        // Disc / stroke test: a voxel is painted when the distance from its centre
        // (i + 0.5, j + 0.5) to the brush path is at most the radius r, that is
        // d^2 <= r^2 (squares: no square root needed). Example: path = the point
        // (5.5, 5.5), r = 1: the voxel and its 4 edge neighbours (distance 1) are in,
        // the 4 corner neighbours (distance 1.41) are out.
        let r2 = radius * radius;
        // A chunk can be skipped when even its closest voxel centre is too far: farther
        // than r plus half the diagonal of the 32 x 32 square, sqrt(2) * 16.
        let reach = radius + std::f64::consts::SQRT_2 * CHUNK_EDGE as f64 / 2.0;
        let mut changed = self.fill(
            lo,
            hi,
            label,
            |c| dist2_to_segment([c[ua], c[va]], a, b) <= reach * reach,
            |p| dist2_to_segment([p[ua] as f64 + 0.5, p[va] as f64 + 0.5], a, b) <= r2,
        );
        if radius < THIN_RADIUS {
            walk_cells(a, b, d[ua], d[va], |i, j| {
                let mut p = [index; 3];
                p[ua] = i;
                p[va] = j;
                changed += u64::from(self.write_in_stroke(p[0], p[1], p[2], label));
            });
        }
        changed
    }

    /// Filled disc on one slice: every voxel whose centre is within `radius` of
    /// `(u, v)`. The voxel that contains `(u, v)` is always painted, so a radius below
    /// 0.5 paints exactly that voxel. `label` 0 erases. Returns the voxels changed.
    /// Non-finite input or a slice outside the volume paints nothing.
    pub fn paint_disc(&mut self, axis: SliceAxis, index: u32, u: f32, v: f32, radius: f32, label: u8) -> u64 {
        self.paint_stroke(axis, index, &[[u, v]], radius, label)
    }

    /// Discs along the polyline `points`, with no gaps between consecutive points:
    /// every voxel whose centre is within `radius` of the line. Points that are not
    /// finite are left out. Returns the voxels changed.
    pub fn paint_stroke(&mut self, axis: SliceAxis, index: u32, points: &[[f32; 2]], radius: f32, label: u8) -> u64 {
        let Some(radius) = brush_radius(radius) else { return 0 };
        let points: Vec<[f64; 2]> = points
            .iter()
            .filter(|p| p[0].is_finite() && p[1].is_finite())
            .map(|p| [p[0] as f64, p[1] as f64])
            .collect();
        if points.is_empty() {
            return 0;
        }
        self.in_step(|v| {
            if points.len() == 1 {
                return v.paint_segment(axis, index, points[0], points[0], radius, label);
            }
            points.windows(2).map(|s| v.paint_segment(axis, index, s[0], s[1], radius, label)).sum()
        })
    }

    /// Filled ball around `centre` (voxel coordinates, voxel `i` has its centre at
    /// `i + 0.5`). The voxel that contains `centre` is always painted. Returns the
    /// voxels changed.
    pub fn paint_ball(&mut self, centre: [f32; 3], radius: f32, label: u8) -> u64 {
        let Some(r) = brush_radius(radius) else { return 0 };
        if !centre.iter().all(|c| c.is_finite()) {
            return 0;
        }
        let c = centre.map(|c| c as f64);
        let d = self.dims.as_array();
        let (mut lo, mut hi) = ([0u32; 3], [0u32; 3]);
        for a in 0..3 {
            (lo[a], hi[a]) = voxel_range(c[a] - r, c[a] + r, d[a]);
        }
        // Squared distance from the brush centre: dx^2 + dy^2 + dz^2.
        let dist2 = |p: [f64; 3]| (0..3).map(|a| (p[a] - c[a]) * (p[a] - c[a])).sum::<f64>();
        // Half the diagonal of a chunk cube: sqrt(3) * 16.
        let reach = r + 3f64.sqrt() * CHUNK_EDGE as f64 / 2.0;
        self.in_step(|v| {
            let mut changed = v.fill(
                lo,
                hi,
                label,
                |p| dist2(p) <= reach * reach,
                // Ball test: a voxel is painted when its centre (x + 0.5, ...) is at
                // most r from the brush centre: dx^2 + dy^2 + dz^2 <= r^2. Example:
                // centre in the middle of a voxel, r = 1: that voxel and its 6 face
                // neighbours, 7 voxels.
                |p| dist2(p.map(|i| i as f64 + 0.5)) <= r * r,
            );
            // The voxel that contains the centre (matters only for a tiny radius).
            if (0..3).all(|a| c[a] >= 0.0 && c[a] < d[a] as f64) {
                let p = c.map(|c| c.floor() as u32);
                changed += u64::from(v.write_in_stroke(p[0], p[1], p[2], label));
            }
            changed
        })
    }

    /// Set a list of voxels (used for painting on the 3-D surface). Voxels outside the
    /// volume are left out. Returns the voxels changed.
    pub fn paint_voxels(&mut self, voxels: &[[u32; 3]], label: u8) -> u64 {
        self.in_step(|v| voxels.iter().map(|p| u64::from(v.write_in_stroke(p[0], p[1], p[2], label))).sum())
    }

    /// Replace one label value by another everywhere (merge or delete a class). `from`
    /// = 0 is not allowed (it would fill the whole volume) and changes nothing.
    /// Returns the voxels changed.
    pub fn relabel(&mut self, from: u8, to: u8) -> u64 {
        if from == 0 || from == to || self.counts[from as usize] == 0 {
            return 0;
        }
        self.in_step(|v| {
            let mut changed = 0;
            for key in v.sorted_keys() {
                let Some(mut chunk) = v.chunks.remove(&key) else { continue };
                if chunk.data.contains(&from) {
                    keep_before(&mut v.stroke, key, Some(&chunk));
                    for local in 0..chunk.data.len() {
                        if chunk.data[local] == from {
                            chunk.write(local, to, &mut v.counts);
                            changed += 1;
                        }
                    }
                }
                if chunk.used > 0 {
                    v.chunks.insert(key, chunk);
                }
            }
            changed
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Dims;

    fn vol() -> LabelVolume {
        LabelVolume::new(Dims::new(64, 48, 40))
    }

    fn total(v: &LabelVolume) -> u64 {
        v.counts().iter().sum()
    }

    #[test]
    fn disc_counts_for_small_radii() {
        for (r, n) in [(0.0, 1), (0.4, 1), (1.0, 5), (1.5, 9), (2.5, 21)] {
            let mut v = vol();
            assert_eq!(v.paint_disc(SliceAxis::Z, 3, 10.5, 12.5, r, 1), n, "radius {r}");
            assert_eq!(total(&v), n);
            assert_eq!(v.get(10, 12, 3), 1);
            assert_eq!(v.slice(SliceAxis::Z, 3).data.iter().filter(|x| **x == 1).count() as u64, n);
        }
    }

    #[test]
    fn disc_at_the_border_and_outside() {
        // Centre of the corner voxel, r = 1: the voxel and its 2 neighbours.
        let mut v = vol();
        assert_eq!(v.paint_disc(SliceAxis::Z, 0, 0.5, 0.5, 1.0, 1), 3);
        assert_eq!(v.paint_disc(SliceAxis::Z, 0, 63.5, 47.5, 1.0, 1), 3);
        // Point outside the slice, the disc reaches one voxel in.
        assert_eq!(v.paint_disc(SliceAxis::Z, 1, -0.5, 5.5, 1.0, 1), 1);
        assert_eq!(v.paint_disc(SliceAxis::Z, 1, -20.0, 5.5, 1.0, 1), 0);
        assert_eq!(v.paint_disc(SliceAxis::Z, 40, 5.0, 5.0, 3.0, 1), 0);
        assert_eq!(v.paint_disc(SliceAxis::Z, 0, f32::NAN, 5.0, 3.0, 1), 0);
        assert_eq!(v.paint_disc(SliceAxis::Z, 0, 5.0, 5.0, f32::INFINITY, 1), 0);
        // A negative radius counts as 0.
        assert_eq!(v.paint_disc(SliceAxis::Z, 2, 5.2, 5.9, -3.0, 1), 1);
        // A huge radius is cut to the maximum and fills the slice.
        assert_eq!(v.paint_disc(SliceAxis::Z, 5, 30.0, 20.0, 1e30, 1), 64 * 48);
    }

    #[test]
    fn thin_disc_always_paints_the_voxel_under_the_point() {
        // Near a corner the voxel centre is farther than 0.6, it is painted anyway.
        let mut v = vol();
        assert!(v.paint_disc(SliceAxis::Z, 0, 10.99, 10.99, 0.6, 1) >= 1);
        assert_eq!(v.get(10, 10, 0), 1);
    }

    #[test]
    fn disc_crosses_chunk_borders() {
        let mut v = vol();
        assert_eq!(v.paint_disc(SliceAxis::Z, 3, 32.5, 32.5, 2.5, 1), 21);
        assert_eq!(v.chunks.len(), 4);
    }

    #[test]
    fn three_axes_paint_the_right_voxels() {
        let mut v = vol();
        v.paint_disc(SliceAxis::Z, 7, 2.5, 3.5, 0.0, 1);
        v.paint_disc(SliceAxis::Y, 7, 2.5, 3.5, 0.0, 2);
        v.paint_disc(SliceAxis::X, 7, 2.5, 3.5, 0.0, 3);
        assert_eq!(v.get(2, 3, 7), 1);
        assert_eq!(v.get(2, 7, 3), 2);
        assert_eq!(v.get(7, 2, 3), 3);
        assert_eq!(total(&v), 3);
        // The index is checked against the right axis: x has 64, z has 40 slices.
        assert_eq!(v.paint_disc(SliceAxis::X, 50, 1.0, 1.0, 0.0, 1), 1);
        assert_eq!(v.paint_disc(SliceAxis::Y, 48, 1.0, 1.0, 0.0, 1), 0);
        for axis in [SliceAxis::X, SliceAxis::Y, SliceAxis::Z] {
            let mut w = vol();
            assert_eq!(w.paint_disc(axis, 5, 10.5, 10.5, 2.5, 1), 21);
            assert_eq!(w.slice(axis, 5).data.iter().filter(|x| **x == 1).count(), 21);
        }
    }

    #[test]
    fn stroke_has_no_gaps() {
        // Radius 1 along a horizontal line: 3 rows of 21 voxels plus one at each end.
        let mut v = vol();
        assert_eq!(v.paint_stroke(SliceAxis::Z, 0, &[[5.5, 10.5], [25.5, 10.5]], 1.0, 1), 21 * 3 + 2);
        // Thin strokes in many directions are connected through voxel faces.
        for end in [[40.0, 30.0], [3.1, 44.9], [60.0, 2.2], [20.5, 20.5], [0.0, 0.0], [33.3, 12.0]] {
            for radius in [0.0, 0.6, 1.0, 3.0] {
                let mut w = vol();
                let start = [20.7, 20.2];
                w.paint_stroke(SliceAxis::Z, 0, &[start, end], radius, 1);
                let s = w.slice(SliceAxis::Z, 0);
                let mut todo = vec![(start[0] as u32, start[1] as u32)];
                let mut seen = std::collections::HashSet::new();
                while let Some((x, y)) = todo.pop() {
                    if x < 64 && y < 48 && s.get(x, y, 0) == 1 && seen.insert((x, y)) {
                        todo.extend([(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))]);
                    }
                }
                assert_eq!(seen.len() as u64, total(&w), "gap: end {end:?} radius {radius}");
                assert!(seen.contains(&(end[0] as u32, end[1] as u32)), "end missed: {end:?} {radius}");
            }
        }
    }

    #[test]
    fn stroke_over_the_border_and_far_away() {
        let mut v = vol();
        assert_eq!(v.paint_stroke(SliceAxis::Z, 0, &[[-1e30, 5.5], [1e30, 5.5]], 0.0, 1), 64);
        assert_eq!(v.paint_stroke(SliceAxis::Z, 1, &[[-10.0, -10.0], [-10.0, 100.0]], 0.0, 1), 0);
        assert_eq!(v.paint_stroke(SliceAxis::Z, 1, &[], 2.0, 1), 0);
        assert_eq!(v.paint_stroke(SliceAxis::Z, 1, &[[f32::NAN, 1.0]], 2.0, 1), 0);
        // A point that is not finite is left out; the others are joined.
        assert_eq!(v.paint_stroke(SliceAxis::Z, 2, &[[1.5, 1.5], [f32::NAN, 0.0], [4.5, 1.5]], 0.0, 1), 4);
    }

    #[test]
    fn ball_counts_and_clipping() {
        for (r, n) in [(0.0, 1), (1.0, 7), (1.5, 19), (2.5, 81)] {
            let mut v = vol();
            assert_eq!(v.paint_ball([32.5, 32.5, 32.5], r, 1), n, "radius {r}");
            assert_eq!(total(&v), n);
        }
        // At the corner voxel: itself and 3 neighbours.
        let mut v = vol();
        assert_eq!(v.paint_ball([0.5, 0.5, 0.5], 1.0, 1), 4);
        assert_eq!(v.paint_ball([0.5, 0.5, 0.5], 1.0, 1), 0);
        assert_eq!(v.paint_ball([f32::NAN, 0.0, 0.0], 1.0, 1), 0);
        assert_eq!(v.paint_ball([1.0, 1.0, 1.0], f32::NAN, 1), 0);
        assert_eq!(v.paint_ball([-50.0, 0.0, 0.0], 2.0, 1), 0);
        // A tiny ball near a corner of a voxel paints that voxel.
        assert_eq!(v.paint_ball([10.99, 10.99, 10.99], 0.6, 1), 1);
        assert_eq!(v.get(10, 10, 10), 1);
    }

    #[test]
    fn erase_and_voxel_lists() {
        let mut v = vol();
        v.paint_disc(SliceAxis::Z, 3, 10.5, 10.5, 2.5, 1);
        assert_eq!(v.paint_disc(SliceAxis::Z, 3, 10.5, 10.5, 1.0, 0), 5);
        assert_eq!(total(&v), 16);
        assert_eq!(v.paint_disc(SliceAxis::Z, 3, 40.5, 40.5, 5.0, 0), 0);
        assert_eq!(v.paint_ball([10.5, 10.5, 3.5], 10.0, 0), 16);
        assert!(v.is_empty());
        assert_eq!(v.paint_voxels(&[[1, 1, 1], [1, 1, 1], [63, 47, 39], [64, 0, 0]], 4), 2);
        assert_eq!(v.paint_voxels(&[[1, 1, 1]], 0), 1);
        assert_eq!(v.paint_voxels(&[], 1), 0);
        assert_eq!(total(&v), 1);
    }

    #[test]
    fn relabel_merges_and_deletes() {
        let mut v = vol();
        v.paint_voxels(&[[1, 1, 1], [40, 1, 1]], 1);
        v.paint_voxels(&[[2, 2, 2]], 2);
        assert_eq!(v.relabel(1, 2), 2);
        assert_eq!(v.counts()[..2], [0, 3]);
        assert_eq!(v.relabel(2, 0), 3);
        assert!(v.is_empty() && v.chunks.is_empty());
        assert_eq!(v.relabel(0, 1), 0);
        assert_eq!(v.relabel(5, 5), 0);
        assert_eq!(v.relabel(7, 1), 0);
    }

    #[test]
    fn clipping_a_segment() {
        let (lo, hi) = ([0.0, 0.0], [10.0, 10.0]);
        assert_eq!(clip_segment([2.0, 3.0], [4.0, 5.0], lo, hi), Some(([2.0, 3.0], [4.0, 5.0])));
        assert_eq!(clip_segment([-1e30, 5.0], [1e30, 5.0], lo, hi), Some(([0.0, 5.0], [10.0, 5.0])));
        assert_eq!(clip_segment([20.0, 20.0], [-10.0, -10.0], lo, hi), Some(([10.0, 10.0], [0.0, 0.0])));
        assert_eq!(clip_segment([-5.0, 1.0], [-1.0, 9.0], lo, hi), None);
        assert_eq!(clip_segment([-5.0, 8.0], [3.0, 20.0], lo, hi), None);
    }

    #[test]
    fn far_away_points_with_a_wide_brush() {
        let mut v = vol();
        // Radius 1 around the row v = 5.5: three full rows.
        assert_eq!(v.paint_stroke(SliceAxis::Z, 0, &[[-1e30, 5.5], [1e30, 5.5]], 1.0, 1), 64 * 3);
    }

    #[test]
    fn distance_to_a_segment() {
        assert_eq!(dist2_to_segment([4.0, 3.0], [0.0, 0.0], [10.0, 0.0]), 9.0);
        assert_eq!(dist2_to_segment([13.0, 4.0], [0.0, 0.0], [10.0, 0.0]), 25.0);
        assert_eq!(dist2_to_segment([3.0, 4.0], [0.0, 0.0], [0.0, 0.0]), 25.0);
    }
}
