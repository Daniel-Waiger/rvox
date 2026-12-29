//! Colour-coded collapsible sections for the side panel, in groups, and the steps of the Analysis
//! tab.
//!
//! Each section header is a full-width, flat, dim matte bar in its own colour; the
//! open body has the same colour, dimmed, with a thin full-colour stripe on the left.
//! The colours are in `palette.rs`.

pub use crate::palette::color_of;
use crate::palette::{heading, tint};
use egui::{Color32, CursorIcon, Frame, Margin, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, epaint::CornerRadiusF32};

/// Header text colour.
pub const HEADER_TEXT: Color32 = Color32::from_rgb(250, 250, 250);

const BAR_HEIGHT: f32 = 26.0;
const STRIPE_WIDTH: f32 = 3.0;
const GAP: f32 = 6.0;

/// Hover shade: slightly lighter.
pub fn hover_color(c: Color32) -> Color32 {
    let l = |v: u8| (v as f32 + 14.0).min(255.0) as u8;
    Color32::from_rgb(l(c.r()), l(c.g()), l(c.b()))
}

/// How much of the header colour the open body keeps (same hue, dimmer).
pub const BODY_DIM: f32 = 0.36;

/// Background of an open section: the section colour, dimmed.
pub fn body_color(c: Color32) -> Color32 {
    let d = |v: u8| (v as f32 * BODY_DIM).round() as u8;
    Color32::from_rgb(d(c.r()), d(c.g()), d(c.b()))
}

/// Help topic of the named section or step (also the anchor of its manual chapter).
pub fn topic_of(title: &str) -> &'static str {
    match title {
        "Dataset" => "dataset",
        "Render" => "render",
        "Colours" => "tf",
        "Clipping" => "clip",
        "Crop region" => "crop",
        "Camera" => "camera",
        "Movie" => "flight",
        "Slice view" => "slice",
        "Measure" => "measure",
        "Project" => "project.info",
        "Mask" => "analysis.mask",
        "Train" => "analysis.train",
        "Check" => "train.check",
        "Count" => "count.result",
        "Review" => "count.review",
        "Compare" => "compare.step",
        "All scans" => "scans.all",
        _ => "",
    }
}

/// The sections that hold a tool for the mouse, or that belong to the group "Tools".
pub fn is_tool_section(title: &str) -> bool {
    matches!(title, "Measure" | "Crop region" | "Movie")
}

fn opened_id() -> egui::Id {
    egui::Id::unique("rvox_sections_opened")
}

/// The titles of the sections that were opened since the last call.
pub fn take_opened(ctx: &egui::Context) -> Vec<String> {
    ctx.data_mut(|d| d.remove_temp::<Vec<String>>(opened_id())).unwrap_or_default()
}

/// Note a section that is open now and was closed when it was drawn before.
fn note_open(ctx: &egui::Context, title: &str, id: egui::Id, open: bool) {
    let seen = id.with("rvox_was_open");
    let before = ctx.data(|d| d.get_temp::<bool>(seen));
    if before != Some(open) {
        if before.is_some() {
            log::info!(target: rvox_session::STEP, "section {}: {title}", if open { "opened" } else { "closed" });
        }
        ctx.data_mut(|d| {
            d.insert_temp(seen, open);
            if open && before == Some(false) {
                d.get_temp_mut_or_default::<Vec<String>>(opened_id()).push(title.to_string());
            }
        });
    }
}

/// What the header bar of a section or step shows.
struct Header<'a> {
    title: &'a str,
    /// The number of a step, in a round badge.
    number: Option<u8>,
    /// Weak words at the right end.
    note: &'a str,
    color: Color32,
    open: bool,
}

