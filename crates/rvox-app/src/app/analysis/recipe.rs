//! Open, edit and export standalone recipes. The editor does not apply project settings.

mod bridge;
mod check;
mod check_worker;
mod fields;
mod fill;
mod presets;

pub(super) use bridge::{menu, windows};

use rvox_count::recipe::{Recipe, RecipeSettings, RecipeSource};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const MAX_RECIPE_BYTES: u64 = 1024 * 1024;

/// Actions that need the analysis project's current context.
pub(super) enum Action {
    OfferCurrentSettings,
    CheckLocalModel { query: u64, recipe: Recipe },
    SavePreset { project: PathBuf, recipe: Recipe },
}

#[derive(Default)]
pub(super) struct Screen {
    editor: Option<Recipe>,
    editor_revision: u64,
    offer: Option<fill::Offer>,
    presets: Option<presets::List>,
    model: Option<ModelCheck>,
    model_query: u64,
    task: Option<Receiver<FileOutcome>>,
    notice: Option<String>,
    context: bridge::Context,
    scan_check: check::Screen,
}

struct ModelCheck {
    query: u64,
    source: RecipeSource,
    status: Option<String>,
}

#[derive(Clone, Copy)]
enum Export {
    Json,
    Methods,
}

enum FileOutcome {
    Opened(Recipe),
    Exported,
    Cancelled,
    Failed(String),
    ModelChecked { query: u64, status: Option<String> },
    Presets { project: PathBuf, result: Result<presets::List, String> },
    PresetOpened { project: PathBuf, result: Result<Recipe, String> },
}

impl Screen {
    pub(super) fn recovery_editor(&self) -> (u64, Option<&Recipe>) {
        (self.editor_revision, self.editor.as_ref())
    }

    pub(super) fn seed(&mut self, recipe: Recipe) {
        self.scan_check.close();
        self.editor = Some(recipe);
        self.editor_revision = self.editor_revision.wrapping_add(1);
        self.presets = None;
        self.model = None;
        self.offer = None;
        self.notice = None;
    }

    pub(super) fn offer_current(&mut self, current: RecipeSettings) {
        let Some(editor) = &self.editor else { return };
        self.notice = None;
        self.offer = fill::Offer::new(editor, current);
        if self.offer.is_none() {
            self.notice = Some("Current settings have no values for the missing fields.".into());
        }
    }

    pub(super) fn model_status(&mut self, query: u64, status: String) {
        if let Some(model) = &mut self.model
            && model.query == query
        {
            model.status = Some(status);
        }
    }

    pub(super) fn clear_model_status(&mut self) {
        self.model = None;
    }

    fn check_file(&mut self, ctx: &egui::Context, query: u64, recipe: Recipe, path: Option<PathBuf>) {
        self.start_file_task(ctx, move || {
            let path = path.or_else(|| {
                rfd::FileDialog::new().set_title("Check original classifier file").add_filter("RVox classifier JSON", &["json"]).pick_file()
            });
            let status = path.as_deref().map(|path| bridge::verify_model_file(&recipe, path));
            FileOutcome::ModelChecked { query, status }
        });
    }

    pub(super) fn has_dialog(&self) -> bool {
        self.editor.is_some() || self.presets.is_some() || self.task.is_some() || self.notice.is_some()
    }

    pub(super) fn close_status(&self, warnings: &mut Vec<&'static str>) -> bool {
        if self.editor.is_some() {
            warnings.push("The recipe editor is open. To keep edits, export the recipe or save a project preset.");
        }
        if self.task.is_some() {
            warnings.push("A recipe file operation is still in progress.");
        }
        self.task.is_some()
    }

    fn browse_presets(&mut self, ctx: &egui::Context, project: PathBuf) {
        self.start_file_task(ctx, move || {
            let result = presets::List::load(project.clone());
            FileOutcome::Presets { project, result }
        });
    }

    fn preset_window(&mut self, ctx: &egui::Context) {
        let Some(list) = &self.presets else { return };
        let (open, selected) = list.window(ctx);
        let chosen = selected.filter(|_| self.task.is_none()).map(|id| (list.project.clone(), id));
        if !open || chosen.is_some() {
            self.presets = None;
        }
        if let Some((project, id)) = chosen {
            self.start_file_task(ctx, move || {
                let result = presets::load(&project, &id);
                FileOutcome::PresetOpened { project, result }
            });
        }
    }

