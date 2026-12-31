use super::*;
use rvox_core::{
    ClassDef, FeatureKind, FeatureSet, FeatureSpec, ForEachScan, Forest, ForestNode, Keep, LEAF,
    MaskRule, PhysicalMinimum, ThresholdMethod,
};

fn sample_count() -> CountSettings {
    let mut count = CountSettings::for_object(20.0, 2.5, 0);
    count.rules.max_elongation = f64::INFINITY;
    count.tiling.block = [16, 24, 32];
    count
}

#[test]
fn mask_recipe_round_trips_the_settings_units_and_identity() {
    let mut rule = ThresholdRule::auto(ThresholdMethod::MultiOtsu, Keep::Between);
    rule.set_physical(PhysicalMinimum::DiameterUm(12.34567890123456));
    rule.fill_holes = true;
    rule.grow_voxels = 2;
    let mask = MaskPolicy::from_project_mask(MaskRule {
        rule,
        each: ForEachScan::SameNumbers,
        lower: 120,
        upper: 540,
    })
    .unwrap();
    let load = LoadOptions {
        decimation: Decimation::Fixed(2),
        quality: LoadQuality::Best,
        roi: Some(Roi {
            x0: 0,
            y0: 1,
            z0: 2,
            x1: 80,
            y1: 81,
            z1: 82,
        }),
        ..LoadOptions::default()
    };
    let recipe = Recipe::from_method(
        "Example".into(),
        &load,
        VoxelType::U16,
        mask,
        None,
        sample_count(),
    )
    .unwrap();
    let json = recipe.to_json().unwrap();
    let mut imported = Recipe::from_json(json.as_bytes()).unwrap();
    assert_eq!(recipe, imported);
    assert_eq!(json, imported.to_json().unwrap());
    imported.title = "Renamed".into();
    assert_eq!(
        recipe.settings_id().unwrap(),
        imported.settings_id().unwrap()
    );
    let made = imported.complete().unwrap();
    assert!(made.model().is_none());
    assert_eq!(made.count(), sample_count());
    assert_eq!(
        made.load_options(20_000, 4).decimation,
        Decimation::Fixed(2)
    );
    assert_eq!(made.load_options(20_000, 4).roi, load.roi);
    let rule = made.mask().unwrap();
    assert_eq!(
        rule.physical,
        Some(PhysicalMinimum::DiameterUm(12.34567890123456))
    );
    assert_eq!(rule.kept_range(&[], 65535).min, 120);
    assert_eq!(rule.kept_range(&[], 65535).max, 540);
    let methods = imported.protocol().unwrap();
    assert!(methods.contains("frozen from an automatic threshold"));
    assert!(methods.contains("12.34567890123456 µm"));
    assert!(methods.contains("16 × 24 × 32 voxels"));
}

#[test]
fn automatic_mask_is_still_per_scan_after_import() {
    let rule = ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above);
    let mask = MaskPolicy::from_rule(rule).unwrap();
    let load = LoadOptions {
        max_bytes: 5000,
        max_dim: 80,
        ..LoadOptions::default()
    };
    let recipe = Recipe::from_method(
        "Per scan".into(),
        &load,
        VoxelType::U8,
        mask,
        None,
        sample_count(),
    )
    .unwrap();
    let imported = Recipe::from_json(recipe.to_json().unwrap().as_bytes())
        .unwrap()
        .complete()
        .unwrap();
    let mask = imported.mask().unwrap();
    assert_eq!(mask.kept_range(&[45], 255).min, 46);
    assert_eq!(mask.kept_range(&[90], 255).min, 91);
    let options = imported.load_options(3000, 100);
    assert_eq!((options.max_bytes, options.max_dim), (3000, 80));
    assert!(!options.preview && !options.use_cache);
}

#[test]
fn archived_template_preserves_known_settings_and_unknown_load_and_tiles() {
    let rules = sample_count().text();
    let mask = MaskPolicy::from_rule(ThresholdRule::manual(Keep::Above, 27, 255)).unwrap();
    let template = Recipe::from_archive(
        "Saved method".into(),
        RecordedSource::Mask,
        Some(mask),
        Some(&rules),
    )
    .unwrap();
    let imported = Recipe::from_json(template.to_json().unwrap().as_bytes()).unwrap();
    assert_eq!(template, imported);
    assert_eq!(imported.settings.count.min_diameter_um, Some(14.0));
    assert_eq!(
        imported.settings.count.max_elongation,
        Some(Limit::Unlimited {})
    );
    assert_eq!(
        imported.missing_fields(),
        [
            "decimation",
            "sampling",
            "crop",
            "intensity",
            "count.block_voxels",
            "count.margin_voxels"
        ]
    );
    assert!(imported.complete().is_err());
    assert!(imported.settings_id().is_err());
    assert!(imported.protocol().unwrap().contains("Load step — Unknown"));
}

