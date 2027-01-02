//! One open scan of the training screen.

use crate::changes::Changes;
use crate::check::{self, Answered, OwnRows, Score, stroke_groups};
use crate::compute::Compute;
use crate::coverage;
use crate::predictor::{Prediction, Predictor};
use crate::samples::{ScanSamples, features_key};
use crate::second::{SecondSource, SecondTrained, VotesFrom, strokes_of, train_second};
use rvox_core::{
    BitMask, Block, CancelToken, ClassDef, Error, FeatureSet, IntensityWindow, Neighbours, PixelClassifier, Progress, Result, SecondPass,
    TrainingInfo, Volume, VoxelBox,
};
use rvox_features_gpu::GpuFeatures;
use rvox_core::Forest;
use rvox_forest::{TrainOptions, TrainingSet};
use rvox_labels::LabelVolume;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

/// Most voxels of one class of one scan that training uses.
const MAX_PER_CLASS: usize = 20_000;
/// Start value of the choice of those voxels.
const SAMPLE_SEED: u64 = 1;

/// What one training run did.
#[derive(Clone, Debug, PartialEq)]
pub struct TrainReport {
    /// Rows used of each class.
    pub samples_per_class: Vec<u64>,
    /// Ids of the scans that gave rows.
    pub scans: Vec<String>,
    /// Share of correct answers on labelled voxels that a tree did not see (0..1).
    pub oob_accuracy: Option<f32>,
    /// Time of the whole run in seconds (features and forest).
    pub seconds: f32,
    /// Index of the class that was recognised worst.
    pub weakest_class: Option<usize>,
    /// Scans whose rows were not used (other features, window or number of classes).
    pub skipped_scans: Vec<String>,
}

/// What one training of the second pass did.
#[derive(Clone, Debug, PartialEq)]
pub struct SecondReport {
    /// Share of correct answers on held-out strokes (0..1).
    pub held_out_accuracy: Option<f32>,
    /// Index of the class that was recognised worst.
    pub weakest_class: Option<usize>,
    pub seconds: f32,
    /// Scans that trained the first pass but not the second one, and why.
    pub skipped_scans: Vec<(String, String)>,
}

/// What finished since the last [`Session::poll`].
#[derive(Debug)]
pub enum SessionEvent {
    /// A training of the first pass.
    Trained(TrainReport),
    TrainFailed(String),
    /// A training of the second pass: predictions use it from now on.
    SecondTrained(SecondReport),
    SecondFailed(String),
    /// `first_only`: the classes of the first pass of a classifier that has two.
    Predicted { region: VoxelBox, first_only: bool, prediction: Prediction },
    PredictFailed(String),
    /// A score of [`Session::check_strokes`] or [`Session::score_scan`] is ready.
    Checked(Box<CheckReport>),
    CheckFailed(String),
}

/// What a score was made from.
#[derive(Clone, Debug, PartialEq)]
pub enum CheckKind {
    /// Whole strokes of the open scan were left out of the training.
    Strokes,
    /// The painted voxels of another scan.
    Scan {
        id: String,
        /// `None`: the classifier was applied as it is, it was not trained on this scan.
        /// `Some`: it was, so a classifier was trained again without it, on these scans.
        trained_again_on: Option<Vec<String>>,
        /// The stored rows of the scan do not fit its painted voxels any more.
        rows_are_old: bool,
    },
}

/// A score and its origin.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckReport {
    /// "Use the neighbours" that the score was made with.
    pub neighbours: Neighbours,
    pub kind: CheckKind,
    pub score: Score,
    /// Scans whose rows were not used in a training (other features or classes).
    pub skipped_scans: Vec<String>,
    /// What the neighbours change in the scan that was scored, from a sample of it. `None`: they are
    /// not used, or there is no classifier that uses them as the check did.
    pub changes: Option<Changes>,
    /// Classes of the open scan that were painted only where no other class is within `reach`
    /// voxels. Empty when another scan was scored.
    pub apart: Vec<usize>,
    /// How far the classifier looks, in voxels.
    pub reach: u32,
}

/// Loads a scan and makes its mask.
pub type LoadScan = Arc<dyn Fn(&CancelToken) -> Result<(Volume, Option<BitMask>)> + Send + Sync>;

/// Another scan of the project with painted voxels. The second pass and the smoothing need the
/// voxels around the painted ones, so the stored rows are not enough and the scan is loaded.
#[derive(Clone)]
pub struct OtherScan {
    pub scan: String,
    /// Its label file.
    pub labels: PathBuf,
    /// Changes when `load` would give something else (another mask, another voxel size).
    pub key: String,
    pub load: LoadScan,
}

/// The painted voxels of another scan, to score the classifier on them.
pub struct ScanCheck {
    /// The stored rows of that scan.
    pub target: ScanSamples,
    /// The label file of that scan, for the number of its strokes.
    pub labels: PathBuf,
    /// The classifier of the session saw the scan: train again without it.
    pub retrain: Option<Retrain>,
    /// The scan itself. Used when the classifier uses the neighbours.
    pub scan: Option<OtherScan>,
}

/// Scans that are not used, each with the reason.
type Skipped = Vec<(String, String)>;

type Loaded = Arc<(Volume, Option<Arc<BitMask>>)>;
/// Scans of [`OtherScan`] that stay open, with the key that they were loaded with. Only those
/// that are mapped from the cache file: they take no memory of their own.
type OpenScans = Arc<Mutex<HashMap<String, (String, Loaded)>>>;

fn open_scan(open: &OpenScans, other: &OtherScan, cancel: &CancelToken) -> Result<Loaded> {
    let known = open.lock().unwrap_or_else(PoisonError::into_inner).get(&other.scan).filter(|(key, _)| *key == other.key).map(|k| k.1.clone());
    if let Some(l) = known {
        return Ok(l);
    }
    let (volume, mask) = (other.load)(cancel)?;
    let mapped = volume.is_mapped();
    let loaded: Loaded = Arc::new((volume, mask.map(Arc::new)));
    if mapped {
        open.lock().unwrap_or_else(PoisonError::into_inner).insert(other.scan.clone(), (other.key.clone(), loaded.clone()));
    }
    Ok(loaded)
}

/// What the trainings and scores that look at the neighbours need besides rows of features.
#[derive(Clone)]
struct Spatial {
    classes: Vec<ClassDef>,
    /// In voxels of `voxel_um`, those of the open scan.
    features: FeatureSet,
    voxel_um: f64,
    window: IntensityWindow,
    neighbours: Neighbours,
    compute: Compute,
    open: OpenScans,
}

/// Side of the boxes in which the voxels of a score are classified.
const SCORE_BOX: u32 = 32;

impl Spatial {
    /// A classifier with these forests for data with voxels of `voxel_um`. The second pass is used
    /// when there is one.
    fn classifier(&self, forest: &Forest, second: Option<SecondPass>, voxel_um: f64) -> PixelClassifier {
        PixelClassifier {
            name: String::new(),
            version: 0,
            classes: self.classes.iter().take(forest.num_classes as usize).cloned().collect(),
            features: self.features.clone(),
            forest: forest.clone(),
            trained_voxel_um: self.voxel_um,
            training: TrainingInfo::default(),
            neighbours: if second.is_some() { self.neighbours } else { self.neighbours.first_pass_only() },
            second,
        }
        .at_voxel_size(voxel_um)
    }

