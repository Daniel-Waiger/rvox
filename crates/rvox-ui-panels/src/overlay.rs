//! Viewport overlays: bounding / clip box, axes gizmo, scale bar, light marker.
//!
//! The projection, clipping and nice-number logic is in pure functions.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke};
use rvox_core::ClipBox;
use rvox_core::glam::{Mat4, Quat, Vec3, Vec4};

/// The 12 edges of a box as pairs of corner indices (corner bit 0 = x, 1 = y, 2 = z).
pub const BOX_EDGES: [(usize, usize); 12] = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];

/// Smallest clip-space `w` that is kept (guards the perspective divide).
const W_EPS: f32 = 1e-5;

/// The 8 corners of the box `min..max` (corner bit 0 = x, 1 = y, 2 = z).
pub fn box_corners(min: Vec3, max: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|i| Vec3::new(if i & 1 == 0 { min.x } else { max.x }, if i & 2 == 0 { min.y } else { max.y }, if i & 4 == 0 { min.z } else { max.z }))
}

fn clip_by(a: Vec4, b: Vec4, da: f32, db: f32) -> Option<(Vec4, Vec4)> {
    match (da >= 0.0, db >= 0.0) {
        (true, true) => Some((a, b)),
        (false, false) => None,
        (true, false) => Some((a, a + (b - a) * (da / (da - db)))),
        (false, true) => Some((a + (b - a) * (da / (da - db)), b)),
    }
}

/// Clip a segment in clip space against the near plane (`z >= 0`, wgpu depth 0..1)
/// and `w > ~0`, before any perspective divide. `None` when nothing remains.
pub fn clip_segment_near(a: Vec4, b: Vec4) -> Option<(Vec4, Vec4)> {
    if !(a.is_finite() && b.is_finite()) {
        return None;
    }
    let (a, b) = clip_by(a, b, a.z, b.z)?;
    clip_by(a, b, a.w - W_EPS, b.w - W_EPS)
}

/// Clip-space point to screen position inside `rect` (y down).
pub fn clip_to_screen(c: Vec4, rect: Rect) -> Pos2 {
    let ndc_x = c.x / c.w;
    let ndc_y = c.y / c.w;
    Pos2::new(rect.min.x + (ndc_x * 0.5 + 0.5) * rect.width(), rect.min.y + (0.5 - ndc_y * 0.5) * rect.height())
}

/// Project a world point to screen coordinates; `None` when behind the near plane.
pub fn project_point(view_proj: Mat4, p: Vec3, rect: Rect) -> Option<Pos2> {
    let c = view_proj * p.extend(1.0);
    (c.is_finite() && c.z >= 0.0 && c.w > W_EPS).then(|| clip_to_screen(c, rect))
}

/// Screen-space segments of the 12 edges of the world-space box `min..max`.
/// Edges are clipped against the near plane in clip space first.
pub fn box_edges_screen(view_proj: Mat4, rect: Rect, min: Vec3, max: Vec3) -> Vec<[Pos2; 2]> {
    let clip: Vec<Vec4> = box_corners(min, max).iter().map(|p| view_proj * p.extend(1.0)).collect();
    BOX_EDGES
        .iter()
        .filter_map(|&(i, j)| clip_segment_near(clip[i], clip[j]).map(|(a, b)| [clip_to_screen(a, rect), clip_to_screen(b, rect)]))
        .collect()
}

fn usable(rect: Rect) -> bool {
    rect.is_finite() && rect.width() >= 1.0 && rect.height() >= 1.0
}

/// Draw the volume bounding box and, when `clip` is not full, the clip box in a second colour.
/// `world_size` is `Volume::world_size()`; the box is centred on the origin.
pub fn paint_bounding_box(painter: &Painter, rect: Rect, view_proj: Mat4, world_size: Vec3, clip: &ClipBox, color: Color32) {
    if !usable(rect) || !world_size.is_finite() || !view_proj.is_finite() {
        return;
    }
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(rect));
    let half = world_size.abs() * 0.5;
    for [a, b] in box_edges_screen(view_proj, rect, -half, half) {
        painter.line_segment([a, b], Stroke::new(1.0, color));
    }
    if !clip.is_full() {
        let c = clip.normalized();
        let (lo, hi) = ((c.min - Vec3::splat(0.5)) * world_size, (c.max - Vec3::splat(0.5)) * world_size);
        let clip_color = Color32::from_rgb(255, 170, 40);
        for [a, b] in box_edges_screen(view_proj, rect, lo.min(hi), lo.max(hi)) {
            painter.line_segment([a, b], Stroke::new(1.5, clip_color));
        }
    }
}

