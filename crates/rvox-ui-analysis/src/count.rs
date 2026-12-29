//! The step Count: the number, where it comes from, the histograms with the size and shape limits.

use crate::common::{AMBER, Icon, RunView, counted, hint, icon, run_row, short, thousands};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
use rvox_ui_help::tip;

/// One bar of a histogram: the objects with a value from `lo` to `hi` (a diameter in
/// micrometres, a sphericity or an elongation).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Bin {
    pub lo: f64,
    pub hi: f64,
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
    pub histogram: Vec<Bin>,
    /// The sphericity of every object, and the elongation of every object.
    pub sphericity: Vec<Bin>,
    pub elongation: Vec<Bin>,
    /// The largest elongation of an object. It can lie beyond the end of the histogram; the
    /// last bar then holds it too.
    pub longest: f64,
    /// Objects that the sphericity limit and the elongation limit take out of the count.
    pub out_round: u32,
    pub out_long: u32,
    /// The values that the program starts with: (sphericity, elongation).
    pub shape_start: (f64, f64),
    pub surface: SurfaceView,
    /// The rule for clumps of one-particle size is on; `None` = there are no settings yet.
    pub clump_rule: Option<bool>,
    /// Why the objects cannot be written as a volume; `None` = they can.
    pub volume_blocked: Option<String>,
    /// An export of the object volume that is going.
    pub volume_run: Option<RunView>,
    /// The draft of the open project scan; `None` = nothing to say.
    pub draft: Option<DraftView>,
    /// How the scan was cut into blocks, in one line.
    pub tiling_line: String,
    /// There is a classifier that can count this scan.
    pub has_classifier_result: bool,
    /// Which classifier counts, in one line; empty = none.
    pub classifier_line: String,
    /// The class names of that classifier; empty = no classifier.
    pub classes: Vec<String>,
    /// The class that is counted; `None` = the chosen one is not in the classifier.
    pub class: Option<usize>,
    /// Why no class is counted; empty = nothing to say.
    pub class_warning: String,
    /// The objects on the screen are those of the mask, counted without a classifier.
    pub from_mask: bool,
    /// What the mask does to the next count from the classifier; empty = nothing to say.
    pub mask_line: String,
    /// Colour of the bars that count: the light colour of the step (transparent: light grey).
    pub accent: Color32,
    /// Why the count cannot be stored in a project; `None` = it can.
    pub save_blocked: Option<String>,
    pub run: Option<RunView>,
}

/// The line about the draft of a scan, and what can be done with it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DraftView {
    pub line: String,
    /// "Load draft" is offered.
    pub load: bool,
    /// "Discard draft" is offered.
    pub discard: bool,
    /// Work on the screen is not kept until the user decides: the line shows in the main part.
    pub needs_decision: bool,
}

/// What the surface rule part shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SurfaceView {
    /// Why the rule cannot be used now; `None` = it can.
    pub why_not: Option<String>,
    /// What the rule does with the count that is shown, in one line; empty = nothing to say.
    pub note: String,
    /// The distance that the field starts with, micrometres.
    pub start_um: f64,
}

/// Which objects the surface rule keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SurfaceMode {
    /// No rule: objects at any distance count.
    #[default]
    Off,
    /// Only objects near the specimen.
    Near,
    /// Only objects away from the specimen.
    Away,
}

/// The size and shape limits that the user sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CountState {
    /// Smallest diameter of one particle, micrometres.
    pub min_um: f64,
    /// Largest diameter of one particle; infinity = no upper limit.
    pub max_um: f64,
    /// The size limit that the mouse drags: false = the smallest one.
    pub drag_upper: Option<bool>,
    /// An object of particle size below this sphericity is debris.
    pub min_sphericity: f64,
    /// An object above this elongation is long and thin.
    pub max_elongation: f64,
    /// The mouse drags the line of a shape histogram.
    pub drag_round: Option<bool>,
    pub drag_long: Option<bool>,
    pub surface: SurfaceMode,
    /// The distance of the surface rule, micrometres; 0 = not chosen yet.
    pub surface_um: f64,
    /// "Discard draft" waits for a second click.
    pub confirm_discard: bool,
}