    /// The class index of each voxel of `at` (inside the mask) in the answer of a classifier, and in
    /// its first pass.
    fn classes_at(&self, classifier: &PixelClassifier, volume: &Volume, mask: Option<&BitMask>, at: &[[u32; 3]], cancel: &CancelToken) -> Result<Answered> {
        let predictor = Predictor::new(classifier, &self.compute, self.window)?;
        // The voxels of one block are classified together, in the box around them.
        let mut blocks: std::collections::BTreeMap<[u32; 3], Vec<usize>> = Default::default();
        for (i, p) in at.iter().enumerate() {
            blocks.entry(p.map(|v| v / SCORE_BOX)).or_default().push(i);
        }
        let mut out = Answered { last: vec![0; at.len()], first: (!classifier.neighbours.is_off()).then(|| vec![0; at.len()]) };
        for members in blocks.values() {
            let from = [0, 1, 2].map(|a| members.iter().map(|&i| at[i][a]).min().unwrap_or(0));
            let to = [0, 1, 2].map(|a| members.iter().map(|&i| at[i][a]).max().unwrap_or(0) + 1);
            let region = VoxelBox::new(from, [0, 1, 2].map(|a| to[a] - from[a]));
            let done = predictor.classify_inside(volume, region, mask, cancel)?;
            for &i in members {
                let [x, y, z] = [0, 1, 2].map(|a| at[i][a] - from[a]);
                out.last[i] = usize::from(done.labels.get(x, y, z).saturating_sub(1));
                if let (Some(first), Some(of)) = (&mut out.first, &done.first) {
                    first[i] = usize::from(of.get(x, y, z).saturating_sub(1));
                }
            }
        }
        Ok(out)
    }

    /// The painted voxels of another scan as a source of the second pass, with its features in
    /// the voxels of that scan.
    fn source_of(&self, other: &OtherScan, cancel: &CancelToken) -> Result<SecondSource> {
        let loaded = open_scan(&self.open, other, cancel)?;
        let (volume, mask) = (&loaded.0, &loaded.1);
        let stored = LabelVolume::load(&other.labels)?;
        if stored.dims() != volume.dims() {
            return Err(Error::invalid("its painted voxels do not fit its data"));
        }
        let inside = |[x, y, z]: [u32; 3]| mask.as_ref().is_none_or(|m| m.get(x, y, z));
        let mut points = stored.sample_where(MAX_PER_CLASS, SAMPLE_SEED, inside);
        points.retain(|&(_, class)| usize::from(class) < self.classes.len());
        let painted: Vec<([u32; 3], u8)> = stored.labelled().into_iter().filter(|p| inside(p.0)).collect();
        let voxel = smallest_voxel_um(volume);
        let features = self.features.at_voxel_size(self.voxel_um, voxel);
        let at: Vec<[u32; 3]> = points.iter().map(|p| p.0).collect();
        Ok(SecondSource {
            scan: other.scan.clone(),
            volume: volume.clone(),
            mask: mask.clone(),
            x: rvox_features::sample_features(volume, &features, self.window, &at, cancel)?,
            features,
            context: SecondPass::new_context(self.features.neighbourhood).at_voxel_size(self.voxel_um, voxel),
            strokes: strokes_of(&points, &painted),
            points,
        })
    }

    /// The sources of other scans; those that cannot be used, with the reason.
    fn sources_of(&self, others: &[OtherScan], cancel: &CancelToken) -> Result<(Vec<SecondSource>, Skipped)> {
        let (mut sources, mut skipped) = (Vec::new(), Vec::new());
        for other in others {
            match self.source_of(other, cancel) {
                Ok(s) if s.points.is_empty() => {}
                Ok(s) => sources.push(s),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => skipped.push((other.scan.clone(), e.to_string())),
            }
        }
        Ok((sources, skipped))
    }

    fn train_second(&self, sources: &[SecondSource], opts: &TrainOptions, progress: Option<&Progress>, cancel: &CancelToken) -> Result<SecondTrained> {
        train_second(sources, &self.classes, self.window, opts, &self.compute, VotesFrom::OtherParts, progress, cancel)
    }
}

/// The training of a classifier that leaves one scan out.
pub struct Retrain {
    /// The painted voxels of the open scan take part.
    pub own: bool,
    /// Stored rows of the other scans that take part (not of the scan that is scored).
    pub others: Vec<ScanSamples>,
    /// The same scans, for the second pass.
    pub scans: Vec<OtherScan>,
}

/// A running background job. Dropping it cancels it.
struct Job<T> {
    cancel: CancelToken,
    result: Receiver<T>,
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Rows fit a classifier with these features, classes and channels.
fn rows_fit(rows: &ScanSamples, key: &str, classes: usize, channels: usize) -> bool {
    rows.features_key == key && rows.classes == classes && rows.check().is_ok_and(|n| n == channels || rows.is_empty())
}

/// What the training thread sends back.
struct Trained {
    /// The rows of this scan and the version of the labels they were made from.
    own: Option<(u64, ScanSamples)>,
    outcome: std::result::Result<(PixelClassifier, TrainReport), String>,
}

/// What the thread of the second pass sends back.
type SecondOutcome = std::result::Result<(SecondPass, SecondReport), String>;

struct Predicted {
    /// Version of the classifier that was used.
    classifier: u64,
    first_only: bool,
    region: VoxelBox,
    outcome: Result<Prediction>,
}

/// A predictor, with the version of its classifier and its device.
type Ready = (u64, Option<wgpu::Device>, Arc<Predictor>);

/// The predictors of the newest classifier, kept between calls: of the whole classifier, and of
/// its first pass alone when it has two.
#[derive(Default)]
struct PredictorCache {
    ready: [Option<Ready>; 2],
    pipelines: Option<(wgpu::Device, Arc<GpuFeatures>)>,
}

/// One open scan: its labels, its classes, training and preview prediction in the background.
pub struct Session {
    scan: String,
    volume: Volume,
    classes: Vec<ClassDef>,
    features: FeatureSet,
    window: IntensityWindow,
    labels: LabelVolume,
    /// "Use the neighbours" as the user set it. The classifier has the setting that it can follow:
    /// without a second pass that is trained, the one of its first pass.
    neighbours: Neighbours,
    /// Only voxels of the mask train and get a class.
    inside: Option<Arc<BitMask>>,
    /// Goes up whenever the rows of this scan may have changed.
    version: u64,
    rows: Option<(u64, ScanSamples)>,
    classifier: Option<PixelClassifier>,
    /// Goes up whenever the classifier changes.
    classifier_version: u64,
    train_job: Option<Job<Trained>>,
    second_job: Option<Job<SecondOutcome>>,
    second_progress: Progress,
    open: OpenScans,
    predict_job: Option<Job<Predicted>>,
    check_job: Option<Job<std::result::Result<CheckReport, String>>>,
    check_progress: Progress,
    /// Events that are ready at once.
    waiting: Vec<SessionEvent>,
    predictors: Arc<Mutex<PredictorCache>>,
}

impl Session {
    pub fn new(
        scan: &str,
        volume: Volume,
        classes: Vec<ClassDef>,
        features: FeatureSet,
        window: IntensityWindow,
    ) -> Self {
        let labels = LabelVolume::new(volume.dims());
        Self {
            scan: scan.to_string(),
            volume,
            classes,
            features,
            window,
            labels,
            neighbours: Neighbours::default(),
            inside: None,
            version: 0,
            rows: None,
            classifier: None,
            classifier_version: 0,
            train_job: None,
            second_job: None,
            second_progress: Progress::default(),
            open: OpenScans::default(),
            predict_job: None,
            check_job: None,
            check_progress: Progress::default(),
            waiting: Vec::new(),
            predictors: Arc::default(),
        }
    }

