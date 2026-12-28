//! Crop regions: a named box, cylinder or freeform outline that marks a part of a volume.
//!
//! All lengths are micrometres from the corner of voxel (0, 0, 0) of the volume, so a region stays
//! in its place when the scan is loaded again at another resolution. The centre of voxel
//! `(i, j, k)` is at `(i + 0.5, j + 0.5, k + 0.5) * voxel size`.
//!
//! The frame of a region has its origin in the centre of the region and its axes along the
//! columns of [`CropRegion::axes`]:
//!
//! ```text
//! axes = Rz(c) * Ry(b) * Rx(a)     angles_deg = [a, b, c]
//! ```
//!
//! that is a turn about the X axis of the volume, then about its Y axis, then about its Z axis.
//! A positive angle turns X towards Y, Y towards Z and Z towards X.
//!
//! * **Box**: all points with `|x|, |y|, |z|` up to half the size.
//! * **Cylinder**: the axis is z of the frame; size x and y are the two diameters.
//! * **Freeform**: z of the frame is the direction in which the user looked. The outline lies in
//!   the plane z = 0. With an eye point the outline grows with the distance from the eye:
//!   a point `(x, y, z)` is inside when `eye + ((x, y) - eye) / w` is inside the outline, with
//!   `w = (z - eye.z) / (0 - eye.z)`.

use glam::{DMat3, DQuat, DVec2, DVec3, EulerRot};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// The outline of a freeform region.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    /// The closed outline in the middle plane of the region, as fractions of half its width and
    /// height: -1 and 1 are the edges. The last point is joined to the first.
    pub points: Vec<[f64; 2]>,
    /// The eye of a perspective view, in the frame of the region (micrometres, z below the near
    /// limit). `None`: parallel lines of sight.
    pub eye: Option<[f64; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CropShape {
    Box,
    Cylinder,
    Freeform(Outline),
}

impl CropShape {
    pub fn name(&self) -> &'static str {
        match self {
            CropShape::Box => "Box",
            CropShape::Cylinder => "Cylinder",
            CropShape::Freeform(_) => "Freeform",
        }
    }
}

/// A part of a volume that can be saved as a scan of its own. See the module text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CropRegion {
    pub name: String,
    pub shape: CropShape,
    pub centre_um: [f64; 3],
    /// Edge lengths along the axes of the region. For a freeform region x and y are the width and
    /// the height of the outline in the middle of its depth.
    pub size_um: [f64; 3],
    /// Turns about the X, the Y and the Z axis of the volume, done in this order.
    pub angles_deg: [f64; 3],
}

/// How the axes of a region lie along the axes of the volume: region axis `i` is volume axis
/// `axes[i]`, in the opposite direction when `flip[i]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permutation {
    pub axes: [usize; 3],
    pub flip: [bool; 3],
}

impl Permutation {
    pub fn is_identity(&self) -> bool {
        self.axes == [0, 1, 2] && self.flip == [false; 3]
    }
}

/// The rotation for three angles in degrees. Entries that are 0 or 1 but for rounding are made
/// exact, so that turns by 90 degrees are exact.
pub fn axes_from_angles(angles_deg: [f64; 3]) -> DMat3 {
    let [a, b, c] = angles_deg.map(|d| if d.is_finite() { d.to_radians() } else { 0.0 });
    let m = DMat3::from_rotation_z(c) * DMat3::from_rotation_y(b) * DMat3::from_rotation_x(a);
    let snap = |v: f64| if (v - v.round()).abs() < 1e-12 { v.round() } else { v };
    DMat3::from_cols_array(&m.to_cols_array().map(snap))
}

/// The angles of [`axes_from_angles`] for a rotation, each from -180 to 180 degrees.
pub fn angles_from_axes(axes: DMat3) -> [f64; 3] {
    let (z, y, x) = DQuat::from_mat3(&axes).normalize().to_euler(EulerRot::ZYX);
    // "+ 0.0" makes 0 of -0.
    [x, y, z].map(|r| r.to_degrees() + 0.0)
}

impl CropRegion {
    pub fn axes(&self) -> DMat3 {
        axes_from_angles(self.angles_deg)
    }
    pub fn centre(&self) -> DVec3 {
        DVec3::from(self.centre_um)
    }
    pub fn half(&self) -> DVec3 {
        DVec3::from(self.size_um) * 0.5
    }

