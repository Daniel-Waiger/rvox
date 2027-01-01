//! Train a classifier: classes, the brush on the slice, features, training, the prediction overlay.
//!
//! One [`Session`] of `rvox-train` belongs to the loaded volume. The brush paints into its
//! labels. While "Live update" is on (off at the start, the user clicks it), it trains in the
//! background after each stroke; "Train now" trains one time. A trained classifier colours the
//! slices that are on screen. With a project scan loaded, the labels and their feature rows are kept in the
//! project (`labels/<scan>.rvlbl` and `labels/<scan>.samples.json`).

mod brush;
mod changed;
mod check;
mod files;
pub(super) mod grey;
mod overlay;
mod propose;
pub(in crate::app) mod recovery;
pub(super) mod setup;

use super::super::RvoxApp;
use super::{Picture, Step};
use crate::sections::{StepLine, StepState};
use crate::slicetab::{ORTHO_PANES, axis_slot};
pub(in crate::app) use changed::{changed_words, words_of};
use files::{Done, SampleJob, Worker};
use overlay::{Pane, Stored};
use rvox_core::{ClassDef, FeatureSet, IntensityWindow, Neighbours, PixelClassifier, Volume, VoxelBox};
use rvox_measure::{Axis, SliceRef};
use rvox_train::{Compute, OtherScan, ScanSamples, SecondReport, Session, SessionEvent, TrainReport};
use rvox_ui_analysis::{
    BrushTool, ClassView, ClassifierAction, ClassifierState, ClassifierView, FeaturesState, GroupCoverView, PaintIn, RunView, SecondView, TrainingAction, TrainingState, TrainingView,
    check_panel, classifier_panel, features_panel, neighbours_advanced, training_panel,
};
use rvox_ui_help::tip;
use rvox_ui_slice::{Brush, BrushEvent, OverlayLayer, SlicePaint, SliceViewOutput};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A slice must stay this long before a running prediction of another slice is replaced.
const SETTLE: Duration = Duration::from_millis(150);
/// Unsaved strokes are written at the latest after this time.
const AUTOSAVE: Duration = Duration::from_secs(60);
/// A training shorter than this shows no progress row (it would only flicker).
const SHOW_RUN_AFTER: Duration = Duration::from_millis(500);
/// With "Live update" the second pass trains when nothing was painted for this long; the first one
/// trains after each stroke.
const QUIET: Duration = Duration::from_millis(1200);
/// A slice whose two passes take longer than this shows the first pass at once.
const SHOW_FIRST_ABOVE_MS: f32 = 400.0;
/// Range of the brush radius in voxels (the range of the panel).
const BRUSH_RANGE: (f32, f32) = rvox_ui_analysis::classifier::BRUSH_RANGE;

/// Where the labels and samples of the open scan belong in the project.
#[derive(Clone, Debug, PartialEq)]
struct Target {
    scan: String,
    labels: PathBuf,
    samples: PathBuf,
}

/// A prediction that was asked for.
struct Pending {
    slice: SliceRef,
    region: VoxelBox,
    model_rev: u64,
    /// Only the first pass of a classifier that has two.
    first_only: bool,
    started: Instant,
}

/// State of the training screen.
pub(in crate::app) struct Screen {
    session: Option<Session>,
    /// Where the work of the session is saved (None: not a scan of a project, nothing is saved).
    target: Option<Target>,
    /// The labels file of the scan could not be used: it is never written over.
    read_only: bool,
    /// The project of the target is open read-only: nothing of it is written.
    frozen: bool,
    classifier_ui: ClassifierState,
    features_ui: FeaturesState,
    training_ui: TrainingState,
    paint_on: bool,
    /// `mask::Screen::rev` of the mask that the session has; `None`: a new session.
    inside_rev: Option<u64>,
    /// Painted voxels outside the mask, for this state of the labels and of the mask.
    outside: std::cell::Cell<Option<(u64, u64, u64)>>,
    /// Classes and features of the last session, the start of the next one.
    carried: Option<(Vec<ClassDef>, FeatureSet, Neighbours)>,
    /// The classifier of the project that the session has taken: name, version, hash.
    in_use: Option<(String, u32, String)>,
    /// Counters that change when the labels, the colours, the classifier or anything that
    /// goes into a training changes.
    labels_rev: u64,
    /// Completed label edits only, for crash recovery checkpoint scheduling.
    completed_labels_rev: u64,
    colour_rev: u64,
    model_rev: u64,
    input_rev: u64,
    /// `input_rev` of the last training that was started.
    trained_input: u64,
    /// `input_rev` of the training that made the classifier of the session (0: not trained
    /// here, so it is not known which labels it has seen).
    model_input: u64,
    /// The labels folder of the project where strokes were painted that the classifier has
    /// not been trained on. It stays when another scan is opened: the classifier that the
    /// project has does not know them either.
    stale: Option<PathBuf>,
    /// The user stopped a run: ask for no prediction until another slice is on screen.
    held: bool,
    labels_dirty: bool,
    classes_dirty: bool,
    label_baseline: recovery::Baseline,
    samples_dirty: bool,
    failed_samples: BTreeSet<PathBuf>,
    unsaved_since: Instant,
    /// The brush stroke in progress: its slice and its last point.
    stroke: Option<(SliceRef, [f32; 2])>,
    /// The voxels of each class before the stroke, for its line in the run log.
    before_stroke: Vec<u64>,
    panes: [Pane; 3],
    /// Place of the wipe line of each plane, as a fraction of the width of its view.
    wipe: [f32; 3],
    serial: u64,
    /// Start of the training that runs.
    training: Option<Instant>,
    report: Option<TrainReport>,
    /// A training of the second pass is to start; with "Live update" after a pause.
    second_due: bool,
    /// Start of the training of the second pass that runs.
    second_training: Option<Instant>,
    second_report: Option<SecondReport>,
    /// The last change of the painted voxels.
    painted_at: Instant,
    /// Time of the last slice with both passes, in milliseconds.
    second_ms: Option<f32>,
    predicting: Option<Pending>,
    /// Slices whose prediction failed with the classifier of that number.
    failed: Vec<(SliceRef, u64)>,
    /// The slices on screen and since when.
    on_screen: (Vec<SliceRef>, Instant),
    slice_ms: Option<f32>,
    used_gpu: Option<bool>,
    /// Feature rows of the other scans of the project.
    others: Vec<ScanSamples>,
    /// What `others` was read for: project scan and change counter.
    others_for: Option<(Option<Target>, u64)>,
    others_generation: u64,
    /// "Propose classes".
    propose: propose::Propose,
    /// Scores on held-out strokes and on another scan.
    checks: check::Checks,
    /// What the neighbours changed.
    changed: changed::Changed,
    /// Whether the open scan has the grey scale of the training scans.
    pub(super) grey: grey::Grey,
    worker: Worker,
    /// Why the last training or prediction failed, or what was left out.
    message: Option<String>,
    ctx: Option<egui::Context>,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            session: None,
            target: None,
            read_only: false,
            frozen: false,
            classifier_ui: ClassifierState { name: setup::DEFAULT_NAME.into(), ..Default::default() },
            features_ui: setup::default_features_state(1.0),
            training_ui: TrainingState::default(),
            paint_on: false,
            inside_rev: None,
            outside: Default::default(),
            carried: None,
            in_use: None,
            labels_rev: 0,
            completed_labels_rev: 0,
            colour_rev: 0,
            model_rev: 0,
            input_rev: 0,
            trained_input: 0,
            model_input: 0,
            stale: None,
            held: false,
            labels_dirty: false,
            classes_dirty: false,
            label_baseline: Default::default(),
            samples_dirty: false,
            failed_samples: Default::default(),
            unsaved_since: Instant::now(),
            stroke: None,
            before_stroke: Vec::new(),
            panes: Default::default(),
            wipe: [0.5; 3],
            serial: 0,
            training: None,
            report: None,
            second_due: false,
            second_training: None,
            second_report: None,
            painted_at: Instant::now(),
            second_ms: None,
            predicting: None,
            failed: Vec::new(),
            on_screen: (Vec::new(), Instant::now()),
            slice_ms: None,
            used_gpu: None,
            others: Vec::new(),
            others_for: None,
            others_generation: 0,
            propose: Default::default(),
            checks: Default::default(),
            changed: Default::default(),
            grey: Default::default(),
            worker: Worker::default(),
            message: None,
            ctx: None,
        }
    }
}

