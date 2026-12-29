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
        let mut b = |ui: &mut Ui, name: &str, topic: &str, r: ViewRequest| {
            if rvox_ui_help::tip(ui.button(name), topic).clicked() {
                out.request = Some(r);
            }
        };
        b(ui, "Front", "camera.view.front", ViewRequest::Front);
        b(ui, "Back", "camera.view.back", ViewRequest::Back);
        b(ui, "Left", "camera.view.left", ViewRequest::Left);
        ui.end_row();
        b(ui, "Right", "camera.view.right", ViewRequest::Right);
        b(ui, "Top", "camera.view.top", ViewRequest::Top);
        b(ui, "Bottom", "camera.view.bottom", ViewRequest::Bottom);
        ui.end_row();
        b(ui, "Iso", "camera.view.iso", ViewRequest::Isometric);
        b(ui, "Slice", "camera.view.slice", ViewRequest::Slice);
        b(ui, "Fit", "camera.view.fit", ViewRequest::Fit);
        ui.end_row();
    });

    ui.horizontal(|ui| {
        rvox_ui_help::tip(ui.label("Projection"), "camera.projection");
        out.changed |= rvox_ui_help::tip(ui.selectable_value(&mut cam.projection, Projection::Perspective, "Perspective"), "camera.projection").changed();
        out.changed |= rvox_ui_help::tip(ui.selectable_value(&mut cam.projection, Projection::Orthographic, "Orthographic"), "camera.projection").changed();
    });
    rvox_ui_help::advanced(ui, "camera", |ui| {
        out.changed |= rvox_ui_help::tip(ui.add(egui::Slider::new(&mut cam.fov_y_deg, 5.0..=120.0).suffix("°").text("field of view")), "camera.fov").changed();
    });
    out
}
