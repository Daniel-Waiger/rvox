//! Step 1, Mask: the histogram of the scan with its limits, the method, what is kept, and what
//! to do with it.

use crate::common::{RunView, hint, run_row, short, warning_box, write_control};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
use rvox_ui_help::tip;

/// How the limits are found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MaskMethod {
    Manual,
    #[default]
    Otsu,
    TwoLevels,
    Triangle,
    Li,
    Yen,
    Clusters,
}

impl MaskMethod {
    pub const ALL: [MaskMethod; 7] = [
        MaskMethod::Manual,
        MaskMethod::Otsu,
        MaskMethod::TwoLevels,
        MaskMethod::Triangle,
        MaskMethod::Li,
        MaskMethod::Yen,
        MaskMethod::Clusters,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MaskMethod::Manual => "Manual",
            MaskMethod::Otsu => "Otsu",
            MaskMethod::TwoLevels => "2 levels",
            MaskMethod::Triangle => "Triangle",
            MaskMethod::Li => "Li",
            MaskMethod::Yen => "Yen",
            MaskMethod::Clusters => "Clusters",
        }
    }
}

/// Which side of the limits is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MaskKeep {
    #[default]
    Above,
    Below,
    Between,
}

/// The two ends of what is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskEnd {
    Lower,
    Upper,
}

/// What the user set.
#[derive(Clone, Debug, PartialEq)]
pub struct MaskState {
    pub method: MaskMethod,
    /// Number of clusters, 2 to 6.
    pub clusters: u8,
    pub keep: MaskKeep,
    /// The limits of the method Manual, raw grey values, both kept.
    pub lower: u32,
    pub upper: u32,
    /// The kept classes of an automatic method, 1 = the darkest.
    pub first_class: u8,
    pub last_class: u8,
    /// Every scan gets the numbers of this one, not the method.
    pub same_numbers: bool,
    /// The bars show the logarithm of the number of voxels.
    pub log: bool,
    /// Objects of fewer voxels are removed; 0 = off.
    pub specks: u32,
    pub fill_holes: bool,
    /// Distance in voxels; 0 = off.
    pub grow: u32,
    /// The limit that the user drags now.
    pub drag: Option<MaskEnd>,
}

impl Default for MaskState {
    fn default() -> Self {
        Self {
            method: MaskMethod::Otsu,
            clusters: 3,
            keep: MaskKeep::Above,
            lower: 0,
            upper: 255,
            first_class: 2,
            last_class: 2,
            same_numbers: false,
            log: false,
            specks: 0,
            fill_holes: false,
            grow: 0,
            drag: None,
        }
    }
}

impl MaskState {
    /// Number of classes that the method makes; 0 for Manual.
    pub fn classes(&self) -> u8 {
        match self.method {
            MaskMethod::Manual => 0,
            MaskMethod::TwoLevels => 3,
            MaskMethod::Clusters => self.clusters.clamp(2, 6),
            _ => 2,
        }
    }

    /// "Between" can be used: Manual, or a method with a class that has neighbours on both sides.
    pub fn can_be_between(&self) -> bool {
        self.classes() != 2
    }

    /// The start choice of classes for the method and the side: the brightest one, the darkest
    /// one, or all between them.
    pub fn choose_classes(&mut self) {
        if !self.can_be_between() && self.keep == MaskKeep::Between {
            self.keep = MaskKeep::Above;
        }
        let n = self.classes().max(2);
        (self.first_class, self.last_class) = match self.keep {
            MaskKeep::Above => (n, n),
            MaskKeep::Below => (1, 1),
            MaskKeep::Between => (2, (n - 1).max(2)),
        };
    }

    /// Bring the classes and the other numbers into their ranges.
    pub fn repair(&mut self) {
        self.clusters = self.clusters.clamp(2, 6);
        self.grow = self.grow.min(64);
        if self.lower > self.upper && self.keep == MaskKeep::Between {
            self.upper = self.lower;
        }
        let n = self.classes();
        if n == 0 {
            return;
        }
        if n == 2 && self.keep == MaskKeep::Between {
            self.choose_classes();
        }
        match self.keep {
            MaskKeep::Above => self.first_class = self.first_class.clamp(2, n),
            MaskKeep::Below => self.last_class = self.last_class.clamp(1, n - 1),
            MaskKeep::Between => {
                self.first_class = self.first_class.clamp(2, n - 1);
                self.last_class = self.last_class.clamp(self.first_class, n - 1);
            }
        }
    }

    fn to_manual(&mut self, range: (u32, u32)) {
        if self.method != MaskMethod::Manual {
            self.method = MaskMethod::Manual;
            (self.lower, self.upper) = range;
        }
    }
}