    pub fn scan(&self) -> &str {
        &self.scan
    }

    /// The open volume is this scan of a project from now on (its rows carry this id).
    pub fn set_scan(&mut self, scan: &str) {
        if self.scan != scan {
            self.scan = scan.to_string();
            self.version += 1;
        }
    }

    pub fn volume(&self) -> &Volume {
        &self.volume
    }

    pub fn classes(&self) -> &[ClassDef] {
        &self.classes
    }

    /// Change the list of classes. A class keeps its labels when its name is still in the
    /// list (at whatever place), or when it was renamed: a list that is not shorter has a
    /// new name at the same place. The labels of a removed class are erased, and the undo
    /// history of the labels is emptied when class numbers change. A classifier whose
    /// classes were removed or moved is forgotten.
    pub fn set_classes(&mut self, classes: Vec<ClassDef>) {
        if classes == self.classes {
            return;
        }
        let places = new_places(&self.classes, &classes);
        let moved = places.iter().enumerate().any(|(old, &new)| new != Some(old));
        if moved || classes.len() != self.classes.len() {
            self.check_job = None;
        }
        if moved {
            self.move_labels(&places);
            self.forget_classifier();
        } else if classes.len() != self.classes.len() {
            // New classes at the end: a running training does not know them.
            self.train_job = None;
            self.second_job = None;
        }
        self.classes = classes;
        if let Some(c) = &mut self.classifier
            && let Some(kept) = self.classes.get(..c.classes.len())
        {
            // New names and colours.
            c.classes = kept.to_vec();
        }
        self.version += 1;
    }

    /// Build the labels again with `places[old class index] = new class index`.
    fn move_labels(&mut self, places: &[Option<usize>]) {
        let mut by_class: Vec<Vec<[u32; 3]>> = vec![Vec::new(); 256];
        for (position, class) in self.labels.labelled() {
            if let Some(&Some(new)) = places.get(usize::from(class))
                && new < 255
            {
                by_class[new].push(position);
            }
        }
        let mut labels = LabelVolume::new(self.labels.dims());
        // No undo history while the labels are copied: an undo would bring back old numbers.
        labels.set_history_limit(0, 0);
        for (class, positions) in by_class.iter().enumerate() {
            if !positions.is_empty() {
                labels.paint_voxels(positions, class as u8 + 1);
            }
        }
        // The default limits of a label volume.
        labels.set_history_limit(100, 64 << 20);
        self.labels = labels;
    }

    pub fn features(&self) -> &FeatureSet {
        &self.features
    }

    /// Use other features. This forgets the classifier (when the set really differs).
    pub fn set_features(&mut self, set: FeatureSet) {
        if set == self.features {
            return;
        }
        self.features = set;
        self.version += 1;
        self.forget_classifier();
    }

    pub fn window(&self) -> IntensityWindow {
        self.window
    }

    pub fn labels(&self) -> &LabelVolume {
        &self.labels
    }

    /// The labels, to paint with the functions of `rvox-labels`.
    pub fn labels_mut(&mut self) -> &mut LabelVolume {
        self.version += 1;
        &mut self.labels
    }

    /// Replace the labels by those of a file. They must have the size of the volume.
    pub fn load_labels(&mut self, path: &Path) -> Result<()> {
        self.load_labels_with_checksum(path).map(|_| ())
    }

    /// Replace the labels and return the verified sparse file checksum.
    pub fn load_labels_with_checksum(&mut self, path: &Path) -> Result<u64> {
        let (labels, checksum) = LabelVolume::load_with_checksum(path)?;
        if labels.dims() != self.volume.dims() {
            return Err(Error::invalid(format!(
                "the labels are for a volume of {:?} voxels, this scan has {:?}",
                labels.dims().as_array(),
                self.volume.dims().as_array()
            )));
        }
        self.labels = labels;
        self.version += 1;
        Ok(checksum)
    }

    pub fn save_labels(&self, path: &Path) -> Result<()> {
        self.labels.save(path)
    }

    pub fn neighbours(&self) -> Neighbours {
        self.neighbours
    }

    /// "Use the neighbours" from now on, also for the classifier there is: its trees stay, its
    /// predictions and checks are of the setting before. A second pass that was trained stays in
    /// the classifier when it is switched off, and is used again when it is switched on.
    pub fn set_neighbours(&mut self, neighbours: Neighbours) {
        if neighbours == self.neighbours {
            return;
        }
        self.neighbours = neighbours;
        self.check_job = None;
        if !neighbours.second_pass() {
            self.second_job = None;
        }
        self.follow_setting();
    }

    /// Give the classifier the part of the setting that it can follow.
    fn follow_setting(&mut self) {
        let Some(c) = &mut self.classifier else { return };
        let can = if c.second.is_some() { self.neighbours } else { self.neighbours.first_pass_only() };
        if c.neighbours != can {
            c.neighbours = can;
            self.classifier_version += 1;
            self.predict_job = None;
        }
    }

    /// The setting asks for a second pass and the classifier has none that is trained.
    pub fn second_missing(&self) -> bool {
        self.neighbours.second_pass() && self.classifier.as_ref().is_some_and(|c| c.second.is_none())
    }

    /// Use only the voxels of a mask of the size of the volume from now on: painted voxels
    /// outside it stay but do not train, and [`predict`](Self::predict) gives the voxels outside
    /// no class. `None`: the whole scan. The classifier stays.
    pub fn set_inside(&mut self, mask: Option<Arc<BitMask>>) -> Result<()> {
        if let Some(m) = mask.as_ref().filter(|m| m.dims() != self.volume.dims()) {
            return Err(Error::invalid(format!("the mask has the size {:?}, the scan {:?}", m.dims(), self.volume.dims())));
        }
        self.inside = mask;
        self.version += 1;
        // The votes of the voxels outside another mask would be in it.
        self.second_job = None;
        self.predict_job = None;
        self.check_job = None;
        Ok(())
    }

    /// The mask of [`set_inside`](Self::set_inside).
    pub fn inside(&self) -> Option<Arc<BitMask>> {
        self.inside.clone()
    }

    /// Number of painted voxels outside the mask; 0 without a mask.
    pub fn labels_outside(&self) -> u64 {
        let Some(m) = &self.inside else { return 0 };
        self.labels.labelled().into_iter().filter(|&([x, y, z], _)| !m.get(x, y, z)).count() as u64
    }

    fn is_inside(&self, [x, y, z]: [u32; 3]) -> bool {
        self.inside.as_ref().is_none_or(|m| m.get(x, y, z))
    }

