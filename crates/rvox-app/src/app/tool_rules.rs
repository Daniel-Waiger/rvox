//! The tool rules on the screens: which tools are on, how each is switched off, `Esc` and `Space`,
//! the chip in the status bar and the mark at the pointer. The logic is in `tools.rs`.

use super::{RvoxApp, Tab, analysis, crop};
use crate::sections;
use crate::tools::ToolKind;
use egui::{Color32, Key, Modifiers, Sense, Stroke, pos2, vec2};
use rvox_ui_help::tip;
use rvox_ui_slice::Tool;

impl RvoxApp {
    /// The tool is switched on in its panel.
    fn tool_is_on(&self, kind: ToolKind) -> bool {
        match kind {
            ToolKind::Measure => self.slice.tool != Tool::Pointer,
            ToolKind::Crop => crop::is_drawing(self),
            ToolKind::Paint => self.analysis.train.is_paint_on(),
            ToolKind::Wipe => self.analysis.train.is_wipe_on(),
            ToolKind::Pick => self.analysis.count.pick_name().is_some(),
        }
    }

    /// The tab, or the step and the picture, that the tool works in is on the screen.
    fn tool_is_home(&self, kind: ToolKind) -> bool {
        use analysis::{Picture, Step};
        let step = |s: Step, p: Picture| self.tab == Tab::Analysis && self.analysis.step == s && self.analysis.picture() == p;
        match kind {
            ToolKind::Measure => self.tab == Tab::Slice,
            ToolKind::Crop => self.tab == Tab::View3d,
            ToolKind::Paint | ToolKind::Wipe => step(Step::Train, Picture::Slices),
            ToolKind::Pick => step(Step::Count, Picture::Volume),
        }
    }

    fn switch_tool_off(&mut self, kind: ToolKind) {
        match kind {
            ToolKind::Measure => self.slice.tool = Tool::Pointer,
            ToolKind::Crop => crop::stop_drawing(self),
            ToolKind::Paint => self.analysis.train.paint_off(),
            ToolKind::Wipe => self.analysis.train.wipe_off(),
            ToolKind::Pick => self.analysis.count.orbit(),
        }
    }

    /// The mouse moves the view again.
    pub(super) fn all_tools_off(&mut self) {
        for kind in ToolKind::ALL {
            if self.tool_is_on(kind) {
                self.switch_tool_off(kind);
            }
        }
        self.tools.settle(&[]);
    }

