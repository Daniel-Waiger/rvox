//! Confirmation for closing the root viewport.

use super::{DialogKind, RvoxApp, analysis, crop, run_log};
use crate::state::Severity;
use egui::{Context, Event, Key, Modifiers, RawInput, ViewportCommand, ViewportId};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct CloseGuard {
    prompt: Option<Prompt>,
    approved: bool,
    escape_held: bool,
}

struct Prompt {
    focus_keep_working: bool,
    view_feedback: Option<Feedback>,
    analysis_feedback: Option<Feedback>,
}

struct Feedback {
    text: String,
    severity: Severity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    KeepWorking,
    Escape,
    SaveView,
    SaveAnalysis,
    Quit,
}

impl CloseGuard {
    pub(super) fn is_open(&self) -> bool {
        self.prompt.is_some()
    }

    pub(super) fn approve(&mut self) {
        self.approved = true;
    }

    fn request(&mut self) -> bool {
        if self.approved || self.is_open() {
            return false;
        }
        self.prompt = Some(Prompt {
            focus_keep_working: true,
            view_feedback: None,
            analysis_feedback: None,
        });
        true
    }

    /// eframe checks the command output of `App::logic` even when the window is minimized.
    pub(super) fn native_request(&mut self, ctx: &Context) -> bool {
        if self.approved || ctx.viewport_id() != ViewportId::ROOT || !ctx.input(|i| i.viewport().close_requested()) {
            return false;
        }
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        if !self.request() {
            return false;
        }
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        true
    }

    pub(super) fn filter_input(&mut self, raw: &mut RawInput) {
        if self.is_open() || (raw.viewport_id == ViewportId::ROOT && raw.viewport().close_requested()) {
            raw.hovered_files.clear();
            raw.dropped_files.clear();
        }
        // A held Escape must not also cancel a load or a tool after dismissing the prompt.
        if !raw.focused {
            self.escape_held = false;
        }
        if self.escape_held {
            raw.events.retain(|event| match event {
                Event::Key { key: Key::Escape, pressed, .. } if self.escape_held => {
                    self.escape_held = *pressed;
                    !*pressed
                }
                _ => true,
            });
        }
    }
}

impl Prompt {
    fn show(
        &mut self,
        ctx: &Context,
        work: &[&str],
        warnings: &[&str],
        can_save_analysis: bool,
        can_save_view: bool,
        saving_view: bool,
    ) -> Option<Action> {
        let focus_keep_working = std::mem::take(&mut self.focus_keep_working);
        let modal = egui::Modal::new(egui::Id::unique("rvox close confirmation"));
        let shown = modal.show(ctx, |ui| {
            let content = ctx.content_rect();
            ui.set_width((content.width() - 32.0).clamp(150.0, 440.0));
            ui.heading("Quit RVox?");
            egui::ScrollArea::vertical().max_height((content.height() - 104.0).max(40.0)).show(ui, |ui| {
                ui.label("Save view as… saves the view and animation in a view project. Analysis and measurements are separate.");
                if !work.is_empty() {
                    rvox_ui_help::warn_line(ui, &format!("Quitting may interrupt {}.", work.join(", ")));
                }
                for warning in warnings {
                    rvox_ui_help::warn_line(ui, warning);
                }
                for feedback in [&self.view_feedback, &self.analysis_feedback].into_iter().flatten() {
                    if feedback.severity == Severity::Info {
                        ui.label(&feedback.text);
                    } else {
                        rvox_ui_help::warn_line(ui, &feedback.text);
                    }
                }
            });
            if saving_view {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Waiting for the save dialog…");
                });
            }
            let mut action = None;
            ui.add_enabled_ui(!saving_view, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(can_save_view, egui::Button::new("Save view as…")).clicked() {
                        action = Some(Action::SaveView);
                    }
                    if can_save_analysis && ui.button("Save analysis changes").clicked() {
                        action = Some(Action::SaveAnalysis);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let keep = ui.button("Keep working");
                    if focus_keep_working {
                        keep.request_focus();
                    }
                    if keep.clicked() {
                        action = Some(Action::KeepWorking);
                    }
                    if ui.button("Quit").clicked() {
                        action = Some(Action::Quit);
                    }
                });
            });
            action
        });
        if saving_view || focus_keep_working || ctx.will_discard() {
            return None;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            return Some(Action::Escape);
        }
        shown.inner
    }
}

