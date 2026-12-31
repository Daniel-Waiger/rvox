//! Compare groups: the Compare tab with the dot plot, the test and the table.
//!
//! The numbers come from [`rvox_workspace::Workspace::compare`] and the drawing is
//! [`rvox_ui_analysis::compare_view`]. The comparison reads the result files of every scan, so
//! it runs in a thread: it starts when the tab is shown and again when the project, the
//! measure, the factor or a filter changed. The old numbers stay on screen until then.
//!
//! A count that was picked by hand and a count of a classifier are two different
//! measurements. "Counts" says which of them take part ([`CountSource`]); in the mixed
//! choice every dot, row and exported line says how its value was made.
//!
//! For tours: `RVOX_COMPARE_DEMO=<folder>` opens that project when none is open
//! (`<folder>` can be the output folder of the example `make_analysis_demo`).

use super::super::RvoxApp;
use crate::sections::{StepLine, StepState};
use rvox_project::{MASK_NAME, PICKS_NAME};
use rvox_ui_analysis::{CompareAction, CompareGroupView, ComparePointView, CompareState, CompareView, compare_view};
use rvox_ui_help::tip;
use rvox_workspace::{CompareOptions, Comparison, CountSource, Metric, Workspace, comparison_csv};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// The colours of the groups, in the level order of the factor. Neighbours differ in lightness
/// (middle, light, darker), so that they can be told apart without seeing colour. All are
/// light enough for the dark background of the plot. The hues are in the order of the group
/// marks of the project tree.
pub(in crate::app) const GROUP_COLORS: [[u8; 3]; 8] = [
    [230, 159, 0],   // orange
    [165, 220, 255], // light blue
    [0, 140, 100],   // dark green
    [245, 235, 90],  // light yellow
    [60, 130, 220],  // blue
    [213, 94, 0],    // vermilion
    [240, 175, 215], // light pink
    [150, 150, 150], // grey
];

const NO_PROJECT: &str = "Open or create a project to compare groups.";

/// State of the comparison screen.
#[derive(Default)]
pub(in crate::app) struct Screen {
    /// The measure and the filters that the user chose. The factor follows `Analysis::factor`.
    state: CompareState,
    /// Which counts take part, when the user chose it; else [`Workspace::default_source`].
    source: Option<CountSource>,
    /// The project that `source` was chosen for.
    source_of: PathBuf,
    /// What the running or finished computation was asked for.
    asked: Option<Request>,
    running: Option<Receiver<Result<Computed, String>>>,
    /// The newest finished computation; it stays on screen while the next one runs.
    shown: Option<Result<Computed, String>>,
    /// The save dialog of "Export table...". It gives the file written, or None when closed.
    export: Option<Receiver<Result<Option<PathBuf>, String>>>,
    demo_tried: bool,
}

/// Everything that decides the numbers. A new computation starts when it changes.
#[derive(Clone, Debug, PartialEq)]
struct Request {
    folder: PathBuf,
    changes: u64,
    metric: Metric,
    factor: String,
    source: CountSource,
    reviewed_only: bool,
    current_only: bool,
    /// Name and version of the classifier in use.
    classifier: Option<(String, u32)>,
    /// The text of the counting settings in force; None when there are none.
    rules: Option<String>,
    /// The text of the rule of the mask in force; empty without one.
    mask: String,
}

/// One finished comparison.
struct Computed {
    view: CompareView,
    comparison: Comparison,
    /// "Where the numbers come from", one plain line each. Also written into exported tables.
    provenance: Vec<String>,
}