impl Default for CountState {
    fn default() -> Self {
        Self {
            min_um: 0.0,
            max_um: f64::INFINITY,
            drag_upper: None,
            min_sphericity: 0.6,
            max_elongation: 2.5,
            drag_round: None,
            drag_long: None,
            surface: SurfaceMode::Off,
            surface_um: 0.0,
            confirm_discard: false,
        }
    }
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CountAction {
    /// The user changed the size limits (sent when the drag ends).
    SetLimits { min_um: f64, max_um: f64 },
    /// The user changed a shape limit (sent when the drag ends).
    SetShape { min_sphericity: f64, max_elongation: f64 },
    /// The user changed the surface rule; the choice is in [`CountState`].
    SetSurface,
    /// Switch the clump rule on or off.
    SetClumpRule(bool),
    /// Put the draft of the scan on the screen in place of the objects there.
    LoadDraft,
    DiscardDraft,
    CountFromClassifier,
    /// Count the class of this index from now on.
    SetClass(usize),
    SaveResult,
    ExportTable,
    /// Open the window that writes a volume with the object ids.
    ExportVolume,
    CancelVolume,
    Cancel,
}

/// The layout of a histogram inside a rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct HistogramGeometry {
    /// The values at the left and right edge.
    pub from: f64,
    pub to: f64,
    pub rect: Rect,
    /// One rectangle per bin, and whether its middle lies inside the limits.
    pub bars: Vec<(Rect, bool)>,
}

impl HistogramGeometry {
    /// The horizontal position of a value.
    ///
    /// `x = left + (v - from) / (to - from) * width`: the share of the way from the first to the
    /// last value, turned into pixels. Example: from 10 to 70 µm on 240 px, 40 µm is at 120 px.
    pub fn x_of(&self, v: f64) -> f32 {
        let t = ((v - self.from) / (self.to - self.from)).clamp(0.0, 1.0);
        self.rect.left() + t as f32 * self.rect.width()
    }

    /// The value at a horizontal position (the other way round of [`Self::x_of`]).
    pub fn value_of(&self, x: f32) -> f64 {
        let t = if self.rect.width() > 0.0 { f64::from((x - self.rect.left()) / self.rect.width()) } else { 0.0 };
        self.from + t.clamp(0.0, 1.0) * (self.to - self.from)
    }
}