    /// All numbers can be used, and no edge is shorter than `min_edge`.
    pub fn is_valid(&self, min_edge: f64) -> bool {
        let finite = self.centre_um.iter().chain(&self.size_um).chain(&self.angles_deg).all(|v| v.is_finite());
        let outline = match &self.shape {
            CropShape::Freeform(o) => {
                o.points.len() >= 3
                    && o.points.iter().flatten().all(|v| v.is_finite())
                    && o.eye.is_none_or(|e| e.iter().all(|v| v.is_finite()) && e[2] < -0.5 * self.size_um[2])
            }
            _ => true,
        };
        finite && outline && self.size_um.iter().all(|&s| s >= min_edge && s > 0.0)
    }

    /// The axes of the region lie along the axes of the volume (no turn, or turns by 90 degrees).
    pub fn permutation(&self) -> Option<Permutation> {
        let m = self.axes();
        let mut p = Permutation { axes: [0; 3], flip: [false; 3] };
        for i in 0..3 {
            let c = m.col(i);
            let a = (0..3).find(|&a| c[a].abs() == 1.0)?;
            p.axes[i] = a;
            p.flip[i] = c[a] < 0.0;
        }
        Some(p)
    }

    /// The region as a solid that can answer questions fast.
    pub fn solid(&self) -> Solid {
        let half = self.half();
        let kind = match &self.shape {
            CropShape::Box => Kind::Box,
            CropShape::Cylinder => Kind::Cylinder,
            CropShape::Freeform(o) => {
                Kind::Freeform { points: o.points.iter().map(|p| DVec2::new(p[0] * half.x, p[1] * half.y)).collect(), eye: o.eye.map(DVec3::from) }
            }
        };
        let axes = self.axes();
        Solid { centre: self.centre(), half, to_frame: axes.transpose(), axes, kind }
    }

    /// Move the two ends along z of the frame, given as distances from the present centre. A
    /// freeform region keeps its lines of sight: its centre and its outline follow the new middle.
    pub fn set_ends(&mut self, near: f64, far: f64) {
        let (mut near, far) = (near.min(far), near.max(far));
        let axes = self.axes();
        let mut shift = DVec3::ZERO;
        if let CropShape::Freeform(Outline { eye: Some(eye), .. }) = &mut self.shape {
            // The near end stays in front of the eye.
            near = near.max(eye[2] + 0.02 * (far - eye[2]).max(0.0));
            let mid = 0.5 * (near + far);
            let w = (mid - eye[2]) / -eye[2];
            shift.x = eye[0] * (1.0 - w);
            shift.y = eye[1] * (1.0 - w);
            self.size_um[0] *= w;
            self.size_um[1] *= w;
            *eye = [eye[0] - shift.x, eye[1] - shift.y, eye[2] - mid];
        }
        shift.z = 0.5 * (near + far);
        self.size_um[2] = far - near;
        self.centre_um = (self.centre() + axes * shift).into();
    }