impl RvoxApp {
    pub(super) fn request_exit(&mut self, ctx: &Context) {
        if self.exit_guard.request() {
            self.prepare_exit_prompt(ctx);
        }
    }

    pub(super) fn prepare_exit_prompt(&mut self, ctx: &Context) {
        egui::Popup::close_all(ctx);
        ctx.memory_mut(|m| {
            if let Some(focused) = m.focused() {
                m.surrender_focus(focused);
            }
            m.stop_text_input();
        });
        ctx.stop_dragging();
        self.clip_drag = None;
        self.light_drag = false;
        self.analysis.train.finish_stroke();
        self.slice.viewer.reset_brush_gesture();
        for viewer in &mut self.slice.ortho_viewers {
            viewer.reset_brush_gesture();
        }
        analysis::count::finish_spray_stroke(self);
        ctx.request_repaint();
    }

    pub(super) fn close_without_prompt(&mut self, ctx: &Context) {
        if self.recovery.request_clean_close() {
            ctx.request_repaint();
            return;
        }
        self.approve_close(ctx);
    }

    pub(super) fn approve_close(&mut self, ctx: &Context) {
        self.exit_guard.approve();
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    pub(super) fn exit_prompt(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // The editor reads raw input as well as widget responses. Omit it during this modal.
        egui::CentralPanel::default().show(ui, |_| {});
        if self.shows_volume() && self.viewport_px.0 > 0 && self.viewport_px.1 > 0 {
            self.render_viewport(self.viewport_px);
        }
        if self.recovery.closing() {
            egui::Modal::new(egui::Id::unique("finish crash recovery before exit")).show(&ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Finishing crash recovery before quitting…");
                });
            });
            return;
        }

        let saving_view = self.dialog.as_ref().is_some_and(|d| d.kind == DialogKind::SaveExitView);
        let dialog_open = self.dialog.is_some();
        let mut work = Vec::new();
        for (active, name) in [
            (self.state.is_loading(), "dataset loading"),
            (self.movie.is_some(), "movie or frame export"),
            (self.task.is_some(), "volume export"),
            (crop::is_saving(self), "substack export"),
            (run_log::report_busy(self), "support report"),
            (self.update.is_busy(), "software update"),
            (dialog_open && !saving_view, "file dialog"),
        ] {
            if active {
                work.push(name);
            }
        }
        let status = analysis::close_status(self);
        let mut warnings: Vec<&str> = status.warnings;
        if let Some(warning) = self.recovery.close_warning() {
            warnings.push(warning);
        }
        if self.analysis.blind() && self.state.dataset_path.is_some() {
            warnings.push("The view project contains the actual source dataset path, which may reveal the group.");
        }
        if !self.slice.list.is_empty() {
            warnings.push("Export measurements from Slices to keep them.");
        }
        let can_save_view = !dialog_open && !self.state.is_loading();
        let Some(prompt) = &mut self.exit_guard.prompt else { return };
        let action = prompt.show(&ctx, &work, &warnings, status.can_save, can_save_view, saving_view);
        match action {
            Some(Action::KeepWorking | Action::Escape) => {
                self.exit_guard.prompt = None;
                self.exit_guard.escape_held = action == Some(Action::Escape);
                ctx.request_repaint();
            }
            Some(Action::SaveView) => {
                prompt.view_feedback = None;
                self.open_dialog(&ctx, DialogKind::SaveExitView);
            }
            Some(Action::SaveAnalysis) => {
                let feedback = match analysis::save_for_close(self) {
                    Ok(text) => Feedback { text, severity: Severity::Info },
                    Err(text) => Feedback { text, severity: Severity::Error },
                };
                if let Some(prompt) = &mut self.exit_guard.prompt {
                    prompt.analysis_feedback = Some(feedback);
                    prompt.focus_keep_working = true;
                }
                ctx.request_repaint();
            }
            Some(Action::Quit) => self.close_without_prompt(&ctx),
            None => {}
        }
    }

    pub(super) fn finish_exit_view_save(&mut self, path: Option<PathBuf>, disconnected: bool, hide_view_paths: bool) {
        let feedback = match path {
            Some(_) if self.state.is_loading() => Feedback { text: "Wait for the dataset to finish loading before saving the view.".into(), severity: Severity::Warn },
            Some(path) => {
                match self.save_view_project(&path, hide_view_paths) {
                    Ok(()) => {
                        if !hide_view_paths && let Some(parent) = path.parent() {
                            self.state.settings.last_open_folder = Some(parent.to_path_buf());
                            self.state.mark_settings_dirty();
                        }
                        Feedback { text: saved_view_text(&path, hide_view_paths), severity: Severity::Info }
                    }
                    Err(text) => Feedback { text, severity: Severity::Error },
                }
            }
            None if disconnected => Feedback { text: "The view save dialog stopped unexpectedly.".into(), severity: Severity::Error },
            None => Feedback { text: "View save cancelled.".into(), severity: Severity::Info },
        };
        if feedback.severity == Severity::Error {
            self.state.message(feedback.severity, &feedback.text);
        }
        if let Some(prompt) = &mut self.exit_guard.prompt {
            prompt.view_feedback = Some(feedback);
            prompt.focus_keep_working = true;
        }
    }

    pub(super) fn save_view_project(&mut self, path: &Path, hide_view_paths: bool) -> Result<(), String> {
        let workspace = self.analysis.workspace.as_ref().map(|w| w.store().folder());
        let result = validate_view_destination(path, workspace).and_then(|()| self.state.save_project(path));
        match result {
            Ok(()) => {
                self.state.info(saved_view_text(path, hide_view_paths));
                Ok(())
            }
            Err(_) if hide_view_paths => Err("Could not save the view. Choose a writable .json file outside RVox project folders.".into()),
            Err(error) => Err(error),
        }
    }
}

