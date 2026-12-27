//! The Compare tab: one dot per specimen, the test across the groups, the pairs and the scans.

use crate::common::{AMBER, Icon, hint, icon, mark_line, rgb, short, sideways, swatch, warning_box};
use crate::plot::{PlotGeometry, hit_dot};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
use rvox_stats::{Axis, Dot, GroupSummary, PairResult, TestResult};
use rvox_ui_help::tip;

/// One group and its colour.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CompareGroupView {
    pub name: String,
    pub color: [u8; 3],
}

/// The value of one scan.
///
/// The points of one group must be in the same order as the values of that group, because
/// [`Dot::index`] counts inside the group.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ComparePointView {
    /// Id of the scan.
    pub scan: String,
    /// The name to show.
    pub name: String,
    pub group: usize,
    pub value: f64,
    /// The result is not current (older classifier or other rules).
    pub stale: bool,
    pub reviewed: bool,
    /// For example the classifier of the result, "v3".
    pub note: String,
    /// The user picked the objects of this value by hand: another measurement than a count
    /// of a classifier. Its dot is a diamond.
    pub picked: bool,
}

/// What the program knows.
#[derive(Clone, Debug, PartialEq)]
pub struct CompareView {
    /// Names of the measures to choose from.
    pub measures: Vec<String>,
    /// Names of the factors to group by.
    pub factors: Vec<String>,
    /// Names of the choices of which counts take part.
    pub sources: Vec<String>,
    /// What the value axis shows, for example "Particles per specimen".
    pub value_label: String,
    pub groups: Vec<CompareGroupView>,
    pub points: Vec<ComparePointView>,
    pub summaries: Vec<GroupSummary>,
    pub test: Option<TestResult>,
    pub pairs: Vec<PairResult>,
    pub pair_notes: Vec<String>,
    pub axis: Axis,
    pub dots: Vec<Dot>,
    /// Scans without a value: name and why.
    pub missing: Vec<(String, String)>,
    /// Number of values from results that are not current.
    pub stale: u32,
    /// Number of scans with a draft count, which takes no part.
    pub drafts: u32,
}

impl Default for CompareView {
    fn default() -> Self {
        Self {
            measures: Vec::new(),
            factors: Vec::new(),
            sources: Vec::new(),
            value_label: String::new(),
            groups: Vec::new(),
            points: Vec::new(),
            summaries: Vec::new(),
            test: None,
            pairs: Vec::new(),
            pair_notes: Vec::new(),
            axis: Axis { min: 0.0, max: 1.0, ticks: vec![0.0, 1.0] },
            dots: Vec::new(),
            missing: Vec::new(),
            stale: 0,
            drafts: 0,
        }
    }
}

/// What the user chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct CompareState {
    /// Index into [`CompareView::measures`].
    pub measure: usize,
    /// Index into [`CompareView::factors`].
    pub factor: usize,
    /// Index into [`CompareView::sources`].
    pub source: usize,
    pub reviewed_only: bool,
    pub current_only: bool,
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompareAction {
    /// The measure, the factor or a filter changed: compute the comparison again.
    Changed,
    ExportTable,
    OpenScan(String),
}

/// A p-value with three significant digits: 0.00693, 0.0500, 0.100; very small ones "< 0.0001".
pub fn format_p(p: f64) -> String {
    if !p.is_finite() {
        return "-".into();
    }
    if p < 0.0001 {
        return "< 0.0001".into();
    }
    let p = p.min(1.0);
    // Three digits after the first one that is not zero: for 0.00693 the first digit is in the
    // third place (log10 = -2.16), so five places are printed.
    let places = (2 - p.log10().floor() as i32).clamp(0, 6) as usize;
    format!("{p:.places$}")
}

