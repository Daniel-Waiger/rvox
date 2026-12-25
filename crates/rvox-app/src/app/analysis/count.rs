//! Count objects: picking in the 3-D view, counting from a classifier result, review, the overlay.

use super::super::RvoxApp;
use glam::Vec2;
use rvox_measure::SliceRef;
use rvox_ui_slice::OverlayLayer;

/// State of the counting screen.
#[derive(Default)]
pub(in crate::app) struct Screen {}

impl Screen {
    /// The overlay of the objects on `slice` for the slice viewer, when there is one.
    pub(in crate::app) fn layer(&self, _slice: SliceRef) -> Option<OverlayLayer<'_>> {
        None
    }
}

/// The loaded volume changed.
pub(in crate::app) fn on_volume(_app: &mut RvoxApp) {}

/// Once per frame.
pub(in crate::app) fn poll(_app: &mut RvoxApp, _ctx: &egui::Context) {}

/// The sections of the side panel on the 3D tab, after the viewer's own sections.
pub(in crate::app) fn sections(_app: &mut RvoxApp, _ui: &mut egui::Ui, _force: Option<bool>) {}

/// Pointer input of the 3-D viewport. `rect` is the viewport on screen, `vp` its size.
/// Returns true when a pick tool used the left button, so that the camera must not orbit.
pub(in crate::app) fn viewport_input(_app: &mut RvoxApp, _resp: &egui::Response, _rect: egui::Rect, _vp: Vec2) -> bool {
    false
}

/// Before the 3-D picture is rendered: bring the overlay of the renderer up to date.
pub(in crate::app) fn sync_overlay(_app: &mut RvoxApp) {}

/// Drawn over the 3-D picture: the brush circle and notes of the pick tools.
pub(in crate::app) fn paint_viewport(_app: &RvoxApp, _painter: &egui::Painter, _rect: egui::Rect, _vp: Vec2) {}

/// Dialogs.
pub(in crate::app) fn windows(_app: &mut RvoxApp, _ctx: &egui::Context) {}

/// The program closes.
pub(in crate::app) fn on_exit(_app: &mut RvoxApp) {}