    /// The labelled voxels that training uses, at most 20 000 of each class.
    fn points(&self) -> Vec<([u32; 3], u8)> {
        let mut points = self.labels.sample_where(MAX_PER_CLASS, SAMPLE_SEED, |p| self.is_inside(p));
        points.retain(|&(_, class)| usize::from(class) < self.classes.len());
        points
    }

    /// The rows of this scan for the current features (computed when asked, then kept until
    /// labels or features change).
    pub fn samples(&mut self, cancel: &CancelToken) -> Result<ScanSamples> {
        if let Some((version, rows)) = &self.rows
            && *version == self.version
        {
            return Ok(rows.clone());
        }
        if self.features.channels() == 0 {
            return Err(Error::invalid("turn on at least one feature"));
        }
        let rows = RowSource {
            scan: self.scan.clone(),
            volume: self.volume.clone(),
            features: self.features.clone(),
            window: self.window,
            classes: self.classes.len(),
        }
        .rows(&self.points(), cancel)?;
        self.rows = Some((self.version, rows.clone()));
        Ok(rows)
    }

    /// Train in a background thread on this scan's labels plus `others`. Returns at once; a
    /// newer call replaces an older one. Rows of this scan in `others` are not used (the
    /// labels of the session are newer).
    pub fn train(&mut self, others: Vec<ScanSamples>, opts: TrainOptions) {
        // Dropping a job cancels it. A preview of the old classifier is of no use now.
        self.predict_job = None;
        self.train_job = None;
        self.second_job = None;

        let source = self.row_source();
        let classes = self.classes.clone();
        let version = self.version;
        let known = self.rows.as_ref().filter(|r| r.0 == version).map(|r| r.1.clone());
        let points = if known.is_some() { Vec::new() } else { self.points() };

        let cancel = CancelToken::new();
        let stop = cancel.clone();
        let (send, result) = channel();
        let spawned = std::thread::Builder::new().name("rvox-train".into()).spawn(move || {
            let start = Instant::now();
            let job = rvox_session::Job::start(format!("train a classifier ({} classes)", classes.len()));
            let mut own = None;
            let outcome = (|| {
                if source.features.channels() == 0 {
                    return Err("Turn on at least one feature.".to_string());
                }
                let rows = match known {
                    Some(rows) => rows,
                    None => source.rows(&points, &stop).map_err(failed)?,
                };
                own = Some((version, rows.clone()));
                fit(&source, classes, rows, others, &opts, &stop, start)
            })();
            job.result(&outcome);
            // The session may be gone or may have started a newer run.
            let _ = send.send(Trained { own, outcome });
        });
        match spawned {
            Ok(_) => self.train_job = Some(Job { cancel, result }),
            Err(e) => self.waiting.push(SessionEvent::TrainFailed(format!("Training could not start: {e}"))),
        }
    }

    /// Train the second pass of the classifier in a background thread (module `second`), on this
    /// scan's labels and those of the `others` that trained the first pass. Call it after a
    /// training of the first pass; a newer training of that replaces it. The result is
    /// [`SessionEvent::SecondTrained`].
    pub fn train_second(&mut self, others: Vec<OtherScan>, opts: TrainOptions, compute: &Compute) {
        self.second_job = None;
        let Some(classifier) = &self.classifier else {
            self.waiting.push(SessionEvent::SecondFailed("Train the first pass first.".into()));
            return;
        };
        let used = &classifier.training.datasets;
        let others: Vec<OtherScan> = others.into_iter().filter(|o| o.scan != self.scan && used.contains(&o.scan)).collect();
        // Scans whose rows trained the first pass and that cannot be loaded.
        let unknown: Vec<(String, String)> = used
            .iter()
            .filter(|s| **s != self.scan && others.iter().all(|o| o.scan != **s))
            .map(|s| (s.clone(), "it cannot be loaded".to_string()))
            .collect();
        let own = self.own_source();
        let spatial = self.spatial(compute);
        let progress = Progress::default();
        self.second_progress = progress.clone();
        let cancel = CancelToken::new();
        let stop = cancel.clone();
        let (send, result) = channel();
        let spawned = std::thread::Builder::new().name("rvox-train-2".into()).spawn(move || {
            let job = rvox_session::Job::start("train the second pass");
            let outcome = (|| {
                let started = Instant::now();
                let mut sources = vec![own.make(&stop).map_err(failed)?];
                let (more, mut skipped) = spatial.sources_of(&others, &stop).map_err(failed)?;
                sources.extend(more);
                skipped.extend(unknown);
                let trained = spatial.train_second(&sources, &opts, Some(&progress), &stop).map_err(failed)?;
                let report = SecondReport {
                    held_out_accuracy: trained.second.held_out_accuracy,
                    weakest_class: weakest_class(&trained.confusion, spatial.classes.len()),
                    seconds: started.elapsed().as_secs_f32(),
                    skipped_scans: skipped,
                };
                Ok((trained.second, report))
            })();
            job.result(&outcome);
            let _ = send.send(outcome);
        });
        match spawned {
            Ok(_) => self.second_job = Some(Job { cancel, result }),
            Err(e) => self.waiting.push(SessionEvent::SecondFailed(format!("The training of the second pass could not start: {e}"))),
        }
    }

    /// The second pass is in training.
    pub fn is_training_second(&self) -> bool {
        self.second_job.is_some()
    }

    /// Share of the training of the second pass that is done.
    pub fn second_progress(&self) -> Option<f32> {
        self.second_job.as_ref().filter(|_| self.second_progress.total() > 0).map(|_| self.second_progress.fraction())
    }

    /// What a thread needs to make the painted voxels of this scan a source of the second pass.
    fn own_source(&self) -> OwnSource {
        let rows = self.rows.as_ref().filter(|r| r.0 == self.version).map(|r| r.1.clone());
        OwnSource { rows, source: self.row_source(), points: self.points(), labels: self.labels.clone(), inside: self.inside.clone() }
    }

