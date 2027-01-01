//! Read-only work for the selected-scan recipe check.

use rvox_core::{Error, LoadOptions};
use rvox_count::recipe::{CompleteRecipe, Recipe, RecipeSource};
use rvox_workspace::recipe_preflight::{
    LoadCaps, RecipePlan, ScanAssessment, ScanContext, assess_scan, probe_source,
};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct CheckRequest {
    pub recipe: Recipe,
    pub items: Vec<CheckScan>,
    pub load: LoadOptions,
    pub caps: LoadCaps,
    pub model: Option<PathBuf>,
}

#[derive(Clone)]
pub(super) struct CheckScan {
    pub path: PathBuf,
    pub fingerprint: String,
    pub context: ScanContext,
}

// Only the request-local position and typed results leave the worker.
pub(super) enum CheckEvent {
    Started(usize),
    Scan(usize, Box<ScanReport>),
    Model(ModelStatus),
}

pub(super) struct ScanReport {
    pub assessment: Option<ScanAssessment>,
    pub fingerprint: FingerprintStatus,
    pub probe: ProbeStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ProbeStatus {
    HeaderRead,
    Missing,
    Invalid,
    Unsupported,
    Unreadable,
}

impl ProbeStatus {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::HeaderRead => "Source headers read.",
            Self::Missing => "The linked scan or its required files were not found.",
            Self::Invalid => "The source headers or required files are invalid or incomplete.",
            Self::Unsupported => "The linked scan uses an unsupported format or encoding.",
            Self::Unreadable => "The source headers could not be read.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FingerprintStatus {
    SampledMatch,
    PrimaryMatch,
    NoReference,
    Changed,
    Unavailable,
    Unchecked,
}

impl FingerprintStatus {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::SampledMatch => {
                "The sampled source fingerprint matches. File contents are sampled at the ends of up to three files per folder, so changes outside those samples can go undetected."
            }
            Self::PrimaryMatch => {
                "The sampled fingerprint matches for the linked file only. Detached data or other slices were not fingerprinted."
            }
            Self::NoReference => "This scan has no saved source fingerprint for comparison.",
            Self::Changed => "The sampled source fingerprint differs from the saved fingerprint.",
            Self::Unavailable => "The sampled source fingerprint could not be checked.",
            Self::Unchecked => {
                "The source fingerprint was skipped because the header check failed."
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ModelStatus {
    NotRequired,
    RecipeIncomplete,
    NoPin,
    Missing,
    Unreadable,
    Mismatch,
    Changed,
    Invalid,
    Verified,
}

impl ModelStatus {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::NotRequired => "The mask-only recipe needs no classifier.",
            Self::RecipeIncomplete => {
                "Complete the recipe before verifying its classifier and class selections."
            }
            Self::NoPin => "The classifier needs an exact saved version and digest.",
            Self::Missing => "The exact classifier file is unavailable for this project check.",
            Self::Unreadable => "The selected classifier file could not be read.",
            Self::Mismatch => "The classifier bytes do not match the pinned digest.",
            Self::Changed => "The classifier file changed during verification.",
            Self::Invalid => "The classifier or its class selections could not be verified.",
            Self::Verified => "The exact classifier and recipe class selections match.",
        }
    }
}

pub(super) fn run(request: CheckRequest, stop: &AtomicBool, mut emit: impl FnMut(CheckEvent)) {
    let stopped = || stop.load(Ordering::Relaxed);
    if stopped() {
        return;
    }
    let plan = RecipePlan::new(&request.recipe).ok();
    for (position, item) in request.items.iter().enumerate() {
        if stopped() {
            return;
        }
        emit(CheckEvent::Started(position));
        let source = probe_source(&item.path);
        if stopped() {
            return;
        }
        let report = match source {
            Ok(source) => {
                let fingerprint = check_fingerprint(item, source.primary_only);
                if stopped() {
                    return;
                }
                ScanReport {
                    assessment: plan.as_ref().map(|plan| {
                        assess_scan(plan, &source, item.context, &request.load, request.caps)
                    }),
                    fingerprint,
                    probe: ProbeStatus::HeaderRead,
                }
            }
            Err(error) => ScanReport {
                assessment: None,
                fingerprint: FingerprintStatus::Unchecked,
                probe: match error {
                    Error::NotFound(_) => ProbeStatus::Missing,
                    Error::Io { source, .. } if source.kind() == io::ErrorKind::NotFound => {
                        ProbeStatus::Missing
                    }
                    Error::Invalid(_) => ProbeStatus::Invalid,
                    Error::Unsupported(_) => ProbeStatus::Unsupported,
                    _ => ProbeStatus::Unreadable,
                },
            },
        };
        if stopped() {
            return;
        }
        emit(CheckEvent::Scan(position, Box::new(report)));
    }
    if stopped() {
        return;
    }
    let model = check_model(
        &request.recipe,
        plan.as_ref(),
        request.model.as_deref(),
        stopped,
    );
    if let Some(status) = model
        && !stopped()
    {
        emit(CheckEvent::Model(status));
    }
}

fn check_fingerprint(item: &CheckScan, primary_only: bool) -> FingerprintStatus {
    if item.fingerprint.is_empty() {
        return FingerprintStatus::NoReference;
    }
    match rvox_project::fingerprint(&item.path) {
        Ok(current) if current == item.fingerprint && primary_only => {
            FingerprintStatus::PrimaryMatch
        }
        Ok(current) if current == item.fingerprint => FingerprintStatus::SampledMatch,
        Ok(_) => FingerprintStatus::Changed,
        Err(_) => FingerprintStatus::Unavailable,
    }
}

fn check_model(
    recipe: &Recipe,
    plan: Option<&RecipePlan>,
    path: Option<&Path>,
    stopped: impl Fn() -> bool,
) -> Option<ModelStatus> {
    let pin = match &recipe.settings.source {
        Some(RecipeSource::Mask {}) => return Some(ModelStatus::NotRequired),
        Some(RecipeSource::Classifier { model: None, .. }) => return Some(ModelStatus::NoPin),
        Some(RecipeSource::Classifier {
            model: Some(pin), ..
        }) => pin,
        None => return Some(ModelStatus::RecipeIncomplete),
    };
    let Some(plan) = plan else {
        return Some(ModelStatus::RecipeIncomplete);
    };
    let Some(path) = path else {
        return Some(ModelStatus::Missing);
    };
    match verify_classifier(path, &plan.complete, &pin.blake3, stopped) {
        Ok(status) => status,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(ModelStatus::Missing),
        Err(_) => Some(ModelStatus::Unreadable),
    }
}

fn verify_classifier(
    path: &Path,
    recipe: &CompleteRecipe,
    digest: &str,
    stopped: impl Fn() -> bool,
) -> io::Result<Option<ModelStatus>> {
    let mut file = File::open(path)?;
    if rvox_project::hash_reader(&mut file)? != digest {
        return Ok(Some(ModelStatus::Mismatch));
    }
    if stopped() {
        return Ok(None);
    }
    // Bound the second read by the verified stream length. The recipe verifies the digest
    // again before parsing the model and checking class indices.
    let length = file.stream_position()?;
    file.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    file.take(length.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != length {
        return Ok(Some(ModelStatus::Changed));
    }
    if stopped() {
        return Ok(None);
    }
    Ok(Some(match recipe.verify_model(&bytes) {
        Ok(_) => ModelStatus::Verified,
        Err(_) => ModelStatus::Invalid,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{
        ClassDef, Decimation, Dims, FeatureKind, FeatureSet, FeatureSpec, Forest, ForestNode, Keep,
        LEAF, PixelClassifier, ThresholdRule, VoxelType,
    };
    use rvox_count::CountSettings;
    use rvox_count::recipe::{MaskPolicy, ModelPin};
    use rvox_project::ProjectStore;
    use std::collections::BTreeMap;
    use std::fs;

    fn classifier_json() -> String {
        rvox_core::classifier_json(&PixelClassifier {
            name: "Test classifier".into(),
            version: 1,
            classes: vec![ClassDef {
                name: "particle".into(),
                color: [200; 3],
            }],
            features: FeatureSet {
                features: vec![FeatureSpec {
                    kind: FeatureKind::Smoothed,
                    sigma_vox: 0.3,
                }],
                ..Default::default()
            },
            forest: Forest {
                num_classes: 1,
                num_features: 1,
                tree_roots: vec![0],
                nodes: vec![ForestNode {
                    feature: LEAF,
                    threshold: 0.0,
                    left: 0,
                    right: 0,
                }],
                leaf_probs: vec![1.0],
            },
            trained_voxel_um: 2.5,
            training: Default::default(),
            neighbours: Default::default(),
            second: None,
        })
        .unwrap()
    }

    fn request(
        items: Vec<CheckScan>,
        pin: Option<ModelPin>,
        selected: Option<&Path>,
        class: u8,
    ) -> CheckRequest {
        let load = LoadOptions {
            decimation: Decimation::Fixed(1),
            ..LoadOptions::default()
        };
        let recipe = Recipe::from_method(
            "Test recipe".into(),
            &load,
            VoxelType::U8,
            MaskPolicy::from_rule(ThresholdRule::manual(Keep::Above, 27, 255)).unwrap(),
            pin,
            CountSettings::for_object(20.0, 2.5, class),
        )
        .unwrap();
        CheckRequest {
            recipe,
            items,
            load,
            caps: LoadCaps::default(),
            model: selected.map(Path::to_path_buf),
        }
    }

    // None marks a directory, so unexpected files or directories also fail the comparison.
    fn snapshot(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut files = BTreeMap::new();
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files.extend(snapshot(&path));
                files.insert(path, None);
            } else {
                files.insert(path.clone(), Some(fs::read(path).unwrap()));
            }
        }
        files
    }

    #[test]
    fn read_only_checks_report_partial_fingerprint_and_verify_one_model_per_request() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("linked.nrrd");
        let raw = folder.path().join("voxels.raw");
        fs::write(&source, b"NRRD0005\ntype: uint8\ndimension: 3\nsizes: 2 2 2\nspacings: 2.5 2.5 2.5\nencoding: raw\ndata file: voxels.raw\n\n").unwrap();
        fs::write(&raw, [0_u8; 8]).unwrap();
        let mut project =
            ProjectStore::create(&folder.path().join("project"), "Synthetic").unwrap();
        let dataset = project
            .add_dataset(&source, Dims::new(2, 2, 2), [2.5; 3])
            .unwrap();
        project.save().unwrap();
        let item = CheckScan {
            path: project.dataset_path(&dataset).unwrap(),
            fingerprint: project.dataset(&dataset).unwrap().fingerprint.clone(),
            context: ScanContext::default(),
        };
        let model = folder.path().join("classifier.json");
        let wrong_model = folder.path().join("other.json");
        let missing_model = folder.path().join("missing.json");
        let text = classifier_json();
        fs::write(&model, &text).unwrap();
        fs::write(&wrong_model, format!("{text}\n")).unwrap();
        let pin = ModelPin::new(1, &rvox_project::hash_text(&text)).unwrap();
        let before = snapshot(folder.path());

        for (pin, selected, class, expected) in [
            (Some(pin.clone()), &model, 0, ModelStatus::Verified),
            (Some(pin.clone()), &model, 4, ModelStatus::Invalid),
            (Some(pin.clone()), &wrong_model, 0, ModelStatus::Mismatch),
            (Some(pin), &missing_model, 0, ModelStatus::Missing),
            (None, &missing_model, 0, ModelStatus::NotRequired),
        ] {
            let mut events = Vec::new();
            run(
                request(vec![item.clone(), item.clone()], pin, Some(selected), class),
                &AtomicBool::new(false),
                |event| events.push(event),
            );
            let [
                CheckEvent::Started(0),
                CheckEvent::Scan(0, first),
                CheckEvent::Started(1),
                CheckEvent::Scan(1, second),
                CheckEvent::Model(status),
            ] = events.as_slice()
            else {
                panic!("expected two scan reports and one model report");
            };
            for report in [first, second] {
                assert_eq!(report.probe, ProbeStatus::HeaderRead);
                assert_eq!(report.fingerprint, FingerprintStatus::PrimaryMatch);
                assert!(report.assessment.is_some());
            }
            assert_eq!(*status, expected);
            assert_eq!(snapshot(folder.path()), before);
        }

        let stop = AtomicBool::new(false);
        let mut events = Vec::new();
        run(
            request(vec![item.clone(), item], None, None, 0),
            &stop,
            |event| {
                if matches!(event, CheckEvent::Scan(..)) {
                    stop.store(true, Ordering::Relaxed);
                }
                events.push(event);
            },
        );
        assert!(matches!(
            events.as_slice(),
            [CheckEvent::Started(0), CheckEvent::Scan(0, _)]
        ));
        assert_eq!(snapshot(folder.path()), before);
    }
}
