//! Connections to the analysis screen. Current inputs are copied only when requested.

use super::{Action, Screen};
use super::check::{Choice, Inputs};
use super::check_worker::{CheckRequest, CheckScan};
use crate::app::RvoxApp;
use crate::app::analysis::{class_indices, count};
use rvox_core::{Decimation, LoadOptions, LoadQuality, MaskRule};
use rvox_count::ShellSide;
use rvox_count::recipe::{DecimationPolicy, MaskPolicy, ModelPin, Recipe, RecipeSettings, RecipeSource, Sampling, Shell, Specimen};
use rvox_ui_help::tip;
use rvox_workspace::Workspace;
use rvox_workspace::recipe_preflight::{LoadCaps, ScanContext};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Context {
    pub(super) project: Option<PathBuf>,
    scan: Option<String>,
    model: Option<(u32, String)>,
}

impl Screen {
    fn sync_context(&mut self, project: Option<&Path>, scan: Option<&str>, model: Option<(u32, &str)>) {
        let last = &self.context;
        if last.project.as_deref() != project {
            self.presets = None;
        }
        if last.project.as_deref() != project || last.scan.as_deref() != scan || last.model.as_ref().map(|(v, h)| (*v, h.as_str())) != model
        {
            self.context = Context {
                project: project.map(Path::to_path_buf),
                scan: scan.map(str::to_string),
                model: model.map(|(v, h)| (v, h.to_string())),
            };
            self.clear_model_status();
        }
    }
}

pub(in crate::app::analysis) fn menu(app: &mut RvoxApp, ui: &mut egui::Ui) {
    ui.separator();
    let idle = app.analysis.recipe.task.is_none() && !app.analysis.recipe.scan_check.is_running();
    if tip(ui.add_enabled(idle, egui::Button::new("New recipe from current settings...")), "menu.project.recipe-new").clicked() {
        let settings = current_settings(app);
        app.analysis.recipe.seed(Recipe { title: "Analysis method".into(), settings });
        ui.close();
    }
    if tip(ui.add_enabled(idle, egui::Button::new("Open recipe...")), "menu.project.recipe-open").clicked() {
        app.analysis.recipe.open(ui.ctx());
        ui.close();
    }
    if let Some(workspace) = app.analysis.workspace.as_ref()
        && tip(ui.add_enabled(idle, egui::Button::new("Open project preset...")), "menu.project.preset-open").clicked()
    {
        app.analysis.recipe.browse_presets(ui.ctx(), workspace.store().folder().to_path_buf());
        ui.close();
    }
}

pub(in crate::app::analysis) fn windows(app: &mut RvoxApp, ctx: &egui::Context) {
    app.analysis.recipe.scan_check.poll(ctx);
    if !app.analysis.recipe.has_dialog() {
        return;
    }
    let store = app.analysis.workspace.as_ref().map(|w| w.store());
    let project = store.map(|s| s.folder());
    let preset_writable = store.is_some_and(|s| !s.is_read_only());
    let have_scans = store.is_some_and(|s| !s.project().datasets.is_empty());
    let active = app.analysis.classifier.as_ref().map(|(r, _)| (r.version, r.hash.as_str()));
    app.analysis.recipe.sync_context(project, app.analysis.scan.as_deref(), active);
    match app.analysis.recipe.window(ctx, preset_writable, have_scans) {
        Some(Action::OfferCurrentSettings) => {
            let settings = current_settings(app);
            app.analysis.recipe.offer_current(settings);
        }
        Some(Action::CheckLocalModel { query, recipe }) => {
            let store = app.analysis.workspace.as_ref().map(|w| w.store());
            let found = recipe_model(&recipe).and_then(|pin| {
                let store = store?;
                let model = store.project().classifiers.iter().find(|c| c.version == pin.version && c.hash == pin.blake3)?;
                store.resolve_file(&model.file).ok()
            });
            if let Some(path) = found {
                app.analysis.recipe.check_file(ctx, query, recipe, Some(path));
            } else {
                app.analysis.recipe.model_status(
                    query,
                    "No exact model is registered in this project. Check an original file with Check model file.".into(),
                );
            }
        }
        Some(Action::SavePreset { project, recipe }) => {
            let store = app.analysis.workspace.as_ref().map(|w| w.store());
            let message = match store.filter(|s| s.folder() == project.as_path() && !s.is_read_only()) {
                Some(store) => match recipe.to_json().and_then(|text| store.save_recipe_preset(&recipe.title, text.as_bytes())) {
                    Ok(_) => "Saved a new project preset.".into(),
                    Err(_) => "Could not save the recipe preset in this project.".into(),
                },
                None => "The selected project is no longer open for editing.".into(),
            };
            app.analysis.recipe.notice = Some(message);
        }
        None => (),
    }
    scan_check(app, ctx);
}

