//! Direct state changes of a tour (the commands that are not worth clicking). Each one is a thin
//! call into the existing application / state methods.

use super::script::{CameraOp, Cmd, CuttingPlane, IndexSpec, PlaneName, PlaneSel, RecorderOp, StepName, TabName, ToolName, WindowName};
use crate::app::{ExportKind, RvoxApp, Tab, analysis};
use crate::slicetab::Layout;
use egui::Context;
use glam::Vec2;
use rvox_core::{Decimation, Volume};
use rvox_proc::Axis;
use rvox_ui_slice::{ListView, MeasureAction};

pub fn axis_of(p: PlaneName) -> Axis {
    match p {
        PlaneName::Xy => Axis::Z,
        PlaneName::Xz => Axis::Y,
        PlaneName::Yz => Axis::X,
    }
}

pub fn plane_of(a: Axis) -> PlaneName {
    match a {
        Axis::Z => PlaneName::Xy,
        Axis::Y => PlaneName::Xz,
        Axis::X => PlaneName::Yz,
    }
}

/// Slice index from a spec, for a stack of `n` slices.
pub fn index_of(spec: IndexSpec, n: u32) -> Result<u32, String> {
    let last = n.saturating_sub(1);
    match spec {
        IndexSpec::Abs(i) if i > last => Err(format!("slice index {i} is outside 0..{last}")),
        IndexSpec::Abs(i) => Ok(i),
        IndexSpec::Frac(f) => Ok(((f * last as f32).round() as u32).min(last)),
    }
}

fn volume(app: &RvoxApp) -> Result<Volume, String> {
    app.state.volume.clone().ok_or_else(|| "no dataset is loaded (use `open` or `phantom`, then `wait loaded`)".to_string())
}