/// Once per frame.
pub(in crate::app) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    open_demo(app);
    let screen = &mut app.analysis.compare;
    if let Some(rx) = &screen.running {
        match rx.try_recv() {
            Ok(done) => {
                screen.shown = Some(done);
                screen.running = None;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
            Err(TryRecvError::Disconnected) => {
                screen.shown = Some(Err("the work stopped early".to_string()));
                screen.running = None;
            }
        }
    }
    if let Some(rx) = &screen.export {
        match rx.try_recv() {
            Ok(done) => {
                screen.export = None;
                match done {
                    Ok(Some(file)) => app.state.info(format!("Saved the comparison to {}", file.display())),
                    Ok(None) => {}
                    Err(e) => app.state.error(format!("The table was not saved: {e}")),
                }
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
            Err(TryRecvError::Disconnected) => screen.export = None,
        }
    }
}

/// Debug for tours: open the project of `RVOX_COMPARE_DEMO`, once, when none is open.
fn open_demo(app: &mut RvoxApp) {
    if std::mem::replace(&mut app.analysis.compare.demo_tried, true) || app.analysis.workspace.is_some() {
        return;
    }
    let Some(mut folder) = std::env::var_os("RVOX_COMPARE_DEMO").map(PathBuf::from) else { return };
    if !folder.join("project.json").is_file() {
        folder.push("demo.rvoxproj");
    }
    // As any other way to open a project: with the lock.
    super::project::open_project_folder(app, &folder);
}

/// The factor that groups the scans: the shared one, or the first of the project when the
/// project has no factor of that name.
fn effective_factor(shared: &str, factors: &[String]) -> String {
    match factors.iter().any(|f| f == shared) {
        true => shared.to_string(),
        false => factors.first().cloned().unwrap_or_else(|| shared.to_string()),
    }
}

fn factor_names(w: &Workspace) -> Vec<String> {
    w.store().project().factors.iter().map(|f| f.name.clone()).collect()
}

/// Start a computation when what the screen shows is out of date. Called where the Compare tab
/// is drawn, so nothing is computed while another tab is shown.
fn refresh(app: &mut RvoxApp, ctx: &egui::Context) {
    let analysis = &mut app.analysis;
    let Some(w) = &analysis.workspace else {
        analysis.compare.asked = None;
        analysis.compare.running = None;
        analysis.compare.shown = None;
        return;
    };
    let source = effective_source(&mut analysis.compare, w, analysis.classifier.is_some());
    let request = Request {
        folder: w.store().folder().to_path_buf(),
        changes: analysis.changes,
        metric: Metric::ALL[analysis.compare.state.measure.min(Metric::ALL.len() - 1)],
        factor: effective_factor(&analysis.factor, &factor_names(w)),
        source,
        reviewed_only: analysis.compare.state.reviewed_only,
        current_only: analysis.compare.state.current_only,
        classifier: analysis.classifier.as_ref().map(|(r, _)| (r.name.clone(), r.version)),
        rules: analysis.settings.as_ref().map(|s| s.text()),
        mask: analysis.mask_text(),
    };
    let screen = &mut analysis.compare;
    if screen.asked.as_ref() == Some(&request) {
        return;
    }
    // The numbers of another project must not stay on screen.
    if screen.asked.as_ref().is_some_and(|a| a.folder != request.folder) {
        screen.shown = None;
    }
    screen.asked = Some(request.clone());
    let (tx, rx) = channel();
    screen.running = Some(rx);
    let ctx = ctx.clone();
    // The thread reads the project from disk: every screen saves it right after a change.
    std::thread::spawn(move || {
        let job = rvox_session::Job::start(format!("compare, project {}", request.folder.display()));
        let done = Workspace::open_read_only(&request.folder).map(|w| compute(&w, &request)).map_err(|e| e.to_string());
        job.result(&done);
        let _ = tx.send(done);
        ctx.request_repaint();
    });
}

/// The counts that take part: the user's choice for this project, else the start value.
fn effective_source(screen: &mut Screen, w: &Workspace, classifier_in_use: bool) -> CountSource {
    if screen.source_of != w.store().folder() {
        screen.source_of = w.store().folder().to_path_buf();
        screen.source = None;
    }
    screen.source.unwrap_or_else(|| w.default_source(classifier_in_use))
}

fn source_index(source: CountSource) -> usize {
    CountSource::ALL.iter().position(|&s| s == source).unwrap_or(0)
}

/// The rules text of the newest result (of `classifier`, when given), from its
/// `provenance.json`. Used when no counting settings are open.
fn newest_rules(w: &Workspace, classifier: Option<&str>) -> Option<String> {
    let results = &w.store().project().results;
    let newest = results.iter().rev().find(|r| classifier.is_none_or(|c| r.classifier_name == c))?;
    let objects = w.store().resolve_file(&newest.objects_file).ok()?;
    let text = std::fs::read_to_string(objects.with_file_name("provenance.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    json.get("rules")?.as_str().map(str::to_string)
}

/// The comparison and everything that is shown with it.
fn compute(w: &Workspace, request: &Request) -> Computed {
    let classifier = request.classifier.as_ref().map(|(name, _)| name.as_str());
    // Without counting settings the rules of the newest result of the compared kind hold.
    let of_kind = match request.source {
        CountSource::Picked => Some(PICKS_NAME),
        CountSource::Mask => Some(MASK_NAME),
        _ => classifier,
    };
    let rules = request.rules.clone().or_else(|| newest_rules(w, of_kind)).unwrap_or_default();
    let options = CompareOptions {
        source: request.source,
        reviewed_only: request.reviewed_only,
        current_only: request.current_only,
        classifier: classifier.map(str::to_string),
        rules_text: rvox_project::with_mask(&rules, &request.mask),
    };
    let comparison = w.compare(request.metric, &request.factor, &options);
    let provenance = provenance(w, request, &rules, &comparison);
    let view = view_of(w, &comparison);
    Computed { view, comparison, provenance }
}

/// "demo v1", "picked by hand" or "from the mask".
fn made_by(name: &str, version: u32) -> String {
    match (name, version) {
        (MASK_NAME, 0) => MASK_NAME.to_string(),
        (_, 0) => "picked by hand".to_string(),
        _ => format!("{name} v{version}"),
    }
}

/// The comparison as the plain view struct of the UI piece.
fn view_of(w: &Workspace, c: &Comparison) -> CompareView {
    CompareView {
        sources: CountSource::ALL.iter().map(|s| s.label().to_string()).collect(),
        measures: Metric::ALL.iter().map(|m| m.label().to_string()).collect(),
        factors: factor_names(w),
        value_label: c.value_label.clone(),
        groups: c
            .groups
            .iter()
            .enumerate()
            .map(|(i, g)| CompareGroupView { name: g.name.clone(), color: GROUP_COLORS[i % GROUP_COLORS.len()] })
            .collect(),
        // The points of the comparison are group by group, in the order of the values of the
        // group. The dots count inside a group in that order, so it must not change.
        points: c
            .points
            .iter()
            .map(|p| ComparePointView {
                scan: p.scan.clone(),
                name: p.display.clone(),
                group: p.group,
                value: p.value,
                stale: p.stale,
                reviewed: p.reviewed,
                note: match p.changed {
                    Some(share) => format!("{}, {} changed by the neighbours", made_by(&p.method, p.version), rvox_ui_analysis::common::share_text(share)),
                    None => made_by(&p.method, p.version),
                },
                picked: p.picked(),
            })
            .collect(),
        summaries: c.summaries.clone(),
        test: c.test.clone(),
        pairs: c.pairs.clone(),
        pair_notes: c.pair_notes.clone(),
        axis: c.axis.clone(),
        dots: c.dots.clone(),
        missing: c.missing.iter().map(|(id, why)| (w.display_name(id), why.clone())).collect(),
        stale: c.stale,
        drafts: c.drafts,
    }
}

/// The settings that decide a count, in plain words, from the text of the counting settings
/// (lines of the form `key=value`).
fn rule_lines(text: &str) -> Vec<String> {
    let get = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('='));
    // Two places are enough: 43.75000000000001 is written 43.75.
    let number = |key: &str| {
        let value: f64 = get(key)?.parse().ok()?;
        value.is_finite().then(|| format!("{}", (value * 100.0).round() / 100.0))
    };
    let um = "\u{b5}m";
    let mut lines = Vec::new();
    match (number("min_diameter_um"), number("max_diameter_um")) {
        (Some(min), Some(max)) => lines.push(format!("Size rule: one particle is {min} to {max} {um} across")),
        (Some(min), None) => lines.push(format!("Size rule: particles are {min} {um} across or more")),
        _ => {}
    }
    if let (Some(sphericity), Some(elongation)) = (number("min_sphericity"), number("max_elongation")) {
        lines.push(format!("Shape rule: sphericity {sphericity} or more, elongation {elongation} or less"));
    }
    match (get("split"), number("min_depth_um")) {
        (Some("none"), _) => lines.push("Touching particles: not split".to_string()),
        (Some(_), Some(depth)) => lines.push(format!("Touching particles: split, depth {depth} {um}")),
        _ => {}
    }
    if get("clump_volume_factor") == Some("inf") {
        lines.push("Clump rule: off, only the size limit makes a clump".to_string());
    }
    match (get("shell_um"), number("shell_um")) {
        (_, Some(shell)) if get("shell_side") == Some("away") => {
            lines.push(format!("Surface rule: only objects farther than {shell} {um} from the specimen"));
        }
        (_, Some(shell)) => lines.push(format!("Surface rule: only objects within {shell} {um} of the specimen")),
        (Some(_), None) => lines.push("Surface rule: none, objects at any distance count".to_string()),
        _ => {}
    }
    lines
}

/// "Where the numbers come from": kind of count, classifier, rules, filters, scans and
/// program.
fn provenance(w: &Workspace, request: &Request, rules: &str, c: &Comparison) -> Vec<String> {
    let mut lines = vec![format!("Counts: {}", request.source.label())];
    lines.push(match &request.classifier {
        Some((name, version)) => format!("Classifier in use: {}", made_by(name, *version)),
        None => "Classifier in use: none loaded, the newest classifier result of each scan is meant".to_string(),
    });
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    for p in &c.points {
        let class = if p.class.is_empty() { String::new() } else { format!(", class \"{}\"", p.class) };
        *used.entry(format!("{}{class}", made_by(&p.method, p.version))).or_default() += 1;
    }
    for (label, n) in used {
        lines.push(format!("Values made by: {label} ({n} {})", if n == 1 { "scan" } else { "scans" }));
    }
    let changed: Vec<f64> = c.points.iter().filter_map(|p| p.changed).collect();
    if let Some(most) = changed.iter().copied().reduce(f64::max) {
        let least = changed.iter().copied().fold(most, f64::min);
        let text = rvox_ui_analysis::common::share_text;
        lines.push(format!("Use the neighbours changed the class of {} to {} of the voxels of a scan ({} of {} scans)", text(least), text(most), changed.len(), c.points.len()));
    }
    let (picked, classified) = c.kinds();
    if picked > 0 && classified > 0 {
        lines.push(rvox_workspace::mixed_note(picked, classified));
        let names: Vec<String> = c.points.iter().filter(|p| p.picked()).map(|p| w.display_name(&p.scan)).collect();
        lines.push(format!("Picked by hand: {}", names.join(", ")));
    }
    if request.rules.is_none() && !rules.is_empty() {
        lines.push("No counting settings are open: the rules of the newest result are used".to_string());
    }
    lines.extend(rule_lines(rules));
    if let Some(rule) = rvox_core::ThresholdRule::from_text(&request.mask) {
        lines.push(format!("Mask: {}", rule.words()));
    }
    if picked > 0 && lines.iter().any(|l| l.starts_with("Surface rule: only")) {
        lines.push("The surface rule does not act on the counts that were picked by hand.".to_string());
    }
    let yes = |b: bool| if b { "yes" } else { "no" };
    lines.push(format!("Grouped by: {}", request.factor));
    lines.push(format!("Only reviewed counts: {}", yes(request.reviewed_only)));
    lines.push(format!("Only current results: {}", yes(request.current_only)));
    lines.push(format!("Scans with a value: {}, without: {}", c.points.len(), c.missing.len()));
    if c.drafts > 0 {
        lines.push(format!("Scans with a draft count that is not saved: {}. Drafts take no part.", c.drafts));
    }
    lines.extend(c.missing.iter().map(|(id, why)| format!("No value for {}: {why}", w.display_name(id))));
    lines.push(format!("Program: RVox {}", env!("CARGO_PKG_VERSION")));
    lines
}

/// The text of the exported table: the CSV of the comparison and, as `#` lines at its end,
/// where the numbers come from.
fn export_text(computed: &Computed) -> String {
    let mut out = comparison_csv(&computed.comparison);
    out.push_str("# Where the numbers come from:\n");
    for line in &computed.provenance {
        // A line break in a name must not start a line without "#".
        let line: String = line.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        out.push_str("# ");
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Ask for a file in a thread and write the table that is on screen into it.
fn start_export(app: &mut RvoxApp, ctx: &egui::Context) {
    let screen = &mut app.analysis.compare;
    if screen.export.is_some() {
        app.state.warn("A file dialog is already open.");
        return;
    }
    let Some(Ok(computed)) = &screen.shown else { return };
    let text = export_text(computed);
    let start = app.state.settings.last_open_folder.clone();
    let project_folder = app.analysis.workspace.as_ref().map(|w| w.store().folder().to_path_buf());
    let (tx, rx) = channel();
    screen.export = Some(rx);
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Export comparison")
            .set_file_name("comparison.csv")
            .add_filter("CSV table", &["csv"]);
        if let Some(folder) = start.filter(|f| f.exists()) {
            dialog = dialog.set_directory(folder);
        }
        let chosen = dialog.save_file();
        crate::app::run_log::dialog_path("Export comparison", chosen.as_deref());
        let done = match chosen {
            Some(mut file) => {
                if file.extension().is_none() {
                    file.set_extension("csv");
                }
                super::export_csv::write(&file, project_folder.as_deref(), text.as_bytes())
                    .map(|()| Some(file))
                    .map_err(|e| e.to_string())
            }
            None => Ok(None),
        };
        let _ = tx.send(done);
        ctx.request_repaint();
    });
}

/// Load a scan of the project in the viewer. The project screen sees the loaded path and marks
/// the scan as the open one.
fn open_scan(app: &mut RvoxApp, id: &str) {
    let Some(w) = &app.analysis.workspace else { return };
    let name = w.display_name(id);
    match w.store().dataset_path(id).filter(|p| p.exists()) {
        Some(path) => {
            app.state.open_path(&path);
            app.state.info(format!("Opening {name}. The tabs 3D view and Slices show it."));
        }
        None => app.state.error(format!("The files of {name} are not there.")),
    }
}

fn apply(app: &mut RvoxApp, ctx: &egui::Context, action: Option<CompareAction>) {
    match action {
        None => return,
        Some(CompareAction::Changed) => {
            // A choice of the counts holds until another project is open.
            let screen = &mut app.analysis.compare;
            if let Some(w) = &app.analysis.workspace {
                let now = effective_source(screen, w, app.analysis.classifier.is_some());
                if screen.state.source != source_index(now) {
                    screen.source = CountSource::ALL.get(screen.state.source).copied();
                }
            }
            // The factor is shared with the project tree.
            let screen = &app.analysis.compare;
            let chosen = app.analysis.workspace.as_ref().and_then(|w| factor_names(w).get(screen.state.factor).cloned());
            if let Some(name) = chosen
                && name != app.analysis.factor
            {
                app.analysis.factor = name;
                app.analysis.touch();
            }
        }
        Some(CompareAction::ExportTable) => start_export(app, ctx),
        Some(CompareAction::OpenScan(id)) => open_scan(app, &id),
    }
    ctx.request_repaint();
}

/// Point `state.factor` at the factor in force (the pickers count in the list of the project).
fn follow_factor(app: &mut RvoxApp) {
    let Some(w) = &app.analysis.workspace else { return };
    let factors = factor_names(w);
    let now = effective_factor(&app.analysis.factor, &factors);
    app.analysis.compare.state.factor = factors.iter().position(|f| *f == now).unwrap_or(0);
    let in_use = app.analysis.classifier.is_some();
    let source = effective_source(&mut app.analysis.compare, w, in_use);
    app.analysis.compare.state.source = source_index(source);
}

/// The picture area of the step Compare.
pub(in crate::app) fn central(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    refresh(app, &ctx);
    follow_factor(app);
    let has_project = app.analysis.has_project();
    let screen = &mut app.analysis.compare;
    let mut action = None;
    egui::CentralPanel::default().show(ui, |ui| {
        if !has_project {
            ui.label(NO_PROJECT);
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // The line has its height also without the note, so that nothing jumps.
            ui.horizontal(|ui| {
                ui.set_min_height(18.0);
                if screen.running.is_some() && screen.shown.is_some() {
                    ui.spinner();
                    ui.weak("updating");
                }
            });
            match &screen.shown {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Reading the results...");
                    });
                }
                Some(Err(e)) => {
                    ui.label(format!("The comparison could not be made: {e}"));
                }
                Some(Ok(computed)) => action = compare_view(ui, &computed.view, &mut screen.state),
            }
        });
    });
    apply(app, &ctx, action);
}