    /// A freeform region from an outline that was drawn on the screen.
    ///
    /// `axes`: the view (columns: right, down, away from the viewer). `points`: the outline in a
    /// plane at right angles to the view, in volume coordinates. `eye`: the eye of a perspective
    /// view. `near` and `far`: volume points in the two end planes. `None` when the outline has no
    /// area.
    pub fn from_outline(name: &str, axes: DMat3, points: &[DVec3], eye: Option<DVec3>, near: DVec3, far: DVec3) -> Option<Self> {
        let first = *points.first()?;
        let angles_deg = angles_from_axes(axes);
        let axes = axes_from_angles(angles_deg);
        let to_frame = axes.transpose();
        let flat: Vec<DVec2> = points.iter().map(|p| (to_frame * (*p - first)).truncate()).collect();
        let (lo, hi) = flat.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let (mid, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        if points.len() < 3 || !half.is_finite() || half.min_element() <= 0.0 {
            return None;
        }
        let centre = first + axes * mid.extend(0.0);
        let eye = eye.map(|e| to_frame * (e - centre));
        if eye.is_some_and(|e| e.z >= 0.0) {
            return None;
        }
        let outline = Outline { points: flat.iter().map(|p| ((*p - mid) / half).into()).collect(), eye: eye.map(Into::into) };
        let mut region = Self {
            name: name.to_string(),
            shape: CropShape::Freeform(outline),
            centre_um: centre.into(),
            size_um: [2.0 * half.x, 2.0 * half.y, 1.0],
            angles_deg,
        };
        region.set_ends((to_frame * (near - centre)).z, (to_frame * (far - centre)).z);
        region.is_valid(0.0).then_some(region)
    }
}

#[derive(Clone, Debug)]
enum Kind {
    Box,
    Cylinder,
    Freeform { points: Vec<DVec2>, eye: Option<DVec3> },
}

/// A region prepared for tests of many points.
#[derive(Clone, Debug)]
pub struct Solid {
    centre: DVec3,
    half: DVec3,
    axes: DMat3,
    to_frame: DMat3,
    kind: Kind,
}

/// Sum of the turns of the closed outline around `p`; 0 = outside.
fn winding(points: &[DVec2], p: DVec2) -> i32 {
    let mut n = 0;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let (up, down) = (a.y <= p.y && b.y > p.y, a.y > p.y && b.y <= p.y);
        if up || down {
            let side = (b - *a).perp_dot(p - *a);
            n += i32::from(up && side > 0.0) - i32::from(down && side < 0.0);
        }
    }
    n
}

impl Solid {
    /// A point of the volume in the frame of the region.
    pub fn to_frame(&self, p: DVec3) -> DVec3 {
        self.to_frame * (p - self.centre)
    }
    /// A point of the frame in the volume.
    pub fn to_volume(&self, q: DVec3) -> DVec3 {
        self.centre + self.axes * q
    }

    /// Size of the outline at depth `z`, as a factor of its size in the middle plane.
    fn grow(eye: Option<DVec3>, z: f64) -> f64 {
        eye.map_or(1.0, |e| (z - e.z) / -e.z)
    }

    pub fn contains(&self, p: DVec3) -> bool {
        let q = self.to_frame(p);
        if q.z.abs() > self.half.z {
            return false;
        }
        match &self.kind {
            Kind::Box => q.x.abs() <= self.half.x && q.y.abs() <= self.half.y,
            Kind::Cylinder => (q.truncate() / self.half.truncate()).length_squared() <= 1.0,
            Kind::Freeform { points, eye } => {
                let e = eye.map_or(DVec2::ZERO, |e| e.truncate());
                winding(points, e + (q.truncate() - e) / Self::grow(*eye, q.z)) != 0
            }
        }
    }