impl Screen {
    /// What the slice viewer draws over `slice`: label and prediction overlays, and the brush
    /// when painting is on. Empty when there is nothing to draw.
    pub(in crate::app) fn paint(&self, slice: SliceRef) -> SlicePaint<'_> {
        if self.session.is_none() {
            return SlicePaint::default();
        }
        let ui = &self.classifier_ui;
        let pane = &self.panes[axis_slot(slice.axis)];
        // Opacity of the two layers from the one slider `o`: the strokes of the user must
        // stay clearly visible (2 o, at most 1), the prediction lets the data through
        // (0.8 o; uncertainty 1.6 o). Example: o = 0.5 gives labels 1.0, prediction 0.4.
        let o = ui.opacity;
        let above = pane.labels_texture(slice).filter(|_| ui.show_labels).map(|texture| OverlayLayer { texture, opacity: (2.0 * o).min(1.0) });
        let prediction = if ui.show_uncertainty { (1.6 * o).min(1.0) } else { 0.8 * o };
        let groups = self.propose.is_shown();
        let below = if groups {
            // The groups of a proposal take the place of the classes.
            self.propose.texture(slice).map(|texture| OverlayLayer { texture, opacity: 0.8 * o })
        } else {
            let shown = ui.show_prediction || ui.show_uncertainty;
            pane.prediction_texture(slice).filter(|_| shown).map(|texture| OverlayLayer { texture, opacity: prediction })
        };
        let brush = self.paint_on.then(|| Brush { radius: ui.brush_radius, erase: ui.tool == BrushTool::Eraser });
        // The line stays while the prediction of a new slice is on its way.
        let wipe = (ui.wipe && (groups || ui.show_prediction || ui.show_uncertainty)).then(|| self.wipe[axis_slot(slice.axis)]);
        let note = self.note(slice).filter(|_| below.is_some() && !groups);
        let marks = self.tint(slice).filter(|_| !groups);
        SlicePaint { below, marks, above, brush, wipe, note }
    }

    /// Which pass the colours of a slice are of, when that is not the one that the user chose.
    fn note(&self, slice: SliceRef) -> Option<&'static str> {
        let session = self.session.as_ref().filter(|s| s.neighbours().second_pass())?;
        let first = session.second_missing() || self.panes[axis_slot(slice.axis)].stored.as_ref().is_some_and(|p| p.slice == slice && p.first_only);
        let coming = self.second_due || self.second_training.is_some() || !session.second_missing();
        first.then_some(if coming { "First pass. Second pass..." } else { "First pass. The second pass is not trained." })
    }

    /// Why the classifier of the session cannot run over the scan yet: its second pass is not
    /// trained, and without it the classes would not be those that the user asks for.
    pub(in crate::app) fn not_ready(&self) -> Option<&'static str> {
        self.session.as_ref().is_some_and(Session::second_missing).then_some(if self.second_due || self.second_training.is_some() {
            "Wait until the second pass is trained."
        } else {
            "The second pass is not trained. Click Train now, or change Use the neighbours."
        })
    }

    /// The classifier of the session (trained here or loaded from the project), its number (it
    /// changes with every new classifier) and the classes of the session with their colours.
    pub(in crate::app) fn model(&self) -> (Option<&PixelClassifier>, u64, &[ClassDef]) {
        let session = self.session.as_ref();
        (session.and_then(Session::classifier), self.model_rev, session.map_or(&[][..], Session::classes))
    }

    pub(in crate::app) fn is_paint_on(&self) -> bool {
        self.paint_on
    }

    pub(in crate::app) fn is_wipe_on(&self) -> bool {
        self.classifier_ui.wipe
    }

    /// Switch the brush off. A stroke in progress is kept as it is.
    pub(in crate::app) fn paint_off(&mut self) {
        self.paint_on = false;
        self.finish_stroke();
        self.repaint();
    }

    /// Finish the current undo step without switching the brush off.
    pub(in crate::app) fn finish_stroke(&mut self) {
        if let Some((slice, _)) = self.stroke {
            self.brush_events(&[BrushEvent::End], slice);
        }
    }

    pub(in crate::app) fn wipe_off(&mut self) {
        self.classifier_ui.wipe = false;
    }

    pub(in crate::app) fn brush_name(&self) -> &'static str {
        if self.classifier_ui.tool == BrushTool::Eraser { "Eraser" } else { "Brush" }
    }

    /// Nothing is known of a second pass any more, and none is due.
    fn drop_second(&mut self) {
        self.second_due = false;
        self.second_training = None;
        self.second_report = None;
    }

    fn repaint(&self) {
        if let Some(ctx) = &self.ctx {
            ctx.request_repaint();
        }
    }

    /// Forget the session and everything that belongs to it.
    fn close(&mut self) {
        self.session = None;
        self.inside_rev = None;
        self.target = None;
        self.read_only = false;
        self.labels_dirty = false;
        self.classes_dirty = false;
        self.label_baseline = Default::default();
        self.samples_dirty = false;
        self.stroke = None;
        self.panes = Default::default();
        self.training = None;
        self.report = None;
        self.drop_second();
        self.second_ms = None;
        self.predicting = None;
        self.training_ui.live_update = false;
        self.training_ui.score_scan = None;
        self.propose.close();
        self.checks = Default::default();
        self.changed = Default::default();
        self.model_input = 0;
        self.held = false;
        self.failed.clear();
        self.message = None;
        self.in_use = None;
        self.slice_ms = None;
        self.used_gpu = None;
        self.classifier_ui.rename = None;
        self.classifier_ui.confirm_remove = None;
    }

    /// Make the session of a volume. `classifier`: the classifier of the project that is in
    /// use. `target`: where the work of this scan is kept.
    fn open(&mut self, volume: Volume, window: IntensityWindow, classifier: Option<&PixelClassifier>, target: Option<Target>) {
        self.close();
        let voxel = setup::voxel_um(&volume);
        let (classes, features, neighbours) = self
            .carried
            .clone()
            .unwrap_or_else(|| (setup::default_classes(), setup::feature_set(&setup::default_features_state(voxel)), Neighbours::default()));
        let name = target.as_ref().map_or_else(|| volume.meta.name.clone(), |t| t.scan.clone());
        self.features_ui = setup::features_state_of(&features, voxel);
        let mut session = Session::new(&name, volume, classes, features, window);
        session.set_neighbours(neighbours);
        self.session = Some(session);
        self.input_rev += 1;
        if let Some(c) = classifier {
            self.apply_classifier(c);
        }
        self.retarget(target);
        self.remember();
        self.labels_rev += 1;
        self.colour_rev += 1;
    }

    /// Put back labels that were painted on this same data.
    fn restore_labels(&mut self, labels: rvox_labels::LabelVolume) {
        let Some(session) = &mut self.session else { return };
        if session.labels().dims() != labels.dims() || labels.is_empty() {
            return;
        }
        *session.labels_mut() = labels;
        // The same strokes as before: the classifier is as old or as new as it was.
        let stale = self.stale.clone();
        self.labels_changed();
        self.stale = stale;
    }

    /// Save into `target` from now on; take the labels that are already there.
    fn retarget(&mut self, target: Option<Target>) {
        // The work is now for another scan: the user starts live update again.
        if self.training_ui.live_update {
            self.set_live(false);
        }
        let had = self.target.is_some();
        self.target = target;
        self.read_only = false;
        self.label_baseline = Default::default();
        self.forget_checks();
        let Some(session) = &mut self.session else { return };
        if let Some(t) = &self.target {
            // Its rows are those of this scan of the project from now on.
            session.set_scan(&t.scan);
        }
        match &self.target {
            Some(t) if t.labels.is_file() => {
                match session.load_labels_with_checksum(&t.labels) {
                    Ok(checksum) => self.label_baseline.labels = Some(recovery::LabelFile::Present(checksum)),
                    Err(e) => {
                        self.read_only = true;
                        self.message = Some(format!("The stored labels of this scan are not used and not changed, and new strokes are not saved: {e}"));
                    }
                }
                self.labels_dirty = false;
                self.classes_dirty = false;
                self.samples_dirty = false;
            }
            // Another scan of the project without labels: strokes of the scan before do not belong to it.
            Some(_) if had => {
                *session.labels_mut() = rvox_labels::LabelVolume::new(session.volume().dims());
                self.labels_dirty = false;
                self.classes_dirty = false;
                self.samples_dirty = false;
            }
            _ => {}
        }
        if let Some(target) = &self.target
            && self.label_baseline.labels.is_none() && !self.read_only
            && matches!(target.labels.try_exists(), Ok(false))
        {
            self.label_baseline.labels = Some(recovery::LabelFile::Missing);
        }
        self.take_stored_classes();
        let Some(session) = &mut self.session else { return };
        // Stored labels can have more classes than the list: give each a class.
        let highest = session.labels().counts().iter().rposition(|&n| n > 0).map_or(0, |i| i + 1);
        if highest > session.classes().len() {
            let mut classes = session.classes().to_vec();
            while classes.len() < highest {
                classes.push(setup::new_class(&classes));
            }
            session.set_classes(classes);
        }
        self.labels_rev += 1;
        self.input_rev += 1;
        if session.classifier().is_some() {
            // The classifier in use stays; training starts with the next stroke.
            self.trained_input = self.input_rev;
        }
    }

    /// Take the class list of the project of the target: the names and colours of the last
    /// change. It can be newer than those of the classifier in use.
    fn take_stored_classes(&mut self) {
        let (Some(session), Some(target)) = (&mut self.session, &self.target) else { return };
        let path = files::classes_path(&target.labels);
        match files::read_classes(&path) {
            Ok(Some(classes)) => {
                self.label_baseline.classes = Some(recovery::ClassFile::Present(classes.clone()));
                if classes != session.classes() {
                    // Label number k means class k of the stored list: the labels stay as they are.
                    let labels = session.labels().clone();
                    session.set_classes(classes);
                    *session.labels_mut() = labels;
                    self.forget_predictions();
                    self.remember();
                    self.colour_rev += 1;
                }
            }
            Ok(None) if matches!(path.try_exists(), Ok(false)) => self.label_baseline.classes = Some(recovery::ClassFile::Missing),
            Ok(_) => {}
            Err(e) => self.message = Some(format!("The stored class names of the project are not used: {e}")),
        }
    }

    /// Write the class list into the project of the target, at once: it is small, and names
    /// that are only in memory are lost when the program closes.
    fn save_classes(&mut self) {
        self.classes_dirty = true;
        let (Some(session), Some(target), false) = (&self.session, &self.target, self.read_only || self.frozen) else { return };
        self.unsaved_since = Instant::now();
        match files::write_classes(&files::classes_path(&target.labels), session.classes()) {
            Ok(()) => {
                self.label_baseline.classes = Some(recovery::ClassFile::Present(session.classes().to_vec()));
                self.classes_dirty = false;
            }
            Err(e) => self.message = Some(format!("The class names could not be saved: {e}")),
        }
    }

    /// Let the session use a classifier of the project: its classes, features and forest.
    fn apply_classifier(&mut self, classifier: &PixelClassifier) {
        if self.training_ui.live_update {
            self.set_live(false);
        }
        self.model_input = 0;
        let Some(session) = &mut self.session else { return };
        let voxel = setup::voxel_um(session.volume());
        let model = setup::at_voxel_size(classifier, voxel);
        // Labels are class NUMBERS. They are kept as they are: number k means class k of
        // this list. (`set_classes` alone would erase those of a name that is not there.)
        let labels = session.labels().clone();
        session.set_classes(model.classes.clone());
        session.set_features(model.features.clone());
        *session.labels_mut() = labels;
        session.set_classifier(model);
        self.features_ui = setup::features_state_of(session.features(), voxel);
        self.classifier_ui.name = classifier.name.clone();
        self.forget_predictions();
        self.training = None;
        self.report = None;
        self.drop_second();
        self.message = ((classifier.trained_voxel_um / voxel - 1.0).abs() >= 0.01)
            .then(|| format!("The classifier was trained on voxels of {:.3} um; its scales are turned into voxels of {voxel:.3} um.", classifier.trained_voxel_um));
        self.colour_rev += 1;
        self.labels_rev += 1;
        self.trained_input = self.input_rev;
    }

    fn forget_predictions(&mut self) {
        self.changed.forget();
        self.model_rev += 1;
        self.predicting = None;
        self.held = false;
        self.failed.clear();
        for pane in &mut self.panes {
            pane.stored = None;
        }
    }

    /// Train and colour only the voxels of a mask from now on (`None`: all). `rev`: its number.
    fn set_inside(&mut self, mask: Option<Arc<rvox_core::BitMask>>, rev: u64) {
        let first = self.inside_rev.replace(rev).is_none();
        let Some(session) = &mut self.session else { return };
        if first && mask.is_none() {
            return;
        }
        if let Err(e) = session.set_inside(mask) {
            self.message = Some(format!("The mask is not used: {e}"));
            return;
        }
        // The colours of the slices were made for the other voxels.
        self.changed.forget();
        self.predicting = None;
        self.failed.clear();
        for pane in &mut self.panes {
            pane.stored = None;
        }
        self.forget_checks();
        if !session_is_empty(self.session.as_ref()) {
            // Other voxels train now. With live update on this trains again; the stored rows of
            // the scan are written again.
            self.input_rev += 1;
            self.mark_unsaved();
        }
        self.repaint();
    }

    /// Painted voxels outside the mask. Not counted again while a stroke is painted.
    fn painted_outside(&self, rev: u64) -> u64 {
        let known = self.outside.get();
        if let Some((labels, mask, n)) = known
            && mask == rev
            && (labels == self.labels_rev || self.stroke.is_some())
        {
            return n;
        }
        let n = self.session.as_ref().map_or(0, Session::labels_outside);
        self.outside.set(Some((self.labels_rev, rev, n)));
        n
    }

    /// Keep the classes and features for the next session.
    fn remember(&mut self) {
        if let Some(s) = &self.session {
            self.carried = Some((s.classes().to_vec(), s.features().clone(), s.neighbours()));
        }
    }

    fn mark_unsaved(&mut self) {
        if !self.labels_dirty && !self.samples_dirty {
            self.unsaved_since = Instant::now();
        }
        self.samples_dirty = true;
    }

    fn labels_changed(&mut self) {
        self.painted_at = Instant::now();
        self.mark_unsaved();
        self.labels_dirty = true;
        self.labels_rev += 1;
        self.completed_labels_rev += 1;
        self.input_rev += 1;
        if self.session.as_ref().is_some_and(|s| s.classifier().is_some()) {
            self.stale = Some(self.label_folder());
        }
    }

    /// Where the labels of the open scan are kept; empty without a project.
    fn label_folder(&self) -> PathBuf {
        self.target.as_ref().and_then(|t| t.labels.parent()).map(PathBuf::from).unwrap_or_default()
    }

    /// Strokes were painted that the classifier of the session was not trained on.
    fn strokes_not_trained(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.classifier().is_some()) && self.stale.as_ref() == Some(&self.label_folder())
    }

    /// Classes or features changed by the user.
    fn setup_changed(&mut self) {
        self.remember();
        self.save_classes();
        if self.session.as_ref().is_some_and(|s| !s.labels().is_empty()) {
            self.mark_unsaved();
        }
        self.colour_rev += 1;
    }

    /// Write what is not saved. True when a labels file was written.
    fn save(&mut self) -> Result<bool, String> {
        let (Some(session), Some(target), false) = (&self.session, &self.target, self.read_only || self.frozen) else { return Ok(false) };
        // Retry failed writes after the next interval, even if creating the directory failed.
        self.unsaved_since = Instant::now();
        let mut wrote = false;
        if self.labels_dirty {
            if let Some(folder) = target.labels.parent() {
                std::fs::create_dir_all(folder).map_err(|e| format!("The labels could not be saved: {e}"))?;
            }
            let checksum = session.labels().save_with_checksum(&target.labels).map_err(|e| format!("The labels could not be saved: {e}"))?;
            self.label_baseline.labels = Some(recovery::LabelFile::Present(checksum));
            self.labels_dirty = false;
            self.classes_dirty = true;
            wrote = true;
        }
        if self.classes_dirty {
            files::write_classes(&files::classes_path(&target.labels), session.classes())
                .map_err(|e| format!("The class names could not be saved: {e}"))?;
            self.label_baseline.classes = Some(recovery::ClassFile::Present(session.classes().to_vec()));
            self.classes_dirty = false;
        }
        if self.samples_dirty {
            // Without a feature there are no rows to make.
            if session.features().channels() > 0
                && !self.worker.save_samples(SampleJob {
                    scan: target.scan.clone(),
                    volume: session.volume().clone(),
                    classes: session.classes().to_vec(),
                    features: session.features().clone(),
                    window: session.window(),
                    labels: session.labels().clone(),
                    inside: session.inside(),
                    path: target.samples.clone(),
                })
            {
                self.failed_samples.insert(target.samples.clone());
                return Err("The training samples could not be queued for saving.".into());
            }
            self.samples_dirty = false;
        }
        Ok(wrote)
    }

    /// Start a training on the labels of this scan and the rows of the others.
    fn train(&mut self) {
        let Some(session) = &mut self.session else { return };
        session.train(self.others.clone(), Default::default());
        self.training = Some(Instant::now());
        // The second pass follows when this training is done.
        self.second_due = session.neighbours().second_pass();
        self.second_training = None;
        // The session drops a running prediction of the old classifier.
        self.predicting = None;
        self.held = false;
        self.trained_input = self.input_rev;
        self.repaint();
    }

    fn cancel_training(&mut self) {
        let Some(session) = &mut self.session else { return };
        session.cancel();
        self.training = None;
        self.second_due = false;
        self.second_training = None;
        self.predicting = None;
        self.message = Some("Training cancelled.".into());
    }

    /// The training of the second pass is due now: the first pass is trained, and with "Live
    /// update" nothing was painted for a moment.
    fn second_is_due(&self) -> bool {
        self.second_due
            && self.training.is_none()
            && self.stroke.is_none()
            && self.session.as_ref().is_some_and(Session::second_missing)
            && (!self.training_ui.live_update || self.input_rev == self.trained_input && self.painted_at.elapsed() >= QUIET)
    }

    /// Start the training of the second pass. `scans`: the other scans of the project.
    fn train_second(&mut self, scans: Vec<OtherScan>, compute: &Compute) {
        self.second_due = false;
        let Some(session) = &mut self.session else { return };
        session.train_second(scans, Default::default(), compute);
        self.second_training = Some(Instant::now());
        self.repaint();
    }

    /// The "Live update" button. On: training is due at once when the classifier has not seen
    /// the labels. Off: the running training and prediction are cancelled.
    fn set_live(&mut self, on: bool) {
        self.training_ui.live_update = on;
        if on {
            self.held = false;
            if self.model_input != self.input_rev {
                self.trained_input = self.model_input;
            } else {
                self.second_due = self.session.as_ref().is_some_and(Session::second_missing);
            }
        } else {
            self.held = self.training.is_some() || self.predicting.is_some();
            if let Some(session) = &mut self.session {
                session.cancel();
            }
            self.training = None;
            self.second_due = false;
            self.second_training = None;
            self.predicting = None;
        }
        self.repaint();
    }

    /// Train when live update is on and something that goes into a training changed.
    fn train_if_due(&mut self) {
        if !self.training_ui.live_update || self.input_rev == self.trained_input || self.stroke.is_some() || self.worker.is_reading() {
            return;
        }
        if self.session.as_ref().is_some_and(|s| !s.labels().is_empty()) {
            self.train();
        }
    }

    /// Take what the session finished.
    fn receive(&mut self) {
        let Some(session) = &mut self.session else { return };
        let mut checked = Vec::new();
        for event in session.poll() {
            match event {
                SessionEvent::Trained(report) => {
                    self.training = None;
                    self.model_input = self.trained_input;
                    // Strokes painted while it trained are not in it.
                    if self.trained_input == self.input_rev {
                        self.stale = None;
                    }
                    self.model_rev += 1;
                    self.failed.clear();
                    self.message = None;
                    self.report = Some(report);
                    self.second_report = None;
                }
                SessionEvent::TrainFailed(text) => {
                    self.training = None;
                    self.second_due = false;
                    self.message = Some(text);
                }
                SessionEvent::SecondTrained(report) => {
                    self.second_training = None;
                    self.predicting = None;
                    self.failed.clear();
                    // The first pass is the same: its classes stay on screen until those of both
                    // passes are there.
                    for stored in self.panes.iter_mut().filter_map(|p| p.stored.as_mut()).filter(|s| s.model_rev == self.model_rev) {
                        stored.model_rev += 1;
                        stored.first_only = true;
                    }
                    self.model_rev += 1;
                    self.message = None;
                    self.second_report = Some(report);
                }
                SessionEvent::SecondFailed(text) => {
                    self.second_training = None;
                    self.message = Some(text);
                }
                SessionEvent::Predicted { region, first_only, prediction } => {
                    let Some(p) = self.predicting.take_if(|p| p.region == region && p.first_only == first_only) else { continue };
                    // Formula: time = now - time of the request, in milliseconds.
                    let ms = p.started.elapsed().as_secs_f32() * 1000.0;
                    self.slice_ms = Some(ms);
                    if !first_only && session.classifier().is_some_and(|c| c.second_in_use().is_some()) {
                        self.second_ms = Some(ms);
                    }
                    self.used_gpu = Some(prediction.used_gpu);
                    self.serial += 1;
                    self.panes[axis_slot(p.slice.axis)].stored = Some(Stored { slice: p.slice, model_rev: p.model_rev, first_only, serial: self.serial, prediction });
                }
                SessionEvent::PredictFailed(text) => {
                    if let Some(p) = self.predicting.take() {
                        self.failed.push((p.slice, p.model_rev));
                    }
                    self.message = Some(text);
                }
                SessionEvent::Checked(report) => checked.push(Ok(*report)),
                SessionEvent::CheckFailed(text) => checked.push(Err(text)),
            }
        }
        // The session drops this training when the classes, the mask or the features change.
        if self.second_training.is_some() && !self.session.as_ref().is_some_and(Session::is_training_second) {
            self.second_training = None;
        }
        for c in checked {
            match c {
                Ok(report) => self.checked(report),
                Err(text) => self.check_failed(text),
            }
        }
    }

    /// Ask for the prediction of the next slice on screen that has none of this classifier.
    fn predict_next(&mut self, slices: Vec<SliceRef>, compute: impl FnOnce() -> Compute) {
        if self.on_screen.0 != slices {
            self.on_screen = (slices, Instant::now());
            self.held = false;
        }
        let wanted = self.classifier_ui.show_prediction || self.classifier_ui.show_uncertainty || self.wants_changes();
        let Some(session) = &mut self.session else { return };
        if !wanted || self.held || self.training.is_some() || session.classifier().is_none() {
            return;
        }
        let model_rev = self.model_rev;
        let need = self.on_screen.0.iter().copied().find(|&s| {
            let have = self.panes[axis_slot(s.axis)].stored.as_ref().is_some_and(|p| p.slice == s && p.model_rev == model_rev && !p.first_only);
            !have && !self.failed.contains(&(s, model_rev))
        });
        let Some(slice) = need else { return };
        // Two passes take time: something to look at first, on every slice of the screen.
        let slow = self.second_ms.is_none_or(|ms| ms > SHOW_FIRST_ABOVE_MS) && session.classifier().is_some_and(|c| c.second_in_use().is_some());
        let without = self.on_screen.0.iter().copied().find(|&s| {
            !self.failed.contains(&(s, model_rev)) && self.panes[axis_slot(s.axis)].stored.as_ref().is_none_or(|p| p.slice != s || p.model_rev != model_rev)
        });
        let (slice, first_only) = match without {
            Some(s) if slow => (s, true),
            _ => (slice, false),
        };
        if let Some(p) = &self.predicting {
            // One at a time. A slice that was left is replaced once the new one has stayed.
            let still_wanted = p.model_rev == model_rev && self.on_screen.0.contains(&p.slice);
            if still_wanted || self.on_screen.1.elapsed() < SETTLE {
                return;
            }
        }
        let region = brush::slice_region(slice, session.volume().dims());
        if first_only {
            session.predict_first(region, &compute());
        } else {
            session.predict(region, &compute());
        }
        self.predicting = Some(Pending { slice, region, model_rev, first_only, started: Instant::now() });
    }

    /// Apply the brush strokes of the viewer to the slice that it showed.
    fn brush_events(&mut self, events: &[BrushEvent], slice: SliceRef) {
        let radius = self.classifier_ui.brush_radius;
        let ball = self.classifier_ui.paint_in == PaintIn::Ball;
        let erase = self.classifier_ui.tool == BrushTool::Eraser;
        let active = self.classifier_ui.active;
        for event in events {
            let Some(session) = &mut self.session else { return };
            // Label k is class index k - 1; 0 erases.
            let label = if erase { 0 } else { u8::try_from(active + 1).unwrap_or(0) };
            if !erase && active >= session.classes().len() {
                return;
            }
            match event {
                BrushEvent::Begin(p) => {
                    let at = [p.u, p.v];
                    self.before_stroke = session.labels().counts();
                    session.labels_mut().begin_stroke();
                    let changed = brush::paint(session.labels_mut(), slice, &[at], radius, label, ball);
                    self.stroke = Some((slice, at));
                    if changed > 0 {
                        self.labels_rev += 1;
                    }
                }
                BrushEvent::Move(points) => {
                    let Some((on, last)) = self.stroke else { continue };
                    let path: Vec<[f32; 2]> = std::iter::once(last).chain(points.iter().map(|p| [p.u, p.v])).collect();
                    let changed = brush::paint(session.labels_mut(), on, &path, radius, label, ball);
                    self.stroke = Some((on, *path.last().unwrap_or(&last)));
                    if changed > 0 {
                        self.labels_rev += 1;
                    }
                }
                BrushEvent::End => {
                    if let Some((on, _)) = self.stroke.take()
                        && session.labels_mut().end_stroke()
                    {
                        let after = session.labels().counts();
                        let voxels = |c: &[u64]| if erase { c.iter().sum() } else { c.get(active).copied().unwrap_or(0) };
                        let changed = voxels(&after) as i64 - voxels(&self.before_stroke) as i64;
                        let what = match session.classes().get(active).filter(|_| !erase) {
                            Some(c) => format!("class \"{}\"", c.name),
                            None => "eraser".to_string(),
                        };
                        let plane = match on.axis {
                            Axis::Z => "XY",
                            Axis::Y => "XZ",
                            Axis::X => "YZ",
                        };
                        log::info!(target: rvox_session::STEP, "paint stroke: {what}, slice {plane} {}, {changed:+} voxels", on.index);
                        self.labels_changed();
                    }
                }
            }
            self.repaint();
        }
    }

    /// What a button of the classifier panel asked for.
    fn classifier_action(&mut self, action: ClassifierAction) {
        let Some(session) = &mut self.session else { return };
        let mut classes = session.classes().to_vec();
        match action {
            ClassifierAction::AddClass => {
                if classes.len() >= 255 {
                    return;
                }
                classes.push(setup::new_class(&classes));
                self.classifier_ui.active = classes.len() - 1;
                session.set_classes(classes);
                self.training = None;
                self.setup_changed();
            }
            ClassifierAction::RenameClass(i, name) => {
                // Two classes of one name would swap their voxels.
                if classes.iter().enumerate().any(|(k, c)| k != i && c.name == name) {
                    self.message = Some(format!("There is a class \"{name}\" already."));
                    return;
                }
                let Some(class) = classes.get_mut(i) else { return };
                class.name = name;
                session.set_classes(classes);
                self.setup_changed();
            }
            ClassifierAction::RecolorClass(i, color) => {
                let Some(class) = classes.get_mut(i) else { return };
                class.color = color;
                session.set_classes(classes);
                self.setup_changed();
            }
            ClassifierAction::RemoveClass(i) => {
                if i >= classes.len() {
                    return;
                }
                classes.remove(i);
                session.set_classes(classes);
                self.classifier_ui.active = self.classifier_ui.active.min(session.classes().len().saturating_sub(1));
                self.forget_predictions();
                self.forget_checks();
                self.training = None;
                self.report = None;
                self.drop_second();
                self.setup_changed();
                self.labels_changed();
            }
            // The caller opens the window.
            ClassifierAction::Propose => {}
            ClassifierAction::Undo => {
                if session.labels_mut().undo() {
                    self.labels_changed();
                }
            }
            ClassifierAction::Redo => {
                if session.labels_mut().redo() {
                    self.labels_changed();
                }
            }
        }
        self.repaint();
    }

    /// "Use the neighbours" or its radius changed. The trees stay; the classes of the slices and
    /// of the 3-D view are of the setting before. A second pass that is missing trains by itself
    /// only while "Live update" is on.
    fn set_neighbours(&mut self, change: impl FnOnce(&mut Neighbours)) {
        let Some(session) = &mut self.session else { return };
        let mut neighbours = session.neighbours();
        change(&mut neighbours);
        if neighbours == session.neighbours() {
            return;
        }
        session.set_neighbours(neighbours);
        let missing = session.second_missing();
        self.second_due = missing && self.training_ui.live_update || self.training.is_some() && neighbours.second_pass();
        if !neighbours.second_pass() {
            self.second_training = None;
        }
        self.forget_predictions();
        self.remember();
        self.message = None;
        log::info!(target: rvox_session::STEP, "use the neighbours: {}", neighbours.words());
        self.repaint();
    }

    /// The user ticked other features.
    fn set_features(&mut self) {
        let Some(session) = &mut self.session else { return };
        let set = setup::feature_set(&self.features_ui);
        if set == *session.features() {
            return;
        }
        session.set_features(set);
        self.forget_predictions();
        self.forget_checks();
        self.training = None;
        self.report = None;
        self.drop_second();
        self.message = None;
        self.input_rev += 1;
        self.setup_changed();
        self.repaint();
    }

    fn classifier_view(&self) -> ClassifierView {
        let Some(session) = &self.session else { return ClassifierView::default() };
        let counts = session.labels().counts();
        ClassifierView {
            classes: session
                .classes()
                .iter()
                .enumerate()
                .map(|(i, c)| ClassView { name: c.name.clone(), color: c.color, voxels: counts.get(i).copied().unwrap_or(0) })
                .collect(),
            can_undo: session.labels().can_undo(),
            can_redo: session.labels().can_redo(),
        }
    }

    /// The scans whose rows the last training could not use. `name_of`: the name to show for a
    /// scan id (the blind name in a blind project).
    fn skipped_line(&self, name_of: impl Fn(&str) -> String) -> Option<String> {
        let skipped = &self.report.as_ref()?.skipped_scans;
        if skipped.is_empty() {
            let (scan, why) = self.second_report.as_ref()?.skipped_scans.first()?;
            return Some(format!("Not used in the second pass: {} ({why}).", name_of(scan)));
        }
        let names: Vec<String> = skipped.iter().map(|s| name_of(s)).collect();
        Some(format!("Not used: the stored samples of {} (other features or classes). Open and save those scans to use them.", names.join(", ")))
    }

    /// What the Training section shows. `device`: where prediction runs; `next_version`: of
    /// the classifier name in the project (0 without a project).
    fn training_view(&self, device: String, gpu: bool, next_version: u32, groups: Vec<GroupCoverView>) -> TrainingView {
        let Some(session) = &self.session else { return TrainingView::default() };
        let mut view = TrainingView {
            device: if gpu && self.used_gpu == Some(false) { "CPU (the graphics card could not do it)".into() } else { device },
            slice_ms: self.slice_ms,
            next_version,
            groups,
            message: self.message.clone(),
            strokes_not_trained: self.strokes_not_trained(),
            busy: self.training.is_some() || self.second_due || self.second_training.is_some() || self.predicting.is_some() || self.propose.is_colouring(),
            run: self.run_view(session),
            neighbours: session.neighbours().mode,
            radius: session.neighbours().radius,
            suggest_smooth: self.report.is_some() && session.neighbours().is_off(),
            ..Default::default()
        };
        if let Some(c) = session.classifier() {
            view.trained = true;
            view.voxels = c.training.samples_per_class.iter().sum();
            view.scans = c.training.datasets.len() as u32;
            view.seconds = c.training.seconds;
            view.oob_accuracy = c.training.oob_accuracy;
            view.second = SecondView {
                trained: !session.second_missing(),
                coming: self.second_due || self.second_training.is_some(),
                held_out: c.second.as_ref().and_then(|s| s.held_out_accuracy),
                seconds: c.second.as_ref().map_or(0.0, |s| s.seconds),
            };
            // Of the second pass when it is in use.
            let second = self.second_report.as_ref().filter(|_| c.second_in_use().is_some()).map(|r| r.weakest_class);
            view.weakest_class = second.unwrap_or_else(|| self.report.as_ref().and_then(|r| r.weakest_class)).and_then(|k| c.classes.get(k)).map(|k| k.name.clone());
        }
        view
    }

    /// The progress row of a training that takes a while.
    fn run_view(&self, session: &Session) -> Option<RunView> {
        let long = |t: &Instant| t.elapsed() >= SHOW_RUN_AFTER;
        let two = session.neighbours().second_pass();
        if self.training.filter(long).is_some() {
            Some(RunView { label: if two { "Training, first pass..." } else { "Training..." }.into(), fraction: None })
        } else {
            self.second_training.filter(long).map(|_| RunView { label: "Training, second pass...".into(), fraction: session.second_progress() })
        }
    }
}

