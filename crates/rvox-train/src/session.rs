//! One open scan of the training screen.

use crate::compute::Compute;
use crate::predictor::{Prediction, Predictor};
use crate::samples::{ScanSamples, features_key};
use rvox_core::{
    CancelToken, ClassDef, Error, FeatureSet, IntensityWindow, PixelClassifier, Result, TrainingInfo, Volume, VoxelBox,
};
use rvox_features_gpu::GpuFeatures;
use rvox_forest::{TrainOptions, TrainingSet};
use rvox_labels::LabelVolume;
use std::path::Path;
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

/// What finished since the last [`Session::poll`].
#[derive(Debug)]
pub enum SessionEvent {
    Trained(TrainReport),
    TrainFailed(String),
    Predicted { region: VoxelBox, prediction: Prediction },
    PredictFailed(String),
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

/// What the training thread sends back.
struct Trained {
    /// The rows of this scan and the version of the labels they were made from.
    own: Option<(u64, ScanSamples)>,
    outcome: std::result::Result<(PixelClassifier, TrainReport), String>,
}

struct Predicted {
    /// Version of the classifier that was used.
    classifier: u64,
    region: VoxelBox,
    outcome: Result<Prediction>,
}

/// The predictor of the newest classifier, kept between calls.
#[derive(Default)]
struct PredictorCache {
    ready: Option<(u64, Option<wgpu::Device>, Arc<Predictor>)>,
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
    /// Goes up whenever the rows of this scan may have changed.
    version: u64,
    rows: Option<(u64, ScanSamples)>,
    classifier: Option<PixelClassifier>,
    /// Goes up whenever the classifier changes.
    classifier_version: u64,
    train_job: Option<Job<Trained>>,
    predict_job: Option<Job<Predicted>>,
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
            version: 0,
            rows: None,
            classifier: None,
            classifier_version: 0,
            train_job: None,
            predict_job: None,
            waiting: Vec::new(),
            predictors: Arc::default(),
        }
    }

    pub fn scan(&self) -> &str {
        &self.scan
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
        if moved {
            self.move_labels(&places);
            self.forget_classifier();
        } else if classes.len() != self.classes.len() {
            // New classes at the end: a running training does not know them.
            self.train_job = None;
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
        let labels = LabelVolume::load(path)?;
        if labels.dims() != self.volume.dims() {
            return Err(Error::invalid(format!(
                "the labels are for a volume of {:?} voxels, this scan has {:?}",
                labels.dims().as_array(),
                self.volume.dims().as_array()
            )));
        }
        self.labels = labels;
        self.version += 1;
        Ok(())
    }

    pub fn save_labels(&self, path: &Path) -> Result<()> {
        self.labels.save(path)
    }

    /// The labelled voxels that training uses, at most 20 000 of each class.
    fn points(&self) -> Vec<([u32; 3], u8)> {
        let mut points = self.labels.sample(MAX_PER_CLASS, SAMPLE_SEED);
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

        let source = RowSource {
            scan: self.scan.clone(),
            volume: self.volume.clone(),
            features: self.features.clone(),
            window: self.window,
            classes: self.classes.len(),
        };
        let classes = self.classes.clone();
        let version = self.version;
        let known = self.rows.as_ref().filter(|r| r.0 == version).map(|r| r.1.clone());
        let points = if known.is_some() { Vec::new() } else { self.points() };

        let cancel = CancelToken::new();
        let stop = cancel.clone();
        let (send, result) = channel();
        let spawned = std::thread::Builder::new().name("rvox-train".into()).spawn(move || {
            let start = Instant::now();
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
            // The session may be gone or may have started a newer run.
            let _ = send.send(Trained { own, outcome });
        });
        match spawned {
            Ok(_) => self.train_job = Some(Job { cancel, result }),
            Err(e) => self.waiting.push(SessionEvent::TrainFailed(format!("Training could not start: {e}"))),
        }
    }

    /// Stop the running training and prediction. Their results are dropped, so the classifier,
    /// the labels and the features stay as they are.
    pub fn cancel(&mut self) {
        // Dropping a job cancels it and closes the channel of its result.
        self.train_job = None;
        self.predict_job = None;
        self.waiting.clear();
    }

    /// Classify `region` in a background thread with the newest classifier. A newer call
    /// cancels an older one. The part of `region` outside the volume is left out.
    pub fn predict(&mut self, region: VoxelBox, compute: &Compute) {
        self.predict_job = None;
        let fail = |s: &mut Self, text: &str| s.waiting.push(SessionEvent::PredictFailed(text.to_string()));
        let Some(classifier) = self.classifier.clone() else {
            return fail(self, "Train a classifier first.");
        };
        let region = region.intersect(&VoxelBox::of_dims(self.volume.dims()));
        if region.is_empty() {
            return fail(self, "The region is outside the scan.");
        }

        let volume = self.volume.clone();
        let window = self.window;
        let compute = compute.clone();
        let predictors = self.predictors.clone();
        let version = self.classifier_version;

        let cancel = CancelToken::new();
        let stop = cancel.clone();
        let (send, result) = channel();
        let spawned = std::thread::Builder::new().name("rvox-predict".into()).spawn(move || {
            let outcome = predictor_for(&predictors, &classifier, version, &compute, window)
                .and_then(|p| p.classify(&volume, region, &stop));
            let _ = send.send(Predicted { classifier: version, region, outcome });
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
        if let Some(job) = &self.predict_job {
            match job.result.try_recv() {
                Ok(done) => {
                    self.predict_job = None;
                    if done.classifier == self.classifier_version {
                        match done.outcome {
                            Ok(prediction) => events.push(SessionEvent::Predicted { region: done.region, prediction }),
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
        events
    }

    /// True while there is work or an event that [`poll`](Self::poll) has not given yet.
    pub fn is_busy(&self) -> bool {
        self.train_job.is_some() || self.predict_job.is_some() || !self.waiting.is_empty()
    }

    /// The newest classifier; name "" and version 0 until stored in the project.
    pub fn classifier(&self) -> Option<&PixelClassifier> {
        self.classifier.as_ref()
    }

    /// Use a classifier loaded from the project. It runs with its own features and the
    /// window of this session. Running work is cancelled.
    pub fn set_classifier(&mut self, c: PixelClassifier) {
        self.forget_classifier();
        self.classifier = Some(c);
    }

    fn forget_classifier(&mut self) {
        self.classifier = None;
        self.classifier_version += 1;
        self.train_job = None;
        self.predict_job = None;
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

/// The predictor for this classifier and device, built when the kept one is another.
fn predictor_for(
    cache: &Mutex<PredictorCache>,
    classifier: &PixelClassifier,
    version: u64,
    compute: &Compute,
    window: IntensityWindow,
) -> Result<Arc<Predictor>> {
    let device = compute.device();
    let mut cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((v, d, p)) = &cache.ready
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
    cache.ready = Some((version, device.cloned(), predictor.clone()));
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
