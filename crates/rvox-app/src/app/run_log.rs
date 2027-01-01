//! The steps of the user in the run log, the message after a run that did not end normally, and
//! the window "Save a report".
//!
//! One place writes the steps. Once per frame it takes
//!
//! * the uses of the controls that [`rvox_ui_help::tip`] noted (every control with a help topic);
//! * the other click and change events of egui (menu entries of lists, plain buttons);
//! * what changed in the state of the window: tab, step, folds, tool, windows, project,
//!   measurements, crop regions, clip box;
//! * the keys that act (Esc, shortcuts).
//!
//! A value is written once, when the drag or the typing is over. Nothing is written for a mouse
//! movement or a frame. Sections are written by `sections.rs`, paint strokes by the training
//! screen, jobs by the code that runs them ([`rvox_session::Job`]).

use super::{RvoxApp, Tab};
use crate::tools::ToolKind;
use egui::output::OutputEvent;
use egui::{Context, Event, Id, Key};
use rvox_session::{STEP, runlog};
use rvox_ui_help::{What, tip};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

/// Set for a tour that tests the message after a crash: tours do not show it otherwise.
const ENV_TOUR_MESSAGE: &str = "RVOX_TOUR_CRASH_MESSAGE";
/// The folder for "Save a report" without a file dialog (tours).
const ENV_REPORT_DIR: &str = "RVOX_REPORT_DIR";

/// Write the choice made in a file or folder dialog.
pub(crate) fn dialog_path(dialog: &str, chosen: Option<&Path>) {
    match chosen {
        Some(p) => log::info!(target: STEP, "file dialog \"{dialog}\": {}", p.display()),
        None => log::info!(target: STEP, "file dialog \"{dialog}\": cancelled"),
    }
}

/// A value that the user is still changing.
struct Pending {
    id: Id,
    what: String,
    old: Option<String>,
    new: String,
}

#[derive(Default)]
struct ReportWindow {
    open: bool,
    keep_paths: bool,
    saving: Option<Receiver<Option<Result<String, String>>>>,
}

#[derive(Default)]
pub(super) struct RunLogUi {
    pending: Vec<Pending>,
    tab: Option<Tab>,
    step: Option<String>,
    folds: BTreeSet<String>,
    tool: Option<(ToolKind, &'static str)>,
    /// Why the tool that was on is off now; set by the tool rules.
    pub(super) tool_off: Option<&'static str>,
    windows: HashSet<&'static str>,
    project: Option<PathBuf>,
    measurements: usize,
    regions: usize,
    clip: Option<rvox_core::ClipBox>,
    /// The log of the run that did not end normally, while the message is up.
    crashed: Option<PathBuf>,
    report: ReportWindow,
}

impl RunLogUi {
    /// `tour`: a scripted tour runs.
    pub(super) fn new(ctx: &Context, tour: bool) -> Self {
        rvox_ui_help::record_uses(ctx);
        let mut s = Self::default();
        if (!tour || std::env::var_os(ENV_TOUR_MESSAGE).is_some())
            && let Some(log) = rvox_session::log_path()
            && let Some(dir) = log.parent()
            && let Some(failed) = runlog::failed_run(dir, Some(&log))
        {
            log::warn!("the run before did not end normally: {}", failed.display());
            runlog::mark_seen(&failed);
            s.crashed = Some(failed);
        }
        s
    }

    pub(super) fn open_report(&mut self) {
        self.report.open = true;
    }

    fn commit(&mut self, keep: impl Fn(&Pending) -> bool) {
        let mut waiting = Vec::new();
        for p in self.pending.drain(..) {
            if keep(&p) {
                waiting.push(p);
            } else if let Some(old) = &p.old {
                if *old != p.new {
                    log::info!(target: STEP, "value {}: {old} -> {}", p.what, p.new);
                }
            } else {
                log::info!(target: STEP, "value {}: -> {}", p.what, p.new);
            }
        }
        self.pending = waiting;
    }