    /// Start a score on held-out strokes in a background thread: the painted areas of this
    /// scan are split into groups of strokes; each group in turn is left out of a training
    /// (on the rest and on `others`) and classified. A newer check replaces an older one.
    /// Training and prediction go on. The result is [`SessionEvent::Checked`].
    ///
    /// With "Use the neighbours" the held-out voxels are classified as a prediction classifies
    /// them, on `compute`. With a second pass each training is one of both passes, without the
    /// held-out strokes; `scans` are the other scans for it.
    pub fn check_strokes(&mut self, others: Vec<ScanSamples>, scans: Vec<OtherScan>, opts: TrainOptions, compute: &Compute) {
        self.check_job = None;
        let source = self.row_source();
        let version = self.version;
        let known = self.rows.as_ref().filter(|r| r.0 == version).map(|r| r.1.clone());
        // The same choice of voxels as a training; rows kept from one are in this order.
        let points = self.points();
        let labels = self.labels.clone();
        let inside = self.inside.clone();
        let progress = Progress::default();
        self.check_progress = progress.clone();
        let spatial = self.spatial(compute);
        let classifier = self.classifier.clone();
        self.start_check(move |cancel| {
            if source.features.channels() == 0 {
                return Err("Turn on at least one feature.".to_string());
            }
            let rows = match known {
                Some(rows) => rows,
                None => source.rows(&points, cancel).map_err(check_failed)?,
            };
            // Strokes are found on all painted voxels, not only on the sample: a sample of a
            // large stroke would fall apart into several.
            let voxels: Vec<([u32; 3], u8)> =
                labels
                    .labelled()
                    .into_iter()
                    .filter(|&([x, y, z], c)| usize::from(c) < source.classes && inside.as_ref().is_none_or(|m| m.get(x, y, z)))
                    .collect();
            cancel.check().map_err(check_failed)?;
            let groups = stroke_groups(&voxels);
            let of: HashMap<[u32; 3], u32> = voxels.iter().zip(&groups).map(|(v, &g)| (v.0, g)).collect();
            // Numbers from 0 again, over the strokes that the sample holds.
            let mut number = HashMap::new();
            let stroke_of_row: Vec<u32> = points
                .iter()
                .map(|p| {
                    let next = number.len() as u32;
                    *number.entry(of.get(&p.0).copied().unwrap_or(u32::MAX)).or_insert(next)
                })
                .collect();
            if stroke_of_row.len() != rows.len() {
                return Err("The painted voxels changed during the check. Start it again.".to_string());
            }
            let channels = source.features.channels();
            let key = features_key(&source.features, smallest_voxel_um(&source.volume));
            let mut used = Vec::new();
            let mut skipped_scans = Vec::new();
            for other in others.iter().filter(|o| o.scan != source.scan) {
                if rows_fit(other, &key, source.classes, channels) {
                    used.push(other);
                } else {
                    skipped_scans.push(other.scan.clone());
                }
            }
            let own = OwnRows { samples: &rows, stroke_of_row: &stroke_of_row };
            // The other scans train the second pass of every fold.
            let mut sources = Vec::new();
            if spatial.neighbours.second_pass() {
                let scans: Vec<OtherScan> = scans.into_iter().filter(|s| used.iter().any(|u| u.scan == s.scan)).collect();
                let (more, skipped) = spatial.sources_of(&scans, cancel).map_err(check_failed)?;
                sources = more;
                skipped_scans.extend(skipped.into_iter().map(|s| s.0));
            }
            let sources = std::cell::RefCell::new(sources);
            let answers = |forest: &Forest, held: &[usize]| {
                if spatial.neighbours.is_off() {
                    return Ok(Answered { last: check::row_answers(forest, &rows, held, cancel)?, first: None });
                }
                let second = if spatial.neighbours.second_pass() {
                    let left_out: std::collections::HashSet<usize> = held.iter().copied().collect();
                    let kept: Vec<usize> = (0..points.len()).filter(|i| !left_out.contains(i)).collect();
                    let mut sources = sources.borrow_mut();
                    sources.insert(0, SecondSource {
                        scan: source.scan.clone(),
                        volume: source.volume.clone(),
                        mask: inside.clone(),
                        features: source.features.clone(),
                        context: SecondPass::new_context(source.features.neighbourhood),
                        points: kept.iter().map(|&i| points[i]).collect(),
                        x: kept.iter().flat_map(|&i| rows.x[i * channels..(i + 1) * channels].iter().copied()).collect(),
                        strokes: kept.iter().map(|&i| stroke_of_row[i]).collect(),
                    });
                    let trained = spatial.train_second(&sources, &opts, None, cancel);
                    sources.remove(0);
                    Some(trained?.second)
                } else {
                    None
                };
                let at: Vec<[u32; 3]> = held.iter().map(|&row| points[row].0).collect();
                spatial.classes_at(&spatial.classifier(forest, second, spatial.voxel_um), &source.volume, inside.as_deref(), &at, cancel)
            };
            let score = check::held_out(own, &used, source.classes, channels, &opts, cancel, &progress, &answers).map_err(check_failed)?;
            // The rest is about the classifier in use, when it is one of this setting.
            let mut report = CheckReport { kind: CheckKind::Strokes, score, skipped_scans, neighbours: spatial.neighbours, changes: None, apart: Vec::new(), reach: 0 };
            if let Some(c) = classifier.filter(|c| c.neighbours == spatial.neighbours) {
                let (volume, mask) = (&source.volume, inside.as_deref());
                let predictor = Predictor::new(&c, &spatial.compute, spatial.window).map_err(check_failed)?;
                report.reach = coverage::reach(&c.features, c.second_in_use().map(|s| &s.context));
                report.changes = coverage::sample_changes(&predictor, volume, mask, cancel).map_err(check_failed)?;
                report.apart = coverage::painted_apart(&predictor, volume, mask, &voxels, report.reach, cancel).map_err(check_failed)?;
            }
            Ok(report)
        });
    }