/// What the program knows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaskView {
    /// Why there is no mask to make now; `None` = ready.
    pub why_not: Option<String>,
    /// Voxels per bar; the bars cover the grey values `from..=to` in equal parts.
    pub bars: Vec<u64>,
    pub from: u32,
    pub to: u32,
    /// Largest possible grey value of the scan.
    pub max_value: u32,
    /// The kept grey values, both included; `None` = nothing.
    pub range: Option<(u32, u32)>,
    /// Kept share of the voxels, 0 to 1.
    pub kept: f64,
    /// The share is that of the plain threshold: the clean-up steps are not in it yet.
    pub kept_is_plain: bool,
    /// The work in the background.
    pub run: Option<RunView>,
    /// A warning about the mask that is shown, for example that the clean-up was not possible.
    pub warning: String,
    /// The mask in use in words; empty without one.
    pub in_use: String,
    /// What is shown is the mask in use already.
    pub same_as_in_use: bool,
    /// The project has a rule and this scan has no mask yet: the rule in words.
    pub offer: String,
    /// The mask in use would change the stored rule, and the project cannot be written.
    pub read_only: bool,
    pub in_3d: bool,
    /// Colour of the kept bars: that of the kept voxels in the pictures.
    pub color: Color32,
    /// A project is open, so that the rule is kept for its scans.
    pub has_project: bool,
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskAction {
    Use,
    Count,
    Clear,
    /// Make the mask of the stored rule of the project.
    MakeAgain,
    Show3d(bool),
    Cancel,
}

/// Height of the bars.
const PLOT_HEIGHT: f32 = 92.0;
/// Room below the bars for the numbers of the axis.
const AXIS_HEIGHT: f32 = 16.0;

/// The value at a place of the axis, as the left edge of a grey value: `from` at 0, `to + 1` at 1.
fn edge_at(view: &MaskView, f: f32) -> f64 {
    let span = f64::from(view.to.saturating_sub(view.from)) + 1.0;
    f64::from(view.from) + f64::from(f.clamp(0.0, 1.0)) * span
}

fn place_of(view: &MaskView, edge: f64) -> f32 {
    let span = f64::from(view.to.saturating_sub(view.from)) + 1.0;
    ((edge - f64::from(view.from)) / span).clamp(0.0, 1.0) as f32
}

/// Height of a bar, 0 to 1. Linear: the highest bar is cut when it is more than five times the
/// second one (the air around a specimen), so that the others can be seen. Then the second one
/// has 80 % of the height.
fn heights(bars: &[u64], log: bool) -> Vec<f32> {
    let mut sorted = bars.to_vec();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    let (first, second) = (sorted.first().copied().unwrap_or(0), sorted.get(1).copied().unwrap_or(0));
    if first == 0 {
        return vec![0.0; bars.len()];
    }
    if log {
        // Height = ln(1 + voxels) / ln(1 + most voxels).
        let top = (first as f64).ln_1p();
        return bars.iter().map(|&n| ((n as f64).ln_1p() / top) as f32).collect();
    }
    let top = if second > 0 && first / second >= 5 { second as f64 * 1.25 } else { first as f64 };
    bars.iter().map(|&n| ((n as f64 / top) as f32).min(1.0)).collect()
}

/// The new limits after `end` was dragged to the place `f` of the axis.
fn dragged(state: &mut MaskState, view: &MaskView, end: MaskEnd, f: f32) {
    let edge = edge_at(view, f).round();
    match end {
        MaskEnd::Lower => {
            state.lower = (edge as u32).min(view.max_value);
            if state.keep == MaskKeep::Between {
                state.lower = state.lower.min(state.upper);
            }
        }
        MaskEnd::Upper => {
            state.upper = ((edge - 1.0).max(0.0) as u32).min(view.max_value);
            if state.keep == MaskKeep::Between {
                state.upper = state.upper.max(state.lower);
            }
        }
    }
}