/// Draw a header bar. True when it was clicked (not on its "i" button).
fn header(ui: &mut Ui, h: &Header<'_>, id: egui::Id) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), BAR_HEIGHT), Sense::click());
    // The round "i" button sits on the right end of the bar; a click on it must not toggle the section.
    let info_rect = Rect::from_center_size(Pos2::new(rect.right() - 16.0, rect.center().y), Vec2::splat(18.0));
    let on_info = ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| info_rect.contains(p));
    crate::app::tour::note_section(ui.ctx(), h.title, id, rect);
    let clicked = resp.clicked() && !on_info;
    let topic = topic_of(h.title);
    let resp = rvox_ui_help::tip(resp.on_hover_cursor(CursorIcon::PointingHand), topic);
    let fill = if resp.hovered() { hover_color(h.color) } else { h.color };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadiusF32::same(3.0), fill);

    // Open/closed triangle (right when closed, down when open).
    let c = Pos2::new(rect.left() + 14.0, rect.center().y);
    let s = 5.0;
    let tri = if h.open {
        vec![Pos2::new(c.x - s, c.y - s * 0.6), Pos2::new(c.x + s, c.y - s * 0.6), Pos2::new(c.x, c.y + s * 0.8)]
    } else {
        vec![Pos2::new(c.x - s * 0.6, c.y - s), Pos2::new(c.x - s * 0.6, c.y + s), Pos2::new(c.x + s * 0.8, c.y)]
    };
    painter.add(Shape::convex_polygon(tri, HEADER_TEXT, Stroke::NONE));
    let mut x = rect.left() + 30.0;
    if let Some(n) = h.number {
        let at = Pos2::new(x + 8.0, rect.center().y);
        painter.circle_filled(at, 9.0, Color32::from_black_alpha(90));
        painter.text(at, egui::Align2::CENTER_CENTER, n.to_string(), egui::FontId::proportional(13.0), HEADER_TEXT);
        x += 24.0;
    }
    let name = painter.text(Pos2::new(x, rect.center().y), egui::Align2::LEFT_CENTER, h.title, egui::FontId::proportional(14.5), HEADER_TEXT);
    if !h.note.is_empty() {
        let end = info_rect.left() - 8.0;
        let galley = painter.layout_no_wrap(h.note.to_string(), egui::FontId::proportional(12.5), Color32::from_gray(225));
        if name.right() + 10.0 + galley.size().x <= end {
            let at = Pos2::new(end - galley.size().x, rect.center().y - galley.size().y / 2.0);
            painter.galley(at, galley, Color32::from_gray(225));
        }
    }
    if !topic.is_empty() {
        rvox_ui_help::info_button_at(ui, info_rect, topic);
    }
    clicked
}

/// The body of an open section: its colour, dimmed, with a stripe of the full colour at the left.
fn body<R>(ui: &mut Ui, color: Color32, add_body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(2.0);
    let frame = Frame::new().fill(body_color(color)).inner_margin(Margin { left: 10, right: 6, top: 6, bottom: 6 });
    let inner = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        add_body(ui)
    });
    let r = inner.response.rect;
    ui.painter().rect_filled(Rect::from_min_max(r.min, Pos2::new(r.min.x + STRIPE_WIDTH, r.max.y)), CornerRadiusF32::same(1.0), color);
    inner.inner
}

/// Draw one colour-coded collapsible section. `force_open` (debug) overrides the state.
pub fn section<R>(
    ui: &mut Ui,
    title: &str,
    default_open: bool,
    force_open: Option<bool>,
    add_body: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let color = color_of(title);
    let id = ui.make_persistent_id(("rvox_section", title));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    if let Some(f) = force_open {
        state.set_open(f);
    }
    ui.add_space(GAP);
    note_open(ui.ctx(), title, id, state.is_open());
    let open = state.openness(ui.ctx()) > 0.5;
    if header(ui, &Header { title, number: None, note: "", color, open }, id) {
        state.toggle(ui);
    }
    state.show_body_unindented(ui, |ui| body(ui, color, add_body)).map(|o| o.inner)
}

const GROUP_BAR: f32 = 3.0;
/// From the left edge of the group to its sections.
const GROUP_INDENT: f32 = 7.0;

/// A group of sections: a heading in the light version of the group colour, and a thin bar of the
/// group colour at the left edge of all its sections. `topic` is the help topic of the heading.
pub fn group<R>(ui: &mut Ui, name: &str, topic: &str, add_sections: impl FnOnce(&mut Ui) -> R) -> R {
    let color = color_of(name);
    ui.add_space(GAP + 2.0);
    let left = ui.max_rect().left();
    let top = ui.cursor().top();
    let out = Frame::new().inner_margin(Margin { left: GROUP_INDENT as i8, ..Margin::ZERO }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let heading = egui::RichText::new(name).size(14.0).strong().color(heading(color));
        rvox_ui_help::tip(ui.label(heading), topic);
        add_sections(ui)
    });
    let bar = Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + GROUP_BAR, out.response.rect.bottom()));
    ui.painter().rect_filled(bar, CornerRadiusF32::same(1.5), color);
    out.inner
}