fn session_is_empty(session: Option<&Session>) -> bool {
    session.is_none_or(|s| s.labels().is_empty())
}

/// The project scan that is loaded, as a place to save to.
fn target_of(app: &RvoxApp) -> Option<Target> {
    let workspace = app.analysis.workspace.as_ref()?;
    let scan = app.analysis.scan.clone()?;
    let store = workspace.store();
    store.dataset(&scan)?;
    let labels = store.labels_path(&scan);
    let samples = labels.with_extension("samples.json");
    Some(Target { scan, labels, samples })
}

/// The name to show for a scan: its blind name in a blind project.
fn display_name(app: &RvoxApp, scan: &str) -> String {
    app.analysis.workspace.as_ref().map_or_else(|| scan.to_string(), |w| w.display_name(scan))
}

/// The classifier in use, as a value to compare.
fn classifier_key(app: &RvoxApp) -> Option<(String, u32, String)> {
    app.analysis.classifier.as_ref().map(|(r, _)| (r.name.clone(), r.version, r.hash.clone()))
}

/// Save the work of the open scan; report a failure in the status bar.
fn save_now(app: &mut RvoxApp) {
    propose::save(app);
    match app.analysis.train.save() {
        Ok(true) => app.analysis.touch(),
        Ok(false) => {}
        Err(e) => app.state.error(super::save_error(app.analysis.blind(), "The training changes could not be saved.", e)),
    }
}