/// A tick label with as many places as the step between the ticks needs.
pub fn format_tick(v: f64, ticks: &[f64]) -> String {
    let step = ticks.windows(2).map(|w| (w[1] - w[0]).abs()).find(|s| *s > 0.0 && s.is_finite()).unwrap_or(1.0);
    let places = (-step.log10().floor()).clamp(0.0, 9.0) as usize;
    format!("{v:.places$}")
}

/// A value of a scan or a median: up to 2 places.
fn value_text(v: f64) -> String {
    short(v, if v.abs() >= 100.0 { 1 } else { 2 })
}

/// The point that a dot stands for: number [`Dot::index`] among the points of its group. When
/// that does not have the value of the dot (another order), a point of the group with that value.
pub fn point_of_dot(points: &[ComparePointView], dot: &Dot) -> Option<usize> {
    let in_group = || points.iter().enumerate().filter(|(_, p)| p.group == dot.group);
    in_group()
        .nth(dot.index)
        .filter(|(_, p)| p.value == dot.value)
        .or_else(|| in_group().find(|(_, p)| p.value == dot.value))
        .map(|(i, _)| i)
}

fn picker(ui: &mut Ui, label: &str, id: &str, names: &[String], index: &mut usize, topic: &str) -> bool {
    let mut changed = false;
    ui.label(label);
    *index = (*index).min(names.len().saturating_sub(1));
    let now = names.get(*index).map_or("-", String::as_str);
    let combo = egui::ComboBox::from_id_salt(id).selected_text(now).show_ui(ui, |ui| {
        for (i, n) in names.iter().enumerate() {
            changed |= ui.selectable_value(index, i, n).changed();
        }
    });
    tip(combo.response, topic);
    changed
}

fn tool_row(ui: &mut Ui, view: &CompareView, state: &mut CompareState) -> Option<CompareAction> {
    let mut action = None;
    // The two pickers. In a narrow panel each has its own line, so that a name stays with its box.
    let pickers = |ui: &mut Ui, state: &mut CompareState, own_line: bool| {
        let mut measure = |ui: &mut Ui| picker(ui, "Measure", "rvox_compare_measure", &view.measures, &mut state.measure, "compare.measure");
        let a = if own_line { ui.horizontal(&mut measure).inner } else { measure(ui) };
        let mut factor = |ui: &mut Ui| picker(ui, "Group by", "rvox_compare_factor", &view.factors, &mut state.factor, "compare.group-by");
        let b = if own_line { ui.horizontal(&mut factor).inner } else { factor(ui) };
        let mut source = |ui: &mut Ui| picker(ui, "Counts", "rvox_compare_source", &view.sources, &mut state.source, "compare.source");
        let c = if own_line { ui.horizontal(&mut source).inner } else { source(ui) };
        a || b || c
    };
    // The three pickers take one line when it is wide enough; the filters take the next.
    let narrow = ui.available_width() < 720.0;
    let mut changed = if narrow { pickers(ui, state, true) } else { ui.horizontal(|ui| pickers(ui, state, false)).inner };
    ui.horizontal_wrapped(|ui| {
        changed |= tip(ui.checkbox(&mut state.reviewed_only, "Only reviewed counts"), "compare.reviewed").changed();
        changed |= tip(ui.checkbox(&mut state.current_only, "Only current results"), "compare.current").changed();
        if changed {
            action = Some(CompareAction::Changed);
        }
        if tip(ui.add_enabled(!view.points.is_empty(), egui::Button::new("Export table...")), "compare.export").clicked() {
            action = Some(CompareAction::ExportTable);
        }
    });
    action
}

fn warning(ui: &mut Ui, view: &CompareView) {
    if view.stale == 0 {
        return;
    }
    let text = if view.stale == 1 {
        format!("1 of {} values comes from a result that is not current. A hollow dot marks it. Run that scan again before you compare.", view.points.len())
    } else {
        format!("{} of {} values come from results that are not current. Hollow dots mark them. Run those scans again before you compare.", view.stale, view.points.len())
    };
    let r = egui::Frame::new()
        .fill(Color32::from_rgb(58, 46, 18))
        .stroke(Stroke::new(1.0, AMBER))
        .corner_radius(3.0)
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                icon(ui, Icon::Warn);
                ui.add(egui::Label::new(egui::RichText::new(text).color(Color32::from_gray(235))).wrap());
            });
        })
        .response;
    tip(r, "compare.stale");
}

