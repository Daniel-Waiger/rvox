//! Classifier versions, label files and results.

use crate::files::{
    atomic_write, classifier_path, hash_reader, hash_text, is_link, is_safe_id, plain_parts, require_directory, result_path, safe_id, unique_token,
};
use crate::store::ProjectStore;
use crate::time::now_rfc3339;
use rvox_core::{ClassifierRef, DatasetEntry, Error, PixelClassifier, RESULT_SUMMARY_FILE, Result, ResultRef, ReviewStatus, ThresholdRule};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

/// The name under which [`ProjectStore::begin_pick_result`] stores objects that the user
/// picked: a "classifier name" with version 0 that no classifier may use.
pub const PICKS_NAME: &str = "picks";

/// The name under which [`ProjectStore::begin_mask_result`] stores the objects of a mask, like
/// [`PICKS_NAME`].
pub const MASK_NAME: &str = "from the mask";
/// Folder of such a result. A classifier run folder always ends in "-v<version>".
const MASK_FOLDER: &str = "mask";
const LABELS_FILE: &str = "labels.rvseg";
const OBJECTS_FILE: &str = "objects.csv";
const PROVENANCE_FILE: &str = "provenance.json";
const PUBLISHED_PREFIX: &str = "saved-";

/// How a staged result was made.
pub enum ResultSource<'a> {
    Classifier(&'a ClassifierRef),
    Mask,
    Picks,
}

/// Where publication gets the labels for the objects being saved.
pub enum ResultLabels<'a> {
    /// The worker wrote the labels to the pending result's label path.
    Staged,
    /// Copy a completed worker or draft label file into this result.
    Copy(&'a Path),
    /// Reuse a current result's published labels by reference when safe, otherwise copy them.
    Existing { path: &'a Path, result: &'a ResultRef },
    /// There are no labels, for example for hand-picked objects.
    Absent,
}

impl<'a> ResultLabels<'a> {
    fn source_path(&self) -> Option<&'a Path> {
        match self {
            Self::Copy(path) | Self::Existing { path, .. } => Some(path),
            Self::Staged | Self::Absent => None,
        }
    }
}

/// A new result's private directory and its identity for a publication retry.
/// Keep it alive until workers writing to its paths have finished.
#[derive(Debug)]
pub struct PendingResult {
    project_folder: PathBuf,
    dataset: DatasetEntry,
    final_name: String,
    state: Publication,
}

#[derive(Debug)]
enum Publication {
    Staging(tempfile::TempDir),
    Finalized(Box<FinalizedResult>),
}

#[derive(Debug)]
struct FinalizedResult {
    result: ResultRef,
    previous: Option<ResultRef>,
    provenance_hash: String,
    provenance_len: u64,
    labels_source: Option<PathBuf>,
    has_labels: bool,
    published: bool,
}

impl PendingResult {
    /// The label file for this result. The path changes when the directory is finalized.
    pub fn labels_path(&self) -> PathBuf {
        match &self.state {
            Publication::Staging(folder) => folder.path().join(LABELS_FILE),
            Publication::Finalized(done) => self.project_folder.join(&done.result.labels_file),
        }
    }

    /// The object table path for this result, including after finalization.
    pub fn objects_path(&self) -> PathBuf {
        match &self.state {
            Publication::Staging(folder) => folder.path().join(OBJECTS_FILE),
            Publication::Finalized(done) => self.project_folder.join(&done.result.objects_file),
        }
    }

    /// The directory where producers can write `objects.csv`, `summary.json` and `labels.rvseg`.
    /// An absent directory means the previous publication attempt has already finalized it.
    fn staging_folder(&self) -> Option<&Path> {
        match &self.state {
            Publication::Staging(folder) => Some(folder.path()),
            _ => None,
        }
    }

    /// The dataset for which the staging directory was created.
    pub fn dataset_id(&self) -> &str {
        &self.dataset.id
    }
}

/// What stands before the rule of the mask in force in a rules text.
const MASK_LINE: &str = "\nmask=";

/// A rules text with the mask in force as its last line. `mask`: the text of its rule, empty
/// without a mask. The functions of the results take the line off again and keep the mask apart
/// from the rules ([`ResultRef::mask`]).
pub fn with_mask(rules_text: &str, mask: &str) -> String {
    if mask.is_empty() {
        return rules_text.to_string();
    }
    format!("{rules_text}{MASK_LINE}{mask}")
}

/// The rules and the mask of a text made by [`with_mask`].
fn split_mask(text: &str) -> (&str, &str) {
    text.rsplit_once(MASK_LINE).unwrap_or((text, ""))
}

/// The lines of a rules text that act on the objects of a mask: a mask has no classes, so the
/// classes and the surface rule say nothing about them.
fn mask_rules(rules: &str) -> String {
    let of_classes = ["particle_class=", "specimen_class=", "shell_um=", "shell_side="];
    rules.lines().filter(|l| !of_classes.iter().any(|k| l.starts_with(k))).collect::<Vec<_>>().join("\n")
}

fn is_mask_result(r: &ResultRef) -> bool {
    r.classifier_name == MASK_NAME && r.classifier_version == 0 && r.classifier_hash.is_empty()
}

/// A result that no classifier made (version 0, no hash).
fn is_pick_result(r: &ResultRef) -> bool {
    r.classifier_name == PICKS_NAME && r.classifier_version == 0 && r.classifier_hash.is_empty()
}

fn describe_result(dataset: &DatasetEntry, folder: &str, (name, version, hash): (String, u32, String), text: &str) -> ResultRef {
    let (rules, mask) = split_mask(text);
    let uses_calibration = name != PICKS_NAME && ThresholdRule::from_text(mask).is_some_and(|rule| rule.needs_calibration());
    let relative = format!("results/{}/{folder}", dataset.id);
    ResultRef {
        dataset_id: dataset.id.clone(),
        classifier_name: name,
        classifier_version: version,
        classifier_hash: hash,
        rules_hash: hash_text(rules),
        mask: mask.to_string(),
        mask_source_voxel_um: uses_calibration.then_some(dataset.voxel_um),
        labels_file: PathBuf::from(format!("{relative}/{LABELS_FILE}")),
        objects_file: PathBuf::from(format!("{relative}/{OBJECTS_FILE}")),
        review: ReviewStatus::NotStarted,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        created: now_rfc3339(),
    }
}

fn result_key(result: &ResultRef) -> (String, String, u32) {
    (result.dataset_id.clone(), result.classifier_name.clone(), result.classifier_version)
}

fn same_result_slot(a: &ResultRef, b: &ResultRef) -> bool {
    a.dataset_id == b.dataset_id && a.classifier_name == b.classifier_name && a.classifier_version == b.classifier_version
}

fn is_published_folder(name: &str) -> bool {
    let Some(token) = name.strip_prefix(PUBLISHED_PREFIX) else { return false };
    let mut parts = token.split('-');
    parts.clone().count() == 4 && parts.all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

fn published_file_folder<'a>(file: &'a Path, dataset_id: &str, filename: &str) -> Option<&'a str> {
    match plain_parts(file).as_deref() {
        Some(["results", scan, folder, name]) if *scan == dataset_id && *name == filename && is_published_folder(folder) => Some(*folder),
        _ => None,
    }
}

fn require_output(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?;
    if !metadata.is_file() || is_link(&metadata) {
        return Err(Error::invalid(format!("{} is not a result file", path.display())));
    }
    Ok(())
}

fn sync_output(path: &Path) -> Result<()> {
    require_output(path)?;
    OpenOptions::new().write(true).open(path).and_then(|file| file.sync_all()).map_err(|e| Error::io(path, e))
}