/// The section "Compare" of the side panel: measure, factor and filters.
fn choices(ui: &mut egui::Ui, factors: &[String], blind: bool, state: &mut CompareState) -> bool {
    let mut changed = false;
    ui.label("Measure");
    let measures = ui.vertical(|ui| {
        for (i, metric) in Metric::ALL.iter().enumerate() {
            changed |= ui.selectable_value(&mut state.measure, i, metric.label()).changed();
        }
    });
    tip(measures.response, "compare.measure");
    ui.add_space(4.0);
    ui.label("Counts");
    let sources = ui.vertical(|ui| {
        for (i, source) in CountSource::ALL.iter().enumerate() {
            changed |= ui.selectable_value(&mut state.source, i, source.label()).changed();
        }
    });
    tip(sources.response, "compare.source");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label("Group by");
        let now = factors.get(state.factor).map_or("-", String::as_str);
        let combo = egui::ComboBox::from_id_salt("rvox_compare_side_factor").selected_text(now).show_ui(ui, |ui| {
            for (i, name) in factors.iter().enumerate() {
                changed |= ui.selectable_value(&mut state.factor, i, name).changed();
            }
        });
        tip(combo.response, "compare.group-by");
    });
    ui.add_space(4.0);
    changed |= tip(ui.checkbox(&mut state.reviewed_only, "Only reviewed counts"), "compare.reviewed").changed();
    changed |= tip(ui.checkbox(&mut state.current_only, "Only current results"), "compare.current").changed();
    if blind {
        ui.add_space(4.0);
        ui.add(egui::Label::new("Group names are hidden in this project, but this screen shows the groups.").wrap());
    }
    changed
}

