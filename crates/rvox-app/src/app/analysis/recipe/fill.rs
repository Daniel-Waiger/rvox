//! Preview a user-selected subset of current settings before filling a template.

use super::fields;
use rvox_count::recipe::{Recipe, RecipeSettings, RecipeSource, Specimen};
use serde_json::Value;

pub(super) struct Offer {
    fields: Vec<Choice>,
}

struct Choice {
    key: &'static str,
    pointer: String,
    value: Value,
    selected: bool,
}

impl Offer {
    pub(super) fn new(target: &Recipe, current: RecipeSettings) -> Option<Self> {
        let values = serde_json::to_value(&current).ok()?;
        let fields = target
            .missing_fields()
            .into_iter()
            .filter_map(|key| {
                if !compatible(key, &target.settings, &current) {
                    return None;
                }
                let pointer = format!("/{}", key.replace('.', "/"));
                let value = values.pointer(&pointer)?.clone();
                (!value.is_null()).then_some(Choice { key, pointer, value, selected: false })
            })
            .collect::<Vec<_>>();
        (!fields.is_empty()).then_some(Self { fields })
    }

    fn proposed(&self, target: &Recipe) -> Option<Recipe> {
        let mut values = serde_json::to_value(&target.settings).ok()?;
        let mut changed = false;
        for choice in self.fields.iter().filter(|c| c.selected) {
            if let Some(value) = values.pointer_mut(&choice.pointer).filter(|v| v.is_null()) {
                *value = choice.value.clone();
                changed = true;
            }
        }
        changed.then(|| serde_json::from_value(values).ok()).flatten().map(|settings| Recipe { title: target.title.clone(), settings })
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, target: &mut Recipe) -> bool {
        ui.separator();
        ui.strong("Fill missing from current settings");
        for choice in &mut self.fields {
            ui.checkbox(&mut choice.selected, fields::label(choice.key));
        }
        let proposal = self.proposed(target);
        let preview = proposal.as_ref().map(Recipe::protocol);
        match &preview {
            Some(Ok(text)) => {
                ui.collapsing("Preview method with selected settings", |ui| {
                    ui.add(egui::Label::new(text).wrap());
                });
            }
            Some(Err(e)) => {
                ui.label(e.to_string());
            }
            None => (),
        }
        let mut closed = false;
        ui.horizontal(|ui| {
            if ui.add_enabled(preview.is_some_and(|p| p.is_ok()), egui::Button::new("Fill selected fields")).clicked()
                && let Some(proposal) = proposal
            {
                *target = proposal;
                closed = true;
            }
            if ui.button("Cancel").clicked() {
                closed = true;
            }
        });
        closed
    }
}

fn compatible(key: &str, target: &RecipeSettings, current: &RecipeSettings) -> bool {
    if key == "source.model" {
        return !matches!(
            &target.source,
            Some(
                RecipeSource::Classifier { particle_class: Some(_), .. }
                    | RecipeSource::Classifier { specimen: Some(Specimen::Class { .. }), .. }
            )
        );
    }
    if !matches!(key, "source.particle_class" | "source.specimen" | "source.specimen.shell") {
        return true;
    }
    let (
        Some(RecipeSource::Classifier { model: Some(wanted), specimen: wanted_specimen, .. }),
        Some(RecipeSource::Classifier { model: Some(active), specimen: active_specimen, .. }),
    ) = (&target.source, &current.source)
    else {
        return false;
    };
    wanted == active
        && (key != "source.specimen.shell"
            || matches!((wanted_specimen, active_specimen),
        (Some(Specimen::Class { index: a, .. }), Some(Specimen::Class { index: b, .. })) if a == b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_count::recipe::{Crop, DecimationPolicy, Intensity, ModelPin};

    #[test]
    fn filling_current_settings_leaves_known_and_unselected_fields_alone() {
        let recipe =
            Recipe { title: "Archive template".into(), settings: RecipeSettings { crop: Some(Crop::Full {}), ..Default::default() } };
        let current = RecipeSettings {
            crop: Some(Crop::SourceVoxels { start: [1; 3], end: [4; 3] }),
            decimation: Some(DecimationPolicy::Fixed { step: 2 }),
            intensity: Some(Intensity::RawU16),
            ..Default::default()
        };
        let mut offer = Offer::new(&recipe, current).unwrap();
        assert!(offer.proposed(&recipe).is_none());
        assert_eq!(offer.fields.iter().map(|f| f.key).collect::<Vec<_>>(), ["decimation", "intensity"]);
        offer.fields.iter_mut().find(|f| f.key == "decimation").unwrap().selected = true;
        let changed = offer.proposed(&recipe).unwrap();
        assert_eq!(changed.settings.decimation, Some(DecimationPolicy::Fixed { step: 2 }));
        assert_eq!(changed.settings.intensity, None);
        assert_eq!(changed.settings.crop, recipe.settings.crop);
        assert_eq!(changed.title, recipe.title);
    }

    #[test]
    fn current_class_index_requires_the_same_exact_model() {
        let source = |hash: &str, class| RecipeSource::Classifier {
            model: Some(ModelPin::new(2, &hash.repeat(64)).unwrap()),
            particle_class: class,
            specimen: Some(Specimen::None {}),
        };
        let recipe =
            Recipe { title: "Model template".into(), settings: RecipeSettings { source: Some(source("a", None)), ..Default::default() } };
        let wrong = RecipeSettings { source: Some(source("b", Some(4))), ..Default::default() };
        assert!(Offer::new(&recipe, wrong).is_none());
        let exact = RecipeSettings { source: Some(source("a", Some(4))), ..Default::default() };
        let mut offer = Offer::new(&recipe, exact).unwrap();
        assert_eq!(offer.fields.len(), 1);
        assert_eq!(offer.fields[0].key, "source.particle_class");
        offer.fields[0].selected = true;
        assert_eq!(offer.proposed(&recipe).unwrap().settings.source, Some(source("a", Some(4))));
    }

    #[test]
    fn current_model_cannot_bind_preexisting_unverified_class_indices() {
        let recipe = Recipe {
            title: "Historical classes".into(),
            settings: RecipeSettings {
                source: Some(RecipeSource::Classifier { model: None, particle_class: Some(4), specimen: Some(Specimen::None {}) }),
                ..Default::default()
            },
        };
        let current = RecipeSettings {
            source: Some(RecipeSource::Classifier {
                model: Some(ModelPin::new(2, &"a".repeat(64)).unwrap()),
                particle_class: Some(4),
                specimen: Some(Specimen::None {}),
            }),
            ..Default::default()
        };
        assert!(Offer::new(&recipe, current).is_none());
    }
}