    /// The name of the active tool for the chip.
    pub(super) fn tool_name(&self, kind: ToolKind) -> &'static str {
        match kind {
            ToolKind::Measure => self.slice.tool.label(),
            ToolKind::Crop => "Outline",
            ToolKind::Paint => self.analysis.train.brush_name(),
            ToolKind::Wipe => "Wipe line",
            ToolKind::Pick => self.analysis.count.pick_name().unwrap_or("Pick"),
        }
    }

    /// Once per frame, before anything is drawn: one tool, only at its place, and the two keys.
    /// True when `Esc` switched a tool off: the key then does nothing else.
    pub(super) fn tool_keys(&mut self, ctx: &egui::Context) -> bool {
        let opened = sections::take_opened(ctx);
        if opened.iter().any(|t| self.tools.off_when_opened(t)) {
            self.run_log.tool_off = Some("another section opened");
            self.all_tools_off();
        }
        self.settle_tools();
        let taken = self.tools.keyboard_taken();
        let mut stopped = false;
        if self.tools.active().is_some() && !taken && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.run_log.tool_off = Some("Esc");
            self.all_tools_off();
            stopped = true;
        }
        let (space, button) = ctx.input(|i| (i.key_down(Key::Space) && i.modifiers.is_none(), i.pointer.primary_down()));
        self.tools.follow_space(space, button);
        if self.tools.active().is_some() && !taken {
            // A button that has the keyboard focus must not take the key as a click.
            ctx.input_mut(|i| while i.consume_key(Modifiers::NONE, Key::Space) {});
        }
        stopped
    }

    fn settle_tools(&mut self) {
        let mut on = Vec::new();
        for kind in ToolKind::ALL {
            if self.tool_is_on(kind) {
                if self.tool_is_home(kind) {
                    on.push(kind)
                } else {
                    self.run_log.tool_off = self.run_log.tool_off.or(Some("its place left the screen"));
                    self.switch_tool_off(kind)
                }
            }
        }
        let keep = self.tools.settle(&on);
        for kind in on {
            if Some(kind) != keep {
                self.switch_tool_off(kind);
            }
        }
    }

    /// At the end of the frame: does something else own the keyboard?
    pub(super) fn note_keyboard(&mut self, ctx: &egui::Context) {
        let taken = ctx.text_edit_focused() || ctx.any_popup_open() || self.analysis.has_dialog();
        self.tools.set_keyboard_taken(taken);
    }

    /// The chip of the active tool in the status bar, in the colour of its section. A click
    /// switches the tool off.
    pub(super) fn tool_chip(&mut self, ui: &mut egui::Ui) {
        // A tool that was switched on in this frame shows at once.
        let Some(kind) = self.tools.active().filter(|k| self.tool_is_on(*k)) else { return };
        let name = self.tool_name(kind);
        let text = if self.tools.hand() { format!("{name} on \u{b7} moving the view") } else { format!("{name} on \u{b7} Esc to stop") };
        let color = sections::color_of(kind.section());
        let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(13.0), sections::HEADER_TEXT);
        let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(18.0, 4.0), Sense::click());
        let resp = tip(resp.on_hover_cursor(egui::CursorIcon::PointingHand), "status.tool");
        let fill = if resp.hovered() { sections::hover_color(color) } else { color };
        ui.painter().rect(rect, 9.0, fill, Stroke::new(1.0, crate::palette::tint(color)), egui::StrokeKind::Inside);
        ui.painter().galley(rect.min + vec2(9.0, 2.0), galley, sections::HEADER_TEXT);
        if resp.clicked() {
            self.run_log.tool_off = Some("chip in the status bar");
            self.all_tools_off();
        }
    }

    /// The mark of the active tool beside the pointer, over the picture `rect`.
    pub(super) fn paint_tool_mark(&self, ui: &egui::Ui, rect: egui::Rect) {
        let Some(kind) = self.tools.active().filter(|k| self.tool_is_on(*k) && !self.tools.hand()) else { return };
        let ctx = ui.ctx();
        let Some(p) = ctx.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p)) else { return };
        if ctx.layer_id_at(p).is_some_and(|l| l != ui.layer_id()) {
            return; // a window or a menu lies over the picture
        }
        let painter = ui.painter_at(rect);
        // Below and to the right of the pointer, or on the other side at the edge.
        let side = |room: f32| if room > 34.0 { 20.0 } else { -20.0 };
        let c = p + vec2(side(rect.right() - p.x), side(rect.bottom() - p.y));
        let color = sections::color_of(kind.section());
        painter.circle(c, 11.0, color, Stroke::new(1.2, crate::palette::tint(color)));
        let ink = Stroke::new(1.6, Color32::WHITE);
        let at = |x: f32, y: f32| pos2(c.x + x, c.y + y);
        let cross = |r: f32| {
            painter.line_segment([at(-r, -r), at(r, r)], ink);
            painter.line_segment([at(r, -r), at(-r, r)], ink);
        };
        let wand = || {
            painter.line_segment([at(-5.0, 5.0), at(1.5, -1.5)], Stroke::new(2.2, Color32::WHITE));
            for (dx, dy) in [(0.0, 3.0), (3.0, 0.0)] {
                painter.line_segment([at(3.5 - dx, -3.5 - dy), at(3.5 + dx, -3.5 + dy)], Stroke::new(1.2, Color32::WHITE));
            }
        };
        match (kind, self.tool_name(kind)) {
            (ToolKind::Paint, "Eraser") => {
                painter.rect_stroke(egui::Rect::from_center_size(c, vec2(9.0, 7.0)), 1.5, ink, egui::StrokeKind::Middle);
            }
            (ToolKind::Paint, _) => {
                painter.line_segment([at(5.0, -5.0), at(0.0, 0.0)], ink);
                painter.circle_filled(at(-2.5, 2.5), 3.4, Color32::WHITE);
            }
            (ToolKind::Wipe, _) => {
                painter.line_segment([at(0.0, -6.0), at(0.0, 6.0)], ink);
                for d in [-1.0, 1.0] {
                    painter.line_segment([at(d * 2.5, 0.0), at(d * 6.0, 0.0)], ink);
                }
            }
            (ToolKind::Pick, "Erase") => cross(4.0),
            (ToolKind::Pick, "Spray") => {
                for (x, y) in [(-4.0, -2.0), (0.0, -4.5), (4.0, -1.0), (-2.0, 3.0), (3.0, 4.0), (0.0, 0.0)] {
                    painter.circle_filled(at(x, y), 1.4, Color32::WHITE);
                }
            }
            (ToolKind::Pick, _) | (ToolKind::Measure, "Magic wand") => wand(),
            (ToolKind::Measure, "Line") => {
                painter.line_segment([at(-5.0, 4.0), at(5.0, -4.0)], ink);
                for d in [-1.0, 1.0] {
                    painter.circle_filled(at(d * 5.0, d * -4.0), 1.8, Color32::WHITE);
                }
            }
            (ToolKind::Measure, "Polygon") => {
                painter.add(egui::Shape::closed_line(vec![at(0.0, -5.5), at(5.5, -1.0), at(3.5, 5.0), at(-3.5, 5.0), at(-5.5, -1.0)], ink));
            }
            (ToolKind::Measure | ToolKind::Crop, _) => {
                // A free line; the outline of a crop region is closed.
                let line: Vec<_> = (0..=16).map(|i| i as f32 / 16.0 * std::f32::consts::TAU).map(|a| at(5.5 * a.cos(), 4.0 * a.sin() + 1.2 * (3.0 * a).cos())).collect();
                let part = if kind == ToolKind::Crop { line.len() } else { 11 };
                painter.add(egui::Shape::line(line[..part].to_vec(), ink));
            }
        }
        rvox_ui_help::record_rect(ctx, "region.tool-mark", egui::Rect::from_center_size(c, vec2(24.0, 24.0)));
    }
}