/// The note about counts that are not saved.
fn drafts_note(ui: &mut Ui, view: &CompareView) {
    if view.drafts == 0 {
        return;
    }
    let text = if view.drafts == 1 {
        "1 scan has a draft count that is not saved. Compare does not use it.".to_string()
    } else {
        format!("{} scans have a draft count that is not saved. Compare does not use them.", view.drafts)
    };
    tip(warning_box(ui, &text), "compare.drafts");
}

/// How many of the values were picked by hand, and how many a classifier made.
fn kinds(view: &CompareView) -> (usize, usize) {
    let picked = view.points.iter().filter(|p| p.picked).count();
    (picked, view.points.len() - picked)
}

/// The warning when the values are of both kinds.
fn mixed_warning(ui: &mut Ui, view: &CompareView) {
    let (picked, classified) = kinds(view);
    if picked == 0 || classified == 0 {
        return;
    }
    let text = format!(
        "Mixed counts: {picked} of {} values were picked by hand (diamonds), {classified} were made by a classifier (circles). These are two different measurements, and the test below uses both.",
        view.points.len()
    );
    tip(warning_box(ui, &text), "compare.mixed");
}

/// A dot of the plot or of the legend: a circle for a classifier count, a diamond for a
/// picked one; filled when the result is current, else only its outline.
fn mark(p: &egui::Painter, at: Pos2, radius: f32, color: Color32, back: Color32, picked: bool, stale: bool) {
    let (fill, line) = if stale { (back, Stroke::new(2.0, color)) } else { (color, Stroke::new(1.0, back)) };
    if picked {
        // As wide as the circle is large, so that both can be hit the same way.
        let r = radius * 1.25 - if stale { 1.0 } else { 0.0 };
        let points = vec![at + vec2(0.0, -r), at + vec2(r, 0.0), at + vec2(0.0, r), at + vec2(-r, 0.0)];
        p.add(egui::Shape::convex_polygon(points, fill, line));
    } else {
        p.circle(at, if stale { radius - 1.0 } else { radius }, fill, line);
    }
}

/// Width of the plot area and the labels around it.
const PLOT_HEIGHT: f32 = 270.0;
const AXIS_LEFT: f32 = 46.0;
/// A band this wide has room for the median value beside its line.
const WIDE_BAND: f32 = 170.0;
/// Room right of the plot for the median value of the last group, when the bands are wide.
const MEDIAN_ROOM: f32 = 84.0;
/// Room above the plot for the name of the value axis.
const AXIS_TOP: f32 = 28.0;