    fn value(&mut self, id: Id, what: String, old: Option<String>, new: String) {
        match self.pending.iter_mut().find(|p| p.id == id) {
            Some(p) => p.new = new,
            None => self.pending.push(Pending { id, what, old, new }),
        }
    }
}

fn title(topic: &str) -> String {
    let t = rvox_ui_help::topic(topic).map(|t| t.title).unwrap_or_default();
    if t.is_empty() { topic.to_string() } else { format!("{topic} \"{t}\"") }
}

/// The controls used in this frame.
fn controls(s: &mut RunLogUi, ctx: &Context) {
    let uses = rvox_ui_help::take_uses(ctx);
    let events = ctx.output(|o| o.events.clone());
    let claimed: HashSet<usize> = uses.iter().filter_map(|u| u.event).collect();
    for u in uses {
        match u.what {
            What::Click { label, on } => {
                s.commit(|p| p.id == u.id);
                let kind = if u.topic.starts_with("menu.") { "menu" } else { "click" };
                let label = if label.is_empty() { rvox_ui_help::topic(&u.topic).map(|t| t.title.to_string()).unwrap_or_default() } else { label };
                let label = if label.is_empty() { label } else { format!(" \"{label}\"") };
                let on = on.map_or("", |on| if on { " (now on)" } else { " (now off)" });
                log::info!(target: STEP, "{kind} {}{label}{on}", u.topic);
            }
            What::Value { old, new } => s.value(u.id, title(&u.topic), old, new),
        }
    }
    // Widgets without a help topic: entries of lists, plain buttons.
    for (i, event) in events.iter().enumerate() {
        if claimed.contains(&i) {
            continue;
        }
        match event {
            OutputEvent::Clicked(info) => {
                if let Some(label) = info.label.as_deref().filter(|l| !l.is_empty())
                    && info.value.is_none()
                    && info.current_text_value.is_none()
                {
                    s.commit(|_| false);
                    log::info!(target: STEP, "click \"{label}\"");
                }
            }
            OutputEvent::ValueChanged(info) => {
                let new = info.current_text_value.clone().or_else(|| info.value.map(|v| format!("{v}")));
                if let Some(new) = new {
                    let what = info.label.clone().or_else(|| info.hint_text.clone()).unwrap_or_else(|| "field".into());
                    s.value(Id::unique(("untipped", &what)), format!("\"{what}\""), info.prev_text_value.clone(), new);
                }
            }
            _ => {}
        }
    }
    // Write the values that are settled: the button is up and nobody types in the field.
    let down = ctx.input(|i| i.pointer.any_down());
    let typing = ctx.text_edit_focused().then(|| ctx.memory(|m| m.focused())).flatten();
    s.commit(|p| down || typing == Some(p.id));
}

/// The keys that act, read before the program takes them. Typing in a field is not noted.
pub(super) fn keys(ctx: &Context) {
    if ctx.text_edit_focused() {
        return;
    }
    let lines: Vec<String> = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                Event::Key { key, pressed: true, repeat: false, modifiers, .. }
                    if modifiers.ctrl || modifiers.alt || matches!(key, Key::Escape | Key::Enter | Key::Delete | Key::Backspace | Key::F) =>
                {
                    let mut name = String::new();
                    for (on, word) in [(modifiers.ctrl, "Ctrl+"), (modifiers.alt, "Alt+"), (modifiers.shift, "Shift+")] {
                        if on {
                            name.push_str(word);
                        }
                    }
                    Some(format!("{name}{}", key.name()))
                }
                _ => None,
            })
            .collect()
    });
    for k in lines {
        log::info!(target: STEP, "key {k}");
    }
}

/// The windows that are up.
fn windows(app: &RvoxApp) -> HashSet<&'static str> {
    let a = &app.analysis;
    [
        (app.dialog.is_some(), "file dialog"),
        (app.state.error_dialog.is_some(), "error"),
        (app.update.view(app.state.settings.check_updates).is_some(), "update"),
        (app.diag.open, "diagnostics"),
        (app.export.open, "export"),
        (app.export_done.is_some(), "export finished"),
        (app.show_about, "about"),
        (app.show_log, "log"),
        (app.show_help, "mouse controls"),
        (app.show_load_options, "load options"),
        (app.check.is_open(), "system check"),
        (app.confirm_clear_cache, "clear volume cache"),
        (app.run_log.report.open, "save a report"),
        (app.run_log.crashed.is_some(), "not closed correctly"),
        (a.has_dialog(), "project or run on all"),
        (a.train.is_propose_open(), "propose classes"),
    ]
    .into_iter()
    .filter_map(|(up, name)| up.then_some(name))
    .collect()
}