pub(super) fn view_save_name(dataset: Option<&Path>, hide_view_paths: bool) -> String {
    if hide_view_paths {
        return "view.rvox.json".into();
    }
    dataset.and_then(Path::file_name)
        .map(|name| format!("{}.rvox.json", name.to_string_lossy()))
        .unwrap_or_else(|| "project.rvox.json".into())
}

fn saved_view_text(path: &Path, hide_view_paths: bool) -> String {
    if hide_view_paths { "View saved.".into() } else { format!("View saved to {}", path.display()) }
}

fn validate_view_destination(path: &Path, workspace: Option<&Path>) -> Result<(), String> {
    // The native picker checks for overwrite on the selected path. Avoid changing that path.
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
        return Err("Choose a view project filename ending in .json.".into());
    }
    analysis::export_csv::destination(path, workspace)
        .map(|_| ())
        .map_err(|error| format!("Could not save the view to {}. {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{PointerButton, Pos2, Rect, ViewportEvent};

    fn native_close(minimized: bool) -> RawInput {
        let mut raw = RawInput::default();
        let viewport = raw.viewports.get_mut(&ViewportId::ROOT).unwrap();
        viewport.events.push(ViewportEvent::Close);
        viewport.minimized = Some(minimized);
        raw
    }

    #[test]
    fn native_and_minimized_close_require_explicit_approval() {
        let ctx = Context::default();
        let mut guard = CloseGuard::default();
        let raw = native_close(true);
        let mut first = ctx.run_logic(&raw, |ctx| assert!(guard.native_request(ctx)));
        let commands = first.viewport_commands.remove(&ViewportId::ROOT).unwrap();
        assert!(commands.contains(&ViewportCommand::CancelClose));
        assert!(commands.contains(&ViewportCommand::Minimized(false)));
        assert!(guard.is_open());

        let mut raw = native_close(false);
        raw.viewports.get_mut(&ViewportId::ROOT).unwrap().events.push(ViewportEvent::Close);
        let mut repeated = ctx.run_ui(raw, |ui| assert!(!guard.native_request(ui.ctx())));
        let commands = &repeated.viewport_output[&ViewportId::ROOT].commands;
        assert!(commands.contains(&ViewportCommand::CancelClose));
        assert!(!commands.contains(&ViewportCommand::Close));
        repeated.textures_delta.clear();
        assert!(guard.is_open());

        guard.approve();
        let allowed = ctx.run_logic(&native_close(false), |ctx| assert!(!guard.native_request(ctx)));
        assert!(!allowed.viewport_commands.values().flatten().any(|cmd| *cmd == ViewportCommand::CancelClose));
    }

    fn prompt_frame(ctx: &Context, guard: &mut CloseGuard, events: Vec<Event>, saving: bool) -> (Option<Action>, Vec<(String, Rect)>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_max(Pos2::ZERO, Pos2::new(1000.0, 700.0))),
            events,
            ..Default::default()
        };
        let mut action = None;
        let mut texts = Vec::new();
        let mut output = ctx.run_ui(input, |ui| {
            action = guard.prompt.as_mut().unwrap().show(ui.ctx(), &[], &[], true, !saving, saving).or(action);
            texts = crate::app::tour::scan_texts(ui.ctx());
        });
        output.textures_delta.clear();
        (action, texts)
    }

    fn key(key: Key, pressed: bool) -> Event {
        Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: Modifiers::NONE }
    }

    #[test]
    fn keyboard_defaults_to_keep_working_and_escape_waits_for_the_picker() {
        let ctx = Context::default();
        let mut guard = CloseGuard::default();
        assert!(guard.request());
        assert_eq!(prompt_frame(&ctx, &mut guard, Vec::new(), false).0, None);
        assert_eq!(prompt_frame(&ctx, &mut guard, vec![key(Key::Enter, true)], false).0, Some(Action::KeepWorking));
        assert_eq!(prompt_frame(&ctx, &mut guard, vec![key(Key::Escape, true)], true).0, None);
        let escaped = vec![key(Key::Escape, false), key(Key::Escape, true)];
        assert_eq!(prompt_frame(&ctx, &mut guard, escaped, false).0, Some(Action::Escape));
        assert!(!guard.approved);
    }

    #[test]
    fn backdrop_save_and_quit_have_separate_pointer_actions() {
        let ctx = Context::default();
        let mut guard = CloseGuard::default();
        guard.request();
        prompt_frame(&ctx, &mut guard, Vec::new(), false);
        let (_, texts) = prompt_frame(&ctx, &mut guard, Vec::new(), false);
        let center = |label: &str| texts.iter().find(|(text, _)| text == label).unwrap().1.center();
        for (pos, expected) in [
            (Pos2::new(20.0, 20.0), None),
            (center("Save view as…"), Some(Action::SaveView)),
            (center("Quit"), Some(Action::Quit)),
        ] {
            let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            prompt_frame(&ctx, &mut guard, vec![Event::PointerMoved(pos)], false);
            let (pressed, _) = prompt_frame(&ctx, &mut guard, vec![button(true)], false);
            let (released, _) = prompt_frame(&ctx, &mut guard, vec![button(false)], false);
            assert_eq!(pressed.or(released), expected);
        }
        assert!(!guard.approved);
    }

    #[test]
    fn guarded_input_drops_files_and_filters_held_escape() {
        #[derive(Debug)]
        struct File;

        impl egui::DroppedFile for File {
            fn path(&self) -> &Path {
                Path::new("scan")
            }

            fn bytes(&self) -> Result<Vec<u8>, String> {
                Ok(Vec::new())
            }
        }

        let mut guard = CloseGuard::default();
        let mut raw = native_close(false);
        raw.dropped_files.push(std::sync::Arc::new(File));
        guard.filter_input(&mut raw);
        assert!(raw.dropped_files.is_empty());

        guard.escape_held = true;
        let release_and_press = vec![key(Key::Escape, true), key(Key::Escape, false), key(Key::Escape, true)];
        let mut raw = RawInput { events: release_and_press, ..Default::default() };
        guard.filter_input(&mut raw);
        assert_eq!(raw.events, vec![key(Key::Escape, false), key(Key::Escape, true)]);
    }

    #[test]
    fn view_save_avoids_analysis_folders_even_without_an_open_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("renamed-project");
        std::fs::create_dir_all(project.join("results")).unwrap();
        std::fs::write(project.join("project.json"), "{}").unwrap();
        assert!(validate_view_destination(&project.join("results/view.rvox.json"), None).is_err());
        assert!(validate_view_destination(&dir.path().join("unopened.rvoxproj/view.rvox.json"), None).is_err());
        assert!(validate_view_destination(&dir.path().join("view.rvox.json"), Some(&project)).is_ok());
        std::fs::write(dir.path().join("project.json"), "{}").unwrap();
        assert!(validate_view_destination(&dir.path().join("view.rvox.json"), None).is_ok());
        assert!(validate_view_destination(&dir.path().join("view"), None).is_err());
    }

    #[test]
    fn blind_view_saves_use_neutral_names_and_feedback() {
        let path = Path::new("group_1/scan_3");
        assert_eq!(view_save_name(Some(path), true), "view.rvox.json");
        assert_eq!(saved_view_text(path, true), "View saved.");
        assert_eq!(view_save_name(Some(path), false), "scan_3.rvox.json");
        assert!(saved_view_text(path, false).contains("scan_3"));
    }
}