fn dot_plot(ui: &mut Ui, view: &CompareView, max_width: f32) -> Option<CompareAction> {
    let groups = view.groups.len().max(1);
    let width = max_width.min(AXIS_LEFT + 200.0 * groups as f32 + MEDIAN_ROOM).max(180.0);
    // Room under the axis: group name, number of specimens, and the median when bands are narrow.
    let wide = (width - AXIS_LEFT - MEDIAN_ROOM) / groups as f32 >= WIDE_BAND;
    let right = if wide { MEDIAN_ROOM } else { 8.0 };
    let below = if wide { 36.0 } else { 62.0 };
    let (area, resp) = ui.allocate_exact_size(vec2(width, PLOT_HEIGHT + AXIS_TOP + below), Sense::click());
    let resp = tip(resp, "compare.plot");
    let rect = Rect::from_min_max(area.min + vec2(AXIS_LEFT, AXIS_TOP), Pos2::new(area.right() - right, area.bottom() - below));
    let g = PlotGeometry::new(rect, view.axis.min, view.axis.max, view.groups.len());
    let visuals = ui.visuals().clone();
    let (ink, weak, back) = (visuals.strong_text_color(), visuals.weak_text_color(), visuals.extreme_bg_color);
    let p = ui.painter_at(area);
    p.rect_filled(area, 3.0, back);
    let small = FontId::proportional(11.0);
    for &t in view.axis.ticks.iter().filter(|t| t.is_finite()) {
        let y = g.y(t);
        p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0, Color32::from_gray(52)));
        p.text(Pos2::new(rect.left() - 5.0, y), Align2::RIGHT_CENTER, format_tick(t, &view.axis.ticks), small.clone(), weak);
    }
    p.text(Pos2::new(area.left() + 6.0, area.top() + 3.0), Align2::LEFT_TOP, &view.value_label, small.clone(), weak);

    for (i, group) in view.groups.iter().enumerate() {
        let x = g.x(i, 0.0);
        let clip = Rect::from_x_y_ranges(x - g.band() / 2.0 + 1.0..=x + g.band() / 2.0 - 1.0, area.y_range());
        let q = p.with_clip_rect(clip.intersect(p.clip_rect()));
        q.text(Pos2::new(x, rect.bottom() + 12.0), Align2::CENTER_CENTER, &group.name, FontId::proportional(12.0), ink);
        let summary = view.summaries.iter().find(|s| s.name == group.name);
        let n = summary.map_or_else(|| view.points.iter().filter(|p| p.group == i).count(), |s| s.n);
        q.text(Pos2::new(x, rect.bottom() + 27.0), Align2::CENTER_CENTER, format!("n = {n}"), small.clone(), weak);
        if let Some(s) = summary.filter(|s| s.median.is_finite()) {
            let y = g.y(s.median);
            let half = (g.band() * 0.28).min(44.0);
            p.line_segment([Pos2::new(x - half, y), Pos2::new(x + half, y)], Stroke::new(2.0, ink));
            if wide {
                p.text(Pos2::new(x + half + 5.0, y), Align2::LEFT_CENTER, format!("median {}", value_text(s.median)), small.clone(), ink);
            } else {
                q.text(Pos2::new(x, rect.bottom() + 41.0), Align2::CENTER_CENTER, "median", small.clone(), weak);
                q.text(Pos2::new(x, rect.bottom() + 53.0), Align2::CENTER_CENTER, value_text(s.median), small.clone(), ink);
            }
        }
    }

    let radius = g.dot_radius();
    let mut centres = Vec::with_capacity(view.dots.len());
    let mut of_dot = Vec::with_capacity(view.dots.len());
    for dot in view.dots.iter().filter(|d| d.value.is_finite()) {
        let Some(group) = view.groups.get(dot.group) else { continue };
        let at = Pos2::new(g.x(dot.group, dot.x_offset), g.y(dot.value));
        let point = point_of_dot(&view.points, dot);
        let color = rgb(group.color);
        let picked = point.is_some_and(|i| view.points[i].picked);
        let stale = point.is_some_and(|i| view.points[i].stale);
        mark(&p, at, radius, color, back, picked, stale);
        centres.push(at);
        of_dot.push(point);
    }

    let pointer = resp.hover_pos().or_else(|| resp.interact_pointer_pos());
    let hit = pointer.and_then(|at| hit_dot(&centres, at, radius + 4.0)).and_then(|k| of_dot[k]);
    let mut action = None;
    if let Some(point) = hit.and_then(|i| view.points.get(i)) {
        if resp.clicked() {
            action = Some(CompareAction::OpenScan(point.scan.clone()));
        }
        let note = if point.stale { " (not current)" } else { "" };
        resp.on_hover_text_at_pointer(format!("{}: {}{note}", point.name, value_text(point.value)));
    }
    action
}