/// What changed in the state of the window since the last frame.
fn state(app: &mut RvoxApp, ctx: &Context) {
    let now = windows(app);
    let tool = app.tools.active().map(|k| (k, app.tool_name(k)));
    let step = (app.tab == Tab::Analysis && !app.analysis.on_start_page()).then(|| format!("{:?}", app.analysis.step));
    let folds = rvox_ui_help::open_folds(ctx);
    let project = app.analysis.workspace.as_ref().map(|w| w.store().folder().to_path_buf());
    let measurements = app.slice.list.len();
    let regions = app.state.crops.regions().len();
    let pointer_down = ctx.input(|i| i.pointer.any_down());
    let clip = app.state.render.clip_box;
    let tab = app.tab;
    let s = &mut app.run_log;
    if s.tab != Some(tab) {
        log::info!(target: STEP, "tab {}", tab.info().0);
        s.tab = Some(tab);
    }
    if step.is_some() && s.step != step {
        log::info!(target: STEP, "step opened: {}", step.as_deref().unwrap_or_default());
        s.step = step;
    }
    for f in folds.difference(&s.folds) {
        log::info!(target: STEP, "fold opened: {f}");
    }
    for f in s.folds.difference(&folds) {
        log::info!(target: STEP, "fold closed: {f}");
    }
    s.folds = folds;
    if s.tool != tool {
        let why = s.tool_off.take().unwrap_or("switched off in its panel");
        if let Some((kind, name)) = s.tool {
            let why = if tool.is_some_and(|(k, _)| k != kind) { "another tool" } else { why };
            if tool.map(|t| t.0) != Some(kind) {
                log::info!(target: STEP, "tool off: {name} ({}), {why}", kind.section());
            }
        }
        if let Some((kind, name)) = tool {
            log::info!(target: STEP, "tool on: {name} ({})", kind.section());
        }
        s.tool = tool;
    }
    s.tool_off = None;
    for w in now.difference(&s.windows) {
        log::info!(target: STEP, "window opened: {w}");
    }
    for w in s.windows.difference(&now) {
        log::info!(target: STEP, "window closed: {w}");
    }
    s.windows = now;
    if s.project != project {
        if let Some(p) = &s.project {
            log::info!(target: STEP, "analysis project closed: {}", p.display());
        }
        if let Some(p) = &project {
            log::info!(target: STEP, "analysis project opened: {}", p.display());
        }
        s.project = project;
    }
    if s.measurements != measurements {
        log::info!(target: STEP, "measurements: {measurements} (was {})", s.measurements);
        s.measurements = measurements;
    }
    if s.regions != regions {
        log::info!(target: STEP, "crop regions: {regions} (was {})", s.regions);
        s.regions = regions;
    }
    if !pointer_down && s.clip != Some(clip) {
        if s.clip.is_some() {
            log::info!(target: STEP, "clip box: x {:.3}..{:.3}, y {:.3}..{:.3}, z {:.3}..{:.3}", clip.min[0], clip.max[0], clip.min[1], clip.max[1], clip.min[2], clip.max[2]);
        }
        s.clip = Some(clip);
    }
}

/// Once per frame, after everything was drawn.
pub(super) fn end_frame(app: &mut RvoxApp, ctx: &Context) {
    controls(&mut app.run_log, ctx);
    state(app, ctx);
}

/// At the end of the program: the values that were still changing.
pub(super) fn on_exit(app: &mut RvoxApp) {
    app.run_log.commit(|_| false);
}

fn open_with_notepad(path: &Path) -> std::io::Result<()> {
    let program = if cfg!(windows) { "notepad" } else { "xdg-open" };
    std::process::Command::new(program).arg(path).spawn().map(|_| ())
}

/// The message after a run that did not end normally, and the window "Save a report".
pub(super) fn draw(app: &mut RvoxApp, ctx: &Context) {
    crash_message(app, ctx);
    report_window(app, ctx);
}