fn histogram(ui: &mut Ui, view: &MaskView, state: &mut MaskState) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), PLOT_HEIGHT + AXIS_HEIGHT), Sense::click_and_drag());
    let resp = tip(resp, "mask.histogram");
    let plot = Rect::from_min_max(rect.min + vec2(4.0, 6.0), Pos2::new(rect.right() - 4.0, rect.top() + PLOT_HEIGHT));
    let range = view.range.unwrap_or((view.max_value, 0));
    let x_of = |edge: f64| plot.left() + place_of(view, edge) * plot.width();
    let lower = (state.keep != MaskKeep::Below).then(|| x_of(f64::from(range.0)));
    let upper = (state.keep != MaskKeep::Above).then(|| x_of(f64::from(range.1) + 1.0));

    if let Some(p) = resp.interact_pointer_pos() {
        if resp.drag_started() || resp.clicked() {
            state.drag = match (lower, upper) {
                (Some(l), Some(u)) => Some(if (p.x - l).abs() <= (p.x - u).abs() { MaskEnd::Lower } else { MaskEnd::Upper }),
                (Some(_), None) => Some(MaskEnd::Lower),
                _ => Some(MaskEnd::Upper),
            };
            state.to_manual(range);
        }
        if let Some(end) = state.drag {
            dragged(state, view, end, (p.x - plot.left()) / plot.width().max(1.0));
        }
    }
    if !resp.dragged() {
        state.drag = None;
    }
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }

    let p = ui.painter();
    p.rect_filled(plot.expand2(vec2(4.0, 2.0)), 3.0, ui.visuals().extreme_bg_color);
    let n = view.bars.len().max(1);
    for (i, h) in heights(&view.bars, state.log).into_iter().enumerate() {
        // At least one point high where there is a voxel.
        let h = if view.bars[i] > 0 { (h * plot.height()).max(1.0) } else { continue };
        let middle = edge_at(view, (i as f32 + 0.5) / n as f32).floor();
        let kept = view.range.is_some_and(|(a, b)| middle >= f64::from(a) && middle <= f64::from(b));
        let (l, r) = (plot.left() + plot.width() * i as f32 / n as f32, plot.left() + plot.width() * (i + 1) as f32 / n as f32);
        let bar = Rect::from_min_max(Pos2::new(l, plot.bottom() - h), Pos2::new(r.max(l + 1.0), plot.bottom()));
        p.rect_filled(bar, 0.0, if kept { view.color } else { Color32::from_gray(112) });
    }
    for x in [lower, upper].into_iter().flatten() {
        p.line_segment([Pos2::new(x, plot.top() - 2.0), Pos2::new(x, plot.bottom())], Stroke::new(1.5, Color32::WHITE));
        p.circle_filled(Pos2::new(x, plot.top()), 4.0, Color32::WHITE);
    }
    let y = rect.bottom() - AXIS_HEIGHT / 2.0;
    let weak = ui.visuals().weak_text_color();
    p.text(Pos2::new(plot.left(), y), Align2::LEFT_CENTER, view.from, FontId::proportional(10.0), weak);
    p.text(Pos2::new(plot.right(), y), Align2::RIGHT_CENTER, view.to, FontId::proportional(10.0), weak);
}

/// The limits as numbers. A change makes the method Manual.
fn limit_fields(ui: &mut Ui, view: &MaskView, state: &mut MaskState) {
    let range = view.range.unwrap_or((state.lower, state.upper));
    let shown = if state.method == MaskMethod::Manual { (state.lower, state.upper) } else { range };
    ui.horizontal_wrapped(|ui| {
        ui.label("Grey values");
        let field = |ui: &mut Ui, value: u32| {
            let mut v = value;
            let r = tip(ui.add(egui::DragValue::new(&mut v).range(0..=view.max_value)), "mask.limit");
            r.changed().then_some(v)
        };
        if state.keep != MaskKeep::Below {
            ui.label("from");
            if let Some(v) = field(ui, shown.0) {
                state.to_manual(range);
                state.lower = if state.keep == MaskKeep::Between { v.min(state.upper) } else { v };
            }
        }
        if state.keep != MaskKeep::Above {
            ui.label("to");
            if let Some(v) = field(ui, shown.1) {
                state.to_manual(range);
                state.upper = if state.keep == MaskKeep::Between { v.max(state.lower) } else { v };
            }
        }
    });
}

fn method_row(ui: &mut Ui, view: &MaskView, state: &mut MaskState) {
    ui.horizontal(|ui| {
        ui.label("Method");
        let combo = egui::ComboBox::from_id_salt("rvox_mask_method").selected_text(state.method.label()).show_ui(ui, |ui| {
            for m in MaskMethod::ALL {
                if ui.selectable_label(state.method == m, m.label()).clicked() && state.method != m {
                    if m == MaskMethod::Manual {
                        // The numbers of now are the start.
                        state.to_manual(view.range.unwrap_or((state.lower, state.upper)));
                    } else {
                        state.method = m;
                        state.choose_classes();
                    }
                }
            }
        });
        tip(combo.response, "mask.method");
        if state.method == MaskMethod::Clusters
            && tip(ui.add(egui::DragValue::new(&mut state.clusters).range(2..=6).speed(0.05)), "mask.clusters").changed()
        {
            state.choose_classes();
        }
    });
}