/// Axis triad entry: label, colour, screen end point and view depth (larger = nearer).
#[derive(Clone, Copy, Debug)]
pub struct GizmoAxis {
    pub label: &'static str,
    pub color: Color32,
    pub end: Pos2,
    pub depth: f32,
}

/// Compute the three triad axes for a camera `rotation` (camera-to-world), sorted far to near.
pub fn gizmo_axes(rotation: Quat, center: Pos2, radius: f32) -> [GizmoAxis; 3] {
    let inv = if rotation.is_finite() && rotation.length_squared() > 1e-12 { rotation.normalize().inverse() } else { Quat::IDENTITY };
    let defs = [("X", Vec3::X, Color32::from_rgb(230, 70, 70)), ("Y", Vec3::Y, Color32::from_rgb(80, 200, 80)), ("Z", Vec3::Z, Color32::from_rgb(80, 130, 240))];
    let mut axes = defs.map(|(label, dir, color)| {
        let v = inv * dir;
        GizmoAxis { label, color, end: Pos2::new(center.x + v.x * radius, center.y - v.y * radius), depth: v.z }
    });
    axes.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    axes
}

/// Draw a small X/Y/Z triad in the bottom-left corner of `rect`.
pub fn paint_axes_gizmo(painter: &Painter, rect: Rect, rotation: Quat) {
    if !usable(rect) {
        return;
    }
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(rect));
    let radius = (rect.width().min(rect.height()) * 0.09).clamp(14.0, 44.0);
    let center = Pos2::new(rect.left() + radius + 18.0, rect.bottom() - radius - 18.0);
    for a in gizmo_axes(rotation, center, radius) {
        let w = if a.depth < 0.0 { 1.5 } else { 2.5 };
        let c = if a.depth < 0.0 { a.color.gamma_multiply(0.6) } else { a.color };
        painter.line_segment([center, a.end], Stroke::new(w, c));
        let dir = (a.end - center).normalized();
        let dir = if dir.is_finite() { dir } else { egui::Vec2::ZERO };
        painter.text(a.end + dir * 8.0, Align2::CENTER_CENTER, a.label, FontId::proportional(12.0), c);
    }
}

/// Largest 1-2-5 x 10^n value that is <= `target` (`None` for non-positive / non-finite input).
pub fn nice_length(target: f64) -> Option<f64> {
    if !target.is_finite() || target <= 0.0 {
        return None;
    }
    let mut p = 10f64.powf(target.log10().floor());
    // Guard against floating-point error in log10/powf.
    if p > target {
        p /= 10.0;
    } else if p * 10.0 <= target {
        p *= 10.0;
    }
    let m = target / p;
    let f = if m >= 5.0 { 5.0 } else if m >= 2.0 { 2.0 } else { 1.0 };
    Some(f * p)
}

/// Label for a length in micrometres: nm below 1 µm, µm below 1 mm, else mm.
pub fn scale_bar_label(um: f64) -> String {
    let (v, unit) = if um < 1.0 {
        (um * 1000.0, "nm")
    } else if um < 1000.0 {
        (um, "µm")
    } else {
        (um / 1000.0, "mm")
    };
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} {unit}")
}

/// `(length in µm, length in pixels, label)` of a scale bar spanning about a fifth of `viewport_width`.
pub fn scale_bar_spec(viewport_width: f32, um_per_pixel: f64) -> Option<(f64, f32, String)> {
    if !viewport_width.is_finite() || viewport_width < 1.0 || !um_per_pixel.is_finite() || um_per_pixel <= 0.0 {
        return None;
    }
    let um = nice_length(viewport_width as f64 * 0.2 * um_per_pixel)?;
    let px = (um / um_per_pixel) as f32;
    px.is_finite().then(|| (um, px, scale_bar_label(um)))
}

