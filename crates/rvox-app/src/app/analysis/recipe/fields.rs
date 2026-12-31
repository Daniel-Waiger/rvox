//! Recipe controls edit typed values. Unknown and an explicit disabled operation are distinct.

use egui::emath::Numeric;
use egui::{ComboBox, DragValue, Ui};
use rvox_count::recipe::{
    AutoMethod, Cleanup, CountRules, Crop, DecimationPolicy, Intensity, Limit, MaskPolicy, ModelPin, Neighbors, RecipeSettings,
    RecipeSource, Sampling, Shell, Specimen, Split, ThresholdLimits, ThresholdPolicy,
};

pub(super) fn label(key: &str) -> &str {
    match key {
        "decimation" => "Load step",
        "sampling" => "Load sampling",
        "crop" => "Source crop",
        "intensity" => "Raw intensity format",
        "mask" => "Mask policy",
        "source" => "Count source",
        "source.model" => "Exact classifier model",
        "source.particle_class" => "Counted class index",
        "source.specimen" => "Specimen class",
        "source.specimen.shell" => "Specimen surface rule",
        "count.min_diameter_um" => "Minimum equivalent diameter",
        "count.max_diameter_um" => "Maximum equivalent diameter",
        "count.min_sphericity" => "Minimum sphericity",
        "count.max_elongation" => "Maximum elongation",
        "count.review_margin" => "Review margin",
        "count.clump_volume_factor" => "Clump volume factor",
        "count.split" => "Splitting",
        "count.connectivity" => "Connectivity",
        "count.block_voxels" => "Tiling block dimensions",
        "count.margin_voxels" => "Tiling margin",
        "count.max_object_box_voxels" => "Maximum reprocessed box",
        _ => key,
    }
}

fn select(ui: &mut Ui, label: &str, names: &[&str], selection: usize) -> usize {
    let mut index = selection;
    ui.horizontal(|ui| {
        ui.label(label);
        ComboBox::from_id_salt(label).selected_text(names[index]).show_ui(ui, |ui| {
            for (choice, name) in names.iter().enumerate() {
                ui.selectable_value(&mut index, choice, *name);
            }
        });
    });
    index
}

fn simple<T: Copy + PartialEq>(ui: &mut Ui, label: &str, choices: &[(T, &str)], value: &mut Option<T>) {
    let mut names = vec!["Unknown"];
    names.extend(choices.iter().map(|(_, name)| *name));
    let current = choices.iter().position(|(choice, _)| Some(*choice) == *value).map_or(0, |i| i + 1);
    *value = select(ui, label, &names, current).checked_sub(1).map(|i| choices[i].0);
}

fn number<T: Numeric>(ui: &mut Ui, label: &str, value: &mut T, units: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(DragValue::new(value).suffix(units));
    });
}

/// Edit the full integer as text. DragValue represents every input as an f64.
fn whole_number(ui: &mut Ui, label: &str, value: &mut u64, units: &str) {
    let id = ui.make_persistent_id(label);
    let mut edit = ui.data_mut(|d| d.remove_temp::<String>(id));
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{label}   {value}{units}"));
        if edit.is_none() && ui.button("Edit").clicked() {
            edit = Some(value.to_string());
        }
        if let Some(text) = &mut edit {
            ui.add(egui::TextEdit::singleline(text).desired_width(155.0));
            let parsed = text.trim().parse::<u64>().ok();
            if ui.add_enabled(parsed.is_some(), egui::Button::new("Set")).clicked()
                && let Some(parsed) = parsed
            {
                *value = parsed;
                edit = None;
            }
            if ui.button("Cancel").clicked() {
                edit = None;
            }
        }
    });
    if let Some(text) = edit {
        ui.data_mut(|d| d.insert_temp(id, text));
    }
}

fn optional_number<T: Numeric>(ui: &mut Ui, label: &str, value: &mut Option<T>, initial: T, units: &str) {
    ui.push_id(label, |ui| match select(ui, label, &["Unknown", "Set value"], usize::from(value.is_some())) {
        0 => *value = None,
        _ => number(ui, "Value", value.get_or_insert(initial), units),
    });
}

fn axes(ui: &mut Ui, label: &str, values: &mut [u32; 3]) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        for (axis, value) in ["X", "Y", "Z"].into_iter().zip(values) {
            ui.add(DragValue::new(value).prefix(axis).suffix(" voxels"));
        }
    });
}

pub(super) fn editor(ui: &mut Ui, settings: &mut RecipeSettings) {
    ui.collapsing("Load and intensity", |ui| load(ui, settings));
    ui.collapsing("Mask and cleanup", |ui| mask(ui, &mut settings.mask));
    ui.collapsing("Count source", |ui| source(ui, &mut settings.source));
    ui.collapsing("Object rules", |ui| rules(ui, &mut settings.count));
}