fn scan_check(app: &mut RvoxApp, ctx: &egui::Context) {
    if !app.analysis.recipe.scan_check.open {
        return;
    }
    let workspace = app.analysis.workspace.as_ref();
    let load = &app.state.settings.load_options;
    let limits = app.state.limits.hold(&LoadOptions { max_bytes: u64::MAX, max_dim: u32::MAX, ..load.clone() });
    let caps = LoadCaps { max_bytes: limits.max_bytes, max_dim: limits.max_dim.min(app.state.gpu_max_dim.max(64)) };
    let busy = app.state.is_loading()
        || app.analysis.project.preflight_busy()
        || app.analysis.count.preflight_busy()
        || app.analysis.batch.is_running()
        || app.analysis.predict.is_running()
        || app.analysis.recipe.task.is_some()
        || app.analysis.recipe.offer.is_some();
    let screen = &mut app.analysis.recipe;
    let inputs = workspace.map(|workspace| Inputs {
        project: workspace.store().folder().to_path_buf(),
        changes: app.analysis.changes,
        blind: workspace.store().project().blind,
        load: load.clone(),
        caps,
    });
    screen.scan_check.sync(inputs, || workspace.map_or_else(Vec::new, scan_choices));
    let Some(recipe) = &screen.editor else { return };
    if !screen.scan_check.window(ctx, recipe, busy) {
        return;
    }
    let Some(workspace) = workspace else { return };
    let store = workspace.store();
    let items = screen.scan_check.selection().map(|choice| {
        let scan = store.dataset(&choice.id)?;
        Some(CheckScan {
            path: store.dataset_path(&choice.id)?,
            fingerprint: scan.fingerprint.clone(),
            context: ScanContext {
                project_spacing_um: workspace.voxel_size_known(&choice.id).then_some(scan.voxel_um),
                measured_resolution_um: scan.user_resolution_um,
            },
        })
    }).collect::<Option<Vec<_>>>();
    let Some(items) = items else { return };
    let model = recipe_model(recipe).and_then(|pin| {
        let model = store.project().classifiers.iter().find(|c| c.version == pin.version && c.hash == pin.blake3)?;
        store.resolve_file(&model.file).ok()
    });
    screen.scan_check.start(ctx, CheckRequest { recipe: recipe.clone(), items, load: load.clone(), caps, model });
}

fn scan_choices(workspace: &Workspace) -> Vec<Choice> {
    let store = workspace.store();
    let project = store.project();
    let blind_names = project.blind.then(|| store.blind_names());
    let reviews = project.results.iter().map(|result| (result.dataset_id.as_str(), result.review)).collect::<BTreeMap<_, _>>();
    let mut choices = project.datasets.iter().map(|scan| Choice {
        id: scan.id.clone(),
        label: match &blind_names {
            Some(names) => names.get(&scan.id).cloned().unwrap_or_else(|| "Blind scan".into()),
            None => scan.id.clone(),
        },
        review: reviews.get(scan.id.as_str()).copied(),
    }).collect::<Vec<_>>();
    if project.blind {
        choices.sort_by(|a, b| a.label.cmp(&b.label));
    }
    choices
}