    /// The smallest box along the axes of the region that holds it, in its frame.
    pub fn frame_bounds(&self) -> (DVec3, DVec3) {
        let (mut lo, mut hi) = (-self.half, self.half);
        if let Kind::Freeform { eye: Some(e), .. } = &self.kind {
            for z in [-self.half.z, self.half.z] {
                let w = Self::grow(Some(*e), z);
                for s in [-1.0, 1.0] {
                    let p = (e.truncate() + (s * self.half.truncate() - e.truncate()) * w).extend(z);
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
        }
        (lo, hi)
    }

    /// The smallest box along the axes of the volume that holds the region.
    pub fn volume_bounds(&self) -> (DVec3, DVec3) {
        let around = |points: &mut dyn Iterator<Item = DVec3>| {
            points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)))
        };
        match &self.kind {
            Kind::Box => around(&mut (0..8).map(|i| {
                let s = DVec3::new((i & 1) as f64, (i >> 1 & 1) as f64, (i >> 2) as f64) * 2.0 - 1.0;
                self.to_volume(s * self.half)
            })),
            Kind::Cylinder => {
                // A disc with the half axes u and v reaches sqrt(u_i^2 + v_i^2) along axis i.
                let (u, v, w) = (self.axes.x_axis * self.half.x, self.axes.y_axis * self.half.y, self.axes.z_axis * self.half.z);
                let r = (u * u + v * v).map(f64::sqrt) + w.abs();
                (self.centre - r, self.centre + r)
            }
            Kind::Freeform { points, eye } => {
                let e = eye.map_or(DVec2::ZERO, |e| e.truncate());
                around(&mut [-self.half.z, self.half.z].into_iter().flat_map(|z| {
                    let w = Self::grow(*eye, z);
                    points.iter().map(move |p| self.to_volume((e + (*p - e) * w).extend(z)))
                }))
            }
        }
    }

    /// The numbers `k` of `0..n` for which the point `start + k * step` is inside, as ranges in
    /// rising order. One call for a row of voxels costs about as much as a few point tests.
    pub fn spans(&self, start: DVec3, step: DVec3, n: usize, out: &mut Vec<Range<usize>>) {
        out.clear();
        let (a, d) = (self.to_frame(start), self.to_frame * step);
        // Between the two ends.
        let Some((t0, t1)) = slab(a.z, d.z, self.half.z, (0.0, n as f64)) else { return };
        let mut push = |from: f64, to: f64| {
            let (from, to) = (from.max(t0).ceil().max(0.0) as usize, (to.min(t1).floor() + 1.0).clamp(0.0, n as f64) as usize);
            // Two spans that meet in one voxel share it.
            let from = out.last().map_or(from, |r: &Range<usize>| from.max(r.end));
            if from < to {
                out.push(from..to);
            }
        };
        match &self.kind {
            Kind::Box => {
                if let Some(t) = slab(a.x, d.x, self.half.x, (t0, t1)).and_then(|t| slab(a.y, d.y, self.half.y, t)) {
                    push(t.0, t.1);
                }
            }
            Kind::Cylinder => {
                let (p, v) = (a.truncate() / self.half.truncate(), d.truncate() / self.half.truncate());
                let (aa, bb, cc) = (v.length_squared(), p.dot(v), p.length_squared() - 1.0);
                if aa < 1e-24 {
                    if cc <= 0.0 {
                        push(t0, t1);
                    }
                } else if bb * bb - aa * cc >= 0.0 {
                    let root = (bb * bb - aa * cc).sqrt();
                    push((-bb - root) / aa, (-bb + root) / aa);
                }
            }
            Kind::Freeform { points, eye } => {
                // Seen from the eye, the row is a straight line in the plane of the outline:
                // (U, V) / w with U, V and w linear in t. An edge of the outline crosses that line
                // when its two ends lie on two sides of it.
                let e = eye.map_or(DVec2::ZERO, |e| e.truncate());
                let (w, dw) = eye.map_or((1.0, 0.0), |e| ((a.z - e.z) / -e.z, d.z / -e.z));
                let h = (e * (w - 1.0) + a.truncate()).extend(w);
                let dh = (e * dw + d.truncate()).extend(dw);
                let line = h.cross(dh);
                if line.length_squared() < 1e-18 * h.length_squared().max(1e-30) * dh.length_squared().max(1e-30) || line == DVec3::ZERO {
                    // The row runs along a line of sight: one point of the outline plane.
                    if winding(points, h.truncate() / h.z) != 0 {
                        push(t0, t1);
                    }
                    return;
                }
                let side = |p: DVec2| line.dot(p.extend(1.0)) >= 0.0;
                let mut crossings: Vec<(f64, i32)> = Vec::new();
                for (i, p) in points.iter().enumerate() {
                    let q = points[(i + 1) % points.len()];
                    let (sp, sq) = (side(*p), side(q));
                    if sp != sq {
                        // cross(q - p, (U, V) - w p) = 0, linear in t.
                        let edge = q - *p;
                        let at = edge.perp_dot(h.truncate() - *p * h.z);
                        let slope = edge.perp_dot(dh.truncate() - *p * dh.z);
                        let t = -at / slope;
                        // Only the part of the row in front of the eye.
                        if t.is_finite() && w + dw * t > 0.0 {
                            crossings.push((t, if sq { 1 } else { -1 }));
                        }
                    }
                }
                // The count starts where the row is far away in the plane of the outline: there
                // it is outside. That is the end of the row next to the eye.
                let backwards = dw < 0.0;
                crossings.sort_by(|x, y| if backwards { y.0.total_cmp(&x.0) } else { x.0.total_cmp(&y.0) });
                let (mut count, mut open) = (0, None);
                let mut found: Vec<(f64, f64)> = Vec::new();
                for (t, turn) in crossings {
                    let before = count;
                    count += turn;
                    if before == 0 {
                        open = Some(t);
                    } else if count == 0
                        && let Some(from) = open.take()
                    {
                        found.push((from.min(t), from.max(t)));
                    }
                }
                if let Some(from) = open {
                    found.push(if backwards { (f64::NEG_INFINITY, from) } else { (from, f64::INFINITY) });
                }
                if backwards {
                    found.reverse();
                }
                for (from, to) in found {
                    push(from, to);
                }
            }
        }
    }
}

