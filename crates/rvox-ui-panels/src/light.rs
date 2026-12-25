//! The light source controls: direction maths, presets and the light ball.
//!
//! All controls speak in **view** directions, "as you see it now": x to the right, y up, z
//! towards the viewer. `Lighting::light_dir` is stored in the space that `Lighting::space`
//! names, so for a light fixed to the specimen the functions here convert with the camera
//! rotation (camera-to-world, as `CameraState::rotation`).

use egui::{Color32, Mesh, Painter, Pos2, Response, Sense, Shape, Stroke, Ui, Vec2, vec2};
use rvox_core::glam::{Quat, Vec3};
use rvox_core::{LightSpace, Lighting};

/// Width and height of the light ball in points.
pub const BALL_SIZE: f32 = 90.0;

/// Distance of a point light when it is switched on (world units; the longest volume edge is 1).
pub const DEFAULT_POINT_DISTANCE: f32 = 2.0;

/// A ready-made light direction, as the viewer sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightPreset {
    /// Straight from the viewer.
    Headlight,
    /// From above and the left.
    TopLeft,
    /// From the right, nearly along the surface: it shows small height differences.
    Side,
}

impl LightPreset {
    pub const ALL: [LightPreset; 3] = [LightPreset::Headlight, LightPreset::TopLeft, LightPreset::Side];

    pub fn label(self) -> &'static str {
        match self {
            LightPreset::Headlight => "Headlight",
            LightPreset::TopLeft => "Top left",
            LightPreset::Side => "Side",
        }
    }

    /// Unit direction towards the light in view space. In azimuth / elevation: Headlight 0 / 0,
    /// Top left -45 / 45, Side 75 / 0 (see [`crate::render_panel::angles_to_dir`]).
    pub fn view_dir(self) -> Vec3 {
        let (azimuth, elevation) = match self {
            LightPreset::Headlight => (0.0, 0.0),
            LightPreset::TopLeft => (-45.0, 45.0),
            LightPreset::Side => (75.0, 0.0),
        };
        crate::render_panel::angles_to_dir(azimuth, elevation)
    }
}

fn unit_or_z(v: Vec3) -> Vec3 {
    if v.is_finite() && v.length_squared() > 1e-12 { v.normalize_or(Vec3::Z) } else { Vec3::Z }
}

fn unit_rotation(q: Quat) -> Quat {
    if q.is_finite() && q.length_squared() > 1e-12 { q.normalize() } else { Quat::IDENTITY }
}

/// The stored light direction as the viewer sees it now.
///
/// A light that moves with the camera is stored as a view direction already. A light fixed to
/// the specimen is stored as a world direction `w`; the view direction is `R^-1 * w`, where `R`
/// is the camera rotation (view to world) and `R^-1` turns back. Example: `w` = world +X and a
/// camera turned 90 degrees to stand on the +X side gives view +Z (from the viewer).
pub fn dir_in_view(dir: Vec3, space: LightSpace, camera_rotation: Quat) -> Vec3 {
    let d = unit_or_z(dir);
    match space {
        LightSpace::Camera => d,
        LightSpace::Specimen => unit_or_z(unit_rotation(camera_rotation).inverse() * d),
    }
}

/// The value to store in `Lighting::light_dir` for a light that the viewer sees at `view_dir`.
/// This is the inverse of [`dir_in_view`]: for a light fixed to the specimen `w = R * v`
/// (`v` = view direction, `R` = camera rotation, `w` = world direction).
pub fn dir_from_view(view_dir: Vec3, space: LightSpace, camera_rotation: Quat) -> Vec3 {
    let v = unit_or_z(view_dir);
    match space {
        LightSpace::Camera => v,
        LightSpace::Specimen => unit_or_z(unit_rotation(camera_rotation) * v),
    }
}