fn load(ui: &mut Ui, settings: &mut RecipeSettings) {
    let step_kind = match settings.decimation {
        None => 0,
        Some(DecimationPolicy::Fixed { .. }) => 1,
        Some(DecimationPolicy::Auto { .. }) => 2,
    };
    let step = select(ui, "Load step", &["Unknown", "Fixed", "Auto"], step_kind);
    if step != step_kind {
        settings.decimation = match step {
            1 => Some(DecimationPolicy::Fixed { step: 1 }),
            2 => Some(DecimationPolicy::Auto { max_bytes: 4 << 30, max_dim: 2048 }),
            _ => None,
        };
    }
    match &mut settings.decimation {
        Some(DecimationPolicy::Fixed { step }) => number(ui, "Step", step, " voxels"),
        Some(DecimationPolicy::Auto { max_bytes, max_dim }) => {
            whole_number(ui, "Memory budget", max_bytes, " bytes");
            number(ui, "Maximum axis", max_dim, " voxels");
        }
        None => (),
    }
    simple(ui, "Load sampling", &[(Sampling::Fast, "Fast"), (Sampling::Best, "Best")], &mut settings.sampling);
    let crop_kind = match settings.crop {
        None => 0,
        Some(Crop::Full {}) => 1,
        Some(Crop::SourceVoxels { .. }) => 2,
    };
    let crop = select(ui, "Source crop", &["Unknown", "Full scan", "Source voxel box"], crop_kind);
    if crop != crop_kind {
        settings.crop = match crop {
            1 => Some(Crop::Full {}),
            2 => Some(Crop::SourceVoxels { start: [0; 3], end: [1; 3] }),
            _ => None,
        };
    }
    if let Some(Crop::SourceVoxels { start, end }) = &mut settings.crop {
        axes(ui, "Start (inclusive)", start);
        axes(ui, "End (exclusive)", end);
    }
    simple(
        ui,
        "Raw intensity format",
        &[(Intensity::RawU8, "Unsigned 8 bit"), (Intensity::RawU16, "Unsigned 16 bit")],
        &mut settings.intensity,
    );
}

fn mask(ui: &mut Ui, policy: &mut Option<MaskPolicy>) {
    let kind = match policy {
        None => 0,
        Some(MaskPolicy::Unmasked {}) => 1,
        Some(MaskPolicy::Threshold { .. }) => 2,
    };
    let selected = select(ui, "Mask policy", &["Unknown", "No mask", "Threshold"], kind);
    if selected != kind {
        *policy = match selected {
            1 => Some(MaskPolicy::Unmasked {}),
            2 => Some(MaskPolicy::Threshold {
                threshold: ThresholdPolicy::Fixed { samples: ThresholdLimits::Above { lower: 0 } },
                cleanup: Vec::new(),
            }),
            _ => None,
        };
    }
    let Some(MaskPolicy::Threshold { threshold, cleanup }) = policy else { return };
    let kind = match threshold {
        ThresholdPolicy::Fixed { .. } => 0,
        ThresholdPolicy::PerScan { .. } => 1,
        ThresholdPolicy::FrozenAuto { .. } => 2,
    };
    let selected = select(ui, "Threshold policy", &["Fixed raw values", "Calculated for each scan", "Frozen automatic"], kind);
    if selected != kind {
        let samples = ThresholdLimits::Above { lower: 0 };
        let indices = ThresholdLimits::Above { lower: 0 };
        *threshold = match selected {
            1 => ThresholdPolicy::PerScan { method: AutoMethod::Otsu {}, indices },
            2 => ThresholdPolicy::FrozenAuto { method: AutoMethod::Otsu {}, indices, samples },
            _ => ThresholdPolicy::Fixed { samples },
        };
    }
    match threshold {
        ThresholdPolicy::Fixed { samples } => limits(ui, "Raw range", samples),
        ThresholdPolicy::PerScan { method, indices } => {
            algorithm(ui, method);
            limits(ui, "Threshold indices", indices);
        }
        ThresholdPolicy::FrozenAuto { method, indices, samples } => {
            algorithm(ui, method);
            limits(ui, "Reference threshold indices", indices);
            limits(ui, "Frozen raw range", samples);
        }
    }
    cleanup_fields(ui, cleanup);
}

