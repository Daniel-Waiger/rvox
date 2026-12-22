//! # rvox-ui-tf: transfer-function editor and histogram widgets (egui 0.38)
//!
//! Depends only on `rvox-core` and `egui`. No I/O, no file dialogs.
//!
//! ## Usage
//!
//! Keep one [`TfEditor`] (and one [`HistogramView`]) in your app state and call
//! them every frame inside any `egui::Ui`:
//!
//! ```ignore
//! let out = self.tf_editor.show(ui, &mut self.tf, Some(&histogram), Some(&self.lut), &preset_names);
//! if out.changed {
//!     self.lut = rvox_tf::bake(&self.tf, 1024);   // re-bake and upload
//! }
//! match out.action {
//!     Some(TfAction::PresetChosen(i)) => { /* self.tf = presets[i].clone(); re-bake */ }
//!     Some(TfAction::LoadRequested) => { /* open file dialog, load JSON */ }
//!     Some(TfAction::SaveRequested) => { /* save dialog */ }
//!     Some(TfAction::ImportCtvoxRequested) => { /* pick a CTvox .tf */ }
//!     Some(TfAction::ResetRequested) => { /* self.tf = TransferFunction::default() */ }
//!     None => {}
//! }
//!
//! if self.hist_view.show(ui, &histogram, &mut self.settings.window) {
//!     /* window changed: re-render */
//! }
//! ```
//!
//! * [`TfEditor::show`] draws the canvas (histogram backdrop, grid, five
//!   curves, active curve thick with handles), a colour preview strip aligned
//!   with the canvas x axis (only when `preview` is `Some`), and two control
//!   rows (channel selector, Linear/Smooth, log toggle; presets and the
//!   Load / Save / Import / Reset buttons which only return a [`TfAction`]).
//! * `changed` is true on the frame the transfer function was edited
//!   (drag, add, delete, nudge, numeric entry, interpolation switch). Presets
//!   and actions never change `tf` themselves; the app does that.
//! * Editing: drag handles (end points y only, no crossing neighbours), click
//!   empty canvas to add, double-click or right-click a handle to delete (never
//!   end points), arrow keys nudge the selected point while the canvas has
//!   focus (Shift = 10x), exact x / y in two drag values.
//! * [`HistogramView::show`] edits the intensity window `[lo, hi]` (normalised
//!   `[0,1]`, as `RenderSettings::window`) with two draggable handles, plus
//!   raw-unit numeric fields and a log toggle. The window is sanitised
//!   (`lo + gap <= hi`) and the call returns true when it changed.
//! * Pure logic (mapping, hit testing, point moves, insert / delete, window
//!   rules) lives in [`logic`] and is egui-free.
//! * Widgets degrade gracefully (draw nothing) when the available width is tiny.

mod draw;
mod editor;
mod hist_view;
pub mod logic;

pub use editor::{Channel, HIT_RADIUS, TfAction, TfEditor, TfEditorOutput};
pub use hist_view::HistogramView;

#[cfg(test)]
mod smoke_tests;
