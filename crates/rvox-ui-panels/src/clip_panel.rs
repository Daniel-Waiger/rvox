//! Clipping box and cutting plane panel.

use crate::util::{MIN_GAP, range_sliders, repair};
use egui::Ui;
use rvox_core::glam::Vec3;
use rvox_core::{ClipBox, ClipPlane};

/// Intent returned by [`clip_panel`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipRequest {
    /// Set the plane normal to the camera's view direction (the app does it).
    PlaneFromView,
}

/// Result of [`clip_panel`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClipPanelOutput {
    pub changed: bool,
    pub request: Option<ClipRequest>,
}

/// Plane offset range: the volume's half diagonal is at most ~0.87 world units.
pub const PLANE_OFFSET_RANGE: f32 = 1.0;

/// Flip a plane to remove the opposite half-space (same plane, opposite normal).
pub fn flip_plane(p: &mut ClipPlane) {
    p.normal = -p.normal;
    p.offset = -p.offset;
}

/// Make the normal a finite unit vector.
pub fn sanitize_plane(p: &mut ClipPlane) -> bool {
    let before = *p;
    if !p.normal.is_finite() || p.normal.length_squared() < 1e-12 {
        p.normal = Vec3::Z;
    } else {
        p.normal = p.normal.normalize();
    }
    repair(&mut p.offset, 0.0);
    p.offset = p.offset.clamp(-PLANE_OFFSET_RANGE, PLANE_OFFSET_RANGE);
    *p != before
}

/// Clip box and plane editor.
pub fn clip_panel(ui: &mut Ui, clip_box: &mut ClipBox, plane: &mut ClipPlane) -> ClipPanelOutput {
    let mut out = ClipPanelOutput::default();

    // Repair non-finite components, then make ranges valid.
    for k in 0..3 {
        repair(&mut clip_box.min[k], 0.0);
        repair(&mut clip_box.max[k], 1.0);
    }

    ui.label("Clipping box (fraction of the volume)");
    for (axis, label) in ["X (columns)", "Y (rows)", "Z (slices)"].into_iter().enumerate() {
        let (mut lo, mut hi) = (clip_box.min[axis], clip_box.max[axis]);
        if range_sliders(ui, label, &mut lo, &mut hi, 0.0, 1.0, MIN_GAP) {
            clip_box.min[axis] = lo;
            clip_box.max[axis] = hi;
            out.changed = true;
        }
    }
    if ui.add_enabled(!clip_box.is_full(), egui::Button::new("Reset box")).clicked() {
        *clip_box = ClipBox::default();
        out.changed = true;
    }

    ui.separator();
    out.changed |= sanitize_plane(plane);
    out.changed |= ui.checkbox(&mut plane.enabled, "Cutting plane").on_hover_text("Removes everything on the normal side of the plane.").changed();
    ui.add_enabled_ui(plane.enabled, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("Normal");
            for (name, n) in [("+X", Vec3::X), ("-X", Vec3::NEG_X), ("+Y", Vec3::Y), ("-Y", Vec3::NEG_Y), ("+Z", Vec3::Z), ("-Z", Vec3::NEG_Z)] {
                if ui.selectable_label((plane.normal - n).length() < 1e-4, name).clicked() {
                    plane.normal = n;
                    out.changed = true;
                }
            }
            if ui.button("From view").on_hover_text("Use the current viewing direction as the plane normal").clicked() {
                out.request = Some(ClipRequest::PlaneFromView);
            }
        });
        let n = plane.normal;
        ui.small(format!("n = ({:.2}, {:.2}, {:.2})", n.x, n.y, n.z));
        out.changed |= ui
            .add(egui::Slider::new(&mut plane.offset, -PLANE_OFFSET_RANGE..=PLANE_OFFSET_RANGE).fixed_decimals(3).text("offset"))
            .on_hover_text("Signed distance from the volume centre along the normal (world units, longest edge = 1).")
            .changed();
        if ui.button("Flip").on_hover_text("Remove the opposite side of the plane").clicked() {
            flip_plane(plane);
            out.changed = true;
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flip_keeps_plane() {
        let mut p = ClipPlane { enabled: true, normal: Vec3::X, offset: 0.25 };
        flip_plane(&mut p);
        assert_eq!((p.normal, p.offset), (Vec3::NEG_X, -0.25));
        // The plane point n*offset is unchanged.
        assert_eq!(p.normal * p.offset, Vec3::X * 0.25);
    }

    #[test]
    fn sanitize() {
        let mut p = ClipPlane { enabled: true, normal: Vec3::ZERO, offset: f32::NAN };
        assert!(sanitize_plane(&mut p));
        assert_eq!((p.normal, p.offset), (Vec3::Z, 0.0));
        let mut p = ClipPlane { enabled: false, normal: Vec3::new(0.0, 3.0, 0.0), offset: 9.0 };
        sanitize_plane(&mut p);
        assert_eq!((p.normal, p.offset), (Vec3::Y, 1.0));
        assert!(!sanitize_plane(&mut p));
    }
}
