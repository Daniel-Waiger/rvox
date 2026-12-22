//! `rvox annotate`: numbered callouts, arrows and notes on a screenshot.
//!
//! The spec is a JSON file; targets are named by id (looked up in the shot's `.json` sidecar) or by
//! an explicit rectangle in picture pixels. Badge positions are chosen automatically: a badge never
//! covers the control it points at, another callout's control, another badge or a leader line.

use super::raster::{Canvas, paint_onto};
use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use rvox_core::Frame;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Item {
    /// A numbered badge with a leader line to a control.
    Callout {
        /// Id from the sidecar (`render.mode`), or `text:Label` for a visible text.
        target: Option<String>,
        /// Explicit rectangle `[x, y, w, h]` in picture pixels.
        rect: Option<[f32; 4]>,
        /// Badge number; default: 1, 2, 3 ... in order.
        number: Option<u32>,
        /// Preferred side of the control for the badge.
        side: Option<Side>,
        /// Draw an outline box around the control (default true).
        #[serde(rename = "box")]
        outline: Option<bool>,
        /// Draw this text next to the badge (usually the manual carries the text; default none).
        label: Option<String>,
    },
    /// A plain arrow from a point to a point or a control.
    Arrow { from: [f32; 2], to: Option<[f32; 2]>, target: Option<String> },
    /// A text note in a dark box, top-left corner at `at`.
    Note { at: [f32; 2], text: String },
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Spec {
    /// Sidecar file; default: the input picture's name with `.json`.
    pub sidecar: Option<PathBuf>,
    #[serde(default)]
    pub items: Vec<Item>,
    /// Accent colour `[r, g, b]` (default amber).
    pub accent: Option<[u8; 3]>,
}

/// Targets found in a sidecar file.
#[derive(Clone, Debug, Default)]
pub struct Sidecar {
    pub size: (f32, f32),
    pub targets: Vec<(String, Rect)>,
}

impl Sidecar {
    pub fn parse(json: &str) -> Result<Sidecar, String> {
        let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("bad sidecar JSON: {e}"))?;
        let rect = |e: &serde_json::Value| {
            let g = |k: &str| e.get(k).and_then(|x| x.as_f64()).map(|x| x as f32);
            Some(Rect::from_min_size(pos2(g("x")?, g("y")?), vec2(g("w")?, g("h")?)))
        };
        let mut targets = Vec::new();
        for (key, prefix) in [("targets", ""), ("texts", "text:")] {
            for e in v.get(key).and_then(|a| a.as_array()).into_iter().flatten() {
                let name_key = if key == "targets" { "id" } else { "text" };
                if let (Some(n), Some(r)) = (e.get(name_key).and_then(|s| s.as_str()), rect(e)) {
                    targets.push((format!("{prefix}{n}"), r));
                }
            }
        }
        let size = (v.get("width").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32, v.get("height").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32);
        Ok(Sidecar { size, targets })
    }

    pub fn find(&self, id: &str) -> Result<Rect, String> {
        // `text[2]:Label`: the second match, as in tour scripts.
        if let Some(rest) = id.strip_prefix("text[")
            && let Some((n, label)) = rest.split_once("]:")
            && let Ok(n) = n.parse::<usize>()
        {
            let key = format!("text:{label}");
            return self.targets.iter().filter(|(name, _)| *name == key).nth(n.saturating_sub(1)).map(|(_, r)| *r).ok_or_else(|| format!("match {n} of the text {label:?} is not in the sidecar file"));
        }
        self.targets.iter().find(|(n, _)| n == id).map(|(_, r)| *r).ok_or_else(|| {
            let near: Vec<&str> = self.targets.iter().map(|(n, _)| n.as_str()).filter(|n| n.contains(id) || id.contains(n)).take(5).collect();
            if near.is_empty() { format!("target {id:?} is not in the sidecar file") } else { format!("target {id:?} is not in the sidecar file (similar: {})", near.join(", ")) }
        })
    }
}

// ------------------------------------------------------------------ geometry

fn nearest_on_rect(r: Rect, p: Pos2) -> Pos2 {
    pos2(p.x.clamp(r.min.x, r.max.x), p.y.clamp(r.min.y, r.max.y))
}