/// Lay out the bars inside `rect`. The axis covers all bins and the two limits, so that both
/// limit lines can be seen (an infinite limit does not widen it: give -infinity or infinity for
/// a side without a limit). A bar's height is `count / largest count * height of rect`, so the
/// largest bin fills the height; a bin with objects is at least 2 px high. Example: counts 2 and
/// 8 in a rectangle of 80 px give bars of 20 and 80 px.
pub fn histogram_geometry(bins: &[Bin], min: f64, max: f64, rect: Rect) -> HistogramGeometry {
    let good = |b: &&Bin| b.lo.is_finite() && b.hi.is_finite() && b.hi >= b.lo;
    let mut from = f64::INFINITY;
    let mut to = f64::NEG_INFINITY;
    for b in bins.iter().filter(good) {
        from = from.min(b.lo);
        to = to.max(b.hi);
    }
    for limit in [min, max].into_iter().filter(|v| v.is_finite()) {
        from = from.min(limit);
        to = to.max(limit);
    }
    if !from.is_finite() || !to.is_finite() {
        (from, to) = (0.0, 1.0);
    }
    if to - from <= 0.0 {
        to = from + 1.0;
    }
    let mut g = HistogramGeometry { from, to, rect, bars: Vec::new() };
    let largest = bins.iter().map(|b| b.count).max().unwrap_or(0).max(1);
    for b in bins.iter().filter(good) {
        let (left, right) = (g.x_of(b.lo), g.x_of(b.hi));
        let height = if b.count == 0 { 0.0 } else { (b.count as f32 / largest as f32 * rect.height()).max(2.0) };
        let gap = if right - left > 3.0 { 1.0 } else { 0.0 };
        let bar = Rect::from_min_max(Pos2::new(left + gap * 0.5, rect.bottom() - height), Pos2::new((right - gap * 0.5).max(left + gap * 0.5), rect.bottom()));
        let middle = (b.lo + b.hi) / 2.0;
        g.bars.push((bar, middle >= min && middle <= max));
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
    // Sphericity lies between 0 and 1; an elongation is 1 or more (infinity = no limit).
    if !state.min_sphericity.is_finite() {
        state.min_sphericity = 0.0;
    }
    state.min_sphericity = state.min_sphericity.clamp(0.0, 1.0);
    if state.max_elongation.is_nan() {
        state.max_elongation = f64::INFINITY;
    }
    state.max_elongation = state.max_elongation.max(1.0);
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

/// The lines of one histogram. `None`: that side has no limit.
struct Limits {
    lower: Option<f64>,
    upper: Option<f64>,
    /// The largest value in the last bar when the axis does not reach it.
    beyond: Option<f64>,
}

/// The bars and limit lines of one histogram. A drag of a line moves that limit (a plain click
/// does not, so that the count cannot change by accident). Returns true when a drag ended.
fn limit_plot(ui: &mut Ui, bins: &[Bin], limits: &mut Limits, drag_upper: &mut Option<bool>, accent: Color32, topic: &str) -> bool {
    let bar_color = if accent == Color32::TRANSPARENT { Color32::from_gray(225) } else { accent };
    let (area, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(420.0), 96.0), Sense::click_and_drag());
    let resp = tip(resp, topic);
    let plot = Rect::from_min_max(area.min + vec2(4.0, 4.0), area.max - vec2(4.0, 16.0));
    let ends = |l: &Limits| (l.lower.unwrap_or(f64::NEG_INFINITY), l.upper.unwrap_or(f64::INFINITY));
    let (lower, upper) = ends(limits);
    let g = histogram_geometry(bins, lower, upper, plot);
    // Where the lines are drawn; an upper limit that is infinite sits at the right edge.
    let x_upper = |g: &HistogramGeometry, u: f64| if u.is_finite() { g.x_of(u) } else { plot.right() };
    if resp.drag_started() {
        let at = ui.input(|i| i.pointer.press_origin().or(i.pointer.interact_pos()));
        *drag_upper = at.map(|p| match (limits.lower, limits.upper) {
            (Some(lo), Some(hi)) => {
                let (a, b) = (g.x_of(lo), x_upper(&g, hi));
                (p.x - b).abs() < (p.x - a).abs() || (a == b && p.x > a)
            }
            (None, _) => true,
            (_, None) => false,
        });
    }
    if resp.dragged()
        && let (Some(upper_one), Some(p)) = (*drag_upper, resp.interact_pointer_pos())
    {
        let v = g.value_of(p.x);
        if upper_one {
            limits.upper = limits.upper.map(|_| v.max(limits.lower.unwrap_or(f64::NEG_INFINITY)));
        } else {
            limits.lower = limits.lower.map(|_| v.min(limits.upper.unwrap_or(f64::INFINITY)));
        }
    }
    let released = resp.drag_stopped();
    if released {
        *drag_upper = None;
    }
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }

    let p = ui.painter();
    p.rect_filled(area, 3.0, ui.visuals().extreme_bg_color);
    // The last bar also holds what is longer than the axis: it is grey when the limit takes
    // some of that out, whatever its middle says.
    let beyond = limits.beyond.filter(|&v| v > g.to);
    let cut = beyond.zip(limits.upper).is_some_and(|(v, upper)| v > upper);
    for (i, (bar, inside)) in g.bars.iter().enumerate() {
        let inside = *inside && !(cut && i + 1 == g.bars.len());
        p.rect_filled(*bar, 1.0, if inside { bar_color } else { Color32::from_gray(106) });
    }
    let lines = [limits.lower.map(|v| g.x_of(v)), limits.upper.map(|v| x_upper(&g, v))];
    for x in lines.into_iter().flatten() {
        p.line_segment([Pos2::new(x, plot.top() - 2.0), Pos2::new(x, plot.bottom())], Stroke::new(1.5, Color32::WHITE));
        p.circle_filled(Pos2::new(x, plot.top()), 3.5, Color32::WHITE);
    }
    let weak = ui.visuals().weak_text_color();
    let y = plot.bottom() + 8.0;
    // Two places: a sphericity axis from 0 to 1 needs them.
    p.text(Pos2::new(plot.left(), y), Align2::LEFT_CENTER, short(g.from, 2), FontId::proportional(10.0), weak);
    p.text(Pos2::new(plot.center().x, y), Align2::CENTER_CENTER, short((g.from + g.to) / 2.0, 2), FontId::proportional(10.0), weak);
    let end = if beyond.is_some() { format!("{} and more", short(g.to, 2)) } else { short(g.to, 2) };
    p.text(Pos2::new(plot.right(), y), Align2::RIGHT_CENTER, end, FontId::proportional(10.0), weak);
    released
}

