//! What all panels share in their look: the one warning colour with its sign, and the
//! **Advanced** fold.
//!
//! [`WARN`] is reserved: no section, group or step of the program uses it (a test of the palettes
//! in `rvox-app` proves it, also for colour-blind users), and it always comes with a sign and a
//! text. Use [`warn_line`] in a panel and [`paint_warn_line`] over a picture, not the colour alone.

use egui::{Align2, Color32, Context, FontId, Id, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};
use std::collections::BTreeSet;

/// The colour of warnings, the same in every palette.
pub const WARN: Color32 = Color32::from_rgb(0xf0, 0xb4, 0x29);
/// The colour of errors.
pub const ERROR: Color32 = Color32::from_rgb(0xff, 0x7b, 0x72);

/// The warning sign: a triangle with an exclamation mark. Painted, so that no font has to hold it.
pub fn paint_warn_sign(p: &Painter, rect: Rect, color: Color32) {
    let at = |x: f32, y: f32| pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height());
    let line = Stroke::new((rect.width() / 9.0).clamp(1.0, 2.5), color);
    p.add(egui::Shape::closed_line(vec![at(0.5, 0.06), at(0.97, 0.92), at(0.03, 0.92)], line));
    p.line_segment([at(0.5, 0.36), at(0.5, 0.62)], line);
    p.circle_filled(at(0.5, 0.77), rect.width() / 14.0, color);
}

/// The warning sign as a widget of `size` points.
pub fn warn_sign(ui: &mut Ui, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_warn_sign(ui.painter(), rect, WARN);
    resp
}

/// A warning in a panel: the sign and the text, which wraps.
pub fn warn_line(ui: &mut Ui, text: &str) -> Response {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        warn_sign(ui, 13.0);
        ui.add(egui::Label::new(egui::RichText::new(text).color(WARN)).wrap());
    })
    .response
}

/// A warning over a picture, on a dark ground: the sign and the text. `at` is the top left corner.
pub fn paint_warn_line(p: &Painter, at: Pos2, text: &str) {
    let galley = p.layout_no_wrap(text.to_string(), FontId::proportional(14.0), WARN);
    let size = vec2(galley.size().x + 20.0, galley.size().y);
    p.rect_filled(Rect::from_min_size(at, size).expand2(vec2(6.0, 3.0)), 4.0, Color32::from_black_alpha(170));
    paint_warn_sign(p, Rect::from_center_size(pos2(at.x + 7.0, at.y + size.y / 2.0), Vec2::splat(14.0)), WARN);
    p.galley(pos2(at.x + 20.0, at.y), galley, WARN);
}

// ------------------------------------------------------------------ Advanced folds

#[derive(Clone, Default)]
struct Folds {
    open: BTreeSet<String>,
    /// All folds open or closed, whatever the user chose (debug, pictures).
    force: Option<bool>,
}

fn folds_id() -> Id {
    Id::unique("rvox_advanced_folds")
}

fn with_folds<R>(ctx: &Context, f: impl FnOnce(&mut Folds) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Folds>(folds_id())))
}

/// The folds that are open. The program keeps this list in its settings.
pub fn open_folds(ctx: &Context) -> BTreeSet<String> {
    with_folds(ctx, |f| f.open.clone())
}

/// Open these folds and close all others (at the start of the program).
pub fn set_open_folds(ctx: &Context, open: impl IntoIterator<Item = String>) {
    with_folds(ctx, |f| f.open = open.into_iter().collect());
}

/// Show all folds open or closed without a change of the list. `None`: as the user chose.
pub fn force_folds(ctx: &Context, force: Option<bool>) {
    with_folds(ctx, |f| f.force = force);
}

/// The **Advanced** fold of a section: closed at first; the program remembers it. `key` names the
/// section. The place of its header is recorded as `advanced.<key>`.
pub fn advanced<R>(ui: &mut Ui, key: &str, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    fold(ui, &format!("advanced.{key}"), "Advanced", "layout.advanced", add)
}

/// A fold with a name of its own, closed at first; the program remembers it. The place of its
/// header is recorded under `key`; `topic` is its help topic.
pub fn fold<R>(ui: &mut Ui, key: &str, title: &str, topic: &str, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let ctx = ui.ctx().clone();
    let open = with_folds(&ctx, |f| f.force.unwrap_or_else(|| f.open.contains(key)));
    ui.add_space(4.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
    let line = Stroke::new(1.0, Color32::from_white_alpha(36));
    ui.painter().line_segment([rect.left_top(), rect.right_top()], line);
    let color = if resp.hovered() { Color32::WHITE } else { Color32::from_gray(205) };
    let c = pos2(rect.left() + 6.0, rect.center().y + 1.0);
    let s = 4.0;
    let tri = if open {
        vec![pos2(c.x - s, c.y - s * 0.6), pos2(c.x + s, c.y - s * 0.6), pos2(c.x, c.y + s * 0.8)]
    } else {
        vec![pos2(c.x - s * 0.6, c.y - s), pos2(c.x - s * 0.6, c.y + s), pos2(c.x + s * 0.8, c.y)]
    };
    ui.painter().add(egui::Shape::convex_polygon(tri, color, Stroke::NONE));
    ui.painter().text(pos2(rect.left() + 17.0, c.y), Align2::LEFT_CENTER, title, FontId::proportional(13.0), color);
    crate::record_rect(&ctx, key, rect);
    let resp = crate::tip(resp.on_hover_cursor(egui::CursorIcon::PointingHand), topic);
    if resp.clicked() {
        with_folds(&ctx, |f| {
            if !f.open.remove(key) {
                f.open.insert(key.to_string());
            }
        });
        ctx.request_repaint();
    }
    open.then(|| {
        ui.push_id(("rvox_fold", key), |ui| {
            ui.add_space(2.0);
            add(ui)
        })
        .inner
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_are_closed_until_the_user_opens_one() {
        let ctx = Context::default();
        let mut shown = (false, false);
        let mut frame = |events: Vec<egui::Event>| {
            shown = (false, false);
            let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                shown.0 = advanced(ui, "a", |ui| ui.label("x")).is_some();
                shown.1 = advanced(ui, "b", |_| ()).is_some();
            });
            out.textures_delta.clear();
            shown
        };
        assert_eq!(frame(vec![]), (false, false));
        let at = crate::rect_of(&ctx, "advanced.a").unwrap().center();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![button(true)]);
        frame(vec![button(false)]);
        assert_eq!(frame(vec![]), (true, false));
        assert_eq!(open_folds(&ctx).into_iter().collect::<Vec<_>>(), ["advanced.a"]);
        force_folds(&ctx, Some(true));
        assert_eq!(frame(vec![]), (true, true));
        assert_eq!(open_folds(&ctx).len(), 1, "a forced fold is not a choice of the user");
        force_folds(&ctx, None);
        set_open_folds(&ctx, ["advanced.b".to_string()]);
        assert_eq!(frame(vec![]), (false, true));
    }
}