fn legend(ui: &mut Ui, view: &CompareView) {
    let picked = kinds(view).0 > 0;
    let r = ui.horizontal_wrapped(|ui| {
        let ink = ui.visuals().strong_text_color();
        let weak = Color32::from_gray(156);
        let entries = [(0, "current result"), (1, "not current"), (2, "group median"), (3, "picked by hand")];
        for (kind, text) in entries.into_iter().take(if picked { 4 } else { 3 }) {
            let (rect, _) = ui.allocate_exact_size(vec2(14.0, 12.0), Sense::hover());
            match kind {
                0 => {
                    ui.painter().circle_filled(rect.center(), 4.5, weak);
                }
                1 => {
                    ui.painter().circle(rect.center(), 3.5, Color32::TRANSPARENT, Stroke::new(2.0, weak));
                }
                2 => {
                    ui.painter().line_segment([rect.left_center(), rect.right_center()], Stroke::new(2.0, ink));
                }
                _ => mark(ui.painter(), rect.center(), 4.5, weak, Color32::TRANSPARENT, true, false),
            }
            ui.label(egui::RichText::new(text).small());
            ui.add_space(6.0);
        }
    });
    tip(r.response, "compare.legend");
}

fn effect_name(test: &str) -> &'static str {
    if test.starts_with("Mann") { "rank-biserial correlation" } else { "epsilon squared" }
}

fn test_box(ui: &mut Ui, view: &CompareView) {
    let r = ui
        .vertical(|ui| {
            ui.strong("Test across groups");
            let Some(t) = &view.test else {
                hint(ui, "No test: it needs two groups or more with values.");
                return;
            };
            let groups = view.summaries.iter().filter(|s| s.n > 0).count();
            let line = |ui: &mut Ui, name: &str, value: String| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(name);
                    ui.strong(value);
                });
            };
            line(ui, "Test", format!("{}, {groups} groups", t.test));
            let symbol = if t.test.starts_with("Mann") { "U" } else { "H" };
            line(ui, symbol, short(t.statistic, 2));
            line(ui, "p", format!("{} ({})", format_p(t.p), if t.exact { "exact" } else { "approximate" }));
            if let Some(e) = t.effect.filter(|e| e.is_finite()) {
                line(ui, "Effect", format!("{} ({})", short(e, 2), effect_name(t.test)));
            }
            for note in &t.notes {
                ui.add(egui::Label::new(note).wrap());
            }
        })
        .response;
    tip(r, "compare.test");
}

fn pair_table(ui: &mut Ui, view: &CompareView) {
    if view.groups.len() < 3 || view.pairs.is_empty() {
        return;
    }
    tip(ui.strong("Pairs of groups"), "compare.pairs");
    sideways(ui, "rvox_pairs", |ui| {
        egui::Grid::new("rvox_pair_grid").striped(true).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
            for h in ["Group", "Group", "U", "p", "p (Holm)", "kind"] {
                ui.label(egui::RichText::new(h).small().strong());
            }
            ui.end_row();
            for pair in &view.pairs {
                ui.label(&pair.a);
                ui.label(&pair.b);
                ui.label(short(pair.u, 1));
                ui.label(format_p(pair.p));
                ui.label(format_p(pair.p_holm));
                ui.label(if pair.exact { "exact" } else { "approximate" });
                ui.end_row();
            }
        });
    });
    for note in &view.pair_notes {
        ui.add(egui::Label::new(note).wrap());
    }
}

