//! What a tour draws on top of the application: fake cursor, click ripples, captions, title cards
//! and highlight outlines. Drawn with egui on the topmost layer, so every screenshot contains it.

use egui::{Color32, CornerRadius, FontId, Id, LayerId, Order, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

pub fn painter(ctx: &egui::Context) -> Painter {
    ctx.layer_painter(LayerId::new(Order::Debug, Id::unique("rvox_tour_overlay")))
}

/// Outline of the arrow, tip at the origin, in points.
pub fn cursor_outline() -> [Pos2; 7] {
    [pos2(0.0, 0.0), pos2(0.0, 17.0), pos2(4.2, 13.2), pos2(7.2, 20.0), pos2(10.0, 18.8), pos2(7.1, 12.3), pos2(12.6, 12.3)]
}

/// The fake mouse cursor: a white arrow with a dark outline and a soft shadow. While a button is
/// held a ring is drawn around the tip and the arrow turns amber.
pub fn paint_cursor(p: &Painter, tip: Pos2, held: bool) {
    let pts: Vec<Pos2> = cursor_outline().iter().map(|q| tip + q.to_vec2()).collect();
    let shadow: Vec<Pos2> = pts.iter().map(|q| *q + vec2(1.6, 2.2)).collect();
    p.add(Shape::convex_polygon(shadow, Color32::from_black_alpha(70), Stroke::NONE));
    if held {
        p.circle_filled(tip, 15.0, Color32::from_rgba_unmultiplied(255, 190, 60, 50));
        p.circle_stroke(tip, 15.0, Stroke::new(2.0, Color32::from_rgb(255, 190, 60)));
    }
    let fill = if held { Color32::from_rgb(255, 214, 120) } else { Color32::WHITE };
    // The arrow is concave, so it is drawn as two convex parts: the head and the tail.
    let head = vec![pts[0], pts[1], pts[2], pts[5], pts[6]];
    let tail = vec![pts[2], pts[3], pts[4], pts[5]];
    let outline = Stroke::new(1.6, Color32::BLACK);
    p.add(Shape::closed_line(pts.to_vec(), outline));
    p.add(Shape::convex_polygon(head, fill, Stroke::NONE));
    p.add(Shape::convex_polygon(tail, fill, Stroke::NONE));
    p.add(Shape::closed_line(pts.to_vec(), Stroke::new(1.3, Color32::from_black_alpha(230))));
}

/// Expanding ring after a click. `age` in seconds; `None` when it is over.
pub fn ripple_radius_alpha(age: f32) -> Option<(f32, f32)> {
    const LIFE: f32 = 0.45;
    if !(0.0..LIFE).contains(&age) {
        return None;
    }
    let k = age / LIFE;
    Some((6.0 + 26.0 * k, (1.0 - k).powf(1.5)))
}

pub fn paint_ripple(p: &Painter, at: Pos2, age: f32, button: egui::PointerButton) {
    if let Some((r, a)) = ripple_radius_alpha(age) {
        let c = match button {
            egui::PointerButton::Primary => (80, 170, 255),
            egui::PointerButton::Secondary => (255, 140, 90),
            _ => (150, 230, 120),
        };
        p.circle_stroke(at, r, Stroke::new(3.0, Color32::from_rgba_unmultiplied(c.0, c.1, c.2, (a * 230.0) as u8)));
        p.circle_filled(at, r * 0.8, Color32::from_rgba_unmultiplied(c.0, c.1, c.2, (a * 50.0) as u8));
    }
}

/// Caption bar: at most two lines, white on a dark rounded box, centred near the bottom.
pub fn paint_caption(p: &Painter, screen: Rect, text: &str, top: bool, scale: f32) {
    if text.trim().is_empty() {
        return;
    }
    let size = (screen.height() * 0.032).clamp(16.0, 34.0) * scale;
    let max_w = screen.width() * 0.8;
    let mut job = egui::text::LayoutJob::simple(text.to_string(), FontId::proportional(size), Color32::WHITE, max_w);
    job.wrap = egui::text::TextWrapping { max_width: max_w, max_rows: 2, break_anywhere: false, overflow_character: Some('\u{2026}') };
    job.halign = egui::Align::Center;
    let galley = p.layout_job(job);
    let pad = vec2(size * 0.7, size * 0.4);
    // With centred text the galley rectangle is centred on the anchor, so the box is too.
    let box_size = vec2(galley.rect.width(), galley.rect.height()) + pad * 2.0;
    let margin = (screen.height() * 0.05).max(28.0);
    let y = if top { screen.top() + margin * 1.5 } else { screen.bottom() - margin - box_size.y };
    let rect = Rect::from_min_size(pos2(screen.center().x - box_size.x / 2.0, y), box_size);
    p.rect_filled(rect, CornerRadius::same((size * 0.45) as u8), Color32::from_rgba_unmultiplied(8, 10, 16, 215));
    p.rect_stroke(rect, CornerRadius::same((size * 0.45) as u8), Stroke::new(1.0, Color32::from_white_alpha(40)), StrokeKind::Inside);
    p.galley(pos2(rect.center().x, rect.min.y + pad.y), galley, Color32::WHITE);
}

/// A title card over the whole window. `k` is the fade (0..1).
pub fn paint_title(p: &Painter, screen: Rect, text: &str, sub: &str, k: f32, scale: f32) {
    let a = |v: f32| (v * k.clamp(0.0, 1.0)) as u8;
    p.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(6, 8, 14, a(238.0)));
    let big = (screen.height() * 0.075).clamp(28.0, 84.0) * scale;
    let c = screen.center();
    let main = p.layout_job(title_job(text, big, Color32::from_rgba_unmultiplied(255, 255, 255, a(255.0)), screen.width() * 0.8));
    let h = main.size().y;
    let sub_g = (!sub.is_empty()).then(|| p.layout(sub.to_string(), FontId::proportional(big * 0.42), Color32::from_rgba_unmultiplied(170, 185, 210, a(255.0)), screen.width() * 0.7));
    let total = h + sub_g.as_ref().map_or(0.0, |g| g.size().y + big * 0.3);
    let top = c.y - total / 2.0;
    // With centred lines the anchor is the middle of the text.
    p.galley(pos2(c.x, top), main, Color32::WHITE);
    if let Some(g) = sub_g {
        p.galley(pos2(c.x - g.size().x / 2.0, top + h + big * 0.3), g, Color32::WHITE);
    }
}

