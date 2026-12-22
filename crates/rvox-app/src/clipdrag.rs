//! Carving into the volume: Shift + left-drag on a face of the clipping box
//! pushes that face inwards (or pulls it back out).
//!
//! GUI-free: positions are in viewport coordinates (origin top-left, y down,
//! same units as the `viewport` size handed to `rvox-camera`).

use glam::{Vec2, Vec3};
use rvox_core::{CameraState, ClipBox};

/// Smallest thickness the clip box keeps along an axis (volume coordinates).
pub const MIN_THICKNESS: f32 = 0.005;

/// One of the six faces of the clipping box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Face {
    /// 0 = x, 1 = y, 2 = z.
    pub axis: usize,
    /// True for the face at `clip.max[axis]`, false for `clip.min[axis]`.
    pub max_side: bool,
}

impl Face {
    /// Short label such as `X min` for on-screen feedback.
    pub fn label(&self) -> String {
        format!("{} {}", ["X", "Y", "Z"][self.axis.min(2)], if self.max_side { "max" } else { "min" })
    }
}

/// World-space lower and upper corner of the clip box.
pub fn clip_bounds_world(clip: &ClipBox, world_size: Vec3) -> (Vec3, Vec3) {
    let c = clip.normalized();
    ((c.min - Vec3::splat(0.5)) * world_size, (c.max - Vec3::splat(0.5)) * world_size)
}

/// The four world-space corners of `face`, in drawing order.
pub fn face_corners(face: Face, clip: &ClipBox, world_size: Vec3) -> [Vec3; 4] {
    let (lo, hi) = clip_bounds_world(clip, world_size);
    let a = face.axis.min(2);
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    let fixed = if face.max_side { hi[a] } else { lo[a] };
    let corner = |vb: f32, vc: f32| {
        let mut p = Vec3::ZERO;
        p[a] = fixed;
        p[b] = vb;
        p[c] = vc;
        p
    };
    [corner(lo[b], lo[c]), corner(hi[b], lo[c]), corner(hi[b], hi[c]), corner(lo[b], hi[c])]
}