/// Change what the light is fixed to without moving it on screen: the direction is converted,
/// so the picture stays the same until the camera moves.
pub fn set_light_space(l: &mut Lighting, space: LightSpace, camera_rotation: Quat) {
    if l.space != space {
        let seen = dir_in_view(l.light_dir, l.space, camera_rotation);
        l.space = space;
        l.light_dir = dir_from_view(seen, space, camera_rotation);
    }
}

/// Direction for a pointer position on the light ball (also used for the drag in the 3-D view).
///
/// `offset` is the position from the circle centre in units of the radius, y down as on screen.
/// The circle is the front half of a ball seen from the viewer. Inside it, the direction is
/// `(x, -y, z)` with `z = sqrt(1 - x^2 - y^2)`, so the length is 1. Example: the centre gives
/// (0, 0, 1) = from the viewer; half a radius to the right gives (0.5, 0, 0.87) = 30 degrees to
/// the right. Outside the circle the point is moved to the rim: a light from the side (z = 0).
pub fn offset_to_dir(offset: Vec2) -> Vec3 {
    if !(offset.x.is_finite() && offset.y.is_finite()) {
        return Vec3::Z;
    }
    let (x, y) = (offset.x, -offset.y);
    let r = x.hypot(y);
    if r <= 1.0 {
        Vec3::new(x, y, (1.0 - r * r).max(0.0).sqrt())
    } else {
        Vec3::new(x / r, y / r, 0.0)
    }
}

/// Where a view direction shows on the ball, and whether it is behind.
///
/// The position is `(x, -y)` of the direction scaled to length 1, in units of the radius (y down
/// as on screen). "Behind" means `z < 0`: the light is on the far side of the specimen; the ball
/// shows only the front half, so such a light is drawn as a ring.
pub fn dir_to_offset(view_dir: Vec3) -> (Vec2, bool) {
    let d = unit_or_z(view_dir);
    (vec2(d.x, -d.y), d.z < -1e-4)
}

/// Grey level 0..1 of the ball at `offset` (units of the radius, y down) for a light at
/// `view_dir`; `None` outside the ball.
///
/// `level = 0.15 + 0.6 * c + 0.25 * c^24`, where `c` is the cosine of the angle between the ball
/// surface at this point and the light (0 when the surface faces away). The first part is the
/// shadow side, the second the lit side, the third a small bright spot exactly where the surface
/// faces the light.
pub fn ball_level(offset: Vec2, view_dir: Vec3) -> Option<f32> {
    let r2 = offset.length_sq();
    if !(r2.is_finite() && r2 <= 1.0 + 1e-4) {
        return None;
    }
    let c = offset_to_dir(offset).dot(unit_or_z(view_dir)).clamp(0.0, 1.0);
    Some(0.15 + 0.6 * c + 0.25 * c.powi(24))
}

/// Repair light values that are not numbers or are outside the range of the controls.
/// Returns true when something changed.
pub fn repair_lighting(l: &mut Lighting) -> bool {
    use crate::util::repair;
    let d = Lighting::default();
    let mut changed = repair(&mut l.ambient, d.ambient);
    changed |= repair(&mut l.diffuse, d.diffuse);
    changed |= repair(&mut l.specular, d.specular);
    changed |= repair(&mut l.shininess, d.shininess);
    changed |= repair(&mut l.intensity, d.intensity);
    let i = l.intensity.clamp(0.0, Lighting::MAX_INTENSITY);
    changed |= i != l.intensity;
    l.intensity = i;
    if !(l.light_dir.is_finite() && l.light_dir.length_squared() > 1e-12) {
        l.light_dir = d.light_dir;
        changed = true;
    }
    if let Some(x) = l.point_distance {
        let (near, far) = Lighting::POINT_DISTANCE_RANGE;
        let y = if x.is_finite() { x.clamp(near, far) } else { DEFAULT_POINT_DISTANCE };
        changed |= y.to_bits() != x.to_bits();
        l.point_distance = Some(y);
    }
    changed
}

