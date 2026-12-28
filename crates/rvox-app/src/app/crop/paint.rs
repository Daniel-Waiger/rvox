//! The crop regions in the 3-D view: wireframes, handles, the outline that is being drawn.

use crate::crophandles::{Drag, Handle, View, handles, ring_on_screen};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, vec2};
use glam::{Mat4, Vec2};
use rvox_core::glam::DVec3;
use rvox_core::{CropRegion, CropShape};
use rvox_ui_panels::overlay::{clip_segment_near, clip_to_screen};

/// The selected region. The clip box is amber.
pub const REGION: Color32 = Color32::from_rgb(70, 215, 235);
/// The colours of the axes X, Y and Z, as in the corner of the view.
const AXIS: [Color32; 3] = [Color32::from_rgb(235, 85, 85), Color32::from_rgb(90, 205, 90), Color32::from_rgb(95, 145, 250)];
const DARK: Color32 = Color32::from_black_alpha(150);
/// Straight parts of a circle.
const ROUND: usize = 64;

/// The lines of a region, as pairs of points in the volume.
fn lines(region: &CropRegion) -> Vec<[DVec3; 2]> {
    let solid = region.solid();
    let half = region.half();
    let ring = |z: f64| -> Vec<DVec3> {
        let flat: Vec<[f64; 2]> = match &region.shape {
            CropShape::Box => vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]],
            CropShape::Cylinder => (0..ROUND).map(|i| (i as f64 / ROUND as f64 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| [c, s]).collect(),
            CropShape::Freeform(o) => o.points.clone(),
        };
        // The lines of sight of a freeform region spread from the eye.
        let eye = if let CropShape::Freeform(o) = &region.shape { o.eye } else { None };
        let (ex, ey, w) = eye.map_or((0.0, 0.0, 1.0), |e| (e[0], e[1], (z - e[2]) / -e[2]));
        flat.iter().map(|p| solid.to_volume(DVec3::new(ex + (p[0] * half.x - ex) * w, ey + (p[1] * half.y - ey) * w, z))).collect()
    };
    let (near, far) = (ring(-half.z), ring(half.z));
    let n = near.len();
    let mut out: Vec<[DVec3; 2]> = [&near, &far].into_iter().flat_map(|r| (0..n).map(|i| [r[i], r[(i + 1) % n]])).collect();
    // A few lines from end to end.
    let every = n.div_ceil(12).max(if region.shape == CropShape::Cylinder { ROUND / 4 } else { 1 });
    out.extend((0..n).step_by(every).map(|i| [near[i], far[i]]));
    out
}

fn wireframe(painter: &Painter, rect: Rect, vpm: Mat4, view: &View, region: &CropRegion, width: f32, color: Color32) {
    let solid = region.solid();
    let small = region.half().min_element() * 1e-3;
    let segments: Vec<([Pos2; 2], bool)> = lines(region)
        .into_iter()
        .filter_map(|l| {
            // A line on the far side has the region between it and the viewer.
            let middle = (l[0] + l[1]) * 0.5;
            let behind = solid.contains(middle + view.towards_viewer(middle) * small);
            let [a, b] = l.map(|p| vpm * view.world(p).extend(1.0));
            clip_segment_near(a, b).map(|(a, b)| ([clip_to_screen(a, rect), clip_to_screen(b, rect)], behind))
        })
        .collect();
    for (s, _) in segments.iter().filter(|(_, behind)| *behind) {
        painter.line_segment(*s, Stroke::new(1.0, color.gamma_multiply(0.5)));
    }
    for (w, c) in [(width + 2.0, DARK), (width, color)] {
        for (s, _) in segments.iter().filter(|(_, behind)| !behind) {
            painter.line_segment(*s, Stroke::new(w, c));
        }
    }
}

/// Draw a region that is not selected: thin, with its name.
pub fn other(painter: &Painter, rect: Rect, vpm: Mat4, view: &View, region: &CropRegion) {
    let color = REGION.gamma_multiply(0.55);
    wireframe(painter, rect, vpm, view, region, 1.0, color);
    if let Some(p) = view.screen(region.centre()) {
        label(painter, rect.min + vec2(p.x, p.y), &region.name, color);
    }
}