/// A field for a typed limit. It takes the number when the typing is over (Enter, or the focus
/// leaves), not after each key: [`repair_limits`] would change the first digits of "300" and the
/// field would go on from the changed number.
fn limit_field(value: &mut f64, range: std::ops::RangeInclusive<f64>) -> egui::DragValue<'_> {
    egui::DragValue::new(value).range(range).update_while_editing(false)
}

/// True when a number field was changed and the change is complete (not in the middle of a
/// drag).
fn committed(r: &egui::Response) -> bool {
    r.drag_stopped() || (r.changed() && !r.dragged())
}

fn histogram(ui: &mut Ui, view: &CountView, state: &mut CountState) -> Option<CountAction> {
    let mut action = None;
    ui.add(egui::Label::new(egui::RichText::new("Diameter of every object, µm. The bright bars are counted as one particle.").small()).wrap());
    let mut limits = Limits { lower: Some(state.min_um), upper: Some(state.max_um), beyond: None };
    let released = limit_plot(ui, &view.histogram, &mut limits, &mut state.drag_upper, view.accent, "count.histogram");
    (state.min_um, state.max_um) = (limits.lower.unwrap_or(0.0), limits.upper.unwrap_or(f64::INFINITY));
    if released {
        action = Some(CountAction::SetLimits { min_um: state.min_um, max_um: state.max_um });
    }

    // The same limits as numbers, for an exact value.
    let right_edge = view.histogram.iter().map(|b| b.hi).filter(|h| h.is_finite()).fold(state.min_um, f64::max);
    ui.horizontal_wrapped(|ui| {
        ui.label("One particle:");
        let mut min = state.min_um;
        let a = tip(ui.add(limit_field(&mut min, 0.0..=1e9).speed(0.2).max_decimals(1)), "count.limit.min");
        ui.label("to");
        let mut max = if state.max_um.is_finite() { state.max_um } else { right_edge };
        let b = tip(ui.add(limit_field(&mut max, 0.0..=1e9).speed(0.2).max_decimals(1)), "count.limit.max");
        ui.label("µm");
        if a.changed() {
            state.min_um = min;
        }
        if b.changed() {
            state.max_um = max;
        }
        // Send the new limits when the drag or the typing is over, not for every step.
        if committed(&a) || committed(&b) {
            repair_limits(state);
            action = Some(CountAction::SetLimits { min_um: state.min_um, max_um: state.max_um });
        }
    });
    action
}

/// The two shape limits with the distribution of the objects for each, folded.
fn shape(ui: &mut Ui, view: &CountView, state: &mut CountState) -> Option<CountAction> {
    let mut action = None;
    let long = if state.max_elongation.is_finite() { short(state.max_elongation, 2) } else { "any".into() };
    let title = format!("Shape limits: round {}, long {long}", short(state.min_sphericity, 2));
    let header = egui::CollapsingHeader::new(title).id_salt("count_shape").show(ui, |ui| {
        let note = "These limits act on the objects that the program found. An object that you picked or decided about stays as you made it.";
        ui.add(egui::Label::new(egui::RichText::new(note).small()).wrap());
        let changed = |state: &mut CountState| {
            repair_limits(state);
            Some(CountAction::SetShape { min_sphericity: state.min_sphericity, max_elongation: state.max_elongation })
        };

        ui.add_space(4.0);
        ui.add(egui::Label::new(egui::RichText::new("Sphericity of every object (1 = ball).").small()).wrap());
        let mut limits = Limits { lower: Some(state.min_sphericity), upper: None, beyond: None };
        let released = limit_plot(ui, &view.sphericity, &mut limits, &mut state.drag_round, view.accent, "count.shape.sphericity.plot");
        state.min_sphericity = limits.lower.unwrap_or(0.0);
        if released {
            action = changed(state);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("sphericity at least");
            let r = ui.add(limit_field(&mut state.min_sphericity, 0.0..=1.0).speed(0.005).max_decimals(2));
            if committed(&tip(r, "count.shape.sphericity")) {
                action = changed(state);
            }
            ui.label(egui::RichText::new(format!("{} out", thousands(view.out_round.into()))).weak());
        });

        ui.add_space(4.0);
        ui.add(egui::Label::new(egui::RichText::new("Elongation of every object (1 = as long as wide).").small()).wrap());
        let mut limits = Limits { lower: None, upper: Some(state.max_elongation), beyond: Some(view.longest) };
        let released = limit_plot(ui, &view.elongation, &mut limits, &mut state.drag_long, view.accent, "count.shape.elongation.plot");
        state.max_elongation = limits.upper.unwrap_or(f64::INFINITY);
        if released {
            action = changed(state);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("elongation at most");
            let mut value = if state.max_elongation.is_finite() { state.max_elongation } else { 100.0 };
            let r = ui.add(limit_field(&mut value, 1.0..=100.0).speed(0.02).max_decimals(2));
            if r.changed() {
                state.max_elongation = value;
            }
            if committed(&tip(r, "count.shape.elongation")) {
                action = changed(state);
            }
            ui.label(egui::RichText::new(format!("{} out", thousands(view.out_long.into()))).weak());
        });

        let (round, long) = view.shape_start;
        let at_start = state.min_sphericity == round && state.max_elongation == long;
        if tip(ui.add_enabled(!at_start, egui::Button::new("Use the start values")), "count.shape.reset").clicked() {
            (state.min_sphericity, state.max_elongation) = (round, long);
            action = changed(state);
        }
    });
    tip(header.header_response, "count.shape");
    action
}

