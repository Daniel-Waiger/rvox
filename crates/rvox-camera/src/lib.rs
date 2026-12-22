//! rvox-camera: camera interaction maths on [`rvox_core::CameraState`].
//!
//! All functions are pure, never panic, and tolerate degenerate input (zero
//! viewport, NaN, zero deltas) by doing nothing / returning `None`.
//!
//! # Conventions
//! * Screen coordinates are pixels, origin top-left, y down. `viewport` is
//!   `Vec2(width, height)` in pixels.
//! * World space: +X is the image column direction, +Y the image row
//!   direction (down in the slice image), +Z the slice stacking axis, which
//!   is the scanner rotation axis.
//! * `CameraState` eye = `target + rotation * (0,0,distance)`; the camera
//!   looks along `-Z` view space; `rotation * Y` is up.
//!
//! # Usage overview
//! ```
//! use rvox_camera::*;
//! use rvox_core::CameraState;
//! use glam::{Vec2, Vec3};
//! let mut cam = CameraState::default();
//! let vp = Vec2::new(1280.0, 720.0);
//! fit(&mut cam, Vec3::new(1.0, 1.0, 0.5), vp.x / vp.y);   // on load / "fit" button
//! orbit(&mut cam, Vec2::new(30.0, -10.0), vp);             // left-drag (or arcball(from, to))
//! pan(&mut cam, Vec2::new(5.0, 0.0), vp);                  // middle/right-drag
//! zoom_at(&mut cam, 1.1, Vec2::new(640.0, 360.0), vp);     // wheel step at the cursor
//! set_view(&mut cam, StandardView::Front);                 // toolbar buttons
//! let ray = screen_ray(&cam, Vec2::new(10.0, 10.0), vp);   // picking
//! let hit = ray_box(&ray, Vec3::splat(0.5));               // volume bounding box
//! let p = world_to_screen(&cam, Vec3::ZERO, vp);           // overlays (axes, labels)
//! let bar = nice_scale_bar(25.0 * world_units_per_pixel(&cam, vp) as f64, 150.0);
//! let mid = lerp_camera(&cam, &CameraState::default(), 0.5); // animated transitions
//! ```
//! * Drag handlers: [`orbit`] (turntable-like trackball, 360 deg per viewport
//!   width), [`arcball`] (Shoemake/Holroyd trackball), [`roll`], [`pan`],
//!   [`zoom`], [`zoom_at`].
//! * Framing: [`fit`], [`StandardView`] with [`rotation`] and [`set_view`].
//! * Geometry: [`Ray`], [`screen_ray`], [`ray_box`], [`world_to_screen`],
//!   [`world_units_per_pixel`].
//! * Misc: [`nice_scale_bar`] and [`ScaleBar`], [`lerp_camera`].
//!
//! # Standard views
//! "Right/up/toward" are world axes pointing to the screen right, screen up,
//! and toward the viewer (out of the screen).
//!
//! | View | right | up | toward viewer | notes |
//! |---|---|---|---|---|
//! | Front | +X | +Z | -Y | viewer at -Y looking along +Y |
//! | Back | -X | +Z | +Y | |
//! | Left | -Y | +Z | -X | viewer at -X |
//! | Right | +Y | +Z | +X | viewer at +X |
//! | Top | +X | +Y | +Z | looks along -Z |
//! | Bottom | +X | -Y | -Z | looks along +Z (same as Slice) |
//! | Isometric | (+X,+Y)/sqrt2 | +Z side | (+1,-1,+1)/sqrt3 | Front-right-above |
//! | Slice | +X | -Y | -Z | slice image as on disk: x right, row index down, looking along +Z |

use glam::{Mat3, Quat, Vec2, Vec3, Vec4};
use rvox_core::{CameraState, Projection};

/// Smallest allowed camera distance.
pub const MIN_DISTANCE: f32 = 0.02;
/// Largest allowed camera distance.
pub const MAX_DISTANCE: f32 = 50.0;

fn clamp_distance(d: f32) -> f32 {
    if d.is_finite() { d.clamp(MIN_DISTANCE, MAX_DISTANCE) } else { MIN_DISTANCE.max(1.0) }
}

