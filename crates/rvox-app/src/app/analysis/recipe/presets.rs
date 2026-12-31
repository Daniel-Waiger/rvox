//! Browse portable recipe files from one open analysis project.

use rvox_count::recipe::Recipe;
use rvox_project::ProjectStore;
use std::path::{Path, PathBuf};

pub(super) struct List {
    pub project: PathBuf,
    entries: Vec<Entry>,
    unreadable: usize,
}

struct Entry {
    id: String,
    label: String,
}

impl List {
    pub(super) fn load(project: PathBuf) -> Result<Self, String> {
        let store = open_project(&project)?;
        let ids = store.list_recipe_presets().map_err(|_| "Could not list the recipe presets in this project.".to_string())?;
        let mut entries = Vec::new();
        let mut unreadable = 0;
        for id in ids {
            match read(&store, &id) {
                Ok(recipe) => {
                    let name = recipe.title.trim();
                    let label = if name.is_empty() { "Untitled recipe".into() } else { name.chars().take(120).collect() };
                    entries.push(Entry { id, label });
                }
                Err(_) => unreadable += 1,
            }
        }
        entries.sort_by(|a, b| a.label.cmp(&b.label).then_with(|| a.id.cmp(&b.id)));
        Ok(Self { project, entries, unreadable })
    }

    pub(super) fn window(&self, ctx: &egui::Context) -> (bool, Option<String>) {
        let mut open = true;
        let mut selected = None;
        egui::Window::new("Open project preset").open(&mut open).vscroll(true).show(ctx, |ui| {
            if self.entries.is_empty() {
                ui.label("There are no recipe presets to open.");
            }
            if self.unreadable > 0 {
                ui.label(format!("{} preset files could not be read.", self.unreadable));
            }
            for entry in &self.entries {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(&entry.label).clicked() {
                        selected = Some(entry.id.clone());
                    }
                    ui.small(&entry.id);
                });
            }
        });
        (open, selected)
    }
}

fn open_project(project: &Path) -> Result<ProjectStore, String> {
    ProjectStore::open_read_only(project).map_err(|_| "Could not read presets from the selected project.".into())
}

fn read(store: &ProjectStore, id: &str) -> Result<Recipe, String> {
    let bytes = store.read_recipe_preset(id).map_err(|_| "Could not read the selected project preset.".to_string())?;
    Recipe::from_json(&bytes).map_err(|e| e.to_string())
}

pub(super) fn load(project: &Path, id: &str) -> Result<Recipe, String> {
    read(&open_project(project)?, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_titles_disambiguate_revisions_and_open_the_selected_recipe() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProjectStore::create(&dir.path().join("example"), "Example").unwrap();
        let mut recipe = Recipe { title: "Study method".into(), settings: Default::default() };
        let first = store.save_recipe_preset(&recipe.title, recipe.to_json().unwrap().as_bytes()).unwrap();
        recipe.settings.intensity = Some(rvox_count::recipe::Intensity::RawU16);
        let second = store.save_recipe_preset(&recipe.title, recipe.to_json().unwrap().as_bytes()).unwrap();
        let list = List::load(store.folder().to_path_buf()).unwrap();
        assert_eq!(list.entries.len(), 2);
        assert!(list.entries.iter().all(|item| item.label == "Study method"));
        assert_ne!(list.entries[0].id, list.entries[1].id);
        assert_eq!(load(&list.project, &first).unwrap().settings.intensity, None);
        assert_eq!(load(&list.project, &second).unwrap(), recipe);
    }
}
