//! Camera panel: standard views, projection, field of view.

use crate::util::repair;
use egui::Ui;
use rvox_core::{CameraState, Projection};

/// Standard view requested by the user; the application maps these onto the camera crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewRequest {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
    Isometric,
    /// Look along the slice axis.
    Slice,
    /// Fit the whole volume in the viewport.
    Fit,
}

/// Result of [`camera_panel`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraPanelOutput {
    /// Projection or field of view was edited in place.
    pub changed: bool,
    pub request: Option<ViewRequest>,
}

/// Camera panel. Edits `projection` and `fov_y_deg` in place.
pub fn camera_panel(ui: &mut Ui, cam: &mut CameraState) -> CameraPanelOutput {
    let mut out = CameraPanelOutput::default();
    out.changed |= repair(&mut cam.fov_y_deg, 30.0);
    cam.fov_y_deg = cam.fov_y_deg.clamp(5.0, 120.0);

    egui::Grid::new("rvox_views").num_columns(3).spacing([4.0, 4.0]).show(ui, |ui| {
        let mut b = |ui: &mut Ui, name: &str, tip: &str, r: ViewRequest| {
            if ui.button(name).on_hover_text(tip).clicked() {
                out.request = Some(r);
            }
        };
        b(ui, "Front", "View from the front (-Y side)", ViewRequest::Front);
        b(ui, "Back", "View from the back", ViewRequest::Back);
        b(ui, "Left", "View from the left", ViewRequest::Left);
        ui.end_row();
        b(ui, "Right", "View from the right", ViewRequest::Right);
        b(ui, "Top", "View from above", ViewRequest::Top);
        b(ui, "Bottom", "View from below", ViewRequest::Bottom);
        ui.end_row();
        b(ui, "Iso", "Isometric three-quarter view", ViewRequest::Isometric);
        b(ui, "Slice", "Look along the slice axis (like a CT slice)", ViewRequest::Slice);
        b(ui, "Fit", "Frame the whole volume", ViewRequest::Fit);
        ui.end_row();
    });

    ui.horizontal(|ui| {
        ui.label("Projection");
        out.changed |= ui.selectable_value(&mut cam.projection, Projection::Perspective, "Perspective").changed();
        out.changed |= ui.selectable_value(&mut cam.projection, Projection::Orthographic, "Orthographic").changed();
    });
    out.changed |= ui
        .add(egui::Slider::new(&mut cam.fov_y_deg, 5.0..=120.0).suffix("°").text("field of view"))
        .on_hover_text("Vertical field of view. Also sets the framing in orthographic mode.")
        .changed();
    out
}