/// The big line of a title card. A long title wraps, and each line is centred.
fn title_job(text: &str, size: f32, color: Color32, max_w: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), FontId::proportional(size), color, max_w);
    job.halign = egui::Align::Center;
    job
}

/// A pulsing outline around `r`. `age` in seconds, `dur` total length.
pub fn paint_highlight(p: &Painter, r: Rect, age: f32, dur: f32) {
    if age < 0.0 || age > dur {
        return;
    }
    let fade_in = (age / 0.2).min(1.0);
    let fade_out = ((dur - age) / 0.25).clamp(0.0, 1.0);
    let k = fade_in.min(fade_out);
    let pulse = (age * std::f32::consts::TAU * 1.6).sin() * 0.5 + 0.5;
    let grow = 3.0 + 4.0 * pulse;
    let outer = r.expand(grow);
    let amber = Color32::from_rgba_unmultiplied(255, 196, 40, (255.0 * k) as u8);
    p.rect_stroke(outer.expand(2.0), CornerRadius::same(6), Stroke::new(5.0, Color32::from_rgba_unmultiplied(0, 0, 0, (150.0 * k) as u8)), StrokeKind::Middle);
    p.rect_stroke(outer, CornerRadius::same(5), Stroke::new(3.0, amber), StrokeKind::Middle);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ripple_lives_for_a_short_time_and_fades() {
        assert!(ripple_radius_alpha(-0.1).is_none());
        let (r0, a0) = ripple_radius_alpha(0.0).unwrap();
        let (r1, a1) = ripple_radius_alpha(0.3).unwrap();
        assert!(r1 > r0 && a1 < a0);
        assert!(ripple_radius_alpha(0.46).is_none());
    }

    #[test]
    fn a_long_title_has_centred_lines() {
        let job = title_job("a long title", 80.0, Color32::WHITE, 100.0);
        assert_eq!(job.halign, egui::Align::Center);
        assert_eq!(job.wrap.max_width, 100.0);
    }

    #[test]
    fn cursor_tip_is_the_origin() {
        assert_eq!(cursor_outline()[0], pos2(0.0, 0.0));
        let max_y = cursor_outline().iter().map(|p| p.y).fold(0.0, f32::max);
        assert!(max_y < 24.0, "the arrow is small");
    }
}