/// The surface rule, folded: which objects count by their distance to the specimen.
fn surface(ui: &mut Ui, view: &CountView, state: &mut CountState) -> Option<CountAction> {
    let mut action = None;
    if !(state.surface_um.is_finite() && state.surface_um > 0.0) {
        state.surface_um = if view.surface.start_um.is_finite() { view.surface.start_um.max(0.0) } else { 0.0 };
    }
    let title = match state.surface {
        _ if view.surface.why_not.is_some() => "Surface rule: off".to_string(),
        SurfaceMode::Off => "Surface rule: off".to_string(),
        SurfaceMode::Near => format!("Surface rule: near, {} µm", short(state.surface_um, 1)),
        SurfaceMode::Away => format!("Surface rule: away, {} µm", short(state.surface_um, 1)),
    };
    let header = egui::CollapsingHeader::new(title).id_salt("count_surface").show(ui, |ui| {
        if let Some(why) = &view.surface.why_not {
            hint(ui, why);
        }
        ui.add_enabled_ui(view.surface.why_not.is_none(), |ui| {
            let before = state.surface;
            for (mode, text) in [
                (SurfaceMode::Off, "All objects"),
                (SurfaceMode::Near, "Only objects near the specimen"),
                (SurfaceMode::Away, "Only objects away from the specimen"),
            ] {
                tip(ui.radio_value(&mut state.surface, mode, text), "count.surface.mode");
            }
            let mut changed = state.surface != before;
            ui.horizontal_wrapped(|ui| {
                ui.label("distance");
                // Not while typing: each value makes the objects again, and "15" must not be
                // taken as "1" first.
                let field = egui::DragValue::new(&mut state.surface_um)
                    .range(0.0..=1e9)
                    .speed(0.5)
                    .max_decimals(1)
                    .suffix(" µm")
                    .update_while_editing(false);
                let r = tip(ui.add_enabled(state.surface != SurfaceMode::Off, field), "count.surface.distance");
                changed |= committed(&r);
            });
            if changed {
                action = Some(CountAction::SetSurface);
            }
        });
        if !view.surface.note.is_empty() {
            ui.add(egui::Label::new(egui::RichText::new(&view.surface.note).small()).wrap());
        }
    });
    tip(header.header_response, "count.surface");
    action
}

/// The line about the draft of the scan, with its buttons.
fn draft(ui: &mut Ui, view: &DraftView, state: &mut CountState) -> Option<CountAction> {
    let mut action = None;
    tip(rvox_ui_help::warn_line(ui, &view.line), "count.draft");
    if !view.discard {
        state.confirm_discard = false;
    }
    ui.horizontal_wrapped(|ui| {
        if view.load && tip(ui.button("Load draft"), "count.draft.load").clicked() {
            action = Some(CountAction::LoadDraft);
        }
        if view.discard && state.confirm_discard {
            ui.label("Discard the draft?");
            if tip(ui.button("Yes"), "count.draft.discard").clicked() {
                state.confirm_discard = false;
                action = Some(CountAction::DiscardDraft);
            }
            if tip(ui.button("No"), "count.draft.discard").clicked() {
                state.confirm_discard = false;
            }
        } else if view.discard && tip(ui.button("Discard draft"), "count.draft.discard").clicked() {
            state.confirm_discard = true;
        }
    });
    action
}