fn paint_ball(painter: &Painter, center: Pos2, radius: f32, view_dir: Vec3, enabled: bool) {
    const RINGS: u32 = 10;
    const SEGMENTS: u32 = 40;
    let dim = if enabled { 1.0 } else { 0.45 };
    let colour = |offset: Vec2| {
        // Offsets on the rim can be slightly outside the circle from rounding.
        let level = ball_level(offset * 0.999, view_dir).unwrap_or(0.15);
        Color32::from_gray((level * dim * 255.0).round() as u8)
    };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, colour(Vec2::ZERO));
    for ring in 1..=RINGS {
        for s in 0..SEGMENTS {
            let angle = s as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            let offset = vec2(angle.cos(), angle.sin()) * (ring as f32 / RINGS as f32);
            mesh.colored_vertex(center + offset * radius, colour(offset));
        }
    }
    let at = |ring: u32, s: u32| 1 + (ring - 1) * SEGMENTS + s % SEGMENTS;
    for s in 0..SEGMENTS {
        mesh.add_triangle(0, at(1, s), at(1, s + 1));
        for ring in 1..RINGS {
            mesh.add_triangle(at(ring, s), at(ring + 1, s), at(ring + 1, s + 1));
            mesh.add_triangle(at(ring, s), at(ring + 1, s + 1), at(ring, s + 1));
        }
    }
    painter.add(Shape::mesh(mesh));
    painter.circle_stroke(center, radius, Stroke::new(1.0, Color32::from_gray(110)));
    let (offset, behind) = dir_to_offset(view_dir);
    let spot = center + offset * radius;
    let amber = Color32::from_rgb(255, 200, 60).gamma_multiply(dim);
    if behind {
        painter.circle_stroke(spot, 3.5, Stroke::new(1.5, amber));
    } else {
        painter.circle_filled(spot, 3.5, amber);
        painter.circle_stroke(spot, 4.0, Stroke::new(1.0, Color32::from_black_alpha(160)));
    }
}