#[test]
fn standalone_legacy_object_rules_keep_the_known_minimum() {
    let template = Recipe::from_archive(
        "Legacy result".into(),
        RecordedSource::Classifier { model: None },
        None,
        Some("object-rules 1\nmin_diameter_um=4\n"),
    )
    .unwrap();
    let imported = Recipe::from_json(template.to_json().unwrap().as_bytes()).unwrap();
    assert_eq!(imported.settings.count.min_diameter_um, Some(4.0));
    assert!(
        imported
            .protocol()
            .unwrap()
            .contains("Minimum equivalent diameter — 4 µm")
    );
    let unknown = imported.missing_fields();
    assert!(!unknown.contains(&"count.min_diameter_um"));
    for field in [
        "count.max_diameter_um",
        "count.connectivity",
        "source.particle_class",
        "decimation",
        "mask",
    ] {
        assert!(unknown.contains(&field), "{field}");
    }
    assert!(imported.complete().is_err());
}

#[test]
fn incomplete_archived_watershed_does_not_supply_missing_settings() {
    let rules = "object-rules 2\nmin_diameter_um=4\nsplit=watershed\nmin_depth_um=1.5\n";
    let template = Recipe::from_archive(
        "Damaged result".into(),
        RecordedSource::Mask,
        None,
        Some(rules),
    )
    .unwrap();
    assert_eq!(template.settings.count.min_diameter_um, Some(4.0));
    assert!(template.missing_fields().contains(&"count.split"));
    assert!(template.complete().is_err());
}