fn scan_rows(ui: &mut Ui, view: &CompareView) -> Option<CompareAction> {
    let mut action = None;
    ui.strong("Scans");
    sideways(ui, "rvox_compare_scans", |ui| {
        egui::Grid::new("rvox_compare_grid").striped(true).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
            for h in ["Scan", "Group", view.value_label.as_str(), "Review", "Result"] {
                ui.label(egui::RichText::new(h).small().strong());
            }
            ui.end_row();
            for point in &view.points {
                if tip(ui.add(egui::Button::selectable(false, &point.name)), "compare.scan").clicked() {
                    action = Some(CompareAction::OpenScan(point.scan.clone()));
                }
                ui.horizontal(|ui| {
                    if let Some(g) = view.groups.get(point.group) {
                        swatch(ui, g.color);
                        ui.label(&g.name);
                    }
                });
                ui.label(value_text(point.value));
                mark_line(ui, if point.reviewed { Icon::Check } else { Icon::Dash }, if point.reviewed { "reviewed" } else { "not yet" });
                let (i, words) = if point.stale { (Icon::Warn, "older") } else { (Icon::Check, "current") };
                let text = if point.note.is_empty() { words.to_string() } else { format!("{}, {words}", point.note) };
                mark_line(ui, i, &text);
                ui.end_row();
            }
        });
    });
    action
}

/// The Compare tab.
pub fn compare_view(ui: &mut Ui, view: &CompareView, state: &mut CompareState) -> Option<CompareAction> {
    let mut action = tool_row(ui, view, state);
    ui.add_space(4.0);
    if view.points.is_empty() {
        // The list under this line says why each scan has no value.
        let text = if state.reviewed_only || state.current_only {
            "No scan has a value with these filters."
        } else if state.measure != 0 {
            "No scan has a value for this measure."
        } else {
            "No values yet. Put the scans in groups and count them; each counted scan gives one dot."
        };
        hint(ui, text);
    } else {
        warning(ui, view);
        mixed_warning(ui, view);
        drafts_note(ui, view);
        ui.add_space(4.0);
        let full = ui.available_width();
        let plot_action = if full >= 860.0 {
            let mut a = None;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    a = dot_plot(ui, view, full - 320.0);
                    legend(ui, view);
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width().min(380.0));
                    test_box(ui, view);
                });
            });
            a
        } else {
            let a = dot_plot(ui, view, full);
            legend(ui, view);
            ui.separator();
            test_box(ui, view);
            a
        };
        action = plot_action.or(action);
        ui.separator();
        pair_table(ui, view);
        ui.add_space(4.0);
        action = scan_rows(ui, view).or(action);
    }
    if !view.missing.is_empty() {
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Scans without a value").weak());
        for (scan, why) in &view.missing {
            ui.add(egui::Label::new(format!("{scan}: {why}")).wrap());
        }
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_formats() {
        assert_eq!(format_p(0.00693), "0.00693");
        assert_eq!(format_p(0.05), "0.0500");
        assert_eq!(format_p(0.1), "0.100");
        assert_eq!(format_p(1.0), "1.00");
        assert_eq!(format_p(1e-9), "< 0.0001");
        assert_eq!(format_p(f64::NAN), "-");
        assert_eq!(format_tick(50.0, &[0.0, 50.0, 100.0]), "50");
        assert_eq!(format_tick(0.4, &[0.0, 0.2, 0.4]), "0.4");
        assert_eq!(format_tick(2.0, &[]), "2");
    }

    #[test]
    fn dots_find_their_points() {
        let p = |scan: &str, group, value| ComparePointView { scan: scan.into(), group, value, ..Default::default() };
        let points = [p("a", 0, 5.0), p("b", 1, 7.0), p("c", 0, 6.0)];
        let dot = |group, index, value| Dot { group, index, x_offset: 0.0, value };
        assert_eq!(point_of_dot(&points, &dot(0, 1, 6.0)), Some(2));
        assert_eq!(point_of_dot(&points, &dot(1, 0, 7.0)), Some(1));
        // Another order: found by the value.
        assert_eq!(point_of_dot(&points, &dot(0, 0, 6.0)), Some(2));
        assert_eq!(point_of_dot(&points, &dot(2, 0, 6.0)), None);
        assert_eq!(point_of_dot(&[], &dot(0, 0, 1.0)), None);
    }
}
