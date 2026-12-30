//! The side panels: the groups **Look** and **Tools** of the tabs 3D view and Slices, and the window
//! with the load options. The side panel of the Analysis tab is in `analysis/steps.rs`.

use super::{DialogKind, ExportKind, RvoxApp, Tab, analysis, crop, system_check};
use crate::sections;
use crate::slicetab::{Layout, PanelEffect, axis_slot, plane_color, plane_label};
use egui::Color32;
use rvox_core::Volume;
use rvox_proc::Axis;
use rvox_ui_help::{advanced, info_button, tip};
use rvox_ui_panels as panels;
use rvox_ui_panels::{ClipRequest, TimelineAction};
use rvox_ui_slice::{MeasurePanelExtras, label_color32, measure_panel_with};
use rvox_ui_tf::TfAction;

impl RvoxApp {
    pub(super) fn side_panel(&mut self, ui: &mut egui::Ui) {
        let force = self.sections_force;
        // The Slices tab needs room for the measurement table, so it keeps its own width.
        let (id, default, max) = match self.tab {
            Tab::View3d => ("side", 360.0, 640.0),
            Tab::Slice => ("side_slice", 860.0, 1100.0),
            Tab::Analysis => ("side_analysis", 420.0, 900.0),
        };
        egui::Panel::right(id).default_size(default).size_range(280.0..=max).show(ui, |ui| {
            rvox_ui_help::record_rect(ui.ctx(), "region.panel.side", ui.max_rect().expand(8.0));
            egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| match self.tab {
                Tab::View3d => {
                    sections::group(ui, "Look", "layout.look", |ui| self.look_sections(ui, force));
                    sections::group(ui, "Tools", "layout.tools", |ui| self.tool_sections(ui, force));
                }
                Tab::Slice => {
                    sections::group(ui, "Look", "layout.look", |ui| {
                        // Closed at the start, so that Measure is in view.
                        self.dataset_section(ui, false, force);
                        self.slice_section(ui, force);
                    });
                    sections::group(ui, "Tools", "layout.tools", |ui| self.measure_section(ui, force));
                }
                Tab::Analysis => analysis::steps::side(self, ui, force),
            });
        });
    }

    // ---------------------------------------------------------------- 3D view

    fn look_sections(&mut self, ui: &mut egui::Ui, force: Option<bool>) {
        let ctx = ui.ctx().clone();
        self.dataset_section(ui, true, force);
        sections::section(ui, "Render", true, force, |ui| {
            let old = self.state.render;
            let rotation = self.state.camera.rotation;
            let mut changed = panels::render_panel(ui, &mut self.state.render);
            advanced(ui, "render", |ui| {
                changed |= panels::render_panel_advanced(ui, &mut self.state.render, rotation);
                ui.horizontal(|ui| {
                    tip(ui.label("Quality while moving"), "render.interactive-quality");
                    let slider = egui::Slider::new(&mut self.state.settings.interactive_quality, 0.1..=2.0).logarithmic(true);
                    if tip(ui.add(slider), "render.interactive-quality").changed() {
                        self.state.mark_settings_dirty();
                    }
                });
            });
            if changed {
                self.state.note_render_edit(&old);
            }
        });
        sections::section(ui, "Colours", true, force, |ui| {
            let names: Vec<&str> = self.preset_names.iter().map(String::as_str).collect();
            let mut action = self.tf_editor.show_presets(ui, &self.state.tf, &names);
            if let Some(h) = &self.state.histogram
                && self.hist_view.show(ui, h, &mut self.state.render.window)
            {
                self.state.window_touched = true;
            }
            advanced(ui, "colours", |ui| {
                self.tf_editor.window = self.state.render.window;
                let out = self.tf_editor.show(ui, &mut self.state.tf, self.state.histogram.as_ref(), Some(&self.state.lut));
                if out.changed {
                    self.state.rebake();
                }
                action = out.action.or(action);
            });
            match action {
                Some(TfAction::PresetChosen(i)) => {
                    if let Some(n) = self.preset_names.get(i).cloned() {
                        self.state.apply_preset(&n);
                    }
                }
                Some(TfAction::LoadRequested) => self.open_dialog(&ctx, DialogKind::TfLoad),
                Some(TfAction::SaveRequested) => self.open_dialog(&ctx, DialogKind::TfSave),
                Some(TfAction::ImportCtvoxRequested) => self.open_dialog(&ctx, DialogKind::TfImport),
                Some(TfAction::ResetRequested) => self.state.reset_tf(),
                None => {}
            }
        });
        sections::section(ui, "Clipping", false, force, |ui| {
            let r = &mut self.state.render;
            let out = panels::clip_panel(ui, &mut r.clip_box, &mut r.clip_plane);
            if out.request == Some(ClipRequest::PlaneFromView) {
                self.state.plane_from_view();
            }
        });
        sections::section(ui, "Camera", false, force, |ui| {
            let out = panels::camera_panel(ui, &mut self.state.camera);
            if let Some(r) = out.request {
                self.state.request_view(r);
            }
        });
    }

    /// The facts of the loaded volume, with one line about how it was loaded.
    fn dataset_section(&mut self, ui: &mut egui::Ui, open: bool, force: Option<bool>) {
        sections::section(ui, "Dataset", open, force, |ui| {
            let stack = self.state.load_info.as_ref().and_then(|i| i.stack.as_deref());
            panels::info_panel(ui, self.state.volume.as_ref(), stack);
            ui.horizontal_wrapped(|ui| {
                if let Some(v) = &self.state.volume {
                    tip(ui.label(load_line(v)), "load.line");
                }
                if tip(ui.button("Load options..."), "load.line").clicked() {
                    self.show_load_options = true;
                }
            });
            let extra = self.info_lines();
            if self.state.volume.is_some() || stack.is_some() || !extra.is_empty() {
                advanced(ui, "dataset", |ui| panels::info_panel_advanced(ui, self.state.volume.as_ref(), stack, &extra));
            }
        });
    }

    fn tool_sections(&mut self, ui: &mut egui::Ui, force: Option<bool>) {
        let mut to_slices = false;
        sections::section(ui, "Measure", false, force, |ui| {
            let n = self.slice.list.items.len();
            let count = match n {
                0 => "No measurements yet.".to_string(),
                1 => "1 measurement on the slices.".to_string(),
                n => format!("{n} measurements on the slices."),
            };
            ui.label(count);
            to_slices = tip(ui.button("Measure on the slices"), "measure.go").clicked();
        });
        crop::section(self, ui, force);
        let shown = sections::section(ui, "Movie", false, force, |ui| {
            if self.show_timeline {
                ui.label("The timeline is below the 3D view.");
                return None;
            }
            self.timeline_drawn = true;
            panels::timeline_panel(ui, &mut self.state.anim, &mut self.state.timeline)
        });
        self.movie_action(shown.flatten());
        if to_slices {
            self.set_tab(Tab::Slice);
        }
    }

    /// The timeline over the whole width, below the 3D view.
    pub(super) fn wide_timeline(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("timeline").resizable(false).show(ui, |ui| {
            rvox_ui_help::record_rect(ui.ctx(), "region.panel.timeline", ui.max_rect().expand(8.0));
            self.timeline_drawn = true;
            let action = panels::timeline_panel(ui, &mut self.state.anim, &mut self.state.timeline);
            self.movie_action(action);
        });
    }

    /// The timeline moves the playhead while it is drawn. With the section closed or the side panel
    /// hidden the movie plays on, and the playhead is moved here.
    pub(super) fn play_without_timeline(&mut self, ctx: &egui::Context) {
        let drawn = std::mem::take(&mut self.timeline_drawn);
        let t = &mut self.state.timeline;
        if t.playing && !drawn {
            let dt = ctx.input(|i| i.stable_dt);
            (t.time, t.playing) = panels::timeline::advance_time(t.time, dt, self.state.anim.duration(), self.state.anim.looped);
            ctx.request_repaint();
        }
    }

    fn movie_action(&mut self, action: Option<TimelineAction>) {
        match action {
            Some(TimelineAction::AddKeyframe) => self.state.add_keyframe(),
            Some(TimelineAction::UpdateKeyframe(i)) => self.state.update_keyframe(i),
            Some(TimelineAction::RemoveKeyframe(i)) => self.state.remove_keyframe(i),
            Some(TimelineAction::GotoKeyframe(i)) => self.state.goto_keyframe(i),
            Some(TimelineAction::MakeTurntable) => self.state.make_turntable(6.0),
            Some(TimelineAction::ExportMovie) => self.open_export(ExportKind::Movie),
            Some(TimelineAction::ExportFrames) => self.open_export(ExportKind::Frames),
            Some(TimelineAction::Clear) => self.state.clear_animation(),
            None => {}
        }
    }

    /// The load options, for the next dataset and for the one that is open.
    pub(super) fn load_options_window(&mut self, ctx: &egui::Context) {
        if !self.show_load_options {
            return;
        }
        system_check::refresh_free(self, ctx);
        let mut open = true;
        let mut dialog = None;
        egui::Window::new("Load options").open(&mut open).collapsible(false).resizable(false).default_pos([60.0, 60.0]).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.horizontal(|ui| {
                info_button(ui, "load");
                ui.weak("For each dataset that you open from now on.");
            });
            let scan = self.state.load_scan();
            if panels::load_options_panel(ui, &mut self.state.settings.load_options, scan, &self.state.limits) {
                self.state.mark_settings_dirty();
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if tip(ui.button("Open folder..."), "menu.file.open-folder").clicked() {
                    dialog = Some(DialogKind::OpenFolder);
                }
                if tip(ui.button("Open file..."), "menu.file.open-file").clicked() {
                    dialog = Some(DialogKind::OpenFile);
                }
                if tip(ui.add_enabled(self.state.dataset_path.is_some(), egui::Button::new("Reload with these options")), "load.reload").clicked() {
                    self.state.reload();
                }
            });
        });
        self.show_load_options = open && dialog.is_none();
        if let Some(d) = dialog {
            self.open_dialog(ctx, d);
        }
    }

    // ---------------------------------------------------------------- slices

    /// The buttons for the plane of the slices.
    fn plane_buttons(&mut self, ui: &mut egui::Ui, v: &Volume) {
        for (axis, name) in [(Axis::Z, "XY"), (Axis::Y, "XZ"), (Axis::X, "YZ")] {
            debug_assert_eq!(plane_label(axis), name);
            let topic = match axis {
                Axis::Z => "slice.plane.xy",
                Axis::Y => "slice.plane.xz",
                Axis::X => "slice.plane.yz",
            };
            if tip(ui.selectable_label(!self.slice.is_ortho() && self.slice.plane == axis, name), topic).clicked() {
                self.slice.set_layout(Layout::Single, Some(v));
                self.slice.set_plane(axis, Some(v));
            }
        }
        if tip(ui.selectable_label(self.slice.is_ortho(), "Ortho"), "slice.ortho").clicked() {
            self.slice.set_layout(Layout::Ortho, Some(v));
        }
    }

    /// The fields and the button of the intensity window, shared with the 3-D view.
    fn window_fields(&mut self, ui: &mut egui::Ui, v: &Volume) {
        let max = v.voxel_type().max_value() as f32;
        let old = self.state.render;
        let mut lo = self.state.render.window[0] * max;
        let mut hi = self.state.render.window[1] * max;
        let mut changed = false;
        let field = |value| egui::DragValue::new(value).range(0.0..=max).speed(max / 400.0).max_decimals(0).update_while_editing(false);
        tip(ui.label("Window"), "slice.window");
        changed |= tip(ui.add(field(&mut lo)), "slice.window").changed();
        ui.label("to");
        changed |= tip(ui.add(field(&mut hi)), "slice.window").changed();
        if tip(ui.small_button("Auto"), "slice.window-auto").clicked()
            && let Some(h) = &self.state.histogram
        {
            let w = rvox_proc::auto_window(h, 0.5, 99.9);
            lo = w[0] * max;
            hi = w[1] * max;
            changed = true;
        }
        if changed {
            let lo = lo.clamp(0.0, max - 1.0);
            let hi = hi.clamp(lo + 1.0, max);
            self.state.render.window = [lo / max, hi / max];
            self.state.note_render_edit(&old);
        }
    }

    /// The bar over the slices of the Analysis tab: the plane, the slice and the window.
    pub(super) fn slice_bar(&mut self, ui: &mut egui::Ui) {
        let Some(v) = self.state.volume.clone() else { return };
        self.plane_buttons(ui, &v);
        ui.separator();
        if !self.slice.is_ortho() {
            let n = rvox_proc::slice_count(&v, self.slice.plane).max(1);
            let mut idx = self.slice.current_index();
            tip(ui.label("Slice"), "slice.index");
            ui.spacing_mut().slider_width = (ui.available_width() - 420.0).clamp(80.0, 420.0);
            if tip(ui.add(egui::Slider::new(&mut idx, 0..=n - 1)), "slice.index").changed() {
                self.slice.set_index(idx, &v);
            }
            ui.separator();
        }
        self.window_fields(ui, &v);
    }

    fn slice_section(&mut self, ui: &mut egui::Ui, force: Option<bool>) {
        let vol = self.state.volume.clone();
        sections::section(ui, "Slice view", true, force, |ui| {
            let Some(v) = &vol else {
                ui.weak("Open a dataset to see its slices.");
                return;
            };
            ui.horizontal(|ui| {
                ui.label("Plane");
                self.plane_buttons(ui, v);
            });
            if self.slice.is_ortho() {
                for (axis, label) in [(Axis::Z, "XY slice (z)"), (Axis::Y, "XZ slice (y)"), (Axis::X, "YZ slice (x)")] {
                    let n = rvox_proc::slice_count(v, axis).max(1);
                    let mut idx = self.slice.index[axis_slot(axis)];
                    let src = self.slice.source_slice_of(axis, v);
                    ui.horizontal(|ui| {
                        tip(ui.add_sized([92.0, 18.0], egui::Label::new(egui::RichText::new(label).color(plane_color(axis)))), "slice.ortho.index");
                        ui.spacing_mut().slider_width = (ui.available_width() - if src.is_some() { 190.0 } else { 110.0 }).max(80.0);
                        if tip(ui.add(egui::Slider::new(&mut idx, 0..=n - 1)), "slice.ortho.index").changed() {
                            self.slice.set_index_of(axis, idx, v);
                        }
                        tip(ui.weak(format!("/ {}", n - 1)), "slice.last");
                        if let Some(src) = src {
                            tip(ui.weak(format!("(source {src})")), "slice.source");
                        }
                    });
                }
            } else {
                let n = rvox_proc::slice_count(v, self.slice.plane).max(1);
                let mut idx = self.slice.current_index();
                ui.horizontal(|ui| {
                    tip(ui.label("Slice"), "slice.index");
                    ui.spacing_mut().slider_width = (ui.available_width() - 110.0).max(80.0);
                    if tip(ui.add(egui::Slider::new(&mut idx, 0..=n - 1)), "slice.index").changed() {
                        self.slice.set_index(idx, v);
                    }
                    tip(ui.weak(format!("/ {}", n - 1)), "slice.last");
                });
                if let Some(src) = self.slice.source_slice(v) {
                    tip(ui.weak(format!("Source dataset slice {src} (loaded slice {})", self.slice.current_index())), "slice.source");
                }
            }
            ui.horizontal(|ui| self.window_fields(ui, v));
            if tip(ui.button(if self.slice.is_ortho() { "Fit images to views" } else { "Fit image to view" }), "slice.fit").clicked() {
                self.slice.fit();
            }
            advanced(ui, "slices", |ui| {
                ui.weak("The window is shared with the 3-D view.");
                tip(ui.checkbox(&mut self.slice.colours, "Use the colours of the 3D view"), "slice.colours");
                let ortho = self.slice.is_ortho();
                tip(ui.add_enabled(ortho, egui::Checkbox::new(&mut self.slice.crosshair, "Crosshair")), "slice.crosshair");
            });
        });
    }

    fn measure_section(&mut self, ui: &mut egui::Ui, force: Option<bool>) {
        let ctx = ui.ctx().clone();
        let vol = self.state.volume.clone();
        sections::section(ui, "Measure", true, force, |ui| {
            let preview = self.state.preview_only;
            if preview {
                let why = if self.state.is_loading() { "Measuring is off: full resolution is still loading." } else { "Measuring is off: only the preview is loaded. Open the dataset again for full resolution." };
                rvox_ui_help::warn_line(ui, why);
            }
            let hover = self.slice.hover_text.clone();
            let mut action = None;
            ui.add_enabled_ui(!preview && vol.is_some(), |ui| {
                let s = &mut self.slice;
                new_label_row(ui, &mut s.new_label, &s.list);
                if let Some(v) = vol.as_ref() {
                    s.groups(v);
                }
                let groups: &[rvox_measure::LabelSummary] = s.groups_cache.as_ref().map(|(_, g)| g.as_slice()).unwrap_or(&[]);
                action = measure_panel_with(ui, &mut s.panel, &mut s.tool, &mut s.opts, &s.list, s.selected, hover.as_deref(), MeasurePanelExtras { groups });
            });
            if let Some(a) = action {
                let (effect, note) = self.slice.apply_panel_action(a, vol.as_ref());
                if let Some((sev, text)) = note {
                    self.state.message(sev, text);
                }
                match effect {
                    PanelEffect::CopyText(t) => ctx.copy_text(t),
                    PanelEffect::ExportCsv => self.open_dialog(&ctx, DialogKind::ExportMeasurements),
                    PanelEffect::ExportGroupsCsv => self.open_dialog(&ctx, DialogKind::ExportGroups),
                    PanelEffect::None => {}
                }
            }
        });
    }
}