fn current_settings(app: &RvoxApp) -> RecipeSettings {
    let load = &app.state.settings.load_options;
    let volume = app.state.volume.as_ref().filter(|_| !app.state.preview_only && !app.state.is_loading());
    let active_mask = volume.and_then(|_| app.analysis.mask.recipe_rule());
    let mask = live_mask_policy(volume.is_some(), active_mask);
    let count = app.analysis.settings;
    let source = match count::classifier_for_count(&app.analysis) {
        Some((active, reference)) => {
            let model = reference.and_then(|r| ModelPin::new(r.version, &r.hash).ok());
            let classes = model.as_ref().and_then(|_| class_indices(&active.classes, app.analysis.chosen_class(&active.name)).ok());
            Some(RecipeSource::Classifier {
                model,
                particle_class: classes.map(|(p, _)| p),
                specimen: classes.map(|(_, s)| {
                    s.map_or(Specimen::None {}, |index| {
                        let shell = count.map(|c| match (c.shell_um, c.shell_side) {
                            (None, _) => Shell::Off {},
                            (Some(distance_um), ShellSide::Near) => Shell::Near { distance_um },
                            (Some(distance_um), ShellSide::Away) => Shell::Away { distance_um },
                        });
                        Specimen::Class { index, shell }
                    })
                }),
            })
        }
        None if active_mask.is_some() => Some(RecipeSource::Mask {}),
        None => None,
    };
    RecipeSettings {
        decimation: Some(match load.decimation {
            Decimation::Fixed(step) => DecimationPolicy::Fixed { step },
            Decimation::Auto => DecimationPolicy::Auto { max_bytes: load.max_bytes, max_dim: load.max_dim },
        }),
        sampling: Some(match load.quality {
            LoadQuality::Fast => Sampling::Fast,
            LoadQuality::Best => Sampling::Best,
        }),
        crop: Some(load.roi.into()),
        intensity: volume.map(|v| v.voxel_type().into()),
        mask,
        source,
        count: count.map_or_else(Default::default, Into::into),
    }
}

fn live_mask_policy(loaded: bool, active: Option<MaskRule>) -> Option<MaskPolicy> {
    if !loaded {
        return None;
    }
    match active {
        Some(rule) => MaskPolicy::from_project_mask(rule).ok(),
        None => Some(MaskPolicy::Unmasked {}),
    }
}

fn recipe_model(recipe: &Recipe) -> Option<&ModelPin> {
    match &recipe.settings.source {
        Some(RecipeSource::Classifier { model, .. }) => model.as_ref(),
        _ => None,
    }
}

