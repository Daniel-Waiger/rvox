//! Connections to the analysis screen. Current inputs are copied only when requested.

use super::{Action, Screen};
use crate::app::RvoxApp;
use crate::app::analysis::{class_indices, count};
use rvox_core::{Decimation, LoadQuality, MaskRule};
use rvox_count::ShellSide;
use rvox_count::recipe::{DecimationPolicy, MaskPolicy, ModelPin, Recipe, RecipeSettings, RecipeSource, Sampling, Shell, Specimen};
use rvox_ui_help::tip;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Context {
    project: Option<PathBuf>,
    scan: Option<String>,
    model: Option<(u32, String)>,
}

impl Screen {
    fn sync_context(&mut self, project: Option<&Path>, scan: Option<&str>, model: Option<(u32, &str)>) {
        let last = &self.context;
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
    let idle = app.analysis.recipe.task.is_none();
    if tip(ui.add_enabled(idle, egui::Button::new("New recipe from current settings...")), "menu.project.recipe-new").clicked() {
        let settings = current_settings(app);
        app.analysis.recipe.seed(Recipe { title: "Analysis method".into(), settings });
        ui.close();
    }
    if tip(ui.add_enabled(idle, egui::Button::new("Open recipe...")), "menu.project.recipe-open").clicked() {
        app.analysis.recipe.open(ui.ctx());
        ui.close();
    }
}

pub(in crate::app::analysis) fn windows(app: &mut RvoxApp, ctx: &egui::Context) {
    if !app.analysis.recipe.has_dialog() {
        return;
    }
    let project = app.analysis.workspace.as_ref().map(|w| w.store().folder());
    let active = app.analysis.classifier.as_ref().map(|(r, _)| (r.version, r.hash.as_str()));
    app.analysis.recipe.sync_context(project, app.analysis.scan.as_deref(), active);
    match app.analysis.recipe.window(ctx) {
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
        None => (),
    }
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
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return "Could not read the selected model file.".into();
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
}