    /// Score the classifier of this session on the painted voxels of another scan, in a
    /// background thread. When the classifier was trained on that scan, `job.retrain` says
    /// what to train a new one on, without that scan.
    ///
    /// With "Use the neighbours" the stored rows are not enough: the scan `job.scan` is loaded and
    /// its painted voxels are classified on `compute`, with all that a prediction does.
    pub fn score_scan(&mut self, job: ScanCheck, opts: TrainOptions, compute: &Compute) {
        self.check_job = None;
        let source = self.row_source();
        let Some(classifier) = self.classifier.clone() else {
            self.waiting.push(SessionEvent::CheckFailed("Train a classifier first.".into()));
            return;
        };
        let version = self.version;
        let known = self.rows.as_ref().filter(|r| r.0 == version).map(|r| r.1.clone());
        let points = if job.retrain.as_ref().is_some_and(|r| r.own) && known.is_none() { self.points() } else { Vec::new() };
        self.check_progress = Progress::default();
        // The setting that the classifier follows: its second pass may not be trained.
        let spatial = Spatial { neighbours: classifier.neighbours, ..self.spatial(compute) };
        let own_source = self.own_source();
        self.start_check(move |cancel| {
            let started = Instant::now();
            let ScanCheck { target, labels, retrain, scan } = job;
            let channels = source.features.channels();
            let key = features_key(&source.features, smallest_voxel_um(&source.volume));
            let classes = classifier.classes.len();
            if !rows_fit(&target, &key, classes, channels) || target.is_empty() {
                return Err("The stored samples of that scan have other features or classes. Open the scan, save, and try again.".to_string());
            }
            // The strokes of the scan, for the line under the score. Without the label file
            // the number is not known.
            let painted = LabelVolume::load(&labels).ok().map(|l| l.labelled());
            let mut strokes = vec![0u32; classes];
            let mut rows_are_old = false;
            if let Some(voxels) = &painted {
                let groups = stroke_groups(voxels);
                let mut seen = std::collections::BTreeSet::new();
                for (v, g) in voxels.iter().zip(groups) {
                    if seen.insert(g)
                        && let Some(n) = strokes.get_mut(usize::from(v.1))
                    {
                        *n += 1;
                    }
                }
                for (k, n) in target.samples_per_class().into_iter().enumerate().take(classes) {
                    let painted = voxels.iter().filter(|v| usize::from(v.1) == k).count().min(MAX_PER_CLASS);
                    rows_are_old |= painted as u64 != n;
                }
            }
            let mut skipped_scans = Vec::new();
            let (forest, second, trained_again_on) = match retrain {
                None => (classifier.forest.clone(), classifier.second_in_use().cloned(), None),
                Some(plan) => {
                    let mut x = Vec::new();
                    let mut y = Vec::new();
                    let mut scans = Vec::new();
                    if plan.own {
                        let own = match known {
                            Some(rows) => rows,
                            None => source.rows(&points, cancel).map_err(check_failed)?,
                        };
                        if !own.is_empty() {
                            scans.push(own.scan.clone());
                        }
                        x = own.x;
                        y = own.y;
                    }
                    for other in plan.others.iter().filter(|o| o.scan != target.scan && !(plan.own && o.scan == source.scan)) {
                        if !rows_fit(other, &key, classes, channels) {
                            skipped_scans.push(other.scan.clone());
                        } else if !other.is_empty() {
                            x.extend_from_slice(&other.x);
                            y.extend_from_slice(&other.y);
                            scans.push(other.scan.clone());
                        }
                    }
                    if scans.is_empty() {
                        return Err("The classifier was trained on this scan only: there is nothing to train a second one on.".to_string());
                    }
                    let set = TrainingSet { num_features: channels, num_classes: classes, x, y };
                    let trained = rvox_forest::train(&set, &opts, cancel).map_err(check_failed)?;
                    let second = if spatial.neighbours.second_pass() {
                        let mut sources = Vec::new();
                        if plan.own {
                            sources.push(own_source.make(cancel).map_err(check_failed)?);
                        }
                        let wanted: Vec<OtherScan> = plan.scans.into_iter().filter(|s| s.scan != target.scan && scans.contains(&s.scan)).collect();
                        let (more, skipped) = spatial.sources_of(&wanted, cancel).map_err(check_failed)?;
                        sources.extend(more);
                        skipped_scans.extend(skipped.into_iter().map(|s| s.0));
                        Some(spatial.train_second(&sources, &opts, None, cancel).map_err(check_failed)?.second)
                    } else {
                        None
                    };
                    (trained.forest, second, Some(scans))
                }
            };
            let (mut tested, mut changes) = (None, None);
            let confusion = if spatial.neighbours.is_off() {
                check::score_rows(&forest, &target, cancel).map_err(check_failed)?
            } else {
                let scan = scan.ok_or("With Use the neighbours on, the scan must be loaded for the score, and it cannot be.")?;
                let loaded = open_scan(&spatial.open, &scan, cancel).map_err(check_failed)?;
                let (volume, mask) = (&loaded.0, &loaded.1);
                let stored = LabelVolume::load(&labels).map_err(check_failed)?;
                if stored.dims() != volume.dims() {
                    return Err("The painted voxels of that scan do not fit its data. Open the scan and check it.".to_string());
                }
                let mask = mask.as_deref();
                let mut points = stored.sample_where(MAX_PER_CLASS, SAMPLE_SEED, |[x, y, z]| mask.is_none_or(|m| m.get(x, y, z)));
                points.retain(|&(_, class)| usize::from(class) < classes);
                let at: Vec<[u32; 3]> = points.iter().map(|p| p.0).collect();
                let whole = spatial.classifier(&forest, second, smallest_voxel_um(volume));
                let answers = spatial.classes_at(&whole, volume, mask, &at, cancel).map_err(check_failed)?;
                let mut confusion = check::Confusion::new(classes);
                for (&(_, truth), &answer) in points.iter().zip(&answers.last) {
                    confusion.add(usize::from(truth), answer);
                }
                tested = answers.first.map(|first| {
                    let mut c = Changes::new(classes);
                    first.iter().zip(&answers.last).for_each(|(&a, &b)| c.add(a, b));
                    c
                });
                let predictor = Predictor::new(&whole, &spatial.compute, spatial.window).map_err(check_failed)?;
                changes = coverage::sample_changes(&predictor, volume, mask, cancel).map_err(check_failed)?;
                rows_are_old = false;
                confusion
            };
            if painted.is_none() {
                strokes.clear();
            }
            let score = Score { confusion, strokes, untested: Vec::new(), folds: 0, seconds: started.elapsed().as_secs_f32(), changes: tested };
            Ok(CheckReport {
                neighbours: spatial.neighbours,
                kind: CheckKind::Scan { id: target.scan.clone(), trained_again_on, rows_are_old },
                score,
                skipped_scans,
                changes,
                apart: Vec::new(),
                reach: 0,
            })
        });
    }

    fn start_check(&mut self, work: impl FnOnce(&CancelToken) -> std::result::Result<CheckReport, String> + Send + 'static) {
        let cancel = CancelToken::new();
        let stop = cancel.clone();
        let (send, result) = channel();
        let spawned = std::thread::Builder::new().name("rvox-check".into()).spawn(move || {
            let job = rvox_session::Job::start("check the classifier");
            let done = work(&stop);
            job.result(&done);
            let _ = send.send(done);
        });
        match spawned {
            Ok(_) => self.check_job = Some(Job { cancel, result }),
            Err(e) => self.waiting.push(SessionEvent::CheckFailed(format!("The check could not start: {e}"))),
        }
    }

    /// Stop a running check; its result is dropped.
    pub fn cancel_check(&mut self) {
        self.check_job = None;
    }

    /// Share of the running check that is done (`None`: no check runs or the share is not known).
    pub fn check_progress(&self) -> Option<f32> {
        self.check_job.as_ref().filter(|_| self.check_progress.total() > 0).map(|_| self.check_progress.fraction())
    }

    /// True while a check runs.
    pub fn is_checking(&self) -> bool {
        self.check_job.is_some()
    }

    fn spatial(&self, compute: &Compute) -> Spatial {
        Spatial {
            classes: self.classes.clone(),
            features: self.features.clone(),
            voxel_um: smallest_voxel_um(&self.volume),
            window: self.window,
            neighbours: self.neighbours,
            compute: compute.clone(),
            open: self.open.clone(),
        }
    }

    fn row_source(&self) -> RowSource {
        RowSource {
            scan: self.scan.clone(),
            volume: self.volume.clone(),
            features: self.features.clone(),
            window: self.window,
            classes: self.classes.len(),
        }
    }

    /// Stop the running training and prediction. Their results are dropped, so the classifier,
    /// the labels and the features stay as they are. A check goes on.
    pub fn cancel(&mut self) {
        // Dropping a job cancels it and closes the channel of its result.
        self.train_job = None;
        self.second_job = None;
        self.predict_job = None;
        self.waiting.retain(|e| matches!(e, SessionEvent::CheckFailed(_)));
    }

    /// Classify `region` in a background thread with the newest classifier. A newer call
    /// cancels an older one. The part of `region` outside the volume is left out.
    pub fn predict(&mut self, region: VoxelBox, compute: &Compute) {
        self.predict_with(region, compute, false);
    }

    /// [`predict`](Self::predict) with the first pass alone, which is quicker: something to look
    /// at until the second pass is there. (The smoothing stays when the setting has it.)
    pub fn predict_first(&mut self, region: VoxelBox, compute: &Compute) {
        self.predict_with(region, compute, true);
    }

