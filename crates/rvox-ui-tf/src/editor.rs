//! The transfer-function editor widget.

use crate::draw::{PAD, draw_checker, draw_grid, draw_histogram_in, polyline, to_srgb_u8};
use crate::logic::{PlotMap, delete_point, eval_curve, hit_test, insert_point, is_endpoint, move_point, nudge_point};
use rvox_ui_help::tip;
use egui::{Color32, Key, Modifiers, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use rvox_core::{Curve, CurveInterp, CurvePoint, Histogram, TfLut, TransferFunction};

const CANVAS_HEIGHT: f32 = 220.0;
const STRIP_HEIGHT: f32 = 16.0;
/// Pointer hit radius in pixels (generous for touch / remote desktop).
pub const HIT_RADIUS: f32 = 14.0;

/// Which curve is being edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Channel {
    #[default]
    Opacity,
    Red,
    Green,
    Blue,
    Luminance,
}

impl Channel {
    pub const ALL: [Channel; 5] = [Channel::Opacity, Channel::Red, Channel::Green, Channel::Blue, Channel::Luminance];

    pub fn label(self) -> &'static str {
        match self {
            Channel::Opacity => "Opacity",
            Channel::Red => "Red",
            Channel::Green => "Green",
            Channel::Blue => "Blue",
            Channel::Luminance => "Luminance",
        }
    }

    pub fn color(self) -> Color32 {
        match self {
            Channel::Opacity => Color32::from_rgb(235, 235, 235),
            Channel::Red => Color32::from_rgb(240, 90, 80),
            Channel::Green => Color32::from_rgb(90, 210, 100),
            Channel::Blue => Color32::from_rgb(90, 140, 250),
            Channel::Luminance => Color32::from_rgb(240, 200, 70),
        }
    }

    /// The curve of `tf` for this channel.
    pub fn curve(self, tf: &TransferFunction) -> &Curve {
        match self {
            Channel::Opacity => &tf.opacity,
            Channel::Red => &tf.red,
            Channel::Green => &tf.green,
            Channel::Blue => &tf.blue,
            Channel::Luminance => &tf.luminance,
        }
    }

    pub fn curve_mut(self, tf: &mut TransferFunction) -> &mut Curve {
        match self {
            Channel::Opacity => &mut tf.opacity,
            Channel::Red => &mut tf.red,
            Channel::Green => &mut tf.green,
            Channel::Blue => &mut tf.blue,
            Channel::Luminance => &mut tf.luminance,
        }
    }
}

/// Requests for the application (the widget does no I/O itself).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TfAction {
    /// Index into the `preset_names` slice passed to `show`.
    PresetChosen(usize),
    LoadRequested,
    SaveRequested,
    ImportCtvoxRequested,
    ResetRequested,
}

/// Result of one `show` call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TfEditorOutput {
    /// The transfer function was edited this frame: re-bake the LUT.
    pub changed: bool,
    pub action: Option<TfAction>,
}

/// Persistent editor state. Keep one per transfer-function panel.
#[derive(Clone, Debug)]
pub struct TfEditor {
    /// Curve being edited.
    pub active: Channel,
    /// Selected control point of the active curve.
    pub selected: Option<usize>,
    /// Logarithmic histogram backdrop.
    pub log_scale: bool,
    /// Normalised intensity window `[lo, hi]` the curves act on; the histogram backdrop shows
    /// this range. Set it before `show` (an invalid window shows the full range).
    pub window: [f32; 2],
    dragging: Option<usize>,
    hovered: Option<usize>,
    /// Canvas rectangle (including padding) of the last frame; `None` if too narrow.
    pub last_canvas: Option<Rect>,
}

impl Default for TfEditor {
    fn default() -> Self {
        Self { active: Channel::Opacity, selected: None, log_scale: true, window: [0.0, 1.0], dragging: None, hovered: None, last_canvas: None }
    }
}

