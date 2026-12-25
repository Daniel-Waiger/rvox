//! Train a classifier: classes, the brush on the slice, features, training, the prediction overlay.

use super::super::RvoxApp;
use rvox_core::Volume;
use rvox_measure::SliceRef;
use rvox_ui_slice::{SlicePaint, SliceViewOutput};

/// State of the training screen.
#[derive(Default)]
pub(in crate::app) struct Screen {}

impl Screen {
    /// What the slice viewer draws over `slice`: label and prediction overlays, and the brush
    /// when painting is on. Empty when there is nothing to draw.
    pub(in crate::app) fn paint(&self, _slice: SliceRef) -> SlicePaint<'_> {
        SlicePaint::default()
    }
}

/// The loaded volume changed.
pub(in crate::app) fn on_volume(_app: &mut RvoxApp) {}

/// Once per frame.
pub(in crate::app) fn poll(_app: &mut RvoxApp, _ctx: &egui::Context) {}

/// The sections of the side panel on the Slice tab, after Slice view and Measure.
pub(in crate::app) fn sections(_app: &mut RvoxApp, _ui: &mut egui::Ui, _force: Option<bool>) {}

/// Before a slice is shown: make or refresh the overlay textures of this slice.
pub(in crate::app) fn prepare_slice(_app: &mut RvoxApp, _ctx: &egui::Context, _volume: &Volume, _slice: SliceRef) {}

/// After a slice was shown: apply brush strokes, the class keys and the brush size change.
/// `out` is what the viewer reported for `slice` (the slice BEFORE `out.slice_delta` is applied).
pub(in crate::app) fn after_slice(_app: &mut RvoxApp, _out: &SliceViewOutput, _volume: &Volume, _slice: SliceRef) {}

/// Dialogs.
pub(in crate::app) fn windows(_app: &mut RvoxApp, _ctx: &egui::Context) {}

/// The program closes.
pub(in crate::app) fn on_exit(_app: &mut RvoxApp) {}