/// Draw a scale bar in the bottom-right corner, outlined for contrast on any background.
pub fn paint_scale_bar(painter: &Painter, rect: Rect, um_per_pixel: f64) {
    if !usable(rect) {
        return;
    }
    let Some((_, px, label)) = scale_bar_spec(rect.width(), um_per_pixel) else { return };
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(rect));
    let right = rect.right() - 18.0;
    let y = rect.bottom() - 22.0;
    let (a, b) = (Pos2::new(right - px, y), Pos2::new(right, y));
    let tick = 5.0;
    let dark = Color32::from_black_alpha(220);
    let draw = |stroke: Stroke, grow: f32| {
        painter.line_segment([Pos2::new(a.x - grow, y), Pos2::new(b.x + grow, y)], stroke);
        painter.line_segment([Pos2::new(a.x, y - tick), Pos2::new(a.x, y + tick)], stroke);
        painter.line_segment([Pos2::new(b.x, y - tick), Pos2::new(b.x, y + tick)], stroke);
    };
    draw(Stroke::new(4.0, dark), 1.0);
    draw(Stroke::new(2.0, Color32::WHITE), 0.0);
    let pos = Pos2::new((a.x + b.x) * 0.5, y - tick - 4.0);
    let font = FontId::proportional(13.0);
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        painter.text(pos + egui::vec2(dx, dy), Align2::CENTER_BOTTOM, &label, font.clone(), dark);
    }
    painter.text(pos, Align2::CENTER_BOTTOM, &label, font, Color32::WHITE);
}

/// Radius of the circle in the 3-D view that stands for the front half of the light ball while
/// the light is moved with the mouse: 45 % of the shorter side of the view, at least 1 point.
pub fn light_circle_radius(rect: Rect) -> f32 {
    let r = 0.45 * rect.width().min(rect.height());
    if r.is_finite() { r.max(1.0) } else { 1.0 }
}

/// Light direction (view space) for the pointer at `pos` in the 3-D view `rect`.
///
/// The same mapping as the light ball: `offset = (pos - centre) / radius` with
/// [`light_circle_radius`], then [`crate::light::offset_to_dir`]. The centre of the view is a
/// light from the viewer; the circle and everything outside it is a light from the side.
pub fn viewport_light_dir(pos: Pos2, rect: Rect) -> Vec3 {
    crate::light::offset_to_dir((pos - rect.center()) / light_circle_radius(rect))
}

/// Screen position of the light marker for a light at `view_dir`, and whether the light is
/// behind: `position = centre + radius * (x, -y)` of the direction scaled to length 1.
pub fn light_marker(rect: Rect, view_dir: Vec3) -> (Pos2, bool) {
    let (offset, behind) = crate::light::dir_to_offset(view_dir);
    (rect.center() + offset * light_circle_radius(rect), behind)
}