/// Save the painted labels of the open scan now, before its project is closed.
pub(super) fn flush(app: &mut RvoxApp) {
    save_now(app);
}

fn close_target_matches(app: &RvoxApp) -> bool {
    let train = &app.analysis.train;
    !app.state.is_loading()
        && !app.state.preview_only
        && !app.analysis.read_only()
        && !train.read_only
        && !train.frozen
        && train.session.is_some()
        && train.target.is_some()
        && train.target == target_of(app)
}

fn can_retry_samples(train: &Screen) -> bool {
    train.target.as_ref().is_some_and(|target| train.failed_samples.contains(&target.samples))
        && train.session.as_ref().is_some_and(|session| session.features().channels() > 0)
}

fn sample_in_project(path: &Path, workspace: &rvox_workspace::Workspace) -> bool {
    path.parent().and_then(Path::parent) == Some(workspace.store().folder())
}

pub(super) fn close_status(app: &RvoxApp, warnings: &mut Vec<&'static str>) -> (bool, bool) {
    let train = &app.analysis.train;
    let proposals = train.propose.has_unsaved_changes();
    let unsaved = train.labels_dirty || train.classes_dirty || train.samples_dirty || proposals;
    let has_target = close_target_matches(app);
    let writing = train.worker.is_saving();
    let painting = train.stroke.is_some();
    if unsaved {
        warnings.push(if !has_target {
            "Unsaved training changes have no matching writable project scan."
        } else if painting {
            "Finish the training brush stroke before saving its changes."
        } else {
            "Training changes for the open scan are waiting to be saved."
        });
    }
    if writing {
        warnings.push("Training samples are still being written.");
    }
    if app.analysis.workspace.as_ref().is_some_and(|w| train.failed_samples.iter().any(|path| sample_in_project(path, w))) {
        warnings.push(if has_target && can_retry_samples(train) {
            "Saving training samples failed. Save analysis changes can retry samples for the open scan."
        } else {
            "Some training samples could not be saved. Review the training status for the affected scan."
        });
    }
    if train.training.is_some() || train.second_training.is_some() {
        warnings.push("Classifier training is still running.");
    }
    if super::count::classifier_for_count(&app.analysis).is_some_and(|(_, saved)| saved.is_none()) {
        warnings.push("The trained classifier is only in this session. Save it in Train to keep it.");
    }
    let can_save = has_target && !painting && !writing && (unsaved || can_retry_samples(train));
    (can_save, writing || painting)
}