    pub(super) fn open(&mut self, ctx: &egui::Context) {
        self.start_file_task(ctx, || {
            let path = rfd::FileDialog::new().set_title("Open recipe").add_filter("RVox recipe JSON", &["json"]).pick_file();
            let Some(path) = path else { return FileOutcome::Cancelled };
            match read_recipe(&path) {
                Ok(recipe) => FileOutcome::Opened(recipe),
                Err(message) => FileOutcome::Failed(message),
            }
        });
    }

    fn export(&mut self, ctx: &egui::Context, format: Export) {
        let Some(recipe) = &self.editor else { return };
        let (title, name, extension, contents) = match format {
            Export::Json => ("Export recipe JSON", "recipe.rvoxrecipe.json", "json", recipe.to_json()),
            Export::Methods => ("Export methods", "methods.txt", "txt", recipe.protocol()),
        };
        let contents = match contents {
            Ok(contents) => contents,
            Err(e) => {
                self.notice = Some(e.to_string());
                return;
            }
        };
        if matches!(format, Export::Json) && contents.len() as u64 > MAX_RECIPE_BYTES {
            self.notice = Some("Recipe JSON exceeds 1 MiB. Shorten its title to export it.".into());
            return;
        }
        self.start_file_task(ctx, move || {
            let path = rfd::FileDialog::new().set_title(title).set_file_name(name).add_filter(title, &[extension]).save_file();
            let Some(path) = path else { return FileOutcome::Cancelled };
            match write_export(&path, format, contents.as_bytes()) {
                Ok(()) => FileOutcome::Exported,
                Err(message) => FileOutcome::Failed(message),
            }
        });
    }