impl TfEditor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pixel -> plot mapping used for the canvas of rectangle `rect`.
    pub fn plot_map(rect: Rect) -> PlotMap {
        PlotMap::new(rect.left() + PAD, rect.top() + PAD, rect.width() - 2.0 * PAD, rect.height() - 2.0 * PAD)
    }

    /// Show the editor: canvas, preview strip and control row.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        tf: &mut TransferFunction,
        histogram: Option<&Histogram>,
        preview: Option<&TfLut>,
    ) -> TfEditorOutput {
        let mut out = TfEditorOutput::default();
        out.changed |= self.canvas(ui, tf, histogram);
        self.preview_strip(ui, preview);
        self.point_row(ui, tf, &mut out);
        self.controls(ui, tf, &mut out);
        out
    }

    /// The list of the presets, for the main part of the section.
    pub fn show_presets(&self, ui: &mut Ui, tf: &TransferFunction, preset_names: &[&str]) -> Option<TfAction> {
        let mut action = None;
        ui.horizontal(|ui| {
            tip(ui.label("Preset"), "tf.presets");
            let now = if tf.name.is_empty() { "Presets" } else { tf.name.as_str() };
            let combo = egui::ComboBox::from_id_salt("rvox_tf_presets").selected_text(now).show_ui(ui, |ui| {
                for (i, name) in preset_names.iter().enumerate() {
                    if ui.selectable_label(tf.name == *name, *name).clicked() {
                        action = Some(TfAction::PresetChosen(i));
                    }
                }
            });
            tip(combo.response, "tf.presets");
        });
        action
    }

    fn canvas(&mut self, ui: &mut Ui, tf: &mut TransferFunction, histogram: Option<&Histogram>) -> bool {
        let w = ui.available_width();
        if !w.is_finite() || w < 2.0 * PAD + 8.0 {
            self.last_canvas = None;
            return false;
        }
        let (rect, resp) = ui.allocate_exact_size(vec2(w.min(8192.0), CANVAS_HEIGHT), Sense::click_and_drag());
        let resp = tip(resp, "tf.canvas");
        self.last_canvas = Some(rect);
        let map = Self::plot_map(rect);
        let plot = Rect::from_min_size(pos2(map.left, map.top), vec2(map.width, map.height));
        let active = self.active;
        let mut changed = false;

        // keep selection / drag indices valid
        let len = active.curve(tf).points.len();
        if self.selected.is_some_and(|i| i >= len) {
            self.selected = None;
        }
        if self.dragging.is_some_and(|i| i >= len) {
            self.dragging = None;
        }

        // ---- interaction ----
        let hit = |points: &[CurvePoint], p: Pos2| hit_test(points, &map, p.x, p.y, HIT_RADIUS);
        {
            let curve = active.curve_mut(tf);
            self.hovered = resp.hover_pos().and_then(|p| hit(&curve.points, p));
            let pointer = resp.interact_pointer_pos();

            if resp.drag_started_by(egui::PointerButton::Primary) {
                let origin = ui.input(|i| i.pointer.press_origin()).or(pointer);
                self.dragging = origin.and_then(|p| hit(&curve.points, p));
                if let Some(i) = self.dragging {
                    self.selected = Some(i);
                }
                resp.request_focus();
            }
            if resp.dragged_by(egui::PointerButton::Primary)
                && let (Some(i), Some(p)) = (self.dragging, pointer)
            {
                let (x, y) = map.to_curve(p.x, p.y);
                changed |= move_point(&mut curve.points, i, x, y);
            }
            if resp.drag_stopped() {
                self.dragging = None;
            }

            if resp.double_clicked() || resp.secondary_clicked() {
                if let Some(p) = pointer
                    && let Some(i) = hit(&curve.points, p)
                    && delete_point(&mut curve.points, i)
                {
                    changed = true;
                    self.selected = None;
                    self.hovered = None;
                }
                resp.request_focus();
            } else if resp.clicked_by(egui::PointerButton::Primary) {
                resp.request_focus();
                if let Some(p) = pointer {
                    if let Some(i) = hit(&curve.points, p) {
                        self.selected = Some(i);
                    } else {
                        let (x, y) = map.to_curve(p.x, p.y);
                        self.selected = Some(insert_point(&mut curve.points, x, y));
                        changed = true;
                    }
                }
            }

            // keyboard nudging
            if resp.has_focus() {
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        resp.id,
                        egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() },
                    )
                });
                if let Some(i) = self.selected {
                    let step = if ui.input(|s| s.modifiers.shift) { 0.05 } else { 0.005 };
                    let mut d = (0.0, 0.0);
                    ui.input_mut(|s| {
                        if s.consume_key(Modifiers::NONE, Key::ArrowLeft) || s.consume_key(Modifiers::SHIFT, Key::ArrowLeft) {
                            d.0 -= step;
                        }
                        if s.consume_key(Modifiers::NONE, Key::ArrowRight) || s.consume_key(Modifiers::SHIFT, Key::ArrowRight) {
                            d.0 += step;
                        }
                        if s.consume_key(Modifiers::NONE, Key::ArrowUp) || s.consume_key(Modifiers::SHIFT, Key::ArrowUp) {
                            d.1 += step;
                        }
                        if s.consume_key(Modifiers::NONE, Key::ArrowDown) || s.consume_key(Modifiers::SHIFT, Key::ArrowDown) {
                            d.1 -= step;
                        }
                    });
                    if d != (0.0, 0.0) {
                        changed |= nudge_point(&mut curve.points, i, d.0, d.1);
                    }
                }
            }
        }

        // ---- drawing ----
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, Color32::from_gray(24));
        if let Some(h) = histogram {
            draw_histogram_in(&painter, plot, h, self.log_scale, Color32::from_rgb(70, 95, 125), self.window);
        }
        draw_grid(&painter, plot, Color32::from_white_alpha(14));
        let steps = (plot.width() / 2.0).clamp(8.0, 512.0) as usize;
        for ch in Channel::ALL {
            if ch == active {
                continue;
            }
            let c = ch.curve(tf);
            let pts = (0..=steps)
                .map(|k| {
                    let x = k as f32 / steps as f32;
                    let (px, py) = map.to_px(x, eval_curve(&c.points, c.interp, x));
                    pos2(px, py)
                })
                .collect();
            polyline(&painter, pts, Stroke::new(1.0, ch.color().gamma_multiply(0.55)));
        }
        let curve = active.curve(tf);
        let pts = (0..=steps)
            .map(|k| {
                let x = k as f32 / steps as f32;
                let (px, py) = map.to_px(x, eval_curve(&curve.points, curve.interp, x));
                pos2(px, py)
            })
            .collect();
        polyline(&painter, pts, Stroke::new(2.5, active.color()));
        for (i, p) in curve.points.iter().enumerate() {
            let (px, py) = map.to_px(p.x, p.y);
            let c = pos2(px, py);
            let sel = self.selected == Some(i);
            let hov = self.hovered == Some(i) || self.dragging == Some(i);
            let r = if hov { 8.0 } else { 6.0 };
            painter.circle_filled(c, r, if sel { Color32::WHITE } else { active.color() });
            painter.circle_stroke(c, r, Stroke::new(if hov || sel { 2.0 } else { 1.0 }, Color32::BLACK));
        }
        if resp.has_focus() {
            painter.rect_stroke(rect, 3.0, Stroke::new(1.0, Color32::from_white_alpha(60)), egui::StrokeKind::Inside);
        }
        changed
    }

    fn preview_strip(&mut self, ui: &mut Ui, preview: Option<&TfLut>) {
        let (Some(lut), Some(canvas)) = (preview, self.last_canvas) else { return };
        if lut.is_empty() {
            return;
        }
        let map = Self::plot_map(canvas);
        let (rect, strip_resp) = ui.allocate_exact_size(vec2(canvas.width(), STRIP_HEIGHT), Sense::hover());
        tip(strip_resp, "tf.preview");
        let strip = Rect::from_min_size(pos2(map.left, rect.top()), vec2(map.width, STRIP_HEIGHT));
        let painter = ui.painter_at(strip);
        draw_checker(&painter, strip);
        let cols = (strip.width().floor() as usize).clamp(2, 1024);
        let cw = strip.width() / cols as f32;
        for k in 0..cols {
            let t = (k as f32 + 0.5) / cols as f32;
            let [r, g, b, a] = lut.sample(t);
            let a = if a.is_nan() { 0.0 } else { a.clamp(0.0, 1.0) };
            let col = Color32::from_rgba_unmultiplied(to_srgb_u8(r), to_srgb_u8(g), to_srgb_u8(b), (a * 255.0 + 0.5) as u8);
            let x0 = strip.left() + k as f32 * cw;
            painter.rect_filled(Rect::from_min_max(pos2(x0, strip.top()), pos2(x0 + cw + 0.5, strip.bottom())), 0.0, col);
        }
    }

    /// Exact x / y editing of the selected point.
    fn point_row(&mut self, ui: &mut Ui, tf: &mut TransferFunction, out: &mut TfEditorOutput) {
        let active = self.active;
        let sel = self.selected;
        ui.horizontal(|ui| {
            let curve = active.curve_mut(tf);
            match sel.and_then(|i| curve.points.get(i).map(|p| (i, *p))) {
                Some((i, p)) => {
                    let endpoint = is_endpoint(curve.points.len(), i);
                    let (mut x, mut y) = (p.x, p.y);
                    tip(ui.label(format!("Point {}:", i + 1)), "tf.point");
                    ui.label("x");
                    let rx = tip(ui.add_enabled(!endpoint, egui::DragValue::new(&mut x).speed(0.002).range(0.0..=1.0).fixed_decimals(4)), "tf.point");
                    ui.label("y");
                    let ry = tip(ui.add(egui::DragValue::new(&mut y).speed(0.002).range(0.0..=1.0).fixed_decimals(4)), "tf.point");
                    if (rx.changed() || ry.changed()) && move_point(&mut curve.points, i, x, y) {
                        out.changed = true;
                    }
                }
                None => {
                    ui.weak("Click the canvas to add a point; double-click or right-click a handle to delete it.");
                }
            }
        });
    }

    fn controls(&mut self, ui: &mut Ui, tf: &mut TransferFunction, out: &mut TfEditorOutput) {
        ui.horizontal_wrapped(|ui| {
            for ch in Channel::ALL {
                let topic = match ch {
                    Channel::Opacity => "tf.channel.opacity",
                    Channel::Red => "tf.channel.red",
                    Channel::Green => "tf.channel.green",
                    Channel::Blue => "tf.channel.blue",
                    Channel::Luminance => "tf.channel.luminance",
                };
                if tip(ui.selectable_label(self.active == ch, egui::RichText::new(ch.label()).color(ch.color())), topic).clicked() && self.active != ch {
                    self.active = ch;
                    self.selected = None;
                    self.dragging = None;
                }
            }
            ui.separator();
            let curve = self.active.curve_mut(tf);
            let mut smooth = curve.interp == CurveInterp::Smooth;
            if tip(ui.selectable_label(!smooth, "Linear"), "tf.interp.linear").clicked() {
                smooth = false;
            }
            if tip(ui.selectable_label(smooth, "Smooth"), "tf.interp.smooth").clicked() {
                smooth = true;
            }
            let new = if smooth { CurveInterp::Smooth } else { CurveInterp::Linear };
            if new != curve.interp {
                curve.interp = new;
                out.changed = true;
            }
            ui.separator();
            tip(ui.checkbox(&mut self.log_scale, "Log histogram"), "tf.log-histogram");
        });
        ui.horizontal_wrapped(|ui| {
            if tip(ui.button("Load"), "tf.load").clicked() {
                out.action = Some(TfAction::LoadRequested);
            }
            if tip(ui.button("Save"), "tf.save").clicked() {
                out.action = Some(TfAction::SaveRequested);
            }
            if tip(ui.button("Import .tf"), "tf.import").clicked() {
                out.action = Some(TfAction::ImportCtvoxRequested);
            }
            if tip(ui.button("Reset"), "tf.reset").clicked() {
                out.action = Some(TfAction::ResetRequested);
            }
        });
    }
}
