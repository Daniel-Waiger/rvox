//! "Run on all" of the Datasets tab: the confirm window and the progress area above the table.

use crate::common::{RunView, counted, hint, run_row};
use egui::{Context, Ui};
use rvox_ui_help::tip;

/// What the confirm window shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RunAllView {
    /// The classifier with its version, for example "demo v1". Empty: the objects of the mask are
    /// counted, without a classifier.
    pub classifier: String,
    /// All scans of the project.
    pub all: u32,
    /// The scans without a current result.
    pub without_current: u32,
    /// How many of all scans have review decisions that a new count does not keep.
    pub reviewed_all: u32,
    /// The same number among the scans without a current result.
    pub reviewed_without_current: u32,
    /// The open scan is one of all scans (it is a scan of the project).
    pub open_in_all: bool,
    /// The open scan is one of the scans without a current result.
    pub open_in_without_current: bool,
    /// More things to know before the run, one line each.
    pub notes: Vec<String>,
}

/// What the user chose in the confirm window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunAllState {
    pub only_without_current: bool,
}

impl Default for RunAllState {
    fn default() -> Self {
        Self { only_without_current: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunAllAction {
    Run,
    Cancel,
}

/// The confirm window of "Run on all".
pub fn run_all_dialog(ctx: &Context, view: &RunAllView, state: &mut RunAllState) -> Option<RunAllAction> {
    let mut action = None;
    let mut open = true;
    egui::Window::new("Run on all scans")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 40.0).clamp(200.0, 400.0));
            let with = if view.classifier.is_empty() {
                "Count the objects of the mask in the scans, one after the other.".to_string()
            } else {
                format!("Count the scans with the classifier {}, one after the other.", view.classifier)
            };
            ui.add(egui::Label::new(with).wrap());
            ui.add_space(4.0);
            let all = format!("All {}", counted(view.all.into(), "scan", "scans"));
            if tip(ui.radio(!state.only_without_current, all), "scans.run-all.all").clicked() {
                state.only_without_current = false;
            }
            let missing = format!("Only scans without a current result ({})", view.without_current);
            if tip(ui.radio(state.only_without_current, missing), "scans.run-all.missing").clicked() {
                state.only_without_current = true;
            }
            ui.add_space(4.0);
            let (chosen, reviewed, open_scan) = if state.only_without_current {
                (view.without_current, view.reviewed_without_current, view.open_in_without_current)
            } else {
                (view.all, view.reviewed_all, view.open_in_all)
            };
            hint(ui, "The open scan stays open. The results of the chosen scans are replaced.");
            if reviewed > 0 {
                let have = if reviewed == 1 { "of them has" } else { "of them have" };
                hint(ui, &format!("{reviewed} {have} review decisions: the new count starts without those decisions."));
            }
            if open_scan {
                hint(ui, "The open scan is one of them: its picks and changes that are not saved are dropped.");
            }
            for note in &view.notes {
                hint(ui, note);
            }
            if chosen == 0 {
                hint(ui, "There is nothing to count: every scan has a current result.");
            }
            ui.separator();
            ui.horizontal(|ui| {
                if tip(ui.add_enabled(chosen > 0, egui::Button::new("Run")), "scans.run-all.run").clicked() {
                    action = Some(RunAllAction::Run);
                }
                if tip(ui.button("Cancel"), "scans.run-all.cancel").clicked() {
                    action = Some(RunAllAction::Cancel);
                }
            });
        });
    if !open {
        action = Some(RunAllAction::Cancel);
    }
    action
}

/// What the progress area shows: a run that is going, or how the last run ended.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RunProgressView {
    /// "Run on all: scan 3 of 12, name", or the line about the end of the run.
    pub title: String,
    /// The step of the scan in work; None when the run is over.
    pub run: Option<RunView>,
    /// One line for each scan that failed, and other things to know.
    pub lines: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunProgressAction {
    /// Stop the run.
    Stop,
    /// Take the lines of a finished run away.
    Close,
}

/// The progress of "Run on all", above the scan table.
pub fn run_all_progress(ui: &mut Ui, view: &RunProgressView) -> Option<RunProgressAction> {
    let mut action = None;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width().min(640.0));
        ui.add(egui::Label::new(egui::RichText::new(&view.title).strong()).wrap());
        if let Some(run) = &view.run
            && run_row(ui, run, "scans.run-all.stop")
        {
            action = Some(RunProgressAction::Stop);
        }
        if !view.lines.is_empty() {
            egui::ScrollArea::vertical().id_salt("rvox_run_all_lines").max_height(110.0).auto_shrink([false, true]).show(ui, |ui| {
                for line in &view.lines {
                    hint(ui, line);
                }
            });
        }
        if view.run.is_none() && tip(ui.button("Close"), "scans.run-all.close").clicked() {
            action = Some(RunProgressAction::Close);
        }
    });
    action
}
