//! "Run on all" of the step All scans: count the scans of the project one after the other.
//!
//! The window asks first ([`open`], [`windows`]). Then ONE thread takes scan after scan: load,
//! give every voxel a class, make the objects. It holds one scan at a time and never sees the
//! workspace: it gets plain data ([`Plan`]) and sends back one table for each scan. The window
//! thread stores each table in the project as "Save result" does ([`poll`]), so a run that is
//! stopped keeps every finished scan.
//!
//! When the project has the rule of a mask, the mask of each scan is made after the scan is loaded,
//! and only its voxels get a class. Without a classifier in use the objects of the mask are counted.
//!
//! A scan is loaded with the load options of the window, as when it is opened by hand, but
//! without the small preview. The voxel size is the one of the project.

use super::super::RvoxApp;
use super::count::job::{self, CountInput, CountProgress};
use super::project;
use super::train::grey;
use rvox_cache::Cache;
use rvox_core::{BitMask, CancelToken, ClassifierRef, Decimation, LoadOptions, PixelClassifier, Progress, ReviewStatus, ThresholdRule};
use rvox_count::{CountSettings, Method, ObjectTable};
use rvox_loader::LoadSource;
use rvox_project::{MASK_NAME, ResultStatus};
use rvox_train::Compute;
use rvox_ui_analysis::{
    RunAllAction, RunAllState, RunAllView, RunProgressAction, RunProgressView, RunView, run_all_dialog, run_all_progress,
};
use rvox_workspace::Workspace;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

const NO_PROJECT: &str = "Run on all needs an open project.";
const NO_CLASSIFIER: &str = "Run on all needs a saved classifier in use, or a mask. Train a classifier in step 2, Train, and save it, choose one of the saved versions there, or click Use as mask in step 1.";
const NO_SIZE: &str = "Run on all needs the smallest object of the project, so that every scan is counted with the same size limits. Set it in the line Project.";
const NO_CLASS: &str = "Run on all: the class to count is not in the classifier. Choose it in step 4, Count.";
const COUNT_RUNS: &str = "Wait until the count of the open scan has ended.";

// ------------------------------------------------------------------ plain data

/// Why a scan was not counted.
#[derive(Clone, Debug, PartialEq)]
struct Failure {
    /// Names no file, so it can be shown in a blind project too.
    what: &'static str,
    /// The message of the program; it can name files.
    detail: String,
}

impl Failure {
    fn new(what: &'static str, detail: impl std::fmt::Display) -> Self {
        Self { what, detail: detail.to_string() }
    }
}

/// One scan of a run.
struct Item {
    scan: String,
    source: PathBuf,
    /// Voxel size of the scan from the project, micrometres; None when it is not known.
    voxel_um: Option<[f64; 3]>,
    /// Where the label file of the result goes.
    labels: Result<PathBuf, Failure>,
}

/// Everything the thread needs. No workspace and nothing of the window.
struct Plan {
    items: Vec<Item>,
    /// `None`: the objects of the mask are counted.
    classifier: Option<PixelClassifier>,
    /// The rule of the mask that each scan gets: only its voxels get a class.
    mask: Option<ThresholdRule>,
    /// The same for every scan.
    settings: CountSettings,
    load: LoadOptions,
    cache: Option<Arc<Cache>>,
    compute: Compute,
}

/// A scan that the thread has counted.
struct Counted {
    /// The label file, still under a name of its own next to its final place.
    labels: PathBuf,
    table: ObjectTable,
    /// The load step: 1 is full resolution.
    step: u32,
    /// The grey levels of the scan (None: a region of interest).
    grey: Option<rvox_train::GreyProfile>,
}

/// The scan in work, for the progress bar.
#[derive(Clone, Default)]
struct Now {
    index: usize,
    load: Progress,
    loaded: Arc<AtomicBool>,
    count: CountProgress,
}

/// Index of the scan in the plan, and what came out.
type Report = (usize, Result<Counted, Failure>);

/// What a run has done so far.
#[derive(Clone, Debug, Default, PartialEq)]
struct Tally {
    total: usize,
    /// The name of the class that the run counts.
    class: String,
    /// Scans whose result is stored.
    counted: usize,
    /// Scan id and reason.
    failed: Vec<(String, Failure)>,
    /// Scan id and load step of the scans that were counted at reduced resolution.
    reduced: Vec<(String, u32)>,
    /// The user stopped the run.
    stopped: bool,
    /// Scan id and words of the scans whose grey scale is not the one of the training scans.
    grey: Vec<(String, String)>,
}

impl Tally {
    /// "3 of 12 scans".
    fn counted_of_total(&self) -> String {
        format!("{} of {} {}", self.counted, self.total, if self.total == 1 { "scan" } else { "scans" })
    }

    /// The line about the end of a run, with the names that `name` gives for the scan ids.
    fn summary(&self, name: &dyn Fn(&str) -> String) -> String {
        let mut text = format!("Counted {}.", self.counted_of_total());
        if !self.class.is_empty() {
            text.push_str(&format!(" Counted class: \"{}\".", self.class));
        }
        if !self.grey.is_empty() {
            text.push_str(&format!(" {} with other grey values than the training scans.", self.grey.len()));
        }
        if !self.failed.is_empty() {
            let names: Vec<String> = self.failed.iter().map(|(id, _)| name(id)).collect();
            text.push_str(&format!(" {} failed: {}.", self.failed.len(), names.join(", ")));
        }
        if self.stopped {
            text = format!("Run on all was stopped. {text}");
        } else if self.counted + self.failed.len() < self.total {
            text = format!("Run on all ended with an error. {text}");
        }
        text
    }

    /// One line for each scan that needs a word. In a blind project the message of the program
    /// is left out: the path of a file can tell the group.
    fn lines(&self, name: &dyn Fn(&str) -> String, blind: bool) -> Vec<String> {
        let failed = self.failed.iter().map(|(id, f)| {
            if blind || f.detail.is_empty() {
                format!("{}: {}.", name(id), f.what)
            } else {
                format!("{}: {} ({}).", name(id), f.what, f.detail.trim_end_matches('.'))
            }
        });
        let reduced = self.reduced.iter().map(|(id, step)| format!("{}: counted at load step {step}, so at reduced resolution.", name(id)));
        let grey = self.grey.iter().map(|(id, words)| format!("{}: {words}. Check its count.", name(id)));
        failed.chain(reduced).chain(grey).collect()
    }
}

/// One scan of the project, as far as the choice of a run needs it.
#[derive(Clone, Debug, PartialEq)]
struct ScanState {
    id: String,
    /// The newest result of the classifier in use is current (as the Compare tab says it).
    current: bool,
    /// A person decided something in that result.
    reviewed: bool,
}

