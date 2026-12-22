//! Render settings panel.

use crate::util::{MIN_GAP, range_sliders_with, repair};
use egui::Ui;
use rvox_ui_help::tip;
use rvox_core::glam::Vec3;
use rvox_core::{RenderMode, RenderSettings, Sampling};

/// Light direction (towards the light, view space) as (azimuth, elevation) in degrees.
/// Azimuth 0 = straight at the viewer (+Z), positive towards +X.
pub fn dir_to_angles(d: Vec3) -> (f32, f32) {
    let d = if d.is_finite() && d.length_squared() > 1e-12 { d.normalize() } else { Vec3::Z };
    (d.x.atan2(d.z).to_degrees(), d.y.clamp(-1.0, 1.0).asin().to_degrees())
}

/// Inverse of [`dir_to_angles`]; returns a unit vector.
pub fn angles_to_dir(az_deg: f32, el_deg: f32) -> Vec3 {
    let (az, el) = (az_deg.to_radians(), el_deg.to_radians());
    Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos())
}

fn slider(ui: &mut Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>, label: &str, topic: &str) -> bool {
    tip(ui.add(egui::Slider::new(v, range).text(label)), topic).changed()
}

/// Render settings editor. Returns true when anything changed.
pub fn render_panel(ui: &mut Ui, s: &mut RenderSettings) -> bool {
    let mut changed = false;
    changed |= repair(&mut s.quality, 1.0);
    changed |= repair(&mut s.opacity_scale, 1.0);
    changed |= repair(&mut s.iso_level, 0.5);

    egui::Grid::new("rvox_render_main").num_columns(2).show(ui, |ui| {
        tip(ui.label("Mode"), "render.mode");
        let name = |m: RenderMode| match m {
            RenderMode::Composite => "Composite",
            RenderMode::Mip => "Max intensity (MIP)",
            RenderMode::MinIp => "Min intensity",
            RenderMode::Average => "Average (X-ray)",
            RenderMode::Isosurface => "Isosurface",
        };
        let combo = egui::ComboBox::from_id_salt("rvox_mode").selected_text(name(s.mode)).show_ui(ui, |ui| {
            for m in [RenderMode::Composite, RenderMode::Mip, RenderMode::MinIp, RenderMode::Average, RenderMode::Isosurface] {
                changed |= ui.selectable_value(&mut s.mode, m, name(m)).changed();
            }
        });
        tip(combo.response, "render.mode");
        ui.end_row();
        tip(ui.label("Sampling"), "render.sampling");
        ui.horizontal(|ui| {
            changed |= tip(ui.selectable_value(&mut s.sampling, Sampling::Nearest, "Nearest"), "render.sampling").changed();
            changed |= tip(ui.selectable_value(&mut s.sampling, Sampling::Linear, "Linear"), "render.sampling").changed();
        });
        ui.end_row();
    });

    changed |= slider(ui, &mut s.quality, 0.25..=4.0, "quality", "render.quality");
    changed |= slider(ui, &mut s.opacity_scale, 0.0..=4.0, "opacity", "render.opacity");
    if s.mode == RenderMode::Isosurface {
        changed |= slider(ui, &mut s.iso_level, 0.0..=1.0, "iso level", "render.iso");
    }
    let [w0, w1] = &mut s.window;
    changed |= range_sliders_with(ui, "Window", w0, w1, 0.0, 1.0, MIN_GAP, "render.window");

    ui.separator();
    let lighting = ui.collapsing("Lighting", |ui| {
        let l = &mut s.lighting;
        changed |= tip(ui.checkbox(&mut l.enabled, "Enabled"), "render.light.enabled").changed();
        ui.add_enabled_ui(l.enabled, |ui| {
            changed |= repair(&mut l.ambient, 0.35);
            changed |= repair(&mut l.diffuse, 0.7);
            changed |= repair(&mut l.specular, 0.25);
            changed |= repair(&mut l.shininess, 24.0);
            changed |= slider(ui, &mut l.ambient, 0.0..=1.0, "ambient", "render.light.ambient");
            changed |= slider(ui, &mut l.diffuse, 0.0..=1.0, "diffuse", "render.light.diffuse");
            changed |= slider(ui, &mut l.specular, 0.0..=1.0, "specular", "render.light.specular");
            changed |= slider(ui, &mut l.shininess, 1.0..=128.0, "shininess", "render.light.shininess");
            let (mut az, mut el) = dir_to_angles(l.light_dir);
            let a = tip(ui.add(egui::Slider::new(&mut az, -180.0..=180.0).suffix("°").text("azimuth")), "render.light.azimuth").changed();
            let e = tip(ui.add(egui::Slider::new(&mut el, -90.0..=90.0).suffix("°").text("elevation")), "render.light.elevation").changed();
            if a || e {
                l.light_dir = angles_to_dir(az, el);
                changed = true;
            }
        });
    });

    tip(lighting.header_response, "render.lighting");

    let background = ui.collapsing("Background", |ui| {
        ui.horizontal(|ui| {
            tip(ui.label("Top"), "render.background.top");
            changed |= tip(ui.color_edit_button_rgb(&mut s.background.top), "render.background.top").changed();
            tip(ui.label("Bottom"), "render.background.bottom");
            changed |= tip(ui.color_edit_button_rgb(&mut s.background.bottom), "render.background.bottom").changed();
        });
    });
    tip(background.header_response, "render.background");

    changed |= tip(ui.checkbox(&mut s.jitter, "Jitter"), "render.jitter").changed();
    ui.horizontal(|ui| {
        changed |= tip(ui.checkbox(&mut s.show_bbox, "Box"), "render.box").changed();
        changed |= tip(ui.checkbox(&mut s.show_axes, "Axes"), "render.axes").changed();
        changed |= tip(ui.checkbox(&mut s.show_scale_bar, "Scale bar"), "render.scale-bar").changed();
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_roundtrip() {
        for d in [Vec3::new(0.3, 0.4, 1.0), Vec3::new(-1.0, 0.2, -0.5), Vec3::Y, Vec3::Z] {
            let (a, e) = dir_to_angles(d);
            assert!((angles_to_dir(a, e) - d.normalize()).length() < 1e-4, "{d:?}");
        }
        assert_eq!(dir_to_angles(Vec3::ZERO).0, 0.0);
        let (a, e) = dir_to_angles(Vec3::NAN);
        assert!(a.is_finite() && e.is_finite());
    }
}