/// "0.4 %", "18 %".
pub fn percent_text(share: f64) -> String {
    let p = if share.is_finite() { share.clamp(0.0, 1.0) * 100.0 } else { 0.0 };
    match p {
        0.0 => "0 %".into(),
        p if p < 0.05 => "under 0.1 %".into(),
        p if p < 10.0 => format!("{} %", short(p, 1)),
        p => format!("{p:.0} %"),
    }
}

fn keep_row(ui: &mut Ui, state: &mut MaskState) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Keep");
        for (keep, text) in [(MaskKeep::Above, "Above"), (MaskKeep::Below, "Below"), (MaskKeep::Between, "Between")] {
            let on = keep != MaskKeep::Between || state.can_be_between();
            let r = ui.add_enabled(on, egui::Button::selectable(state.keep == keep, text));
            let why = if on { "" } else { "Off: this method has one limit only. Use Manual, 2 levels or Clusters." };
            if rvox_ui_help::tip_with(r, "mask.keep", why).clicked() && state.keep != keep {
                state.keep = keep;
                state.choose_classes();
                state.repair();
            }
        }
    });
    let n = state.classes();
    if n < 3 {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        let field = |ui: &mut Ui, v: &mut u8, range: std::ops::RangeInclusive<u8>| {
            tip(ui.add(egui::DragValue::new(v).range(range).speed(0.05)), "mask.classes");
        };
        match state.keep {
            MaskKeep::Above => {
                ui.label("Class");
                field(ui, &mut state.first_class, 2..=n);
                ui.label(format!("and brighter, of {n}"));
            }
            MaskKeep::Below => {
                ui.label("Class");
                field(ui, &mut state.last_class, 1..=n - 1);
                ui.label(format!("and darker, of {n}"));
            }
            MaskKeep::Between => {
                ui.label("Class");
                field(ui, &mut state.first_class, 2..=n - 1);
                ui.label("to");
                let first = state.first_class.clamp(2, n - 1);
                field(ui, &mut state.last_class, first..=n - 1);
                ui.label(format!("of {n}"));
            }
        }
    });
}

/// The main part of the step Mask.
pub fn mask_panel(ui: &mut Ui, view: &MaskView, state: &mut MaskState) -> Option<MaskAction> {
    if let Some(why) = &view.why_not {
        hint(ui, why);
        return None;
    }
    let mut action = None;
    if !view.offer.is_empty() {
        warning_box(ui, &format!("The project has a mask rule ({}). This scan has no mask yet.", view.offer));
        if tip(ui.add_enabled(view.run.is_none(), egui::Button::new("Make the mask of the project")), "mask.again").clicked() {
            action = Some(MaskAction::MakeAgain);
        }
    }
    state.repair();
    histogram(ui, view, state);
    limit_fields(ui, view, state);
    method_row(ui, view, state);
    keep_row(ui, state);
    let kept = ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(percent_text(view.kept)).size(20.0).strong());
        ui.label(if view.kept_is_plain { "kept, before the clean-up" } else { "kept" });
    });
    tip(kept.response, "mask.kept");
    ui.horizontal_wrapped(|ui| {
        ui.label("For each scan");
        let manual = state.method == MaskMethod::Manual;
        for (same, text) in [(false, "Method again"), (true, "Same numbers")] {
            let on = !manual || same;
            let r = ui.add_enabled(on, egui::Button::selectable(if manual { same } else { state.same_numbers == same }, text));
            let why = if on { "" } else { "Off: limits that you set by hand are the same numbers for each scan." };
            if rvox_ui_help::tip_with(r, "mask.each", why).clicked() && !manual {
                state.same_numbers = same;
            }
        }
    });
    if let Some(run) = &view.run
        && run_row(ui, run, "mask.cancel")
    {
        action = Some(MaskAction::Cancel);
    }
    if !view.warning.is_empty() {
        warning_box(ui, &view.warning);
    }
    let some = view.range.is_some() && view.kept > 0.0;
    ui.horizontal_wrapped(|ui| {
        let can = some && !view.same_as_in_use;
        if write_control(ui, can, egui::Button::new("Use as mask"), "mask.use").clicked() {
            action = Some(MaskAction::Use);
        }
        if tip(ui.add_enabled(some, egui::Button::new("Count these objects")), "mask.count").clicked() {
            action = Some(MaskAction::Count);
        }
    });
    if !some {
        hint(ui, "Nothing is kept. Move a limit or choose another method.");
    }
    let mut in_3d = view.in_3d;
    if tip(ui.checkbox(&mut in_3d, "Show in 3D"), "mask.show").changed() {
        action = Some(MaskAction::Show3d(in_3d));
    }
    if !view.in_use.is_empty() {
        ui.separator();
        let line = ui.add(egui::Label::new(format!("In use: {}", view.in_use)).wrap());
        tip(line, "mask.state");
        if write_control(ui, true, egui::Button::new("Clear mask"), "mask.clear").clicked() {
            action = Some(MaskAction::Clear);
        }
    }
    let kept_where = if view.has_project { "" } else { "No project is open: the mask is kept until you close the program." };
    if !kept_where.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(kept_where).weak().small()).wrap());
    }
    action
}

