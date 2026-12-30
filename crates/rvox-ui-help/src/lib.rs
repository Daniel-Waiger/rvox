//! # rvox-ui-help - the shared help layer of the RVox user interface
//!
//! One place that knows, for every control the user can see:
//!
//! * a short **tooltip** (at most [`MAX_TIP_LINES`] lines), shown on hover;
//! * the **manual section** to open for further reading (the "i" buttons);
//! * **where the control is on screen** in the current frame (used by the
//!   screenshot / tutorial tooling to point at controls).
//!
//! Everything is keyed by a *topic id* such as `"render.mode"`. The topic id
//! is also the HTML anchor of the matching section in the user manual
//! (`docs/manual`), so `"render.mode"` opens `...#render.mode`.
//!
//! ```ignore
//! // In any UI crate:
//! let r = ui.add(egui::Slider::new(&mut s.quality, 0.25..=4.0));
//! rvox_ui_help::tip(r, "render.quality");                 // tooltip + remembers the rect
//! if rvox_ui_help::info_button(ui, "render").clicked() { /* request is queued automatically */ }
//!
//! // In the application, once per frame:
//! if let Some(topic) = rvox_ui_help::take_manual_request(ctx) { open_manual_at(&topic); }
//! // Tooling:
//! let rect = rvox_ui_help::rect_of(ctx, "render.quality");
//! ```

mod look;
mod place;
mod topics;
mod watch;

pub use look::{ERROR, WARN, advanced, fold, force_folds, open_folds, paint_warn_line, paint_warn_sign, set_open_folds, warn_line, warn_sign};
pub use place::{GAP, Prefer, Region, place_tooltip, prefer_for_region};
pub use watch::{Use, What, record_uses, take_uses};

use egui::{Context, Id, Rect, Response, Sense, Ui, vec2};
use std::collections::HashMap;

/// Longest tooltip, in lines.
pub const MAX_TIP_LINES: usize = 3;

/// Width at which tooltip text wraps, in points. [`MAX_TIP_LINES`] is measured at this width.
pub const TIP_WIDTH: f32 = 300.0;

/// Prefix of the ids under which the application records its panel rectangles with [`record_rect`].
pub const REGION_PREFIX: &str = "region.";

/// One help topic: a control, a group of controls or a whole section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Topic {
    /// Stable id, lower case, dot separated: `section` or `section.control`.
    /// Also the anchor of the manual section.
    pub id: &'static str,
    /// Short name as shown in the manual heading.
    pub title: &'static str,
    /// Tooltip text: plain sentences, at most [`MAX_TIP_LINES`] lines when wrapped.
    pub tip: &'static str,
}

/// Every help topic of the application.
pub const TOPICS: &[Topic] = topics::ALL;

/// Look up a topic by id.
pub fn topic(id: &str) -> Option<&'static Topic> {
    TOPICS.iter().find(|t| t.id == id)
}

/// The topic whose manual section covers `id`: the topic itself, or its
/// parent section (`"render.mode"` -> `"render"`) when the control has no
/// section of its own. Falls back to `id` unchanged.
pub fn manual_anchor(id: &str) -> &str {
    if topic(id).is_some() {
        return id;
    }
    match id.split_once('.') {
        Some((section, _)) if topic(section).is_some() => section,
        _ => id,
    }
}

#[derive(Clone, Default)]
struct Registry {
    rects: HashMap<String, (Rect, u64)>,
    manual_request: Option<String>,
}

fn registry_id() -> Id {
    Id::unique("rvox_ui_help_registry")
}

/// Remember where the control for topic `id` is in this frame.
pub fn record_rect(ctx: &Context, id: &str, rect: Rect) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Registry>(registry_id()).rects.insert(id.to_string(), (rect, frame));
    });
}

fn scroll_request_id() -> Id {
    Id::unique("rvox_ui_help_scroll_request")
}

/// Ask that the control of topic `id` scrolls into view when it is drawn next. For the scripted
/// tours: a pointer can only reach a control that is in view.
pub fn scroll_into_view(ctx: &Context, id: &str) {
    ctx.data_mut(|d| d.insert_temp(scroll_request_id(), id.to_string()));
}

/// Screen rectangle of the control for topic `id`, if it was drawn in this
/// or the previous frame.
pub fn rect_of(ctx: &Context, id: &str) -> Option<Rect> {
    let frame = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<Registry>(registry_id())).and_then(|r| r.rects.get(id).copied()).filter(|(_, f)| frame.saturating_sub(*f) <= 1).map(|(r, _)| r)
}

