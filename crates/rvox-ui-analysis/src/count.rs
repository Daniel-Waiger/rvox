//! The count panel: the number, where it comes from, the size histogram with the two limits.

use crate::common::{AMBER, Icon, RunView, counted, hint, icon, run_row, short, thousands};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
use rvox_ui_help::tip;

/// One bar of the size histogram: objects with a diameter from `lo_um` to `hi_um`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SizeBin {
    pub lo_um: f64,
    pub hi_um: f64,
    pub count: u32,
}

/// What the program knows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CountView {
    /// Name of the open scan; empty = none.
    pub scan: String,
    /// The count; `None` = nothing was counted yet.
    pub count: Option<u32>,
    pub picked: u32,
    pub found: u32,
    /// Number of clumps and the particles they stand for.
    pub clumps: u32,
    pub in_clumps: u32,
    pub rejected: u32,
    pub to_review: u32,
    pub histogram: Vec<SizeBin>,
    /// How the scan was cut into blocks, in one line.
    pub tiling_line: String,
    /// A segmentation of the classifier exists for this scan.
    pub has_classifier_result: bool,
    pub run: Option<RunView>,
}

/// The size limits that the user sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CountState {
    /// Smallest diameter of one particle, micrometres.
    pub min_um: f64,
    /// Largest diameter of one particle; infinity = no upper limit.
    pub max_um: f64,
    /// The limit that the mouse drags: false = the smallest one.
    pub drag_upper: Option<bool>,
}

impl Default for CountState {
    fn default() -> Self {
        Self { min_um: 0.0, max_um: f64::INFINITY, drag_upper: None }
    }
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CountAction {
    /// The user changed the size limits (sent when the drag ends).
    SetLimits { min_um: f64, max_um: f64 },
    CountFromClassifier,
    SaveResult,
    ExportTable,
    Cancel,
}

/// The layout of the histogram inside a rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct HistogramGeometry {
    /// The diameters at the left and right edge, micrometres.
    pub from_um: f64,
    pub to_um: f64,
    pub rect: Rect,
    /// One rectangle per bin, and whether its middle lies inside the limits.
    pub bars: Vec<(Rect, bool)>,
}

impl HistogramGeometry {
    /// The horizontal position of a diameter.
    ///
    /// `x = left + (d - from) / (to - from) * width`: the share of the way from the first to the
    /// last diameter, turned into pixels. Example: from 10 to 70 µm on 240 px, 40 µm is at 120 px.
    pub fn x_of(&self, um: f64) -> f32 {
        let t = ((um - self.from_um) / (self.to_um - self.from_um)).clamp(0.0, 1.0);
        self.rect.left() + t as f32 * self.rect.width()
    }

    /// The diameter at a horizontal position (the other way round of [`Self::x_of`]).
    pub fn um_of(&self, x: f32) -> f64 {
        let t = if self.rect.width() > 0.0 { f64::from((x - self.rect.left()) / self.rect.width()) } else { 0.0 };
        self.from_um + t.clamp(0.0, 1.0) * (self.to_um - self.from_um)
    }
}

