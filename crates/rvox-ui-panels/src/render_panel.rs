//! Render settings panel.

use crate::light::{self, DEFAULT_POINT_DISTANCE, LightPreset, dir_from_view, dir_in_view, repair_lighting, set_light_space};
use crate::util::{MIN_GAP, range_sliders_with, repair};
use egui::Ui;
use rvox_ui_help::tip;
use rvox_core::glam::{Quat, Vec3};
use rvox_core::{LightSpace, Lighting, RenderMode, RenderSettings, Sampling};

/// Light direction (towards the light, view space) as (azimuth, elevation) in degrees.
/// Azimuth 0 = straight at the viewer (+Z), positive towards +X.
///
/// With `d = (x, y, z)` scaled to length 1: `azimuth = atan2(x, z)` is the angle left or right,
/// measured in the horizontal plane; `elevation = asin(y)` is the height above that plane.
/// Example: (1, 0, 1) gives azimuth 45, elevation 0. A zero direction counts as +Z.
pub fn dir_to_angles(d: Vec3) -> (f32, f32) {
    let d = if d.is_finite() && d.length_squared() > 1e-12 { d.normalize() } else { Vec3::Z };
    (d.x.atan2(d.z).to_degrees(), d.y.clamp(-1.0, 1.0).asin().to_degrees())
}

/// Inverse of [`dir_to_angles`]; returns a unit vector.
///
/// `x = cos(el) * sin(az)`, `y = sin(el)`, `z = cos(el) * cos(az)`. The elevation sets the
/// height; what is left of the length, `cos(el)`, is split between right (`x`) and towards the
/// viewer (`z`) by the azimuth. Example: azimuth 90, elevation 0 gives (1, 0, 0) = from the right.
pub fn angles_to_dir(az_deg: f32, el_deg: f32) -> Vec3 {
    let (az, el) = (az_deg.to_radians(), el_deg.to_radians());
    Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos())
}

fn slider(ui: &mut Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>, label: &str, topic: &str) -> bool {
    tip(ui.add(egui::Slider::new(v, range).text(label)), topic).changed()
}

/// The controls of the light source inside the Lighting group. `camera_rotation` is used for a
/// light that is fixed to the specimen: the ball, the angles and the presets always mean
/// "as you see it now". Returns true when anything changed.
fn light_source_controls(ui: &mut Ui, l: &mut Lighting, camera_rotation: Quat) -> bool {
    let mut changed = false;
    let seen = dir_in_view(l.light_dir, l.space, camera_rotation);
    let mut pick = None;

    let (mut az, mut el) = dir_to_angles(seen);
    let a = tip(ui.add(egui::Slider::new(&mut az, -180.0..=180.0).suffix("°").text("azimuth")), "render.light.azimuth").changed();
    let e = tip(ui.add(egui::Slider::new(&mut el, -90.0..=90.0).suffix("°").text("elevation")), "render.light.elevation").changed();
    if a || e {
        pick = Some(angles_to_dir(az, el));
    }
    changed |= slider(ui, &mut l.intensity, 0.0..=Lighting::MAX_INTENSITY, "intensity", "render.light.intensity");

    ui.horizontal(|ui| {
        let (ball, picked) = light::light_ball(ui, seen);
        tip(ball, "render.light.ball");
        pick = picked.or(pick);
        ui.vertical(|ui| {
            for preset in LightPreset::ALL {
                if tip(ui.button(preset.label()), "render.light.presets").clicked() {
                    pick = Some(preset.view_dir());
                }
            }
            if tip(ui.button("Reset"), "render.light.reset").clicked() {
                let reset = Lighting { enabled: l.enabled, ..Default::default() };
                changed |= *l != reset;
                *l = reset;
                pick = None;
            }
        });
    });
    if let Some(view) = pick {
        let dir = dir_from_view(view, l.space, camera_rotation);
        changed |= dir != l.light_dir;
        l.light_dir = dir;
    }

    ui.horizontal(|ui| {
        tip(ui.label("Light moves with"), "render.light.space");
        for (space, name) in [(LightSpace::Camera, "Camera"), (LightSpace::Specimen, "Specimen")] {
            if tip(ui.selectable_label(l.space == space, name), "render.light.space").clicked() && l.space != space {
                set_light_space(l, space, camera_rotation);
                changed = true;
            }
        }
    });

    // The last distance is kept, so that switching the point light off and on does not lose it.
    let memory = egui::Id::unique("rvox_light_distance");
    let mut point = l.point_distance.is_some();
    let mut distance = l.point_distance.unwrap_or_else(|| ui.data(|d| d.get_temp(memory)).unwrap_or(DEFAULT_POINT_DISTANCE));
    if tip(ui.checkbox(&mut point, "Point light"), "render.light.point").changed() {
        l.point_distance = point.then_some(distance);
        changed = true;
    }
    ui.add_enabled_ui(point, |ui| {
        let (near, far) = Lighting::POINT_DISTANCE_RANGE;
        let moved = tip(ui.add(egui::Slider::new(&mut distance, near..=far).logarithmic(true).text("distance")), "render.light.distance").changed();
        if moved && point {
            l.point_distance = Some(distance);
            changed = true;
        }
    });
    ui.data_mut(|d| d.insert_temp(memory, distance));
    changed
}

/// Render settings editor. Returns true when anything changed.
///
/// Same as [`render_panel_in_view`] for a camera that is not turned.
pub fn render_panel(ui: &mut Ui, s: &mut RenderSettings) -> bool {
    render_panel_in_view(ui, s, Quat::IDENTITY)
}

/// Render settings editor for the 3-D view with the given camera rotation
/// (`CameraState::rotation`). Returns true when anything changed.
pub fn render_panel_in_view(ui: &mut Ui, s: &mut RenderSettings, camera_rotation: Quat) -> bool {
    let mut changed = false;
    changed |= repair(&mut s.quality, 1.0);
    changed |= repair(&mut s.opacity_scale, 1.0);
    changed |= repair(&mut s.iso_level, 0.5);
    changed |= repair_lighting(&mut s.lighting);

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
            changed |= slider(ui, &mut l.ambient, 0.0..=1.0, "ambient", "render.light.ambient");
            changed |= slider(ui, &mut l.diffuse, 0.0..=1.0, "diffuse", "render.light.diffuse");
            changed |= slider(ui, &mut l.specular, 0.0..=1.0, "specular", "render.light.specular");
            changed |= slider(ui, &mut l.shininess, 1.0..=128.0, "shininess", "render.light.shininess");
            changed |= light_source_controls(ui, l, camera_rotation);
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