fn dist_point_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_sq();
    if l2 < 1e-9 {
        return (p - a).length();
    }
    let t = (((p - a).dot(ab)) / l2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

fn segments_cross(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let o = |p: Pos2, q: Pos2, r: Pos2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (o1, o2, o3, o4) = (o(a, b, c), o(a, b, d), o(c, d, a), o(c, d, b));
    (o1 > 0.0) != (o2 > 0.0) && (o3 > 0.0) != (o4 > 0.0)
}

fn segment_hits_rect(a: Pos2, b: Pos2, r: Rect) -> bool {
    if r.contains(a) || r.contains(b) {
        return true;
    }
    let (tl, tr, br, bl) = (r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom());
    segments_cross(a, b, tl, tr) || segments_cross(a, b, tr, br) || segments_cross(a, b, br, bl) || segments_cross(a, b, bl, tl)
}

fn circle_hits_rect(c: Pos2, r: f32, rect: Rect) -> bool {
    (nearest_on_rect(rect, c) - c).length() < r
}

/// One callout to place.
#[derive(Clone, Copy, Debug)]
pub struct CalloutReq {
    pub rect: Rect,
    pub side: Option<Side>,
}

/// Where a callout went.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub badge: Pos2,
    /// Where the leader line meets the control's outline.
    pub anchor: Pos2,
    pub side: Side,
    /// Large control: the badge sits inside its outline at a corner, without a leader line.
    pub inside: bool,
}

/// Gap between a control's outline box and its leader line end.
const BOX_PAD: f32 = 3.0;

