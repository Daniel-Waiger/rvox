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

use egui::{Context, Id, Rect, Response, Ui};
use std::collections::HashMap;

/// Longest tooltip, in lines.
pub const MAX_TIP_LINES: usize = 3;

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
pub const TOPICS: &[Topic] = &[];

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

/// Attach the tooltip of topic `id` to a control and remember where the
/// control is. Unknown ids only record the rectangle.
pub fn tip(resp: Response, id: &str) -> Response {
    record_rect(&resp.ctx, id, resp.rect);
    match topic(id) {
        Some(t) if !t.tip.is_empty() => resp.on_hover_text(t.tip),
        _ => resp,
    }
}

/// A small "i" button that opens the manual section of topic `id`.
pub fn info_button(ui: &mut Ui, id: &str) -> Response {
    let resp = ui.small_button("i").on_hover_text("Open the manual at this topic");
    record_rect(ui.ctx(), &format!("{id}.info"), resp.rect);
    if resp.clicked() {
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
        for t in TOPICS {
            assert!(!t.id.is_empty() && t.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-'), "{}", t.id);
            assert!(!t.title.is_empty(), "{}", t.id);
            assert!(t.tip.lines().count() <= MAX_TIP_LINES, "{} has too many lines", t.id);
            assert_eq!(TOPICS.iter().filter(|o| o.id == t.id).count(), 1, "duplicate id {}", t.id);
        }
    }
}