    fn predict_with(&mut self, region: VoxelBox, compute: &Compute, first_only: bool) {
        self.predict_job = None;
        let fail = |s: &mut Self, text: &str| s.waiting.push(SessionEvent::PredictFailed(text.to_string()));
        let Some(mut classifier) = self.classifier.clone() else {
            return fail(self, "Train a classifier first.");
        };
        if first_only {
            classifier.neighbours = classifier.neighbours.first_pass_only();
        }
        let region = region.intersect(&VoxelBox::of_dims(self.volume.dims()));
        if region.is_empty() {
            return fail(self, "The region is outside the scan.");
        }

        let volume = self.volume.clone();
        let window = self.window;
        let compute = compute.clone();
        let predictors = self.predictors.clone();
        let inside = self.inside.clone();
        let version = self.classifier_version;

        let cancel = CancelToken::new();
        let stop = cancel.clone();
        let (send, result) = channel();
        let spawned = std::thread::Builder::new().name("rvox-predict".into()).spawn(move || {
            let job = rvox_session::Job::start(format!("prediction of a slice, {:?} voxels", region.size));
            let outcome = predictor_for(&predictors, &classifier, (version, first_only), &compute, window)
                .and_then(|p| match &inside {
                    // Nothing to do for a slice without a voxel of the mask.
                    Some(m) if !m.any_in(region) => Ok(Prediction { labels: Block::new(region.size), uncertainty: None, first: None, changes: None, used_gpu: p.is_gpu() }),
                    _ => p.classify_inside(&volume, region, inside.as_deref(), &stop),
                });
            job.result(&outcome);
            let _ = send.send(Predicted { classifier: version, first_only, region, outcome });
        });
        match spawned {
            Ok(_) => self.predict_job = Some(Job { cancel, result }),
            Err(e) => fail(self, &format!("The prediction could not start: {e}")),
        }
    }