    fn start_file_task(&mut self, ctx: &egui::Context, run: impl FnOnce() -> FileOutcome + Send + 'static) {
        if self.task.is_some() {
            return;
        }
        self.notice = None;
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(run());
            ctx.request_repaint();
        });
        self.task = Some(rx);
    }

    pub(super) fn poll_file_task(&mut self, current_project: Option<&Path>) {
        let Some(task) = &self.task else { return };
        let outcome = match task.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => FileOutcome::Failed("The recipe file dialog was interrupted.".into()),
        };
        self.task = None;
        match outcome {
            FileOutcome::Opened(recipe) => self.seed(recipe),
            FileOutcome::Exported => self.notice = Some("Export complete.".into()),
            FileOutcome::Cancelled => (),
            FileOutcome::Failed(note) => {
                self.notice = Some(note);
                if self.model.as_ref().is_some_and(|m| m.status.is_none()) {
                    self.clear_model_status();
                }
            }
            FileOutcome::ModelChecked { query, status: Some(status) } => self.model_status(query, status),
            FileOutcome::ModelChecked { query, status: None } => {
                if self.model.as_ref().is_some_and(|m| m.query == query) {
                    self.clear_model_status();
                }
            }
            FileOutcome::Presets { project, result } if current_project == Some(project.as_path()) => match result {
                Ok(list) => self.presets = Some(list),
                Err(note) => self.notice = Some(note),
            },
            FileOutcome::PresetOpened { project, result } if current_project == Some(project.as_path()) => match result {
                Ok(recipe) => self.seed(recipe),
                Err(note) => self.notice = Some(note),
            },
            FileOutcome::Presets { .. } | FileOutcome::PresetOpened { .. } => (),
        }
    }

    fn window(&mut self, ctx: &egui::Context, preset_writable: bool, have_scans: bool) -> Option<Action> {
        self.preset_window(ctx);
        let Some(recipe) = &mut self.editor else {
            if let Some(note) = &self.notice {
                let response = egui::Modal::new(egui::Id::unique("recipe_file_notice")).show(ctx, |ui| {
                    ui.label(note);
                    ui.button("Close").clicked()
                });
                if response.inner || response.should_close() {
                    self.notice = None;
                }
            }
            return None;
        };
        let mut open = true;
        let mut action = None;
        let mut export = None;
        let mut external = None;
        let mut dismiss_offer = false;
        egui::Window::new("Analysis recipe").default_width(520.0).open(&mut open).vscroll(true).show(ctx, |ui| {
            if let Some(note) = &self.notice {
                ui.label(note);
            }
            ui.add_enabled_ui(self.task.is_none() && self.offer.is_none(), |ui| {
                ui.horizontal(|ui| {
                    ui.label("Title");
                    rvox_ui_help::info_button(ui, "recipe");
                    ui.text_edit_singleline(&mut recipe.title);
                });
                ui.push_id(self.editor_revision, |ui| fields::editor(ui, &mut recipe.settings));
            });
            let missing = recipe.missing_fields();
            let check = recipe.check();
            if let Err(error) = &check {
                ui.label(error.to_string());
            }
            if !missing.is_empty() {
                ui.collapsing(format!("Missing settings ({})", missing.len()), |ui| {
                    for key in &missing {
                        ui.label(fields::label(key));
                    }
                });
                if rvox_ui_help::tip(
                    ui.add_enabled(
                        self.offer.is_none() && self.task.is_none(),
                        egui::Button::new("Use current settings for missing fields..."),
                    ),
                    "recipe.fill",
                )
                .clicked()
                {
                    action = Some(Action::OfferCurrentSettings);
                }
            }
            if let Some(offer) = &mut self.offer {
                dismiss_offer = offer.show(ui, recipe);
            }
            if self.model.as_ref().is_some_and(|m| Some(&m.source) != recipe.settings.source.as_ref()) {
                self.model = None;
            }
            if let Some(source @ RecipeSource::Classifier { model: Some(_), .. }) = &recipe.settings.source {
                let checking = self.model.as_ref().is_some_and(|m| m.status.is_none());
                if let Some(model) = &self.model {
                    ui.label(model.status.as_deref().unwrap_or("Checking the exact local model…"));
                }
                let allowed = check.is_ok() && self.task.is_none() && self.offer.is_none() && !checking && !self.scan_check.is_running();
                let (registered, choose_file) = ui
                    .horizontal_wrapped(|ui| {
                        let registered =
                            rvox_ui_help::tip(ui.add_enabled(allowed, egui::Button::new("Check exact local model")), "recipe.model-check")
                                .clicked();
                        let file =
                            rvox_ui_help::tip(ui.add_enabled(allowed, egui::Button::new("Check model file...")), "recipe.model-file")
                                .clicked();
                        (registered, file)
                    })
                    .inner;
                if registered || choose_file {
                    self.model_query = self.model_query.wrapping_add(1);
                    self.model = Some(ModelCheck { query: self.model_query, source: source.clone(), status: None });
                    if registered {
                        action = Some(Action::CheckLocalModel { query: self.model_query, recipe: recipe.clone() });
                    } else {
                        external = Some((self.model_query, recipe.clone()));
                    }
                }
            }
            if rvox_ui_help::tip(
                ui.add_enabled(
                    have_scans && self.task.is_none() && self.offer.is_none(),
                    egui::Button::new("Check selected scans..."),
                ),
                "recipe.check-scans",
            )
            .clicked()
            {
                self.scan_check.open();
            }
            let can_export = check.is_ok() && self.task.is_none() && self.offer.is_none() && !self.scan_check.is_running();
            ui.horizontal_wrapped(|ui| {
                let label = if missing.is_empty() { "Export recipe..." } else { "Export template..." };
                if rvox_ui_help::tip(ui.add_enabled(can_export, egui::Button::new(label)), "recipe.export-json").clicked() {
                    export = Some(Export::Json);
                }
                if rvox_ui_help::tip(ui.add_enabled(can_export, egui::Button::new("Export methods...")), "recipe.export-methods").clicked()
                {
                    export = Some(Export::Methods);
                }
                if let Some(project) = &self.context.project
                    && rvox_ui_help::tip(
                        ui.add_enabled(can_export && preset_writable, egui::Button::new("Save project preset")),
                        "recipe.preset-save",
                    )
                    .clicked()
                {
                    action = Some(Action::SavePreset { project: project.clone(), recipe: recipe.clone() });
                }
            });
        });
        if dismiss_offer {
            self.offer = None;
        }
        if !open {
            self.scan_check.close();
            self.editor = None;
            self.offer = None;
            self.model = None;
            self.notice = None;
        } else if let Some(format) = export {
            self.export(ctx, format);
        } else if let Some((query, recipe)) = external {
            self.check_file(ctx, query, recipe, None);
        }
        action
    }
}

fn read_recipe(path: &Path) -> Result<Recipe, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_RECIPE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| "Could not read the selected recipe file.".to_string())?;
    if bytes.len() as u64 > MAX_RECIPE_BYTES {
        return Err("The selected recipe file exceeds 1 MiB.".into());
    }
    Recipe::from_json(&bytes).map_err(|error| error.to_string())
}

