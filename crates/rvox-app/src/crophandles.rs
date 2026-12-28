//! The handles of a crop region in the 3-D view: where they are, which one is under the pointer,
//! and what a drag does.
//!
//! GUI-free, like `clipdrag`: screen positions are in viewport coordinates (origin top-left, y
//! down). All lengths in the volume are micrometres, see `rvox_core::crop`.
//!
//! * A square on each side and end moves that side. A side of a cylinder changes the diameter.
//! * The round handle in the centre moves the region in the plane of the screen.
//! * Three rings turn the region about its own axes. Each has a knob where it is easy to take, and
//!   the whole ring can be taken.

use glam::Vec2;
use rvox_core::crop::{angles_from_axes, axes_from_angles};
use rvox_core::glam::{DMat3, DQuat, DVec2, DVec3, Vec3};
use rvox_core::{CameraState, CropRegion, CropShape, Projection, Volume};

/// The names of the axes of a region.
pub const AXES: [&str; 3] = ["x", "y", "z"];
/// How far from the pointer a handle can be taken, in points.
const TAKE: f32 = 11.0;
const TAKE_RING: f32 = 7.0;
/// A side handle nearer than this to the centre handle is left out: its axis points at the viewer.
const CROWDED: f32 = 18.0;
/// Points of a ring.
const RING: usize = 96;
/// Turns go in steps of this many degrees, and with Ctrl in the large steps.
const FINE: f64 = 0.1;
const COARSE: f64 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Move,
    /// The side at the low or the high end of an axis of the region.
    Side { axis: usize, max: bool },
    /// The ring about an axis of the region.
    Turn(usize),
}

impl Handle {
    /// Name of the handle for tours: `move`, `x-min`, `turn-z`.
    pub fn id(self) -> String {
        match self {
            Handle::Move => "move".into(),
            Handle::Side { axis, max } => format!("{}-{}", AXES[axis], if max { "max" } else { "min" }),
            Handle::Turn(axis) => format!("turn-{}", AXES[axis]),
        }
    }
}

/// The view of a volume: from the screen into the volume and back.
#[derive(Clone, Copy, Debug)]
pub struct View {
    cam: CameraState,
    viewport: Vec2,
    um_per_world: f64,
    pub size_um: DVec3,
    pub voxel_um: DVec3,
}

impl View {
    pub fn new(cam: &CameraState, viewport: Vec2, volume: &Volume) -> Self {
        Self {
            cam: *cam,
            viewport,
            um_per_world: volume.um_per_world_unit(),
            size_um: volume.physical_size_um().into(),
            voxel_um: volume.spacing_um().into(),
        }
    }

    pub fn world(&self, um: DVec3) -> Vec3 {
        ((um - self.size_um * 0.5) / self.um_per_world).as_vec3()
    }

    pub fn screen(&self, um: DVec3) -> Option<Vec2> {
        rvox_camera::world_to_screen(&self.cam, self.world(um), self.viewport).map(|p| p.truncate())
    }

    /// Origin and unit direction of the line of sight through a point of the screen.
    fn ray(&self, px: Vec2) -> (DVec3, DVec3) {
        let r = rvox_camera::screen_ray(&self.cam, px, self.viewport);
        (r.origin.as_dvec3() * self.um_per_world + self.size_um * 0.5, r.dir.as_dvec3().normalize_or(DVec3::Z))
    }

    /// Columns: to the right, down, and away from the viewer.
    pub fn axes(&self) -> DMat3 {
        let q = self.cam.rotation.as_dquat().normalize();
        DMat3::from_cols(q * DVec3::X, q * DVec3::NEG_Y, q * DVec3::NEG_Z)
    }

    /// The eye of a perspective view.
    fn eye(&self) -> Option<DVec3> {
        (self.cam.projection == Projection::Perspective).then(|| self.cam.eye().as_dvec3() * self.um_per_world + self.size_um * 0.5)
    }

    /// From a point of the volume towards the viewer.
    pub fn towards_viewer(&self, um: DVec3) -> DVec3 {
        self.eye().map_or(-self.axes().z_axis, |e| (e - um).normalize_or(-self.axes().z_axis))
    }