/// The part of `within` where `|a + d t| <= half`.
fn slab(a: f64, d: f64, half: f64, within: (f64, f64)) -> Option<(f64, f64)> {
    let t = if d.abs() < 1e-12 * half.max(1e-30) {
        if a.abs() > half {
            return None;
        }
        within
    } else {
        let (p, q) = ((-half - a) / d, (half - a) / d);
        (within.0.max(p.min(q)), within.1.min(p.max(q)))
    };
    (t.0 <= t.1).then_some(t)
}

/// Fewer points for the same outline: points are left out while the outline moves by less than
/// `tolerance` (the way of Ramer, Douglas and Peucker). The outline is open here; a drawn outline
/// is closed by the line from its last point to its first.
pub fn simplify_outline(points: &[DVec2], tolerance: f64) -> Vec<DVec2> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut parts = vec![(0, points.len() - 1)];
    while let Some((i, j)) = parts.pop() {
        let (a, ab) = (points[i], points[j] - points[i]);
        let distance = |p: DVec2| {
            let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
            (p - a - ab * t).length()
        };
        let far = (i + 1..j).map(|k| (k, distance(points[k]))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((k, d)) = far
            && d > tolerance
        {
            keep[k] = true;
            parts.extend([(i, k), (k, j)]);
        }
    }
    points.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(shape: CropShape, centre: [f64; 3], size: [f64; 3], angles: [f64; 3]) -> CropRegion {
        CropRegion { name: "r".into(), shape, centre_um: centre, size_um: size, angles_deg: angles }
    }

    /// An L, drawn against the clock on the screen.
    fn ell(eye: Option<[f64; 3]>) -> CropShape {
        CropShape::Freeform(Outline { points: vec![[-1.0, -1.0], [0.0, -1.0], [0.0, 0.2], [1.0, 0.2], [1.0, 1.0], [-1.0, 1.0]], eye })
    }

    /// Numbers that look random, from 0 to 1.
    fn random(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = *seed;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn random_point(seed: &mut u64) -> DVec3 {
        DVec3::new(random(seed), random(seed), random(seed))
    }

    #[test]
    fn a_turn_is_about_x_then_y_then_z() {
        let near = |a: DVec3, b: DVec3| assert!((a - b).length() < 1e-12, "{a} {b}");
        near(axes_from_angles([90.0, 0.0, 0.0]) * DVec3::Y, DVec3::Z);
        near(axes_from_angles([0.0, 90.0, 0.0]) * DVec3::Z, DVec3::X);
        near(axes_from_angles([0.0, 0.0, 90.0]) * DVec3::X, DVec3::Y);
        // X first: Y goes to Z, then the turn about Y takes Z to X.
        near(axes_from_angles([90.0, 90.0, 0.0]) * DVec3::Y, DVec3::X);
        let mut seed = 1;
        for _ in 0..200 {
            let a = (random_point(&mut seed) - 0.5) * DVec3::new(358.0, 178.0, 358.0);
            let back = angles_from_axes(axes_from_angles(a.into()));
            assert!((DVec3::from(back) - a).length() < 1e-6, "{a} {back:?}");
        }
        assert_eq!(angles_from_axes(DMat3::IDENTITY), [0.0; 3]);
    }

    #[test]
    fn turns_by_right_angles_are_permutations() {
        let p = |angles| region(CropShape::Box, [0.0; 3], [1.0; 3], angles).permutation();
        assert!(p([0.0; 3]).unwrap().is_identity());
        assert!(p([360.0, 0.0, -360.0]).unwrap().is_identity());
        assert_eq!(p([0.0, 0.0, 90.0]), Some(Permutation { axes: [1, 0, 2], flip: [false, true, false] }));
        assert_eq!(p([180.0, 0.0, 0.0]), Some(Permutation { axes: [0, 1, 2], flip: [false, true, true] }));
        assert_eq!(p([0.0, 0.0, 89.99]), None);
        for a in 0..4 {
            for b in 0..4 {
                for c in 0..4 {
                    let q = p([a as f64 * 90.0, b as f64 * 90.0, c as f64 * 90.0]).unwrap();
                    let mut axes = q.axes;
                    axes.sort();
                    assert_eq!(axes, [0, 1, 2]);
                }
            }
        }
    }

    #[test]
    fn points_in_a_box() {
        let s = region(CropShape::Box, [10.0, 20.0, 30.0], [8.0, 4.0, 2.0], [0.0; 3]).solid();
        assert!(s.contains(DVec3::new(13.9, 21.9, 30.9)) && !s.contains(DVec3::new(14.1, 20.0, 30.0)) && !s.contains(DVec3::new(10.0, 20.0, 31.1)));
        // The long side turned towards Y.
        let s = region(CropShape::Box, [10.0, 20.0, 30.0], [8.0, 4.0, 2.0], [0.0, 0.0, 90.0]).solid();
        assert!(s.contains(DVec3::new(10.0, 23.9, 30.0)) && !s.contains(DVec3::new(13.0, 20.0, 30.0)));
        // Half way: the corner of the turned box is on the X axis of the volume.
        let s = region(CropShape::Box, [0.0; 3], [2.0, 2.0, 2.0], [0.0, 0.0, 45.0]).solid();
        assert!(s.contains(DVec3::new(1.41, 0.0, 0.0)) && !s.contains(DVec3::new(1.0, 1.0, 0.0)));
    }

    #[test]
    fn points_in_a_cylinder() {
        let s = region(CropShape::Cylinder, [0.0; 3], [4.0, 2.0, 10.0], [0.0; 3]).solid();
        assert!(s.contains(DVec3::new(1.9, 0.0, 4.9)) && !s.contains(DVec3::new(0.0, 1.1, 0.0)) && !s.contains(DVec3::new(0.0, 0.0, 5.1)));
        assert!(!s.contains(DVec3::new(1.5, 0.8, 0.0)), "the corner of its box");
        // The axis turned from Z to X.
        let s = region(CropShape::Cylinder, [0.0; 3], [4.0, 2.0, 10.0], [0.0, 90.0, 0.0]).solid();
        assert!(s.contains(DVec3::new(4.9, 0.9, 0.0)) && s.contains(DVec3::new(0.0, 0.0, 1.9)) && !s.contains(DVec3::new(0.0, 0.0, 2.1)));
    }

    #[test]
    fn points_in_an_outline() {
        let s = region(ell(None), [0.0; 3], [20.0, 20.0, 6.0], [0.0; 3]).solid();
        assert!(s.contains(DVec3::new(-5.0, -9.0, 2.9)) && s.contains(DVec3::new(9.0, 5.0, 0.0)));
        assert!(!s.contains(DVec3::new(5.0, -5.0, 0.0)), "the notch of the L");
        assert!(!s.contains(DVec3::new(-5.0, -9.0, 3.1)));
        let s = region(ell(None), [0.0; 3], [20.0, 20.0, 6.0], [0.0, 0.0, 180.0]).solid();
        assert!(s.contains(DVec3::new(5.0, 9.0, 0.0)) && !s.contains(DVec3::new(-5.0, 5.0, 0.0)));
        // From an eye 10 in front of the middle, the far end (z = 5) is 1.5 times as wide.
        let s = region(ell(Some([0.0, 0.0, -10.0])), [0.0; 3], [20.0, 20.0, 10.0], [0.0; 3]).solid();
        assert!(s.contains(DVec3::new(14.9, 10.0, 5.0)) && !s.contains(DVec3::new(10.1, 5.0, 0.0)));
        assert!(!s.contains(DVec3::new(5.1, 2.0, -5.0)) && s.contains(DVec3::new(4.9, 2.0, -5.0)));
    }

    #[test]
    fn an_outline_that_crosses_itself_has_no_holes() {
        // Twice around a square: each point inside has two turns.
        let points = vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0], [-1.0, -0.9], [0.9, -0.9], [0.9, 0.9], [-0.9, 0.9]];
        let s = region(CropShape::Freeform(Outline { points, eye: None }), [0.0; 3], [2.0; 3], [0.0; 3]).solid();
        assert!(s.contains(DVec3::ZERO));
        let mut spans = Vec::new();
        s.spans(DVec3::new(-2.0, 0.05, 0.0), DVec3::X * 0.1, 41, &mut spans);
        assert_eq!(spans, vec![10..31]);
    }

    fn shapes() -> Vec<CropRegion> {
        let mut v = Vec::new();
        for shape in [CropShape::Box, CropShape::Cylinder, ell(None), ell(Some([3.0, -7.0, -20.0]))] {
            for angles in [[0.0; 3], [0.0, 0.0, 30.0], [90.0, 0.0, 0.0], [20.0, -50.0, 130.0]] {
                v.push(region(shape.clone(), [12.0, 15.0, 9.0], [18.0, 8.0, 12.0], angles));
            }
        }
        v
    }

    #[test]
    fn bounds_hold_the_region_and_are_tight() {
        let mut seed = 7;
        for r in shapes() {
            let s = r.solid();
            let (lo, hi) = s.volume_bounds();
            let (flo, fhi) = s.frame_bounds();
            let (mut a, mut b) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
            for _ in 0..60_000 {
                let p = lo - 1.0 + (hi - lo + 2.0) * random_point(&mut seed);
                if s.contains(p) {
                    (a, b) = (a.min(p), b.max(p));
                    let q = s.to_frame(p);
                    assert!((q.cmpge(flo - 1e-9) & q.cmple(fhi + 1e-9)).all());
                }
            }
            assert!((a.cmpge(lo - 1e-9) & b.cmple(hi + 1e-9)).all(), "{r:?}");
            // The points found come near to all six sides.
            assert!((a - lo).max_element() < 3.0 && (hi - b).max_element() < 3.0, "{r:?}: {a} {b} in {lo} {hi}");
        }
        let (lo, hi) = region(CropShape::Cylinder, [0.0; 3], [2.0, 2.0, 2.0], [0.0, 45.0, 0.0]).solid().volume_bounds();
        let r = 2f64.sqrt();
        assert!((lo - DVec3::new(-r, -1.0, -r)).length() < 1e-12 && (hi - DVec3::new(r, 1.0, r)).length() < 1e-12);
    }

    #[test]
    fn spans_agree_with_the_point_test() {
        let mut seed = 3;
        let mut spans = Vec::new();
        let mut inside = 0;
        for r in shapes() {
            let s = r.solid();
            for i in 0..400 {
                let start = random_point(&mut seed) * 40.0 - 8.0;
                let mut step = random_point(&mut seed) - 0.5;
                match i % 5 {
                    0 => step = DVec3::X * 0.7,
                    1 => step = DVec3::NEG_Z * 0.7,
                    // Along the region, and through the eye.
                    2 => step = s.to_volume(DVec3::Z * 0.6) - s.to_volume(DVec3::ZERO),
                    3 => step = (start - s.to_volume(DVec3::new(3.0, -7.0, -20.0))).normalize() * 0.4,
                    _ => {}
                }
                s.spans(start, step, 60, &mut spans);
                assert!(spans.windows(2).all(|w| w[0].end <= w[1].start) && spans.iter().all(|r| r.start < r.end && r.end <= 60));
                for k in 0..60 {
                    let p = start + step * k as f64;
                    let by_span = spans.iter().any(|r| r.contains(&k));
                    if by_span != s.contains(p) {
                        // Only a point on the surface may differ, by rounding.
                        let around = (0..8).any(|c| {
                            let o = DVec3::new((c & 1) as f64, (c >> 1 & 1) as f64, (c >> 2) as f64) * 2.0 - 1.0;
                            s.contains(p + o * 1e-6) != s.contains(p)
                        });
                        assert!(around, "{r:?} at {p}: span {by_span}");
                    }
                    inside += usize::from(by_span);
                }
            }
        }
        assert!(inside > 3_000, "{inside}");
    }

    #[test]
    fn a_drawn_outline_keeps_its_lines_of_sight() {
        // The viewer looks along +Y from (5, -100, 5); the outline is drawn in the plane y = 10.
        let axes = DMat3::from_cols(DVec3::X, DVec3::NEG_Z, DVec3::Y);
        let eye = DVec3::new(5.0, -100.0, 5.0);
        let drawn = [DVec3::new(0.0, 10.0, 20.0), DVec3::new(30.0, 10.0, 20.0), DVec3::new(30.0, 10.0, 0.0), DVec3::new(0.0, 10.0, 0.0)];
        let r = CropRegion::from_outline("f", axes, &drawn, Some(eye), DVec3::ZERO, DVec3::new(0.0, 40.0, 0.0)).unwrap();
        assert!((r.size_um[2] - 40.0).abs() < 1e-9);
        let s = r.solid();
        // A line of sight through a drawn point is on the surface at each depth.
        let on = |p: DVec3, y: f64| eye + (p - eye) * ((y + 100.0) / 110.0);
        for y in [0.5, 10.0, 39.5] {
            assert!(s.contains(on(DVec3::new(0.1, 10.0, 0.1), y)) && !s.contains(on(DVec3::new(-0.1, 10.0, 0.1), y)), "{y}");
            assert!(s.contains(on(DVec3::new(29.9, 10.0, 19.9), y)) && !s.contains(on(DVec3::new(30.1, 10.0, 10.0), y)), "{y}");
        }
        assert!(!s.contains(DVec3::new(10.0, -0.1, 10.0)) && !s.contains(DVec3::new(10.0, 40.1, 10.0)));

        // Other ends: the same lines of sight.
        let mut t = r.clone();
        t.set_ends(-10.0, 90.0);
        let s2 = t.solid();
        let mut seed = 11;
        for _ in 0..5000 {
            let p = random_point(&mut seed) * DVec3::new(60.0, 30.0, 50.0) + DVec3::new(-15.0, 10.0, -15.0);
            assert_eq!(s.contains(p), s2.contains(p), "{p}");
        }
        // The near end never goes behind the eye.
        t.set_ends(-1e6, 10.0);
        assert!(t.is_valid(1.0), "{t:?}");
        assert!(CropRegion::from_outline("f", axes, &drawn[..2], None, DVec3::ZERO, DVec3::Y).is_none());
        // Parallel lines of sight, and the ends of a box.
        let p = CropRegion::from_outline("f", axes, &drawn, None, DVec3::ZERO, DVec3::new(0.0, 40.0, 0.0)).unwrap();
        assert!((DVec3::from(p.centre_um) - DVec3::new(15.0, 20.0, 10.0)).length() < 1e-9);
        let mut b = region(CropShape::Box, [0.0; 3], [2.0, 2.0, 2.0], [0.0, 90.0, 0.0]);
        b.set_ends(-1.0, 5.0);
        assert_eq!((b.centre_um, b.size_um[2]), ([2.0, 0.0, 0.0], 6.0));
    }

    #[test]
    fn simple_outlines_keep_their_shape() {
        let circle: Vec<DVec2> = (0..500).map(|i| DVec2::from_angle(i as f64 / 80.0) * 100.0).collect();
        let few = simplify_outline(&circle, 0.5);
        assert!(few.len() < 60 && few.len() > 10, "{}", few.len());
        for p in &circle {
            assert!(few.windows(2).any(|w| {
                let ab = w[1] - w[0];
                let t = ((*p - w[0]).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
                (*p - w[0] - ab * t).length() <= 0.5001
            }));
        }
        let line = [DVec2::ZERO, DVec2::X, DVec2::X * 2.0];
        assert_eq!(simplify_outline(&line, 0.1), vec![DVec2::ZERO, DVec2::X * 2.0]);
    }

    #[test]
    fn bad_numbers_are_found() {
        let ok = region(CropShape::Box, [0.0; 3], [2.0; 3], [0.0; 3]);
        assert!(ok.is_valid(2.0) && !ok.is_valid(2.1));
        assert!(!CropRegion { size_um: [f64::NAN, 1.0, 1.0], ..ok.clone() }.is_valid(0.0));
        assert!(!region(ell(Some([0.0, 0.0, -0.5])), [0.0; 3], [2.0; 3], [0.0; 3]).is_valid(0.0), "the eye is inside");
        let text = serde_json::to_string(&region(ell(None), [1.0; 3], [2.0; 3], [0.1, 0.2, 0.3])).unwrap();
        assert_eq!(serde_json::from_str::<CropRegion>(&text).unwrap().angles_deg, [0.1, 0.2, 0.3]);
    }
}