    /// Call once per frame. Gives what finished since the last call.
    pub fn poll(&mut self) -> Vec<SessionEvent> {
        let mut events = std::mem::take(&mut self.waiting);
        // Training first: a prediction of the classifier before it is then dropped.
        if let Some(job) = &self.train_job {
            match job.result.try_recv() {
                Ok(done) => {
                    self.train_job = None;
                    if let Some(rows) = done.own
                        && rows.0 == self.version
                    {
                        self.rows = Some(rows);
                    }
                    match done.outcome {
                        Ok((mut classifier, report)) => {
                            classifier.neighbours = self.neighbours.first_pass_only();
                            // A class may have been renamed while the training ran.
                            if let Some(now) = self.classes.get(..classifier.classes.len()) {
                                classifier.classes = now.to_vec();
                            }
                            self.classifier = Some(classifier);
                            self.classifier_version += 1;
                            self.predict_job = None;
                            events.push(SessionEvent::Trained(report));
                        }
                        Err(text) => events.push(SessionEvent::TrainFailed(text)),
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.train_job = None;
                    events.push(SessionEvent::TrainFailed("Training stopped because of an internal error.".into()));
                }
            }
        }
        if let Some(job) = &self.second_job {
            match job.result.try_recv() {
                Ok(done) => {
                    self.second_job = None;
                    match (done, &mut self.classifier) {
                        (Ok((second, report)), Some(c)) => {
                            c.second = Some(second);
                            // Changes the setting of the classifier, and so its version.
                            c.neighbours = c.neighbours.first_pass_only();
                            self.follow_setting();
                            events.push(SessionEvent::SecondTrained(report));
                        }
                        (Ok(_), None) => {}
                        (Err(text), _) => events.push(SessionEvent::SecondFailed(text)),
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.second_job = None;
                    events.push(SessionEvent::SecondFailed("The training of the second pass stopped because of an internal error.".into()));
                }
            }
        }
        if let Some(job) = &self.predict_job {
            match job.result.try_recv() {
                Ok(done) => {
                    self.predict_job = None;
                    if done.classifier == self.classifier_version {
                        match done.outcome {
                            Ok(prediction) => events.push(SessionEvent::Predicted { region: done.region, first_only: done.first_only, prediction }),
                            Err(Error::Cancelled) => {}
                            Err(e) => events.push(SessionEvent::PredictFailed(format!("The prediction failed: {e}"))),
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.predict_job = None;
                    let text = "The prediction stopped because of an internal error.";
                    events.push(SessionEvent::PredictFailed(text.into()));
                }
            }
        }
        if let Some(job) = &self.check_job {
            match job.result.try_recv() {
                Ok(done) => {
                    self.check_job = None;
                    events.push(match done {
                        Ok(report) => SessionEvent::Checked(Box::new(report)),
                        Err(text) => SessionEvent::CheckFailed(text),
                    });
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.check_job = None;
                    events.push(SessionEvent::CheckFailed("The check stopped because of an internal error.".into()));
                }
            }
        }
        events
    }

    /// True while there is work or an event that [`poll`](Self::poll) has not given yet.
    pub fn is_busy(&self) -> bool {
        self.train_job.is_some() || self.second_job.is_some() || self.predict_job.is_some() || self.check_job.is_some() || !self.waiting.is_empty()
    }

    /// The newest classifier; name "" and version 0 until stored in the project.
    pub fn classifier(&self) -> Option<&PixelClassifier> {
        self.classifier.as_ref()
    }

    /// Use a classifier loaded from the project. It runs with its own features and the
    /// window of this session. Running work is cancelled.
    pub fn set_classifier(&mut self, c: PixelClassifier) {
        self.forget_classifier();
        self.neighbours = c.neighbours;
        self.classifier = Some(c);
    }

    fn forget_classifier(&mut self) {
        self.classifier = None;
        self.classifier_version += 1;
        self.train_job = None;
        self.second_job = None;
        self.predict_job = None;
        self.check_job = None;
    }
}

/// For every old class, its index in the new list (`None` = removed).
fn new_places(old: &[ClassDef], new: &[ClassDef]) -> Vec<Option<usize>> {
    let mut taken = vec![false; new.len()];
    // Same name: the same class, wherever it is now.
    let mut places: Vec<Option<usize>> = old
        .iter()
        .map(|class| {
            let j = (0..new.len()).find(|&j| !taken[j] && new[j].name == class.name)?;
            taken[j] = true;
            Some(j)
        })
        .collect();
    // Renamed: the list did not get shorter and the old place is free.
    if new.len() >= old.len() {
        for (i, place) in places.iter_mut().enumerate() {
            if place.is_none() && !taken[i] {
                taken[i] = true;
                *place = Some(i);
            }
        }
    }
    places
}

/// The painted voxels of the open scan, for a thread that makes a source of them.
struct OwnSource {
    /// Known rows of the points.
    rows: Option<ScanSamples>,
    source: RowSource,
    points: Vec<([u32; 3], u8)>,
    labels: LabelVolume,
    inside: Option<Arc<BitMask>>,
}

impl OwnSource {
    fn make(self, cancel: &CancelToken) -> Result<SecondSource> {
        let rows = match self.rows {
            Some(rows) => rows,
            None => self.source.rows(&self.points, cancel)?,
        };
        let inside = |[x, y, z]: [u32; 3]| self.inside.as_ref().is_none_or(|m| m.get(x, y, z));
        let painted: Vec<([u32; 3], u8)> = self.labels.labelled().into_iter().filter(|p| usize::from(p.1) < self.source.classes && inside(p.0)).collect();
        cancel.check()?;
        Ok(SecondSource {
            scan: self.source.scan,
            volume: self.source.volume,
            mask: self.inside.clone(),
            context: SecondPass::new_context(self.source.features.neighbourhood),
            features: self.source.features,
            x: rows.x,
            strokes: strokes_of(&self.points, &painted),
            points: self.points,
        })
    }
}

/// What is needed to make the rows of a scan, without the session.
struct RowSource {
    scan: String,
    volume: Volume,
    features: FeatureSet,
    window: IntensityWindow,
    classes: usize,
}

impl RowSource {
    fn rows(&self, points: &[([u32; 3], u8)], cancel: &CancelToken) -> Result<ScanSamples> {
        let positions: Vec<[u32; 3]> = points.iter().map(|p| p.0).collect();
        let x = rvox_features::sample_features(&self.volume, &self.features, self.window, &positions, cancel)?;
        Ok(ScanSamples {
            scan: self.scan.clone(),
            features_key: features_key(&self.features, smallest_voxel_um(&self.volume)),
            classes: self.classes,
            x,
            y: points.iter().map(|p| p.1).collect(),
        })
    }
}

fn failed(e: Error) -> String {
    format!("Training failed: {e}")
}

fn check_failed(e: Error) -> String {
    match e {
        // The words of the check itself.
        Error::Invalid(text) => text,
        e => format!("The check failed: {e}"),
    }
}

/// Join the rows, train the forest and describe the result.
fn fit(
    source: &RowSource,
    classes: Vec<ClassDef>,
    own: ScanSamples,
    others: Vec<ScanSamples>,
    opts: &TrainOptions,
    cancel: &CancelToken,
    start: Instant,
) -> std::result::Result<(PixelClassifier, TrainReport), String> {
    let channels = source.features.channels();
    let count = classes.len();
    let key = features_key(&source.features, smallest_voxel_um(&source.volume));
    let mut scans = Vec::new();
    let mut skipped_scans = Vec::new();
    let mut x = own.x;
    let mut y = own.y;
    if !y.is_empty() {
        scans.push(own.scan);
    }
    for other in others {
        if other.scan == source.scan {
            continue;
        }
        let fits = other.features_key == key
            && other.classes == count
            && other.check().is_ok_and(|n| n == channels || other.is_empty());
        if !fits {
            skipped_scans.push(other.scan);
        } else if !other.is_empty() {
            x.extend_from_slice(&other.x);
            y.extend_from_slice(&other.y);
            scans.push(other.scan);
        }
    }

    let mut samples_per_class = vec![0u64; count];
    for &class in &y {
        if let Some(n) = samples_per_class.get_mut(usize::from(class)) {
            *n += 1;
        }
    }
    if samples_per_class.iter().filter(|&&n| n > 0).count() < 2 {
        return Err("Paint at least two classes.".to_string());
    }

    let set = TrainingSet { num_features: channels, num_classes: count, x, y };
    let trained = rvox_forest::train(&set, opts, cancel).map_err(failed)?;
    let weakest_class = weakest_class(&trained.oob_confusion, count);
    let seconds = start.elapsed().as_secs_f32();
    // The smallest voxel edge of the volume.
    let trained_voxel_um = source.volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min);
    let classifier = PixelClassifier {
        name: String::new(),
        version: 0,
        classes,
        features: source.features.clone(),
        forest: trained.forest,
        trained_voxel_um,
        training: TrainingInfo {
            samples_per_class: samples_per_class.clone(),
            datasets: scans.clone(),
            oob_accuracy: trained.oob_accuracy,
            seconds,
        },
        neighbours: Default::default(),
        second: None,
    };
    let report = TrainReport {
        samples_per_class,
        scans,
        oob_accuracy: trained.oob_accuracy,
        seconds,
        weakest_class,
        skipped_scans,
    };
    Ok((classifier, report))
}

/// The class with the lowest out-of-bag recall; the first one when several are equal.
///
/// Formula: `recall_k = confusion[k][k] / (sum of row k)`, where `confusion[k][j]` counts the
/// voxels of true class `k` that got the answer `j`. In words: of the voxels of a class, the
/// share that was recognised. Example: a row (8, 2, 0) of the first class gives 0.8. A class
/// without any counted voxel is left out.
fn weakest_class(confusion: &[u64], classes: usize) -> Option<usize> {
    let mut worst: Option<(usize, f64)> = None;
    for (k, row) in confusion.chunks_exact(classes.max(1)).enumerate() {
        let total: u64 = row.iter().sum();
        if total == 0 {
            continue;
        }
        let recall = row[k] as f64 / total as f64;
        if worst.is_none_or(|w| recall < w.1) {
            worst = Some((k, recall));
        }
    }
    worst.map(|w| w.0)
}

/// The predictor for this classifier and device, built when the kept one is another. `version`: of
/// the classifier, and whether it is its first pass alone.
fn predictor_for(
    cache: &Mutex<PredictorCache>,
    classifier: &PixelClassifier,
    version: (u64, bool),
    compute: &Compute,
    window: IntensityWindow,
) -> Result<Arc<Predictor>> {
    let (version, place) = (version.0, usize::from(version.1));
    let device = compute.device();
    let mut cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((v, d, p)) = &cache.ready[place]
        && *v == version
        && d.as_ref() == device
    {
        return Ok(p.clone());
    }
    let pipelines = cache.pipelines.as_ref().filter(|(d, _)| Some(d) == device).map(|p| p.1.clone());
    let predictor = Arc::new(Predictor::build(classifier, compute, window, pipelines)?);
    if let (Some(d), Some(p)) = (device, predictor.pipelines()) {
        cache.pipelines = Some((d.clone(), p));
    }
    cache.ready[place] = Some((version, device.cloned(), predictor.clone()));
    Ok(predictor)
}

/// The smallest voxel edge of a volume in micrometres (the scales of the features are in
/// voxels of this size).
fn smallest_voxel_um(volume: &Volume) -> f64 {
    volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classes(names: &[&str]) -> Vec<ClassDef> {
        names.iter().map(|n| ClassDef { name: n.to_string(), color: [0; 3] }).collect()
    }

    #[test]
    fn class_places() {
        let abc = classes(&["a", "b", "c"]);
        // Removed in the middle.
        assert_eq!(new_places(&abc, &classes(&["a", "c"])), [Some(0), None, Some(1)]);
        // Renamed.
        assert_eq!(new_places(&abc, &classes(&["a", "x", "c"])), [Some(0), Some(1), Some(2)]);
        // Added.
        assert_eq!(new_places(&abc, &classes(&["a", "b", "c", "d"])), [Some(0), Some(1), Some(2)]);
        // Removed and added: the old place is taken by a class that moved.
        assert_eq!(new_places(&abc, &classes(&["a", "c", "d"])), [Some(0), None, Some(1)]);
    }

    #[test]
    fn weakest_class_hand_values() {
        // Recalls 0.8, 0.5, none.
        assert_eq!(weakest_class(&[8, 2, 0, 1, 1, 0, 0, 0, 0], 3), Some(1));
        assert_eq!(weakest_class(&[0; 4], 2), None);
    }
}