pub(super) fn save_for_close(app: &mut RvoxApp, saved: &mut Vec<&'static str>, errors: &mut Vec<String>) {
    if !close_target_matches(app) || app.analysis.train.stroke.is_some() || app.analysis.train.worker.is_saving() {
        return;
    }
    let blind = app.analysis.blind();
    let train = &mut app.analysis.train;
    if train.propose.has_unsaved_changes() {
        match train.save_proposal() {
            Ok(()) => saved.push("Proposed training groups saved."),
            Err(error) => errors.push(super::save_error(blind, "The proposed groups could not be saved.", error)),
        }
    }
    let retry_samples = can_retry_samples(train);
    train.samples_dirty |= retry_samples;
    let labels = train.labels_dirty;
    let classes = train.classes_dirty || labels;
    if let Err(error) = train.save() {
        errors.push(super::save_error(blind, "The training changes could not be saved.", error));
    }
    let saved_labels = labels && !train.labels_dirty;
    if saved_labels {
        saved.push("Training labels saved.");
    }
    if classes && !train.classes_dirty && !train.labels_dirty {
        saved.push("Training classes saved.");
    }
    if train.worker.is_saving() {
        saved.push("Training sample save started. Check its status before quitting.");
    }
    if saved_labels {
        app.analysis.touch();
    }
}

