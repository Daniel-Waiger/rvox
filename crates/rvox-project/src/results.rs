//! Classifier versions, label files and results.

use crate::files::{atomic_write, classifier_path, hash_text, is_safe_id, plain_parts, result_path, safe_id};
use crate::store::ProjectStore;
use crate::time::now_rfc3339;
use rvox_core::{ClassifierRef, Error, PixelClassifier, Result, ResultRef, ReviewStatus, ThresholdRule};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The name under which [`ProjectStore::begin_pick_result`] stores objects that the user
/// picked: a "classifier name" with version 0 that no classifier may use.
pub const PICKS_NAME: &str = "picks";

/// The name under which [`ProjectStore::begin_mask_result`] stores the objects of a mask, like
/// [`PICKS_NAME`].
pub const MASK_NAME: &str = "from the mask";
/// Folder of such a result. A classifier run folder always ends in "-v<version>".
const MASK_FOLDER: &str = "mask";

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

    /// Prepare a result: make its folder and describe it. The paths in the returned value
    /// are relative to the project folder (see [`resolve_file`](Self::resolve_file)).
    /// Write the two files, then call [`commit_result`](Self::commit_result).
    ///
    /// A result of the same dataset and classifier version uses the same folder, so
    /// writing the files replaces the old ones; a warning is added when that result was
    /// under review. `rules_text` can hold the mask in force, see [`with_mask`].
    pub fn begin_result(&mut self, dataset_id: &str, classifier: &ClassifierRef, rules_text: &str) -> Result<ResultRef> {
        if self.dataset(dataset_id).is_none() || !is_safe_id(dataset_id) {
            return Err(Error::NotFound(format!("no dataset {dataset_id:?} in the project")));
        }
        let entry = self
            .classifier_ref(&classifier.name, classifier.version)
            .filter(|c| c.hash == classifier.hash)
            .ok_or_else(|| {
                Error::NotFound(format!("classifier {:?} version {} is not in the project", classifier.name, classifier.version))
            })?;
        classifier_path(&self.folder, &entry.file)?;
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
        if self.dataset(dataset_id).is_none() || !is_safe_id(dataset_id) {
            return Err(Error::NotFound(format!("no dataset {dataset_id:?} in the project")));
        }
        // A classifier run folder always ends in "-v<version>", so "picks" is free.
        self.new_result(dataset_id, PICKS_NAME, (PICKS_NAME.to_string(), 0, String::new()), rules_text)
    }

    /// Prepare a result of the objects of a mask, counted without a classifier. Like
    /// [`begin_pick_result`](Self::begin_pick_result), with the name [`MASK_NAME`]. The rules of
    /// `rules_text` that speak of classes are left out, and its mask says which mask it was.
    pub fn begin_mask_result(&mut self, dataset_id: &str, rules_text: &str) -> Result<ResultRef> {
        if self.dataset(dataset_id).is_none() || !is_safe_id(dataset_id) {
            return Err(Error::NotFound(format!("no dataset {dataset_id:?} in the project")));
        }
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
        (name, version, hash): (String, u32, String),
        rules_text: &str,
    ) -> Result<ResultRef> {
        self.writable()?;
        let (rules_text, mask) = split_mask(rules_text);
        let mask_source_voxel_um = if name != PICKS_NAME && ThresholdRule::from_text(mask).is_some_and(|rule| rule.needs_calibration()) {
            self.dataset(dataset_id).map(|dataset| dataset.voxel_um)
        } else {
            None
        };
        let relative = format!("results/{dataset_id}/{run}");
        let labels_file = PathBuf::from(format!("{relative}/labels.rvseg"));
        let objects_file = PathBuf::from(format!("{relative}/objects.csv"));
        let labels_full = result_path(&self.folder, &labels_file, dataset_id)?;
        if let Some(folder) = labels_full.parent() {
            std::fs::create_dir_all(folder).map_err(|e| Error::io(folder, e))?;
        }
        let reviewed = self.project.results.iter().any(|r| {
            r.dataset_id == dataset_id
                && r.classifier_name == name
                && r.classifier_version == version
                && r.review != ReviewStatus::NotStarted
        });
        if reviewed {
            self.warn(format!("dataset {dataset_id:?}: the reviewed result of {name:?} version {version} will be replaced"));
        }
        self.rules.insert((dataset_id.to_string(), name.clone(), version), rules_text.to_string());
        Ok(ResultRef {
            dataset_id: dataset_id.to_string(),
            classifier_name: name,
            classifier_version: version,
            classifier_hash: hash,
            rules_hash: hash_text(rules_text),
            mask: mask.to_string(),
            mask_source_voxel_um,
            labels_file,
            objects_file,
            review: ReviewStatus::NotStarted,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            created: now_rfc3339(),
        })
    }

    /// Record a finished result (it replaces an older one of the same dataset and
    /// classifier version, and is now the newest one) and write `provenance.json` next to
    /// it. Call [`save`](Self::save) afterwards.
    pub fn commit_result(&mut self, result: ResultRef) -> Result<()> {
        self.writable()?;
        let dataset = self
            .dataset(&result.dataset_id)
            .ok_or_else(|| Error::NotFound(format!("no dataset {:?} in the project", result.dataset_id)))?;
        if !result.calibration_matches(dataset.voxel_um) {
            return Err(Error::invalid("The scan voxel size changed while making the physical mask result. Make the count again."));
        }
        let labels = result_path(&self.folder, &result.labels_file, &result.dataset_id)?;
        result_path(&self.folder, &result.objects_file, &result.dataset_id)?;
        let key = (result.dataset_id.clone(), result.classifier_name.clone(), result.classifier_version);
        let provenance = Provenance {
            dataset_id: &result.dataset_id,
            dataset_path: &dataset.path,
            dataset_fingerprint: &dataset.fingerprint,
            dims: dataset.dims,
            voxel_um: dataset.voxel_um,
            classifier_name: &result.classifier_name,
            classifier_version: result.classifier_version,
            classifier_hash: &result.classifier_hash,
            rules_hash: &result.rules_hash,
            rules: self.rules.get(&key).filter(|t| hash_text(t) == result.rules_hash).map(String::as_str),
            mask: Some(result.mask.as_str()).filter(|m| !m.is_empty()),
            mask_words: ThresholdRule::from_text(&result.mask).map(|r| r.words()),
            mask_source_voxel_um: result.mask_source_voxel_um,
            labels_file: &result.labels_file,
            objects_file: &result.objects_file,
            app_version: &result.app_version,
            created: &result.created,
        };
        let text = serde_json::to_string_pretty(&provenance).map_err(|e| Error::other(e.to_string()))?;
        let folder = labels.parent().ok_or_else(|| Error::invalid("result file without a folder"))?;
        std::fs::create_dir_all(folder).map_err(|e| Error::io(folder, e))?;
        atomic_write(&folder.join("provenance.json"), text.as_bytes())?;
        self.project.results.retain(|r| {
            !(r.dataset_id == key.0 && r.classifier_name == key.1 && r.classifier_version == key.2)
        });
        self.project.results.push(result);
        Ok(())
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