/// The step Compare: the choices; what the numbers rest on is in the fold.
pub(super) fn step(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    refresh(app, &ctx);
    follow_factor(app);
    let Some((factors, blind)) = app.analysis.workspace.as_ref().map(|w| (factor_names(w), w.store().project().blind)) else {
        super::steps::needs_project(app, ui, "A comparison needs a project with scans in groups.");
        return;
    };
    let screen = &mut app.analysis.compare;
    let mut action = None;
    if choices(ui, &factors, blind, &mut screen.state) {
        action = Some(CompareAction::Changed);
    }
    rvox_ui_help::advanced(ui, "compare", |ui| {
        tip(ui.label(egui::RichText::new("Where the numbers come from").strong()), "compare.sources");
        let Some(Ok(computed)) = &screen.shown else {
            ui.weak("No numbers yet.");
            return;
        };
        for line in &computed.provenance {
            ui.add(egui::Label::new(line).wrap());
        }
        ui.add_space(4.0);
        ui.add(egui::Label::new(egui::RichText::new("Every exported table carries these lines.").weak()).wrap());
    });
    apply(app, &ctx, action);
}

/// "3 groups \u{b7} p = 0.012" of the comparison that was made last, while it is of the present data.
pub(super) fn step_state(app: &RvoxApp) -> StepState {
    let todo = |text: &str| StepState { todo: text.into(), ..Default::default() };
    if !app.analysis.has_project() {
        return todo("needs a project");
    }
    let screen = &app.analysis.compare;
    let fresh = screen.asked.as_ref().is_some_and(|r| r.changes == app.analysis.changes);
    let Some(Ok(c)) = screen.shown.as_ref().filter(|_| fresh) else { return todo("not opened") };
    let groups = c.view.summaries.iter().filter(|s| s.n > 0).count();
    let Some(test) = &c.view.test else { return todo("too few groups") };
    let text = format!("{groups} groups \u{b7} {}", rvox_ui_analysis::compare::format_p(test.p));
    StepState { lines: vec![StepLine { text, warn: false }], todo: String::new() }
}