fn copy_labels(source: &Path, target: &Path) -> Result<()> {
    let mut source = File::open(source).map_err(|e| Error::io(source, e))?;
    let temp = target.with_extension("copy.tmp");
    let result = (|| {
        let mut output = File::create(&temp).map_err(|e| Error::io(&temp, e))?;
        std::io::copy(&mut source, &mut output).map_err(|e| Error::io(&temp, e))?;
        drop(output);
        fs::rename(&temp, target).map_err(|e| Error::io(target, e))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> Result<()> {
    fs::File::open(path).and_then(|dir| dir.sync_all()).map_err(|e| Error::io(path, e))
}

/// Whether the newest result of a dataset is up to date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResultStatus {
    None,
    Current,
    Stale(StaleReason),
}

/// Why a result is out of date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaleReason {
    /// A newer version of the classifier exists.
    OlderClassifier { used: u32, latest: u32 },
    /// The classifier file is not the one that made the result (edited, replaced or gone).
    ClassifierFileChanged,
    /// The object rules differ.
    RulesChanged,
    /// The mask rule or its physical calibration differs.
    MaskChanged,
}

/// Content of `provenance.json`: where a result came from.
#[derive(Serialize)]
struct Provenance<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    result_id: Option<&'a str>,
    dataset_id: &'a str,
    dataset_path: &'a Path,
    dataset_fingerprint: &'a str,
    dims: rvox_core::Dims,
    voxel_um: [f64; 3],
    classifier_name: &'a str,
    classifier_version: u32,
    classifier_hash: &'a str,
    rules_hash: &'a str,
    /// The rules themselves, when the result was begun by this program run.
    rules: Option<&'a str>,
    /// The rule of the mask, and the same in words. Not there without a mask.
    #[serde(skip_serializing_if = "Option::is_none")]
    mask: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mask_words: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mask_source_voxel_um: Option<[f64; 3]>,
    labels_file: &'a Path,
    objects_file: &'a Path,
    app_version: &'a str,
    created: &'a str,
}

/// True when every floating-point number of a classifier is finite.
fn all_finite(c: &PixelClassifier) -> bool {
    let scales = |f: &rvox_core::FeatureSet| f.features.iter().all(|f| f.sigma_vox.is_finite());
    let forest = |f: &rvox_core::Forest| f.nodes.iter().all(|n| n.threshold.is_finite()) && f.leaf_probs.iter().all(|p| p.is_finite());
    let second = |s: &rvox_core::SecondPass| {
        scales(&s.context) && forest(&s.forest) && s.held_out_accuracy.is_none_or(f32::is_finite) && s.seconds.is_finite()
    };
    scales(&c.features)
        && forest(&c.forest)
        && c.second.as_ref().is_none_or(second)
        && c.trained_voxel_um.is_finite()
        && c.training.oob_accuracy.is_none_or(f32::is_finite)
        && c.training.seconds.is_finite()
}

impl ProjectStore {
    fn classifier_ref(&self, name: &str, version: u32) -> Option<&ClassifierRef> {
        self.project.classifiers.iter().find(|c| c.name == name && c.version == version)
    }

    /// Store a classifier as the next version of its name (1, 2, 3, ...); the `version` of
    /// the argument is ignored. The file is written at once and never overwritten; call
    /// [`save`](Self::save) to record it in the project. Error for an empty name, for the
    /// name [`PICKS_NAME`] and for numbers that JSON cannot hold (NaN, infinity).
    pub fn add_classifier(&mut self, classifier: &PixelClassifier) -> Result<ClassifierRef> {
        self.writable()?;
        if classifier.name.trim().is_empty() {
            return Err(Error::invalid("the classifier name is empty"));
        }
        if classifier.name == PICKS_NAME {
            return Err(Error::invalid(format!("the name {PICKS_NAME:?} is kept for picked objects; use another name")));
        }
        if classifier.name == MASK_NAME {
            return Err(Error::invalid(format!("the name {MASK_NAME:?} is kept for the objects of a mask; use another name")));
        }
        let latest = self.latest_classifier(&classifier.name).map_or(0, |c| c.version);
        let version = latest.checked_add(1).ok_or_else(|| Error::invalid("no free classifier version number"))?;
        let stored = PixelClassifier { version, ..classifier.clone() };
        // JSON writes NaN and infinity as "null": such a file could not be read back.
        if !all_finite(&stored) {
            return Err(Error::invalid(format!(
                "classifier {:?} has a number that cannot be stored (not a number or infinite)",
                stored.name
            )));
        }
        if stored.neighbours.second_pass() && stored.second.is_none() {
            return Err(Error::invalid("the second pass of the classifier is not trained"));
        }
        let text = rvox_core::classifier_json(&stored).map_err(|e| Error::other(e.to_string()))?;

        let folder = self.folder.join("classifiers");
        std::fs::create_dir_all(&folder).map_err(|e| Error::io(&folder, e))?;
        // Different names can give the same file name ("A b" and "a_b"): add _2, _3, ...
        let base = format!("{}-v{version}", safe_id(&stored.name));
        let mut file = format!("{base}.json");
        let mut n = 1;
        while folder.join(&file).exists()
            || self.project.classifiers.iter().any(|c| c.file == Path::new(&format!("classifiers/{file}")))
        {
            n += 1;
            file = format!("{base}_{n}.json");
        }
        atomic_write(&folder.join(&file), text.as_bytes())?;

        let entry = ClassifierRef {
            name: stored.name,
            version,
            file: PathBuf::from(format!("classifiers/{file}")),
            hash: hash_text(&text),
            created: now_rfc3339(),
        };
        self.project.classifiers.push(entry.clone());
        Ok(entry)
    }

    /// Read a stored classifier. Error when the file was changed after it was stored.
    pub fn load_classifier(&self, name: &str, version: u32) -> Result<PixelClassifier> {
        let entry = self
            .classifier_ref(name, version)
            .ok_or_else(|| Error::NotFound(format!("no classifier {name:?} version {version} in the project")))?;
        let path = classifier_path(&self.folder, &entry.file)?;
        let text = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
        if hash_text(&text) != entry.hash {
            return Err(Error::invalid(format!("{} was changed after it was stored", path.display())));
        }
        rvox_core::classifier_from_json(text.as_bytes()).map_err(|e| Error::invalid(format!("{}: {e}", path.display())))
    }

    /// The highest version of a classifier name.
    pub fn latest_classifier(&self, name: &str) -> Option<&ClassifierRef> {
        self.project.classifiers.iter().filter(|c| c.name == name).max_by_key(|c| c.version)
    }

    /// Where the training labels of a dataset are (the file may not exist yet). The path is
    /// always inside `labels/`.
    pub fn labels_path(&self, dataset_id: &str) -> PathBuf {
        let id = if is_safe_id(dataset_id) { dataset_id.to_string() } else { safe_id(dataset_id) };
        self.folder.join("labels").join(format!("{id}.rvlbl"))
    }

    pub fn has_labels(&self, dataset_id: &str) -> bool {
        is_safe_id(dataset_id) && self.labels_path(dataset_id).is_file()
    }

    fn result_dataset(&self, dataset_id: &str) -> Result<&DatasetEntry> {
        self.dataset(dataset_id)
            .filter(|_| is_safe_id(dataset_id))
            .ok_or_else(|| Error::NotFound(format!("no dataset {dataset_id:?} in the project")))
    }

    fn result_classifier(&self, classifier: &ClassifierRef) -> Result<&ClassifierRef> {
        let entry = self
            .classifier_ref(&classifier.name, classifier.version)
            .filter(|c| c.hash == classifier.hash)
            .ok_or_else(|| {
                Error::NotFound(format!("classifier {:?} version {} is not in the project", classifier.name, classifier.version))
            })?;
        classifier_path(&self.folder, &entry.file)?;
        Ok(entry)
    }