/// Draw where the light comes from: a small sun on the light circle, a line to the centre of the
/// view and `note` at the top. A light behind the specimen is drawn as an empty sun.
pub fn paint_light_marker(painter: &Painter, rect: Rect, view_dir: Vec3, note: &str) {
    if !usable(rect) {
        return;
    }
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(rect));
    let centre = rect.center();
    let (sun, behind) = light_marker(rect, view_dir);
    let amber = Color32::from_rgb(255, 200, 60);
    let dark = Color32::from_black_alpha(200);
    painter.circle_stroke(centre, light_circle_radius(rect), Stroke::new(1.0, Color32::from_white_alpha(50)));
    painter.line_segment([centre, sun], Stroke::new(3.5, dark));
    painter.line_segment([centre, sun], Stroke::new(1.5, amber));
    painter.circle_filled(centre, 2.5, amber);
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::FRAC_PI_4;
        let d = egui::vec2(a.cos(), a.sin());
        painter.line_segment([sun + d * 11.0, sun + d * 16.0], Stroke::new(2.0, amber));
    }
    painter.circle_filled(sun, 9.0, dark);
    if behind {
        painter.circle_stroke(sun, 7.0, Stroke::new(2.0, amber));
    } else {
        painter.circle_filled(sun, 7.5, amber);
    }
    let pos = rect.center_top() + egui::vec2(0.0, 10.0);
    let font = FontId::proportional(14.0);
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        painter.text(pos + egui::vec2(dx, dy), Align2::CENTER_TOP, note, font.clone(), dark);
    }
    painter.text(pos, Align2::CENTER_TOP, note, font, amber);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::camera::perspective_rh;
    use rvox_core::CameraState;

    fn rect() -> Rect {
        Rect::from_min_max(Pos2::new(100.0, 50.0), Pos2::new(300.0, 250.0))
    }

    #[test]
    fn light_marker_and_pointer_agree() {
        let r = rect(); // 200 x 200 around (200, 150)
        assert_eq!(light_circle_radius(r), 90.0);
        assert!((viewport_light_dir(r.center(), r) - Vec3::Z).length() < 1e-6);
        assert!((viewport_light_dir(Pos2::new(200.0, 60.0), r) - Vec3::Y).length() < 1e-6, "top of the circle");
        assert!((viewport_light_dir(Pos2::new(5000.0, 150.0), r) - Vec3::X).length() < 1e-6, "outside: from the side");
        let pos = Pos2::new(160.0, 120.0);
        let (marker, behind) = light_marker(r, viewport_light_dir(pos, r));
        assert!((marker - pos).length() < 1e-3 && !behind, "{marker:?}");
        assert_eq!(light_marker(r, Vec3::NEG_Z), (r.center(), true));
        for bad in [Rect::NOTHING, Rect::from_min_size(Pos2::ZERO, egui::vec2(f32::NAN, 1.0))] {
            assert!(light_circle_radius(bad) >= 1.0);
            assert!(viewport_light_dir(Pos2::ZERO, bad).is_finite());
        }
    }

    #[test]
    fn near_clip_both_inside_and_outside() {
        let a = Vec4::new(0.0, 0.0, 0.5, 1.0);
        let b = Vec4::new(1.0, 0.0, 0.5, 2.0);
        assert_eq!(clip_segment_near(a, b), Some((a, b)));
        let c = Vec4::new(0.0, 0.0, -0.5, 0.1);
        let d = Vec4::new(0.0, 0.0, -0.1, 0.2);
        assert_eq!(clip_segment_near(c, d), None);
        assert_eq!(clip_segment_near(Vec4::NAN, a), None);
    }

    #[test]
    fn near_clip_cuts_at_z_zero() {
        let a = Vec4::new(0.0, 0.0, 1.0, 2.0);
        let b = Vec4::new(2.0, 0.0, -1.0, 1.0);
        let (p, q) = clip_segment_near(a, b).unwrap();
        assert_eq!(p, a);
        assert!(q.z.abs() < 1e-6 && q.w > 0.0);
        assert!((q.x - 1.0).abs() < 1e-6);
        // reversed order gives the reversed result
        let (p2, q2) = clip_segment_near(b, a).unwrap();
        assert_eq!(q2, a);
        assert!(p2.z.abs() < 1e-6);
    }

    #[test]
    fn projection_y_down() {
        let r = rect();
        assert_eq!(clip_to_screen(Vec4::new(0.0, 0.0, 0.5, 1.0), r), r.center());
        assert_eq!(clip_to_screen(Vec4::new(-1.0, 1.0, 0.5, 1.0), r), r.left_top());
        assert_eq!(clip_to_screen(Vec4::new(1.0, -1.0, 0.5, 1.0), r), r.right_bottom());
        assert_eq!(clip_to_screen(Vec4::new(2.0, 2.0, 0.5, 2.0), r), r.left_top() + egui::vec2(200.0, 0.0));
    }

    #[test]
    fn box_in_front_has_twelve_edges_inside_rect() {
        let cam = CameraState { projection: rvox_core::Projection::Perspective, ..Default::default() };
        let vp = cam.view_proj(1.0);
        let edges = box_edges_screen(vp, rect(), Vec3::splat(-0.5), Vec3::splat(0.5));
        assert_eq!(edges.len(), 12);
        for [a, b] in edges {
            assert!(rect().expand(60.0).contains(a) && rect().expand(60.0).contains(b), "{a:?} {b:?}");
        }
        let o = CameraState { projection: rvox_core::Projection::Orthographic, ..Default::default() };
        assert_eq!(box_edges_screen(o.view_proj(1.0), rect(), Vec3::splat(-0.5), Vec3::splat(0.5)).len(), 12);
    }

    #[test]
    fn box_behind_camera_vanishes_and_straddling_does_not_smear() {
        let vp = perspective_rh(0.8, 1.0, 0.01, 100.0);
        // Camera at origin looking -Z; box at z = +5 is behind.
        let behind = box_edges_screen(vp, rect(), Vec3::new(-1.0, -1.0, 4.0), Vec3::new(1.0, 1.0, 6.0));
        assert!(behind.is_empty(), "{behind:?}");
        // Camera inside the box: edges that cross the near plane are shortened, points stay finite.
        let edges = box_edges_screen(vp, rect(), Vec3::new(-1.0, -1.0, -3.0), Vec3::new(1.0, 1.0, 1.0));
        assert!(!edges.is_empty());
        for [a, b] in &edges {
            assert!(a.x.is_finite() && a.y.is_finite() && b.x.is_finite() && b.y.is_finite());
            // A clipped edge ends on the near plane, so it cannot reach far outside the rect
            // the way an un-clipped divide of w ~ 0 would.
            assert!(a.x.abs() < 1e6 && b.x.abs() < 1e6);
        }
    }

    #[test]
    fn project_point_behind_is_none() {
        let cam = CameraState::default();
        let vp = cam.view_proj(1.0);
        assert!(project_point(vp, Vec3::ZERO, rect()).is_some());
        let behind = cam.eye() + (cam.eye() - cam.target);
        assert!(project_point(vp, behind, rect()).is_none());
    }

    #[test]
    fn nice_numbers() {
        assert_eq!(nice_length(1.0), Some(1.0));
        assert_eq!(nice_length(1.9), Some(1.0));
        assert_eq!(nice_length(2.0), Some(2.0));
        assert_eq!(nice_length(4.99), Some(2.0));
        assert_eq!(nice_length(5.0), Some(5.0));
        assert_eq!(nice_length(99.0), Some(50.0));
        assert_eq!(nice_length(100.0), Some(100.0));
        assert_eq!(nice_length(0.3), Some(0.2));
        assert_eq!(nice_length(0.0), None);
        assert_eq!(nice_length(f64::NAN), None);
        assert_eq!(nice_length(-3.0), None);
    }

    #[test]
    fn labels() {
        assert_eq!(scale_bar_label(0.5), "500 nm");
        assert_eq!(scale_bar_label(0.2), "200 nm");
        assert_eq!(scale_bar_label(1.0), "1 µm");
        assert_eq!(scale_bar_label(500.0), "500 µm");
        assert_eq!(scale_bar_label(1000.0), "1 mm");
        assert_eq!(scale_bar_label(2000.0), "2 mm");
        assert_eq!(scale_bar_label(0.001), "1 nm");
    }

    #[test]
    fn scale_bar_fits_a_fifth() {
        let (um, px, label) = scale_bar_spec(1000.0, 10.0).unwrap();
        assert_eq!(um, 2000.0);
        assert!((px - 200.0).abs() < 1e-3);
        assert_eq!(label, "2 mm");
        for upp in [0.01, 0.37, 1.0, 5.5, 123.0] {
            let (_, px, _) = scale_bar_spec(800.0, upp).unwrap();
            assert!(px <= 160.0 + 1e-3 && px > 160.0 / 2.5 - 1e-3, "{px}");
        }
        assert!(scale_bar_spec(800.0, 0.0).is_none());
        assert!(scale_bar_spec(0.0, 1.0).is_none());
        assert!(scale_bar_spec(800.0, f64::INFINITY).is_none());
    }

    #[test]
    fn gizmo_depth_order_and_directions() {
        let c = Pos2::new(50.0, 50.0);
        let g = gizmo_axes(Quat::IDENTITY, c, 20.0);
        // Z points at the viewer: drawn last (nearest).
        assert_eq!(g[2].label, "Z");
        let x = g.iter().find(|a| a.label == "X").unwrap();
        let y = g.iter().find(|a| a.label == "Y").unwrap();
        assert!((x.end - Pos2::new(70.0, 50.0)).length() < 1e-4);
        assert!((y.end - Pos2::new(50.0, 30.0)).length() < 1e-4, "y is up on screen (smaller y)");
        // Looking from the back: Z points away.
        let g = gizmo_axes(Quat::from_rotation_y(std::f32::consts::PI), c, 20.0);
        assert_eq!(g[0].label, "Z");
        assert!(g.windows(2).all(|w| w[0].depth <= w[1].depth));
        let _ = gizmo_axes(Quat::NAN, c, 20.0);
    }
}
