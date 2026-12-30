//! The part "Changed by the neighbours" of the step Check: how many voxels have another class than after the
//! first pass alone, which changes these are, and whether the check says anything about them.

use crate::common::{RunView, counted, run_row, share_text, swatch, warning_box};
use egui::Ui;
use rvox_ui_help::{tip, tip_with};

/// Rows of the largest changes.
pub const ROWS: usize = 3;

/// The voxels that went from one class to another.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MoveView {
    /// Indices of the two classes.
    pub from: usize,
    pub to: usize,
    pub names: [String; 2],
    pub colors: [[u8; 3]; 2],
    /// Share of the voxels that have a class (0 to 1).
    pub share: f64,
}

/// The changes in a slice or in the scan.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ShareView {
    /// Share of the voxels whose class changed (0 to 1).
    pub share: f64,
    /// The largest changes first, at most [`ROWS`].
    pub moves: Vec<MoveView>,
}

/// What the part shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ChangedView {
    /// What made the changes: "The second pass".
    pub by: String,
    /// The slice in view; `None`: its classes are not there yet.
    pub slice: Option<ShareView>,
    /// The whole scan or the mask, when it was counted.
    pub scan: Option<ShareView>,
    /// "Whole scan" or "Inside the mask".
    pub scan_name: String,
    /// The count over the scan that runs.
    pub running: Option<RunView>,
    /// Of the checked voxels: how many changed, and all. `None`: nothing was checked with this setting.
    pub checked: Option<(u64, u64)>,
    /// A real change that the check says nothing about.
    pub warning: Option<String>,
    /// The changed voxels are tinted on the slice.
    pub show: bool,
    /// Colour of the tint.
    pub color: [u8; 3],
    /// Only this change is tinted.
    pub only: Option<(usize, usize)>,
    /// There are slices with many changes to step to.
    pub can_step: bool,
    /// Why the last count failed.
    pub error: Option<String>,
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangedAction {
    /// Tint the changed voxels, or stop.
    Show(bool),
    /// Tint this change only; `None`: all.
    Only(Option<(usize, usize)>),
    /// Count the changes of the whole scan.
    CountScan,
    CancelScan,
    /// Go to the next slice with many changes.
    NextSlice,
    /// Open the step Train with the brush on.
    PaintHere,
}

/// "Background ➡ Hair 27 %". (The thin arrow is not in the fonts of the window.)
pub fn move_words(from: &str, to: &str, share: f64) -> String {
    format!("{from} \u{27a1} {to} {}", share_text(share))
}

fn share_rows(ui: &mut Ui, name: &str, view: &ShareView, only: Option<(usize, usize)>) -> Option<ChangedAction> {
    let mut action = None;
    tip(ui.label(egui::RichText::new(format!("{name}: {} changed", share_text(view.share))).strong()), "train.check.changed");
    for m in view.moves.iter().take(ROWS) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space(8.0);
            m.colors.iter().for_each(|c| {
                swatch(ui, *c);
            });
            let on = only == Some((m.from, m.to));
            let text = move_words(&m.names[0], &m.names[1], m.share);
            if tip(ui.selectable_label(on, text), "train.check.changed.only").clicked() {
                action = Some(ChangedAction::Only((!on).then_some((m.from, m.to))));
            }
        });
    }
    action
}

/// The switch of the tint with its colour: the legend of the picture.
pub fn changed_switch(ui: &mut Ui, view: &ChangedView) -> Option<ChangedAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut on = view.show;
        if tip(ui.checkbox(&mut on, "Show changed voxels"), "train.check.changed.show").changed() {
            action = Some(ChangedAction::Show(on));
        }
        swatch(ui, view.color);
    });
    action
}

/// The whole part.
pub fn changed_part(ui: &mut Ui, view: &ChangedView) -> Option<ChangedAction> {
    let mut action = None;
    tip(ui.label(egui::RichText::new("Changed by the neighbours").strong()), "train.check.changed");
    match &view.slice {
        Some(s) => action = action.or(share_rows(ui, "This slice", s, view.only)),
        None => {
            ui.label("This slice: wait for its classes.");
        }
    }
    if let Some(s) = &view.scan {
        action = action.or(share_rows(ui, &view.scan_name, s, view.only));
    } else if let Some(run) = &view.running {
        if run_row(ui, run, "train.check.changed.cancel") {
            action = Some(ChangedAction::CancelScan);
        }
    } else if tip(ui.button("Count the whole scan"), "train.check.changed.scan").clicked() {
        action = Some(ChangedAction::CountScan);
    }
    if let Some(e) = &view.error {
        warning_box(ui, e);
    }
    let text = match view.checked {
        Some((changed, all)) => format!("The check: {} of {} changed.", crate::common::thousands(changed), counted(all, "checked voxel", "checked voxels")),
        None => "The check: not made with this setting yet.".to_string(),
    };
    tip(ui.add(egui::Label::new(text).wrap()), "train.check.changed.covered");
    if let Some(w) = &view.warning {
        ui.add_space(2.0);
        tip(warning_box(ui, w), "train.check.changed.warning");
        ui.horizontal_wrapped(|ui| {
            ui.label("Paint where the classes meet.");
            if crate::common::write_control(ui, true, egui::Button::new("Paint here"), "train.check.changed.paint").clicked() {
                action = Some(ChangedAction::PaintHere);
            }
        });
    }
    action = action.or(changed_switch(ui, view));
    let why = if view.can_step { "" } else { "Off: count the whole scan first." };
    if tip_with(ui.add_enabled(view.can_step, egui::Button::new("Next slice with many changes")), "train.check.changed.next", why).clicked() {
        action = Some(ChangedAction::NextSlice);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_in_words() {
        assert_eq!(move_words("Background", "Hair", 0.271), "Background \u{27a1} Hair 27 %");
        assert_eq!(move_words("a", "b", 0.0042), "a \u{27a1} b 0.4 %");
    }
}