/// The scans of the project in the order of the table.
fn scan_states(w: &Workspace, classifier: &str, rules_text: &str) -> Vec<ScanState> {
    w.rows(Some(classifier), rules_text)
        .into_iter()
        .map(|r| ScanState {
            // A result whose files cannot be read is not one that can be used.
            current: r.result == ResultStatus::Current && r.summary.is_some(),
            reviewed: r.review != ReviewStatus::NotStarted,
            id: r.id,
        })
        .collect()
}

/// The scans that a run counts.
fn choose(scans: &[ScanState], only_without_current: bool) -> Vec<String> {
    scans.iter().filter(|s| !(only_without_current && s.current)).map(|s| s.id.clone()).collect()
}

/// The count settings of a run: the ones in force, else made from the smallest object of the
/// project and the voxel size of its first scan. The classes follow the classifier, as they do
/// when one scan is counted. None without a smallest object.
fn run_settings(
    in_force: Option<CountSettings>,
    diameter_um: Option<f64>,
    voxel_um: Option<f64>,
    classes: (u8, Option<u8>),
) -> Option<CountSettings> {
    let mut s = match in_force {
        Some(s) => s,
        None => project::default_settings(diameter_um?, voxel_um?, classes),
    };
    (s.particle_class, s.specimen_class) = classes;
    // Without a specimen class the surface rule cannot act; the stored settings then say so.
    if s.specimen_class.is_none() {
        s.shell_um = None;
    }
    Some(s)
}

/// The scans whose grey levels differ from the references, with words for each.
fn grey_lines(scans: &[(String, rvox_train::GreyProfile)], references: &[rvox_train::GreyProfile]) -> Vec<(String, String)> {
    scans
        .iter()
        .filter_map(|(id, profile)| {
            let d = rvox_train::grey_difference(profile, references).filter(|d| d.differs())?;
            let how = if d.shift > rvox_train::GREY_LIMIT {
                format!("its grey values differ from the training scans by {} of their contrast", grey::percent(d.shift))
            } else {
                "its scanner log gives another grey window than the training scans".to_string()
            };
            Some((id.clone(), how))
        })
        .collect()
}

/// The lines of the confirm window about the grey scales: (name, stored levels) of each scan.
fn grey_notes(scans: &[(String, Option<rvox_train::GreyProfile>)], references: &[rvox_train::GreyProfile]) -> Vec<String> {
    let mut notes = Vec::new();
    if references.is_empty() {
        return notes;
    }
    let differing: Vec<&str> = scans
        .iter()
        .filter(|(_, p)| p.is_some_and(|p| rvox_train::grey_difference(&p, references).is_some_and(|d| d.differs())))
        .map(|(name, _)| name.as_str())
        .collect();
    if !differing.is_empty() {
        notes.push(format!(
            "Grey values unlike those of the training scans: {}. Their counts can be wrong.",
            differing.join(", ")
        ));
    }
    let unknown = scans.iter().filter(|(_, p)| p.is_none()).count();
    if unknown > 0 {
        let (s, have) = if unknown == 1 { ("scan", "has") } else { ("scans", "have") };
        notes.push(format!("{unknown} {s} {have} not been checked for grey values yet: the run checks each one."));
    }
    notes
}

// ------------------------------------------------------------------ the thread

/// Why a scan gave no table.
enum Stop {
    Cancelled,
    Failed(Failure),
}

fn stop(cancel: &CancelToken, what: &'static str, e: rvox_core::Error) -> Stop {
    if cancel.is_cancelled() || matches!(e, rvox_core::Error::Cancelled) {
        Stop::Cancelled
    } else {
        Stop::Failed(Failure::new(what, e))
    }
}

/// A name next to `labels` that no other run uses. The stored label file is replaced only when
/// the whole count of the scan is done, so a stopped run leaves the old result as it was.
fn side_file(labels: &Path) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    labels.with_file_name(format!("labels-run{}-{}.rvseg", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)))
}