/// "Loaded at full resolution", or the step.
fn load_line(v: &Volume) -> String {
    if v.meta.is_preview {
        "Low-resolution preview.".into()
    } else if v.meta.decimation <= 1 {
        "Loaded at full resolution.".into()
    } else {
        format!("Loaded at 1/{} of the resolution.", v.meta.decimation)
    }
}

/// "Label new measurements as" row: a text field, a drop-down of the labels in use and a clear button.
fn new_label_row(ui: &mut egui::Ui, text: &mut String, list: &rvox_measure::MeasureList) {
    ui.horizontal(|ui| {
        tip(ui.label("Label new measurements as"), "measure.new-label");
    });
    ui.horizontal(|ui| {
        let w = 150.0;
        let field_id = ui.make_persistent_id("new_label_field");
        let r = ui.add(egui::TextEdit::singleline(text).id(field_id).desired_width(w).hint_text("none (unlabelled)").char_limit(rvox_measure::MAX_LABEL_CHARS));
        if r.gained_focus() {
            // Like the label fields of the list: select the old name, so that typing replaces it.
            if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), field_id) {
                let end = egui::text::CCursor::new(text.chars().count());
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
                st.store(ui.ctx(), field_id);
            }
        }
        tip(r, "measure.new-label");
        let labels = list.labels();
        ui.add_enabled_ui(!labels.is_empty(), |ui| {
            let pick = egui::ComboBox::from_id_salt("new_label_pick").selected_text("").width(8.0).show_ui(ui, |ui| {
                for l in &labels {
                    let c = list.label_color(l).map(label_color32).unwrap_or(Color32::GRAY);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 2.0, c);
                        if ui.selectable_label(rvox_measure::label_key(text) == rvox_measure::label_key(l), l).clicked() {
                            *text = l.clone();
                        }
                    });
                }
            });
            tip(pick.response, "measure.new-label.pick");
        });
        if tip(ui.add_enabled(!text.is_empty(), egui::Button::new("Clear").small()), "measure.new-label.clear").clicked() {
            text.clear();
        }
    });
}