/// Why the controls that need classes are off.
pub const MASK_REASON: &str = "Off: the objects come from the mask, and a mask has no classes.";

/// The row "Count the class", shown when there is a classifier. Gives the class that the user
/// chose.
fn class_choice(ui: &mut Ui, view: &CountView, idle: bool) -> Option<usize> {
    if view.classes.is_empty() {
        if view.from_mask {
            ui.horizontal(|ui| {
                ui.label("Count the class");
                let r = ui.add_enabled(false, egui::Button::new("the mask"));
                rvox_ui_help::tip_with(r, "count.class", MASK_REASON);
            });
        }
        return None;
    }
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.label("Count the class");
        ui.add_enabled_ui(idle, |ui| {
            let now = view.class.and_then(|i| view.classes.get(i)).map_or("(choose)", String::as_str);
            let combo = egui::ComboBox::from_id_salt("rvox_count_class").selected_text(now).show_ui(ui, |ui| {
                for (i, name) in view.classes.iter().enumerate() {
                    if ui.selectable_label(view.class == Some(i), name).clicked() && view.class != Some(i) {
                        picked = Some(i);
                    }
                }
            });
            tip(combo.response, "count.class");
        });
    });
    if !view.class_warning.is_empty() {
        rvox_ui_help::warn_line(ui, &view.class_warning);
    }
    picked
}

/// The main part of the step Count: the number, the size limits, the class, count and save.
pub fn count_panel(ui: &mut Ui, view: &CountView, state: &mut CountState) -> Option<CountAction> {
    let mut action = None;
    repair_limits(state);
    if view.scan.is_empty() {
        hint(ui, "Open a scan to count its objects.");
        return None;
    }
    // A draft that waits for a decision; the line about a draft that is only kept is in the fold.
    if let Some(d) = view.draft.as_ref().filter(|d| d.needs_decision)
        && let Some(a) = draft(ui, d, state)
    {
        action = Some(a);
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
        None => hint(ui, "Nothing counted yet. Count from the classifier result, count the objects of a mask in step 1, or pick objects by hand."),
    }
    if let Some(run) = &view.run
        && run_row(ui, run, "count.cancel")
    {
        action = Some(CountAction::Cancel);
    }
    ui.add_space(4.0);
    let idle = view.run.is_none();
    if let Some(i) = class_choice(ui, view, idle) {
        action = Some(CountAction::SetClass(i));
    }
    let can_count = view.has_classifier_result && (view.classes.is_empty() || view.class.is_some());
    let from = ui.add_enabled(idle && can_count, egui::Button::new("Count from the classifier result"));
    if tip(from, "count.from-classifier").clicked() {
        action = Some(CountAction::CountFromClassifier);
    }
    if !view.has_classifier_result {
        if !view.from_mask {
            hint(ui, "No classifier yet. Train one in step 2, open a project that has one, or pick objects by hand.");
        }
    } else if !view.classifier_line.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(&view.classifier_line).small()).wrap());
    }
    if !view.mask_line.is_empty() {
        let line = ui.add(egui::Label::new(egui::RichText::new(&view.mask_line).small()).wrap());
        tip(line, "count.mask");
    }
    ui.horizontal_wrapped(|ui| {
        let can_save = idle && view.count.is_some() && view.save_blocked.is_none();
        if crate::common::write_control(ui, can_save, egui::Button::new("Save result"), "count.save").clicked() {
            action = Some(CountAction::SaveResult);
        }
        if tip(ui.add_enabled(view.count.is_some(), egui::Button::new("Export table...")), "count.export").clicked() {
            action = Some(CountAction::ExportTable);
        }
    });
    if let Some(run) = &view.volume_run
        && run_row(ui, run, "count.export.volume.cancel")
    {
        action = Some(CountAction::CancelVolume);
    }
    if let Some(why) = &view.save_blocked {
        ui.add(egui::Label::new(egui::RichText::new(why).small()).wrap());
    }
    action
}