/// A scan of the project as the window would open it: loaded, with the voxel size of the
/// project and its mask, and its grey levels. An error comes with what could not be done.
type Loaded = (rvox_core::Volume, Option<Arc<BitMask>>, Option<rvox_train::GreyProfile>);
type LoadError = (&'static str, rvox_core::Error);

#[allow(clippy::too_many_arguments)]
fn load_parts(
    source: LoadSource,
    load: &LoadOptions,
    cache: Option<&Cache>,
    voxel_um: Option<[f64; 3]>,
    rule: Option<&ThresholdRule>,
    cancel: &CancelToken,
    progress: &Progress,
    loaded_now: &AtomicBool,
) -> Result<Loaded, LoadError> {
    let loaded = rvox_loader::load_blocking(&source, load, cache, cancel, progress, &mut |_, _| {})
        .map_err(|e| ("the scan cannot be loaded", e))?;
    loaded_now.store(true, Ordering::Relaxed);
    let grey = grey::of_volume(&loaded.volume, &loaded.histogram);
    let mut volume = loaded.volume;
    // The voxel size of the project, as the window sets it on an open scan.
    if let Some(voxel) = voxel_um {
        let voxel = project::loaded_voxel_um(voxel, volume.meta.decimation);
        volume.set_spacing_um(voxel).map_err(|e| ("the voxel size of the project cannot be used", e))?;
        volume.meta.spacing_known = true;
    }
    let mask = match rule {
        Some(rule) => {
            let built = rvox_proc::build_mask(&volume, rule, Some(&loaded.histogram), cancel, &|_| {})
                .map_err(|e| ("the mask cannot be made", e))?;
            if let Some(why) = built.plain_because {
                // The plain threshold would give another count than the rule says.
                return Err(("the clean-up of the mask was not possible", rvox_core::Error::other(why)));
            }
            Some(Arc::new(built.outcome.mask))
        }
        None => None,
    };
    Ok((volume, mask, grey))
}

/// A scan and its mask, for a score or a second pass that needs the voxels around the painted ones.
pub(super) fn load_scan(
    source: PathBuf,
    load: &LoadOptions,
    cache: Option<&Cache>,
    voxel_um: Option<[f64; 3]>,
    rule: Option<&ThresholdRule>,
    cancel: &CancelToken,
) -> rvox_core::Result<(rvox_core::Volume, Option<BitMask>)> {
    let source = LoadSource::Path(source);
    let (volume, mask, _) =
        load_parts(source, load, cache, voxel_um, rule, cancel, &Progress::default(), &AtomicBool::new(false)).map_err(|(_, e)| e)?;
    Ok((volume, mask.map(Arc::unwrap_or_clone)))
}

fn count_one(plan: &Plan, item: &Item, cancel: &CancelToken, now: &Now) -> Result<Counted, Stop> {
    let labels = item.labels.clone().map_err(Stop::Failed)?;
    if !item.source.exists() {
        let why = Failure::new("its files are not where the project expects them", item.source.display());
        return Err(Stop::Failed(why));
    }
    let source = LoadSource::Path(item.source.clone());
    let load = load_parts(source, &plan.load, plan.cache.as_deref(), item.voxel_um, plan.mask.as_ref(), cancel, &now.load, &now.loaded);
    let (volume, mask, grey) = load.map_err(|(what, e)| stop(cancel, what, e))?;
    let step = volume.meta.decimation.max(1);
    let side = side_file(&labels);
    let input = CountInput {
        volume,
        classifier: plan.classifier.clone().map(|c| (c, plan.compute.clone())),
        mask,
        labels: side.clone(),
        settings: Some(plan.settings),
        surface: plan.settings.shell_um.map(|um| (um, plan.settings.shell_side)),
        diameter_um: None,
        split: plan.settings.split.is_some(),
        classes: (plan.settings.particle_class, plan.settings.specimen_class),
    };
    match job::run_count(input, cancel, &now.count) {
        Ok(out) => Ok(Counted { labels: side, table: out.result.table, step, grey }),
        Err(e) => {
            let _ = std::fs::remove_file(&side);
            Err(stop(cancel, "the count failed", e))
        }
    }
}

/// Count the scans of the plan, one after the other. A scan that fails does not stop the run;
/// `cancel` does.
fn work(plan: &Plan, cancel: &CancelToken, shared: &Mutex<Now>, mut report: impl FnMut(Report)) {
    for (index, item) in plan.items.iter().enumerate() {
        if cancel.is_cancelled() {
            return;
        }
        let now = Now { index, ..Default::default() };
        *shared.lock().unwrap_or_else(PoisonError::into_inner) = now.clone();
        let done = catch_unwind(AssertUnwindSafe(|| count_one(plan, item, cancel, &now)))
            .unwrap_or_else(|_| Err(Stop::Failed(Failure::new("the count failed", "internal error"))));
        match done {
            Ok(counted) => report((index, Ok(counted))),
            Err(Stop::Failed(why)) => report((index, Err(why))),
            Err(Stop::Cancelled) => return,
        }
    }
}

// ------------------------------------------------------------------ the window thread

/// The plain data of the chosen scans. The result folder of each is made here, because only
/// this thread has the project.
fn prepare(w: &mut Workspace, scans: &[String], method: &Method, rules_text: &str) -> Vec<Item> {
    scans
        .iter()
        .map(|id| {
            let source = w.store().dataset_path(id).unwrap_or_default();
            let voxel_um = w.store().dataset(id).filter(|_| w.voxel_size_known(id)).map(|d| d.voxel_um);
            let store = w.store_mut();
            let begun = match method {
                Method::Classifier(c) => store.begin_result(id, c, rules_text),
                _ => store.begin_mask_result(id, rules_text),
            };
            let labels = begun
                .and_then(|r| store.resolve_file(&r.labels_file))
                .map_err(|e| Failure::new("the result folder cannot be made", e));
            Item { scan: id.clone(), source, voxel_um, labels }
        })
        .collect()
}

/// Store one counted scan as "Save result" does: the label file at its place, the table as the
/// result of the classifier or of the mask, and the project file. `mask`: the text of the rule of
/// the mask, empty without one.
fn store(
    w: &mut Workspace,
    scan: &str,
    labels: &Path,
    method: &Method,
    (settings, mask): (&CountSettings, &str),
    counted: &Counted,
) -> Result<(), Failure> {
    let failed = |e: String| Failure::new("the result cannot be saved", e);
    let moved = match w.store().dataset(scan) {
        None => Err(Failure::new("the scan is not in the project any more", "")),
        Some(_) => std::fs::rename(&counted.labels, labels).map_err(|e| failed(format!("{}: {e}", labels.display()))),
    };
    if let Err(why) = moved {
        let _ = std::fs::remove_file(&counted.labels);
        return Err(why);
    }
    rvox_count::save_result_in_mask(w.store_mut(), scan, method, settings, mask, &counted.table).map_err(|e| failed(e.to_string()))?;
    w.save().map_err(|e| failed(format!("could not save the project: {e}")))
}

/// A run that is going.
struct Run {
    /// Project folder that the run belongs to.
    folder: PathBuf,
    method: Method,
    settings: CountSettings,
    /// The text of the rule of the mask; empty without one.
    mask: String,
    /// Scan id and final label file, in the order of the plan.
    scans: Vec<(String, Option<PathBuf>)>,
    rx: Receiver<Report>,
    cancel: CancelToken,
    now: Arc<Mutex<Now>>,
    thread: Option<JoinHandle<()>>,
    /// The scan that the table marks as running.
    marked: Option<usize>,
    tally: Tally,
    /// The scans that the classifier learned from, to compare the grey values with.
    datasets: Vec<String>,
    /// Scan id and grey levels of the counted scans.
    greys: Vec<(String, rvox_train::GreyProfile)>,
}

impl Run {
    fn now(&self) -> Now {
        self.now.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Take the results that the thread sends without storing them.
    fn throw_away(&self) {
        for (_, result) in self.rx.try_iter() {
            if let Ok(counted) = result {
                let _ = std::fs::remove_file(counted.labels);
            }
        }
    }
}

struct Dialog {
    folder: PathBuf,
    /// `Analysis::changes` when the view was made.
    changes: u64,
    state: RunAllState,
    view: RunAllView,
}

/// State of "Run on all".
#[derive(Default)]
pub(super) struct Screen {
    dialog: Option<Dialog>,
    run: Option<Run>,
    /// How the last run ended, with its project folder, until the user closes it.
    last: Option<(PathBuf, Tally)>,
}

impl Screen {
    pub(super) fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    /// "scan 3 of 12" while a run goes on.
    pub(super) fn place(&self) -> Option<String> {
        let run = self.run.as_ref()?;
        Some(format!("running, scan {} of {}", run.now().index + 1, run.tally.total))
    }

    pub(super) fn is_running(&self) -> bool {
        self.run.is_some()
    }

    /// The scan that is being counted now.
    pub(super) fn running_scan(&self) -> Option<&str> {
        let run = self.run.as_ref()?;
        run.scans.get(run.now().index).map(|(id, _)| id.as_str())
    }
}

/// What a run needs, when it can start now.
struct Ready {
    folder: PathBuf,
    /// The classifier in use; `None`: the objects of the mask are counted.
    classifier: Option<(ClassifierRef, PixelClassifier)>,
    /// The rule of the mask of the project.
    mask: Option<ThresholdRule>,
    settings: CountSettings,
}

impl Ready {
    /// The name of the results that the run makes.
    fn name(&self) -> &str {
        self.classifier.as_ref().map_or(MASK_NAME, |(c, _)| c.name.as_str())
    }

    fn method(&self) -> Method {
        self.classifier.as_ref().map_or(Method::Mask, |(c, _)| Method::Classifier(c.clone()))
    }

    fn mask_text(&self) -> String {
        self.mask.map(|m| m.text()).unwrap_or_default()
    }

    /// The counting settings and the mask, to compare stored results with.
    fn text(&self) -> String {
        rvox_project::with_mask(&self.settings.text(), &self.mask_text())
    }
}

fn ready(app: &RvoxApp) -> Result<Ready, &'static str> {
    let w = app.analysis.workspace.as_ref().ok_or(NO_PROJECT)?;
    let p = w.store().project();
    let mask = p.mask.map(|m| m.for_scan());
    let stored = |c: &ClassifierRef| p.classifiers.iter().any(|k| k.name == c.name && k.version == c.version && k.hash == c.hash);
    let classifier = app.analysis.classifier.as_ref().filter(|(c, _)| stored(c)).cloned();
    if classifier.is_none() && mask.is_none() {
        return Err(NO_CLASSIFIER);
    }
    if job::count_running() {
        return Err(COUNT_RUNS);
    }
    let voxel = p.datasets.first().map(|d| d.voxel_um.into_iter().fold(f64::INFINITY, f64::min));
    let classes = match &classifier {
        Some((_, model)) => super::class_indices(&model.classes, app.analysis.chosen_class(&model.name)).map_err(|_| NO_CLASS)?,
        None => (0, None),
    };
    let settings = run_settings(app.analysis.settings, p.target.map(|t| t.diameter_um), voxel, classes).ok_or(NO_SIZE)?;
    Ok(Ready { folder: w.store().folder().to_path_buf(), classifier, mask, settings })
}

fn class_name(model: &PixelClassifier, class: u8) -> String {
    model.classes.get(usize::from(class)).map_or_else(String::new, |c| c.name.clone())
}

/// What the confirm window shows.
fn dialog_view(app: &RvoxApp, ready: &Ready) -> RunAllView {
    let Some(w) = app.analysis.workspace.as_ref() else { return RunAllView::default() };
    let scans = scan_states(w, ready.name(), &ready.text());
    let open = scans.iter().find(|s| Some(&s.id) == app.analysis.scan.as_ref());
    let mut notes = Vec::new();
    let drafts = w.store().project().datasets.iter().filter(|d| w.store().draft_count(&d.id).is_some()).count();
    if drafts > 0 {
        notes.push(format!("{drafts} scan(s) have a draft count. The run does not change drafts: such a scan still shows its draft until you discard it."));
    }
    if let Some(rule) = &ready.mask {
        let what = if ready.classifier.is_some() { "Only inside the mask of the project" } else { "The mask of the project" };
        notes.push(format!("{what}: {}. It is made for each scan.", rule.words()));
    }
    if let Some((c, _)) = &ready.classifier
        && let Some(latest) = w.store().latest_classifier(&c.name).filter(|l| l.version > c.version) {
        notes.push(format!("Version {} of this classifier is not the newest ({}): the new results show as older.", c.version, latest.version));
    }
    if app.state.settings.load_options.roi.is_some() {
        notes.push("A region of interest is set in Load options: only that part of each scan is counted.".to_string());
    }
    if let Decimation::Fixed(step @ 2..) = app.state.settings.load_options.decimation {
        notes.push(format!("Load options are set to step {step}: the scans are counted at reduced resolution."));
    }
    if let Some(n) = ready.classifier.as_ref().map(|(_, m)| m.neighbours).filter(|n| !n.is_off()) {
        notes.push(format!("Use the neighbours: the results are made {}.", n.words()));
    }
    let trained_on = ready.classifier.as_ref().map(|(_, m)| m.training.datasets.as_slice()).unwrap_or_default();
    let references = grey::references(w, trained_on);
    notes.extend(grey_notes(
        &scans.iter().map(|s| (w.display_name(&s.id), grey::load(w, &s.id))).collect::<Vec<_>>(),
        &references,
    ));
    let count = |f: &dyn Fn(&ScanState) -> bool| scans.iter().filter(|s| f(s)).count() as u32;
    RunAllView {
        classifier: ready.classifier.as_ref().map_or_else(String::new, |(c, model)| {
            format!("{} v{}, class \"{}\"", c.name, c.version, class_name(model, ready.settings.particle_class))
        }),
        all: scans.len() as u32,
        without_current: count(&|s| !s.current),
        reviewed_all: count(&|s| s.reviewed),
        reviewed_without_current: count(&|s| s.reviewed && !s.current),
        open_in_all: open.is_some(),
        open_in_without_current: open.is_some_and(|s| !s.current),
        notes,
    }
}

/// "Run on all..." was clicked: show the confirm window, or say why a run cannot start.
pub(super) fn open(app: &mut RvoxApp) {
    if app.analysis.batch.is_running() {
        return;
    }
    if app.analysis.read_only() {
        app.state.info("Run on all stores results: the project is open read-only.");
        return;
    }
    match ready(app) {
        Ok(r) => {
            let view = dialog_view(app, &r);
            let changes = app.analysis.changes;
            app.analysis.batch.dialog = Some(Dialog { folder: r.folder, changes, state: RunAllState::default(), view });
        }
        Err(why) => app.state.info(why),
    }
}

/// The confirm window.
pub(super) fn windows(app: &mut RvoxApp, ctx: &egui::Context) {
    let Some(dialog) = &app.analysis.batch.dialog else { return };
    // The project changed while the window was open: the numbers are made again.
    if dialog.changes != app.analysis.changes {
        match ready(app) {
            Ok(r) => {
                let view = dialog_view(app, &r);
                let changes = app.analysis.changes;
                if let Some(d) = app.analysis.batch.dialog.as_mut() {
                    (d.view, d.changes) = (view, changes);
                }
            }
            Err(why) => {
                app.analysis.batch.dialog = None;
                app.state.info(why);
            }
        }
    }
    let Some(dialog) = app.analysis.batch.dialog.as_mut() else { return };
    match run_all_dialog(ctx, &dialog.view, &mut dialog.state) {
        Some(RunAllAction::Run) => {
            let only = dialog.state.only_without_current;
            app.analysis.batch.dialog = None;
            start(app, ctx, only);
        }
        Some(RunAllAction::Cancel) => app.analysis.batch.dialog = None,
        None => {}
    }
}

fn start(app: &mut RvoxApp, ctx: &egui::Context, only_without_current: bool) {
    let r = match ready(app) {
        Ok(r) => r,
        Err(why) => {
            app.state.info(why);
            return;
        }
    };
    // The settings of the run are the ones in force from now on, so that its results show as
    // current.
    if app.analysis.settings != Some(r.settings) {
        app.analysis.settings = Some(r.settings);
        app.analysis.touch();
    }
    let mut class = String::new();
    if let Some((_, model)) = &r.classifier {
        class = class_name(model, r.settings.particle_class);
        if let Err(e) = app.analysis.choose_class(&model.name, &class) {
            app.state.warn(format!("The class to count could not be kept in the project: {e}"));
        }
    }
    let mut load = app.state.effective_load_options();
    load.preview = false;
    let cache = if load.use_cache { app.state.ensure_cache() } else { None };
    let compute = super::compute(app);
    let (text, method, mask) = (r.text(), r.method(), r.mask_text());
    let datasets = r.classifier.as_ref().map(|(_, m)| m.training.datasets.clone()).unwrap_or_default();
    let Some(w) = app.analysis.workspace.as_mut() else { return };
    let chosen = choose(&scan_states(w, r.name(), &text), only_without_current);
    if chosen.is_empty() {
        app.state.info("Run on all: there is nothing to count, every scan has a current result.");
        return;
    }
    let items = prepare(w, &chosen, &method, &text);
    let scans: Vec<(String, Option<PathBuf>)> = items.iter().map(|i| (i.scan.clone(), i.labels.clone().ok())).collect();
    let total = items.len();
    let name = r.classifier.as_ref().map_or_else(|| "the mask".to_string(), |(c, _)| format!("{} v{}", c.name, c.version));
    let plan = Plan { items, classifier: r.classifier.map(|(_, m)| m), mask: r.mask, settings: r.settings, load, cache, compute };
    let (tx, rx) = channel();
    let cancel = CancelToken::new();
    let now = Arc::new(Mutex::new(Now::default()));
    let (stop, shared, repaint) = (cancel.clone(), now.clone(), ctx.clone());
    let thread = std::thread::Builder::new().name("rvox-run-all".into()).spawn(move || {
        let job = rvox_session::Job::start(format!("run on all, {} scan(s)", plan.items.len()));
        work(&plan, &stop, &shared, |report| {
            // The window no longer listens (the project was closed): the file is of no use.
            if let Err(e) = tx.send(report)
                && let (_, Ok(counted)) = e.0
            {
                let _ = std::fs::remove_file(counted.labels);
            }
            repaint.request_repaint();
        });
        job.ok(if stop.is_cancelled() { "cancelled" } else { "finished" });
        // Dropping the sender tells the window that the run is over.
        drop(tx);
        repaint.request_repaint();
    });
    let thread = match thread {
        Ok(t) => t,
        Err(e) => {
            app.state.error(format!("Run on all could not start: {e}"));
            return;
        }
    };
    app.analysis.batch.last = None;
    app.analysis.batch.run = Some(Run {
        folder: r.folder,
        method,
        settings: r.settings,
        mask,
        scans,
        rx,
        cancel,
        now,
        thread: Some(thread),
        marked: None,
        tally: Tally { total, class, ..Default::default() },
        datasets,
        greys: Vec::new(),
    });
    app.analysis.touch();
    app.state.info(format!("Run on all: counting {total} {} with {name} ...", if total == 1 { "scan" } else { "scans" }));
}

/// Store what the thread sent. True when the open scan got a new result.
fn take(app: &mut RvoxApp, (index, result): Report) -> bool {
    let a = &mut app.analysis;
    let (Some(run), Some(w)) = (a.batch.run.as_mut(), a.workspace.as_mut()) else { return false };
    let Some((scan, labels)) = run.scans.get(index).cloned() else { return false };
    let stored = result.and_then(|counted| {
        // A scan without a label path fails before it is counted.
        let labels = labels.ok_or_else(|| Failure::new("the result folder cannot be made", ""))?;
        let stored = store(w, &scan, &labels, &run.method, (&run.settings, &run.mask), &counted).map(|()| counted.step);
        if let Some(profile) = counted.grey {
            if let Err(e) = grey::keep(w, &scan, profile) {
                log::warn!("Run on all: {e}");
            }
            run.greys.push((scan.clone(), profile));
        }
        stored
    });
    match stored {
        Ok(step) => {
            run.tally.counted += 1;
            if step > 1 {
                run.tally.reduced.push((scan.clone(), step));
            }
            a.touch();
            a.scan.as_ref() == Some(&scan)
        }
        Err(why) => {
            log::warn!("Run on all, scan {scan}: {}: {}", why.what, why.detail);
            run.tally.failed.push((scan, why));
            false
        }
    }
}

/// The Count section of the open scan reads the stored result again.
fn reread_open_scan(app: &mut RvoxApp, ctx: &egui::Context) {
    // It drops its tables (also picks that are not saved) ...
    super::count::on_volume(app);
    // ... and it reads the stored result when the scan that it saw last changes. So it gets one
    // call in which no scan of the project is open.
    let scan = app.analysis.scan.take();
    super::count::poll(app, ctx);
    app.analysis.scan = scan;
}

/// Another project is open, or none: what belongs to the old one goes away.
fn forget_other_project(app: &mut RvoxApp) {
    let folder = app.analysis.workspace.as_ref().map(|w| w.store().folder().to_path_buf());
    let other = |f: &Path| folder.as_deref() != Some(f);
    let batch = &mut app.analysis.batch;
    if batch.dialog.as_ref().is_some_and(|d| other(&d.folder)) {
        batch.dialog = None;
    }
    if batch.last.as_ref().is_some_and(|(f, _)| other(f)) {
        batch.last = None;
    }
    if batch.run.as_ref().is_some_and(|r| other(&r.folder))
        && let Some(run) = batch.run.take()
    {
        run.cancel.cancel();
        run.throw_away();
        app.state.warn("Run on all stopped: the project was closed. The scans that were finished are stored.");
    }
}

/// Once per frame.
pub(super) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    forget_other_project(app);
    let Some(run) = app.analysis.batch.run.as_ref() else { return };
    let mut reports = Vec::new();
    let over = loop {
        match run.rx.try_recv() {
            Ok(r) => reports.push(r),
            Err(TryRecvError::Empty) => break false,
            Err(TryRecvError::Disconnected) => break true,
        }
    };
    let mut open_changed = false;
    for r in reports {
        open_changed |= take(app, r);
    }
    if open_changed {
        reread_open_scan(app, ctx);
    }
    if over {
        finish(app);
        return;
    }
    // The table and the tree are made again when another scan is in work.
    if let Some(run) = app.analysis.batch.run.as_mut() {
        let index = run.now().index;
        if run.marked != Some(index) {
            run.marked = Some(index);
            app.analysis.touch();
        }
    }
    ctx.request_repaint_after(Duration::from_millis(100));
}