/// Run one state command. `ctx` is needed for the side-panel sections.
pub fn run_action(app: &mut RvoxApp, ctx: &Context, cmd: &Cmd) -> Result<(), String> {
    match cmd {
        Cmd::WindowSize { .. } => {} // handled by the runner (needs the viewport)
        Cmd::Open(p) => {
            if !p.exists() {
                return Err(format!("{} does not exist", p.display()));
            }
            app.state.open_path(p);
        }
        Cmd::Phantom { size, noise } => app.state.load_noisy_phantom(*size, *noise),
        Cmd::LoadOptions { step, cache } => {
            let o = &mut app.state.settings.load_options;
            if let Some(s) = step {
                o.decimation = match s {
                    Some(n) => Decimation::Fixed(*n),
                    None => Decimation::Auto,
                };
            }
            if let Some(c) = cache {
                o.use_cache = *c;
            }
        }
        Cmd::Reload => app.state.reload(),
        Cmd::Crash => panic!("the tour command `crash` stopped the program on purpose"),
        Cmd::Tab(t) => match t {
            TabName::View3d => app.set_tab(Tab::View3d),
            TabName::Slice => app.set_tab(Tab::Slice),
            TabName::Analysis => app.set_tab(Tab::Analysis),
            TabName::Datasets => analysis::steps::go(app, analysis::Step::Scans),
            TabName::Compare => analysis::steps::go(app, analysis::Step::Compare),
        },
        Cmd::Step(s) => {
            // Without a project the steps need the choice of the start page.
            app.analysis.without_project |= !app.analysis.has_project();
            let step = match s {
                StepName::Mask => analysis::Step::Mask,
                StepName::Train => analysis::Step::Train,
                StepName::Check => analysis::Step::Check,
                StepName::Count => analysis::Step::Count,
                StepName::Review => analysis::Step::Review,
                StepName::Compare => analysis::Step::Compare,
                StepName::Scans => analysis::Step::Scans,
            };
            analysis::steps::go(app, step);
        }
        Cmd::Picture(slices) => {
            analysis::steps::look_at(app, if *slices { analysis::Picture::Slices } else { analysis::Picture::Volume });
        }
        Cmd::Plane(p) => {
            let v = app.state.volume.clone();
            match p {
                PlaneSel::Ortho => app.slice.set_layout(Layout::Ortho, v.as_ref()),
                other => {
                    app.slice.set_layout(Layout::Single, v.as_ref());
                    let axis = axis_of(match other {
                        PlaneSel::Xy => PlaneName::Xy,
                        PlaneSel::Xz => PlaneName::Xz,
                        _ => PlaneName::Yz,
                    });
                    app.slice.set_plane(axis, v.as_ref());
                }
            }
        }
        Cmd::Slice { plane, index } => {
            let v = volume(app)?;
            let axis = axis_of(*plane);
            let i = index_of(*index, rvox_proc::slice_count(&v, axis))?;
            app.slice.set_index_of(axis, i, &v);
        }
        Cmd::Crosshair { x, y, z } => {
            let v = volume(app)?;
            for (axis, spec) in [(Axis::X, x), (Axis::Y, y), (Axis::Z, z)] {
                let i = index_of(*spec, rvox_proc::slice_count(&v, axis))?;
                app.slice.set_index_of(axis, i, &v);
            }
        }
        Cmd::Tool(t) => {
            use rvox_ui_slice::Tool;
            app.slice.tool = match t {
                ToolName::Pointer => Tool::Pointer,
                ToolName::Line => Tool::Line,
                ToolName::Freehand => Tool::Freehand,
                ToolName::Polygon => Tool::Polygon,
                ToolName::Wand => Tool::Wand,
            };
        }
        Cmd::ToolOption { tolerance, eight, smoothing } => {
            if let Some(t) = tolerance {
                app.slice.opts.wand_tolerance = *t;
            }
            if let Some(s) = smoothing {
                app.slice.opts.wand_smooth = (*s).min(rvox_measure::MAX_WAND_SMOOTH);
            }
            if let Some(e) = eight {
                app.slice.opts.wand_eight_connected = *e;
            }
        }
        Cmd::ListView { by_label } => app.slice.panel.view = if *by_label { ListView::ByLabel } else { ListView::All },
        Cmd::Label(t) => app.slice.new_label = t.clone(),
        Cmd::ClearMeasurements => {
            let v = app.state.volume.clone();
            let _ = app.slice.apply_panel_action(MeasureAction::Clear, v.as_ref());
        }
        Cmd::RenderMode(m) => edit_render(app, |r| r.mode = *m),
        Cmd::Quality(q) => edit_render(app, |r| r.quality = *q),
        Cmd::Sampling(s) => edit_render(app, |r| r.sampling = *s),
        Cmd::IntensityWindow(w) => {
            let w = match w {
                Some(w) => *w,
                None => match &app.state.histogram {
                    Some(h) => rvox_proc::auto_window(h, 0.5, 99.9),
                    None => return Err("there is no histogram yet (`wait loaded` first)".into()),
                },
            };
            edit_render(app, |r| r.window = w);
        }
        Cmd::Preset(name) => {
            if !app.state.apply_preset(name) {
                return Err(format!("unknown transfer-function preset {name:?}; available: {}", rvox_tf::preset_names().join(", ")));
            }
        }
        Cmd::Opacity(o) => edit_render(app, |r| r.opacity_scale = *o),
        Cmd::Lighting(on) => edit_render(app, |r| r.lighting.enabled = *on),
        Cmd::Light { azimuth, elevation, intensity } => {
            // Like the sliders of the panel: the angles are as seen with the camera of this moment.
            let rotation = app.state.camera.rotation;
            edit_render(app, |r| {
                let seen = rvox_ui_panels::render_panel::angles_to_dir(*azimuth, *elevation);
                r.lighting.light_dir = rvox_ui_panels::light::dir_from_view(seen, r.lighting.space, rotation);
                if let Some(i) = intensity {
                    r.lighting.intensity = *i;
                }
            });
        }
        Cmd::Background { top, bottom } => edit_render(app, |r| r.background = rvox_core::Background { top: *top, bottom: *bottom }),
        Cmd::ClipBox(b) => edit_render(app, |r| r.clip_box = *b),
        Cmd::ClipReset => app.state.reset_clip_box(),
        Cmd::CuttingPlane(c) => match c {
            CuttingPlane::Off => edit_render(app, |r| r.clip_plane.enabled = false),
            CuttingPlane::On => edit_render(app, |r| r.clip_plane.enabled = true),
            CuttingPlane::FromView => app.state.plane_from_view(),
        },
        Cmd::Camera(CameraOp::View(v)) => rvox_camera::set_view(&mut app.state.camera, *v),
        Cmd::Camera(CameraOp::Fit) => app.state.fit_camera(),
        Cmd::Orbit { yaw, pitch } => {
            let vp = Vec2::new(1000.0, 1000.0);
            let k = std::f32::consts::TAU / vp.x;
            rvox_camera::orbit(&mut app.state.camera, Vec2::new(yaw.to_radians() / k, pitch.to_radians() / k), vp);
        }
        Cmd::Zoom(f) => {
            let (w, h) = app.viewport_px;
            let vp = if w > 0 && h > 0 { Vec2::new(w as f32, h as f32) } else { Vec2::new(1000.0, 1000.0) };
            rvox_camera::zoom_at(&mut app.state.camera, *f, vp * 0.5, vp);
        }
        Cmd::Projection(p) => app.state.set_projection(*p),
        Cmd::Overlays { bbox, axes, scale_bar } => edit_render(app, |r| {
            if let Some(b) = bbox {
                r.show_bbox = *b;
            }
            if let Some(a) = axes {
                r.show_axes = *a;
            }
            if let Some(s) = scale_bar {
                r.show_scale_bar = *s;
            }
        }),
        Cmd::Panels { side, timeline } => {
            if let Some(s) = side {
                app.show_side = *s;
            }
            if let Some(t) = timeline {
                app.show_timeline = *t;
            }
        }
        Cmd::Section { name, open } => {
            let key = super::section_key(name);
            let id = ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::unique(("rvox_tour_section", key.clone())))).ok_or_else(|| format!("section {name:?} is not on the screen (is its tab shown?)"))?;
            let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(ctx, id, false);
            st.set_open(*open);
            st.store(ctx);
        }
        Cmd::Fold { key, open } => {
            let key = if key.contains('.') { key.clone() } else { format!("advanced.{key}") };
            let mut folds = rvox_ui_help::open_folds(ctx);
            if *open { folds.insert(key) } else { folds.remove(&key) };
            rvox_ui_help::set_open_folds(ctx, folds);
        }
        Cmd::Show(w) => match w {
            WindowName::Export => app.open_export(ExportKind::Image),
            WindowName::ExportMovie => app.open_export(ExportKind::Movie),
            WindowName::Diagnostics => app.open_diagnostics(),
            WindowName::SystemCheck => super::super::system_check::open_asked(app, ctx),
            WindowName::LoadOptions => app.show_load_options = true,
            WindowName::Log => app.show_log = true,
            WindowName::Help => app.show_help = true,
            WindowName::About => app.show_about = true,
        },
        Cmd::CloseWindows => {
            app.show_log = false;
            app.show_help = false;
            app.show_about = false;
            app.show_load_options = false;
            app.export.open = false;
            app.diag.open = false;
            app.export_done = None;
            app.state.error_dialog = None;
        }
        Cmd::Recorder(op) => match op {
            RecorderOp::AddKeyframe => app.state.add_keyframe(),
            RecorderOp::Turntable(s) => app.state.make_turntable(*s),
            RecorderOp::Clear => app.state.clear_animation(),
            RecorderOp::Play => {
                if app.state.anim.keyframes.is_empty() {
                    return Err("the movie has no keyframes (use `recorder turntable` or `recorder add-keyframe`)".into());
                }
                if app.state.timeline.time >= app.state.anim.duration() {
                    app.state.timeline.time = 0.0;
                }
                app.state.timeline.playing = true;
            }
            RecorderOp::Stop => app.state.timeline.playing = false,
            RecorderOp::Time(t) => {
                app.state.timeline.playing = false;
                app.state.timeline.time = (*t).min(app.state.anim.duration());
            }
        },
        other => return Err(format!("internal error: {other:?} is not a state action")),
    }
    Ok(())
}

fn edit_render(app: &mut RvoxApp, f: impl FnOnce(&mut rvox_core::RenderSettings)) {
    let old = app.state.render;
    f(&mut app.state.render);
    app.state.note_render_edit(&old);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_and_plane_names_round_trip() {
        for p in [PlaneName::Xy, PlaneName::Xz, PlaneName::Yz] {
            assert_eq!(plane_of(axis_of(p)), p);
        }
        assert_eq!(axis_of(PlaneName::Xy), Axis::Z);
    }

    #[test]
    fn slice_indices() {
        assert_eq!(index_of(IndexSpec::Abs(0), 10), Ok(0));
        assert_eq!(index_of(IndexSpec::Abs(9), 10), Ok(9));
        assert!(index_of(IndexSpec::Abs(10), 10).unwrap_err().contains("outside 0..9"));
        assert_eq!(index_of(IndexSpec::Frac(0.5), 11), Ok(5));
        assert_eq!(index_of(IndexSpec::Frac(1.0), 11), Ok(10));
        assert_eq!(index_of(IndexSpec::Frac(0.0), 1), Ok(0));
    }
}