/// The loaded volume changed.
pub(in crate::app) fn on_volume(app: &mut RvoxApp) {
    save_now(app);
    start_session(app);
}

/// Make the session of the loaded volume (none while there is only the preview).
fn start_session(app: &mut RvoxApp) {
    app.analysis.train.close();
    if app.state.preview_only {
        return;
    }
    let Some(volume) = app.state.volume.clone() else { return };
    let window = setup::feature_window();
    let target = target_of(app);
    app.analysis.train.frozen = app.analysis.read_only();
    let in_use = classifier_key(app);
    let classifier = app.analysis.classifier.as_ref().map(|(_, c)| c);
    app.analysis.train.open(volume, window, classifier, target);
    app.analysis.train.in_use = in_use;
}

/// The project, its loaded scan or the classifier in use changed while the volume stayed.
fn follow_project(app: &mut RvoxApp) {
    // While a scan is loading, the volume on screen is not yet the one of the project scan.
    if app.state.is_loading() {
        return;
    }
    let (Some(session), Some(volume)) = (&app.analysis.train.session, &app.state.volume) else { return };
    // The project screen can set another voxel size on the volume that is loaded. The features
    // count in voxels of that size, so the session is made again; the painted labels stay.
    if session.volume().dims() == volume.dims() && session.volume().spacing_um() != volume.spacing_um() {
        let labels = session.labels().clone();
        let before = app.analysis.train.target.clone();
        save_now(app);
        start_session(app);
        if before.is_none() || before == app.analysis.train.target {
            app.analysis.train.restore_labels(labels);
        }
        return;
    }
    let target = target_of(app);
    let frozen = app.analysis.read_only();
    let moved = target != app.analysis.train.target || frozen != app.analysis.train.frozen;
    if moved {
        // What is not saved belongs to the target of before, with its own mode.
        save_now(app);
    }
    let key = classifier_key(app);
    if key != app.analysis.train.in_use {
        if let Some((_, c)) = &app.analysis.classifier {
            app.analysis.train.apply_classifier(c);
            app.analysis.train.remember();
            // Which strokes that one has seen is not known: no warning.
            app.analysis.train.stale = None;
            // The user took another classifier: its class list is that of the project now.
            if !moved {
                app.analysis.train.save_classes();
            }
        }
        app.analysis.train.in_use = key;
    }
    // After the classifier: the stored names of the new target are newer than its names.
    if moved {
        app.analysis.train.frozen = frozen;
        app.analysis.train.retarget(target);
    }
}

/// Read the rows of the other scans when the project or the scan changed, and take the answers.
fn other_scans(app: &mut RvoxApp) {
    let train = &mut app.analysis.train;
    for done in train.worker.poll() {
        match done {
            Done::Loaded { generation, samples, problems } => {
                if generation != train.others_generation {
                    continue;
                }
                for (scan, error) in problems {
                    let name = app.analysis.workspace.as_ref().map_or_else(|| scan.clone(), |w| w.display_name(&scan));
                    app.state.warn(format!("The stored samples of scan {name} are not used: {error}"));
                }
                if samples != train.others {
                    train.others = samples;
                    // A classifier that was trained here does not know these rows yet.
                    if train.report.is_some() || train.training.is_some() {
                        train.input_rev += 1;
                    }
                }
            }
            Done::Saved { scan, path, result } => {
                if let Err(error) = result {
                    let workspace = app.analysis.workspace.as_ref().filter(|w| sample_in_project(&path, w));
                    let message = match workspace {
                        Some(w) if w.store().project().blind => format!("Training samples for {} could not be saved.", w.display_name(&scan)),
                        Some(w) => format!("Training samples for {} could not be saved. {error}", w.display_name(&scan)),
                        None => "Training samples from an earlier project could not be saved.".into(),
                    };
                    app.state.error(message);
                    train.failed_samples.insert(path);
                } else {
                    train.failed_samples.remove(&path);
                }
            }
        }
    }
    let wanted = Some((train.target.clone(), app.analysis.changes));
    if wanted == train.others_for || train.session.is_none() {
        return;
    }
    train.others_for = wanted;
    train.others_generation += 1;
    let current = train.target.as_ref().map(|t| t.scan.clone());
    let files: Vec<(String, PathBuf)> = app
        .analysis
        .workspace
        .as_ref()
        .map(|w| {
            let store = w.store();
            store
                .project()
                .datasets
                .iter()
                .filter(|d| Some(&d.id) != current.as_ref())
                .map(|d| (d.id.clone(), store.labels_path(&d.id).with_extension("samples.json")))
                .collect()
        })
        .unwrap_or_default();
    train.worker.load_samples(train.others_generation, files);
}