/// The thread has ended.
fn finish(app: &mut RvoxApp) {
    let Some(mut run) = app.analysis.batch.run.take() else { return };
    if let Some(t) = run.thread.take() {
        let _ = t.join();
    }
    let mut tally = run.tally;
    tally.stopped = run.cancel.is_cancelled() && tally.counted + tally.failed.len() < tally.total;
    app.analysis.touch();
    let Some(w) = app.analysis.workspace.as_ref() else { return };
    // Compared at the end: then every counted scan of the classifier has its levels stored.
    tally.grey = grey_lines(&run.greys, &grey::references(w, &run.datasets));
    let text = tally.summary(&|id| w.display_name(id));
    if (tally.counted < tally.total && !tally.stopped) || !tally.grey.is_empty() {
        app.state.warn(text);
    } else {
        app.state.info(text);
    }
    app.analysis.batch.last = Some((run.folder, tally));
}

/// What the progress area shows.
fn progress_view(app: &RvoxApp) -> Option<RunProgressView> {
    let w = app.analysis.workspace.as_ref()?;
    let blind = w.store().project().blind;
    let name = |id: &str| w.display_name(id);
    let batch = &app.analysis.batch;
    let Some(run) = &batch.run else {
        let (_, tally) = batch.last.as_ref()?;
        return Some(RunProgressView { title: tally.summary(&name), run: None, lines: tally.lines(&name, blind) });
    };
    let now = run.now();
    let scan = run.scans.get(now.index).map_or_else(String::new, |(id, _)| name(id));
    let (label, progress) = if now.count.second.load(Ordering::Relaxed) {
        ("Step 3 of 3: making objects", &now.count.objects)
    } else if now.loaded.load(Ordering::Relaxed) {
        (if matches!(run.method, Method::Mask) { "Step 2 of 3: making the mask" } else { "Step 2 of 3: giving every voxel a class" }, &now.count.classify)
    } else {
        ("Step 1 of 3: loading the scan", &now.load)
    };
    let label = if run.cancel.is_cancelled() { "Stopping ..." } else { label };
    let fraction = (progress.total() > 0).then(|| progress.fraction());
    let mut lines = run.tally.lines(&name, blind);
    if run.tally.counted + run.tally.failed.len() > 0 {
        let failed = run.tally.failed.len();
        let failed = if failed > 0 { format!(" {failed} failed.") } else { String::new() };
        lines.insert(0, format!("So far counted: {}.{failed}", run.tally.counted_of_total()));
    }
    Some(RunProgressView {
        title: format!("Run on all: scan {} of {}, {scan}", now.index + 1, run.tally.total),
        run: Some(RunView { label: label.to_string(), fraction }),
        lines,
    })
}