fn viewport_ok(vp: Vec2) -> bool {
    vp.x.is_finite() && vp.y.is_finite() && vp.x > 0.0 && vp.y > 0.0
}

fn finite2(v: Vec2) -> bool {
    v.x.is_finite() && v.y.is_finite()
}

fn norm_quat(q: Quat) -> Quat {
    let n = q.normalize();
    if n.is_finite() { n } else { Quat::IDENTITY }
}

/// Half height of the view window at the target depth, in world units.
fn half_height(cam: &CameraState) -> f32 {
    match cam.projection {
        Projection::Perspective => cam.distance * (cam.fov_y_deg.clamp(1.0, 170.0).to_radians() * 0.5).tan(),
        Projection::Orthographic => cam.ortho_height() * 0.5,
    }
}

/// World units covered by one screen pixel at the target depth (both projections).
pub fn world_units_per_pixel(cam: &CameraState, viewport: Vec2) -> f32 {
    if !viewport_ok(viewport) {
        return 0.0;
    }
    2.0 * half_height(cam) / viewport.y
}

fn ndc(px: Vec2, vp: Vec2) -> Vec2 {
    Vec2::new(px.x / vp.x * 2.0 - 1.0, 1.0 - px.y / vp.y * 2.0)
}

/// Turntable-style orbit about `target`: dragging right rotates the scene
/// about the camera's up axis, dragging down about the camera's right axis.
/// A drag of one viewport width is 360 degrees (the same rate is used
/// vertically). Exactly reversible for single-axis drags.
pub fn orbit(cam: &mut CameraState, delta_px: Vec2, viewport: Vec2) {
    if !viewport_ok(viewport) || !finite2(delta_px) || delta_px == Vec2::ZERO {
        return;
    }
    let k = std::f32::consts::TAU / viewport.x;
    let yaw = Quat::from_axis_angle(cam.up(), -delta_px.x * k);
    let pitch = Quat::from_axis_angle(cam.right(), -delta_px.y * k);
    cam.rotation = norm_quat(yaw * pitch * cam.rotation);
}

fn arc_point(px: Vec2, vp: Vec2) -> Vec3 {
    let r = 0.5 * vp.x.min(vp.y);
    let x = (px.x - vp.x * 0.5) / r;
    let y = -(px.y - vp.y * 0.5) / r;
    let d2 = x * x + y * y;
    let z = if d2 <= 0.5 { (1.0 - d2).sqrt() } else { 0.5 / d2.sqrt() };
    Vec3::new(x, y, z).normalize_or_zero()
}

/// Virtual trackball (Holroyd hyperbolic-sheet variant of Shoemake's
/// arcball): the scene follows the cursor moving from `from_px` to `to_px`.
pub fn arcball(cam: &mut CameraState, from_px: Vec2, to_px: Vec2, viewport: Vec2) {
    if !viewport_ok(viewport) || !finite2(from_px) || !finite2(to_px) {
        return;
    }
    let a = arc_point(from_px, viewport);
    let b = arc_point(to_px, viewport);
    if a == Vec3::ZERO || b == Vec3::ZERO {
        return;
    }
    let q = Quat::from_rotation_arc(a, b);
    if !q.is_finite() {
        return;
    }
    // Scene rotates by q in view space, so the camera rotates by q^-1.
    cam.rotation = norm_quat(cam.rotation * q.inverse());
}

/// Rotate about the view axis. Positive `angle_rad` rotates the scene
/// counter-clockwise on screen.
pub fn roll(cam: &mut CameraState, angle_rad: f32) {
    if !angle_rad.is_finite() {
        return;
    }
    cam.rotation = norm_quat(cam.rotation * Quat::from_rotation_z(-angle_rad));
}

/// Pan so the point at target depth follows the cursor exactly
/// (`delta_px` = cursor movement; right/down are positive).
pub fn pan(cam: &mut CameraState, delta_px: Vec2, viewport: Vec2) {
    if !viewport_ok(viewport) || !finite2(delta_px) {
        return;
    }
    let u = world_units_per_pixel(cam, viewport);
    cam.target += -cam.right() * (delta_px.x * u) + cam.up() * (delta_px.y * u);
}