/// Once per frame.
pub(in crate::app) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    app.analysis.train.ctx = Some(ctx.clone());
    follow_project(app);
    let rev = app.analysis.mask.rev();
    if app.analysis.train.inside_rev != Some(rev) && app.analysis.train.session.is_some() {
        let mask = app.analysis.mask.inside();
        app.analysis.train.set_inside(mask, rev);
    }
    other_scans(app);
    app.analysis.train.receive();
    grey::poll(app);
    app.analysis.train.train_if_due();
    if app.analysis.train.second_is_due() {
        let (scans, compute) = (other_scans_to_load(app), super::compute(app));
        app.analysis.train.train_second(scans, &compute);
    }
    propose::poll(app, ctx);
    if app.shows_slices() && !app.analysis.train.propose.is_shown() {
        let slices = if app.slice.is_ortho() { ORTHO_PANES.map(|a| app.slice.slice_of(a)).to_vec() } else { vec![app.slice.slice_ref()] };
        let gpu = super::compute(app);
        app.analysis.train.changed.in_view = app.tab == super::super::Tab::Analysis && app.analysis.step == Step::Check;
        app.analysis.train.predict_next(slices, || gpu);
    }
    if app.analysis.train.poll_changes() {
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    let train = &app.analysis.train;
    if train.target.is_some() && !train.read_only && !train.frozen
        && (train.labels_dirty || train.classes_dirty || train.samples_dirty) && train.stroke.is_none()
    {
        match AUTOSAVE.checked_sub(train.unsaved_since.elapsed()) {
            Some(left) if !left.is_zero() => ctx.request_repaint_after(left),
            _ => save_now(app),
        }
    }
    let train = &app.analysis.train;
    if train.session.as_ref().is_some_and(Session::is_busy) || train.second_due {
        ctx.request_repaint_after(Duration::from_millis(30));
    } else if train.worker.is_reading() || train.worker.is_saving() {
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

/// Why there is nothing to work on, when there is not.
fn missing(app: &RvoxApp) -> Option<&'static str> {
    if app.analysis.train.session.is_some() {
        None
    } else if app.state.volume.is_some() {
        Some("Wait until the full scan is loaded: the low-resolution preview cannot be painted.")
    } else {
        Some("Open a scan first.")
    }
}

/// The step Train.
pub(super) fn step(app: &mut RvoxApp, ui: &mut egui::Ui) {
    if let Some(text) = missing(app) {
        ui.weak(text);
        saved_versions(app, ui);
        return;
    }
    if let Some(step) = app.state.volume.as_ref().map(|v| v.meta.decimation).filter(|&s| s > 1) {
        rvox_ui_help::warn_line(ui, &super::reduced_words(step));
    }
    if app.analysis.picture() == Picture::Volume {
        // The prediction in the 3D view, and the way back to the brush.
        super::predict3d::panel(app, ui);
        ui.separator();
        if tip(ui.button("Back to the slices"), "analysis.picture").clicked() {
            super::steps::look_at(app, Picture::Slices);
        }
        return;
    }
    classes_part(app, ui);
    ui.separator();
    training_part(app, ui);
    if tip(ui.button("Show in 3D"), "predict.show").clicked() {
        super::steps::look_at(app, Picture::Volume);
        super::predict3d::show(app, ui.ctx());
    }
    saved_versions(app, ui);
    rvox_ui_help::advanced(ui, "train", |ui| {
        rvox_ui_analysis::classifier_advanced(ui, &mut app.analysis.train.classifier_ui);
        ui.separator();
        tip(ui.label(egui::RichText::new("Features").strong()), "train.features");
        features_part(app, ui);
        ui.separator();
        let view = view_of(app);
        let action = neighbours_advanced(ui, &view);
        act(app, action);
    });
}

/// The stored versions of the classifiers of the project.
fn saved_versions(app: &mut RvoxApp, ui: &mut egui::Ui) {
    if app.analysis.has_project() {
        ui.separator();
        tip(ui.label(egui::RichText::new("Saved versions").strong()), "project.classifier");
        super::project::classifier_part(app, ui);
    }
}

/// The step Check.
pub(super) fn check_step(app: &mut RvoxApp, ui: &mut egui::Ui) {
    if let Some(text) = missing(app) {
        ui.weak(text);
        return;
    }
    let view = view_of(app);
    let action = check_panel(ui, &view, &mut app.analysis.train.training_ui);
    act(app, action);
}

/// "particles v2 \u{b7} 4 classes", or that the classifier is not saved.
fn classifier_line(classifier: &PixelClassifier, saved: Option<&rvox_core::ClassifierRef>) -> String {
    let n = classifier.classes.len();
    let classes = format!("{n} {}", if n == 1 { "class" } else { "classes" });
    let smoothed = match (classifier.neighbours.second_pass(), classifier.neighbours.smoothing() > 0) {
        (false, false) => "",
        (false, true) => " \u{b7} smoothed",
        (true, false) => " \u{b7} second pass",
        (true, true) => " \u{b7} second pass, smoothed",
    };
    match saved {
        Some(r) => format!("{} v{} \u{b7} {classes}{smoothed}", r.name, r.version),
        None => format!("trained, not saved \u{b7} {classes}{smoothed}"),
    }
}

pub(super) fn step_state(app: &RvoxApp) -> StepState {
    let train = &app.analysis.train;
    if train.training.is_some() {
        return StepState { todo: "training".into(), ..Default::default() };
    }
    if train.second_training.is_some() {
        return StepState { todo: "training the second pass".into(), ..Default::default() };
    }
    let Some((c, saved)) = super::count::classifier_for_count(&app.analysis) else {
        let painted = train.session.as_ref().is_some_and(|s| !s.labels().is_empty());
        return StepState { todo: if painted { "painted, not trained" } else { "not trained" }.into(), ..Default::default() };
    };
    let mut lines = vec![StepLine { text: classifier_line(c, saved), warn: false }];
    if train.session.as_ref().is_some_and(Session::second_missing) && !train.second_due {
        lines.push(StepLine { text: "The second pass is not trained.".into(), warn: true });
    }
    if train.strokes_not_trained() && !train.training_ui.live_update {
        lines.push(StepLine { text: "The latest strokes are not in it.".into(), warn: true });
    }
    StepState { lines, todo: String::new() }
}

pub(super) fn check_state(app: &RvoxApp) -> StepState {
    let train = &app.analysis.train;
    let mut lines: Vec<StepLine> = Vec::new();
    // Behind the first number: what it does not know, "97 % right · 31 % changed, not checked".
    let mut changed = train.changed_line(app.slice.slice_ref());
    for r in train.check_view(|id| display_name(app, id)).results {
        if let Some(a) = r.accuracy {
            let (more, warn) = changed.take().map(|(words, warn)| (format!(" \u{b7} {words}"), warn)).unwrap_or_default();
            // Formula: percent = share of right answers * 100, rounded.
            let score = format!("{:.0} % right{more}", a * 100.0);
            // The line is cut at the edge of the panel: the words of the warning must fit, so they stand
            // without the title.
            lines.push(StepLine { text: if warn { score } else { format!("{}: {score}", r.title) }, warn });
        }
    }
    if train.grey.warning.is_some() {
        lines.push(StepLine { text: "The grey values differ from the training scans.".into(), warn: true });
    }
    StepState { lines, todo: "not checked".into() }
}

fn classes_part(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let frozen = app.analysis.read_only();
    let saved = if app.analysis.workspace.is_none() {
        Some("No project is open: labels and classifier are not saved.")
    } else if frozen {
        Some("The project is open read-only: you cannot paint, and nothing is saved.")
    } else if app.analysis.train.target.is_none() {
        Some("This data is not a scan of the project: its labels are not saved.")
    } else {
        None
    };
    let train = &mut app.analysis.train;
    // Painted voxels would be lost: the brush stays off.
    train.paint_on &= !frozen;
    tip(ui.label(egui::RichText::new("Classes").strong()), "train.classifier");
    let view = train.classifier_view();
    if let Some(action) = classifier_panel(ui, &view, &mut train.classifier_ui, &mut train.paint_on) {
        // Removing a class renumbers the labels: they are written with the new list at once.
        let renumbers = matches!(action, ClassifierAction::RemoveClass(_));
        let proposes = action == ClassifierAction::Propose;
        train.classifier_action(action);
        if renumbers {
            save_now(app);
        }
        if proposes {
            propose::open(app);
        }
    }
    // The tint of the step Check stays on for the brush: here is its switch.
    if app.analysis.train.changed.show
        && let Some(view) = app.analysis.train.changed_view(app.slice.slice_ref())
        && let Some(action) = rvox_ui_analysis::changed_switch(ui, &view)
    {
        changed::act(app, action);
    }
    if let Some(text) = saved {
        ui.add(egui::Label::new(egui::RichText::new(text).weak().small()).wrap());
    }
}

fn features_part(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let train = &mut app.analysis.train;
    if let Some(session) = &train.session {
        train.features_ui.voxel_um = setup::voxel_um(session.volume());
    }
    if features_panel(ui, &mut train.features_ui) {
        train.set_features();
    }
    if train.session.as_ref().is_some_and(|s| old_large_scales(s.features())) {
        rvox_ui_analysis::features::older_version_note(ui);
    }
}

/// The set has a large scale that an older version computes on the full volume.
fn old_large_scales(set: &FeatureSet) -> bool {
    set.version < rvox_core::FEATURE_VERSION && set.features.iter().any(|f| f.reduction(rvox_core::FEATURE_VERSION) > 1)
}

/// Which levels of the factor in use gave labels. Hidden in a blind project.
fn group_cover(app: &RvoxApp) -> Vec<GroupCoverView> {
    let Some(workspace) = &app.analysis.workspace else { return Vec::new() };
    let Some(classifier) = app.analysis.train.session.as_ref().and_then(Session::classifier) else { return Vec::new() };
    let store = workspace.store();
    if store.project().blind {
        return Vec::new();
    }
    store
        .groups(&app.analysis.factor)
        .into_iter()
        .filter(|(level, _)| !level.is_empty())
        .map(|(name, scans)| GroupCoverView { covered: scans.iter().any(|s| classifier.training.datasets.contains(s)), name })
        .collect()
}

/// The name under which "Save as new version" stores.
fn save_name(app: &RvoxApp) -> String {
    let typed = app.analysis.train.classifier_ui.name.trim();
    if !typed.is_empty() {
        typed.to_string()
    } else {
        app.analysis.classifier_name().unwrap_or(setup::DEFAULT_NAME).to_string()
    }
}

/// What the training part and the step Check show.
fn view_of(app: &RvoxApp) -> TrainingView {
    let compute = super::compute(app);
    let next_version =
        app.analysis.workspace.as_ref().map_or(0, |w| w.store().latest_classifier(&save_name(app)).map_or(1, |c| c.version.saturating_add(1)));
    let mut view = app.analysis.train.training_view(compute.describe(), compute.is_gpu(), next_version, group_cover(app));
    view.accent = crate::sections::color_of("Train");
    view.inside = app.analysis.mask.in_words().map(|(words, on)| rvox_ui_analysis::InsideView {
        on,
        mask: words.to_string(),
        outside: if on { app.analysis.train.painted_outside(app.analysis.mask.rev()) } else { 0 },
    });
    view.check = app.analysis.train.check_view(|id| display_name(app, id));
    view.check.changed = app.analysis.train.changed_view(app.slice.slice_ref());
    view.grey_warning = app.analysis.train.grey.warning.clone();
    view.grey_note = app.analysis.train.grey.note.clone();
    if view.message.is_none() {
        view.message = app.analysis.train.skipped_line(|id| display_name(app, id));
    }
    view
}

fn training_part(app: &mut RvoxApp, ui: &mut egui::Ui) {
    tip(ui.label(egui::RichText::new("Training").strong()), "train.training");
    let view = view_of(app);
    let action = training_panel(ui, &view, &mut app.analysis.train.training_ui);
    act(app, action);
}

fn act(app: &mut RvoxApp, action: Option<TrainingAction>) {
    match action {
        Some(TrainingAction::LiveUpdate(on)) => app.analysis.train.set_live(on),
        Some(TrainingAction::TrainNow) => app.analysis.train.train(),
        Some(TrainingAction::Cancel) => app.analysis.train.cancel_training(),
        // The whole scan is run by the step Count.
        Some(TrainingAction::Predict) => {
            super::steps::open(app, Step::Count);
            app.state.info("To run the whole scan, click \"Count from the classifier result\".");
        }
        Some(TrainingAction::SaveVersion) => save_version(app),
        Some(TrainingAction::Neighbours(mode)) => app.analysis.train.set_neighbours(|n| n.mode = mode),
        Some(TrainingAction::SmoothRadius(radius)) => app.analysis.train.set_neighbours(|n| n.radius = radius),
        Some(TrainingAction::CheckStrokes) => {
            let (scans, compute) = (other_scans_to_load(app), super::compute(app));
            app.analysis.train.start_stroke_check(scans, &compute);
        }
        Some(TrainingAction::ScoreScan) => {
            let scan = app.analysis.train.training_ui.score_scan.clone();
            let labels = scan.as_ref().zip(app.analysis.workspace.as_ref()).map(|(s, w)| w.store().labels_path(s));
            if let (Some(scan), Some(labels)) = (scan, labels) {
                let (scans, compute) = (other_scans_to_load(app), super::compute(app));
                app.analysis.train.start_scan_check(&scan, labels, scans, &compute);
            }
        }
        Some(TrainingAction::OnlyInside(on)) => app.analysis.mask.set_only_inside(on),
        Some(TrainingAction::CancelCheck) => app.analysis.train.cancel_check(),
        Some(TrainingAction::Changed(action)) => changed::act(app, action),
        None => {}
    }
}

/// The other scans of the project that have painted voxels, and how each is loaded for a score or
/// a second pass: as "Run on all" does, with the mask of the project when the training is inside a
/// mask. Nothing is loaded here.
fn other_scans_to_load(app: &mut RvoxApp) -> Vec<OtherScan> {
    let train = &app.analysis.train;
    let inside = train.session.as_ref().is_some_and(|s| s.inside().is_some());
    let scans: Vec<String> = train.others.iter().filter(|o| !o.is_empty()).map(|o| o.scan.clone()).collect();
    if scans.is_empty() {
        return Vec::new();
    }
    let mut load = app.state.effective_load_options();
    load.preview = false;
    let cache = if load.use_cache { app.state.ensure_cache() } else { None };
    let Some(workspace) = app.analysis.workspace.as_ref() else { return Vec::new() };
    let store = workspace.store();
    let rule = store.project().mask.map(|m| m.for_scan()).filter(|_| inside);
    scans
        .into_iter()
        .filter_map(|scan| {
            let source = store.dataset_path(&scan)?;
            let voxel_um = store.dataset(&scan).filter(|_| workspace.voxel_size_known(&scan)).map(|d| d.voxel_um);
            let key = format!("{} {voxel_um:?} {} {load:?}", source.display(), rule.as_ref().map(|r| r.text()).unwrap_or_default());
            let (load, cache, rule) = (load.clone(), cache.clone(), rule);
            let load: rvox_train::LoadScan =
                Arc::new(move |cancel: &rvox_core::CancelToken| super::batch::load_scan(source.clone(), &load, cache.as_deref(), voxel_um, rule.as_ref(), cancel));
            Some(OtherScan { labels: store.labels_path(&scan), scan, key, load })
        })
        .collect()
}

/// The status line after a save, and whether it is a warning.
fn saved_line(name: &str, version: u32, stale: bool) -> (String, bool) {
    let mut line = format!("Classifier \"{name}\" saved as version {version}.");
    if stale {
        line.push_str(" It does not include the latest strokes.");
    }
    (line, stale)
}

/// Store the classifier of the session in the project as the next version of its name.
fn save_version(app: &mut RvoxApp) {
    if let Some(why) = app.analysis.train.not_ready() {
        app.state.warn(why);
        return;
    }
    let Some(mut model) = app.analysis.train.session.as_ref().and_then(Session::classifier).cloned() else { return };
    let name = save_name(app);
    if app.analysis.workspace.is_none() {
        app.state.info("Open a project to save the classifier.");
        return;
    }
    // The choice of the class to count goes with the classifier when it gets another name.
    let carried = app
        .analysis
        .chosen_class(&model.name)
        .filter(|_| app.analysis.chosen_class(&name).is_none())
        .map(str::to_string);
    model.name = name.clone();
    let Some(workspace) = app.analysis.workspace.as_mut() else { return };
    let stored = workspace.store_mut().add_classifier(&model).and_then(|r| workspace.save().map(|()| r));
    let reference = match stored {
        Ok(r) => r,
        Err(e) => {
            app.state.error(format!("The classifier could not be saved: {e}"));
            return;
        }
    };
    if let Some(class) = carried
        && let Err(e) = app.analysis.choose_class(&name, &class)
    {
        app.state.warn(format!("The class to count could not be kept in the project: {e}"));
    }
    model.version = reference.version;
    let (line, warn) = saved_line(&reference.name, reference.version, app.analysis.train.strokes_not_trained());
    if warn {
        app.state.warn(line);
    } else {
        app.state.info(line);
    }
    app.analysis.train.classifier_ui.name = reference.name.clone();
    app.analysis.classifier = Some((reference, model));
    // The session has this forest already.
    app.analysis.train.in_use = classifier_key(app);
    app.analysis.touch();
    let train = &mut app.analysis.train;
    if train.session.as_ref().is_some_and(|s| !s.labels().is_empty()) {
        train.labels_dirty = true;
        train.samples_dirty = true;
    }
    save_now(app);
}

/// Before a slice is shown: make or refresh the overlay textures of this slice.
pub(in crate::app) fn prepare_slice(app: &mut RvoxApp, ctx: &egui::Context, volume: &Volume, slice: SliceRef) {
    let train = &mut app.analysis.train;
    let Some(session) = train.session.as_ref().filter(|s| s.volume().dims() == volume.dims()) else { return };
    let plane = axis_slot(slice.axis);
    let pane = &mut train.panes[plane];
    pane.refresh_labels(ctx, plane, slice, session.labels(), session.classes(), (train.labels_rev, train.colour_rev));
    pane.refresh_prediction(ctx, plane, slice, session.classes(), train.classifier_ui.show_uncertainty, train.colour_rev);
    train.prepare_groups(ctx, slice);
    train.prepare_tint(ctx, slice);
}

/// After a slice was shown: apply brush strokes, the class keys and the brush size change.
/// `out` is what the viewer reported for `slice` (the slice BEFORE `out.slice_delta` is applied).
pub(in crate::app) fn after_slice(app: &mut RvoxApp, out: &SliceViewOutput, _volume: &Volume, slice: SliceRef) {
    let train = &mut app.analysis.train;
    let Some(session) = &train.session else { return };
    if let Some(key) = out.class_key
        && (1..=session.classes().len()).contains(&usize::from(key))
    {
        train.classifier_ui.active = usize::from(key) - 1;
        train.repaint();
    }
    if out.brush_radius_delta != 0 {
        let radius = train.classifier_ui.brush_radius + out.brush_radius_delta as f32;
        train.classifier_ui.brush_radius = radius.clamp(BRUSH_RANGE.0, BRUSH_RANGE.1);
        train.repaint();
    }
    if let Some(f) = out.wipe {
        train.wipe[axis_slot(slice.axis)] = f;
        train.repaint();
    }
    train.brush_events(&out.brush_events, slice);
}

/// Dialogs.
pub(in crate::app) fn windows(app: &mut RvoxApp, ctx: &egui::Context) {
    propose::window(app, ctx);
}

/// The program closes.
pub(in crate::app) fn on_exit(app: &mut RvoxApp) {
    if let (Some(target), Some(workspace)) = (&app.analysis.train.target, app.analysis.workspace.as_mut())
        && sample_in_project(&target.samples, workspace)
        && !workspace.store().is_read_only()
    {
        match workspace.store_mut().refresh_lock() {
            Ok(()) => save_now(app),
            Err(_) => log::error!("Could not verify the project lock for training before quitting."),
        }
    }
    if !app.analysis.train.worker.finish().is_empty() {
        log::error!("Some training samples could not be saved before quitting.");
    }
}

#[cfg(test)]
mod tests;
