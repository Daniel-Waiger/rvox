//! The step Check: the grey-scale check and the honest checks, scores on painted voxels that the training did
//! not see (held-out strokes, another scan), with the numbers that they rest on.

use crate::changed::{ChangedView, changed_part};
use crate::common::{Icon, RunView, counted, icon, run_row, sideways, thousands, warning_box};
use crate::training::{TrainingAction, TrainingState, TrainingView};
use egui::{Ui, vec2};
use rvox_ui_help::tip;

/// One scan whose painted voxels can score the classifier.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CheckScanView {
    pub id: String,
    /// The name to show (the blind name in a blind project).
    pub name: String,
}

/// The numbers of one class.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CheckClassView {
    pub name: String,
    pub color: [u8; 3],
    /// Painted voxels that were tested.
    pub tested: u64,
    /// Strokes that were tested; `None` = not known.
    pub strokes: Option<u32>,
    /// Of the tested voxels of the class, the share that got it (0 to 1).
    pub recall: Option<f32>,
    /// Of the tested voxels that got the class, the share that is of it (0 to 1).
    pub precision: Option<f32>,
}

/// One score.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CheckResultView {
    /// "Held-out strokes" or "Scan ...".
    pub title: String,
    /// Share of right answers over all tested voxels.
    pub accuracy: Option<f32>,
    pub voxels: u64,
    /// Tested strokes; `None` = not known.
    pub strokes: Option<u32>,
    /// What was done, one sentence.
    pub how: String,
    /// What the neighbours changed in the scan, one sentence; empty when they are off.
    pub changed: String,
    /// Reasons to take the number with care.
    pub warnings: Vec<String>,
    pub classes: Vec<CheckClassView>,
    /// `confusion[true class * classes + answer]`.
    pub confusion: Vec<u64>,
}

/// What the step Check shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CheckView {
    /// The part shows (a scan is open).
    pub shown: bool,
    /// Two classes or more have painted voxels.
    pub can_check: bool,
    /// The classifier can be scored on another scan.
    pub can_score: bool,
    /// The other scans of the project that have painted voxels.
    pub scans: Vec<CheckScanView>,
    /// A check that is going.
    pub running: Option<RunView>,
    pub results: Vec<CheckResultView>,
    /// Why the last check failed.
    pub error: Option<String>,
    /// What "Use the neighbours" changed; `None`: it is off, or there is no classifier.
    pub changed: Option<ChangedView>,
}

/// A share as words: 0.9634 gives "96 %"; "-" when there is none.
fn percent(share: Option<f32>) -> String {
    match share {
        Some(s) if s.is_finite() => format!("{:.0} %", s.clamp(0.0, 1.0) * 100.0),
        _ => "-".into(),
    }
}

/// "on 1 234 voxels of 7 strokes".
pub fn basis(voxels: u64, strokes: Option<u32>) -> String {
    let voxels = counted(voxels, "voxel", "voxels");
    match strokes {
        Some(n) => format!("on {voxels} of {}", counted(n.into(), "stroke", "strokes")),
        None => format!("on {voxels}, number of strokes not known"),
    }
}

fn class_table(ui: &mut Ui, id: usize, result: &CheckResultView) {
    sideways(ui, &format!("rvox_check_classes_{id}"), |ui| {
        let grid = egui::Grid::new(("rvox_check_grid", id)).striped(true).spacing(vec2(10.0, 3.0));
        let r = grid.show(ui, |ui| {
            for head in ["Class", "Voxels", "Strokes", "Recall", "Precision"] {
                ui.label(egui::RichText::new(head).small().strong());
            }
            ui.end_row();
            for c in &result.classes {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    crate::common::swatch(ui, c.color);
                    ui.label(&c.name);
                });
                ui.label(thousands(c.tested));
                ui.label(c.strokes.map_or_else(|| "-".into(), |n| n.to_string()));
                ui.label(percent(c.recall));
                ui.label(percent(c.precision));
                ui.end_row();
            }
        });
        tip(r.response, "train.check.table");
    });
}

/// Rows: the true class of the painted voxels; columns: the answer of the classifier.
fn confusion_table(ui: &mut Ui, id: usize, result: &CheckResultView) {
    let n = result.classes.len();
    if result.confusion.len() != n * n {
        return;
    }
    ui.label(egui::RichText::new("Painted (rows) against answered (columns), voxels:").small());
    sideways(ui, &format!("rvox_check_confusion_{id}"), |ui| {
        let grid = egui::Grid::new(("rvox_check_confusion_grid", id)).striped(true).spacing(vec2(10.0, 3.0));
        let r = grid.show(ui, |ui| {
            ui.label("");
            for c in &result.classes {
                ui.label(egui::RichText::new(&c.name).small().strong());
            }
            ui.end_row();
            for (t, c) in result.classes.iter().enumerate() {
                ui.label(egui::RichText::new(&c.name).small().strong());
                for a in 0..n {
                    let count = result.confusion[t * n + a];
                    let text = thousands(count);
                    // The right answers stand out.
                    if t == a { ui.label(egui::RichText::new(text).strong()) } else { ui.label(text) };
                }
                ui.end_row();
            }
        });
        tip(r.response, "train.check.confusion");
    });
}