    /// Points of the screen for one micrometre at the depth of `um`.
    fn scale(&self, um: DVec3) -> f64 {
        let step = 0.01 * self.um_per_world;
        match (self.screen(um), self.screen(um + self.axes().x_axis * step)) {
            (Some(a), Some(b)) => f64::from((b - a).length()) / step,
            _ => 0.0,
        }
    }

    /// Where the line of sight meets the plane through `on` with the normal `normal`.
    fn meet(&self, px: Vec2, on: DVec3, normal: DVec3) -> Option<DVec3> {
        let (o, d) = self.ray(px);
        let slope = d.dot(normal);
        let t = (on - o).dot(normal) / slope;
        (slope.abs() > 1e-6 && t.is_finite()).then(|| o + d * t)
    }
}

/// The ring about one axis of a region.
#[derive(Clone, Copy, Debug)]
struct Ring {
    centre: DVec3,
    radius: f64,
    axis: DVec3,
    u: DVec3,
    v: DVec3,
}

impl Ring {
    fn new(region: &CropRegion, view: &View, axis: usize) -> Option<Self> {
        let axes = region.axes();
        let centre = region.centre();
        let scale = view.scale(centre);
        if scale <= 0.0 {
            return None;
        }
        // Around the region, but never too small to take nor too large for the view.
        let limit = f64::from(view.viewport.min_element()) * 0.42;
        let px = (region.half().length() * 1.15 * scale).clamp(70f64.min(limit), limit);
        Some(Self { centre, radius: px / scale, axis: axes.col(axis), u: axes.col((axis + 1) % 3), v: axes.col((axis + 2) % 3) })
    }
    fn at(&self, angle: f64) -> DVec3 {
        self.centre + (self.u * angle.cos() + self.v * angle.sin()) * self.radius
    }
    /// Angle of the point of the ring that is nearest to a point of the screen.
    fn nearest(&self, view: &View, px: Vec2) -> f64 {
        let angles = (0..720).map(|i| f64::from(i) * 0.5f64.to_radians());
        let far = |a: f64| view.screen(self.at(a)).map_or(f32::INFINITY, |p| p.distance(px));
        angles.map(|a| (a, far(a))).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0.0, |(a, _)| a)
    }
    /// The knob: a little beside the point of the ring that is nearest to the viewer. There a
    /// drag along the screen turns the region, whatever the direction of the axis.
    fn knob(&self, view: &View) -> f64 {
        let n = view.towards_viewer(self.centre);
        let near = DVec2::new(n.dot(self.u), n.dot(self.v));
        (if near.length() < 0.15 { 0.0 } else { near.to_angle() }) + 30f64.to_radians()
    }
}

/// The points of the ring about an axis, on the screen, with "on the side of the viewer".
pub fn ring_on_screen(region: &CropRegion, view: &View, axis: usize) -> Vec<(Vec2, bool)> {
    let Some(ring) = Ring::new(region, view, axis) else { return Vec::new() };
    let n = view.towards_viewer(ring.centre);
    (0..=RING)
        .filter_map(|i| {
            let p = ring.at(i as f64 / RING as f64 * std::f64::consts::TAU);
            view.screen(p).map(|s| (s, (p - ring.centre).dot(n) >= -1e-6 * ring.radius))
        })
        .collect()
}

/// The handles and where they are on the screen. Handles that cannot be used in this view (their
/// axis points at the viewer) are left out.
pub fn handles(region: &CropRegion, view: &View) -> Vec<(Handle, Vec2)> {
    let mut out = Vec::new();
    let Some(centre) = view.screen(region.centre()) else { return out };
    out.push((Handle::Move, centre));
    let (axes, half) = (region.axes(), region.half());
    for axis in 0..3 {
        for max in [false, true] {
            let p = region.centre() + axes.col(axis) * half[axis] * if max { 1.0 } else { -1.0 };
            if let Some(s) = view.screen(p)
                && s.distance(centre) >= CROWDED
            {
                out.push((Handle::Side { axis, max }, s));
            }
        }
    }
    for axis in 0..3 {
        if let Some(ring) = Ring::new(region, view, axis)
            && let Some(s) = view.screen(ring.at(ring.knob(view)))
        {
            out.push((Handle::Turn(axis), s));
        }
    }
    out
}