/// Dolly: `factor > 1` zooms in (distance divided by `factor`), clamped to
/// [`MIN_DISTANCE`]..=[`MAX_DISTANCE`].
pub fn zoom(cam: &mut CameraState, factor: f32) {
    if !factor.is_finite() || factor <= 0.0 {
        return;
    }
    cam.distance = clamp_distance(cam.distance / factor);
}

/// Zoom keeping the world point under `cursor_px` (at target depth) fixed on screen.
pub fn zoom_at(cam: &mut CameraState, factor: f32, cursor_px: Vec2, viewport: Vec2) {
    if !viewport_ok(viewport) || !finite2(cursor_px) || !factor.is_finite() || factor <= 0.0 {
        return;
    }
    let n = ndc(cursor_px, viewport);
    let aspect = viewport.x / viewport.y;
    let (r, u) = (cam.right(), cam.up());
    let hh = half_height(cam);
    let p = cam.target + r * (n.x * hh * aspect) + u * (n.y * hh);
    cam.distance = clamp_distance(cam.distance / factor);
    let hh2 = half_height(cam);
    cam.target = p - r * (n.x * hh2 * aspect) - u * (n.y * hh2);
}

/// Centre the camera on the origin and set the distance so the bounding
/// sphere of the centred box `world_size` fits with a 10% margin, for any
/// orientation and both projections. Distance is clamped to the legal range.
pub fn fit(cam: &mut CameraState, world_size: Vec3, aspect: f32) {
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 };
    let r = if world_size.is_finite() { (world_size.abs().length() * 0.5).max(1e-3) } else { 0.5 };
    let ty = (cam.fov_y_deg.clamp(1.0, 170.0).to_radians() * 0.5).tan();
    let t = ty * aspect.min(1.0); // tan of the smaller half-angle
    let d = match cam.projection {
        Projection::Perspective => {
            let half = t.atan();
            r / half.sin()
        }
        Projection::Orthographic => r / t,
    } * 1.1;
    cam.target = Vec3::ZERO;
    cam.distance = clamp_distance(d);
}

/// Canonical viewing directions; see the crate docs for the axis table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StandardView {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
    Isometric,
    Slice,
}

fn basis(right: Vec3, up: Vec3) -> Quat {
    Quat::from_mat3(&Mat3::from_cols(right, up, right.cross(up))).normalize()
}

/// Camera rotation for a standard view.
pub fn rotation(view: StandardView) -> Quat {
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    match view {
        StandardView::Front => basis(x, z),
        StandardView::Back => basis(-x, z),
        StandardView::Left => basis(-y, z),
        StandardView::Right => basis(y, z),
        StandardView::Top => basis(x, y),
        StandardView::Bottom | StandardView::Slice => basis(x, -y),
        StandardView::Isometric => {
            let toward = Vec3::new(1.0, -1.0, 1.0).normalize();
            let right = z.cross(toward).normalize();
            basis(right, toward.cross(right))
        }
    }
}

/// Set the camera orientation to a standard view (target and distance unchanged).
pub fn set_view(cam: &mut CameraState, view: StandardView) {
    cam.rotation = rotation(view);
}

/// A world-space ray with unit `dir`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray {
    /// Point at parameter `t`.
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }
}

/// World-space ray through pixel `px`. Perspective: starts at the eye.
/// Orthographic: starts on the eye plane, parallel to the view direction.
/// Degenerate viewport gives the central ray.
pub fn screen_ray(cam: &CameraState, px: Vec2, viewport: Vec2) -> Ray {
    let (n, aspect) = if viewport_ok(viewport) && finite2(px) {
        (ndc(px, viewport), viewport.x / viewport.y)
    } else {
        (Vec2::ZERO, 1.0)
    };
    let hh = half_height(cam);
    let (r, u, f) = (cam.right(), cam.up(), cam.forward());
    let eye = cam.eye();
    let off = r * (n.x * hh * aspect) + u * (n.y * hh);
    match cam.projection {
        Projection::Perspective => {
            let dir = (f * cam.distance + off).normalize_or_zero();
            Ray { origin: eye, dir: if dir == Vec3::ZERO { f } else { dir } }
        }
        Projection::Orthographic => Ray { origin: eye + off, dir: f },
    }
}