/// The fold **Advanced** of the step Count: the shape limits, the surface rule, the clump rule, the
/// draft that the program keeps, and the export of the objects as a volume.
pub fn count_advanced(ui: &mut Ui, view: &CountView, state: &mut CountState) -> Option<CountAction> {
    let mut action = None;
    repair_limits(state);
    if view.scan.is_empty() {
        return None;
    }
    if view.count.is_some()
        && view.histogram.iter().any(|b| b.count > 0)
        && let Some(a) = shape(ui, view, state)
    {
        action = Some(a);
    }
    // Also before a count: the rules then act on the next one.
    if let Some(a) = surface(ui, view, state) {
        action = Some(a);
    }
    let mut on = view.clump_rule.unwrap_or(true);
    let text = "Clump rule: over 1.6 times the usual volume";
    if tip(ui.add_enabled(view.clump_rule.is_some(), egui::Checkbox::new(&mut on, text)), "count.clump-rule").changed() {
        action = Some(CountAction::SetClumpRule(on));
    }
    if let Some(d) = view.draft.as_ref().filter(|d| !d.needs_decision)
        && let Some(a) = draft(ui, d, state)
    {
        action = Some(a);
    }
    if !view.tiling_line.is_empty() {
        let line = ui.add(egui::Label::new(egui::RichText::new(&view.tiling_line).small()).wrap());
        tip(line, "count.tiling");
    }
    let volume = view.run.is_none() && view.count.is_some() && view.volume_blocked.is_none() && view.volume_run.is_none();
    if tip(ui.add_enabled(volume, egui::Button::new("Export object volume...")), "count.export.volume").clicked() {
        action = Some(CountAction::ExportVolume);
    }
    if let Some(why) = view.volume_blocked.as_ref().filter(|_| view.count.is_some()) {
        ui.add(egui::Label::new(egui::RichText::new(why).small()).wrap());
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bin(lo: f64, hi: f64, count: u32) -> Bin {
        Bin { lo, hi, count }
    }

    #[test]
    fn histogram_layout_by_hand() {
        let rect = Rect::from_min_size(Pos2::new(100.0, 0.0), vec2(240.0, 80.0));
        let bins = [bin(10.0, 40.0, 2), bin(40.0, 70.0, 8)];
        let g = histogram_geometry(&bins, 20.0, 50.0, rect);
        assert_eq!((g.from, g.to), (10.0, 70.0));
        assert_eq!(g.x_of(40.0), 220.0);
        assert_eq!(g.value_of(220.0), 40.0);
        assert_eq!((g.x_of(-5.0), g.x_of(1000.0)), (100.0, 340.0));
        // Heights 2/8 and 8/8 of 80 px.
        assert_eq!(g.bars[0].0.height(), 20.0);
        assert_eq!(g.bars[1].0.height(), 80.0);
        // Middles 25 and 55 against the limits 20..50.
        assert_eq!((g.bars[0].1, g.bars[1].1), (true, false));
        assert_eq!((g.bars[0].0.left(), g.bars[0].0.right()), (100.5, 219.5));
        // A limit outside the bins widens the axis.
        let g = histogram_geometry(&bins, 0.0, 100.0, rect);
        assert_eq!((g.from, g.to), (0.0, 100.0));
        // A side without a limit does not widen the axis and takes no bar out.
        let g = histogram_geometry(&bins, f64::NEG_INFINITY, 30.0, rect);
        assert_eq!((g.from, g.to, g.bars[0].1, g.bars[1].1), (10.0, 70.0, true, false));
    }

    #[test]
    fn histogram_with_bad_input() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 50.0));
        let g = histogram_geometry(&[], f64::NAN, f64::INFINITY, rect);
        assert_eq!((g.from, g.to, g.bars.len()), (0.0, 1.0, 0));
        let g = histogram_geometry(&[bin(f64::NAN, 3.0, 4), bin(5.0, 5.0, 1)], 5.0, 5.0, rect);
        assert_eq!(g.bars.len(), 1);
        assert!(g.bars[0].0.is_finite() && g.to > g.from);
        let mut s = CountState { min_um: f64::NAN, max_um: -1.0, ..Default::default() };
        repair_limits(&mut s);
        assert_eq!((s.min_um, s.max_um), (0.0, f64::INFINITY));
        let mut s = CountState { min_um: 9.0, max_um: 3.0, ..Default::default() };
        repair_limits(&mut s);
        assert_eq!((s.min_um, s.max_um), (9.0, 9.0));
        let mut s = CountState { min_sphericity: 1.7, max_elongation: 0.2, ..Default::default() };
        repair_limits(&mut s);
        assert_eq!((s.min_sphericity, s.max_elongation), (1.0, 1.0));
        s.min_sphericity = f64::NAN;
        s.max_elongation = f64::NAN;
        repair_limits(&mut s);
        assert_eq!((s.min_sphericity, s.max_elongation), (0.0, f64::INFINITY));
    }
}