/// A shaded ball that shows where the light comes from (`view_dir`). Pressing or dragging on it
/// picks a new direction on the front half (see [`offset_to_dir`]); it is returned in view space.
pub fn light_ball(ui: &mut Ui, view_dir: Vec3) -> (Response, Option<Vec3>) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(BALL_SIZE), Sense::click_and_drag());
    let (center, radius) = (rect.center(), BALL_SIZE * 0.5 - 4.0);
    let held = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
    let picked = if held || resp.clicked() { resp.interact_pointer_pos().map(|p| offset_to_dir((p - center) / radius)) } else { None };
    if ui.is_rect_visible(rect) {
        paint_ball(ui.painter(), center, radius, picked.unwrap_or(view_dir), ui.is_enabled());
    }
    (resp, picked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn pointer_and_direction_mapping() {
        assert!(close(offset_to_dir(Vec2::ZERO), Vec3::Z));
        assert!(close(offset_to_dir(vec2(0.5, 0.0)), Vec3::new(0.5, 0.0, 0.75f32.sqrt())));
        // Up on screen (negative y) is a light from above.
        assert!(close(offset_to_dir(vec2(0.0, -1.0)), Vec3::Y));
        // Outside the circle: on the rim.
        assert!(close(offset_to_dir(vec2(30.0, 0.0)), Vec3::X));
        assert!(close(offset_to_dir(vec2(f32::NAN, 0.0)), Vec3::Z));
        for o in [vec2(0.0, 0.0), vec2(0.3, -0.4), vec2(-0.7, 0.2)] {
            let (back, behind) = dir_to_offset(offset_to_dir(o));
            assert!((back - o).length() < 1e-5 && !behind, "{o:?} {back:?}");
        }
        assert!(dir_to_offset(Vec3::new(0.0, 0.5, -1.0)).1);
        assert_eq!(dir_to_offset(Vec3::NAN), (Vec2::ZERO, false));
    }

    #[test]
    fn ball_is_brightest_where_the_light_is() {
        let light = offset_to_dir(vec2(-0.4, -0.3));
        let spot = ball_level(vec2(-0.4, -0.3), light).unwrap();
        assert!((spot - 1.0).abs() < 1e-4);
        for o in [vec2(0.0, 0.0), vec2(0.4, 0.3), vec2(-0.6, -0.3), vec2(1.0, 0.0)] {
            assert!(ball_level(o, light).unwrap() < spot, "{o:?}");
        }
        assert_eq!(ball_level(vec2(0.0, 0.0), Vec3::NEG_Z), Some(0.15));
        assert_eq!(ball_level(vec2(2.0, 0.0), light), None);
        assert_eq!(ball_level(vec2(f32::NAN, 0.0), light), None);
    }

    #[test]
    fn view_and_stored_directions() {
        let q = Quat::from_rotation_y(FRAC_PI_2);
        let d = Vec3::new(1.0, 2.0, 2.0);
        assert!(close(dir_in_view(d, LightSpace::Camera, q), d / 3.0));
        assert!(close(dir_in_view(Vec3::X, LightSpace::Specimen, q), Vec3::Z));
        assert!(close(dir_from_view(Vec3::Z, LightSpace::Specimen, q), Vec3::X));
        for space in [LightSpace::Camera, LightSpace::Specimen] {
            assert!(close(dir_in_view(dir_from_view(d, space, q), space, q), d / 3.0));
            assert!(close(dir_in_view(Vec3::ZERO, space, Quat::IDENTITY), Vec3::Z));
            assert!(dir_in_view(d, space, Quat::NAN).is_finite());
            assert!(dir_from_view(Vec3::NAN, space, Quat::from_xyzw(0.0, 0.0, 0.0, 0.0)).is_finite());
        }
    }

    #[test]
    fn changing_the_space_does_not_move_the_light() {
        let q = Quat::from_rotation_y(0.6) * Quat::from_rotation_x(-0.4);
        let mut l = Lighting::default();
        let seen = dir_in_view(l.light_dir, l.space, q);
        set_light_space(&mut l, LightSpace::Specimen, q);
        assert_eq!(l.space, LightSpace::Specimen);
        assert!(close(dir_in_view(l.light_dir, l.space, q), seen));
        assert!(!close(l.light_dir, seen), "the stored value is a world direction now");
        set_light_space(&mut l, LightSpace::Camera, q);
        assert!(close(l.light_dir, seen));
        let before = l;
        set_light_space(&mut l, LightSpace::Camera, q);
        assert_eq!(l, before);
    }

    #[test]
    fn presets() {
        assert!(close(LightPreset::Headlight.view_dir(), Vec3::Z));
        let t = LightPreset::TopLeft.view_dir();
        assert!(t.x < 0.0 && t.y > 0.0 && t.z > 0.0);
        let s = LightPreset::Side.view_dir();
        assert!(s.x > 0.9 && s.y.abs() < 1e-6 && s.z > 0.0, "{s:?}");
        for p in LightPreset::ALL {
            assert!((p.view_dir().length() - 1.0).abs() < 1e-5);
            assert!(!p.label().is_empty());
        }
    }

    #[test]
    fn repairs() {
        let mut l = Lighting::default();
        assert!(!repair_lighting(&mut l));
        l = Lighting { intensity: f32::NAN, light_dir: Vec3::ZERO, point_distance: Some(f32::NAN), ambient: f32::NAN, ..l };
        assert!(repair_lighting(&mut l));
        assert_eq!(l, Lighting { point_distance: Some(DEFAULT_POINT_DISTANCE), ..Default::default() });
        l = Lighting { intensity: 50.0, point_distance: Some(0.0), ..l };
        assert!(repair_lighting(&mut l));
        assert_eq!((l.intensity, l.point_distance), (Lighting::MAX_INTENSITY, Some(Lighting::POINT_DISTANCE_RANGE.0)));
        assert!(!repair_lighting(&mut l));
    }

    #[test]
    fn light_ball_runs_without_input() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            for d in [Vec3::Z, Vec3::NEG_Z, Vec3::NAN] {
                assert_eq!(light_ball(ui, d).1, None);
            }
        });
        out.textures_delta.clear();
    }
}