/// Slab test against the centred box `[-half_size, half_size]`. Returns
/// `(t_near, t_far)`; `t_near` may be negative when the origin is inside.
/// `None` if the ray misses or the box is entirely behind the origin.
pub fn ray_box(ray: &Ray, half_size: Vec3) -> Option<(f32, f32)> {
    let mut t0 = f32::NEG_INFINITY;
    let mut t1 = f32::INFINITY;
    for i in 0..3 {
        let (o, d, h) = (ray.origin[i], ray.dir[i], half_size[i].abs());
        if !(o.is_finite() && d.is_finite() && h.is_finite()) {
            return None;
        }
        if d.abs() < 1e-12 {
            if o.abs() > h {
                return None;
            }
        } else {
            let a = (-h - o) / d;
            let b = (h - o) / d;
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    if t0 <= t1 && t1 >= 0.0 && t0.is_finite() || (t0 == f32::NEG_INFINITY && t1 >= 0.0 && t1.is_finite()) {
        Some((t0, t1))
    } else {
        None
    }
}

/// Project a world point to `(pixel x, pixel y, depth 0..1)`. `None` if the
/// point is behind the camera or the viewport/point is degenerate.
pub fn world_to_screen(cam: &CameraState, p: Vec3, viewport: Vec2) -> Option<Vec3> {
    if !viewport_ok(viewport) || !p.is_finite() {
        return None;
    }
    let view = cam.view_matrix();
    let vz = view.transform_point3(p).z;
    if vz >= -1e-6 {
        return None;
    }
    let c = cam.view_proj(viewport.x / viewport.y) * Vec4::new(p.x, p.y, p.z, 1.0);
    if c.w.abs() < 1e-12 {
        return None;
    }
    let n = c.truncate() / c.w;
    let s = Vec3::new((n.x * 0.5 + 0.5) * viewport.x, (0.5 - n.y * 0.5) * viewport.y, n.z);
    s.is_finite().then_some(s)
}

/// A scale bar: 1-2-5 x 10^n length with its pixel length and label.
#[derive(Clone, Debug, PartialEq)]
pub struct ScaleBar {
    pub length_um: f64,
    pub length_px: f32,
    pub label: String,
}

fn fmt_num(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

/// Choose the longest 1/2/5 x 10^n length not exceeding `max_px` pixels.
/// Label uses nm (< 1 µm), µm, or mm (>= 1000 µm). Degenerate input gives
/// an empty bar (length 0, empty label).
pub fn nice_scale_bar(um_per_pixel: f64, max_px: f32) -> ScaleBar {
    let empty = ScaleBar { length_um: 0.0, length_px: 0.0, label: String::new() };
    if !(um_per_pixel.is_finite() && um_per_pixel > 0.0 && max_px.is_finite() && max_px > 0.0) {
        return empty;
    }
    let max_um = um_per_pixel * max_px as f64;
    if !max_um.is_finite() || max_um <= 0.0 {
        return empty;
    }
    let mut n = max_um.log10().floor() as i32;
    let pow = |n: i32| if n >= 0 { 10f64.powi(n) } else { 1.0 / 10f64.powi(-n) };
    let mut best = 0.0;
    for _ in 0..3 {
        let cands = [5.0, 2.0, 1.0];
        if let Some(m) = cands.iter().find(|&&m| m * pow(n) <= max_um * (1.0 + 1e-12)) {
            best = m * pow(n);
            break;
        }
        n -= 1;
    }
    if best <= 0.0 {
        return empty;
    }
    let label = if best < 1.0 {
        format!("{} nm", fmt_num(best * 1000.0))
    } else if best >= 1000.0 {
        format!("{} mm", fmt_num(best / 1000.0))
    } else {
        format!("{} µm", fmt_num(best))
    };
    ScaleBar { length_um: best, length_px: (best / um_per_pixel) as f32, label }
}

/// Interpolate two cameras: slerp rotation, lerp target / fov, log-space
/// distance. `t` is clamped to 0..=1; projection switches at `t = 0.5`.
pub fn lerp_camera(a: &CameraState, b: &CameraState, t: f32) -> CameraState {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    let da = a.distance.max(MIN_DISTANCE);
    let db = b.distance.max(MIN_DISTANCE);
    CameraState {
        target: a.target.lerp(b.target, t),
        rotation: norm_quat(a.rotation.slerp(b.rotation, t)),
        distance: (da.ln() + (db.ln() - da.ln()) * t).exp(),
        fov_y_deg: a.fov_y_deg + (b.fov_y_deg - a.fov_y_deg) * t,
        projection: if t < 0.5 { a.projection } else { b.projection },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VP: Vec2 = Vec2::new(800.0, 600.0);
    const PROJS: [Projection; 2] = [Projection::Perspective, Projection::Orthographic];

    fn cam(p: Projection) -> CameraState {
        CameraState { projection: p, target: Vec3::new(0.1, -0.2, 0.05), ..Default::default() }
    }
    fn close(a: Vec2, b: Vec2, tol: f32) -> bool {
        (a - b).length() < tol
    }

    #[test]
    fn orbit_preserves_and_reverses() {
        for p in PROJS {
            let mut c = cam(p);
            let c0 = c;
            orbit(&mut c, Vec2::new(120.0, 0.0), VP);
            assert_eq!(c.target, c0.target);
            assert!((c.distance - c0.distance).abs() < 1e-6);
            assert!((c.rotation.length() - 1.0).abs() < 1e-5);
            assert!((c.eye() - c.target).length() - c.distance < 1e-5);
            orbit(&mut c, Vec2::new(-120.0, 0.0), VP);
            assert!(c.rotation.angle_between(c0.rotation) < 1e-4);
            orbit(&mut c, Vec2::new(0.0, 80.0), VP);
            orbit(&mut c, Vec2::new(0.0, -80.0), VP);
            assert!(c.rotation.angle_between(c0.rotation) < 1e-4);
        }
    }

    #[test]
    fn orbit_full_width_is_360_and_direction() {
        let mut c = cam(Projection::Perspective);
        let c0 = c;
        orbit(&mut c, Vec2::new(VP.x, 0.0), VP);
        assert!(c.rotation.angle_between(c0.rotation) < 1e-3);
        // Drag right: a point on the scene's near side moves right.
        let mut c = CameraState { rotation: Quat::IDENTITY, target: Vec3::ZERO, ..Default::default() };
        let p = Vec3::new(0.0, 0.0, 0.3);
        let before = world_to_screen(&c, p, VP).unwrap();
        orbit(&mut c, Vec2::new(20.0, 0.0), VP);
        assert!(world_to_screen(&c, p, VP).unwrap().x > before.x);
        // Drag down: top of the scene comes toward the viewer (moves down).
        let mut c = CameraState { rotation: Quat::IDENTITY, target: Vec3::ZERO, projection: Projection::Orthographic, ..Default::default() };
        let p = Vec3::new(0.0, 0.3, 0.0);
        let before = world_to_screen(&c, p, VP).unwrap();
        orbit(&mut c, Vec2::new(0.0, 20.0), VP);
        assert!(world_to_screen(&c, p, VP).unwrap().y > before.y);
    }

    #[test]
    fn arcball_basics() {
        let mut c = CameraState { rotation: Quat::IDENTITY, target: Vec3::ZERO, ..Default::default() };
        let p = Vec3::new(0.0, 0.0, 0.3);
        let before = world_to_screen(&c, p, VP).unwrap();
        arcball(&mut c, Vec2::new(400.0, 300.0), Vec2::new(450.0, 300.0), VP);
        assert!(world_to_screen(&c, p, VP).unwrap().x > before.x);
        assert!((c.rotation.length() - 1.0).abs() < 1e-5);
        let r = c.rotation;
        arcball(&mut c, Vec2::new(100.0, 100.0), Vec2::new(100.0, 100.0), VP);
        assert_eq!(c.rotation, r);
        arcball(&mut c, Vec2::new(0.0, 0.0), Vec2::new(800.0, 600.0), VP); // outside the ball
        assert!(c.rotation.is_finite());
        arcball(&mut c, Vec2::ZERO, Vec2::ONE, Vec2::ZERO);
        assert!(c.rotation.is_finite());
    }

    #[test]
    fn roll_rotates_ccw() {
        let mut c = CameraState { rotation: Quat::IDENTITY, target: Vec3::ZERO, ..Default::default() };
        let p = Vec3::new(0.2, 0.0, 0.0);
        let before = world_to_screen(&c, p, VP).unwrap();
        roll(&mut c, 0.3);
        let after = world_to_screen(&c, p, VP).unwrap();
        assert!(after.y < before.y); // right point moves up (CCW)
        assert!((c.rotation.length() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn pan_keeps_grabbed_point_under_cursor() {
        for p in PROJS {
            let mut c = cam(p);
            let grabbed = c.target + c.right() * 0.1 + c.up() * 0.05;
            let s0 = world_to_screen(&c, grabbed, VP).unwrap();
            let d = Vec2::new(37.0, -21.0);
            pan(&mut c, d, VP);
            let s1 = world_to_screen(&c, grabbed, VP).unwrap();
            assert!(close(Vec2::new(s1.x, s1.y), Vec2::new(s0.x, s0.y) + d, 1e-2), "{s0:?} {s1:?}");
        }
    }

    #[test]
    fn zoom_and_zoom_at() {
        for p in PROJS {
            let mut c = cam(p);
            let d0 = c.distance;
            zoom(&mut c, 2.0);
            assert!((c.distance - d0 / 2.0).abs() < 1e-6);
            zoom(&mut c, 1e9);
            assert_eq!(c.distance, MIN_DISTANCE);
            zoom(&mut c, 1e-9);
            assert_eq!(c.distance, MAX_DISTANCE);
            zoom(&mut c, f32::NAN);
            zoom(&mut c, -1.0);
            assert_eq!(c.distance, MAX_DISTANCE);

            let mut c = cam(p);
            let cursor = Vec2::new(600.0, 120.0);
            let ray = screen_ray(&c, cursor, VP);
            let grabbed = {
                // intersection with the target-depth plane
                let t = (c.target - ray.origin).dot(c.forward()) / ray.dir.dot(c.forward());
                ray.at(t)
            };
            let s0 = world_to_screen(&c, grabbed, VP).unwrap();
            zoom_at(&mut c, 1.7, cursor, VP);
            let s1 = world_to_screen(&c, grabbed, VP).unwrap();
            assert!(close(Vec2::new(s0.x, s0.y), Vec2::new(s1.x, s1.y), 1e-2), "{s0:?} {s1:?}");
            assert!((c.distance - 2.6 / 1.7).abs() < 1e-5);
        }
    }

    #[test]
    fn centre_ray_hits_target_and_inverse() {
        for p in PROJS {
            let c = cam(p);
            let r = screen_ray(&c, VP * 0.5, VP);
            let t = (c.target - r.origin).dot(r.dir);
            assert!((r.at(t) - c.target).length() < 1e-5);
            assert!((r.dir.length() - 1.0).abs() < 1e-5);
            for px in [Vec2::new(10.0, 20.0), Vec2::new(790.0, 580.0), Vec2::new(400.0, 50.0)] {
                let r = screen_ray(&c, px, VP);
                let q = world_to_screen(&c, r.at(1.7), VP).unwrap();
                assert!(close(Vec2::new(q.x, q.y), px, 5e-3), "{px:?} {q:?}");
                assert!(q.z > 0.0 && q.z < 1.0);
            }
        }
    }

    #[test]
    fn behind_camera_is_none() {
        for p in PROJS {
            let c = cam(p);
            assert!(world_to_screen(&c, c.eye() - c.forward(), VP).is_none());
            assert!(world_to_screen(&c, c.target, Vec2::ZERO).is_none());
        }
    }

    #[test]
    fn ray_box_cases() {
        let h = Vec3::splat(0.5);
        let r = Ray { origin: Vec3::new(0.0, 0.0, 3.0), dir: Vec3::NEG_Z };
        let (a, b) = ray_box(&r, h).unwrap();
        assert!((a - 2.5).abs() < 1e-6 && (b - 3.5).abs() < 1e-6);
        let miss = Ray { origin: Vec3::new(1.0, 0.0, 3.0), dir: Vec3::NEG_Z };
        assert!(ray_box(&miss, h).is_none());
        let behind = Ray { origin: Vec3::new(0.0, 0.0, 3.0), dir: Vec3::Z };
        assert!(ray_box(&behind, h).is_none());
        let inside = Ray { origin: Vec3::ZERO, dir: Vec3::X };
        let (a, b) = ray_box(&inside, h).unwrap();
        assert!(a < 0.0 && (b - 0.5).abs() < 1e-6);
        let diag = Ray { origin: Vec3::splat(2.0), dir: -Vec3::ONE.normalize() };
        assert!(ray_box(&diag, h).is_some());
        let nan = Ray { origin: Vec3::NAN, dir: Vec3::X };
        assert!(ray_box(&nan, h).is_none());
    }

    #[test]
    fn fit_contains_corners() {
        let sizes = [Vec3::ONE, Vec3::new(1.0, 0.2, 0.05), Vec3::new(0.05, 0.05, 1.0), Vec3::new(1.0, 1.0, 0.01)];
        let rots = [Quat::IDENTITY, Quat::from_rotation_y(0.6) * Quat::from_rotation_x(-0.4), rotation(StandardView::Isometric)];
        for p in PROJS {
            for s in sizes {
                for aspect in [0.25, 0.6, 1.0, 1.78, 4.0] {
                    for rot in rots {
                        let mut c = CameraState { projection: p, rotation: rot, target: Vec3::splat(3.0), ..Default::default() };
                        fit(&mut c, s, aspect);
                        let vp = Vec2::new(1000.0 * aspect, 1000.0);
                        assert_eq!(c.target, Vec3::ZERO);
                        for i in 0..8 {
                            let sgn = Vec3::new(
                                if i & 1 == 0 { -1.0 } else { 1.0 },
                                if i & 2 == 0 { -1.0 } else { 1.0 },
                                if i & 4 == 0 { -1.0 } else { 1.0 },
                            );
                            let q = world_to_screen(&c, sgn * s * 0.5, vp).expect("in front");
                            assert!(q.x >= 0.0 && q.x <= vp.x && q.y >= 0.0 && q.y <= vp.y, "{p:?} {s:?} {aspect} {q:?}");
                            assert!(q.z > 0.0 && q.z < 1.0);
                        }
                    }
                }
            }
        }
        let mut c = CameraState::default();
        fit(&mut c, Vec3::ZERO, 0.0);
        assert!(c.distance.is_finite() && c.distance >= MIN_DISTANCE);
        fit(&mut c, Vec3::NAN, f32::NAN);
        assert!(c.distance.is_finite());
    }

    /// Screen direction (right, up, toward-viewer components) of a world axis.
    fn axes(view: StandardView, axis: Vec3) -> Vec3 {
        let q = rotation(view);
        q.inverse() * axis // x: right, y: up, z: toward viewer
    }

    #[test]
    fn standard_views_axes() {
        use StandardView::*;
        let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
        // (view, right, up, toward)
        let table = [
            (Front, x, z, -y),
            (Back, -x, z, y),
            (Left, -y, z, -x),
            (Right, y, z, x),
            (Top, x, y, z),
            (Bottom, x, -y, -z),
            (Slice, x, -y, -z),
        ];
        for (v, r, u, t) in table {
            assert!((rotation(v).length() - 1.0).abs() < 1e-5);
            assert!((axes(v, r) - Vec3::X).length() < 1e-5, "{v:?} right");
            assert!((axes(v, u) - Vec3::Y).length() < 1e-5, "{v:?} up");
            assert!((axes(v, t) - Vec3::Z).length() < 1e-5, "{v:?} toward");
        }
        // Isometric: +Z points up (screen x == 0, y > 0), viewer at (1,-1,1).
        let zi = axes(Isometric, z);
        assert!(zi.x.abs() < 1e-5 && zi.y > 0.5);
        let toward = Vec3::new(1.0, -1.0, 1.0).normalize();
        assert!((axes(Isometric, toward) - Vec3::Z).length() < 1e-5);
        // Projected check, slice view: +x right, +y down.
        let mut c = CameraState { target: Vec3::ZERO, ..Default::default() };
        set_view(&mut c, Slice);
        let o = world_to_screen(&c, Vec3::ZERO, VP).unwrap();
        let px = world_to_screen(&c, Vec3::X * 0.1, VP).unwrap();
        let py = world_to_screen(&c, Vec3::Y * 0.1, VP).unwrap();
        assert!(px.x > o.x && (px.y - o.y).abs() < 1e-3);
        assert!(py.y > o.y && (py.x - o.x).abs() < 1e-3);
        assert_eq!(c.distance, CameraState::default().distance);
    }

    #[test]
    fn scale_bar() {
        let b = nice_scale_bar(10.0, 100.0);
        assert_eq!(b.length_um, 1000.0);
        assert_eq!(b.label, "1 mm");
        assert!((b.length_px - 100.0).abs() < 1e-3);
        let b = nice_scale_bar(10.0, 99.0);
        assert_eq!(b.length_um, 500.0);
        assert_eq!(b.label, "500 µm");
        assert!(b.length_px <= 99.0);
        let b = nice_scale_bar(1.0, 25.0);
        assert_eq!((b.length_um, b.label.as_str()), (20.0, "20 µm"));
        let b = nice_scale_bar(0.01, 100.0);
        assert_eq!((b.length_um, b.label.as_str()), (1.0, "1 µm"));
        let b = nice_scale_bar(0.005, 100.0);
        assert_eq!(b.label, "500 nm");
        let b = nice_scale_bar(0.0021, 100.0);
        assert_eq!(b.label, "200 nm");
        let b = nice_scale_bar(20.0, 250.0);
        assert_eq!(b.label, "5 mm");
        let b = nice_scale_bar(100.0, 200.0);
        assert_eq!(b.label, "20 mm");
        for bad in [(0.0, 100.0), (-1.0, 100.0), (f64::NAN, 10.0), (1.0, 0.0), (1.0, f32::NAN)] {
            let b = nice_scale_bar(bad.0, bad.1);
            assert!(b.label.is_empty() && b.length_um == 0.0 && b.length_px == 0.0);
        }
    }

    #[test]
    fn lerp_cases() {
        let a = CameraState::default();
        let mut b = CameraState { target: Vec3::new(1.0, 2.0, 3.0), distance: 0.5, ..Default::default() };
        set_view(&mut b, StandardView::Front);
        let s = lerp_camera(&a, &b, 0.0);
        assert!(s.rotation.angle_between(a.rotation) < 1e-5 && (s.distance - a.distance).abs() < 1e-5);
        let e = lerp_camera(&a, &b, 1.0);
        assert!(e.rotation.angle_between(b.rotation) < 1e-4 && (e.distance - 0.5).abs() < 1e-5);
        let m = lerp_camera(&a, &b, 0.5);
        assert!((m.distance - (2.6f32 * 0.5).sqrt()).abs() < 1e-4);
        assert!((m.rotation.length() - 1.0).abs() < 1e-5);
        assert!(m.target.is_finite());
    }

    #[test]
    fn degenerate_inputs_no_nan() {
        for p in PROJS {
            let mut c = cam(p);
            let c0 = c;
            orbit(&mut c, Vec2::ZERO, VP);
            orbit(&mut c, Vec2::new(5.0, 5.0), Vec2::ZERO);
            pan(&mut c, Vec2::new(5.0, 5.0), Vec2::ZERO);
            pan(&mut c, Vec2::NAN, VP);
            zoom_at(&mut c, 2.0, Vec2::ONE, Vec2::ZERO);
            roll(&mut c, f32::NAN);
            assert_eq!(c, c0);
            let r = screen_ray(&c, Vec2::new(1.0, 1.0), Vec2::ZERO);
            assert!(r.dir.is_finite() && r.origin.is_finite());
            assert_eq!(world_units_per_pixel(&c, Vec2::ZERO), 0.0);
            assert!(world_units_per_pixel(&c, VP) > 0.0);
        }
    }
}