fn write_export(path: &Path, format: Export, bytes: &[u8]) -> Result<(), String> {
    let (suffix, message) = match format {
        Export::Json => (".rvoxrecipe.json", "Choose a filename ending in .rvoxrecipe.json."),
        Export::Methods => (".txt", "Choose a filename ending in .txt."),
    };
    if !path.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().ends_with(suffix)) {
        return Err(message.into());
    }
    write_staged(path, |file| file.write_all(bytes)).map_err(|_| "Could not write the selected file.".into())
}

fn write_staged(path: &Path, write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let token = NEXT.fetch_add(1, Ordering::Relaxed);
    let staged = path.with_file_name(format!(".rvox-recipe-{}-{token}.tmp", std::process::id()));
    let mut file = std::fs::File::create_new(&staged)?;
    let wrote = write(&mut file).and_then(|()| file.sync_all());
    drop(file);
    let published = wrote.and_then(|()| std::fs::rename(&staged, path));
    if published.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    published
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_recipe_files_round_trip_and_invalid_json_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let json = dir.path().join("example.rvoxrecipe.json");
        let methods = dir.path().join("example.txt");
        let recipe = Recipe { title: "Example method".into(), settings: RecipeSettings::default() };
        let contents = recipe.to_json().unwrap();
        write_export(&json, Export::Json, contents.as_bytes()).unwrap();
        assert_eq!(read_recipe(&json).unwrap(), recipe);
        let protocol = recipe.protocol().unwrap();
        write_export(&methods, Export::Methods, protocol.as_bytes()).unwrap();
        assert_eq!(std::fs::read_to_string(&methods).unwrap(), protocol);

        std::fs::write(&json, b"{\"version\":1, broken").unwrap();
        assert!(read_recipe(&json).unwrap_err().contains("invalid recipe JSON"));
    }

    #[test]
    fn export_never_opens_project_or_classifier_json_and_interruption_preserves_existing_recipe() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["project.json", "classifier-v1.json"] {
            let existing = dir.path().join(name);
            std::fs::write(&existing, b"original").unwrap();
            assert!(write_export(&existing, Export::Json, b"new").unwrap_err().contains(".rvoxrecipe.json"));
            assert!(write_export(&existing, Export::Methods, b"new").unwrap_err().contains(".txt"));
            assert_eq!(std::fs::read(&existing).unwrap(), b"original");
        }

        let recipe = dir.path().join("example.rvoxrecipe.json");
        std::fs::write(&recipe, b"original recipe").unwrap();
        let interrupted = write_staged(&recipe, |file| {
            file.write_all(b"partial recipe")?;
            Err(std::io::ErrorKind::Interrupted.into())
        });
        assert_eq!(interrupted.unwrap_err().kind(), std::io::ErrorKind::Interrupted);
        assert_eq!(std::fs::read(&recipe).unwrap(), b"original recipe");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[test]
    fn model_replies_from_an_old_check_cannot_replace_the_current_status() {
        let source = RecipeSource::Classifier { model: None, particle_class: None, specimen: None };
        let mut state = Screen { model: Some(ModelCheck { query: 2, source, status: None }), ..Default::default() };
        state.model_status(1, "Late reply".into());
        assert_eq!(state.model.as_ref().unwrap().status, None);
        state.model_status(2, "Exact local model matches".into());
        assert_eq!(state.model.as_ref().unwrap().status.as_deref(), Some("Exact local model matches"));
        state.clear_model_status();
        state.model_status(2, "Reply from previous project".into());
        assert!(state.model.is_none());
    }

    #[test]
    fn a_preset_open_from_another_project_never_replaces_the_editor() {
        let title = "Existing editor";
        let mut state = Screen::default();
        state.seed(Recipe { title: title.into(), settings: Default::default() });
        state.context.project = Some(PathBuf::from("previous-project"));
        let (tx, rx) = channel();
        state.task = Some(rx);
        tx.send(FileOutcome::PresetOpened {
            project: "previous-project".into(),
            result: Ok(Recipe { title: "Old preset".into(), settings: Default::default() }),
        })
        .ok()
        .unwrap();
        state.poll_file_task(Some(Path::new("current-project")));
        assert_eq!(state.editor.as_ref().unwrap().title, title);
    }
}