fn result_block(ui: &mut Ui, id: usize, result: &CheckResultView) {
    ui.add_space(4.0);
    let line = format!("{}: {} right", result.title, percent(result.accuracy));
    tip(ui.add(egui::Label::new(egui::RichText::new(line).strong()).wrap()), "train.check");
    ui.add(egui::Label::new(egui::RichText::new(format!("{}. {}", basis(result.voxels, result.strokes), result.how)).small()).wrap());
    if !result.changed.is_empty() {
        tip(ui.add(egui::Label::new(egui::RichText::new(&result.changed).small()).wrap()), "train.check.changed");
    }
    for w in &result.warnings {
        ui.horizontal_top(|ui| {
            icon(ui, Icon::Warn);
            ui.add(egui::Label::new(egui::RichText::new(w).small()).wrap());
        });
    }
    class_table(ui, id, result);
    confusion_table(ui, id, result);
}

/// The step Check. The view of the training has the lines about the grey scale.
pub fn check_panel(ui: &mut Ui, training: &TrainingView, state: &mut TrainingState) -> Option<TrainingAction> {
    let view = &training.check;
    if !view.shown {
        return None;
    }
    if let Some(w) = &training.grey_warning {
        tip(warning_box(ui, w), "train.grey");
        ui.add_space(4.0);
    } else if let Some(n) = &training.grey_note {
        tip(ui.add(egui::Label::new(egui::RichText::new(n).weak().small()).wrap()), "train.grey");
        ui.add_space(4.0);
    }
    let mut action = None;
    tip(ui.label(egui::RichText::new("Honest check").strong()), "train.check");
    let why = "Leaves out whole strokes, or a whole scan, and classifies them. It starts only when you click.";
    ui.add(egui::Label::new(egui::RichText::new(why).small()).wrap());
    let idle = view.running.is_none();
    if tip(ui.add_enabled(idle && view.can_check, egui::Button::new("Check held-out strokes")), "train.check.strokes").clicked() {
        action = Some(TrainingAction::CheckStrokes);
    }
    if !view.scans.is_empty() {
        // A scan that is gone is not scored.
        if state.score_scan.as_ref().is_some_and(|s| view.scans.iter().all(|v| &v.id != s)) {
            state.score_scan = None;
        }
        let chosen = state.score_scan.as_ref().and_then(|s| view.scans.iter().find(|v| &v.id == s));
        ui.horizontal_wrapped(|ui| {
            let combo = egui::ComboBox::from_id_salt("rvox_check_scan")
                .selected_text(chosen.map_or("choose a scan", |c| c.name.as_str()))
                .width(150.0)
                .show_ui(ui, |ui| {
                    for s in &view.scans {
                        if ui.selectable_label(state.score_scan.as_ref() == Some(&s.id), &s.name).clicked() {
                            state.score_scan = Some(s.id.clone());
                        }
                    }
                });
            tip(combo.response, "train.check.scan");
            let ready = idle && view.can_score && state.score_scan.is_some();
            if tip(ui.add_enabled(ready, egui::Button::new("Score on this scan")), "train.check.score").clicked() {
                action = Some(TrainingAction::ScoreScan);
            }
        });
    }
    if let Some(run) = &view.running
        && run_row(ui, run, "train.check.cancel")
    {
        action = Some(TrainingAction::CancelCheck);
    }
    if let Some(e) = &view.error {
        warning_box(ui, e);
    }
    // Before the numbers: it says what they do not know.
    if let Some(changed) = &view.changed {
        ui.separator();
        if let Some(a) = changed_part(ui, changed) {
            action = Some(TrainingAction::Changed(a));
        }
        ui.separator();
    }
    for (i, result) in view.results.iter().enumerate() {
        result_block(ui, i, result);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_basis_is_always_said() {
        assert_eq!(basis(1, Some(1)), "on 1 voxel of 1 stroke");
        assert_eq!(basis(1234, Some(7)), "on 1\u{a0}234 voxels of 7 strokes");
        assert_eq!(basis(5, None), "on 5 voxels, number of strokes not known");
        assert_eq!(percent(Some(0.9634)), "96 %");
        assert_eq!(percent(Some(f32::NAN)), "-");
    }
}