fn crash_message(app: &mut RvoxApp, ctx: &Context) {
    let Some(log) = app.run_log.crashed.clone() else { return };
    let (mut show, mut dismiss) = (false, false);
    egui::Window::new("RVox did not close correctly the last time")
        .id(Id::unique("rvox_crash_message"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::RIGHT_BOTTOM, [-12.0, -36.0])
        .show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label("The log of that run can help to find the cause.");
            ui.horizontal(|ui| {
                show = tip(ui.button("Show the log"), "crash.show-log").clicked();
                dismiss = tip(ui.button("Dismiss"), "crash.dismiss").clicked();
                rvox_ui_help::info_button(ui, "crash");
            });
        });
    if show {
        if app.tour.is_some() {
            log::info!("a tour does not open the log in another program: {}", log.display());
        } else if let Err(e) = open_with_notepad(&log) {
            app.state.warn(format!("Could not open the log {}: {e}", log.display()));
        }
    }
    if show || dismiss {
        app.run_log.crashed = None;
    }
}

fn report_name() -> String {
    let stamp = rvox_session::local_stamp(std::time::SystemTime::now());
    format!("rvox-report_{}.zip", stamp.get(..19).unwrap_or("now").replace(' ', "_").replace(':', "-"))
}

fn start_report(app: &mut RvoxApp, ctx: &Context) {
    let Some(dir) = rvox_session::log_path().and_then(|p| p.parent().map(Path::to_path_buf)) else {
        app.state.warn("There is no log folder, so no report can be made.");
        return;
    };
    let keep = app.run_log.report.keep_paths;
    let settings = app.state.settings.clone();
    let adapter = app.adapter.clone();
    let start = app.state.settings.last_open_folder.clone();
    let fixed = std::env::var_os(ENV_REPORT_DIR).filter(|d| !d.is_empty()).map(PathBuf::from);
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let dest = match fixed {
            Some(folder) => Some(folder.join(report_name())),
            None => {
                let mut d = rfd::FileDialog::new().set_title("Save a report").set_file_name(report_name()).add_filter("Zip file", &["zip"]);
                if let Some(s) = start.filter(|s| s.exists()) {
                    d = d.set_directory(s);
                }
                let chosen = d.save_file();
                dialog_path("Save a report", chosen.as_deref());
                chosen
            }
        };
        let done = dest.map(|dest| {
            let job = rvox_session::Job::start(format!("save a report to {}", dest.display()));
            let diagnostics = crate::gpu::collect_diagnostics(&settings, adapter.as_ref()).to_text();
            let user = crate::report::user_name();
            let done = crate::report::save(&dest, &dir, &diagnostics, (!keep).then_some(user.as_str()))
                .map(|n| format!("Report with {n} logs saved to {}", dest.display()))
                .map_err(|e| format!("{e:#}"));
            job.result(&done);
            done
        });
        let _ = tx.send(done);
        ctx.request_repaint();
    });
    app.run_log.report.saving = Some(rx);
}

pub(super) fn report_busy(app: &RvoxApp) -> bool {
    app.run_log.report.saving.is_some()
}

pub(super) fn poll(app: &mut RvoxApp) {
    if let Some(rx) = &app.run_log.report.saving
        && let Ok(done) = rx.try_recv()
    {
        app.run_log.report.saving = None;
        match done {
            Some(Ok(text)) => {
                app.state.info(text);
                app.run_log.report.open = false;
            }
            Some(Err(e)) => app.state.error(format!("The report could not be saved: {e}")),
            None => {}
        }
    }
}

fn report_window(app: &mut RvoxApp, ctx: &Context) {
    if !app.run_log.report.open {
        return;
    }
    let mut open = true;
    let (mut save, mut cancel) = (false, false);
    let busy = app.run_log.report.saving.is_some();
    let keep = &mut app.run_log.report.keep_paths;
    egui::Window::new("Save a report").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        ui.set_max_width(440.0);
        ui.horizontal(|ui| {
            rvox_ui_help::info_button(ui, "report");
            ui.weak("One zip file to send for help.");
        });
        ui.label("It holds the logs of the last three runs and the diagnostics text. It holds no picture or label data. RVox sends nothing.");
        ui.label("Folder names and your user name are replaced in these copies.");
        tip(ui.checkbox(keep, "Keep the full paths"), "report.keep-paths");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            save = tip(ui.add_enabled(!busy, egui::Button::new("Save...")), "report.save").clicked();
            cancel = tip(ui.button("Cancel"), "report.cancel").clicked();
            if busy {
                ui.spinner();
            }
        });
    });
    app.run_log.report.open = open && !cancel;
    if save {
        start_report(app, ctx);
    }
}