/// Choose a badge position for every callout. `others` are further controls of the picture
/// (from the sidecar) that should stay uncovered when possible. `r` is the badge radius.
pub fn place_callouts(image: (f32, f32), reqs: &[CalloutReq], others: &[Rect], r: f32) -> Vec<Placed> {
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(image.0, image.1));
    let boxes: Vec<Rect> = reqs.iter().map(|q| q.rect.expand(BOX_PAD)).collect();
    let mut placed: Vec<Placed> = Vec::new();
    for (i, q) in reqs.iter().enumerate() {
        let room = |s: Side| match s {
            Side::Left => q.rect.min.x - bounds.min.x,
            Side::Right => bounds.max.x - q.rect.max.x,
            Side::Top => q.rect.min.y - bounds.min.y,
            Side::Bottom => bounds.max.y - q.rect.max.y,
        };
        let mut sides: Vec<Side> = Side::ALL.to_vec();
        sides.sort_by(|a, b| room(*b).partial_cmp(&room(*a)).unwrap_or(std::cmp::Ordering::Equal));
        if let Some(p) = q.side {
            sides.retain(|s| *s != p);
            sides.insert(0, p);
        }
        if q.rect.width() > bounds.width() * 0.3 && q.rect.height() > bounds.height() * 0.3 {
            // A big control or region: the badge sits just inside one of its corners, the one that
            // covers the least of the other controls.
            let o = r + 8.0;
            let corners = [pos2(q.rect.min.x + o, q.rect.min.y + o), pos2(q.rect.max.x - o, q.rect.min.y + o), pos2(q.rect.max.x - o, q.rect.max.y - o), pos2(q.rect.min.x + o, q.rect.max.y - o)];
            let cost = |c: Pos2| {
                let bbox = Rect::from_center_size(c, vec2(2.0 * r, 2.0 * r));
                let taken = placed.iter().any(|p| (p.badge - c).length() < 2.0 * r + 6.0);
                let covered: f32 = others.iter().map(|o| bbox.intersect(*o)).map(|i| i.width().max(0.0) * i.height().max(0.0)).sum();
                covered + if taken { 1.0e6 } else { 0.0 }
            };
            let c = corners.into_iter().min_by(|a, b| cost(*a).partial_cmp(&cost(*b)).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(corners[0]);
            placed.push(Placed { badge: c, anchor: c, side: Side::Left, inside: true });
            continue;
        }
        let mut best: Option<(f32, Placed)> = None;
        for (rank, side) in sides.iter().enumerate() {
            let along = match side {
                Side::Left | Side::Right => q.rect.height(),
                _ => q.rect.width(),
            };
            let step = (r * 2.4).max(along * 0.25);
            for (di, d) in [r + 10.0, r + 30.0, r + 56.0, r + 86.0, r + 120.0].into_iter().enumerate() {
                for (si, slide) in [0.0, step, -step, 2.0 * step, -2.0 * step, 3.0 * step, -3.0 * step].into_iter().enumerate() {
                    let centre = match side {
                        Side::Left => pos2(q.rect.min.x - d, q.rect.center().y + slide),
                        Side::Right => pos2(q.rect.max.x + d, q.rect.center().y + slide),
                        Side::Top => pos2(q.rect.center().x + slide, q.rect.min.y - d),
                        Side::Bottom => pos2(q.rect.center().x + slide, q.rect.max.y + d),
                    };
                    let anchor = nearest_on_rect(boxes[i], centre);
                    let mut bad = 0.0f32;
                    // Inside the picture.
                    if centre.x - r - 2.0 < 0.0 || centre.y - r - 2.0 < 0.0 || centre.x + r + 2.0 > bounds.max.x || centre.y + r + 2.0 > bounds.max.y {
                        bad += 1.0;
                    }
                    // Never on a callout's control (own or other).
                    for b in &boxes {
                        if circle_hits_rect(centre, r + 2.0, *b) {
                            bad += 1.0;
                        }
                    }
                    // The leader line must not run over another callout's control.
                    for (j, b) in boxes.iter().enumerate() {
                        if j != i && segment_hits_rect(centre, anchor, *b) {
                            bad += 1.0;
                        }
                    }
                    // Nor touch earlier badges and leaders.
                    for p in &placed {
                        if (p.badge - centre).length() < 2.0 * r + 6.0 {
                            bad += 1.0;
                        }
                        if dist_point_segment(p.badge, centre, anchor) < r + 3.0 {
                            bad += 1.0;
                        }
                        if dist_point_segment(centre, p.badge, p.anchor) < r + 3.0 {
                            bad += 1.0;
                        }
                        if segments_cross(centre, anchor, p.badge, p.anchor) {
                            bad += 1.0;
                        }
                    }
                    // Softer: other controls and texts of the picture stay readable (by covered area).
                    let bbox = Rect::from_center_size(centre, vec2(2.0 * r, 2.0 * r));
                    let mut soft = 0.0;
                    for o in others {
                        if boxes.iter().any(|b| b.contains_rect(*o) || o.contains_rect(*b)) {
                            continue;
                        }
                        let i = bbox.intersect(*o);
                        let area = i.width().max(0.0) * i.height().max(0.0);
                        if area > 0.0 {
                            // Any overlap costs, a big one costs more.
                            soft += 0.3 + area / (bbox.width() * bbox.height());
                        }
                    }
                    let cost = bad * 10_000.0 + soft * 140.0 + rank as f32 * 60.0 + di as f32 * 8.0 + si as f32 * 3.0;
                    if best.as_ref().is_none_or(|(c, _)| cost < *c) {
                        best = Some((cost, Placed { badge: centre, anchor, side: *side, inside: false }));
                    }
                }
            }
        }
        if let Some((_, p)) = best {
            placed.push(p);
        }
    }
    placed
}

// ------------------------------------------------------------------ drawing

fn dark() -> Color32 {
    Color32::from_rgba_unmultiplied(12, 14, 20, 235)
}

fn arrow_head(p: &Painter, tip: Pos2, from: Pos2, size: f32, accent: Color32) {
    let dir = (tip - from).normalized();
    if !dir.x.is_finite() {
        return;
    }
    let n = vec2(-dir.y, dir.x);
    let pts = vec![tip, tip - dir * size + n * (size * 0.55), tip - dir * size - n * (size * 0.55)];
    p.add(Shape::convex_polygon(pts.clone(), Color32::TRANSPARENT, Stroke::new(5.0, dark())));
    p.add(Shape::convex_polygon(pts, accent, Stroke::new(1.0, accent)));
}

/// A line with a dark casing so that it reads on dark and bright pictures.
fn outlined_line(p: &Painter, a: Pos2, b: Pos2, accent: Color32, w: f32) {
    p.line_segment([a, b], Stroke::new(w + 3.5, dark()));
    p.line_segment([a, b], Stroke::new(w, accent));
}