#[test]
fn malformed_or_contradictory_recipes_are_refused() {
    assert!(matches!(
        Recipe::from_json(br#"{"version":2}"#),
        Err(Error::Unsupported(_))
    ));
    assert!(Recipe::from_json(br#"{"version":1,"title":"Example"}"#).is_err());
    assert!(
        Recipe::from_json(
            br#"{"version":1,"title":"Example","settings":{"count":{},"dataset_path":"private"}}"#
        )
        .is_err()
    );
    assert!(Recipe::from_json(br#"{"version":1,"title":"Example","settings":{"count":{},"crop":{"kind":"full","bounds":[1,2]}}}"#).is_err());
    let bad_mask = MaskPolicy::Threshold {
        threshold: ThresholdPolicy::Fixed {
            samples: ThresholdLimits::Above { lower: 90 },
        },
        cleanup: vec![
            Cleanup::Grow { voxels: 2 },
            Cleanup::MinimumVolume { um3: 8.0 },
        ],
    };
    assert!(bad_mask.rule().is_err());
    let load = LoadOptions::default();
    assert!(
        Recipe::from_method(
            "Example".into(),
            &load,
            VoxelType::U8,
            MaskPolicy::Unmasked {},
            None,
            sample_count()
        )
        .is_err()
    );
    let out_of_range = MaskPolicy::from_rule(ThresholdRule::manual(Keep::Below, 0, 256)).unwrap();
    assert!(
        Recipe::from_method(
            "Example".into(),
            &load,
            VoxelType::U8,
            out_of_range,
            None,
            sample_count()
        )
        .is_err()
    );
    let mut count = sample_count();
    count.rules.max_elongation = f64::NAN;
    let mask = MaskPolicy::from_rule(ThresholdRule::manual(Keep::Above, 27, 255)).unwrap();
    assert!(
        Recipe::from_method("Example".into(), &load, VoxelType::U8, mask, None, count).is_err()
    );
}

fn model() -> PixelClassifier {
    PixelClassifier {
        name: "fixture".into(),
        version: 1,
        classes: vec![
            ClassDef {
                name: "specimen".into(),
                color: [0; 3],
            },
            ClassDef {
                name: "particle".into(),
                color: [255; 3],
            },
        ],
        features: FeatureSet {
            features: vec![FeatureSpec {
                kind: FeatureKind::Smoothed,
                sigma_vox: 0.3,
            }],
            ..FeatureSet::default()
        },
        forest: Forest {
            num_features: 1,
            num_classes: 2,
            tree_roots: vec![0],
            nodes: vec![ForestNode {
                feature: LEAF,
                threshold: 0.0,
                left: 0,
                right: 0,
            }],
            leaf_probs: vec![0.0, 1.0],
        },
        trained_voxel_um: 2.5,
        training: rvox_core::TrainingInfo {
            datasets: vec!["sensitive-fixture-id".into()],
            ..Default::default()
        },
        neighbours: Default::default(),
        second: None,
    }
}

#[test]
fn classifier_matching_uses_bytes_internal_version_and_class_indices() {
    let model = model();
    let text = rvox_core::classifier_json(&model).unwrap();
    let pin = ModelPin::new(model.version, &rvox_project::hash_text(&text)).unwrap();
    let mut count = sample_count();
    count.particle_class = 1;
    count.specimen_class = Some(0);
    count.shell_um = Some(3.2);
    count.shell_side = ShellSide::Away;
    let mut recipe = Recipe::from_method(
        "Classified".into(),
        &LoadOptions::default(),
        VoxelType::U8,
        MaskPolicy::Unmasked {},
        Some(pin.clone()),
        count,
    )
    .unwrap();
    let json = recipe.to_json().unwrap();
    assert!(!json.contains("sensitive-fixture-id"));
    let loaded = Recipe::from_json(json.as_bytes())
        .unwrap()
        .complete()
        .unwrap();
    assert_eq!(loaded.count(), count);
    assert_eq!(loaded.verify_model(text.as_bytes()).unwrap(), model);
    assert!(loaded.verify_model(format!("{text} ").as_bytes()).is_err());
    let mut wrong_version = pin;
    wrong_version.version += 1;
    assert!(wrong_version.verify(text.as_bytes()).is_err());

    let Some(RecipeSource::Classifier { particle_class, .. }) = &mut recipe.settings.source else {
        panic!("expected classifier")
    };
    *particle_class = Some(2);
    assert!(
        recipe
            .complete()
            .unwrap()
            .verify_model(text.as_bytes())
            .is_err()
    );
}

fn verify_model_bytes(model: &PixelClassifier) -> Result<PixelClassifier> {
    let text = rvox_core::classifier_json(model).unwrap();
    let pin = ModelPin::new(model.version, &rvox_project::hash_text(&text)).unwrap();
    pin.verify(text.as_bytes())
}

fn two_pass_model() -> PixelClassifier {
    use rvox_core::{NeighbourUse, SecondPass};

    let mut both = model();
    both.neighbours.mode = NeighbourUse::SecondPass;
    let context = SecondPass::new_context(both.features.neighbourhood);
    let mut forest = both.forest.clone();
    forest.num_features += SecondPass::context_channels(&context, both.classes.len()) as u32;
    both.second = Some(SecondPass {
        first_trees: 1,
        context,
        forest,
        held_out_accuracy: None,
        seconds: 0.0,
        datasets: Vec::new(),
    });
    both
}

#[test]
fn pinned_bytes_still_require_valid_active_forests() {
    let mut first = model();
    first.forest.tree_roots[0] = 9;
    assert!(
        matches!(verify_model_bytes(&first), Err(Error::Invalid(detail)) if detail.contains("broken forest"))
    );

    let mut both = two_pass_model();
    assert_eq!(verify_model_bytes(&both).unwrap(), both);
    both.second.as_mut().unwrap().forest.leaf_probs[0] = 1.0;
    assert!(
        matches!(verify_model_bytes(&both), Err(Error::Invalid(detail)) if detail.contains("broken forest"))
    );
}

#[test]
fn pinned_features_must_be_within_predictor_bounds() {
    use rvox_features::MAX_SIGMA;

    let mut first = model();
    let mut both = two_pass_model();
    for sigma in [0.0, -1.0, MAX_SIGMA.next_up()] {
        first.features.features[0].sigma_vox = sigma;
        assert!(
            matches!(verify_model_bytes(&first), Err(Error::Invalid(detail)) if detail.contains("feature scale"))
        );
        both.second.as_mut().unwrap().context.features[0].sigma_vox = sigma;
        assert!(
            matches!(verify_model_bytes(&both), Err(Error::Invalid(detail)) if detail.contains("second-pass context"))
        );
    }
    first.features.features[0].sigma_vox = MAX_SIGMA;
    both.second.as_mut().unwrap().context.features[0].sigma_vox = MAX_SIGMA;
    assert_eq!(verify_model_bytes(&first).unwrap(), first);
    assert_eq!(verify_model_bytes(&both).unwrap(), both);
}

#[test]
fn pinned_active_second_pass_needs_context_features() {
    let mut both = two_pass_model();
    let second = both.second.as_mut().unwrap();
    second.context.features.clear();
    second.forest.num_features = both.features.channels() as u32
        + rvox_core::SecondPass::context_channels(&second.context, both.classes.len()) as u32;
    // The standalone model file validator accepts these dimensions including the raw vote.
    assert!(rvox_forest::validate_classifier(&both).is_ok());
    assert!(
        matches!(verify_model_bytes(&both), Err(Error::Invalid(detail)) if detail.contains("second-pass context"))
    );
}