fn algorithm(ui: &mut Ui, method: &mut AutoMethod) {
    let names = ["Otsu", "Multi-Otsu", "Triangle", "Li", "Yen", "K-means"];
    let choices = [
        AutoMethod::Otsu {},
        AutoMethod::MultiOtsu {},
        AutoMethod::Triangle {},
        AutoMethod::Li {},
        AutoMethod::Yen {},
        AutoMethod::KMeans { k: 3 },
    ];
    let current = choices.iter().position(|choice| choice == method).unwrap_or(5);
    let selected = select(ui, "Automatic algorithm", &names, current);
    if selected != current {
        *method = choices[selected];
    }
    if let AutoMethod::KMeans { k } = method {
        number(ui, "Clusters", k, "");
    }
}

fn limits<T: Numeric>(ui: &mut Ui, label: &str, limits: &mut ThresholdLimits<T>) {
    use ThresholdLimits::{Above, Below, Between};
    let (mode, lower, upper) = match *limits {
        Above { lower } => (0, lower, lower),
        Below { upper } => (1, upper, upper),
        Between { lower, upper } => (2, lower, upper),
    };
    *limits = match select(ui, label, &["Above", "Below", "Between"], mode) {
        0 => Above { lower },
        1 => Below { upper },
        _ => Between { lower, upper },
    };
    match limits {
        Above { lower } => number(ui, "Lower", lower, ""),
        Below { upper } => number(ui, "Upper", upper, ""),
        Between { lower, upper } => {
            number(ui, "Lower", lower, "");
            number(ui, "Upper", upper, "");
        }
    }
}

fn cleanup_fields(ui: &mut Ui, steps: &mut Vec<Cleanup>) {
    use Cleanup::*;
    let mut minimum = steps.iter().copied().find(|item| !matches!(item, FillHoles {} | Grow { .. }));
    let kind = match minimum {
        None => 0,
        Some(MinimumVoxels { .. }) => 1,
        Some(MinimumVolume { .. }) => 2,
        Some(MinimumEquivalentDiameter { .. }) => 3,
        Some(MinimumLongestExtent { .. }) => 4,
        Some(MinimumShortestExtent { .. }) => 5,
        _ => unreachable!(),
    };
    let selected =
        select(ui, "Cleanup minimum", &["Off", "Voxel count", "Volume", "Equivalent diameter", "Longest extent", "Shortest extent"], kind);
    if selected != kind {
        minimum = match selected {
            1 => Some(MinimumVoxels { voxels: 2 }),
            2 => Some(MinimumVolume { um3: 1.0 }),
            3 => Some(MinimumEquivalentDiameter { um: 1.0 }),
            4 => Some(MinimumLongestExtent { um: 1.0 }),
            5 => Some(MinimumShortestExtent { um: 1.0 }),
            _ => None,
        };
    }
    match &mut minimum {
        Some(MinimumVoxels { voxels }) => whole_number(ui, "Minimum", voxels, " voxels"),
        Some(MinimumVolume { um3 }) => number(ui, "Minimum", um3, " µm³"),
        Some(MinimumEquivalentDiameter { um } | MinimumLongestExtent { um } | MinimumShortestExtent { um }) => {
            number(ui, "Minimum", um, " µm")
        }
        _ => (),
    }
    let mut fill = steps.contains(&FillHoles {});
    ui.checkbox(&mut fill, "Fill holes");
    let mut grow = steps.iter().find_map(|step| if let Grow { voxels } = step { Some(*voxels) } else { None }).unwrap_or(0);
    number(ui, "Grow mask", &mut grow, " voxels");
    let selected = [minimum, fill.then_some(FillHoles {}), (grow > 0).then_some(Grow { voxels: grow })];
    if !steps.iter().copied().eq(selected.into_iter().flatten()) {
        *steps = selected.into_iter().flatten().collect();
    }
}

