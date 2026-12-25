//! Compare groups: the Compare tab with the dot plot, the test and the table.

use super::super::RvoxApp;

/// State of the comparison screen.
#[derive(Default)]
pub(in crate::app) struct Screen {}

/// Once per frame.
pub(in crate::app) fn poll(_app: &mut RvoxApp, _ctx: &egui::Context) {}

/// The central area of the Compare tab.
pub(in crate::app) fn central(_app: &mut RvoxApp, ui: &mut egui::Ui) {
    egui::CentralPanel::default().show(ui, |_ui| {});
}

/// The sections of the side panel on the Compare tab (inside the scroll area).
pub(in crate::app) fn side(_app: &mut RvoxApp, _ui: &mut egui::Ui, _force: Option<bool>) {}

/// Dialogs.
pub(in crate::app) fn windows(_app: &mut RvoxApp, _ctx: &egui::Context) {}