/// Dialogs.
pub(in crate::app) fn windows(_app: &mut RvoxApp, _ctx: &egui::Context) {}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{ObjectRecord, VoxelBox};
    use rvox_count::{CountSettings, Method, ObjectTable, save_result};

    const DIAMETER_UM: f64 = 20.0;

    fn settings() -> CountSettings {
        CountSettings::for_object(DIAMETER_UM, 2.5, 1)
    }

    /// `n` objects of one particle each.
    fn objects(n: u32) -> Vec<ObjectRecord> {
        (1..=n)
            .map(|id| ObjectRecord {
                id,
                class: String::new(),
                state: Default::default(),
                voxels: 268,
                volume_um3: 4189.0,
                bbox: VoxelBox::default(),
                centroid_vox: [0.0; 3],
                centroid_um: [0.0; 3],
                equiv_diameter_um: DIAMETER_UM,
                sphericity: 1.0,
                elongation: 1.0,
                mean: 200.0,
                min: 200,
                max: 200,
                confidence: 1.0,
                count: 1,
                region: String::new(),
                border: Default::default(),
            })
            .collect()
    }

    /// Scans a, b (group A) and c, d (group B) with 5, 7, 2 and no picked particles.
    fn study() -> (tempfile::TempDir, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(&dir.path().join("p"), "p", Some(DIAMETER_UM)).unwrap();
        for (name, group, count) in [("a", "A", 5), ("b", "A", 7), ("c", "B", 2), ("d", "B", 0)] {
            let scan = dir.path().join(name);
            std::fs::create_dir(&scan).unwrap();
            for z in 0..2 {
                image::GrayImage::new(4, 4).save(scan.join(format!("s_{z:04}.png"))).unwrap();
            }
            let id = w.add_scan(&scan).unwrap();
            w.set_level(&id, "Group", group).unwrap();
            if count > 0 {
                let table = ObjectTable::new(objects(count), &settings().rules, "picks");
                save_result(w.store_mut(), &id, &Method::Picks, &settings(), &table).unwrap();
            }
        }
        w.save().unwrap();
        (dir, w)
    }

    fn request(w: &Workspace, rules: Option<String>) -> Request {
        Request {
            folder: w.store().folder().to_path_buf(),
            changes: 0,
            metric: Metric::Count,
            factor: "Group".to_string(),
            source: w.default_source(false),
            reviewed_only: false,
            current_only: false,
            classifier: None,
            mask: String::new(),
            rules,
        }
    }

    #[test]
    fn the_view_keeps_the_order_of_the_comparison() {
        let (_d, w) = study();
        let c = compute(&w, &request(&w, Some(settings().text())));
        let v = &c.view;
        assert_eq!(v.measures.len(), 5);
        assert_eq!(v.factors, ["Group"]);
        assert_eq!(v.groups.iter().map(|g| (g.name.as_str(), g.color)).collect::<Vec<_>>(), [("A", GROUP_COLORS[0]), ("B", GROUP_COLORS[1])]);
        let points: Vec<_> = v.points.iter().map(|p| (p.name.as_str(), p.group, p.value, p.stale, p.note.as_str())).collect();
        let by = "picked by hand";
        assert_eq!(points, [("a", 0, 5.0, false, by), ("b", 0, 7.0, false, by), ("c", 1, 2.0, false, by)]);
        assert!(v.points.iter().all(|p| p.picked));
        assert_eq!(v.sources.len(), 4);
        assert_eq!(v.missing, [("d".to_string(), "no result".to_string())]);
        assert_eq!(c.provenance[0], "Counts: Picked results only");
        assert!(c.provenance.iter().any(|l| l == "Values made by: picked by hand (3 scans)"), "{:?}", c.provenance);
        assert!(c.provenance.iter().any(|l| l.starts_with("Size rule: one particle is 14 to 25 ")), "{:?}", c.provenance);
        assert!(c.provenance.iter().any(|l| l == "Scans with a value: 3, without: 1"));
    }

    #[test]
    fn other_rules_make_values_old_and_without_settings_the_newest_rules_count() {
        let (_d, w) = study();
        let other = CountSettings::for_object(30.0, 2.5, 1).text();
        assert_eq!(compute(&w, &request(&w, Some(other))).view.stale, 3);
        let none = compute(&w, &request(&w, None));
        assert_eq!(none.view.stale, 0);
        assert!(none.provenance.iter().any(|l| l.starts_with("No counting settings are open")));
    }

    #[test]
    fn exported_text_carries_where_the_numbers_come_from() {
        let (_d, w) = study();
        let c = compute(&w, &request(&w, Some(settings().text())));
        let text = export_text(&c);
        assert!(text.starts_with("scan,group,value,reviewed,current,counted_by\na,A,5,"), "{text}");
        let end = text.split_once("# Where the numbers come from:\n").unwrap().1;
        assert_eq!(end.lines().count(), c.provenance.len());
        assert!(end.lines().all(|l| l.starts_with("# ")));
        assert!(end.contains(concat!("# Program: RVox ", env!("CARGO_PKG_VERSION"))));
        assert!(end.contains("# No value for d: no result"));
    }

    #[test]
    fn a_mixed_comparison_says_so_in_every_place() {
        let (_d, mut w) = study();
        // Scan d, without a picked count, gets a classifier result.
        let classifier = w
            .store_mut()
            .add_classifier(&rvox_core::PixelClassifier {
                name: "k".into(),
                version: 0,
                classes: vec![rvox_core::ClassDef { name: "a".into(), color: [0; 3] }],
                features: Default::default(),
                forest: rvox_core::Forest { num_classes: 1, num_features: 1, tree_roots: vec![], nodes: vec![], leaf_probs: vec![] },
                trained_voxel_um: 2.5,
                training: Default::default(),
                neighbours: Default::default(),
                second: None,
            })
            .unwrap();
        let table = ObjectTable::new(objects(3), &settings().rules, "k");
        let id = w.store().project().datasets[3].id.clone();
        save_result(w.store_mut(), &id, &Method::Classifier(classifier), &settings(), &table).unwrap();
        w.save().unwrap();

        let mixed = Request { source: CountSource::PreferClassifier, ..request(&w, Some(settings().text())) };
        let c = compute(&w, &mixed);
        assert_eq!(c.view.points.iter().map(|p| (p.name.as_str(), p.picked)).collect::<Vec<_>>(), [("a", true), ("b", true), ("c", true), ("d", false)]);
        assert_eq!(c.view.points[3].note, "k v1");
        let text = export_text(&c);
        for line in [
            "a,A,5,no,yes,picked by hand\n",
            "d,B,3,no,yes,classifier k v1\n",
            "# Counts: Classifier, else picked (mixed)\n",
            "# Mixed counts: 3 value(s) were picked by hand and 1 made by a classifier.",
            "# Picked by hand: a, b, c\n",
        ] {
            assert!(text.contains(line), "{line:?} not in\n{text}");
        }
        // The start value with a classifier result: classifier only, and the others are named.
        let c = compute(&w, &request(&w, Some(settings().text())));
        assert_eq!(c.view.points.len(), 1);
        assert_eq!(c.view.missing.len(), 3);
        assert!(c.view.missing.iter().all(|(_, why)| why == "no classifier result, only a picked count"), "{:?}", c.view.missing);
        assert!(!export_text(&c).contains("Mixed counts"));
    }

    #[test]
    fn rules_in_plain_words() {
        let lines = rule_lines(&CountSettings { shell_um: Some(30.0), ..settings() }.text());
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert_eq!(lines[2], "Touching particles: split, depth 2 \u{b5}m");
        assert_eq!(lines[3], "Surface rule: only objects within 30 \u{b5}m of the specimen");
        let away = CountSettings { shell_um: Some(30.0), shell_side: rvox_count::ShellSide::Away, ..settings() };
        assert_eq!(rule_lines(&away.text())[3], "Surface rule: only objects farther than 30 \u{b5}m from the specimen");
        assert_eq!(rule_lines(&settings().text())[3], "Surface rule: none, objects at any distance count");
        assert!(rule_lines("").is_empty());
    }

    #[test]
    fn a_factor_that_is_not_there_gives_the_first_one() {
        let factors = ["Side".to_string(), "Group".to_string()];
        assert_eq!(effective_factor("Group", &factors), "Group");
        assert_eq!(effective_factor("Gone", &factors), "Side");
        assert_eq!(effective_factor("Gone", &[]), "Gone");
    }
}