/// The handle under the pointer: the nearest of the small handles, else a ring.
pub fn pick(region: &CropRegion, view: &View, px: Vec2) -> Option<Handle> {
    let near = handles(region, view).into_iter().map(|(h, p)| (h, p.distance(px))).min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((h, d)) = near
        && d <= TAKE
    {
        return Some(h);
    }
    let distance = |a: Vec2, b: Vec2| {
        let ab = b - a;
        let t = if ab.length_squared() > 0.0 { ((px - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
        (a + ab * t).distance(px)
    };
    (0..3)
        .flat_map(|axis| {
            let ring = ring_on_screen(region, view, axis);
            // The back of a ring can be taken too, but the front of another ring wins.
            ring.windows(2).map(|w| (axis, distance(w[0].0, w[1].0) + if w[0].1 { 0.0 } else { 3.0 })).collect::<Vec<_>>()
        })
        .filter(|(_, d)| *d <= TAKE_RING)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(axis, _)| Handle::Turn(axis))
}

/// The shortest edge that a region can have.
pub fn shortest_edge(voxel_um: DVec3) -> f64 {
    2.0 * voxel_um.max_element()
}

/// A drag of one handle. The region always comes from the region at the start of the drag, so
/// that no errors add up.
#[derive(Clone, Debug)]
pub struct Drag {
    pub handle: Handle,
    start: CropRegion,
    px: Vec2,
    /// Turn so far, not rounded, and the angle of the pointer that was seen last (radians).
    turned: f64,
    angle: f64,
    ring: Option<Ring>,
    /// The place of the ring that was taken, as an angle in the frame of the region.
    taken: f64,
    /// Drags of the round side of a cylinder keep the two diameters equal.
    circular: bool,
}

impl Drag {
    pub fn begin(region: &CropRegion, view: &View, px: Vec2, circular: bool) -> Option<Self> {
        let handle = pick(region, view, px)?;
        let ring = if let Handle::Turn(axis) = handle { Some(Ring::new(region, view, axis)?) } else { None };
        let taken = ring.map_or(0.0, |r| r.nearest(view, px));
        let mut drag = Self { handle, start: region.clone(), px, turned: 0.0, angle: 0.0, ring, taken, circular };
        drag.angle = drag.pointer_angle(view, px).unwrap_or(0.0);
        Some(drag)
    }

    /// The region for the pointer at `px`. `ctrl`: turn in steps of 15 degrees; move the region
    /// along the axis of a side in place of that side.
    pub fn update(&mut self, view: &View, px: Vec2, ctrl: bool) -> CropRegion {
        if !px.is_finite() {
            return self.start.clone();
        }
        match self.handle {
            Handle::Move => self.moved(view, px),
            Handle::Side { axis, max } => self.side(view, px, axis, max, ctrl),
            Handle::Turn(axis) => self.turn(view, px, axis, ctrl),
        }
    }

    /// The place of the ring that was taken, on the screen. It turns with the region.
    pub fn taken_on_screen(&self, region: &CropRegion, view: &View) -> Option<Vec2> {
        let Handle::Turn(axis) = self.handle else { return None };
        view.screen(Ring::new(region, view, axis)?.at(self.taken))
    }

    /// The turn of this drag in degrees, as it is applied.
    pub fn degrees(&self, ctrl: bool) -> f64 {
        let step = if ctrl { COARSE } else { FINE };
        (self.turned.to_degrees() / step).round() * step
    }

    fn moved(&self, view: &View, px: Vec2) -> CropRegion {
        let mut r = self.start.clone();
        let (at, normal) = (r.centre(), view.axes().z_axis);
        if let (Some(a), Some(b)) = (view.meet(self.px, at, normal), view.meet(px, at, normal)) {
            let mut by = b - a;
            // An upright box goes in whole voxels, so that its edges stay on voxel borders.
            if upright_box(&r) {
                by = (by / view.voxel_um).round() * view.voxel_um;
            }
            r.centre_um = (at + by).clamp(DVec3::ZERO, view.size_um).into();
        }
        r
    }

    fn side(&self, view: &View, px: Vec2, axis: usize, max: bool, ctrl: bool) -> CropRegion {
        let mut r = self.start.clone();
        let dir = r.axes().col(axis);
        let sign = if max { 1.0 } else { -1.0 };
        let at = r.centre() + dir * r.half()[axis] * sign;
        let Some(by) = along(view, at, dir, px).zip(along(view, at, dir, self.px)).map(|(b, a)| b - a) else { return r };
        if ctrl {
            r.centre_um = (r.centre() + dir * by).clamp(DVec3::ZERO, view.size_um).into();
            return r;
        }
        let shortest = shortest_edge(view.voxel_um);
        let half = r.half()[axis];
        if r.shape == CropShape::Cylinder && axis < 2 {
            let d = (2.0 * (half + by * sign)).max(shortest);
            r.size_um[axis] = d;
            if self.circular {
                r.size_um[1 - axis] = d;
            }
            return r;
        }
        let (mut lo, mut hi) = (-half, half);
        if max { hi = (hi + by).max(lo + shortest) } else { lo = (lo + by).min(hi - shortest) }
        if upright_box(&r) {
            // The moved side goes to a voxel border.
            let a = r.permutation().map_or(axis, |p| p.axes[axis]);
            let (c, v, s) = (r.centre()[a], view.voxel_um[a], dir[a]);
            let snap = |e: f64| ((((c + s * e) / v).round() * v) - c) * s;
            if max { hi = snap(hi) } else { lo = snap(lo) }
        }
        set_sides(&mut r, axis, lo, hi);
        r
    }

    /// Angle of the pointer around the ring; `None` when the ring is seen from its edge.
    fn pointer_angle(&self, view: &View, px: Vec2) -> Option<f64> {
        let ring = self.ring.as_ref()?;
        if view.towards_viewer(ring.centre).dot(ring.axis).abs() < 0.3 {
            return None;
        }
        let p = view.meet(px, ring.centre, ring.axis)? - ring.centre;
        Some(p.dot(ring.v).atan2(p.dot(ring.u)))
    }

    fn turn(&mut self, view: &View, px: Vec2, axis: usize, ctrl: bool) -> CropRegion {
        let mut r = self.start.clone();
        let Some(ring) = self.ring else { return r };
        if let Some(angle) = self.pointer_angle(view, px) {
            let step = (angle - self.angle + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
            self.turned += step;
            self.angle = angle;
        } else {
            // Seen from the edge: the ring rolls with the pointer. The point that was taken moves
            // on the screen along the line of the ring.
            let n = view.towards_viewer(ring.centre);
            let near = (n - ring.axis * n.dot(ring.axis)).normalize_or(ring.u);
            let tangent = ring.axis.cross(near);
            let front = ring.centre + near * ring.radius;
            let step = ring.radius * 0.05;
            if let (Some(a), Some(b)) = (view.screen(front), view.screen(front + tangent * step)) {
                let per_radian = (b - a) / 0.05;
                self.turned = f64::from((px - self.px).dot(per_radian) / per_radian.length_squared().max(1.0));
            }
        }
        let degrees = self.degrees(ctrl);
        if degrees != 0.0 {
            let turn = DMat3::from_axis_angle(self.start.axes().col(axis), degrees.to_radians());
            // Two decimals, so that the fields show the numbers that are used.
            r.angles_deg = angles_from_axes(turn * self.start.axes()).map(|a| (a * 100.0).round() / 100.0 + 0.0);
        }
        r
    }
}

/// A box with its edges along the volume.
pub fn upright_box(r: &CropRegion) -> bool {
    r.shape == CropShape::Box && r.permutation().is_some()
}

/// Place of the pointer along the line `at + s * dir`, in micrometres.
fn along(view: &View, at: DVec3, dir: DVec3, px: Vec2) -> Option<f64> {
    let (o, d) = view.ray(px);
    let b = dir.dot(d);
    if 1.0 - b * b < 0.04 {
        // The line points at the viewer: up on the screen is away from the viewer, as for the
        // sides of the clip box.
        let scale = view.scale(at);
        return (scale > 0.0).then(|| -f64::from(px.y) / scale * b.signum());
    }
    let w = at - o;
    Some((b * d.dot(w) - dir.dot(w)) / (1.0 - b * b))
}

/// Put the two sides of an axis at `lo` and `hi`, measured from the present centre.
pub fn set_sides(r: &mut CropRegion, axis: usize, lo: f64, hi: f64) {
    if axis == 2 {
        r.set_ends(lo, hi);
        return;
    }
    let mid = 0.5 * (lo + hi);
    if let CropShape::Freeform(o) = &mut r.shape
        && let Some(eye) = &mut o.eye
    {
        eye[axis] -= mid;
    }
    r.size_um[axis] = hi - lo;
    r.centre_um = (r.centre() + r.axes().col(axis) * mid).into();
}

/// Near and far limit of a box of the volume along the depth axis of a region, measured from the
/// centre of the region.
pub fn depth_of_box(r: &CropRegion, lo: DVec3, hi: DVec3) -> (f64, f64) {
    let z = r.axes().z_axis;
    corners(lo, hi).map(|p| (p - r.centre()).dot(z)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), d| (a.min(d), b.max(d)))
}

fn corners(lo: DVec3, hi: DVec3) -> impl Iterator<Item = DVec3> {
    (0..8).map(move |i| DVec3::from([0, 1, 2].map(|a| if i >> a & 1 == 0 { lo[a] } else { hi[a] })))
}

/// A freeform region from an outline on the screen. It goes along the lines of sight through the
/// box `lo..hi` of the volume. `None` when the outline has no area.
pub fn region_from_outline(name: &str, view: &View, outline: &[Vec2], lo: DVec3, hi: DVec3) -> Option<CropRegion> {
    let axes = view.axes();
    let z = axes.z_axis;
    let depth = |p: DVec3| p.dot(z);
    let (mut near, mut far) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in corners(lo, hi) {
        (near, far) = (near.min(depth(p)), far.max(depth(p)));
    }
    if let Some(e) = view.eye() {
        near = near.max(depth(e) + 0.02 * (far - depth(e)));
    }
    let on = view.size_um * 0.5;
    let at = |d: f64| on + z * (d - depth(on));
    let middle = at(0.5 * (near + far));
    let flat: Vec<DVec2> = outline.iter().map(|p| p.as_dvec2()).collect();
    let few = rvox_core::crop::simplify_outline(&flat, 0.6);
    let points: Vec<DVec3> = few.iter().filter_map(|p| view.meet(p.as_vec2(), middle, z)).collect();
    let region = CropRegion::from_outline(name, axes, &points, view.eye(), at(near), at(far))?;
    let shortest = shortest_edge(view.voxel_um);
    region.is_valid(shortest).then_some(region)
}

/// Turn a region to the axes of the view. Of the 24 ways to do this, the one with the smallest
/// turn, so that a long region stays long in about the same direction.
pub fn align_to_view(r: &mut CropRegion, view: &View) {
    let (v, now) = (view.axes(), r.axes());
    let mut best = (f64::NEG_INFINITY, now);
    for i in 0..64 {
        let turn = axes_from_angles([i & 3, i >> 2 & 3, i >> 4].map(|k| f64::from(k) * 90.0));
        let m = v * turn;
        // The trace of the turn from `now` to `m`: 3 for no turn.
        let same = (0..3).map(|c| m.col(c).dot(now.col(c))).sum::<f64>();
        if same > best.0 + 1e-9 {
            best = (same, m);
        }
    }
    r.angles_deg = angles_from_axes(DMat3::from_quat(DQuat::from_mat3(&best.1).normalize())).map(|a| (a * 100.0).round() / 100.0 + 0.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Dims;
    use rvox_core::glam::Quat;

    const VP: Vec2 = Vec2::new(800.0, 600.0);

    /// A volume of 100 x 80 x 60 voxels of 10 micrometres.
    fn view(rotation: Quat, projection: Projection) -> View {
        let d = Dims::new(100, 80, 60);
        let v = Volume::from_u8(d, [10.0; 3], vec![0; d.voxels()]).unwrap();
        View::new(&CameraState { rotation, projection, ..Default::default() }, VP, &v)
    }
    fn front(projection: Projection) -> View {
        view(Quat::IDENTITY, projection)
    }
    fn iso() -> View {
        view(rvox_camera::rotation(rvox_camera::StandardView::Isometric), Projection::Perspective)
    }
    fn region(shape: CropShape) -> CropRegion {
        CropRegion { name: "r".into(), shape, centre_um: [500.0, 400.0, 300.0], size_um: [400.0, 200.0, 300.0], angles_deg: [0.0; 3] }
    }
    fn at(r: &CropRegion, v: &View, h: Handle) -> Vec2 {
        handles(r, v).into_iter().find(|(k, _)| *k == h).unwrap_or_else(|| panic!("{h:?}")).1
    }
    fn close(a: [f64; 3], b: [f64; 3], tolerance: f64) {
        assert!((DVec3::from(a) - DVec3::from(b)).length() <= tolerance, "{a:?} {b:?}");
    }

    #[test]
    fn every_handle_can_be_taken_where_it_is_drawn() {
        for v in [iso(), view(Quat::from_euler(rvox_core::glam::EulerRot::YXZ, 0.5, 0.9, 0.3), Projection::Orthographic)] {
            for angles in [[0.0; 3], [20.0, 40.0, -70.0]] {
                let r = CropRegion { angles_deg: angles, ..region(CropShape::Box) };
                let all = handles(&r, &v);
                assert_eq!(all.len(), 10, "{all:?}");
                for (h, p) in all {
                    assert_eq!(pick(&r, &v, p), Some(h));
                }
                assert_eq!(pick(&r, &v, Vec2::new(3.0, 3.0)), None);
                // A ring can be taken anywhere.
                let ring = ring_on_screen(&r, &v, 2);
                assert!(ring.iter().filter(|(p, near)| *near && pick(&r, &v, *p) == Some(Handle::Turn(2))).count() > RING / 4);
            }
        }
    }

    #[test]
    fn handles_that_point_at_the_viewer_are_left_out() {
        let r = region(CropShape::Box);
        let all: Vec<Handle> = handles(&r, &front(Projection::Orthographic)).into_iter().map(|(h, _)| h).collect();
        assert!(!all.contains(&Handle::Side { axis: 2, max: true }) && all.contains(&Handle::Side { axis: 0, max: true }));
        assert_eq!(all.iter().filter(|h| matches!(h, Handle::Turn(_))).count(), 3);
        // The three knobs do not lie on each other, also when two rings are seen from the edge.
        let v = front(Projection::Orthographic);
        let knobs: Vec<Vec2> = (0..3).map(|a| at(&r, &v, Handle::Turn(a))).collect();
        for i in 0..3 {
            assert!(knobs[i].distance(knobs[(i + 1) % 3]) > 2.0 * TAKE && knobs[i].distance(at(&r, &v, Handle::Move)) > 2.0 * TAKE, "{knobs:?}");
        }
    }

    #[test]
    fn a_side_follows_the_pointer_and_the_other_side_stays() {
        for v in [front(Projection::Perspective), front(Projection::Orthographic), iso()] {
            let r = region(CropShape::Box);
            let h = Handle::Side { axis: 0, max: true };
            let p = at(&r, &v, h);
            let goal = DVec3::new(810.0, 400.0, 300.0);
            let mut d = Drag::begin(&r, &v, p, false).unwrap();
            assert_eq!(d.handle, h);
            let q = d.update(&v, v.screen(goal).unwrap(), false);
            close(q.size_um, [510.0, 200.0, 300.0], 1e-6);
            close(q.centre_um, [555.0, 400.0, 300.0], 1e-6);
            // Whole voxels, also when the pointer is between two of them.
            let q = d.update(&v, v.screen(goal + DVec3::X * 3.9).unwrap(), false);
            close(q.size_um, [510.0, 200.0, 300.0], 1e-6);
            // Through the other side: the shortest edge stays.
            let q = d.update(&v, v.screen(DVec3::new(100.0, 400.0, 300.0)).unwrap(), false);
            close(q.size_um, [20.0, 200.0, 300.0], 1e-6);
            assert_eq!(d.update(&v, p, false), r, "back at the start");
            // With Ctrl the region moves.
            let q = d.update(&v, v.screen(goal).unwrap(), true);
            assert_eq!(q.size_um, r.size_um);
            assert!((q.centre_um[0] - 610.0).abs() < 1.0, "{q:?}");
        }
    }

    #[test]
    fn a_turned_side_keeps_the_other_side_too() {
        let v = iso();
        let r = CropRegion { angles_deg: [10.0, 35.0, 60.0], ..region(CropShape::Box) };
        let far = |r: &CropRegion| r.centre() + r.axes().y_axis * r.half().y;
        let h = Handle::Side { axis: 1, max: false };
        let mut d = Drag::begin(&r, &v, at(&r, &v, h), false).unwrap();
        let q = d.update(&v, v.screen(r.centre() - r.axes().y_axis * 233.0).unwrap(), false);
        assert!((q.size_um[1] - 333.0).abs() < 0.5, "{:?}", q.size_um);
        assert!((far(&q) - far(&r)).length() < 1e-9 && q.angles_deg == r.angles_deg);
    }

    #[test]
    fn a_cylinder_keeps_its_axis() {
        let v = iso();
        let mut r = region(CropShape::Cylinder);
        r.size_um = [200.0, 200.0, 300.0];
        let h = Handle::Side { axis: 0, max: true };
        for circular in [true, false] {
            let mut d = Drag::begin(&r, &v, at(&r, &v, h), circular).unwrap();
            let q = d.update(&v, v.screen(DVec3::new(650.0, 400.0, 300.0)).unwrap(), false);
            assert_eq!(q.centre_um, r.centre_um);
            close(q.size_um, [300.0, if circular { 300.0 } else { 200.0 }, 300.0], 0.1);
        }
        let mut d = Drag::begin(&r, &v, at(&r, &v, Handle::Side { axis: 2, max: true }), true).unwrap();
        let q = d.update(&v, v.screen(DVec3::new(500.0, 400.0, 550.0)).unwrap(), false);
        close(q.size_um, [200.0, 200.0, 400.0], 0.1);
        close(q.centre_um, [500.0, 400.0, 350.0], 0.1);
    }

    #[test]
    fn the_centre_moves_in_the_plane_of_the_screen() {
        let v = front(Projection::Perspective);
        let r = region(CropShape::Box);
        let p = at(&r, &v, Handle::Move);
        let mut d = Drag::begin(&r, &v, p, false).unwrap();
        let q = d.update(&v, v.screen(DVec3::new(620.0, 330.0, 300.0)).unwrap(), false);
        close(q.centre_um, [620.0, 330.0, 300.0], 1e-6);
        assert_eq!(q.size_um, r.size_um);
        // The centre stays in the volume.
        let q = d.update(&v, p + Vec2::new(5000.0, 0.0), false);
        close(q.centre_um, [1000.0, 400.0, 300.0], 1e-6);
    }

    #[test]
    fn rings_turn_the_region() {
        // The ring about Z seen from the front: the pointer goes around the centre.
        let v = front(Projection::Orthographic);
        let r = region(CropShape::Box);
        let c = at(&r, &v, Handle::Move);
        let from = at(&r, &v, Handle::Turn(2)) - c;
        let mut d = Drag::begin(&r, &v, c + from, false).unwrap();
        // Up on the screen is +Y: against the clock on the screen is a positive turn about Z.
        let around = |deg: f32| c + Vec2::from_angle(-deg.to_radians()).rotate(from);
        for a in 1..=40 {
            d.update(&v, around(a as f32), false);
        }
        let q = d.update(&v, around(40.0), false);
        close(q.angles_deg, [0.0, 0.0, 40.0], 0.06);
        assert!(d.taken_on_screen(&q, &v).unwrap().distance(around(40.0)) < 2.0, "the knob stays under the pointer");
        close(d.update(&v, around(40.0), true).angles_deg, [0.0, 0.0, 45.0], 1e-9);
        // More than half a turn in one drag.
        for a in 41..=270 {
            d.update(&v, around(a as f32), false);
        }
        assert!((d.degrees(false) - 270.0).abs() < 0.2, "{}", d.degrees(false));
        close(d.update(&v, around(270.0), true).angles_deg, [0.0, 0.0, -90.0], 1e-9);

        // The ring about X is seen from its edge: a drag along it turns; the front follows.
        let k = at(&r, &v, Handle::Turn(0));
        let mut d = Drag::begin(&r, &v, k, false).unwrap();
        assert_eq!(d.handle, Handle::Turn(0));
        let q = d.update(&v, k + Vec2::new(0.0, -40.0), false);
        // The front (+Z) goes up (+Y): a negative turn about X.
        assert!(q.angles_deg[0] < -5.0 && q.angles_deg[1] == 0.0 && q.angles_deg[2] == 0.0, "{:?}", q.angles_deg);
        assert_eq!(d.update(&v, k, false), r);
    }

    #[test]
    fn a_ring_turns_about_the_axis_of_the_region() {
        let v = iso();
        let r = CropRegion { angles_deg: [25.0, -40.0, 10.0], ..region(CropShape::Cylinder) };
        for axis in 0..3 {
            let k = at(&r, &v, Handle::Turn(axis));
            let mut d = Drag::begin(&r, &v, k, false).unwrap();
            let q = d.update(&v, k + Vec2::new(17.0, 23.0), false);
            assert_ne!(q.angles_deg, r.angles_deg);
            assert!((q.axes().col(axis) - r.axes().col(axis)).length() < 3e-4, "{axis}");
            assert_eq!((q.centre_um, q.size_um), (r.centre_um, r.size_um));
        }
    }

    #[test]
    fn an_outline_on_the_screen_becomes_a_region() {
        for v in [front(Projection::Orthographic), iso(), front(Projection::Perspective)] {
            // A triangle in the middle of the view.
            let c = v.screen(v.size_um * 0.5).unwrap();
            let outline = [c + Vec2::new(-60.0, 40.0), c + Vec2::new(70.0, 40.0), c + Vec2::new(0.0, -50.0)];
            let r = region_from_outline("part", &v, &outline, DVec3::ZERO, v.size_um).unwrap();
            let s = r.solid();
            // A point of the volume is in the region when the screen shows it inside the outline.
            let sees = |p: Vec2| {
                let side = |a: Vec2, b: Vec2| (b - a).perp_dot(p - a) < 0.0;
                side(outline[0], outline[1]) && side(outline[1], outline[2]) && side(outline[2], outline[0])
            };
            let (mut inside, mut wrong) = (0, 0);
            for i in 0..4000 {
                let p = DVec3::new(f64::from(i % 20) + 0.5, f64::from(i / 20 % 20) + 0.5, f64::from(i / 400 % 10) + 0.5) * DVec3::new(50.0, 40.0, 60.0);
                let seen = sees(v.screen(p).unwrap());
                inside += i32::from(seen);
                wrong += i32::from(seen != s.contains(p));
            }
            assert!(inside > 100 && wrong <= 2, "{inside} {wrong}");
            // Only the lower half in depth.
            let half = region_from_outline("part", &v, &outline, DVec3::ZERO, v.size_um * 0.5).unwrap();
            assert!(half.size_um[2] < r.size_um[2] * 0.6);
        }
        let v = iso();
        assert!(region_from_outline("p", &v, &[Vec2::ZERO, Vec2::X * 50.0], DVec3::ZERO, v.size_um).is_none(), "a line");
    }

    #[test]
    fn sides_of_a_freeform_region_keep_the_eye() {
        let v = front(Projection::Perspective);
        let c = v.screen(v.size_um * 0.5).unwrap();
        let outline = [c + Vec2::new(-60.0, 40.0), c + Vec2::new(70.0, 40.0), c + Vec2::new(70.0, -50.0), c + Vec2::new(-60.0, -50.0)];
        let r = region_from_outline("part", &v, &outline, DVec3::ZERO, v.size_um).unwrap();
        let mut q = r.clone();
        set_sides(&mut q, 0, -r.half().x, r.half().x * 0.5);
        let eye = |r: &CropRegion| match &r.shape {
            CropShape::Freeform(o) => r.centre() + r.axes() * DVec3::from(o.eye.unwrap()),
            _ => panic!(),
        };
        assert!((eye(&q) - eye(&r)).length() < 1e-6);
        assert!((eye(&r) - v.eye().unwrap()).length() < 1e-2, "{} {}", eye(&r), v.eye().unwrap());
        let (near, far) = depth_of_box(&r, DVec3::ZERO, v.size_um);
        assert!((near + 300.0).abs() < 1e-6 && (far - 300.0).abs() < 1e-6, "{near} {far}");
    }

    #[test]
    fn align_takes_the_smallest_turn() {
        // A view that is the front view turned by a few degrees.
        let v = view(Quat::from_rotation_y(0.1), Projection::Perspective);
        let mut r = region(CropShape::Box);
        align_to_view(&mut r, &v);
        assert!(r.angles_deg.iter().all(|a| a.abs() < 6.0), "{:?}", r.angles_deg);
        let v2 = v.axes();
        for c in 0..3 {
            // Each axis of the region is an axis of the view, forwards or backwards.
            assert!((0..3).any(|k| r.axes().col(c).dot(v2.col(k)).abs() > 0.999_999));
        }
    }
}