fn draw_badge(p: &Painter, c: Pos2, r: f32, n: u32, accent: Color32) {
    p.circle_filled(c, r + 2.5, Color32::from_rgba_unmultiplied(255, 255, 255, 235));
    p.circle_filled(c, r, dark());
    p.circle_filled(c, r - 2.0, accent);
    p.text(c + vec2(0.0, 0.5), Align2::CENTER_CENTER, n.to_string(), FontId::proportional(r * 1.15), Color32::from_rgb(15, 15, 20));
}

fn draw_note(p: &Painter, at: Pos2, text: &str, accent: Color32) {
    let g = p.layout_no_wrap(text.to_string(), FontId::proportional(16.0), Color32::WHITE);
    let rect = Rect::from_min_size(at, g.size() + vec2(16.0, 10.0));
    p.rect_filled(rect, CornerRadius::same(6), dark());
    p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.5, accent), StrokeKind::Inside);
    p.galley(at + vec2(8.0, 5.0), g, Color32::WHITE);
}

/// Resolved items ready to draw.
struct Plan {
    callouts: Vec<(Rect, u32, Option<String>, bool)>,
    reqs: Vec<CalloutReq>,
    arrows: Vec<(Pos2, Pos2)>,
    notes: Vec<(Pos2, String)>,
}

fn plan(spec: &Spec, sidecar: &Sidecar) -> Result<Plan, String> {
    let mut pl = Plan { callouts: Vec::new(), reqs: Vec::new(), arrows: Vec::new(), notes: Vec::new() };
    let mut auto = 0;
    for (i, item) in spec.items.iter().enumerate() {
        let ctx = |e: String| format!("item {}: {e}", i + 1);
        match item {
            Item::Callout { target, rect, number, side, outline, label } => {
                let r = match (target, rect) {
                    (Some(t), _) => sidecar.find(t).map_err(ctx)?,
                    (None, Some(r)) => Rect::from_min_size(pos2(r[0], r[1]), vec2(r[2], r[3])),
                    (None, None) => return Err(ctx("a callout needs `target` or `rect`".into())),
                };
                auto += 1;
                pl.callouts.push((r, number.unwrap_or(auto), label.clone(), outline.unwrap_or(true)));
                pl.reqs.push(CalloutReq { rect: r, side: *side });
            }
            Item::Arrow { from, to, target } => {
                let end = match (to, target) {
                    (Some(t), _) => pos2(t[0], t[1]),
                    (None, Some(t)) => {
                        let r = sidecar.find(t).map_err(ctx)?;
                        nearest_on_rect(r.expand(BOX_PAD), pos2(from[0], from[1]))
                    }
                    (None, None) => return Err(ctx("an arrow needs `to` or `target`".into())),
                };
                pl.arrows.push((pos2(from[0], from[1]), end));
            }
            Item::Note { at, text } => pl.notes.push((pos2(at[0], at[1]), text.clone())),
        }
    }
    Ok(pl)
}