/// All controls drawn in this or the previous frame, sorted by id.
pub fn recorded_rects(ctx: &Context) -> Vec<(String, Rect)> {
    let frame = ctx.cumulative_frame_nr();
    let mut v: Vec<(String, Rect)> = ctx
        .data(|d| d.get_temp::<Registry>(registry_id()))
        .map(|r| r.rects.into_iter().filter(|(_, (_, f))| frame.saturating_sub(*f) <= 1).map(|(k, (r, _))| (k, r)).collect())
        .unwrap_or_default();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// Ask the application to open the manual at topic `id`.
pub fn request_manual(ctx: &Context, id: &str) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Registry>(registry_id()).manual_request = Some(manual_anchor(id).to_string()));
}

/// The pending "open the manual here" request, if any (consumes it).
pub fn take_manual_request(ctx: &Context) -> Option<String> {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Registry>(registry_id()).manual_request.take())
}

/// Make the tooltip of topic `id` appear as if the pointer rested on its control
/// (debug flag `--hover`). `None` switches it off.
pub fn set_forced_hover(ctx: &Context, id: Option<&str>) {
    ctx.data_mut(|d| {
        match id {
            Some(i) => {
                d.insert_temp(forced_id(), i.to_string());
            }
            None => {
                d.remove_temp::<String>(forced_id());
            }
        };
    });
}

fn forced_id() -> Id {
    Id::unique("rvox_ui_help_forced_hover")
}

/// Attach the tooltip of topic `id` to a control and remember where the
/// control is. Unknown ids only record the rectangle.
pub fn tip(resp: Response, id: &str) -> Response {
    tip_with(resp, id, "")
}

/// Like [`tip`], with a dynamic `extra` sentence (for example a computed value) added under the
/// text of the topic. The tooltip is placed by the same rules.
pub fn tip_with(resp: Response, id: &str, extra: &str) -> Response {
    if id.is_empty() {
        return resp;
    }
    record_rect(&resp.ctx, id, resp.rect);
    watch::note(&resp, id);
    if resp.ctx.data(|d| d.get_temp::<String>(scroll_request_id())).is_some_and(|wanted| wanted == id) {
        resp.ctx.data_mut(|d| d.remove::<String>(scroll_request_id()));
        resp.scroll_to_me(Some(egui::Align::Center));
    }
    if let Some(t) = topic(id) {
        let text = if extra.is_empty() { t.tip.to_string() } else { format!("{}\n{extra}", t.tip) };
        show_tip(&resp, id, &text);
    }
    resp
}

/// Region (panel, menu or window) that holds `resp`, with the side where its tooltips go.
fn region_of(resp: &Response) -> Option<Region> {
    use egui::Order;
    let ctx = &resp.ctx;
    match resp.layer_id.order {
        Order::Background => {
            let c = resp.rect.center();
            recorded_rects(ctx)
                .into_iter()
                .filter(|(k, r)| k.starts_with(REGION_PREFIX) && r.contains(c))
                .min_by(|a, b| a.1.area().total_cmp(&b.1.area()))
                .map(|(k, rect)| Region { rect, prefer: prefer_for_region(&k) })
        }
        Order::Tooltip | Order::Debug => None,
        order => ctx.memory(|m| m.area_rect(resp.layer_id.id)).map(|rect| Region { rect, prefer: if order == Order::Foreground { Prefer::Right } else { Prefer::Beside } }),
    }
}

/// Size of the tooltip frame for `text`, measured with the real text layout.
pub fn tip_size(ctx: &Context, text: &str) -> egui::Vec2 {
    let style = ctx.global_style();
    let font = egui::TextStyle::Body.resolve(&style);
    let galley = ctx.layer_painter(egui::LayerId::background()).layout(text.to_string(), font, style.visuals.text_color(), TIP_WIDTH);
    galley.size() + egui::Frame::popup(&style).total_margin().sum()
}

fn show_tip(resp: &Response, id: &str, text: &str) {
    let ctx = &resp.ctx;
    let forced = ctx.data(|d| d.get_temp::<String>(forced_id())).is_some_and(|f| f == id);
    if !forced && !egui::Tooltip::should_show_tooltip(resp, false) {
        return;
    }
    let size = tip_size(ctx, text);
    let pos = place_tooltip(resp.rect, region_of(resp), ctx.content_rect(), size);
    let area_id = egui::Tooltip::tooltip_id(resp.id, 0);
    egui::Area::new(area_id).order(egui::Order::Tooltip).fixed_pos(pos).interactable(false).constrain(true).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_max_width(TIP_WIDTH);
            ui.add(egui::Label::new(text));
        });
    });
    if forced {
        ctx.request_repaint();
    }
}

const INFO_SIZE: f32 = 18.0;

/// A small round "i" button that opens the manual section of topic `id`.
pub fn info_button(ui: &mut Ui, id: &str) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(INFO_SIZE, INFO_SIZE), Sense::hover());
    info_button_at(ui, rect, id)
}