/// The progress of a run, or how the last one ended, above the scan table.
pub(super) fn progress_area(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let Some(view) = progress_view(app) else { return };
    match run_all_progress(ui, &view) {
        Some(RunProgressAction::Stop) => {
            if let Some(run) = &app.analysis.batch.run {
                run.cancel.cancel();
            }
        }
        Some(RunProgressAction::Close) => app.analysis.batch.last = None,
        None => {}
    }
    ui.add_space(6.0);
}

/// The program closes: stop the run and keep what is finished.
pub(super) fn on_exit(app: &mut RvoxApp) {
    let Some(run) = app.analysis.batch.run.as_mut() else { return };
    run.cancel.cancel();
    if let Some(t) = run.thread.take() {
        let _ = t.join();
    }
    let reports: Vec<Report> = run.rx.try_iter().collect();
    for r in reports {
        take(app, r);
    }
    app.analysis.batch.run = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{ClassDef, Dims, FeatureKind, FeatureSet, FeatureSpec, Forest, ForestNode, LEAF, TrainingInfo, Volume};

    fn state(id: &str, current: bool) -> ScanState {
        ScanState { id: id.into(), current, reviewed: false }
    }

    #[test]
    fn which_scans_are_chosen() {
        let scans = [state("a", true), state("b", false), state("c", true), state("d", false)];
        assert_eq!(choose(&scans, true), ["b", "d"]);
        assert_eq!(choose(&scans, false), ["a", "b", "c", "d"]);
        assert!(choose(&scans[..1], true).is_empty());
        assert!(RunAllState::default().only_without_current);
    }

    #[test]
    fn grey_scales_are_named_before_and_after_a_run() {
        let level = |high| rvox_train::GreyProfile { low: 0.1, high, window: None };
        let references = [level(0.5)];
        let scans = [("a".to_string(), Some(level(0.51))), ("b".to_string(), Some(level(0.7))), ("c".to_string(), None)];
        let notes = grey_notes(&scans, &references);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].starts_with("Grey values unlike those of the training scans: b."), "{notes:?}");
        assert!(notes[1].starts_with("1 scan has not been checked"), "{notes:?}");
        assert!(grey_notes(&scans, &[]).is_empty());

        let counted = [("a".to_string(), level(0.51)), ("b".to_string(), level(0.7))];
        let lines = grey_lines(&counted, &references);
        assert_eq!(lines, [("b".to_string(), "its grey values differ from the training scans by 50 % of their contrast".to_string())]);
        let tally = Tally { total: 2, counted: 2, grey: lines, ..Default::default() };
        let upper = |id: &str| id.to_uppercase();
        assert_eq!(tally.summary(&upper), "Counted 2 of 2 scans. 1 with other grey values than the training scans.");
        assert!(tally.lines(&upper, true)[0].starts_with("B: its grey values differ"), "{:?}", tally.lines(&upper, true));
    }

    #[test]
    fn end_messages() {
        let name = |id: &str| id.to_uppercase();
        let mut t = Tally { total: 12, counted: 12, ..Default::default() };
        assert_eq!(t.summary(&name), "Counted 12 of 12 scans.");
        assert!(t.lines(&name, false).is_empty());
        t.counted = 9;
        t.failed = ["a", "b", "c"].map(|id| (id.to_string(), Failure::new("the scan cannot be loaded", "x/y.png: bad."))).to_vec();
        assert_eq!(t.summary(&name), "Counted 9 of 12 scans. 3 failed: A, B, C.");
        assert_eq!(t.lines(&name, false)[0], "A: the scan cannot be loaded (x/y.png: bad).");
        // A blind project shows no path.
        assert_eq!(t.lines(&name, true)[0], "A: the scan cannot be loaded.");
        let stopped = Tally { total: 12, counted: 4, stopped: true, ..Default::default() };
        assert_eq!(stopped.summary(&name), "Run on all was stopped. Counted 4 of 12 scans.");
        let broke = Tally { total: 2, counted: 1, ..Default::default() };
        assert_eq!(broke.summary(&name), "Run on all ended with an error. Counted 1 of 2 scans.");
        let small = Tally { total: 1, counted: 1, reduced: vec![("a".into(), 2)], ..Default::default() };
        assert_eq!(small.summary(&name), "Counted 1 of 1 scan.");
        assert_eq!(small.lines(&name, false), ["A: counted at load step 2, so at reduced resolution."]);
    }

    /// Bright voxels are particles. Features are in 0..1, so the split is in 0..1 too.
    fn classifier() -> PixelClassifier {
        let class = |name: &str| ClassDef { name: name.to_string(), color: [0; 3] };
        let leaf = |row| ForestNode { feature: LEAF, threshold: 0.0, left: row, right: 0 };
        PixelClassifier {
            name: "bright".to_string(),
            version: 0,
            classes: vec![class("specimen"), class("particle")],
            features: FeatureSet {
                version: 0,
                features: vec![FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 0.3 }],
                ..Default::default()
            },
            forest: Forest {
                num_classes: 2,
                num_features: 1,
                tree_roots: vec![0],
                nodes: vec![ForestNode { feature: 0, threshold: 0.6, left: 1, right: 2 }, leaf(0), leaf(1)],
                leaf_probs: vec![1.0, 0.0, 0.0, 1.0],
            },
            trained_voxel_um: 5.0,
            training: TrainingInfo::default(),
            neighbours: Default::default(),
            second: None,
        }
    }

    /// A scan of 32 voxels per side with `balls` bright balls of radius 3 on a dim ground.
    fn write_scan(path: &Path, balls: usize) {
        let centres = [[8, 8, 8], [24, 8, 8], [8, 24, 8], [8, 8, 24], [24, 24, 24]];
        let mut data = Vec::new();
        for z in 0..32i32 {
            for y in 0..32i32 {
                for x in 0..32i32 {
                    let inside = centres.iter().take(balls).any(|c| (x - c[0]).pow(2) + (y - c[1]).pow(2) + (z - c[2]).pow(2) <= 9);
                    data.push(if inside { 220u8 } else { 30 });
                }
            }
        }
        let volume = Volume::from_u8(Dims::new(32, 32, 32), [5.0; 3], data).unwrap();
        rvox_formats::write_nrrd(path, &volume).unwrap();
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        w: Workspace,
        classifier: ClassifierRef,
        ids: Vec<String>,
    }

    impl Fixture {
        fn method(&self) -> Method {
            Method::Classifier(self.classifier.clone())
        }
    }

    /// Three scans with 2, 3 and 4 balls; the file of the second one is gone.
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(&dir.path().join("p"), "p", Some(30.0)).unwrap();
        let classifier = w.store_mut().add_classifier(&self::classifier()).unwrap();
        let ids: Vec<String> = [("a", 2), ("b", 3), ("c", 4)]
            .iter()
            .map(|&(name, balls)| {
                let file = dir.path().join(format!("{name}.nrrd"));
                write_scan(&file, balls);
                w.add_scan(&file).unwrap()
            })
            .collect();
        std::fs::remove_file(dir.path().join("b.nrrd")).unwrap();
        w.save().unwrap();
        Fixture { _dir: dir, w, classifier, ids }
    }

    fn settings() -> CountSettings {
        run_settings(None, Some(30.0), Some(5.0), (1, Some(0))).unwrap()
    }

    /// Run the chosen scans as the window does, without a window. `after` is called after each
    /// report with the number of reports so far.
    fn run(f: &mut Fixture, only_without_current: bool, cancel: &CancelToken, after: impl Fn(usize)) -> Tally {
        let (settings, method) = (settings(), f.method());
        let chosen = choose(&scan_states(&f.w, "bright", &settings.text()), only_without_current);
        let items = prepare(&mut f.w, &chosen, &method, &settings.text());
        let finals: Vec<_> = items.iter().map(|i| (i.scan.clone(), i.labels.clone().unwrap())).collect();
        let load = LoadOptions { preview: false, use_cache: false, ..Default::default() };
        let plan = Plan { items, classifier: Some(classifier()), mask: None, settings, load, cache: None, compute: Compute::cpu() };
        let mut tally = Tally { total: plan.items.len(), ..Default::default() };
        let mut reports = 0;
        work(&plan, cancel, &Mutex::new(Now::default()), |(index, result)| {
            let (scan, labels) = &finals[index];
            match result.and_then(|c| store(&mut f.w, scan, labels, &method, (&settings, ""), &c)) {
                Ok(()) => tally.counted += 1,
                Err(why) => tally.failed.push((scan.clone(), why)),
            }
            reports += 1;
            after(reports);
        });
        tally.stopped = cancel.is_cancelled() && tally.counted + tally.failed.len() < tally.total;
        tally
    }

    fn totals(f: &Fixture) -> Vec<Option<u32>> {
        f.w.rows(None, &settings().text()).iter().map(|r| r.summary.as_ref().map(|s| s.total)).collect()
    }

    /// The label files of a run under their temporary names that are still on disk.
    fn side_files(folder: &Path) -> usize {
        std::fs::read_dir(folder).map_or(0, |entries| {
            entries
                .flatten()
                .map(|e| {
                    if e.path().is_dir() {
                        side_files(&e.path())
                    } else {
                        usize::from(e.file_name().to_string_lossy().starts_with("labels-run"))
                    }
                })
                .sum()
        })
    }

    #[test]
    fn run_on_all_counts_the_chosen_class() {
        let mut f = fixture();
        let chosen = |counted_class: &str| {
            let classes = crate::app::analysis::class_indices(&classifier().classes, Some(counted_class)).unwrap();
            run_settings(None, Some(30.0), Some(5.0), classes).unwrap()
        };
        let count = |f: &mut Fixture, settings: CountSettings| {
            let method = f.method();
            let items = prepare(&mut f.w, &f.ids[..1], &method, &settings.text());
            let labels = items[0].labels.clone().unwrap();
            let load = LoadOptions { preview: false, use_cache: false, ..Default::default() };
            let plan = Plan { items, classifier: Some(classifier()), mask: None, settings, load, cache: None, compute: Compute::cpu() };
            let mut table = None;
            work(&plan, &CancelToken::new(), &Mutex::new(Now::default()), |(_, result)| {
                let counted = result.ok().unwrap();
                store(&mut f.w, &f.ids[0], &labels, &method, (&settings, ""), &counted).unwrap();
                table = Some(counted.table);
            });
            table.unwrap()
        };
        // The bright balls, then the dim ground.
        let balls = count(&mut f, chosen("particle"));
        assert_eq!((balls.objects().len(), balls.summary().counted_class.as_str()), (2, "particle"));
        let row = f.w.rows(None, &chosen("particle").text()).remove(0);
        assert_eq!((row.summary.unwrap().counted_class.as_str(), row.result), ("particle", ResultStatus::Current));
        // With another class chosen, the stored result of the same classifier version is old.
        assert!(matches!(f.w.rows(None, &chosen("specimen").text()).remove(0).result, ResultStatus::Stale(_)));
        let ground = count(&mut f, chosen("specimen"));
        assert_eq!((ground.objects().len(), ground.summary().counted_class.as_str()), (1, "specimen"));
    }

    #[test]
    fn a_failed_scan_does_not_stop_the_run() {
        let mut f = fixture();
        let tally = run(&mut f, true, &CancelToken::new(), |_| {});
        assert_eq!((tally.total, tally.counted, tally.failed.len()), (3, 2, 1), "{tally:?}");
        assert_eq!(tally.failed[0].0, f.ids[1]);
        assert_eq!(tally.failed[0].1.what, "its files are not where the project expects them");
        assert_eq!(totals(&f), [Some(2), None, Some(4)]);
        // Stored as "Save result" stores it: on disk, not reviewed, current, with its labels.
        let again = Workspace::open(f.w.store().folder()).unwrap();
        let text = settings().text();
        for i in [0, 2] {
            let row = &again.rows(Some("bright"), &text)[i];
            assert_eq!((row.result.clone(), row.review), (ResultStatus::Current, ReviewStatus::NotStarted));
            let result = again.store().newest_result(&f.ids[i]).unwrap();
            assert!(again.store().resolve_file(&result.labels_file).unwrap().is_file());
        }
        assert_eq!(side_files(f.w.store().folder()), 0);
        // Only the failed scan has no current result now.
        assert_eq!(choose(&scan_states(&f.w, "bright", &text), true), [f.ids[1].clone()]);
        // The same project counted again gives the same numbers.
        let tally = run(&mut f, false, &CancelToken::new(), |_| {});
        assert_eq!((tally.total, tally.counted), (3, 2));
        assert_eq!(totals(&f), [Some(2), None, Some(4)]);
    }

    #[test]
    fn cancel_keeps_the_finished_scans() {
        let mut f = fixture();
        let cancel = CancelToken::new();
        let tally = run(&mut f, false, &cancel, |reports| {
            if reports == 1 {
                cancel.cancel();
            }
        });
        assert_eq!((tally.total, tally.counted, tally.failed.len(), tally.stopped), (3, 1, 0, true), "{tally:?}");
        assert_eq!(totals(&f), [Some(2), None, None]);
        assert_eq!(side_files(f.w.store().folder()), 0);
    }

    #[test]
    fn settings_of_a_run() {
        let made = settings();
        assert_eq!((made.particle_class, made.specimen_class), (1, Some(0)));
        // The limits are 0.7 and 1.25 times the smallest object of 30 um.
        assert_eq!((made.rules.min_diameter_um, made.rules.max_diameter_um), (21.0, 37.5));
        // Settings in force are kept; only the classes follow the choice of the classifier.
        let mut mine = made;
        mine.rules.max_diameter_um = 99.0;
        mine.particle_class = 0;
        let used = run_settings(Some(mine), None, None, (1, Some(0))).unwrap();
        assert_eq!((used.rules.max_diameter_um, used.particle_class), (99.0, 1));
        assert!(run_settings(None, None, Some(5.0), (1, None)).is_none());
    }

    #[test]
    fn mask_recipe_runs_through_the_batch_count_without_any_classifier() {
        use rvox_count::recipe::{MaskPolicy, Recipe};

        let dir = tempfile::tempdir().unwrap();
        let mut workspace = Workspace::create(&dir.path().join("p"), "Recipe count", Some(30.0)).unwrap();
        let scan_file = dir.path().join("two-objects.nrrd");
        write_scan(&scan_file, 2);
        let scan = workspace.add_scan(&scan_file).unwrap();
        let load = LoadOptions { decimation: Decimation::Fixed(1), preview: false, use_cache: false, ..Default::default() };
        let rule = ThresholdRule::manual(rvox_core::Keep::Above, 100, 0);
        let recipe = Recipe::from_method(
            "Mask method".into(), &load, rvox_core::VoxelType::U8, MaskPolicy::from_rule(rule).unwrap(), None, job::settings_of_mask(settings()),
        ).unwrap();
        let imported = Recipe::from_json(recipe.to_json().unwrap().as_bytes()).unwrap().complete().unwrap();
        assert!(imported.model().is_none());
        assert!(workspace.store().project().classifiers.is_empty());
        let method = Method::Mask;
        let settings = imported.count();
        let mask = imported.mask().unwrap().text();
        let text = rvox_project::with_mask(&settings.text(), &mask);
        let items = prepare(&mut workspace, std::slice::from_ref(&scan), &method, &text);
        let target = items[0].labels.clone().unwrap();
        let plan = Plan {
            items, classifier: None, mask: imported.mask(), settings,
            load: imported.load_options(load.max_bytes, load.max_dim), cache: None, compute: Compute::cpu(),
        };
        let count = count_one(&plan, &plan.items[0], &CancelToken::new(), &Now::default()).ok().unwrap();
        assert_eq!(count.table.summary().total, 2);
        store(&mut workspace, &scan, &target, &method, (&settings, &mask), &count).unwrap();
        assert_eq!(workspace.store().newest_result(&scan).unwrap().classifier_name, MASK_NAME);
        assert!(target.is_file());
    }

    #[test]
    fn the_mask_of_the_project_is_made_for_each_scan() {
        let mut f = fixture();
        let otsu = ThresholdRule::auto(rvox_core::ThresholdMethod::Otsu, rvox_core::Keep::Above);
        let load = || LoadOptions { preview: false, use_cache: false, ..Default::default() };
        let settings = settings();
        let text = rvox_project::with_mask(&settings.text(), &otsu.text());
        // Without a classifier, and with one inside the mask: the balls of each scan.
        for method in [Method::Mask, f.method()] {
            let with = matches!(method, Method::Classifier(_)).then(classifier);
            let items = prepare(&mut f.w, &f.ids, &method, &text);
            let finals: Vec<_> = items.iter().map(|i| (i.scan.clone(), i.labels.clone().unwrap())).collect();
            let plan = Plan { items, classifier: with, mask: Some(otsu), settings, load: load(), cache: None, compute: Compute::cpu() };
            work(&plan, &CancelToken::new(), &Mutex::new(Now::default()), |(i, result)| {
                if let Ok(c) = result {
                    store(&mut f.w, &finals[i].0, &finals[i].1, &method, (&settings, &otsu.text()), &c).unwrap();
                }
            });
            assert_eq!(totals(&f), [Some(2), None, Some(4)]);
            let name = if matches!(method, Method::Mask) { MASK_NAME } else { "bright" };
            let rows = f.w.rows(Some(name), &text);
            assert_eq!((rows[0].result.clone(), rows[2].result.clone()), (ResultStatus::Current, ResultStatus::Current));
            assert_eq!(choose(&scan_states(&f.w, name, &text), true), [f.ids[1].clone()]);
            // The ground is outside the mask: it has no class.
            let labels = rvox_labels::DenseReader::<u8>::open(&finals[0].1).unwrap().read_box(rvox_core::VoxelBox::new([0; 3], [32; 3])).unwrap();
            let some = labels.data.iter().filter(|&&l| l != 0).count();
            assert!(some > 100 && some < 1000, "{some}");
        }
        // Another mask, or none, makes the count of the classifier old.
        assert!(matches!(f.w.rows(Some("bright"), &settings.text())[0].result, ResultStatus::Stale(rvox_project::StaleReason::MaskChanged)));
        assert_eq!(side_files(f.w.store().folder()), 0);
    }
}