/// Draw the annotations of `spec` on `base`.
pub fn annotate(base: &Frame, spec: &Spec, sidecar: &Sidecar) -> Result<(Frame, Vec<String>), String> {
    let pl = plan(spec, sidecar)?;
    let scale = (base.width.max(base.height) as f32 / 1100.0).clamp(1.0, 2.5);
    let r = 13.0 * scale;
    let others: Vec<Rect> = sidecar.targets.iter().map(|(_, r)| *r).filter(|r| r.width() > 3.0 && r.height() > 3.0 && r.width() * r.height() < base.width as f32 * base.height as f32 * 0.08).collect();
    let placed = place_callouts((base.width as f32, base.height as f32), &pl.reqs, &others, r);
    let accent = spec.accent.map_or(Color32::from_rgb(255, 196, 40), |c| Color32::from_rgb(c[0], c[1], c[2]));
    let mut cv = Canvas::from_frame(base);
    paint_onto(&mut cv, 1.0, |p, _| {
        for ((rect, _, _, outline), _) in pl.callouts.iter().zip(&placed) {
            if *outline {
                let o = rect.expand(BOX_PAD);
                p.rect_stroke(o, CornerRadius::same(3), Stroke::new(2.0 * scale + 3.0, dark()), StrokeKind::Middle);
                p.rect_stroke(o, CornerRadius::same(3), Stroke::new(2.0 * scale, accent), StrokeKind::Middle);
            }
        }
        for (a, b) in &pl.arrows {
            outlined_line(p, *a, *b, accent, 2.5 * scale);
            arrow_head(p, *b, *a, 13.0 * scale, accent);
        }
        for ((_, _, _, _), pc) in pl.callouts.iter().zip(&placed) {
            if pc.inside {
                continue;
            }
            let dir = (pc.anchor - pc.badge).normalized();
            let start = pc.badge + dir * r;
            outlined_line(p, start, pc.anchor, accent, 2.0 * scale);
            arrow_head(p, pc.anchor, start, 10.0 * scale, accent);
        }
        for ((_, n, label, _), pc) in pl.callouts.iter().zip(&placed) {
            draw_badge(p, pc.badge, r, *n, accent);
            if let Some(l) = label {
                // Beside the badge, away from the control.
                let away = (pc.badge - pc.anchor).normalized();
                let at = pc.badge + vec2(if away.x >= 0.0 { r + 8.0 } else { -(r + 8.0) }, -10.0);
                let g = p.layout_no_wrap(l.clone(), FontId::proportional(15.0 * scale), Color32::WHITE);
                let pos = if away.x >= 0.0 { at } else { at - vec2(g.size().x + 14.0, 0.0) };
                let rect = Rect::from_min_size(pos, g.size() + vec2(12.0, 6.0));
                p.rect_filled(rect, CornerRadius::same(5), dark());
                p.galley(pos + vec2(6.0, 3.0), g, Color32::WHITE);
            }
        }
        for (at, text) in &pl.notes {
            draw_note(p, *at, text, accent);
        }
    });
    let legend = pl.callouts.iter().map(|(_, n, l, _)| format!("{n} - {}", l.clone().unwrap_or_default())).collect();
    Ok((cv.to_frame(), legend))
}