/// The "i" button at a given rectangle (for example on top of a header bar). It takes the clicks
/// in its rectangle; the widgets below do not see them.
pub fn info_button_at(ui: &mut Ui, rect: Rect, id: &str) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(("rvox_info_button", id, rect.min.x as i32, rect.min.y as i32)), Sense::click());
    record_rect(ui.ctx(), &format!("{id}.info"), resp.rect);
    if ui.is_rect_visible(rect) {
        let hot = resp.hovered() || resp.has_focus();
        let c = rect.center();
        let r = rect.width().min(rect.height()) * 0.5 - 1.0;
        let (fill, line, ink) = if hot {
            (egui::Color32::from_rgb(110, 150, 230), egui::Color32::WHITE, egui::Color32::WHITE)
        } else {
            (egui::Color32::from_black_alpha(70), egui::Color32::from_gray(210), egui::Color32::from_gray(235))
        };
        let p = ui.painter();
        p.circle_filled(c, r, fill);
        p.circle_stroke(c, r, egui::Stroke::new(1.2, line));
        p.text(c + vec2(0.0, 0.5), egui::Align2::CENTER_CENTER, "i", egui::FontId::new(r * 1.35, egui::FontFamily::Proportional), ink);
    }
    if let Some(t) = topic("help.info") {
        show_tip(&resp, &format!("{id}.info"), t.tip);
    }
    if resp.clicked() {
        watch::note_click(ui.ctx(), &format!("{id}.info"), "manual");
        request_manual(ui.ctx(), id);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects_and_manual_requests_round_trip() {
        let ctx = Context::default();
        let r = Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(30.0, 40.0));
        record_rect(&ctx, "render.quality", r);
        assert_eq!(rect_of(&ctx, "render.quality"), Some(r));
        assert_eq!(rect_of(&ctx, "nothing"), None);
        assert_eq!(recorded_rects(&ctx), vec![("render.quality".to_string(), r)]);
        assert_eq!(take_manual_request(&ctx), None);
        request_manual(&ctx, "render.quality");
        assert_eq!(take_manual_request(&ctx).as_deref(), Some("render.quality"));
        assert_eq!(take_manual_request(&ctx), None, "a request is consumed once");
    }

    #[test]
    fn topics_are_well_formed() {
        assert!(TOPICS.len() > 200);
        for t in TOPICS {
            assert!(!t.id.is_empty() && !t.id.starts_with('.') && !t.id.ends_with('.'), "{}", t.id);
            assert!(t.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-'), "{}", t.id);
            assert!(!t.title.is_empty(), "{}", t.id);
            assert!(!t.tip.trim().is_empty(), "{} has no tooltip", t.id);
            assert_eq!(TOPICS.iter().filter(|o| o.id == t.id).count(), 1, "duplicate id {}", t.id);
            assert!(!t.tip.to_lowercase().contains("please"), "{}", t.id);
            assert!(!t.tip.contains(" will "), "{}: use the present tense", t.id);
        }
    }

    #[test]
    fn every_dotted_topic_has_its_section_topic() {
        for t in TOPICS {
            if let Some((section, _)) = t.id.split_once('.') {
                assert!(topic(section).is_some(), "{} has no section topic {section}", t.id);
            }
        }
    }

    /// A context that has run one frame, so that fonts exist.
    fn ctx_with_fonts() -> Context {
        let ctx = Context::default();
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        ctx
    }

    /// Number of lines of `text` when wrapped at [`TIP_WIDTH`], measured with egui's text layout.
    fn wrapped_lines(ctx: &Context, text: &str) -> usize {
        let style = ctx.global_style();
        let font = egui::TextStyle::Body.resolve(&style);
        let galley = ctx.layer_painter(egui::LayerId::background()).layout(text.to_string(), font, egui::Color32::WHITE, TIP_WIDTH);
        galley.rows.len()
    }

    #[test]
    fn every_tooltip_fits_in_three_lines() {
        let ctx = ctx_with_fonts();
        let mut too_long = Vec::new();
        for t in TOPICS {
            let n = wrapped_lines(&ctx, t.tip);
            assert!(n >= 1, "{}", t.id);
            if n > MAX_TIP_LINES {
                too_long.push(format!("{} ({n} lines): {}", t.id, t.tip));
            }
        }
        assert!(too_long.is_empty(), "tooltips longer than {MAX_TIP_LINES} lines:\n{}", too_long.join("\n"));
        // The measurement itself works: a long text needs more lines.
        assert!(wrapped_lines(&ctx, &"word ".repeat(60)) > MAX_TIP_LINES);
    }

    #[test]
    fn tip_size_follows_the_text() {
        let ctx = ctx_with_fonts();
        let short = tip_size(&ctx, "Short.");
        let long = tip_size(&ctx, &"word ".repeat(40));
        assert!(long.y > short.y);
        assert!(long.x <= TIP_WIDTH + 40.0);
    }

    #[test]
    fn manual_anchor_falls_back_to_the_section() {
        assert_eq!(manual_anchor("render.mode"), "render.mode");
        assert_eq!(manual_anchor("render.nonexistent"), "render");
        assert_eq!(manual_anchor("nothing.at.all"), "nothing.at.all");
    }

    // ------------------------------------------------------------ source scan

    /// Topics that name no single control: they are only the target of the manual links or of
    /// mouse actions in the 3-D viewport and the slice viewer.
    const MANUAL_ONLY: &[&str] = &[
        "help.info", "menu", "dialog", "viewport", "viewport.orbit", "viewport.pan", "viewport.zoom", "viewport.fit", "viewport.carve", "viewport.light", "viewport.crop", "viewport.drop",
        "viewer", "viewer.navigate", "viewer.ortho",
        "status", "status.message", "status.stats", "status.gpu",
        // Section topics of the analysis chapter: anchors of the manual, no control has them.
        "project", "scans", "train", "count", "compare", "predict", "analysis", "layout", "system.changed",
        // Used by this crate itself.
        "layout.advanced",
    ];

    fn rust_sources() -> Vec<(String, String)> {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut out = Vec::new();
        for entry in std::fs::read_dir(crates).unwrap().flatten() {
            if entry.file_name() == "rvox-ui-help" {
                continue;
            }
            let mut stack = vec![entry.path().join("src")];
            while let Some(dir) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if p.extension().is_some_and(|x| x == "rs") {
                        out.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
                    }
                }
            }
        }
        out
    }

    /// End (byte index of the closing parenthesis) of the call whose arguments start at `from`.
    fn call_end(text: &str, from: usize) -> usize {
        let (mut depth, mut in_str, mut prev) = (1, false, '\0');
        for (i, c) in text[from..].char_indices() {
            match c {
                '"' if prev != '\\' => in_str = !in_str,
                '(' if !in_str => depth += 1,
                ')' if !in_str => {
                    depth -= 1;
                    if depth == 0 {
                        return from + i;
                    }
                }
                _ => {}
            }
            prev = c;
        }
        text.len()
    }

    /// All string literals of `text` that look like topic ids.
    fn id_literals(text: &str) -> Vec<String> {
        let mut v = Vec::new();
        let mut rest = text;
        while let Some(i) = rest.find('"') {
            let after = &rest[i + 1..];
            let Some(j) = after.find('"') else { break };
            let lit = &after[..j];
            if !lit.is_empty() && lit.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-') {
                v.push(lit.to_string());
            }
            rest = &after[j + 1..];
        }
        v
    }

    #[test]
    fn ids_used_in_the_code_exist_and_every_control_topic_is_used() {
        let sources = rust_sources();
        assert!(!sources.is_empty(), "no sources found");
        let mut used = std::collections::HashSet::new();
        let mut missing = Vec::new();
        for (path, text) in &sources {
            // Every id passed to tip(, tip_with( or info_button( must exist.
            for call in ["tip(", "tip_with(", "info_button(", "info_button_at("] {
                let mut from = 0;
                while let Some(i) = text[from..].find(call) {
                    let start = from + i;
                    from = start + call.len();
                    let prev = text[..start].chars().next_back();
                    if prev.is_some_and(|c| c.is_alphanumeric() || c == '_') && !text[..start].ends_with("help::") {
                        continue; // part of a longer name such as `fn tip(`'s relatives
                    }
                    let line_start = text[..start].rfind('\n').map_or(0, |n| n + 1);
                    if text[line_start..start].contains("fn ") {
                        continue;
                    }
                    // Look at the call up to the end of its statement (generous window).
                    let end = call_end(text, from);
                    let lits = id_literals(&text[from..end]);
                    // Dotted literals are ids; the id of info_button( is its first literal (may have no dot).
                    let main = if call.starts_with("info_button") { lits.first() } else { None };
                    for lit in lits.iter().filter(|l| l.contains('.') || Some(*l) == main) {
                        // `tip(resp, "")` (no topic) is allowed.
                        if topic(lit).is_none() && !(lit.is_empty()) {
                            missing.push(format!("{path}: {call}{lit}"));
                        }
                    }
                }
            }
            for lit in id_literals(text) {
                used.insert(lit);
            }
        }
        assert!(missing.is_empty(), "ids that are not in TOPICS:\n{}", missing.join("\n"));
        let unused: Vec<&str> = TOPICS.iter().map(|t| t.id).filter(|id| !MANUAL_ONLY.contains(id) && !used.contains(*id)).collect();
        assert!(unused.is_empty(), "topics never used in the code:\n{}", unused.join("\n"));
    }
}