pub(super) fn verify_model_file(recipe: &Recipe, path: &Path) -> String {
    let Some(RecipeSource::Classifier { model: Some(pin), particle_class, specimen }) = &recipe.settings.source else {
        return "Set the exact model version and hash first.".into();
    };
    if matches!(specimen, Some(Specimen::Class { index, .. }) if Some(*index) == *particle_class) {
        return "Choose different counted and specimen class indices.".into();
    }
    if !path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")) {
        return "Choose the original classifier JSON file.".into();
    }
    let Ok(file) = std::fs::File::open(path) else { return "Could not read the selected model file.".into() };
    let mut file = BufReader::new(file);
    match file.fill_buf() {
        Ok(prefix) if prefix.iter().copied().find(|b| !b.is_ascii_whitespace()) == Some(b'{') => (),
        Ok(_) => return "The selected file does not start with a classifier JSON object.".into(),
        Err(_) => return "Could not read the selected model file.".into(),
    }
    // Keep memory bounded until the selected file matches the saved digest. Verify
    // again after seeking in case another program changes the file before parsing.
    match rvox_project::hash_reader(&mut file) {
        Ok(hash) if hash == pin.blake3 => (),
        Ok(_) => return "The classifier bytes do not match the recipe.".into(),
        Err(_) => return "Could not read the selected model file.".into(),
    }
    let Ok(length) = file.stream_position() else { return "Could not read the selected model file.".into() };
    let mut bytes = Vec::new();
    let loaded = file.seek(SeekFrom::Start(0)).and_then(|_| file.take(length.saturating_add(1)).read_to_end(&mut bytes));
    if loaded.is_err() {
        return "Could not read the selected model file.".into();
    }
    if bytes.len() as u64 != length {
        return "The selected model file changed during verification.".into();
    }
    if let Ok(complete) = recipe.complete() {
        return match complete.verify_model(&bytes) {
            Ok(_) => "The exact local model and recipe class selections match.".into(),
            Err(e) => e.to_string(),
        };
    }
    let model = match pin.verify(&bytes) {
        Ok(model) => model,
        Err(e) => return e.to_string(),
    };
    let out_of_range = |index: u8| usize::from(index) >= model.classes.len();
    if particle_class.is_some_and(out_of_range) || matches!(specimen, Some(Specimen::Class { index, .. }) if out_of_range(*index)) {
        return "A recorded class index is outside the exact model's classes.".into();
    }
    if particle_class.is_some() && specimen.is_some() {
        "The exact local model and recorded class selections match.".into()
    } else {
        "The exact local model matches. Complete the class selections in Count source.".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{ForEachScan, Keep, ThresholdMethod, ThresholdRule};
    use rvox_count::recipe::{ThresholdLimits, ThresholdPolicy};

    #[test]
    fn live_recipe_captures_only_the_mask_in_force_on_the_loaded_scan() {
        let active = MaskRule {
            rule: ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above),
            each: ForEachScan::SameNumbers,
            lower: 95,
            upper: 255,
        };
        assert_eq!(live_mask_policy(false, Some(active)), None);
        assert_eq!(live_mask_policy(true, None), Some(MaskPolicy::Unmasked {}));
        assert!(matches!(
            live_mask_policy(true, Some(active)),
            Some(MaskPolicy::Threshold {
                threshold: ThresholdPolicy::FrozenAuto { samples: ThresholdLimits::Above { lower: 95 }, .. },
                ..
            })
        ));
    }

    #[test]
    fn external_model_check_matches_exact_bytes_and_known_classes_on_a_template() {
        use rvox_core::{ClassDef, FeatureKind, FeatureSet, FeatureSpec, Forest, ForestNode, LEAF, PixelClassifier};
        let model = PixelClassifier {
            name: "example".into(),
            version: 1,
            classes: vec![ClassDef { name: "particle".into(), color: [200; 3] }],
            features: FeatureSet { features: vec![FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 0.3 }], ..Default::default() },
            forest: Forest {
                num_classes: 1,
                num_features: 1,
                tree_roots: vec![0],
                nodes: vec![ForestNode { feature: LEAF, threshold: 0.0, left: 0, right: 0 }],
                leaf_probs: vec![1.0],
            },
            trained_voxel_um: 2.5,
            training: Default::default(),
            neighbours: Default::default(),
            second: None,
        };
        let text = rvox_core::classifier_json(&model).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("original.json");
        std::fs::write(&file, &text).unwrap();
        let recipe = |particle_class| Recipe {
            title: "Template".into(),
            settings: RecipeSettings {
                source: Some(RecipeSource::Classifier {
                    model: Some(ModelPin::new(1, &rvox_project::hash_text(&text)).unwrap()),
                    particle_class: Some(particle_class),
                    specimen: Some(Specimen::None {}),
                }),
                ..Default::default()
            },
        };
        assert!(verify_model_file(&recipe(0), &file).contains("recorded class selections match"));
        assert!(verify_model_file(&recipe(4), &file).contains("outside"));
        std::fs::write(&file, format!("{text}\n")).unwrap();
        assert!(verify_model_file(&recipe(0), &file).contains("bytes do not match"));
    }
}