/// The fold **Advanced** of the step Mask.
pub fn mask_advanced(ui: &mut Ui, view: &MaskView, state: &mut MaskState) {
    tip(ui.checkbox(&mut state.log, "Log scale"), "mask.log");
    ui.horizontal_wrapped(|ui| {
        ui.label("Remove specks under");
        let field = egui::DragValue::new(&mut state.specks).range(0..=1_000_000_000).speed(1.0).update_while_editing(false);
        tip(ui.add(field), "mask.specks");
        ui.label("voxels");
    });
    tip(ui.checkbox(&mut state.fill_holes, "Fill holes"), "mask.holes");
    ui.horizontal_wrapped(|ui| {
        ui.label("Grow by");
        tip(ui.add(egui::DragValue::new(&mut state.grow).range(0..=64).speed(0.05).update_while_editing(false)), "mask.grow");
        ui.label("voxels");
    });
    if view.kept_is_plain && view.run.is_none() {
        hint(ui, "The clean-up runs when you let go of the control.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> MaskView {
        MaskView { bars: vec![1000, 10, 40, 0], from: 0, to: 255, max_value: 255, range: Some((97, 255)), kept: 0.18, ..Default::default() }
    }

    #[test]
    fn the_axis_goes_there_and_back() {
        let v = view();
        assert_eq!((edge_at(&v, 0.0), edge_at(&v, 1.0), edge_at(&v, 0.5)), (0.0, 256.0, 128.0));
        assert_eq!((place_of(&v, 64.0), place_of(&v, 999.0)), (0.25, 1.0));
        let mut s = MaskState { method: MaskMethod::Manual, keep: MaskKeep::Between, lower: 50, upper: 100, ..Default::default() };
        dragged(&mut s, &v, MaskEnd::Lower, 0.25);
        assert_eq!((s.lower, s.upper), (64, 100));
        // The upper limit is included: its line is at its right edge.
        dragged(&mut s, &v, MaskEnd::Upper, 0.5);
        assert_eq!((s.lower, s.upper), (64, 127));
        dragged(&mut s, &v, MaskEnd::Upper, 0.0);
        assert_eq!((s.lower, s.upper), (64, 64), "the limits do not cross");
        dragged(&mut s, &v, MaskEnd::Lower, 2.0);
        assert_eq!(s.lower, 64);
    }

    #[test]
    fn a_very_high_bar_is_cut() {
        assert_eq!(heights(&[1000, 10, 40, 0], false), [1.0, 0.2, 0.8, 0.0]);
        assert_eq!(heights(&[100, 50], false), [1.0, 0.5]);
        assert_eq!(heights(&[0, 0], false), [0.0, 0.0]);
        let log = heights(&[1000, 10, 0], true);
        assert!(log[0] == 1.0 && log[1] > 0.3 && log[2] == 0.0);
    }

    #[test]
    fn classes_follow_the_method() {
        let mut s = MaskState::default();
        assert!(!s.can_be_between());
        s.method = MaskMethod::Clusters;
        s.clusters = 4;
        s.keep = MaskKeep::Between;
        s.choose_classes();
        assert_eq!((s.first_class, s.last_class), (2, 3));
        s.clusters = 3;
        s.repair();
        assert_eq!((s.first_class, s.last_class), (2, 2));
        s.method = MaskMethod::Otsu;
        s.repair();
        assert_eq!((s.keep, s.first_class), (MaskKeep::Above, 2));
        s.to_manual((97, 255));
        assert_eq!((s.method, s.lower, s.upper), (MaskMethod::Manual, 97, 255));
    }

    #[test]
    fn shares_as_text() {
        assert_eq!([0.0, 0.0001, 0.004, 0.0834, 0.18, 1.0].map(percent_text), ["0 %", "under 0.1 %", "0.4 %", "8.3 %", "18 %", "100 %"]);
    }
}