/// Lay out the bars inside `rect`. The axis covers all bins and the two limits, so that both
/// limit lines can be seen. A bar's height is `count / largest count * height of rect`, so the
/// largest bin fills the height; a bin with objects is at least 2 px high. Example: counts 2 and
/// 8 in a rectangle of 80 px give bars of 20 and 80 px.
pub fn histogram_geometry(bins: &[SizeBin], min_um: f64, max_um: f64, rect: Rect) -> HistogramGeometry {
    let good = |b: &&SizeBin| b.lo_um.is_finite() && b.hi_um.is_finite() && b.hi_um >= b.lo_um;
    let mut from = f64::INFINITY;
    let mut to = f64::NEG_INFINITY;
    for b in bins.iter().filter(good) {
        from = from.min(b.lo_um);
        to = to.max(b.hi_um);
    }
    for limit in [min_um, max_um].into_iter().filter(|v| v.is_finite()) {
        from = from.min(limit);
        to = to.max(limit);
    }
    if !from.is_finite() || !to.is_finite() {
        (from, to) = (0.0, 1.0);
    }
    if to - from <= 0.0 {
        to = from + 1.0;
    }
    let mut g = HistogramGeometry { from_um: from, to_um: to, rect, bars: Vec::new() };
    let largest = bins.iter().map(|b| b.count).max().unwrap_or(0).max(1);
    for b in bins.iter().filter(good) {
        let (left, right) = (g.x_of(b.lo_um), g.x_of(b.hi_um));
        let height = if b.count == 0 { 0.0 } else { (b.count as f32 / largest as f32 * rect.height()).max(2.0) };
        let gap = if right - left > 3.0 { 1.0 } else { 0.0 };
        let bar = Rect::from_min_max(Pos2::new(left + gap * 0.5, rect.bottom() - height), Pos2::new((right - gap * 0.5).max(left + gap * 0.5), rect.bottom()));
        let middle = (b.lo_um + b.hi_um) / 2.0;
        g.bars.push((bar, middle >= min_um && middle <= max_um));
    }
    g
}

/// Keep the limits in order: not negative, smallest at most largest.
fn repair_limits(state: &mut CountState) {
    if !state.min_um.is_finite() || state.min_um < 0.0 {
        state.min_um = 0.0;
    }
    if state.max_um.is_nan() || state.max_um < 0.0 {
        state.max_um = f64::INFINITY;
    }
    if state.max_um < state.min_um {
        state.max_um = state.min_um;
    }
}

fn line(ui: &mut Ui, name: &str, value: String) {
    ui.horizontal_top(|ui| {
        let width = (ui.available_width() * 0.4).min(128.0);
        ui.allocate_ui_with_layout(vec2(width, ui.spacing().interact_size.y), egui::Layout::left_to_right(egui::Align::Min), |ui| {
            ui.set_min_width(width);
            ui.add(egui::Label::new(name).wrap());
        });
        ui.add(egui::Label::new(egui::RichText::new(value).strong()).wrap());
    });
}

fn numbers(ui: &mut Ui, view: &CountView) {
    let r = ui
        .scope(|ui| {
            line(ui, "Picked by you", thousands(view.picked.into()));
            line(ui, "Found by the program", thousands(view.found.into()));
            let clumps = format!("In {} {}", view.clumps, if view.clumps == 1 { "clump" } else { "clumps" });
            let in_clumps = if view.clumps == 0 { "0".to_string() } else { format!("{}, from the clump volume", counted(view.in_clumps.into(), "particle", "particles")) };
            line(ui, &clumps, in_clumps);
            line(ui, "Rejected", thousands(view.rejected.into()));
            ui.horizontal(|ui| {
                let width = (ui.available_width() * 0.4).min(128.0);
                ui.allocate_ui_with_layout(vec2(width, ui.spacing().interact_size.y), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(width);
                    ui.label("To review");
                });
                if view.to_review > 0 {
                    icon(ui, Icon::Warn);
                    ui.colored_label(AMBER, counted(view.to_review.into(), "object", "objects"));
                } else {
                    ui.label("none");
                }
            });
        })
        .response;
    tip(r, "count.lines");
}