/// The clip-box face the cursor ray enters through, and the world-space hit
/// point. `None` when the cursor misses the box or the eye is inside it.
pub fn pick_face(cam: &CameraState, clip: &ClipBox, world_size: Vec3, px: Vec2, viewport: Vec2) -> Option<(Face, Vec3)> {
    if !(px.is_finite() && viewport.x > 0.0 && viewport.y > 0.0 && world_size.is_finite()) {
        return None;
    }
    let ray = rvox_camera::screen_ray(cam, px, viewport);
    let (lo, hi) = clip_bounds_world(clip, world_size);
    let (mut t_near, mut t_far) = (f32::NEG_INFINITY, f32::INFINITY);
    let mut face = None;
    for axis in 0..3 {
        let (o, d) = (ray.origin[axis], ray.dir[axis]);
        if d.abs() < 1e-9 {
            if o < lo[axis] || o > hi[axis] {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((lo[axis] - o) / d, (hi[axis] - o) / d);
        let (n, f) = (t1.min(t2), t1.max(t2));
        if n > t_near {
            t_near = n;
            // Moving in -axis direction the ray enters through the max face.
            face = Some(Face { axis, max_side: d < 0.0 });
        }
        t_far = t_far.min(f);
    }
    if !(t_near.is_finite() && t_near > 0.0 && t_near <= t_far) {
        return None;
    }
    face.map(|f| (f, ray.origin + ray.dir * t_near))
}

/// An ongoing Shift-drag of one clip-box face.
#[derive(Clone, Copy, Debug)]
pub struct ClipDrag {
    pub face: Face,
    start_value: f32,
    start_px: Vec2,
    /// Screen movement of the grabbed point per unit of clip coordinate, when
    /// the face normal is visible enough on screen to follow the cursor.
    screen_axis: Option<Vec2>,
    /// Clip units per unit of upward mouse movement (used when the face is
    /// seen head-on and its normal has no usable screen direction).
    up_gain: f32,
}

impl ClipDrag {
    /// Start dragging the face under `px`, if there is one.
    pub fn begin(cam: &CameraState, clip: &ClipBox, world_size: Vec3, px: Vec2, viewport: Vec2) -> Option<Self> {
        let (face, hit) = pick_face(cam, clip, world_size, px, viewport)?;
        let c = clip.normalized();
        let start_value = if face.max_side { c.max[face.axis] } else { c.min[face.axis] };
        let edge = world_size[face.axis];
        let wupp = rvox_camera::world_units_per_pixel(cam, viewport);
        if !(edge > 0.0 && wupp > 0.0 && wupp.is_finite()) {
            return None;
        }
        // Screen length of one clip unit if the axis lay in the screen plane.
        let full = edge / wupp;
        // How the grabbed point really moves on screen per clip unit.
        const EPS: f32 = 0.05;
        let mut step = Vec3::ZERO;
        step[face.axis] = edge * EPS;
        let a = rvox_camera::world_to_screen(cam, hit, viewport);
        let b = rvox_camera::world_to_screen(cam, hit + step, viewport);
        let screen_axis = match (a, b) {
            (Some(a), Some(b)) => {
                let s = (b.truncate() - a.truncate()) / EPS;
                (s.is_finite() && s.length() >= 0.35 * full).then_some(s)
            }
            _ => None,
        };
        // The picked face always faces the viewer, so "inwards" is away from
        // the viewer: +axis for a min face, -axis for a max face.
        let inward = if face.max_side { -1.0 } else { 1.0 };
        Some(Self { face, start_value, start_px: px, screen_axis, up_gain: inward / full })
    }

    /// Face position (volume coordinate, unclamped) for the cursor at `px`.
    pub fn value_at(&self, px: Vec2) -> f32 {
        let d = px - self.start_px;
        if !d.is_finite() {
            return self.start_value;
        }
        let delta = match self.screen_axis {
            Some(s) => d.dot(s) / s.length_squared(),
            // Screen y grows downwards: dragging up pushes the face in.
            None => -d.y * self.up_gain,
        };
        self.start_value + delta
    }

    /// Move the dragged face of `clip` for the cursor at `px`. Returns true
    /// when the clip box changed.
    pub fn apply(&self, clip: &mut ClipBox, px: Vec2) -> bool {
        let mut c = clip.normalized();
        let a = self.face.axis.min(2);
        let v = self.value_at(px);
        if self.face.max_side {
            c.max[a] = v.clamp((c.min[a] + MIN_THICKNESS).min(1.0), 1.0);
        } else {
            c.min[a] = v.clamp(0.0, (c.max[a] - MIN_THICKNESS).max(0.0));
        }
        let changed = c != *clip;
        *clip = c;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;
    use rvox_core::Projection;

    const VP: Vec2 = Vec2::new(800.0, 600.0);
    const SIZE: Vec3 = Vec3::new(1.0, 1.0, 0.5);

    fn front_cam(projection: Projection) -> CameraState {
        // Unrotated camera: eye on +Z looking down -Z, +X right, +Y up.
        CameraState { rotation: Quat::IDENTITY, projection, ..Default::default() }
    }

    #[test]
    fn picks_the_face_facing_the_viewer() {
        for p in [Projection::Perspective, Projection::Orthographic] {
            let cam = front_cam(p);
            let (face, hit) = pick_face(&cam, &ClipBox::default(), SIZE, VP * 0.5, VP).unwrap();
            assert_eq!(face, Face { axis: 2, max_side: true });
            assert!((hit - Vec3::new(0.0, 0.0, 0.25)).length() < 1e-3, "{hit:?}");
            // Far outside the box: nothing to grab.
            assert!(pick_face(&cam, &ClipBox::default(), SIZE, Vec2::new(2.0, 2.0), VP).is_none());
        }
        // Looking from +X: the x-max face.
        let side = CameraState { rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), ..Default::default() };
        let (face, _) = pick_face(&side, &ClipBox::default(), SIZE, VP * 0.5, VP).unwrap();
        assert_eq!(face, Face { axis: 0, max_side: true });
        // From behind (-Z): the z-min face.
        let back = CameraState { rotation: Quat::from_rotation_y(std::f32::consts::PI), ..Default::default() };
        let (face, _) = pick_face(&back, &ClipBox::default(), SIZE, VP * 0.5, VP).unwrap();
        assert_eq!(face, Face { axis: 2, max_side: false });
    }

    #[test]
    fn picks_the_moved_face_of_a_carved_box() {
        let cam = front_cam(Projection::Orthographic);
        let clip = ClipBox { min: Vec3::ZERO, max: Vec3::new(1.0, 1.0, 0.5) };
        let (face, hit) = pick_face(&cam, &clip, SIZE, VP * 0.5, VP).unwrap();
        assert_eq!(face, Face { axis: 2, max_side: true });
        assert!(hit.z.abs() < 1e-3, "face moved to the middle: {hit:?}");
    }

    #[test]
    fn head_on_face_is_pushed_by_dragging_up() {
        for p in [Projection::Perspective, Projection::Orthographic] {
            let cam = front_cam(p);
            let mut clip = ClipBox::default();
            let start = VP * 0.5;
            let drag = ClipDrag::begin(&cam, &clip, SIZE, start, VP).unwrap();
            assert!(drag.screen_axis.is_none(), "head-on face uses the vertical fallback");
            // Drag up: the z-max face moves inwards (max decreases).
            assert!(drag.apply(&mut clip, start + Vec2::new(0.0, -60.0)));
            assert!(clip.max.z < 1.0 && clip.max.z > 0.0, "{clip:?}");
            let pushed = clip.max.z;
            // Drag back down past the start: fully restored and clamped at 1.
            drag.apply(&mut clip, start + Vec2::new(0.0, 500.0));
            assert_eq!(clip.max.z, 1.0);
            assert!(pushed < 1.0);
            // The other faces never move.
            assert_eq!((clip.min, clip.max.x, clip.max.y), (Vec3::ZERO, 1.0, 1.0));
        }
    }

    #[test]
    fn oblique_face_follows_the_cursor() {
        // Three-quarter view: grab a face whose normal is visible on screen.
        let cam = CameraState { projection: Projection::Orthographic, ..Default::default() };
        let mut clip = ClipBox::default();
        let size = Vec3::ONE;
        let centre = VP * 0.5;
        // Find a grab point whose face normal is usable on screen.
        let mut found = None;
        for dx in [-120.0f32, -60.0, 60.0, 120.0] {
            for dy in [-120.0f32, -60.0, 60.0, 120.0] {
                let px = centre + Vec2::new(dx, dy);
                if let Some(d) = ClipDrag::begin(&cam, &clip, size, px, VP)
                    && d.screen_axis.is_some()
                {
                    found = Some((px, d));
                }
            }
        }
        let (start, drag) = found.expect("an oblique face is grabbable in the default view");
        let (_, hit) = pick_face(&cam, &clip, size, start, VP).unwrap();
        // Move the cursor along the face normal's screen direction, inwards.
        let s = drag.screen_axis.unwrap();
        let inward = if drag.face.max_side { -1.0 } else { 1.0 };
        let target_px = start + s * 0.3 * inward;
        assert!(drag.apply(&mut clip, target_px));
        let a = drag.face.axis;
        let moved = if drag.face.max_side { 1.0 - clip.max[a] } else { clip.min[a] };
        assert!((moved - 0.3).abs() < 1e-3, "face moved {moved}");
        // The grabbed point, moved with the face, is under the cursor again.
        let mut p = hit;
        p[a] += inward * 0.3 * size[a];
        let on_screen = rvox_camera::world_to_screen(&cam, p, VP).unwrap().truncate();
        assert!((on_screen - target_px).length() < 1.0, "{on_screen:?} vs {target_px:?}");
    }

    #[test]
    fn faces_cannot_cross_or_leave_the_volume() {
        let cam = front_cam(Projection::Orthographic);
        let mut clip = ClipBox { min: Vec3::new(0.0, 0.0, 0.4), max: Vec3::ONE };
        let drag = ClipDrag::begin(&cam, &clip, SIZE, VP * 0.5, VP).unwrap();
        drag.apply(&mut clip, VP * 0.5 + Vec2::new(0.0, -100_000.0));
        assert!((clip.max.z - (0.4 + MIN_THICKNESS)).abs() < 1e-6, "{clip:?}");
        drag.apply(&mut clip, Vec2::new(f32::NAN, 0.0));
        assert!(clip.max.z.is_finite() && clip.max.z <= 1.0);
    }

    #[test]
    fn face_corners_lie_on_the_face() {
        let clip = ClipBox { min: Vec3::new(0.1, 0.2, 0.3), max: Vec3::new(0.9, 0.8, 0.7) };
        let (lo, hi) = clip_bounds_world(&clip, SIZE);
        for axis in 0..3 {
            for max_side in [false, true] {
                let want = if max_side { hi[axis] } else { lo[axis] };
                for c in face_corners(Face { axis, max_side }, &clip, SIZE) {
                    assert!((c[axis] - want).abs() < 1e-6);
                    assert!(c.cmpge(lo - 1e-6).all() && c.cmple(hi + 1e-6).all());
                }
            }
        }
        assert_eq!(Face { axis: 1, max_side: false }.label(), "Y min");
    }
}