/// Read a picture file as a [`Frame`].
pub fn load_frame(path: &Path) -> Result<Frame, String> {
    let img = image::open(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?.to_rgba8();
    let (w, h) = img.dimensions();
    Frame::new(w, h, img.into_raw()).map_err(|e| e.to_string())
}

/// The command `rvox annotate <in> --spec <spec> --out <out>`.
pub fn run_annotate(input: &Path, spec_path: &Path, out: &Path) -> Result<(), String> {
    let base = load_frame(input)?;
    let text = std::fs::read_to_string(spec_path).map_err(|e| format!("cannot read {}: {e}", spec_path.display()))?;
    let spec: Spec = serde_json::from_str(&text).map_err(|e| format!("bad spec {}: {e}", spec_path.display()))?;
    let side_path = spec.sidecar.clone().map(|p| if p.is_relative() { spec_path.parent().map(|d| d.join(&p)).unwrap_or(p) } else { p }).unwrap_or_else(|| input.with_extension("json"));
    let sidecar = match std::fs::read_to_string(&side_path) {
        Ok(t) => Sidecar::parse(&t)?,
        Err(_) if spec.items.iter().all(|i| !matches!(i, Item::Callout { target: Some(_), .. } | Item::Arrow { target: Some(_), .. })) => Sidecar::default(),
        Err(e) => return Err(format!("the spec names targets by id, but the sidecar {} cannot be read: {e}", side_path.display())),
    };
    let (frame, legend) = annotate(&base, &spec, &sidecar)?;
    rvox_export::save_frame(&frame, out, rvox_export::ImageFormat::from_path(out).unwrap_or(rvox_export::ImageFormat::Png)).map_err(|e| e.to_string())?;
    for l in legend {
        println!("{l}");
    }
    println!("saved {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    fn check_no_overlap(image: (f32, f32), reqs: &[CalloutReq], placed: &[Placed], rad: f32) {
        assert_eq!(reqs.len(), placed.len());
        for (i, (q, p)) in reqs.iter().zip(placed).enumerate() {
            assert!(p.badge.x - rad >= 0.0 && p.badge.y - rad >= 0.0 && p.badge.x + rad <= image.0 && p.badge.y + rad <= image.1, "badge {i} is inside the picture");
            for (j, q2) in reqs.iter().enumerate() {
                if p.inside && j == i {
                    continue;
                }
                assert!(!circle_hits_rect(p.badge, rad, q2.rect), "badge {i} covers control {j}");
            }
            for (j, p2) in placed.iter().enumerate().skip(i + 1) {
                assert!((p.badge - p2.badge).length() >= 2.0 * rad, "badges {i} and {j} overlap");
                assert!(!segments_cross(p.badge, p.anchor, p2.badge, p2.anchor), "leaders {i} and {j} cross");
            }
            for (j, q2) in reqs.iter().enumerate() {
                if j != i {
                    assert!(!segment_hits_rect(p.badge, p.anchor, q2.rect), "leader {i} runs over control {j}");
                }
            }
            let _ = q;
        }
    }

    #[test]
    fn a_single_badge_sits_outside_its_control() {
        let reqs = [CalloutReq { rect: r(300.0, 200.0, 120.0, 30.0), side: None }];
        let p = place_callouts((800.0, 600.0), &reqs, &[], 13.0);
        check_no_overlap((800.0, 600.0), &reqs, &p, 13.0);
        assert!(!reqs[0].rect.contains(p[0].badge));
    }

    #[test]
    fn the_preferred_side_is_used_when_there_is_room() {
        for side in Side::ALL {
            let reqs = [CalloutReq { rect: r(300.0, 250.0, 100.0, 40.0), side: Some(side) }];
            let p = place_callouts((800.0, 600.0), &reqs, &[], 13.0);
            assert_eq!(p[0].side, side);
            let b = p[0].badge;
            match side {
                Side::Left => assert!(b.x < 300.0),
                Side::Right => assert!(b.x > 400.0),
                Side::Top => assert!(b.y < 250.0),
                Side::Bottom => assert!(b.y > 290.0),
            }
        }
    }

    #[test]
    fn a_control_at_the_picture_edge_gets_its_badge_on_the_free_side() {
        let reqs = [CalloutReq { rect: r(0.0, 100.0, 200.0, 30.0), side: Some(Side::Left) }];
        let p = place_callouts((800.0, 600.0), &reqs, &[], 13.0);
        check_no_overlap((800.0, 600.0), &reqs, &p, 13.0);
        assert_ne!(p[0].side, Side::Left, "there is no room on the left");
    }

    #[test]
    fn neighbouring_controls_do_not_get_overlapping_badges() {
        let reqs: Vec<CalloutReq> = (0..6).map(|i| CalloutReq { rect: r(100.0 + i as f32 * 60.0, 200.0, 50.0, 24.0), side: Some(Side::Top) }).collect();
        let p = place_callouts((800.0, 600.0), &reqs, &[], 13.0);
        check_no_overlap((800.0, 600.0), &reqs, &p, 13.0);
        // stacked list of controls
        let reqs: Vec<CalloutReq> = (0..8).map(|i| CalloutReq { rect: r(50.0, 40.0 + i as f32 * 28.0, 200.0, 22.0), side: Some(Side::Left) }).collect();
        let p = place_callouts((800.0, 600.0), &reqs, &[], 13.0);
        check_no_overlap((800.0, 600.0), &reqs, &p, 13.0);
    }

    #[test]
    fn a_big_region_gets_its_badge_inside_at_the_corner() {
        let reqs = [CalloutReq { rect: r(10.0, 10.0, 500.0, 500.0), side: Some(Side::Bottom) }, CalloutReq { rect: r(540.0, 100.0, 200.0, 30.0), side: None }];
        let p = place_callouts((800.0, 600.0), &reqs, &[], 13.0);
        assert!(p[0].inside && reqs[0].rect.contains(p[0].badge));
        assert!(!p[1].inside);
        check_no_overlap((800.0, 600.0), &reqs, &p, 13.0);
    }

    #[test]
    fn badges_prefer_spots_that_do_not_cover_other_texts() {
        let reqs = [CalloutReq { rect: r(300.0, 200.0, 100.0, 30.0), side: Some(Side::Top) }];
        let text = r(300.0, 150.0, 100.0, 20.0); // a line of text right above the control
        let p = place_callouts((800.0, 600.0), &reqs, &[text], 13.0);
        let bbox = Rect::from_center_size(p[0].badge, vec2(26.0, 26.0));
        assert!(!bbox.intersects(text), "the badge is not on the text: {:?}", p[0].badge);
    }

    #[test]
    fn other_controls_are_avoided_when_a_clean_spot_exists() {
        let reqs = [CalloutReq { rect: r(300.0, 200.0, 100.0, 30.0), side: Some(Side::Left) }];
        let other = r(200.0, 195.0, 60.0, 40.0); // sits where the badge would go
        let p = place_callouts((800.0, 600.0), &reqs, &[other], 13.0);
        assert!(!circle_hits_rect(p[0].badge, 13.0, other));
    }

    #[test]
    fn sidecar_lookup_by_id_and_text() {
        let json = r#"{"width":100,"height":50,"targets":[{"id":"render.mode","x":10,"y":20,"w":30,"h":8,"clipped":false}],"texts":[{"text":"Line","x":1,"y":2,"w":3,"h":4,"clipped":false}]}"#;
        let s = Sidecar::parse(json).unwrap();
        assert_eq!(s.find("render.mode").unwrap(), r(10.0, 20.0, 30.0, 8.0));
        assert_eq!(s.find("text:Line").unwrap(), r(1.0, 2.0, 3.0, 4.0));
        assert_eq!(s.find("text[1]:Line").unwrap(), r(1.0, 2.0, 3.0, 4.0));
        assert!(s.find("text[2]:Line").is_err());
        let e = s.find("render").unwrap_err();
        assert!(e.contains("similar: render.mode"), "{e}");
    }

    #[test]
    fn annotate_draws_outside_the_control_and_keeps_the_inside() {
        let base = Frame::filled(300, 200, [40, 40, 40, 255]);
        let spec = Spec { sidecar: None, accent: None, items: vec![Item::Callout { target: None, rect: Some([120.0, 90.0, 80.0, 24.0]), number: None, side: Some(Side::Left), outline: Some(true), label: None }] };
        let (out, legend) = annotate(&base, &spec, &Sidecar::default()).unwrap();
        assert_eq!(legend, vec!["1 - ".to_string()]);
        // Inside of the control is untouched (the outline box sits outside it).
        assert_eq!(out.pixel(160, 102), [40, 40, 40, 255]);
        assert_eq!(out.pixel(125, 95), [40, 40, 40, 255]);
        // Something was drawn: amber pixels exist.
        let amber = out.rgba.as_chunks::<4>().0.iter().filter(|c| c[0] > 230 && c[1] > 170 && c[2] < 90).count();
        assert!(amber > 100, "{amber}");
        // Far corners untouched.
        assert_eq!(out.pixel(299, 199), [40, 40, 40, 255]);
    }

    #[test]
    fn annotate_is_readable_on_bright_pictures() {
        let base = Frame::filled(300, 200, [245, 245, 245, 255]);
        let spec = Spec { sidecar: None, accent: None, items: vec![Item::Callout { target: None, rect: Some([120.0, 90.0, 80.0, 24.0]), number: None, side: None, outline: None, label: None }] };
        let (out, _) = annotate(&base, &spec, &Sidecar::default()).unwrap();
        let dark = out.rgba.as_chunks::<4>().0.iter().filter(|c| c[0] < 60 && c[1] < 60).count();
        assert!(dark > 150, "dark casing is drawn on bright pictures ({dark})");
    }

    #[test]
    fn errors_name_the_item() {
        let spec: Spec = serde_json::from_str(r#"{"items":[{"type":"callout","target":"nope"}]}"#).unwrap();
        let e = annotate(&Frame::filled(10, 10, [0, 0, 0, 255]), &spec, &Sidecar::default()).err().unwrap();
        assert!(e.starts_with("item 1:"), "{e}");
        let spec: Spec = serde_json::from_str(r#"{"items":[{"type":"callout"}]}"#).unwrap();
        assert!(annotate(&Frame::filled(10, 10, [0, 0, 0, 255]), &spec, &Sidecar::default()).err().unwrap().contains("needs"));
    }

    #[test]
    fn spec_parses_all_item_kinds() {
        let s: Spec = serde_json::from_str(
            r#"{"accent":[1,2,3],"items":[
            {"type":"callout","target":"a.b","number":3,"side":"right","box":false,"label":"x"},
            {"type":"arrow","from":[1,2],"to":[3,4]},
            {"type":"note","at":[5,6],"text":"hi"}]}"#,
        )
        .unwrap();
        assert_eq!(s.items.len(), 3);
        assert_eq!(s.accent, Some([1, 2, 3]));
    }
}