fn histogram(ui: &mut Ui, view: &CountView, state: &mut CountState) -> Option<CountAction> {
    let mut action = None;
    ui.add(egui::Label::new(egui::RichText::new("Diameter of every object, µm. Amber bars are counted as one particle.").small()).wrap());
    let (area, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(420.0), 96.0), Sense::click_and_drag());
    let resp = tip(resp, "count.histogram");
    let plot = Rect::from_min_max(area.min + vec2(4.0, 4.0), area.max - vec2(4.0, 16.0));
    let g = histogram_geometry(&view.histogram, state.min_um, state.max_um, plot);
    // Where the lines are drawn; an upper limit that is infinite sits at the right edge.
    let xs = [g.x_of(state.min_um), if state.max_um.is_finite() { g.x_of(state.max_um) } else { plot.right() }];
    // Only a drag moves a limit: a plain click must not change the count by accident.
    if resp.drag_started() {
        let at = ui.input(|i| i.pointer.press_origin().or(i.pointer.interact_pos()));
        state.drag_upper = at.map(|p| (p.x - xs[1]).abs() < (p.x - xs[0]).abs() || (xs[0] == xs[1] && p.x > xs[0]));
    }
    if resp.dragged()
        && let (Some(upper), Some(p)) = (state.drag_upper, resp.interact_pointer_pos())
    {
        let um = g.um_of(p.x);
        if upper {
            state.max_um = um.max(state.min_um);
        } else {
            state.min_um = um.min(state.max_um);
        }
    }
    if resp.drag_stopped() {
        state.drag_upper = None;
        action = Some(CountAction::SetLimits { min_um: state.min_um, max_um: state.max_um });
    }
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }

    let p = ui.painter();
    p.rect_filled(area, 3.0, ui.visuals().extreme_bg_color);
    for (bar, inside) in &g.bars {
        p.rect_filled(*bar, 1.0, if *inside { Color32::from_rgb(0xff, 0xb0, 0x20) } else { Color32::from_gray(106) });
    }
    let xs = [g.x_of(state.min_um), if state.max_um.is_finite() { g.x_of(state.max_um) } else { plot.right() }];
    for x in xs {
        p.line_segment([Pos2::new(x, plot.top() - 2.0), Pos2::new(x, plot.bottom())], Stroke::new(1.5, Color32::WHITE));
        p.circle_filled(Pos2::new(x, plot.top()), 3.5, Color32::WHITE);
    }
    let weak = ui.visuals().weak_text_color();
    let y = plot.bottom() + 8.0;
    p.text(Pos2::new(plot.left(), y), Align2::LEFT_CENTER, short(g.from_um, 1), FontId::proportional(10.0), weak);
    p.text(Pos2::new(plot.center().x, y), Align2::CENTER_CENTER, short((g.from_um + g.to_um) / 2.0, 1), FontId::proportional(10.0), weak);
    p.text(Pos2::new(plot.right(), y), Align2::RIGHT_CENTER, short(g.to_um, 1), FontId::proportional(10.0), weak);

    // The same limits as numbers, for an exact value.
    ui.horizontal_wrapped(|ui| {
        ui.label("One particle:");
        let mut min = state.min_um;
        let a = tip(ui.add(egui::DragValue::new(&mut min).range(0.0..=1e9).speed(0.2).max_decimals(1)), "count.limit.min");
        ui.label("to");
        let mut max = if state.max_um.is_finite() { state.max_um } else { g.to_um };
        let b = tip(ui.add(egui::DragValue::new(&mut max).range(0.0..=1e9).speed(0.2).max_decimals(1)), "count.limit.max");
        ui.label("µm");
        if a.changed() {
            state.min_um = min;
        }
        if b.changed() {
            state.max_um = max;
        }
        // Send the new limits when the drag or the typing is over, not for every step.
        if a.drag_stopped() || b.drag_stopped() || (a.changed() && !a.dragged()) || (b.changed() && !b.dragged()) {
            repair_limits(state);
            action = Some(CountAction::SetLimits { min_um: state.min_um, max_um: state.max_um });
        }
    });
    action
}