/// The line under a closed step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepLine {
    pub text: String,
    /// The line is a warning: it has the warning colour and sign.
    pub warn: bool,
}

/// What a step of the Analysis tab shows while it is closed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepState {
    /// The result of a finished step; empty = not finished.
    pub lines: Vec<StepLine>,
    /// Words in the bar of a step that is not finished, for example "not run".
    pub todo: String,
}

/// Draw a step of the Analysis tab. `number`: none for the project line and the table of the
/// scans. Returns whether the bar was clicked, and what the body gave when the step is open.
pub fn step<R>(ui: &mut Ui, title: &str, number: Option<u8>, open: bool, state: &StepState, add_body: impl FnOnce(&mut Ui) -> R) -> (bool, Option<R>) {
    let color = color_of(title);
    let id = egui::Id::unique(("rvox_step", title));
    ui.add_space(GAP);
    let note = if open || !state.lines.is_empty() { "" } else { state.todo.as_str() };
    let clicked = header(ui, &Header { title, number, note, color, open }, id);
    if open {
        return (clicked, Some(body(ui, color, add_body)));
    }
    // The result in one line, in the light version of the colour of the step.
    for line in &state.lines {
        let r = ui
            .horizontal(|ui| {
                ui.add_space(12.0);
                ui.spacing_mut().item_spacing.x = 5.0;
                let ink = if line.warn {
                    rvox_ui_help::warn_sign(ui, 12.0);
                    crate::palette::WARN
                } else {
                    tint(color)
                };
                ui.add(egui::Label::new(egui::RichText::new(&line.text).color(ink).size(13.0)).truncate())
            })
            .response;
        ui.painter().rect_filled(Rect::from_min_max(r.rect.min, Pos2::new(r.rect.left() + STRIPE_WIDTH, r.rect.bottom())), 0.0, color);
        rvox_ui_help::record_rect(ui.ctx(), &format!("region.result.{}", crate::app::tour::section_key(title)), r.rect);
    }
    (clicked, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{GROUPS, Palette, TABLE, TOGETHER, color_in};

    fn lin(c: u8) -> f32 {
        let v = c as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    }
    fn lum(c: Color32) -> f32 {
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }
    fn hsv(c: Color32) -> (f32, f32, f32) {
        let (r, g, b) = (c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let h = if mx == mn {
            0.0
        } else if mx == r {
            60.0 * (((g - b) / (mx - mn)) % 6.0)
        } else if mx == g {
            60.0 * ((b - r) / (mx - mn) + 2.0)
        } else {
            60.0 * ((r - g) / (mx - mn) + 4.0)
        };
        (h.rem_euclid(360.0), if mx == 0.0 { 0.0 } else { (mx - mn) / mx }, mx)
    }
    fn dist(a: Color32, b: Color32) -> f32 {
        let d = |x: u8, y: u8| (x as f32 - y as f32).powi(2);
        (d(a.r(), b.r()) + d(a.g(), b.g()) + d(a.b(), b.b())).sqrt()
    }
    /// Every section and step with its colour in a palette.
    fn all(p: Palette) -> impl Iterator<Item = (&'static str, Color32)> {
        TABLE.iter().map(move |s| (s.name, s.color(p)))
    }
    const PANEL: Color32 = Color32::from_rgb(27, 27, 27);

    #[test]
    fn every_section_has_a_colour_and_a_help_topic() {
        for s in &TABLE {
            assert!(TOGETHER.iter().any(|g| g.contains(&s.name)), "{} is in no group", s.name);
            assert!(rvox_ui_help::topic(topic_of(s.name)).is_some(), "{} has no help topic", s.name);
        }
        for n in TOGETHER.iter().copied().flatten() {
            assert!(TABLE.iter().any(|s| s.name == *n), "{n} has no colour");
        }
        // Sections that keep their name keep the colour of version 0.3.
        for (n, c) in [("Dataset", [56, 78, 132]), ("Render", [76, 110, 64]), ("Clipping", [138, 70, 56]), ("Camera", [112, 68, 118]), ("Measure", [76, 102, 52])] {
            assert_eq!(color_in(Palette::Standard, n), Color32::from_rgb(c[0], c[1], c[2]), "{n}");
        }
    }

    #[test]
    fn header_text_is_readable_on_every_colour_also_when_hovered() {
        for p in Palette::ALL {
            // "High contrast" keeps the stricter limit of the accessibility guidelines (AAA).
            let need = if p == Palette::Contrast { 7.0 } else { 4.5 };
            for (n, c) in all(p) {
                assert!(contrast(HEADER_TEXT, c) >= need, "{} {n}: {}", p.label(), contrast(HEADER_TEXT, c));
                assert!(contrast(HEADER_TEXT, hover_color(c)) >= 4.5, "{} {n} hover", p.label());
            }
        }
    }

    #[test]
    fn colours_are_distinct_from_each_other_and_from_the_panel() {
        for (a, ca) in all(Palette::Standard) {
            assert!(dist(ca, PANEL) >= 45.0, "{a} too close to the panel");
        }
        for g in TOGETHER {
            for (i, a) in g.iter().enumerate() {
                for b in &g[i + 1..] {
                    let (ca, cb) = (color_in(Palette::Standard, a), color_in(Palette::Standard, b));
                    assert!(dist(ca, cb) >= 36.0, "{a} and {b} too close: {}", dist(ca, cb));
                    let d = (hsv(ca).0 - hsv(cb).0).abs();
                    assert!(d.min(360.0 - d) >= 20.0, "the hues of {a} and {b} are too close");
                }
            }
        }
    }

    #[test]
    fn open_body_is_the_same_colour_but_dimmer_and_stays_readable() {
        // egui's dark-theme label colour.
        let text = Color32::from_gray(140);
        for p in Palette::ALL {
            for (n, c) in all(p) {
                let b = body_color(c);
                assert!(lum(b) < lum(c) * 0.45, "{} {n}: body is not clearly dimmer than the header", p.label());
                assert!(contrast(text, b) >= 4.5, "{} {n}: label contrast on the body is {}", p.label(), contrast(text, b));
                if p == Palette::Standard {
                    let d = (hsv(c).0 - hsv(b).0).abs();
                    assert!(d.min(360.0 - d) <= 6.0, "{n}: the hue of the body drifted");
                    assert!(dist(b, c) >= 40.0, "{n}: body too close to its header");
                }
            }
        }
    }

    #[test]
    fn result_lines_and_group_headings_are_readable_on_the_panel() {
        for p in Palette::ALL {
            for c in TABLE.iter().map(|s| tint(s.color(p))).chain(GROUPS.iter().map(|s| heading(s.color(p)))) {
                assert!(contrast(c, PANEL) >= 4.5, "{} {c:?}: {}", p.label(), contrast(c, PANEL));
            }
            // The group bars have no text on them, but they must be seen.
            for s in &GROUPS {
                assert!(contrast(s.color(p), PANEL) >= 2.5, "{} {}", p.label(), s.name);
            }
        }
    }

    #[test]
    fn colours_are_dim_and_matte() {
        for (n, c) in all(Palette::Standard) {
            let (_, s, v) = hsv(c);
            assert!(s <= 0.60, "{n}: saturation {s}");
            assert!(v <= 0.60, "{n}: value {v}");
            assert!(v >= 0.30, "{n}: too dark");
        }
    }

    #[test]
    fn an_opened_section_is_noted_once() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("s");
        note_open(&ctx, "Measure", id, true);
        assert!(take_opened(&ctx).is_empty(), "a section that starts open was not opened by anybody");
        note_open(&ctx, "Measure", id, false);
        note_open(&ctx, "Measure", id, true);
        note_open(&ctx, "Measure", id, true);
        assert_eq!(take_opened(&ctx), ["Measure"]);
        assert!(take_opened(&ctx).is_empty());
    }
}