    fn result_staging_parent(&self, dataset_id: &str) -> Result<PathBuf> {
        self.writable()?;
        self.result_dataset(dataset_id)?;
        require_directory(&self.folder, &fs::symlink_metadata(&self.folder).map_err(|e| Error::io(&self.folder, e))?)?;
        let results = self.folder.join("results");
        let folder = results.join(dataset_id);
        for path in [&results, &folder] {
            match fs::create_dir(path) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    require_directory(path, &fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?)?;
                }
                Err(e) => return Err(Error::io(path, e)),
            }
        }
        Ok(folder)
    }

    /// Reserve a directory on the project volume for an unsaved count's labels. Keep the
    /// directory after writing a draft that references it (see [`tempfile::TempDir::keep`]).
    pub fn stage_draft_labels(&self, dataset_id: &str) -> Result<tempfile::TempDir> {
        let parent = self.result_staging_parent(dataset_id)?;
        tempfile::Builder::new().prefix(".draft-labels-").tempdir_in(&parent).map_err(|e| Error::io(&parent, e))
    }

    /// Reserve a private directory on the project volume for a new result. It is removed
    /// on drop if still in staging. Finalized directories are retained for publication retry
    /// or because a saved project can refer to them.
    pub fn stage_result(&self, dataset_id: &str) -> Result<PendingResult> {
        let parent = self.result_staging_parent(dataset_id)?;
        let token = unique_token();
        let staging = tempfile::Builder::new()
            .prefix(&format!(".pending-{token}-"))
            .tempdir_in(&parent)
            .map_err(|e| Error::io(&parent, e))?;
        Ok(PendingResult {
            project_folder: self.folder.clone(),
            dataset: self.result_dataset(dataset_id)?.clone(),
            final_name: format!("{PUBLISHED_PREFIX}{token}"),
            state: Publication::Staging(staging),
        })
    }

    /// The directory for the label and table writers while the result is still in staging.
    /// After finalization, the files cannot be edited through this handle.
    pub fn staged_result_folder<'a>(&self, pending: &'a PendingResult) -> Result<Option<&'a Path>> {
        self.writable()?;
        if self.folder != pending.project_folder {
            return Err(Error::invalid("the staged result belongs to a different project"));
        }
        let results = self.folder.join("results");
        let scan = results.join(pending.dataset_id());
        let final_folder = scan.join(&pending.final_name);
        let folder = pending.staging_folder().unwrap_or(&final_folder);
        for path in [self.folder.as_path(), results.as_path(), scan.as_path(), folder] {
            require_directory(path, &fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?)?;
        }
        if let Publication::Finalized(done) = &pending.state {
            for file in [OBJECTS_FILE, RESULT_SUMMARY_FILE, PROVENANCE_FILE] {
                require_output(&folder.join(file))?;
            }
            if done.has_labels {
                let labels = pending.labels_path();
                let parent = labels.parent().ok_or_else(|| Error::invalid("labels file without a directory"))?;
                require_directory(parent, &fs::symlink_metadata(parent).map_err(|e| Error::io(parent, e))?)?;
                require_output(&labels)?;
            }
        }
        Ok(pending.staging_folder())
    }

    /// Prepare a result: make its folder and describe it. The paths in the returned value
    /// are relative to the project folder (see [`resolve_file`](Self::resolve_file)).
    /// Write the two files, then call [`commit_result`](Self::commit_result).
    ///
    /// A result of the same dataset and classifier version uses the same folder, so
    /// writing the files replaces the old ones; a warning is added when that result was
    /// under review. `rules_text` can hold the mask in force, see [`with_mask`].
    pub fn begin_result(&mut self, dataset_id: &str, classifier: &ClassifierRef, rules_text: &str) -> Result<ResultRef> {
        self.result_dataset(dataset_id)?;
        let entry = self.result_classifier(classifier)?;
        // The classifier file name (without ".json") is unique, so it names the run folder.
        let run = plain_parts(&entry.file)
            .and_then(|p| p.last().map(|f| f.strip_suffix(".json").unwrap_or(f).to_string()))
            .filter(|run| !run.is_empty())
            .ok_or_else(|| Error::invalid("unsafe classifier file name"))?;
        let (name, version, hash) = (entry.name.clone(), entry.version, entry.hash.clone());

        self.new_result(dataset_id, &run, (name, version, hash), rules_text)
    }

    /// Prepare a result that no classifier made: the objects the user picked. Like
    /// [`begin_result`](Self::begin_result), with the classifier name [`PICKS_NAME`], version
    /// 0 and an empty hash, in the folder `results/<dataset id>/picks`. A committed pick
    /// result replaces the older pick result of the dataset.
    /// [`result_status`](Self::result_status) with the name "picks" says `Current` as long as
    /// the rules text is the same.
    pub fn begin_pick_result(&mut self, dataset_id: &str, rules_text: &str) -> Result<ResultRef> {
        self.result_dataset(dataset_id)?;
        // A classifier run folder always ends in "-v<version>", so "picks" is free.
        self.new_result(dataset_id, PICKS_NAME, (PICKS_NAME.to_string(), 0, String::new()), rules_text)
    }

    /// Prepare a result of the objects of a mask, counted without a classifier. Like
    /// [`begin_pick_result`](Self::begin_pick_result), with the name [`MASK_NAME`]. The rules of
    /// `rules_text` that speak of classes are left out, and its mask says which mask it was.
    pub fn begin_mask_result(&mut self, dataset_id: &str, rules_text: &str) -> Result<ResultRef> {
        self.result_dataset(dataset_id)?;
        let (rules, mask) = split_mask(rules_text);
        let text = with_mask(&mask_rules(rules), mask);
        self.new_result(dataset_id, MASK_FOLDER, (MASK_NAME.to_string(), 0, String::new()), &text)
    }

    /// Make the folder `results/<dataset id>/<run>` and describe the result in it. The
    /// caller has checked the dataset id.
    fn new_result(
        &mut self,
        dataset_id: &str,
        run: &str,
        classifier: (String, u32, String),
        rules_text: &str,
    ) -> Result<ResultRef> {
        self.writable()?;
        let result = describe_result(self.result_dataset(dataset_id)?, run, classifier, rules_text);
        let labels_full = result_path(&self.folder, &result.labels_file, dataset_id)?;
        if let Some(folder) = labels_full.parent() {
            fs::create_dir_all(folder).map_err(|e| Error::io(folder, e))?;
        }
        let reviewed = self.project.results.iter().any(|r| same_result_slot(r, &result) && r.review != ReviewStatus::NotStarted);
        if reviewed {
            let (name, version) = (&result.classifier_name, result.classifier_version);
            self.warn(format!("dataset {dataset_id:?}: the reviewed result of {name:?} version {version} will be replaced"));
        }
        self.rules.insert(result_key(&result), split_mask(rules_text).0.to_string());
        Ok(result)
    }

    /// Record a finished result (it replaces an older one of the same dataset and
    /// classifier version, and is now the newest one) and write `provenance.json` next to
    /// it. Call [`save`](Self::save) afterwards.
    pub fn commit_result(&mut self, result: ResultRef) -> Result<()> {
        self.writable()?;
        for file in [&result.labels_file, &result.objects_file] {
            if let Some(["results", _, folder, _]) = plain_parts(file).as_deref() && is_published_folder(folder) {
                return Err(Error::invalid("a published result cannot be overwritten"));
            }
        }
        let labels = result_path(&self.folder, &result.labels_file, &result.dataset_id)?;
        result_path(&self.folder, &result.objects_file, &result.dataset_id)?;
        let folder = labels.parent().ok_or_else(|| Error::invalid("result file without a folder"))?;
        let rules = self.rules.get(&result_key(&result)).filter(|t| hash_text(t) == result.rules_hash).map(String::as_str);
        self.write_provenance(&result, rules, None, folder)?;
        self.project.results.retain(|r| !same_result_slot(r, &result));
        self.project.results.push(result);
        Ok(())
    }

    /// Read the scan-scoped identity of a saved result snapshot from parsed provenance.
    /// Older provenance without the field has unknown identity. A present identity must
    /// agree with the staged result's paths and metadata. Each new snapshot gets its own
    /// identity, including saves that reuse a previous snapshot's labels.
    pub fn result_identity<'a>(result: &ResultRef, provenance: &'a Value) -> Result<Option<&'a str>> {
        let record = provenance.as_object().ok_or_else(|| Error::invalid("result provenance is not a JSON object"))?;
        let Some(id) = record.get("result_id") else { return Ok(None) };
        let mismatch = || Error::invalid("saved result identity does not match the result paths or provenance");
        let id = id.as_str().ok_or_else(mismatch)?;
        let dataset = &result.dataset_id;
        let text = |key| record.get(key).and_then(Value::as_str);
        let mask = if result.mask.is_empty() { None } else { Some(result.mask.as_str()) };
        let mask_matches = match record.get("mask") {
            None => mask.is_none(),
            Some(value) => value.as_str().is_some_and(|value| Some(value) == mask),
        };
        let calibration_matches = match (record.get("mask_source_voxel_um"), result.mask_source_voxel_um) {
            (None, None) => true,
            (Some(value), Some(expected)) => <[f64; 3]>::deserialize(value).is_ok_and(|actual| actual == expected),
            _ => false,
        };
        if !is_safe_id(dataset)
            || published_file_folder(&result.objects_file, dataset, OBJECTS_FILE) != Some(id)
            || published_file_folder(&result.labels_file, dataset, LABELS_FILE).is_none()
            || text("dataset_id") != Some(dataset.as_str())
            || text("objects_file") != result.objects_file.to_str()
            || text("labels_file") != result.labels_file.to_str()
            || text("classifier_name") != Some(result.classifier_name.as_str())
            || record.get("classifier_version").and_then(Value::as_u64) != Some(result.classifier_version.into())
            || text("classifier_hash") != Some(result.classifier_hash.as_str())
            || text("rules_hash") != Some(result.rules_hash.as_str())
            || text("rules").is_none_or(|rules| hash_text(rules) != result.rules_hash)
            || !mask_matches
            || !calibration_matches
            || text("app_version") != Some(result.app_version.as_str())
            || result.created.is_empty()
            || text("created") != Some(result.created.as_str())
        {
            return Err(mismatch());
        }
        Ok(Some(id))
    }

    /// Publish staged files, then save the project with the new result. A retry uses
    /// the same handle and result snapshot. If the count has changed, start a new staging
    /// directory. Use [`ResultLabels::Absent`] for a result without labels.
    pub fn publish_result(
        &mut self,
        pending: &mut PendingResult,
        source: ResultSource<'_>,
        rules: &str,
        review: ReviewStatus,
        labels: ResultLabels<'_>,
    ) -> Result<ResultRef> {
        self.staged_result_folder(pending)?;
        let dataset = self.result_dataset(pending.dataset_id())?;
        if dataset.path != pending.dataset.path
            || dataset.fingerprint != pending.dataset.fingerprint
            || dataset.dims != pending.dataset.dims
            || dataset.voxel_um != pending.dataset.voxel_um
        {
            return Err(Error::invalid("the scan changed while making the result; make the count again"));
        }
        let temporary_lock = self.lock_token.is_none();
        if temporary_lock {
            self.lock("Save result", f64::INFINITY)?;
        }
        let published = self.publish_with_lock(pending, source, rules, review, labels);
        if temporary_lock && let Err(e) = self.unlock() {
            log::warn!("cannot release the project lock: {e}");
        }
        published
    }

    fn publish_with_lock(
        &mut self,
        pending: &mut PendingResult,
        source: ResultSource<'_>,
        rules: &str,
        review: ReviewStatus,
        labels: ResultLabels<'_>,
    ) -> Result<ResultRef> {
        let (classifier, text) = match source {
            ResultSource::Classifier(classifier) => {
                let entry = self.result_classifier(classifier)?;
                ((entry.name.clone(), entry.version, entry.hash.clone()), Cow::Borrowed(rules))
            }
            ResultSource::Mask => {
                let (rules, mask) = split_mask(rules);
                ((MASK_NAME.to_string(), 0, String::new()), Cow::Owned(with_mask(&mask_rules(rules), mask)))
            }
            ResultSource::Picks => ((PICKS_NAME.to_string(), 0, String::new()), Cow::Borrowed(rules)),
        };
        let mut result = describe_result(&pending.dataset, &pending.final_name, classifier, &text);
        result.review = review;
        let has_labels = !matches!(labels, ResultLabels::Absent);
        let labels_source = labels.source_path();

        if let Publication::Finalized(done) = &pending.state {
            result.created.clone_from(&done.result.created);
            result.labels_file.clone_from(&done.result.labels_file);
            if result != done.result || has_labels != done.has_labels || labels_source != done.labels_source.as_deref() {
                return Err(Error::invalid("the staged result does not match this save; stage the updated count again"));
            }
            let provenance = pending.objects_path().with_file_name(PROVENANCE_FILE);
            let file = File::open(&provenance).map_err(|e| Error::io(&provenance, e))?;
            let hash = hash_reader(file.take(done.provenance_len + 1)).map_err(|e| Error::io(&provenance, e))?;
            if hash != done.provenance_hash {
                return Err(Error::invalid("the staged result provenance changed after finalization"));
            }
            if done.published {
                if self.project.results.iter().any(|r| r == &done.result) {
                    return Ok(done.result.clone());
                }
                return Err(Error::invalid("this result has already been published and has since changed"));
            }
        } else if let Some(staging) = pending.staging_folder() {
            let previous = self.project.results.iter().find(|r| same_result_slot(r, &result)).cloned();
            sync_output(&staging.join(OBJECTS_FILE))?;
            sync_output(&staging.join(RESULT_SUMMARY_FILE))?;
            self.stage_labels(staging, &mut result, labels, previous.as_ref())?;
            let (provenance_hash, provenance_len) = self.write_provenance(&result, Some(split_mask(&text).0), Some(&pending.final_name), staging)?;
            #[cfg(unix)]
            sync_directory(staging)?;
            let final_folder = self.folder.join("results").join(pending.dataset_id()).join(&pending.final_name);
            self.refresh_lock()?;
            match fs::symlink_metadata(&final_folder) {
                Ok(_) => return Err(Error::invalid(format!("result folder already exists: {}", final_folder.display()))),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(Error::io(&final_folder, e)),
            }
            fs::rename(staging, &final_folder).map_err(|e| Error::io(&final_folder, e))?;
            let done = FinalizedResult {
                result,
                previous,
                provenance_hash,
                provenance_len,
                labels_source: labels_source.map(Path::to_path_buf),
                has_labels,
                published: false,
            };
            let state = std::mem::replace(&mut pending.state, Publication::Finalized(Box::new(done)));
            if let Publication::Staging(folder) = state {
                let _ = folder.keep();
            }
        }

        #[cfg(unix)]
        let dataset_id = pending.dataset_id().to_owned();
        let Publication::Finalized(done) = &mut pending.state else {
            unreachable!("publication either finalized the staging directory or is retrying the manifest");
        };
        #[cfg(unix)]
        {
            let results = self.folder.join("results");
            sync_directory(&results.join(&dataset_id))?;
            sync_directory(&results)?;
        }
        let result = &done.result;
        let previous = done.previous.as_ref();
        if self.project.results.iter().find(|r| same_result_slot(r, result)) != previous {
            return Err(Error::invalid("the previous result changed while saving; save the count again"));
        }
        let mut project = self.project.clone();
        project.results.retain(|r| !same_result_slot(r, result));
        project.results.push(result.clone());
        self.refresh_lock()?;
        self.save_project(Some(project))?;

        if previous.is_some_and(|r| r.review != ReviewStatus::NotStarted) {
            let (dataset, name, version) = (&result.dataset_id, &result.classifier_name, result.classifier_version);
            self.warn(format!("dataset {dataset:?}: replaced the reviewed result of {name:?} version {version}"));
        }
        done.published = true;
        Ok(result.clone())
    }

    fn stage_labels(&self, staging: &Path, result: &mut ResultRef, labels: ResultLabels<'_>, previous: Option<&ResultRef>) -> Result<()> {
        let target = staging.join(LABELS_FILE);
        if let ResultLabels::Existing { path, result: existing } = &labels
            && Some(*existing) == previous
            && existing.classifier_hash == result.classifier_hash
            && existing.mask == result.mask
            && existing.mask_source_voxel_um == result.mask_source_voxel_um
            && self.can_reuse_labels(existing, path)?
        {
            result.labels_file.clone_from(&existing.labels_file);
            return Ok(());
        }
        if matches!(labels, ResultLabels::Absent) {
            return match fs::symlink_metadata(&target) {
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
                Ok(_) => Err(Error::invalid("a result without labels cannot publish a staged label file")),
                Err(e) => Err(Error::io(&target, e)),
            };
        }
        if let Some(path) = labels.source_path().filter(|path| *path != target.as_path()) {
            copy_labels(path, &target)?;
        }
        sync_output(&target)
    }

    fn can_reuse_labels(&self, result: &ResultRef, labels: &Path) -> Result<bool> {
        let parts = plain_parts(&result.labels_file);
        let Some(["results", scan, folder, LABELS_FILE]) = parts.as_deref() else { return Ok(false) };
        if *scan != result.dataset_id || !is_published_folder(folder) || self.resolve_file(&result.labels_file)? != labels {
            return Ok(false);
        }
        let owner_folder = self.folder.join("results").join(scan).join(folder);
        require_directory(&owner_folder, &fs::symlink_metadata(&owner_folder).map_err(|e| Error::io(&owner_folder, e))?)?;
        require_output(labels)?;
        let provenance = owner_folder.join(PROVENANCE_FILE);
        require_output(&provenance)?;
        let text = fs::read_to_string(&provenance).map_err(|e| Error::io(&provenance, e))?;
        let Ok(owner) = serde_json::from_str::<serde_json::Value>(&text) else { return Ok(false) };
        if let Some(id) = owner.get("result_id") {
            let objects = owner["objects_file"].as_str().map(Path::new);
            if id.as_str() != Some(*folder)
                || objects.and_then(|path| published_file_folder(path, scan, OBJECTS_FILE)) != Some(*folder)
            {
                return Err(Error::invalid("label owner identity does not match its saved result folder"));
            }
        }
        Ok(owner["labels_file"].as_str() == result.labels_file.to_str()
            && owner["dataset_id"].as_str() == Some(&result.dataset_id)
            && owner["dataset_fingerprint"].as_str() == Some(&self.result_dataset(scan)?.fingerprint)
            && owner["classifier_hash"].as_str() == Some(&result.classifier_hash)
            && owner["mask"].as_str().unwrap_or_default() == result.mask)
    }

    fn write_provenance(&self, result: &ResultRef, rules: Option<&str>, result_id: Option<&str>, folder: &Path) -> Result<(String, u64)> {
        let dataset = self.result_dataset(&result.dataset_id)?;
        if !result.calibration_matches(dataset.voxel_um) {
            return Err(Error::invalid("The scan voxel size changed while making the physical mask result. Make the count again."));
        }
        let provenance = Provenance {
            result_id,
            dataset_id: &result.dataset_id,
            dataset_path: &dataset.path,
            dataset_fingerprint: &dataset.fingerprint,
            dims: dataset.dims,
            voxel_um: dataset.voxel_um,
            classifier_name: &result.classifier_name,
            classifier_version: result.classifier_version,
            classifier_hash: &result.classifier_hash,
            rules_hash: &result.rules_hash,
            rules,
            mask: Some(result.mask.as_str()).filter(|m| !m.is_empty()),
            mask_words: ThresholdRule::from_text(&result.mask).map(|r| r.words()),
            mask_source_voxel_um: result.mask_source_voxel_um,
            labels_file: &result.labels_file,
            objects_file: &result.objects_file,
            app_version: &result.app_version,
            created: &result.created,
        };
        let text = serde_json::to_string_pretty(&provenance).map_err(|e| Error::other(e.to_string()))?;
        fs::create_dir_all(folder).map_err(|e| Error::io(folder, e))?;
        atomic_write(&folder.join(PROVENANCE_FILE), text.as_bytes())?;
        Ok((hash_text(&text), text.len() as u64))
    }

    /// Set the review state of the newest result of a dataset.
    pub fn set_review(&mut self, dataset_id: &str, review: ReviewStatus) -> Result<()> {
        self.writable()?;
        let result = self
            .project
            .results
            .iter_mut()
            .rev()
            .find(|r| r.dataset_id == dataset_id)
            .ok_or_else(|| Error::NotFound(format!("dataset {dataset_id:?} has no result")))?;
        result.review = review;
        Ok(())
    }

    /// The result of a dataset that was committed last (the order in the file counts, not
    /// the clock of the computer that made it).
    pub fn newest_result(&self, dataset_id: &str) -> Option<&ResultRef> {
        self.project.results.iter().rev().find(|r| r.dataset_id == dataset_id)
    }

    /// Compare the newest result of a dataset that was made with `classifier_name` with the
    /// latest version of that classifier and with the given rules. The first reason that
    /// applies is reported: older version, changed classifier file, changed rules, changed mask.
    /// A physical mask also depends on its recorded calibration.
    /// `rules_text` can hold the mask in force ([`with_mask`]). It says nothing about picked
    /// objects, and without a mask in force the objects of a mask stay current.
    pub fn result_status(&self, dataset_id: &str, classifier_name: &str, rules_text: &str) -> ResultStatus {
        let Some(result) = self
            .project
            .results
            .iter()
            .rev()
            .find(|r| r.dataset_id == dataset_id && r.classifier_name == classifier_name)
        else {
            return ResultStatus::None;
        };
        let (rules_text, mask) = split_mask(rules_text);
        let calibration_changed = || self.dataset(dataset_id).is_some_and(|dataset| !result.calibration_matches(dataset.voxel_um));
        if is_mask_result(result) {
            return if hash_text(&mask_rules(rules_text)) != result.rules_hash {
                ResultStatus::Stale(StaleReason::RulesChanged)
            } else if (!mask.is_empty() && mask != result.mask) || calibration_changed() {
                ResultStatus::Stale(StaleReason::MaskChanged)
            } else {
                ResultStatus::Current
            };
        }
        // Picked objects depend on no classifier: only the rules can make them old.
        if is_pick_result(result) {
            return if hash_text(rules_text) == result.rules_hash {
                ResultStatus::Current
            } else {
                ResultStatus::Stale(StaleReason::RulesChanged)
            };
        }
        let used = result.classifier_version;
        if let Some(latest) = self.latest_classifier(classifier_name)
            && latest.version > used
        {
            return ResultStatus::Stale(StaleReason::OlderClassifier { used, latest: latest.version });
        }
        // Both the file on disk and the project entry must still be the ones of the result.
        let same_file = self.classifier_ref(classifier_name, used).is_some_and(|c| {
            c.hash == result.classifier_hash
                && classifier_path(&self.folder, &c.file)
                    .ok()
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .is_some_and(|text| hash_text(&text) == result.classifier_hash)
        });
        if !same_file {
            return ResultStatus::Stale(StaleReason::ClassifierFileChanged);
        }
        if hash_text(rules_text) != result.rules_hash {
            return ResultStatus::Stale(StaleReason::RulesChanged);
        }
        if mask != result.mask || calibration_changed() {
            return ResultStatus::Stale(StaleReason::MaskChanged);
        }
        ResultStatus::Current
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{classifier, project_with};

    /// The file of a two-pass classifier stops an older program with a sentence for the user. (Tried
    /// with the code of RVox 0.3.0 too.)
    #[test]
    fn a_classifier_with_a_second_pass_is_stored_whole() {
        let (_d, mut s) = project_with(&[]);
        let mut c = classifier("two");
        let forest = c.forest.clone();
        let context = rvox_core::SecondPass::new_context(c.features.neighbourhood);
        c.neighbours.mode = rvox_core::NeighbourUse::Both;
        assert!(s.add_classifier(&c).is_err(), "the second pass is not trained");
        c.second = Some(rvox_core::SecondPass { first_trees: 1, context, forest, held_out_accuracy: Some(0.9), seconds: 1.0, datasets: Vec::new() });
        let v1 = s.add_classifier(&c).unwrap();
        assert_eq!(s.load_classifier("two", 1).unwrap(), PixelClassifier { version: 1, ..c.clone() });
        let text = std::fs::read_to_string(s.folder().join(&v1.file)).unwrap();
        // What an older program does with the file, up to the field that it knows first.
        #[derive(Debug, serde::Deserialize)]
        #[allow(dead_code)]
        struct Old {
            name: String,
            forest: rvox_core::Forest,
        }
        let error = serde_json::from_str::<Old>(&text).unwrap_err().to_string();
        assert!(error.contains("It needs RVox 0.4.0 or newer"), "{error}");
        // Not used by the setting: stored as a classifier of one pass.
        c.neighbours = Default::default();
        s.add_classifier(&c).unwrap();
        assert!(s.load_classifier("two", 2).unwrap().second.is_none());
        let broken = |s: &mut rvox_core::SecondPass| s.seconds = f32::NAN;
        c.neighbours.mode = rvox_core::NeighbourUse::SecondPass;
        c.second.as_mut().map(broken).unwrap();
        assert!(s.add_classifier(&c).is_err());
    }

    #[test]
    fn classifier_versions_count_up_per_name() {
        let (_d, mut s) = project_with(&[]);
        assert!(s.latest_classifier("A b").is_none());
        let mut c = classifier("A b");
        c.version = 40; // ignored
        let v1 = s.add_classifier(&c).unwrap();
        let v2 = s.add_classifier(&c).unwrap();
        let other = s.add_classifier(&classifier("a_b")).unwrap();
        assert_eq!((v1.version, v2.version, other.version), (1, 2, 1));
        assert_eq!(v1.file.to_str(), Some("classifiers/a_b-v1.json"));
        assert_eq!(other.file.to_str(), Some("classifiers/a_b-v1_2.json"));
        assert_eq!(s.latest_classifier("A b").unwrap(), &v2);
        let loaded = s.load_classifier("A b", 2).unwrap();
        assert_eq!(loaded, PixelClassifier { version: 2, ..c });
        assert!(s.load_classifier("A b", 3).is_err());
        assert!(s.load_classifier("nope", 1).is_err());
        s.save().unwrap();
        assert_eq!(ProjectStore::open(s.folder()).unwrap().load_classifier("A b", 1).unwrap().version, 1);
    }

    #[test]
    fn bad_classifiers_and_edited_files_are_refused() {
        let (_d, mut s) = project_with(&[]);
        assert!(s.add_classifier(&classifier("  ")).is_err());
        let mut nan = classifier("c");
        nan.forest.nodes[0].threshold = f32::NAN;
        assert!(s.add_classifier(&nan).is_err());
        nan = classifier("c");
        nan.trained_voxel_um = f64::INFINITY;
        assert!(s.add_classifier(&nan).is_err());
        nan = classifier("c");
        nan.training.oob_accuracy = Some(f32::NAN);
        assert!(s.add_classifier(&nan).is_err());
        nan = classifier("c");
        nan.forest.leaf_probs[0] = f32::NEG_INFINITY;
        assert!(s.add_classifier(&nan).is_err());
        assert!(s.project().classifiers.is_empty());
        let c = s.add_classifier(&classifier("c")).unwrap();
        let file = s.resolve_file(&c.file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, text.replace("2.5", "3.5")).unwrap();
        let e = s.load_classifier("c", 1).unwrap_err();
        assert!(e.to_string().contains("changed"), "{e}");
        std::fs::remove_file(&file).unwrap();
        assert!(matches!(s.load_classifier("c", 1), Err(Error::Io { .. })));
    }

    #[test]
    fn results_know_their_mask() {
        let (_d, mut s) = project_with(&["a"]);
        let c = s.add_classifier(&classifier("c")).unwrap();
        let mask = rvox_core::ThresholdRule::manual(rvox_core::Keep::Above, 97, 0).text();
        let rules = "particle_class=1\nmin_diameter_um=3\n";
        let masked = with_mask(rules, &mask);
        assert_eq!((split_mask(&masked), split_mask(rules)), ((rules, mask.as_str()), (rules, "")));
        let stale = |why| ResultStatus::Stale(why);

        // A classifier count inside the mask: the hash of the rules is that without a mask.
        let r = s.begin_result("a", &c, &masked).unwrap();
        assert_eq!(r.mask_source_voxel_um, None);
        assert_eq!((r.rules_hash.as_str(), r.mask.as_str()), (hash_text(rules).as_str(), mask.as_str()));
        s.commit_result(r.clone()).unwrap();
        assert_eq!(s.result_status("a", "c", &masked), ResultStatus::Current);
        assert_eq!(s.result_status("a", "c", rules), stale(StaleReason::MaskChanged));
        let file = s.resolve_file(&r.objects_file).unwrap().with_file_name("provenance.json");
        let p: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!((p["rules"].as_str(), p["mask"].as_str(), p["mask_words"].as_str()), (Some(rules), Some(mask.as_str()), Some("Manual, from 97")));

        // The objects of the mask itself: the classes of the settings do not matter.
        let r = s.begin_mask_result("a", &masked).unwrap();
        assert_eq!((r.classifier_name.as_str(), r.classifier_version), (MASK_NAME, 0));
        s.commit_result(r).unwrap();
        let other_class = "particle_class=2\nspecimen_class=1\nmin_diameter_um=3\n";
        assert_eq!(s.result_status("a", MASK_NAME, other_class), ResultStatus::Current, "no mask in force");
        assert_eq!(s.result_status("a", MASK_NAME, &with_mask(other_class, &mask)), ResultStatus::Current);
        assert_eq!(s.result_status("a", MASK_NAME, &with_mask(rules, "x")), stale(StaleReason::MaskChanged));
        assert_eq!(s.result_status("a", MASK_NAME, "min_diameter_um=4\n"), stale(StaleReason::RulesChanged));
        assert!(s.add_classifier(&classifier(MASK_NAME)).is_err());

        // Picks do not depend on a mask, and a result without a mask writes no field.
        let r = s.begin_pick_result("a", rules).unwrap();
        s.commit_result(r).unwrap();
        assert_eq!(s.result_status("a", PICKS_NAME, &masked), ResultStatus::Current);
        s.save().unwrap();
        let text = std::fs::read_to_string(s.folder().join("project.json")).unwrap();
        assert_eq!(text.matches("\"mask\"").count(), 2, "{text}");
        assert!(!text.contains("mask_source_voxel_um"));
        assert_eq!(ProjectStore::open(s.folder()).unwrap().project(), s.project());
        s.project_mut().datasets[0].voxel_um = [3.0; 3];
        assert_eq!(s.result_status("a", "c", &masked), ResultStatus::Current);
    }

    #[test]
    fn physical_mask_results_track_source_calibration() {
        let (_d, mut s) = project_with(&["a"]);
        let classifier = s.add_classifier(&classifier("c")).unwrap();
        let mut rule = ThresholdRule::manual(rvox_core::Keep::Above, 97, 0);
        rule.set_physical(rvox_core::PhysicalMinimum::DiameterUm(20.0));
        let classifier_rules = with_mask("rules", &rule.text());
        rule.set_extent(rvox_core::ExtentMinimum { um: 12.0, all_axes: true });
        let mask_rules = with_mask("rules", &rule.text());

        let by_classifier = s.begin_result("a", &classifier, &classifier_rules).unwrap();
        let by_mask = s.begin_mask_result("a", &mask_rules).unwrap();
        for result in [&by_classifier, &by_mask] {
            assert_eq!(result.mask_source_voxel_um, Some([2.5; 3]));
            s.commit_result(result.clone()).unwrap();
            let file = s.resolve_file(&result.objects_file).unwrap().with_file_name("provenance.json");
            let p: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
            assert_eq!(p["mask"], result.mask.as_str());
            assert_eq!(p["mask_source_voxel_um"], serde_json::json!([2.5, 2.5, 2.5]));
        }
        assert_eq!(s.result_status("a", "c", &classifier_rules), ResultStatus::Current);
        assert_eq!(s.result_status("a", MASK_NAME, &mask_rules), ResultStatus::Current);

        let pending = s.begin_mask_result("a", &with_mask("new rules", &rule.text())).unwrap();
        s.project_mut().datasets[0].voxel_um = [2.5, 3.0, 2.5];
        assert!(s.commit_result(pending).is_err());
        assert_eq!(s.newest_result("a"), Some(&by_mask));
        s.save().unwrap();
        let s = ProjectStore::open(s.folder()).unwrap();
        assert_eq!(s.newest_result("a"), Some(&by_mask));
        assert_eq!(s.result_status("a", "c", &classifier_rules), ResultStatus::Stale(StaleReason::MaskChanged));
        assert_eq!(s.result_status("a", MASK_NAME, "rules"), ResultStatus::Stale(StaleReason::MaskChanged));
    }

    #[test]
    fn numbers_with_many_digits_are_stored() {
        let (_d, mut s) = project_with(&[]);
        let mut c = classifier("c");
        c.trained_voxel_um = 7.0 / 3.0 * 1.000_000_1;
        c.forest.nodes[0].threshold = f32::MIN_POSITIVE;
        c.forest.leaf_probs[0] = 1.0 / 3.0;
        s.add_classifier(&c).unwrap();
        let back = s.load_classifier("c", 1).unwrap();
        assert!((back.trained_voxel_um - c.trained_voxel_um).abs() < 1e-12);
        assert_eq!(back.forest, c.forest);
    }

    #[test]
    fn labels_paths() {
        let (_d, s) = project_with(&["a"]);
        assert_eq!(s.labels_path("a"), s.folder().join("labels").join("a.rvlbl"));
        assert_eq!(s.labels_path("../../x"), s.folder().join("labels").join("x.rvlbl"));
        assert!(!s.has_labels("a"));
        std::fs::write(s.labels_path("a"), "x").unwrap();
        assert!(s.has_labels("a") && !s.has_labels("../labels/a"));
    }

    fn stage_snapshot(store: &ProjectStore) -> PendingResult {
        let pending = store.stage_result("a").unwrap();
        let folder = pending.staging_folder().unwrap();
        fs::write(folder.join(OBJECTS_FILE), b"objects").unwrap();
        fs::write(folder.join(RESULT_SUMMARY_FILE), b"{}").unwrap();
        pending
    }

    fn snapshot_provenance(store: &ProjectStore, result: &ResultRef) -> Value {
        let file = store.resolve_file(&result.objects_file).unwrap().with_file_name(PROVENANCE_FILE);
        serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
    }

    #[test]
    fn saved_snapshot_identity_survives_retry_and_reopen() {
        let (_d, mut store) = project_with(&["a"]);
        store.project_mut().datasets[0].voxel_um = [1.234_567_890_123_456_7, 2.5, 3.0];
        let mut mask = ThresholdRule::manual(rvox_core::Keep::Above, 97, 0);
        mask.set_physical(rvox_core::PhysicalMinimum::DiameterUm(20.0));
        let rules = with_mask("rules", &mask.text());
        let mut pending = stage_snapshot(&store);
        fs::write(pending.labels_path(), b"labels").unwrap();
        let publish = |store: &mut ProjectStore, pending: &mut PendingResult, labels| {
            store.publish_result(pending, ResultSource::Mask, &rules, ReviewStatus::NotStarted, labels).unwrap()
        };
        let first = publish(&mut store, &mut pending, ResultLabels::Staged);
        let first_provenance = snapshot_provenance(&store, &first);
        let first_id = ProjectStore::result_identity(&first, &first_provenance).unwrap().unwrap();
        assert_eq!(first_id, pending.final_name);
        assert_eq!(first, publish(&mut store, &mut pending, ResultLabels::Staged));
        assert_eq!(snapshot_provenance(&store, &first), first_provenance);

        let path = store.resolve_file(&first.labels_file).unwrap();
        let mut next = stage_snapshot(&store);
        let second = publish(&mut store, &mut next, ResultLabels::Existing { path: &path, result: &first });
        assert_eq!(second.labels_file, first.labels_file);
        let reopened = ProjectStore::open(store.folder()).unwrap();
        let result = reopened.newest_result("a").unwrap();
        assert_eq!(result, &second);
        let second_provenance = snapshot_provenance(&reopened, result);
        let second_id = ProjectStore::result_identity(result, &second_provenance).unwrap().unwrap();
        assert_eq!(second_id, next.final_name);
        assert_ne!(first_id, second_id);

        // Reuse can follow an earlier result's labels even when the owner predates the marker.
        let owner = path.with_file_name(PROVENANCE_FILE);
        let mut legacy_owner = first_provenance.clone();
        legacy_owner.as_object_mut().unwrap().remove("result_id");
        fs::write(&owner, serde_json::to_vec(&legacy_owner).unwrap()).unwrap();
        let mut third = stage_snapshot(&store);
        let third = publish(&mut store, &mut third, ResultLabels::Existing { path: &path, result: &second });
        assert_eq!(third.labels_file, first.labels_file);

        let mut bad_owner = first_provenance.clone();
        bad_owner["result_id"] = Value::Null;
        fs::write(&owner, serde_json::to_vec(&bad_owner).unwrap()).unwrap();
        let mut rejected = stage_snapshot(&store);
        let labels = ResultLabels::Existing { path: &path, result: &third };
        assert!(store.publish_result(&mut rejected, ResultSource::Mask, &rules, ReviewStatus::NotStarted, labels).is_err());
        assert_eq!(store.newest_result("a"), Some(&third));
    }

    #[test]
    fn saved_identity_requires_matching_paths_and_provenance() {
        let (_d, mut store) = project_with(&["a", "b"]);
        let mut pending = stage_snapshot(&store);
        let result = store.publish_result(&mut pending, ResultSource::Picks, "r", ReviewStatus::NotStarted, ResultLabels::Absent).unwrap();
        let provenance = snapshot_provenance(&store, &result);
        assert_eq!(ProjectStore::result_identity(&result, &provenance).unwrap(), Some(pending.final_name.as_str()));
        let mut legacy = provenance.clone();
        legacy.as_object_mut().unwrap().remove("result_id");
        assert_eq!(ProjectStore::result_identity(&result, &legacy).unwrap(), None);

        for (field, value) in [
            ("result_id", Value::Null),
            ("result_id", serde_json::json!(13)),
            ("result_id", serde_json::json!("saved-1-2-3-4")),
            ("dataset_id", serde_json::json!("b")),
            ("objects_file", serde_json::json!(format!("results/b/{}/objects.csv", pending.final_name))),
            ("labels_file", serde_json::json!("results/a/saved-1-2-3-4/labels.rvseg")),
            ("classifier_name", serde_json::json!(MASK_NAME)),
            ("classifier_version", serde_json::json!("0")),
            ("classifier_hash", Value::Null),
            ("created", serde_json::json!("2001-01-01T00:00:00Z")),
            ("rules_hash", serde_json::json!("unexpected hash")),
            ("rules", serde_json::json!("unexpected rules")),
            ("mask", Value::Null),
            ("mask_source_voxel_um", Value::Null),
        ] {
            let mut changed = provenance.clone();
            changed[field] = value;
            assert!(ProjectStore::result_identity(&result, &changed).is_err(), "accepted changed {field}");
        }
        let mut swapped = result.clone();
        swapped.labels_file = PathBuf::from(format!("results/b/{}/labels.rvseg", pending.final_name));
        let mut changed = provenance.clone();
        changed["labels_file"] = serde_json::json!(swapped.labels_file);
        assert!(ProjectStore::result_identity(&swapped, &changed).is_err());

        let legacy = store.begin_pick_result("b", "r").unwrap();
        store.commit_result(legacy.clone()).unwrap();
        let legacy_provenance = snapshot_provenance(&store, &legacy);
        assert!(legacy_provenance.get("result_id").is_none());
        assert_eq!(ProjectStore::result_identity(&legacy, &legacy_provenance).unwrap(), None);
    }

    #[test]
    fn retry_cannot_publish_changed_or_missing_outputs() {
        let (_d, mut store) = project_with(&["a"]);
        let publish = |store: &mut ProjectStore, pending: &mut PendingResult, rules| {
            store.publish_result(pending, ResultSource::Picks, rules, ReviewStatus::Reviewed, ResultLabels::Absent)
        };
        let mut prior = stage_snapshot(&store);
        let prior = publish(&mut store, &mut prior, "prior").unwrap();
        let manifest_path = store.folder().join("project.json");
        let manifest = fs::read(&manifest_path).unwrap();
        let mut pending = stage_snapshot(&store);
        store.project_mut().name.clear();
        assert!(publish(&mut store, &mut pending, "new").is_err());
        assert!(pending.staging_folder().is_none());
        store.project_mut().name = "demo".into();

        let file = pending.objects_path().with_file_name(PROVENANCE_FILE);
        let original = fs::read(&file).unwrap();
        let mut extended = original.clone();
        extended.push(b' ');
        fs::write(&file, extended).unwrap();
        assert!(publish(&mut store, &mut pending, "new").is_err());
        let mut changed: Value = serde_json::from_slice(&original).unwrap();
        changed.as_object_mut().unwrap().remove("result_id");
        fs::write(&file, serde_json::to_vec(&changed).unwrap()).unwrap();
        assert!(publish(&mut store, &mut pending, "new").is_err());
        fs::remove_file(&file).unwrap();
        assert!(publish(&mut store, &mut pending, "new").is_err());
        fs::write(&file, original).unwrap();

        let summary = pending.objects_path().with_file_name(RESULT_SUMMARY_FILE);
        fs::remove_file(&summary).unwrap();
        assert!(publish(&mut store, &mut pending, "new").is_err());
        assert_eq!(store.newest_result("a"), Some(&prior));
        assert_eq!(fs::read(&manifest_path).unwrap(), manifest);

        fs::write(&summary, b"{}").unwrap();
        let current = publish(&mut store, &mut pending, "new").unwrap();
        let provenance = snapshot_provenance(&store, &current);
        assert_eq!(ProjectStore::result_identity(&current, &provenance).unwrap(), Some(pending.final_name.as_str()));
        assert_eq!(publish(&mut store, &mut pending, "new").unwrap(), current);
    }

    #[test]
    fn result_life_cycle() {
        let (_d, mut s) = project_with(&["a", "b"]);
        let v1 = s.add_classifier(&classifier("c")).unwrap();
        assert_eq!(s.result_status("a", "c", "rules 1"), ResultStatus::None);
        assert!(s.newest_result("a").is_none());
        assert!(s.set_review("a", ReviewStatus::Reviewed).is_err());

        let r = s.begin_result("a", &v1, "rules 1").unwrap();
        assert_eq!(r.labels_file.to_str(), Some("results/a/c-v1/labels.rvseg"));
        assert_eq!(r.objects_file.to_str(), Some("results/a/c-v1/objects.csv"));
        assert_eq!(r.rules_hash, hash_text("rules 1"));
        assert_eq!(r.classifier_hash, v1.hash);
        assert!(!r.app_version.is_empty() && r.created.ends_with('Z'));
        assert!(s.resolve_file(&r.labels_file).unwrap().parent().unwrap().is_dir());
        // nothing recorded before the commit
        assert!(s.newest_result("a").is_none());
        s.commit_result(r.clone()).unwrap();
        assert_eq!(s.newest_result("a"), Some(&r));
        assert!(s.newest_result("b").is_none());
        let provenance = s.folder().join("results/a/c-v1/provenance.json");
        let p: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(provenance).unwrap()).unwrap();
        assert_eq!(p["dataset_id"], "a");
        assert_eq!(p["rules"], "rules 1");
        assert_eq!(p["classifier_hash"], v1.hash.as_str());
        assert_eq!(p["dataset_fingerprint"], s.dataset("a").unwrap().fingerprint.as_str());

        assert_eq!(s.result_status("a", "c", "rules 1"), ResultStatus::Current);
        assert_eq!(s.result_status("a", "other", "rules 1"), ResultStatus::None);
        assert_eq!(s.result_status("a", "c", "rules 2"), ResultStatus::Stale(StaleReason::RulesChanged));

        // the classifier file is edited
        let file = s.resolve_file(&v1.file).unwrap();
        let good = std::fs::read(&file).unwrap();
        std::fs::write(&file, "{}").unwrap();
        assert_eq!(s.result_status("a", "c", "rules 1"), ResultStatus::Stale(StaleReason::ClassifierFileChanged));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(s.result_status("a", "c", "rules 1"), ResultStatus::Stale(StaleReason::ClassifierFileChanged));
        std::fs::write(&file, good).unwrap();

        let v2 = s.add_classifier(&classifier("c")).unwrap();
        assert_eq!(
            s.result_status("a", "c", "rules 1"),
            ResultStatus::Stale(StaleReason::OlderClassifier { used: 1, latest: 2 })
        );
        let r2 = s.begin_result("a", &v2, "rules 1").unwrap();
        s.commit_result(r2.clone()).unwrap();
        assert_eq!(s.project().results.len(), 2);
        assert_eq!(s.newest_result("a"), Some(&r2));
        assert_eq!(s.result_status("a", "c", "rules 1"), ResultStatus::Current);

        // review goes to the newest result; a rerun of the same version replaces it
        s.set_review("a", ReviewStatus::InReview).unwrap();
        assert_eq!(s.newest_result("a").unwrap().review, ReviewStatus::InReview);
        assert_eq!(s.project().results[0].review, ReviewStatus::NotStarted);
        let again = s.begin_result("a", &v2, "rules 2").unwrap();
        assert!(s.warnings().iter().any(|w| w.contains("will be replaced")));
        s.commit_result(again).unwrap();
        assert_eq!(s.project().results.len(), 2);
        assert_eq!(s.newest_result("a").unwrap().review, ReviewStatus::NotStarted);
        assert_eq!(s.result_status("a", "c", "rules 2"), ResultStatus::Current);

        s.save().unwrap();
        let t = ProjectStore::open(s.folder()).unwrap();
        assert_eq!(t.project().results, s.project().results);
        s.remove_dataset("a").unwrap();
        assert!(s.project().results.is_empty());
        assert!(s.warnings().iter().any(|w| w.contains("result files were kept")));
        assert!(s.folder().join("results/a/c-v1/provenance.json").is_file());
    }

    #[test]
    fn pick_result_life_cycle() {
        let (_d, mut s) = project_with(&["a", "b"]);
        assert!(s.begin_pick_result("x", "r").is_err());
        assert!(s.begin_pick_result("../a", "r").is_err());
        assert!(s.add_classifier(&classifier(PICKS_NAME)).is_err());
        assert_eq!(s.result_status("a", PICKS_NAME, "r"), ResultStatus::None);

        let r = s.begin_pick_result("a", "r").unwrap();
        assert_eq!((r.classifier_name.as_str(), r.classifier_version, r.classifier_hash.as_str()), ("picks", 0, ""));
        assert_eq!(r.labels_file.to_str(), Some("results/a/picks/labels.rvseg"));
        assert_eq!(r.objects_file.to_str(), Some("results/a/picks/objects.csv"));
        assert!(s.resolve_file(&r.objects_file).unwrap().parent().unwrap().is_dir());
        assert!(s.newest_result("a").is_none());
        s.commit_result(r.clone()).unwrap();
        assert_eq!(s.newest_result("a"), Some(&r));
        assert_eq!(s.result_status("a", PICKS_NAME, "r"), ResultStatus::Current);
        assert_eq!(s.result_status("a", PICKS_NAME, "other"), ResultStatus::Stale(StaleReason::RulesChanged));
        assert_eq!(s.result_status("b", PICKS_NAME, "r"), ResultStatus::None);
        let provenance = s.folder().join("results/a/picks/provenance.json");
        let p: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(provenance).unwrap()).unwrap();
        assert_eq!((p["classifier_name"].as_str(), p["rules"].as_str()), (Some("picks"), Some("r")));

        // a classifier result lives next to it; a new pick result replaces the old one only
        let v1 = s.add_classifier(&classifier("c")).unwrap();
        let by_classifier = s.begin_result("a", &v1, "r").unwrap();
        s.commit_result(by_classifier.clone()).unwrap();
        s.commit_result(r.clone()).unwrap();
        s.set_review("a", ReviewStatus::Reviewed).unwrap();
        let again = s.begin_pick_result("a", "r2").unwrap();
        assert!(s.warnings().iter().any(|w| w.contains("will be replaced")));
        s.commit_result(again.clone()).unwrap();
        assert_eq!(s.project().results, [by_classifier, again]);
        assert_eq!(s.result_status("a", PICKS_NAME, "r2"), ResultStatus::Current);
        assert_eq!(s.result_status("a", "c", "r"), ResultStatus::Current);
        assert!(s.validate().is_empty());
        s.save().unwrap();
        let t = ProjectStore::open(s.folder()).unwrap();
        assert!(t.warnings().is_empty());
        assert_eq!(t.project().results, s.project().results);
        assert_eq!(t.result_status("a", PICKS_NAME, "r2"), ResultStatus::Current);
    }

    #[test]
    fn results_need_a_known_dataset_and_classifier() {
        let (_d, mut s) = project_with(&["a"]);
        let v1 = s.add_classifier(&classifier("c")).unwrap();
        assert!(s.begin_result("b", &v1, "").is_err());
        let mut unknown = v1.clone();
        unknown.version = 9;
        assert!(s.begin_result("a", &unknown, "").is_err());
        let mut r = s.begin_result("a", &v1, "").unwrap();
        r.labels_file = PathBuf::from("results/a/../../x");
        assert!(s.commit_result(r.clone()).is_err());
        r = s.begin_result("a", &v1, "").unwrap();
        r.dataset_id = "b".into();
        assert!(s.commit_result(r).is_err());
        assert!(s.project().results.is_empty());
    }
}