fn label(painter: &Painter, at: Pos2, text: &str, color: Color32) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(13.0), color);
    let r = Rect::from_center_size(at, galley.size());
    painter.rect_filled(r.expand2(vec2(5.0, 2.0)), 3.0, Color32::from_black_alpha(150));
    painter.galley(r.min, galley, color);
}

/// Draw the selected region with its handles. `hot`: the handle under the pointer or in the hand.
/// Returns where the handles are, for tours.
pub fn selected(painter: &Painter, rect: Rect, vpm: Mat4, view: &View, region: &CropRegion, hot: Option<Handle>, drag: Option<&Drag>) -> Vec<(Handle, Rect)> {
    let dragging = drag.is_some();
    wireframe(painter, rect, vpm, view, region, 1.6, REGION);
    let to_pos = |p: Vec2| rect.min + vec2(p.x, p.y);
    for (axis, colour) in AXIS.into_iter().enumerate() {
        let is_hot = hot == Some(Handle::Turn(axis));
        // While one ring is turned the two others are not in the way.
        if dragging && !is_hot {
            continue;
        }
        let ring = ring_on_screen(region, view, axis);
        for back in [true, false] {
            for w in ring.windows(2).filter(|w| w[0].1 != back) {
                let line = [to_pos(w[0].0), to_pos(w[1].0)];
                let (width, color) = match (is_hot, back) {
                    (true, _) => (3.5, colour),
                    (false, false) => (2.0, colour),
                    (false, true) => (1.0, colour.gamma_multiply(0.45)),
                };
                painter.line_segment(line, Stroke::new(width, color));
            }
        }
    }
    let mut out = Vec::new();
    for (h, p) in handles(region, view) {
        let is_hot = hot == Some(h);
        let p = to_pos(drag.filter(|_| is_hot).and_then(|d| d.taken_on_screen(region, view)).unwrap_or(p));
        out.push((h, Rect::from_center_size(p, vec2(16.0, 16.0))));
        if dragging && !is_hot {
            continue;
        }
        let grow = if is_hot { 2.0 } else { 0.0 };
        let edge = Stroke::new(1.5, Color32::from_black_alpha(220));
        match h {
            Handle::Move => {
                let r = 8.0 + grow;
                painter.circle(p, r, if is_hot { Color32::WHITE } else { REGION }, edge);
                for d in [vec2(1.0, 0.0), vec2(0.0, 1.0)] {
                    painter.line_segment([p - d * (r - 3.0), p + d * (r - 3.0)], Stroke::new(1.8, Color32::from_gray(20)));
                }
            }
            Handle::Side { .. } => {
                let r = Rect::from_center_size(p, vec2(1.0, 1.0) * (10.0 + 2.0 * grow));
                painter.rect(r, 2.0, if is_hot { Color32::WHITE } else { REGION }, edge, egui::StrokeKind::Outside);
            }
            Handle::Turn(axis) => {
                painter.circle(p, 7.0 + grow, if is_hot { Color32::WHITE } else { AXIS[axis] }, edge);
            }
        }
    }
    out
}

/// A line of text at the top of the view, below the place of the messages of other tools.
pub fn note(painter: &Painter, rect: Rect, text: &str) {
    let galley = painter.layout(text.to_string(), FontId::proportional(14.0), Color32::WHITE, (rect.width() - 24.0).max(60.0));
    let r = Align2::CENTER_TOP.anchor_size(rect.center_top() + vec2(0.0, 36.0), galley.size());
    painter.rect_filled(r.expand2(vec2(8.0, 4.0)), 4.0, Color32::from_black_alpha(180));
    painter.galley(r.min, galley, Color32::WHITE);
}

/// The outline while it is drawn, closed by a faint line.
pub fn outline(painter: &Painter, rect: Rect, points: &[Vec2]) {
    let pts: Vec<Pos2> = points.iter().map(|p| rect.min + vec2(p.x, p.y)).collect();
    if let (Some(a), Some(b)) = (pts.first(), pts.last()) {
        painter.line_segment([*a, *b], Stroke::new(1.0, REGION.gamma_multiply(0.6)));
    }
    painter.add(Shape::line(pts.clone(), Stroke::new(4.0, DARK)));
    painter.add(Shape::line(pts, Stroke::new(2.0, REGION)));
}