/// The count section.
pub fn count_panel(ui: &mut Ui, view: &CountView, state: &mut CountState) -> Option<CountAction> {
    let mut action = None;
    repair_limits(state);
    if view.scan.is_empty() {
        hint(ui, "Open a scan to count its objects.");
        return None;
    }
    match view.count {
        Some(n) => {
            let r = ui
                .horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(thousands(n.into())).size(34.0).strong());
                    ui.label(format!("{} on {}", if n == 1 { "particle" } else { "particles" }, view.scan));
                })
                .response;
            tip(r, "count.total");
            numbers(ui, view);
            if view.histogram.iter().all(|b| b.count == 0) {
                hint(ui, "No objects, so there is no size histogram.");
            } else if let Some(a) = histogram(ui, view, state) {
                action = Some(a);
            }
        }
        None => hint(ui, "Nothing counted yet. Pick objects, or count from the classifier result."),
    }
    if !view.tiling_line.is_empty() {
        let line = ui.add(egui::Label::new(egui::RichText::new(&view.tiling_line).small()).wrap());
        tip(line, "count.tiling");
    }
    if let Some(run) = &view.run
        && run_row(ui, run, "count.cancel")
    {
        action = Some(CountAction::Cancel);
    }
    ui.add_space(4.0);
    let idle = view.run.is_none();
    let from = ui.add_enabled(idle && view.has_classifier_result, egui::Button::new("Count from the classifier result"));
    if tip(from, "count.from-classifier").clicked() {
        action = Some(CountAction::CountFromClassifier);
    }
    if !view.has_classifier_result {
        hint(ui, "No classifier result for this scan yet. Train or load a classifier first. Save a trained one to count with it.");
    }
    ui.horizontal_wrapped(|ui| {
        if crate::common::write_control(ui, idle && view.count.is_some(), egui::Button::new("Save result"), "count.save").clicked() {
            action = Some(CountAction::SaveResult);
        }
        if tip(ui.add_enabled(view.count.is_some(), egui::Button::new("Export table...")), "count.export").clicked() {
            action = Some(CountAction::ExportTable);
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bin(lo: f64, hi: f64, count: u32) -> SizeBin {
        SizeBin { lo_um: lo, hi_um: hi, count }
    }

    #[test]
    fn histogram_layout_by_hand() {
        let rect = Rect::from_min_size(Pos2::new(100.0, 0.0), vec2(240.0, 80.0));
        let bins = [bin(10.0, 40.0, 2), bin(40.0, 70.0, 8)];
        let g = histogram_geometry(&bins, 20.0, 50.0, rect);
        assert_eq!((g.from_um, g.to_um), (10.0, 70.0));
        assert_eq!(g.x_of(40.0), 220.0);
        assert_eq!(g.um_of(220.0), 40.0);
        assert_eq!((g.x_of(-5.0), g.x_of(1000.0)), (100.0, 340.0));
        // Heights 2/8 and 8/8 of 80 px.
        assert_eq!(g.bars[0].0.height(), 20.0);
        assert_eq!(g.bars[1].0.height(), 80.0);
        // Middles 25 and 55 against the limits 20..50.
        assert_eq!((g.bars[0].1, g.bars[1].1), (true, false));
        assert_eq!((g.bars[0].0.left(), g.bars[0].0.right()), (100.5, 219.5));
        // A limit outside the bins widens the axis.
        let g = histogram_geometry(&bins, 0.0, 100.0, rect);
        assert_eq!((g.from_um, g.to_um), (0.0, 100.0));
    }

    #[test]
    fn histogram_with_bad_input() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 50.0));
        let g = histogram_geometry(&[], f64::NAN, f64::INFINITY, rect);
        assert_eq!((g.from_um, g.to_um, g.bars.len()), (0.0, 1.0, 0));
        let g = histogram_geometry(&[bin(f64::NAN, 3.0, 4), bin(5.0, 5.0, 1)], 5.0, 5.0, rect);
        assert_eq!(g.bars.len(), 1);
        assert!(g.bars[0].0.is_finite() && g.to_um > g.from_um);
        let mut s = CountState { min_um: f64::NAN, max_um: -1.0, drag_upper: None };
        repair_limits(&mut s);
        assert_eq!((s.min_um, s.max_um), (0.0, f64::INFINITY));
        let mut s = CountState { min_um: 9.0, max_um: 3.0, drag_upper: None };
        repair_limits(&mut s);
        assert_eq!((s.min_um, s.max_um), (9.0, 9.0));
    }
}