fn source(ui: &mut Ui, source: &mut Option<RecipeSource>) {
    let kind = match source {
        None => 0,
        Some(RecipeSource::Mask {}) => 1,
        Some(RecipeSource::Classifier { .. }) => 2,
    };
    let selected = select(ui, "Count source", &["Unknown", "Mask foreground", "Classifier"], kind);
    if selected != kind {
        *source = match selected {
            1 => Some(RecipeSource::Mask {}),
            2 => Some(RecipeSource::Classifier { model: None, particle_class: None, specimen: None }),
            _ => None,
        };
    }
    let Some(RecipeSource::Classifier { model, particle_class, specimen }) = source else { return };
    if model.is_none() && (particle_class.is_some() || matches!(specimen, Some(Specimen::Class { .. }))) {
        ui.label("Enter an exact model, then choose its class indices again.");
    }
    let before = model.clone();
    if select(ui, "Exact classifier model", &["Unknown", "Saved version and hash"], usize::from(model.is_some())) == 0 {
        *model = None;
    } else {
        let pin = model.get_or_insert_with(|| ModelPin { version: 1, blake3: String::new() });
        number(ui, "Saved version", &mut pin.version, "");
        ui.horizontal(|ui| {
            ui.label("BLAKE3 hash");
            ui.text_edit_singleline(&mut pin.blake3);
        });
    }
    if *model != before {
        *particle_class = None;
        if matches!(specimen, Some(Specimen::Class { .. })) {
            *specimen = None;
        }
    }
    optional_number(ui, "Counted class index", particle_class, 0, "");
    let kind = match specimen {
        None => 0,
        Some(Specimen::None {}) => 1,
        Some(Specimen::Class { .. }) => 2,
    };
    let selected = select(ui, "Specimen class", &["Unknown", "No specimen class", "Class index"], kind);
    if selected != kind {
        *specimen = match selected {
            1 => Some(Specimen::None {}),
            2 => Some(Specimen::Class { index: 0, shell: None }),
            _ => None,
        };
    }
    if let Some(Specimen::Class { index, shell }) = specimen {
        number(ui, "Specimen index", index, "");
        let (kind, distance) = match *shell {
            None => (0, 0.0),
            Some(Shell::Off {}) => (1, 0.0),
            Some(Shell::Near { distance_um }) => (2, distance_um),
            Some(Shell::Away { distance_um }) => (3, distance_um),
        };
        *shell = match select(ui, "Specimen surface rule", &["Unknown", "Off", "Within distance", "Farther than distance"], kind) {
            1 => Some(Shell::Off {}),
            2 => Some(Shell::Near { distance_um: distance }),
            3 => Some(Shell::Away { distance_um: distance }),
            _ => None,
        };
        if let Some(Shell::Near { distance_um } | Shell::Away { distance_um }) = shell {
            number(ui, "Distance", distance_um, " µm");
        }
    }
}

fn limit(ui: &mut Ui, label: &str, limit: &mut Option<Limit>, units: &str, unlimited: &str) {
    let (kind, value) = match *limit {
        None => (0, 0.0),
        Some(Limit::Unlimited {}) => (1, 0.0),
        Some(Limit::Value { value }) => (2, value),
    };
    *limit = match select(ui, label, &["Unknown", unlimited, "Set value"], kind) {
        1 => Some(Limit::Unlimited {}),
        2 => Some(Limit::Value { value }),
        _ => None,
    };
    if let Some(Limit::Value { value }) = limit {
        number(ui, "Value", value, units);
    }
}

fn rules(ui: &mut Ui, rules: &mut CountRules) {
    optional_number(ui, "Minimum equivalent diameter", &mut rules.min_diameter_um, 0.0, " µm");
    limit(ui, "Maximum equivalent diameter", &mut rules.max_diameter_um, " µm", "Unlimited");
    optional_number(ui, "Minimum sphericity", &mut rules.min_sphericity, 0.0, "");
    limit(ui, "Maximum elongation", &mut rules.max_elongation, "", "Unlimited");
    optional_number(ui, "Review margin", &mut rules.review_margin, 0.0, "");
    limit(ui, "Clump volume factor", &mut rules.clump_volume_factor, "", "Off");
    let kind = match rules.split {
        None => 0,
        Some(Split::Off {}) => 1,
        Some(Split::Watershed { .. }) => 2,
    };
    let selected = select(ui, "Splitting", &["Unknown", "Off", "Watershed"], kind);
    if selected != kind {
        rules.split = match selected {
            1 => Some(Split::Off {}),
            2 => Some(Split::Watershed { min_depth_um: 1.0, smooth_vox: 0.0 }),
            _ => None,
        };
    }
    if let Some(Split::Watershed { min_depth_um, smooth_vox }) = &mut rules.split {
        number(ui, "Minimum split depth", min_depth_um, " µm");
        number(ui, "Smoothing", smooth_vox, " voxels");
    }
    simple(ui, "Connectivity", &[(Neighbors::Six, "6 neighbours"), (Neighbors::TwentySix, "26 neighbours")], &mut rules.connectivity);
    if select(ui, "Tiling block dimensions", &["Unknown", "Set dimensions"], usize::from(rules.block_voxels.is_some())) == 0 {
        rules.block_voxels = None;
    } else {
        axes(ui, "Block", rules.block_voxels.get_or_insert([256; 3]));
    }
    optional_number(ui, "Tiling margin", &mut rules.margin_voxels, 0, " voxels");
    if select(ui, "Maximum reprocessed box", &["Unknown", "Set value"], usize::from(rules.max_object_box_voxels.is_some())) == 0 {
        rules.max_object_box_voxels = None;
    } else {
        whole_number(ui, "Maximum reprocessed box", rules.max_object_box_voxels.get_or_insert(1), " voxels");
    }
}
