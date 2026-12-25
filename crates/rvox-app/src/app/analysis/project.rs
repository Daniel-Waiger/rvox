//! The project: the Project menu, the tree at the left, the Datasets tab, the new-project dialog.

use super::super::RvoxApp;

/// State of the project screens.
#[derive(Default)]
pub(in crate::app) struct Screen {}

/// The loaded volume changed.
pub(in crate::app) fn on_volume(_app: &mut RvoxApp) {}

/// Once per frame.
pub(in crate::app) fn poll(_app: &mut RvoxApp, _ctx: &egui::Context) {}

/// The items of the Project menu.
pub(in crate::app) fn menu(_app: &mut RvoxApp, _ui: &mut egui::Ui) {}

/// The project tree, as a panel at the left of the window. Called only when a project is open.
pub(in crate::app) fn left_panel(_app: &mut RvoxApp, _ui: &mut egui::Ui) {}

/// The central area of the Datasets tab.
pub(in crate::app) fn central(_app: &mut RvoxApp, ui: &mut egui::Ui) {
    egui::CentralPanel::default().show(ui, |_ui| {});
}

/// The sections of the side panel on the Datasets tab (inside the scroll area).
pub(in crate::app) fn side(_app: &mut RvoxApp, _ui: &mut egui::Ui, _force: Option<bool>) {}

/// Dialogs.
pub(in crate::app) fn windows(_app: &mut RvoxApp, _ctx: &egui::Context) {}

/// The program closes.
pub(in crate::app) fn on_exit(_app: &mut RvoxApp) {}
