//! Count objects: picking in the 3-D view, counting from a classifier result, review, the overlay.
//!
//! * `count/job.rs` - the work that runs in threads: one picking step, the classifier count.
//! * `count/overlay.rs` - the bytes that light up the objects in the 3-D and slice views.
//! * this file - the state of the screen, the steps Count and Review, and the hooks of `app.rs`.

pub(super) mod job;
mod overlay;
mod draft;
mod export;
mod method;

use super::super::RvoxApp;
use super::export_folder::free_bytes;
use super::{class_indices, missing_class_words};
use crate::sections::{StepLine, StepState};
use egui::{Color32, Key, PointerButton};
use glam::Vec2;
use job::{CountInput, CountOutput, CountProgress, Outcome, PickDone, PickInput, PickOp, Sight};
use overlay::{Item, Signature};
use rvox_core::{
    BlockU8, CLASS_CLUMP, CLASS_DEBRIS, CLASS_ELONGATED, CLASS_PARTICLE, CancelToken, ClassifierRef, ObjectRecord,
    ObjectState, PixelClassifier, Progress, ResultRef, TfLut, VoxelBox,
};
use rvox_count::{
    CountLimits, CountSettings, Method, OVERLAY_CLUMP, OVERLAY_FOUND, OVERLAY_OUTSIDE, OVERLAY_PICKED, OVERLAY_REJECTED,
    OVERLAY_SELECTED, ObjectTable, Picker, ResultLabels, ShellSide,
};
use rvox_labels::DenseReader;
use rvox_measure::{Axis, SliceRef};
use rvox_pick::Ray;
use rvox_project::PendingResult;
use rvox_ui_analysis::{
    Bin, CountAction, CountState, CountView, ObjectRow, ObjectTableAction, ObjectTableState, PickAction, PickState, PickTool,
    PickView, ReviewAction, ReviewItem, ReviewState, ReviewView, RunView, SurfaceMode, SurfaceView, count_advanced, count_panel,
    object_table, pick_panel, review_panel,
};
use rvox_ui_help::tip;
use rvox_ui_slice::{OverlayLayer, SLICE_TEXTURE_OPTIONS};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// Bars of the size histogram and of the shape histograms.
const BINS: usize = 14;
/// Right end of the elongation histogram: at least this, at most `LONG_MOST` (objects that are
/// longer still are in the last bar).
const LONG_LEAST: f64 = 4.0;
const LONG_MOST: f64 = 8.0;
/// More changed boxes than this on a label-backed result: the overlay is made anew in a thread.
const MAX_DIRTY_BOXES: usize = 200;
/// Opacity of the overlay colours on a slice (of 255).
const SLICE_ALPHA: u8 = 150;

/// The table that the Count section shows: the one of the method used last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shown {
    /// The objects of the picker.
    #[default]
    Picks,
    /// A classifier count or a stored result ([`Screen::other`]).
    Other,
}

/// A table that does not come from the live picker.
struct Other {
    table: ObjectTable,
    /// Saved result behind this table, even while the picker table is shown.
    saved_result: Option<ResultRef>,
    /// The label file of a classifier result, when it exists and fits the loaded volume.
    labels: Option<PathBuf>,
    /// A draft's label reference that could not be loaded.
    unusable_draft_labels: Option<PathBuf>,
    /// Keeps these working labels available to the table and its readers.
    scratch: Option<Arc<LabelScratch>>,
    /// Label value of the particle class in that file.
    particle: u8,
    tiling_line: String,
    /// What made the table; `None` = a classifier that is not saved in a project.
    method: Option<Method>,
    /// That classifier, to know it again when it is saved later.
    model: Option<Box<PixelClassifier>>,
    /// The text of the rule of the mask that the count was made with; empty without one.
    mask: String,
    /// Read back from the project.
    stored: bool,
    /// Not (or not only) what the project holds as a result: it belongs in the draft.
    changed: bool,
    /// The surface rule that the objects were really made with. It can differ from the rule
    /// that is set now, and it is what a saved result and an export say.
    surface: Surface,
    /// The objects that the surface rule left out: they are drawn, not listed.
    dropped: Vec<ObjectRecord>,
    /// The decisions of the user by the place and size of their object, so that they survive
    /// when the objects are made again (another surface rule).
    decided: Decided,
}

/// A surface rule: the distance (`None` = no rule) and the side that is kept.
type Surface = (Option<f64>, ShellSide);

fn surface_of(s: &CountSettings) -> Surface {
    (s.shell_um, if s.shell_um.is_some() { s.shell_side } else { ShellSide::Near })
}

/// The surface rule of a stored settings text ([`CountSettings::text`]).
fn surface_in_text(text: &str) -> Surface {
    let line = |key: &str| text.lines().find_map(|l| l.strip_prefix(key));
    let um = line("shell_um=").and_then(|v| v.parse::<f64>().ok());
    let away = um.is_some() && line("shell_side=") == Some("away");
    (um, if away { ShellSide::Away } else { ShellSide::Near })
}

/// The counted class (index) from the text of counting settings.
fn class_in_text(text: &str) -> Option<u8> {
    text.lines().find_map(|l| l.strip_prefix("particle_class="))?.parse().ok()
}

/// The settings that the table on the screen belongs to: those in force, with the surface rule
/// that its objects were really made with (none for picked objects).
fn settings_of_table(app: &RvoxApp) -> Option<CountSettings> {
    let mut settings = app.analysis.settings?;
    let s = &app.analysis.count;
    (settings.shell_um, settings.shell_side) = match (s.shown, &s.other) {
        (Shown::Other, Some(o)) => o.surface,
        _ => (None, ShellSide::Near),
    };
    if s.is_from_mask() {
        settings = job::settings_of_mask(settings);
    }
    Some(settings)
}

/// Box and voxels of an object: the same object of the same labels has the same ones.
type ObjectKey = ([u32; 3], [u32; 3], u64);
/// What the user decided: state, class and count.
type Decided = HashMap<ObjectKey, (ObjectState, String, u32)>;

fn object_key(o: &ObjectRecord) -> ObjectKey {
    (o.bbox.origin, o.bbox.size, o.voxels)
}

/// Note the decisions of a table (also the ones that were taken back since).
fn note_decisions(decided: &mut Decided, table: &ObjectTable) {
    for o in table.objects() {
        if matches!(o.state, ObjectState::Accepted | ObjectState::Rejected) {
            decided.insert(object_key(o), (o.state, o.class.clone(), o.count));
        } else {
            decided.remove(&object_key(o));
        }
    }
}

/// Give the objects of a new table the decisions that were made about them before.
fn apply_decisions(table: &mut ObjectTable, decided: &Decided) {
    let matches: Vec<(u32, ObjectState, String, u32)> = table
        .objects()
        .iter()
        .filter_map(|o| decided.get(&object_key(o)).map(|(state, class, count)| (o.id, *state, class.clone(), *count)))
        .collect();
    for (id, state, class, count) in matches {
        match state {
            ObjectState::Accepted => table.set_class(id, &class, count),
            _ => table.set_state(id, state),
        };
    }
}

struct PickJob {
    rx: Receiver<PickDone>,
    cancel: CancelToken,
    progress: Progress,
    /// "Find all like these": it has a progress row.
    find: bool,
}

struct CountJob {
    rx: Receiver<rvox_core::Result<CountDone>>,
    cancel: CancelToken,
    progress: CountProgress,
    labels: PathBuf,
    /// The stored version of the classifier; `None` = it is not saved.
    classifier: Option<ClassifierRef>,
    model: Option<Box<PixelClassifier>>,
    /// Only the objects are made again; the settings of before are restored when this does not
    /// end well.
    recount: Option<CountSettings>,
    /// The text of the rule of the mask; empty without one.
    mask: String,
    /// The objects are those of the mask, without a classifier.
    from_mask: bool,
}

struct CountDone {
    output: CountOutput,
    scratch: Option<Arc<LabelScratch>>,
}

/// A private label directory created in this session. The draft and any running reader can share it.
struct LabelScratch {
    folder: Option<tempfile::TempDir>,
    resolved: Option<PathBuf>,
    draft_keeps_it: AtomicBool,
}

impl LabelScratch {
    fn new(folder: tempfile::TempDir) -> Self {
        let resolved = folder.path().canonicalize().ok();
        Self { folder: Some(folder), resolved, draft_keeps_it: AtomicBool::new(false) }
    }

    fn path(&self) -> &Path {
        self.folder.as_ref().expect("the working directory is owned until drop").path()
    }

    fn labels_path(&self) -> PathBuf {
        self.path().join("labels.rvseg")
    }

    fn keep_for_draft(&self, keep: bool) {
        self.draft_keeps_it.store(keep, Ordering::Relaxed);
    }
}

impl Drop for LabelScratch {
    fn drop(&mut self) {
        let Some(folder) = self.folder.take() else { return };
        if self.draft_keeps_it.load(Ordering::Relaxed)
            || !self.resolved.as_ref().is_some_and(|path| folder.path().canonicalize().is_ok_and(|current| current == *path))
            || !folder.path().ancestors().take(4).all(plain_label_parent)
        {
            let _ = folder.keep();
        }
    }
}

fn plain_label_parent(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|metadata| {
        #[cfg(windows)]
        let linked = {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
            metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        };
        #[cfg(not(windows))]
        let linked = metadata.file_type().is_symlink();
        metadata.is_dir() && !linked
    })
}

#[derive(PartialEq)]
struct SaveKey {
    scan: String,
    edits: u64,
    shown: Shown,
    method: Method,
    settings: CountSettings,
    mask: String,
}

struct LoadJob {
    rx: Receiver<rvox_core::Result<ObjectTable>>,
    result: ResultRef,
    method: Method,
    labels: Option<PathBuf>,
    surface: Surface,
    /// The counted class that the record of the result names.
    particle: Option<u8>,
    mask: String,
}

/// The whole overlay being made in a thread.
struct FullJob {
    rx: Receiver<rvox_core::Result<Vec<u8>>>,
    cancel: CancelToken,
    rev: u64,
    drawn: HashSet<Signature>,
}

/// One drag of the spray brush.
struct Stroke {
    id: u64,
    last: egui::Pos2,
    /// Cells of the screen that already sent a ray.
    cells: HashSet<(i32, i32)>,
    camera: rvox_core::CameraState,
}

/// What is on the graphics card and on the slice.
#[derive(Default)]
struct Draw {
    /// Counts up whenever the objects or their colours change.
    rev: u64,
    drawn_rev: u64,
    drawn: HashSet<Signature>,
    on_gpu: bool,
    /// The overlay must be made anew (another source).
    remake: bool,
    full: Option<FullJob>,
    /// The graphics card refused the overlay: do not try again for this volume.
    failed: bool,
    slice: Option<(SliceRef, u64, egui::TextureHandle)>,
}

/// The lists of the panels, made when the table changes.
#[derive(Default)]
struct Lists {
    rows: Vec<ObjectRow>,
    bins: Vec<Bin>,
    round: Vec<Bin>,
    long: Vec<Bin>,
    longest: f64,
    out_by_shape: (u32, u32),
    queue: Vec<ReviewItem>,
}

/// State of the counting screen.
#[derive(Default)]
pub(in crate::app) struct Screen {
    pick: PickState,
    limits: CountState,
    review: ReviewState,
    table_view: ObjectTableState,
    /// Empty while a picking thread has it ([`Self::picking`]).
    picker: Picker,
    /// Picking steps that wait for the thread.
    queue: VecDeque<PickOp>,
    picking: Option<PickJob>,
    /// One entry per operation of the user: the stroke (for the spray) and the picker steps.
    history: Vec<(Option<u64>, u32)>,
    stroke: Option<Stroke>,
    strokes: u64,
    /// Objects picked and found by the picker.
    counts: (usize, usize),
    /// Seed voxel of every picker object: object `id` has `keys[id - 1]`.
    keys: Vec<[u32; 3]>,
    picks: Option<ObjectTable>,
    /// Saved result behind the live picker's table, including its subsequent edits.
    picks_result: Option<ResultRef>,
    other: Option<Other>,
    shown: Shown,
    selected: Option<u32>,
    counting: Option<CountJob>,
    loading: Option<LoadJob>,
    /// Scan and volume that the stored result was looked for.
    seen_scan: Option<(Option<String>, u64)>,
    method_dialog: Option<method::Dialog>,
    exporting: Option<Receiver<Option<Result<PathBuf, String>>>>,
    /// The picker table has changes that are not in a saved result.
    picks_changed: bool,
    pending_save: Option<(SaveKey, PendingResult)>,
    /// Counts the changes of the work, for the autosave (`count/draft.rs`).
    edits: u64,
    /// The draft of the open project scan.
    draft: draft::State,
    /// "Export object volume".
    volume_export: export::State,
    /// The counting settings were made here from picked objects.
    own_settings: bool,
    /// The settings text that the tables were made with.
    seen_rules: String,
    /// Largest raw value of the loaded data.
    value_max: u32,
    draw: Draw,
    lists: Lists,
    lut: Option<(u64, Arc<TfLut>)>,
}

impl Screen {
    pub(super) fn calibration_blocker(&self) -> Option<&'static str> {
        if self.counting.is_some() || self.loading.is_some() {
            return Some("Wait for the current count to finish before changing the voxel size.");
        }
        if self.other.as_ref().is_some_and(|o| (o.changed || !o.stored)
            && rvox_core::ThresholdRule::from_text(&o.mask).is_some_and(|rule| rule.needs_calibration()))
        {
            return Some("Save the physical mask count before changing the voxel size.");
        }
        None
    }

    pub(super) fn calibration_changed(&mut self) {
        if self.other.as_ref().is_some_and(|o| rvox_core::ThresholdRule::from_text(&o.mask).is_some_and(|rule| rule.needs_calibration())) {
            self.other = None;
            if self.shown == Shown::Other {
                self.show(Shown::Picks);
            }
            self.draw.remake = true;
            self.refresh();
        }
    }

    /// The overlay of the objects on `slice` for the slice viewer, when there is one.
    pub(in crate::app) fn layer(&self, slice: SliceRef) -> Option<OverlayLayer<'_>> {
        let (shown, _, texture) = self.draw.slice.as_ref()?;
        (*shown == slice).then_some(OverlayLayer { texture, opacity: 1.0 })
    }

    fn table(&self) -> Option<&ObjectTable> {
        self.table_of(self.shown)
    }

    fn table_of(&self, shown: Shown) -> Option<&ObjectTable> {
        match shown {
            Shown::Picks => self.picks.as_ref(),
            Shown::Other => self.other.as_ref().map(|o| &o.table),
        }
    }

    fn changed(&self, shown: Shown) -> bool {
        match shown {
            Shown::Picks => self.picks_changed,
            Shown::Other => self.other.as_ref().is_some_and(|o| o.changed),
        }
    }

    fn draft_table(&self) -> Option<Shown> {
        [self.shown, Shown::Picks, Shown::Other].into_iter().find(|&shown| self.changed(shown))
    }

    fn displayed_result(&self) -> Option<&ResultRef> {
        match self.shown {
            Shown::Picks => self.picks_result.as_ref(),
            Shown::Other => self.other.as_ref()?.saved_result.as_ref(),
        }
    }

    /// The table that is shown holds the objects of the mask.
    fn is_from_mask(&self) -> bool {
        self.shown == Shown::Other && self.other.as_ref().is_some_and(|o| matches!(o.method, Some(Method::Mask)))
    }

    fn table_mut(&mut self) -> Option<&mut ObjectTable> {
        match self.shown {
            Shown::Picks => self.picks.as_mut(),
            Shown::Other => self.other.as_mut().map(|o| &mut o.table),
        }
    }

    /// For the choice between the overlays of the 3-D view: a number that changes when the
    /// objects or their colours change, whether there are objects, and whether a pick tool is
    /// on.
    pub(in crate::app) fn watch(&self) -> (u64, bool, bool) {
        let any = self.table().is_some_and(|t| !t.objects().is_empty()) || !self.dropped().is_empty();
        (self.draw.rev, any, self.pick.tool != PickTool::Orbit)
    }

    /// The name of the pick tool that is on; `None` = the mouse turns the view.
    pub(in crate::app) fn pick_name(&self) -> Option<&'static str> {
        match self.pick.tool {
            PickTool::Orbit => None,
            PickTool::Wand => Some("Wand"),
            PickTool::Spray => Some("Spray"),
            PickTool::Erase => Some("Erase"),
        }
    }

    /// Draw the objects again: their colours changed.
    pub(in crate::app) fn recolour(&mut self) {
        self.draw.remake = true;
        self.draw.rev += 1;
        self.draw.slice = None;
    }

    /// Switch the pick tools off.
    pub(in crate::app) fn orbit(&mut self) {
        self.pick.tool = PickTool::Orbit;
        self.stroke = None;
    }

    /// The overlay of the renderer is taken for something else: draw the objects anew when it
    /// is theirs again.
    pub(in crate::app) fn release_overlay(&mut self) {
        if let Some(j) = self.draw.full.take() {
            j.cancel.cancel();
        }
        self.draw.on_gpu = false;
        self.draw.remake = false;
        self.draw.drawn.clear();
        self.draw.drawn_rev = self.draw.rev.wrapping_sub(1);
    }

    /// The colour value of one object in the views.
    fn value_of(&self, o: &ObjectRecord) -> u8 {
        if self.selected == Some(o.id) {
            OVERLAY_SELECTED
        } else if o.state == ObjectState::Rejected || o.class == CLASS_ELONGATED || o.class == CLASS_DEBRIS {
            OVERLAY_REJECTED
        } else if o.class == CLASS_CLUMP {
            OVERLAY_CLUMP
        } else if match self.shown {
            // Object ids count the picked objects first, then the found ones.
            Shown::Picks => (o.id as usize) <= self.counts.0,
            Shown::Other => o.state == ObjectState::Picked,
        } {
            OVERLAY_PICKED
        } else {
            OVERLAY_FOUND
        }
    }

    /// The objects that the surface rule left out of the table that is shown.
    fn dropped(&self) -> &[ObjectRecord] {
        match (self.shown, &self.other) {
            (Shown::Other, Some(o)) => &o.dropped,
            _ => &[],
        }
    }

    /// The objects to draw: those of the table, then those that the surface rule left out.
    fn items(&self, dims: rvox_core::Dims, spacing: [f64; 3]) -> Vec<Item> {
        let inside = |o: &&ObjectRecord| (0..3).all(|a| o.bbox.end()[a] <= dims.as_array()[a]);
        let listed = self.table().map_or(&[][..], ObjectTable::objects);
        let listed = listed.iter().filter(inside).map(|o| Item::new(o, self.value_of(o), spacing));
        let dropped = self.dropped().iter().filter(inside).map(|o| Item::new(o, OVERLAY_OUTSIDE, spacing));
        listed.chain(dropped).collect()
    }

    /// The label file that the objects shown are drawn from, when there is one.
    fn label_source(&self) -> Option<(&Path, u8)> {
        match self.shown {
            Shown::Picks => None,
            Shown::Other => self.other.as_ref().and_then(|o| o.labels.as_deref().map(|p| (p, o.particle))),
        }
    }

    fn label_scratch(&self) -> Option<Arc<LabelScratch>> {
        if self.shown == Shown::Other {
            return self.other.as_ref()?.scratch.clone();
        }
        None
    }

    /// The overlay of one box.
    fn compose(
        &self,
        region: VoxelBox,
        items: &[Item],
        reader: &mut Option<DenseReader<u8>>,
    ) -> rvox_core::Result<BlockU8> {
        if self.shown == Shown::Picks {
            let table = self.picks.as_ref().map(ObjectTable::objects).unwrap_or_default();
            let special: Vec<(usize, u8)> = table
                .iter()
                .map(|o| (o.id as usize - 1, self.value_of(o)))
                .filter(|&(_, v)| v != OVERLAY_PICKED && v != OVERLAY_FOUND)
                .collect();
            return Ok(overlay::paint_picker(&self.picker, region, &special));
        }
        match self.label_source() {
            Some((path, particle)) => {
                if reader.is_none() {
                    *reader = Some(DenseReader::<u8>::open(path)?);
                }
                let Some(r) = reader else { return Ok(overlay::paint_balls(region, items)) };
                Ok(overlay::paint_labels(region, &r.read_box(region)?, particle, items))
            }
            None => Ok(overlay::paint_balls(region, items)),
        }
    }

    /// Make the lists of the panels again after the table or the selection changed.
    fn refresh(&mut self) {
        let mut lists = Lists::default();
        if let Some(t) = self.table() {
            lists.rows = t.objects().iter().map(row).collect();
            let bars = |v: Vec<(f64, f64, u32)>| v.into_iter().map(|(lo, hi, count)| Bin { lo, hi, count }).collect();
            lists.bins = bars(t.size_histogram(BINS));
            lists.round = bars(t.histogram(|o| o.sphericity, 0.0, 1.0, BINS));
            lists.longest = t.objects().iter().map(|o| o.elongation).filter(|e| e.is_finite()).fold(1.0, f64::max);
            lists.long = bars(t.histogram(|o| o.elongation, 1.0, lists.longest.ceil().clamp(LONG_LEAST, LONG_MOST), BINS));
            lists.out_by_shape = t.out_by_shape();
            lists.queue = t.review_queue().iter().filter_map(|&id| t.get(id)).map(review_item).collect();
        }
        if self.selected.is_some_and(|id| self.table().is_none_or(|t| t.get(id).is_none())) {
            self.selected = None;
        }
        self.table_view.selected = self.selected;
        self.lists = lists;
        self.draw.rev += 1;
    }

    /// Show the other kind of table from now on; the overlay is then made anew.
    fn show(&mut self, shown: Shown) {
        if self.shown != shown {
            self.shown = shown;
            self.method_dialog = None;
            self.selected = None;
            self.draw.remake = true;
        }
    }

    /// The user changed the work: it is not saved, and the draft is out of date.
    fn touched(&mut self) {
        self.edits += 1;
        match self.shown {
            Shown::Picks => self.picks_changed = self.picks.is_some(),
            Shown::Other => {
                if let Some(o) = &mut self.other {
                    o.changed = true;
                }
            }
        }
    }

    fn saved(&mut self, result: ResultRef, method: Method, folder: &Path) {
        self.method_dialog = None;
        self.edits += 1;
        match self.shown {
            Shown::Picks => {
                self.picks_result = Some(result);
                self.picks_changed = false;
            }
            Shown::Other => {
                if let Some(o) = &mut self.other {
                    if o.labels.is_some() {
                        o.labels = Some(folder.join(&result.labels_file));
                        o.scratch = None;
                    }
                    o.saved_result = Some(result);
                    o.changed = false;
                    // A classifier saved after it ran now belongs to that version.
                    o.method = Some(method);
                }
            }
        }
    }

    /// A thread is working: the window must be drawn again to take its result.
    fn busy(&self) -> bool {
        self.picking.is_some()
            || self.counting.is_some()
            || self.loading.is_some()
            || self.exporting.is_some()
            || self.volume_export.busy()
            || !self.queue.is_empty()
    }

    pub(super) fn preflight_busy(&self) -> bool {
        self.busy() || self.pending_save.is_some()
    }

    pub(super) fn close_status(&self, warnings: &mut Vec<&'static str>) -> bool {
        if self.pending_save.is_some() {
            warnings.push("Publishing a count result failed. Open Count to retry Save result.");
        }
        let busy = self.busy() || self.stroke.is_some();
        if busy {
            warnings.push("A count, picking operation, or count export is still in progress.");
        }
        busy
    }

    /// Stop the threads (their results are thrown away).
    fn stop_work(&mut self) {
        if let Some(j) = self.picking.take() {
            j.cancel.cancel();
            // The picker stayed with the thread.
            self.picker = Picker::new();
        }
        if let Some(j) = self.counting.take() {
            j.cancel.cancel();
        }
        self.pending_save = None;
        if let Some(j) = self.draw.full.take() {
            j.cancel.cancel();
        }
        self.loading = None;
        self.volume_export.stop();
        self.queue.clear();
        self.stroke = None;
    }
}

fn row(o: &ObjectRecord) -> ObjectRow {
    let color = match o.class.as_str() {
        CLASS_PARTICLE => [255, 170, 20],
        CLASS_CLUMP => [196, 110, 255],
        _ => [130, 130, 140],
    };
    ObjectRow {
        id: o.id,
        class: o.class.clone(),
        color,
        diameter_um: o.equiv_diameter_um,
        volume_um3: o.volume_um3,
        sphericity: o.sphericity,
        count: o.count,
        region: o.region.clone(),
        confidence: o.confidence,
        state: o.state,
    }
}

fn review_item(o: &ObjectRecord) -> ReviewItem {
    ReviewItem {
        id: o.id,
        class: o.class.clone(),
        diameter_um: o.equiv_diameter_um,
        confidence: o.confidence,
        count: o.count,
        border: o.border,
    }
}

/// A scan is loaded completely: objects can be picked and counted.
fn ready(app: &RvoxApp) -> bool {
    app.state.volume.is_some() && !app.state.preview_only
}

/// Look again soon at work in the background. While a whole scan is classified, not at every
/// refresh of the screen: a frame of the window holds up the graphics card.
fn repaint_soon(ctx: &egui::Context) {
    ctx.request_repaint_after(Duration::from_millis(if job::count_running() { 100 } else { 30 }));
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Micrometres per screen point at the depth of the centre of the volume. (The camera may look
/// at another point after a selection, so the scale of the scale bar is not used.)
fn um_per_point(app: &RvoxApp, vp: Vec2) -> Option<f64> {
    let volume = app.state.volume.as_ref()?;
    let camera = &app.state.camera;
    // Two points at the centre of the volume, 0.1 world units apart, side by side on screen.
    // um per point = 0.1 * (um per world unit) / (their distance on screen in points).
    // Example: 0.1 units = 96 um that show as 48 points apart give 2 um per point.
    let a = rvox_camera::world_to_screen(camera, glam::Vec3::ZERO, vp);
    let b = rvox_camera::world_to_screen(camera, camera.right() * 0.1, vp);
    if let (Some(a), Some(b)) = (a, b) {
        let apart = f64::from((b.truncate() - a.truncate()).length());
        if apart > 1e-6 {
            return Some(0.1 * volume.um_per_world_unit() / apart);
        }
    }
    app.state.um_per_pixel(vp)
}

fn screen_ray(app: &RvoxApp, at: Vec2, vp: Vec2) -> Ray {
    let r = rvox_camera::screen_ray(&app.state.camera, at, vp);
    Ray { origin: r.origin, dir: r.dir }
}

// ------------------------------------------------------------- picking

/// What the user sees now, for the picking thread.
fn sight(app: &mut RvoxApp) -> Sight {
    let generation = app.state.lut_gen();
    let count = &mut app.analysis.count;
    let lut = match &count.lut {
        Some((g, lut)) if *g == generation => lut.clone(),
        _ => {
            let lut = Arc::new(app.state.lut.clone());
            count.lut = Some((generation, lut.clone()));
            lut
        }
    };
    Sight::new(&app.state.render, &lut, count.pick.visible_only)
}

/// Start the next picking step, when the thread is free.
fn start_pick(app: &mut RvoxApp, ctx: &egui::Context) {
    let s = &app.analysis.count;
    if s.picking.is_some() || s.queue.is_empty() || !ready(app) {
        return;
    }
    let Some(volume) = app.state.volume.clone() else { return };
    let sight = sight(app);
    let diameter = app.analysis.settings.as_ref().and_then(job::target_um);
    let s = &mut app.analysis.count;
    let Some(mut op) = s.queue.pop_front() else { return };
    // A long stroke goes in several steps, so that the picture follows the brush.
    if let PickOp::Spray { rays, stroke } = &mut op
        && rays.len() > job::MAX_RAYS
    {
        let rest = rays.split_off(job::MAX_RAYS);
        s.queue.push_front(PickOp::Spray { rays: rest, stroke: *stroke });
    }
    let undo_steps = match op {
        PickOp::Undo => match s.history.pop() {
            Some((_, steps)) => steps,
            None => return,
        },
        _ => 0,
    };
    let wand = job::wand_options(&volume, s.pick.tolerance, s.pick.brighter_join, diameter);
    let find = matches!(op, PickOp::FindSimilar);
    let input = PickInput { picker: std::mem::take(&mut s.picker), volume, op, sight, wand, undo_steps };
    let (tx, rx) = channel();
    let cancel = CancelToken::new();
    let progress = Progress::default();
    let (stop, report, ctx) = (cancel.clone(), progress.clone(), ctx.clone());
    std::thread::spawn(move || {
        let job = rvox_session::Job::start(format!("pick in 3D ({})", job::op_name(&input.op)));
        let done = job::run_pick(input, &stop, &report);
        match &done.outcome {
            Outcome::Failed(e) => job.failed(e),
            other => job.ok(format!("{other:?}, {} objects", done.picker.picked().len() + done.picker.found().len())),
        }
        let _ = tx.send(done);
        ctx.request_repaint();
    });
    s.picking = Some(PickJob { rx, cancel, progress, find });
}

/// Take what a picking step did.
fn finish_pick(app: &mut RvoxApp, done: PickDone) {
    let s = &mut app.analysis.count;
    let PickDone { picker, op, outcome, records, keys } = done;
    s.picker = picker;
    s.counts = (s.picker.picked().len(), s.picker.found().len());
    match outcome {
        Outcome::Added { new, hit_limit } => {
            match (&op, s.history.last_mut()) {
                (PickOp::Spray { stroke, .. }, Some((Some(last), steps))) if last == stroke => *steps += 1,
                (PickOp::Spray { stroke, .. }, _) => s.history.push((Some(*stroke), 1)),
                _ => s.history.push((None, 1)),
            }
            if hit_limit {
                app.state.warn("An object is cut off at the largest size that the wand takes (set by the particle size).");
            } else if new > 0 && matches!(op, PickOp::Click(_)) {
                app.state.info("Object picked.");
            }
        }
        Outcome::Found(n, place) => {
            if n > 0 {
                s.history.push((None, 1));
                app.state.info(format!("Found {} like the picked ones {place}.", plural(n, "more object", "more objects")));
            } else {
                app.state.info(format!("No more objects like the picked ones were found {place}."));
            }
        }
        Outcome::Removed => s.history.push((None, 1)),
        Outcome::Nothing => match op {
            PickOp::Click(_) => app.state.info("Nothing new to pick there."),
            PickOp::Erase(_) => app.state.info("No picked or found object there."),
            _ => {}
        },
        Outcome::Undone => {}
        Outcome::Cleared => app.analysis.count.history.clear(),
        Outcome::Cancelled => app.state.info("Stopped."),
        Outcome::Failed(e) => app.state.error(format!("Picking failed: {e}")),
    }
    if let Some(records) = records {
        rebuild_picks(app, records, keys);
    }
}

/// The settings in force, made from the objects when there are none yet.
fn ensure_settings(app: &mut RvoxApp, objects: &[ObjectRecord]) {
    if app.analysis.settings.is_some() {
        return;
    }
    let Some(volume) = app.state.volume.as_ref() else { return };
    let Some(d) = job::median_diameter(objects, 0.0) else { return };
    let classes = app.analysis.classifier.as_ref().map_or((1, None), |(_, c)| app.analysis.classes_of(c));
    let settings = job::settings_for(volume, d, classes, app.analysis.count.pick.split);
    set_settings(app, settings, true);
}

fn set_settings(app: &mut RvoxApp, settings: CountSettings, own: bool) {
    app.analysis.settings = Some(settings);
    app.analysis.count.own_settings = own;
    app.analysis.count.seen_rules = app.analysis.rules_text();
    app.analysis.touch();
}

/// The table of the picks again, after the picker changed. Decisions of the user stay with
/// their objects.
fn rebuild_picks(app: &mut RvoxApp, mut records: Vec<ObjectRecord>, keys: Vec<[u32; 3]>) {
    let s = &app.analysis.count;
    let key_of = |id: u32| s.keys.get((id as usize).wrapping_sub(1)).copied();
    let mut decided = HashMap::new();
    if let Some(t) = &s.picks {
        for o in t.objects().iter().filter(|o| matches!(o.state, ObjectState::Accepted | ObjectState::Rejected)) {
            if let Some(key) = key_of(o.id) {
                decided.insert(key, (o.state, o.class.clone(), o.count, o.voxels));
            }
        }
    }
    let selected = (s.shown == Shown::Picks).then_some(s.selected).flatten().and_then(key_of);
    for (o, key) in records.iter_mut().zip(&keys) {
        if let Some((state, class, count, voxels)) = decided.get(key)
            && *voxels == o.voxels
        {
            (o.state, o.class, o.count) = (*state, class.clone(), *count);
        }
    }
    let table = if records.is_empty() {
        None
    } else {
        ensure_settings(app, &records);
        let rules = app.analysis.settings.as_ref().map(|s| s.rules).unwrap_or_default();
        Some(ObjectTable::new(records, &rules, "picks"))
    };
    let s = &mut app.analysis.count;
    s.picks = table;
    s.picks_changed = s.picks.is_some();
    if s.picks.is_none() {
        s.picks_result = None;
    }
    s.keys = keys;
    s.edits += 1;
    if s.picks.is_some() {
        s.show(Shown::Picks);
        s.selected = selected.and_then(|k| s.keys.iter().position(|&x| x == k)).map(|i| i as u32 + 1);
    } else if s.other.is_some() {
        s.show(Shown::Other);
    } else {
        s.show(Shown::Picks);
        s.selected = None;
    }
    s.refresh();
    app.state.invalidate_render();
}

// ------------------------------------------------------------- the classifier count

/// The classifier that a count uses now, and its stored version when it has one: the
/// classifier of the training session (trained here, saved or not), else the one in use from
/// the project. No project is needed.
pub(super) fn classifier_for_count(analysis: &super::Analysis) -> Option<(&PixelClassifier, Option<&ClassifierRef>)> {
    let saved = analysis.classifier.as_ref();
    match analysis.train.model().0 {
        // The same trees and the same use of the neighbours: it is that version.
        Some(model) => match saved.filter(|(_, c)| c.same_answers(model)) {
            Some((r, c)) => Some((c, Some(r))),
            None => Some((model, None)),
        },
        None => saved.map(|(r, c)| (c, Some(r))),
    }
}

/// The stored version that gives the answers of `model`, when the classifier in use is that one.
fn saved_version_of(in_use: Option<&(ClassifierRef, PixelClassifier)>, model: Option<&PixelClassifier>) -> Option<Method> {
    let (reference, c) = in_use?;
    c.same_answers(model?).then(|| Method::Classifier(reference.clone()))
}

fn count_label_folder(app: &mut RvoxApp, can_save: bool) -> Option<Arc<LabelScratch>> {
    if can_save
        && !app.analysis.read_only()
        && let (Some(scan), Some(w)) = (&app.analysis.scan, &app.analysis.workspace)
    {
        match w.store().stage_draft_labels(scan) {
            Ok(folder) => return Some(Arc::new(LabelScratch::new(folder))),
            Err(e) => app.state.warn(format!("The voxel labels are kept in a temporary file: {e}")),
        }
    }
    match tempfile::Builder::new().prefix("rvox-count-").tempdir() {
        Ok(folder) => Some(Arc::new(LabelScratch::new(folder))),
        Err(e) => {
            app.state.error(format!("The label folder could not be made: {e}"));
            None
        }
    }
}

fn start_count(app: &mut RvoxApp, ctx: &egui::Context) {
    if app.analysis.count.counting.is_some() || !ready(app) {
        return;
    }
    if app.analysis.predict.is_running() {
        app.state.info("Wait until the prediction of the 3D view has ended.");
        return;
    }
    if let Some(why) = app.analysis.train.not_ready() {
        app.state.info(why);
        return;
    }
    let Some(volume) = app.state.volume.clone() else { return };
    let Some((classifier, classifier_ref)) = classifier_for_count(&app.analysis).map(|(c, r)| (c.clone(), r.cloned())) else {
        app.state.info("Train or load a classifier first.");
        return;
    };
    // The class that the user chose; without a choice, the default class.
    let chosen = app.analysis.chosen_class(&classifier.name);
    let classes = match class_indices(&classifier.classes, chosen) {
        Ok(c) => c,
        Err(name) => {
            app.state.warn(missing_class_words(&name));
            return;
        }
    };
    // Kept from the first count on, so that a later change of class names cannot change it.
    if let Some(class) = classifier.classes.get(usize::from(classes.0))
        && let Err(e) = app.analysis.choose_class(&classifier.name, &class.name)
    {
        app.state.warn(format!("The class to count could not be kept in the project: {e}"));
    }
    // The settings follow the choice and the classes of this classifier.
    if let Some(mut s) = app.analysis.settings {
        let before = (s.particle_class, s.specimen_class);
        (s.particle_class, s.specimen_class) = classes;
        if before != classes {
            let own = app.analysis.count.own_settings;
            set_settings(app, s, own);
        }
    }
    let settings = app.analysis.settings;
    let diameter_um = app
        .analysis
        .workspace
        .as_ref()
        .and_then(|w| w.store().project().target)
        .map(|t| t.diameter_um);

    // Only the voxels of the mask of step 1 get a class.
    let (mask, mask_text) = (app.analysis.mask.mask(), app.analysis.mask.text().unwrap_or_default());

    let Some(folder) = count_label_folder(app, classifier_ref.is_some()) else { return };
    let s = &mut app.analysis.count;
    let labels = folder.labels_path();
    let split = s.pick.split;
    let surface = surface_choice(&s.limits);
    let model = Some(Box::new(classifier.clone()));
    let input = CountInput {
        volume,
        classifier: Some((classifier, super::compute(app))),
        mask,
        labels: labels.clone(),
        settings,
        surface,
        diameter_um,
        split,
        classes,
    };
    let job = CountJob { rx: channel().1, cancel: CancelToken::new(), progress: CountProgress::default(), labels, classifier: classifier_ref, model, recount: None, mask: mask_text, from_mask: false };
    run_job(app, ctx, job, input, Some(folder));
}

/// "Count these objects" of the step Mask: the voxels of a mask are the objects. `rule`: the text
/// of its rule. The step Count opens and shows the progress.
pub(super) fn start_mask_count(app: &mut RvoxApp, ctx: &egui::Context, mask: Arc<rvox_core::BitMask>, rule: String) {
    if !ready(app) {
        return;
    }
    if app.analysis.count.counting.is_some() || app.analysis.predict.is_running() || app.analysis.batch.is_running() {
        app.state.info("Wait until the work on the scan has ended. Then click Count these objects again.");
        return;
    }
    let Some(volume) = app.state.volume.clone() else { return };
    let settings = app.analysis.settings;
    let diameter_um = app.analysis.workspace.as_ref().and_then(|w| w.store().project().target).map(|t| t.diameter_um);
    let Some(folder) = count_label_folder(app, true) else { return };
    let s = &mut app.analysis.count;
    let labels = folder.labels_path();
    let split = s.pick.split;
    let input = CountInput { volume, classifier: None, mask: Some(mask), labels: labels.clone(), settings, surface: None, diameter_um, split, classes: (0, None) };
    let job = CountJob {
        rx: channel().1,
        cancel: CancelToken::new(),
        progress: CountProgress::default(),
        labels,
        classifier: None,
        model: None,
        recount: None,
        mask: rule,
        from_mask: true,
    };
    run_job(app, ctx, job, input, Some(folder));
    super::steps::open(app, super::Step::Count);
}

/// Start the thread of a count; `job` gets its channel and tokens.
fn run_job(app: &mut RvoxApp, ctx: &egui::Context, mut job: CountJob, input: CountInput, scratch: Option<Arc<LabelScratch>>) {
    if (input.classifier.is_some() || input.mask.is_some())
        && let Some(folder) = &scratch
        && let Some(warning) = job::label_space_warning(input.volume.dims(), free_bytes(folder.path()))
    {
        app.state.warn(warning);
    }
    let (tx, rx) = channel();
    let cancel = CancelToken::new();
    let progress = CountProgress::default();
    let (stop, report, ctx) = (cancel.clone(), progress.clone(), ctx.clone());
    std::thread::spawn(move || {
        let job = rvox_session::Job::start(format!("count, {}", input.words()));
        let done = job::run_count(input, &stop, &report);
        match &done {
            Ok(out) => job.ok(format!("{} objects, {} card", out.result.table.objects().len(), if out.used_gpu { "graphics" } else { "no graphics" })),
            Err(e) => job.failed(e),
        }
        let _ = tx.send(done.map(|output| CountDone { output, scratch }));
        ctx.request_repaint();
    });
    (job.rx, job.cancel, job.progress) = (rx, cancel, progress);
    app.analysis.count.counting = Some(job);
}

/// The surface rule that the controls show.
fn surface_choice(limits: &CountState) -> Option<(f64, ShellSide)> {
    match limits.surface {
        SurfaceMode::Off => None,
        SurfaceMode::Near => Some((limits.surface_um, ShellSide::Near)),
        SurfaceMode::Away => Some((limits.surface_um, ShellSide::Away)),
    }
}

/// The classifier count that is shown can be made again from its classes with other settings.
fn can_recount(s: &Screen, settings: &CountSettings) -> bool {
    s.shown == Shown::Other
        && s.other.as_ref().is_some_and(|o| {
            !matches!(o.method, Some(Method::Picks | Method::Mask)) && o.labels.is_some() && o.particle == settings.particle_class + 1
        })
}

/// The user changed the surface rule: keep it in the settings and make the objects of the
/// classifier count again.
fn change_surface(app: &mut RvoxApp, ctx: &egui::Context) {
    let choice = surface_choice(&app.analysis.count.limits);
    let Some(mut settings) = app.analysis.settings else { return };
    // A count that is going was started with the rule of before: stop it.
    let mut before = settings;
    if let Some(job) = app.analysis.count.counting.take_if(|j| j.recount.is_some()) {
        job.cancel.cancel();
        before = job.recount.unwrap_or(before);
    }
    (settings.shell_um, settings.shell_side) = match choice {
        Some((um, side)) => (Some(um), side),
        None => (None, ShellSide::Near),
    };
    if (settings.shell_um, settings.shell_side) == (before.shell_um, before.shell_side) {
        set_settings(app, settings, app.analysis.count.own_settings);
        return;
    }
    let own = app.analysis.count.own_settings;
    set_settings(app, settings, own);
    keep_limits(app);
    recount(app, ctx, before);
}

/// Make the objects of the classifier count that is shown again, from its classes, with the
/// settings in force. `before`: the settings to restore when it does not end well.
fn recount(app: &mut RvoxApp, ctx: &egui::Context, before: CountSettings) {
    let Some(settings) = app.analysis.settings else { return };
    let choice = settings.shell_um.map(|um| (um, settings.shell_side));
    let s = &app.analysis.count;
    if s.counting.is_some() || !can_recount(s, &settings) || !ready(app) {
        return;
    }
    let Some(volume) = app.state.volume.clone() else { return };
    let Some((Some(labels), classifier, model, mask)) = s.other.as_ref().map(|o| {
        let reference = match &o.method {
            Some(Method::Classifier(c)) => Some(c.clone()),
            _ => None,
        };
        (o.labels.clone(), reference, o.model.clone(), o.mask.clone())
    }) else {
        return;
    };
    let input = CountInput {
        volume,
        classifier: None,
        mask: None,
        labels: labels.clone(),
        settings: Some(settings),
        surface: choice,
        diameter_um: None,
        split: settings.split.is_some(),
        classes: (settings.particle_class, settings.specimen_class),
    };
    let job = CountJob { rx: channel().1, cancel: CancelToken::new(), progress: CountProgress::default(), labels, classifier, model, recount: Some(before), mask, from_mask: false };
    let scratch = s.label_scratch();
    run_job(app, ctx, job, input, scratch);
}

/// The label file when it can be read and has the size of the loaded volume.
fn usable_labels(app: &RvoxApp, path: &Path) -> Option<PathBuf> {
    let dims = app.state.volume.as_ref()?.dims();
    let fits = DenseReader::<u8>::open(path).is_ok_and(|r| r.dims() == dims);
    fits.then(|| path.to_path_buf())
}

fn finish_count(app: &mut RvoxApp, done: CountJob, result: rvox_core::Result<CountDone>) {
    let result = result.and_then(|finished| {
        done.cancel.check()?;
        let labels = usable_labels(app, &done.labels).ok_or_else(|| rvox_core::Error::invalid("The voxel labels cannot be read."))?;
        Ok((finished, labels))
    });
    let (CountDone { output, scratch }, labels) = match result {
        Ok(out) => out,
        Err(e) => {
            // The objects shown still belong to the settings of before.
            if let Some(before) = done.recount {
                let own = app.analysis.count.own_settings;
                set_settings(app, before, own);
            }
            match e {
                rvox_core::Error::Cancelled => app.state.info("Count stopped."),
                e => app.state.error(format!("The count failed: {e}")),
            }
            return;
        }
    };
    let CountOutput { result, settings, settings_made, used_gpu } = output;
    if settings_made {
        let mut settings = settings;
        if done.from_mask {
            // The size limits are for all counts; the classes are those of the classifier.
            let classes = classifier_for_count(&app.analysis).map(|(c, _)| app.analysis.classes_of(c));
            (settings.particle_class, settings.specimen_class) = classes.unwrap_or((1, None));
        }
        set_settings(app, settings, true);
    }
    let name = match &done.classifier {
        Some(c) => format!("{} v{}", c.name, c.version),
        None => "the classifier of this session".to_string(),
    };
    let name = if done.mask.is_empty() { name } else { format!("{name} inside the mask") };
    let mut table = result.table;
    let s = &mut app.analysis.count;
    let mut decided = Decided::new();
    let mut saved_result = None;
    if done.recount.is_some()
        && let Some(old) = &mut s.other
    {
        // Objects made again from the same classes are of the same class.
        table.set_counted_class(&old.table.summary().counted_class.clone());
        let before = old.table.summary();
        table.set_neighbours(before.second_pass, before.smoothing);
        table.set_changed(before.changed, &before.changed_most);
        // The label file stays with the new table, and so do the decisions of the user.
        saved_result = old.saved_result.take();
        decided = std::mem::take(&mut old.decided);
        note_decisions(&mut decided, &old.table);
        apply_decisions(&mut table, &decided);
    }
    // A limit that was changed while the thread ran.
    if let Some(now) = app.analysis.settings.map(|s| s.rules)
        && now != *table.rules()
    {
        table.apply_rules(&now);
    }
    let total = table.summary().total;
    let left_out = result.dropped.len();
    s.other = Some(Other {
        table,
        saved_result,
        labels: Some(labels),
        unusable_draft_labels: None,
        scratch,
        particle: settings.particle_class + 1,
        tiling_line: result.tiling_line,
        method: if done.from_mask { Some(Method::Mask) } else { done.classifier.map(Method::Classifier) },
        mask: done.mask,
        model: done.model,
        stored: false,
        changed: true,
        surface: surface_of(&settings),
        dropped: result.dropped,
        decided,
    });
    s.edits += 1;
    s.show(Shown::Other);
    s.method_dialog = None;
    s.draw.remake = true;
    s.selected = None;
    s.refresh();
    let device = if used_gpu { "graphics card" } else { "processor" };
    let sizes = if settings_made { " Size limits were set from the middle object size." } else { "" };
    let noun = if total == 1 { "particle" } else { "particles" };
    if done.from_mask {
        app.state.info(format!("Counted {total} {noun} from the mask.{sizes}"));
    } else if done.recount.is_some() {
        app.state.info(format!("The surface rule leaves out {}. The count is {total} {noun}.", plural(left_out, "object", "objects")));
    } else {
        app.state.info(format!("Counted {total} {noun} with {name} on the {device}.{sizes}"));
    }
    app.state.invalidate_render();
}

// ------------------------------------------------------------- the stored result

/// Read the newest result of the loaded project scan in a thread.
fn start_load(app: &mut RvoxApp, ctx: &egui::Context) {
    let scan = app.analysis.scan.clone();
    let key = (scan.clone(), app.state.volume_gen());
    if app.analysis.count.seen_scan.as_ref() == Some(&key) || !ready(app) {
        return;
    }
    app.analysis.count.seen_scan = Some(key);
    // A stored table of another scan goes away.
    let s = &mut app.analysis.count;
    s.loading = None;
    if s.other.as_ref().is_some_and(|o| o.stored) {
        s.other = None;
        if s.shown == Shown::Other {
            s.show(Shown::Picks);
        }
        s.refresh();
    }
    if draft::restore(app, ctx) {
        return;
    }
    let (Some(scan), Some(w)) = (scan, app.analysis.workspace.as_ref()) else { return };
    let store = w.store();
    let Some(result) = store.newest_result(&scan) else { return };
    if let Some(dataset) = store.dataset(&scan)
        && !result.calibration_matches(dataset.voxel_um)
    {
        app.state.warn("This result used a different voxel size. Count again with the current mask.");
        return;
    }
    let folder = match store.resolve_file(&result.objects_file) {
        Ok(f) => f.parent().map(Path::to_path_buf),
        Err(e) => {
            app.state.error(format!("The stored result cannot be read: {e}"));
            return;
        }
    };
    let Some(folder) = folder else { return };
    let (method, labels) = if result.classifier_name == "picks" {
        (Method::Picks, None)
    } else if result.classifier_name == rvox_project::MASK_NAME {
        (Method::Mask, store.resolve_file(&result.labels_file).ok())
    } else {
        let known = store.project().classifiers.iter().find(|c| {
            c.name == result.classifier_name && c.version == result.classifier_version
        });
        let classifier = known.cloned().unwrap_or_else(|| ClassifierRef {
            name: result.classifier_name.clone(),
            version: result.classifier_version,
            file: PathBuf::new(),
            hash: result.classifier_hash.clone(),
            created: String::new(),
        });
        (Method::Classifier(classifier), store.resolve_file(&result.labels_file).ok())
    };
    let rules = app.analysis.settings.map(|s| s.rules).unwrap_or_default();
    // The rule and the counted class of the stored result, from its record of origin.
    let origin = store
        .resolve_file(&result.objects_file)
        .ok()
        .and_then(|f| std::fs::read_to_string(f.with_file_name("provenance.json")).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|j| j.get("rules")?.as_str().map(str::to_string));
    let surface = origin.as_deref().map_or((None, ShellSide::Near), surface_in_text);
    // The voxels of a mask have the label 1, that of class 0.
    let particle = if matches!(method, Method::Mask) { Some(0) } else { origin.as_deref().and_then(class_in_text) };
    let mask = result.mask.clone();
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let job = rvox_session::Job::start(format!("load stored count, {}", folder.display()));
        let table = ObjectTable::load(&folder, &rules);
        job.result(&table);
        let _ = tx.send(table);
        ctx.request_repaint();
    });
    app.analysis.count.loading = Some(LoadJob { rx, result: result.clone(), method, labels, surface, particle, mask });
}

fn finish_load(app: &mut RvoxApp, done: LoadJob, result: rvox_core::Result<ObjectTable>) {
    let table = match result {
        Ok(t) => t,
        Err(e) => {
            app.state.error(format!("The stored result cannot be read: {e}"));
            return;
        }
    };
    // Objects made since the scan was opened are newer than the stored ones.
    let s = &app.analysis.count;
    if s.picks.is_some() || s.other.is_some() || s.picking.is_some() {
        return;
    }
    if app.analysis.settings.is_none()
        && let Some(volume) = app.state.volume.as_ref()
    {
        let target = app.analysis.workspace.as_ref().and_then(|w| w.store().project().target).map(|t| t.diameter_um);
        if let Some(d) = target.or_else(|| job::median_diameter(table.objects(), 0.0)) {
            let classes = app.analysis.classifier.as_ref().map_or((1, None), |(_, c)| app.analysis.classes_of(c));
            let settings = job::settings_for(volume, d, classes, app.analysis.count.pick.split);
            set_settings(app, settings, true);
        }
    }
    let labels = done.labels.and_then(|p| usable_labels(app, &p));
    // The label value of the class that was counted: the views must show those voxels, also
    // when another class is chosen now.
    let particle = done.particle.or(app.analysis.settings.map(|s| s.particle_class)).unwrap_or(1).saturating_add(1);
    let s = &mut app.analysis.count;
    s.other = Some(Other {
        table,
        saved_result: Some(done.result),
        labels,
        unusable_draft_labels: None,
        scratch: None,
        particle,
        tiling_line: String::new(),
        method: Some(done.method),
        mask: done.mask,
        model: None,
        stored: true,
        changed: false,
        surface: done.surface,
        dropped: Vec::new(),
        decided: Decided::new(),
    });
    s.show(Shown::Other);
    s.method_dialog = None;
    s.draw.remake = true;
    s.refresh();
    app.state.invalidate_render();
}

// ------------------------------------------------------------- save and export

fn save(app: &mut RvoxApp) {
    let settings = app.analysis.settings;
    let s = &mut app.analysis.count;
    let (Some(scan), Some(w)) = (app.analysis.scan.clone(), app.analysis.workspace.as_mut()) else {
        app.state.info("Saving needs an open project and one of its scans. \"Export table...\" writes a file.");
        return;
    };
    let method = match (s.shown, &s.other) {
        (Shown::Other, Some(o)) => match o.method.clone().or_else(|| saved_version_of(app.analysis.classifier.as_ref(), o.model.as_deref())) {
            Some(method) => method,
            None => {
                app.state.info("Save the classifier first (step 2, Train). Then click Save result.");
                return;
            }
        },
        _ => Method::Picks,
    };
    let Some(mut settings) = settings else { return };
    if s.table().is_none() {
        return;
    }
    // A result says which surface rule made its objects, also when another one is set now.
    if s.shown == Shown::Other
        && let Some(o) = &s.other
    {
        (settings.shell_um, settings.shell_side) = o.surface;
        // And which class was counted, also when another one is chosen now.
        if let Some(class) = o.particle.checked_sub(1) {
            settings.particle_class = class;
            settings.specimen_class = settings.specimen_class.filter(|&c| c != class);
        }
    }
    let mask = s.other.as_ref().filter(|_| s.shown == Shown::Other).map_or_else(String::new, |o| o.mask.clone());
    let key = SaveKey { scan: scan.clone(), edits: s.edits, shown: s.shown, method: method.clone(), settings, mask };
    let mut pending = match s.pending_save.take() {
        Some((before, pending)) if before == key => pending,
        _ => match w.store().stage_result(&scan) {
            Ok(pending) => pending,
            Err(e) => {
                app.state.error(format!("The result could not be saved: {e}"));
                return;
            }
        },
    };
    let Some(table) = s.table() else { return };
    let other = s.other.as_ref().filter(|_| s.shown == Shown::Other);
    if other.is_some_and(|o| o.unusable_draft_labels.is_some()) {
        app.state.error("The result could not be saved because the draft's voxel labels cannot be read.");
        return;
    }
    let previous = other.and_then(|o| o.saved_result.as_ref());
    let displayed = s.label_source().map(|(path, _)| path);
    let mut stored_path = None;
    if displayed.is_none()
        && !matches!(method, Method::Picks)
        && let Some(result) = previous
    {
        let found = w.store().resolve_file(&result.labels_file).and_then(|path| match path.symlink_metadata() {
            Ok(_) => Ok(Some(path)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(rvox_core::Error::io(&path, e)),
        });
        match found {
            Ok(path) => stored_path = path,
            Err(e) => {
                app.state.error(format!("The result could not be saved: {e}"));
                return;
            }
        }
    }
    let labels = match (displayed.or(stored_path.as_deref()), previous) {
        (Some(path), Some(result)) => ResultLabels::Existing { path, result },
        (Some(path), None) => ResultLabels::Copy(path),
        (None, _) => ResultLabels::Absent,
    };
    let saved = (|| {
        if let ResultLabels::Copy(source) = &labels
            && let Some(folder) = w.store().staged_result_folder(&pending)?
            && let Ok(info) = source.metadata()
        {
            job::check_label_copy_space(info.len(), free_bytes(folder))?;
        }
        rvox_count::publish_result_in_mask(w.store_mut(), &mut pending, &method, &settings, &key.mask, table, labels)
    })();
    match saved {
        Ok(result) => {
            let total = s.table().map_or(0, |t| t.summary().total);
            s.saved(result, method, w.store().folder());
            let name = w.display_name(&scan);
            app.analysis.touch();
            let noun = if total == 1 { "particle" } else { "particles" };
            app.state.info(format!("Saved the count of {name}: {total} {noun}."));
        }
        Err(e) => {
            s.pending_save = Some((key, pending));
            app.state.error(format!("The result could not be saved: {e}"));
        }
    }
}

/// The name of the scan for the user.
fn scan_name(app: &RvoxApp) -> String {
    if let (Some(w), Some(id)) = (&app.analysis.workspace, &app.analysis.scan) {
        return w.display_name(id);
    }
    match &app.state.volume {
        Some(v) if !v.meta.name.is_empty() => v.meta.name.clone(),
        Some(_) => "this scan".to_string(),
        None => String::new(),
    }
}

fn export_table(app: &mut RvoxApp, ctx: &egui::Context) {
    if app.analysis.count.exporting.is_some() {
        app.state.warn("A file dialog is already open.");
        return;
    }
    let name = format!("{}_objects.csv", scan_name(app));
    let columns = settings_of_table(app).map(|s| s.limit_columns()).unwrap_or_default();
    let Some(table) = app.analysis.count.table() else { return };
    let text = rvox_objects::objects_to_csv_with(table.objects(), &columns);
    let start = app.state.settings.last_open_folder.clone();
    let project_folder = app.analysis.workspace.as_ref().map(|w| w.store().folder().to_path_buf());
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let mut dialog = rfd::FileDialog::new().set_title("Export object table").set_file_name(name);
        if let Some(s) = start.filter(|s| s.exists()) {
            dialog = dialog.set_directory(s);
        }
        let chosen = dialog.add_filter("CSV table", &["csv"]).save_file();
        crate::app::run_log::dialog_path("Export object table", chosen.as_deref());
        let out = chosen.map(|path| {
            super::export_csv::write(&path, project_folder.as_deref(), text.as_bytes())
                .map(|()| path.clone())
                .map_err(|e| format!("{}: {e}", path.display()))
        });
        let _ = tx.send(out);
        ctx.request_repaint();
    });
    app.analysis.count.exporting = Some(rx);
}

// ------------------------------------------------------------- selection and review

/// Show one object: in the middle of the 3-D view, at the crosshair of the slice viewer.
fn select(app: &mut RvoxApp, id: u32) {
    let s = &mut app.analysis.count;
    let Some(centre) = s.table().and_then(|t| t.get(id)).map(|o| o.centroid_vox) else { return };
    s.selected = Some(id);
    s.table_view.selected = Some(id);
    s.review.selected = s.lists.queue.iter().any(|i| i.id == id).then_some(id);
    s.draw.rev += 1;
    let Some(volume) = app.state.volume.clone() else { return };
    let (dims, size) = (volume.dims().as_array(), volume.world_size());
    // World position: the volume is centred on the origin, so
    // world = (voxel position / number of voxels - 0.5) * edge length. Example: voxel
    // position 72 of 96 on an edge of 1.0 is at 0.25.
    app.state.camera.target =
        glam::Vec3::from_array(std::array::from_fn(|a| (centre[a] as f32 / dims[a] as f32 - 0.5) * size[a]));
    for (a, axis) in [Axis::X, Axis::Y, Axis::Z].into_iter().enumerate() {
        app.slice.set_index_of(axis, centre[a].max(0.0) as u32, &volume);
    }
}

/// The user decided about one object.
fn decide(app: &mut RvoxApp, action: ReviewAction) {
    let s = &mut app.analysis.count;
    if let ReviewAction::Show(id) = action {
        select(app, id);
        return;
    }
    let Some(table) = s.table_mut() else { return };
    if let ReviewAction::SetChecked(checked) = action {
        table.set_checked(checked);
        s.touched();
        s.refresh();
        app.analysis.touch();
        app.state.info(if checked {
            "Marked as checked. Save the result to keep the mark."
        } else {
            "The mark is taken back. Save the result to keep this."
        });
        return;
    }
    let done = match action {
        ReviewAction::Accept(id) => table.set_state(id, ObjectState::Accepted),
        ReviewAction::Reject(id) => table.set_state(id, ObjectState::Rejected),
        ReviewAction::SetCount(id, n) => {
            table.set_class(id, if n > 1 { CLASS_CLUMP } else { CLASS_PARTICLE }, n)
        }
        ReviewAction::Show(_) | ReviewAction::SetChecked(_) => false,
    };
    if done {
        s.touched();
        // The panel moves on to the next object of the queue by itself.
        s.selected = None;
        s.refresh();
        app.state.invalidate_render();
    }
}

// ------------------------------------------------------------- hooks

/// The loaded volume changed.
pub(in crate::app) fn on_volume(app: &mut RvoxApp) {
    // The work on the scan that goes away is kept as its draft first.
    draft::flush(app);
    let kept = draft::kept(app);
    let s = &mut app.analysis.count;
    let lost: usize = [Shown::Picks, Shown::Other].into_iter().filter(|&shown| s.changed(shown))
        .filter_map(|shown| s.table_of(shown)).map(|t| t.objects().len()).sum();
    s.stop_work();
    s.draft = Default::default();
    s.picker = Picker::new();
    s.picks = None;
    s.picks_result = None;
    s.other = None;
    s.method_dialog = None;
    s.keys.clear();
    s.history.clear();
    s.counts = (0, 0);
    s.selected = None;
    s.shown = Shown::Picks;
    s.picks_changed = false;
    s.refresh();
    s.draw = Draw { rev: s.draw.rev, drawn_rev: s.draw.rev, ..Draw::default() };
    if let Some(g) = app.gpu.as_mut() {
        g.renderer.clear_overlay();
    }
    // Sizes made from picks say nothing about another scan (a project keeps its own).
    if s.own_settings && app.analysis.workspace.is_none() {
        s.own_settings = false;
        app.analysis.settings = None;
        app.analysis.touch();
    }
    if let Some(v) = &app.state.volume {
        let s = &mut app.analysis.count;
        let max = v.voxel_type().max_value();
        if s.value_max != max {
            // The tolerance is in grey values: scaled to the range of the data, so that 40 of
            // 255 becomes 40 * 257 = 10280 of 65535.
            let old = if s.value_max == 0 { 255 } else { s.value_max };
            s.pick.tolerance = (u64::from(s.pick.tolerance) * u64::from(max) / u64::from(old)) as u32;
            s.value_max = max;
        }
        // A brush of one tenth of the longest edge of the scan.
        let longest = v.physical_size_um().into_iter().fold(0.0, f64::max);
        let range = rvox_ui_analysis::pick::BRUSH_UM_RANGE;
        s.pick.brush_um = (longest / 10.0).clamp(range.0, range.1).round();
    }
    if lost > 0 && kept {
        app.state.info("The count of the scan of before is kept as a draft. It is not saved.");
    } else if lost > 0 {
        app.state.warn(format!(
            "{} dropped: the loaded data changed and the count was not saved.",
            plural(lost, "counted object was", "counted objects were")
        ));
    }
}

/// Once per frame.
pub(in crate::app) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    let s = &mut app.analysis.count;
    if let Some(j) = &s.picking {
        match j.rx.try_recv() {
            Ok(done) => {
                s.picking = None;
                finish_pick(app, done);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                s.picking = None;
                app.state.error("Picking stopped with an error; the picks are lost.");
                rebuild_picks(app, Vec::new(), Vec::new());
            }
        }
    }
    let s = &mut app.analysis.count;
    if let Some(j) = &s.counting {
        match j.rx.try_recv() {
            Ok(result) => {
                if let Some(j) = s.counting.take() {
                    finish_count(app, j, result);
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                if let Some(j) = s.counting.take() {
                    finish_count(app, j, Err(rvox_core::Error::other("the worker stopped unexpectedly")));
                }
            }
        }
    }
    let s = &mut app.analysis.count;
    if let Some(j) = &s.loading {
        match j.rx.try_recv() {
            Ok(result) => {
                if let Some(j) = s.loading.take() {
                    finish_load(app, j, result);
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => s.loading = None,
        }
    }
    let s = &mut app.analysis.count;
    if let Some(rx) = &s.exporting {
        match rx.try_recv() {
            Ok(result) => {
                s.exporting = None;
                match result {
                    Some(Ok(path)) => app.state.info(format!("Object table written to {}.", path.display())),
                    Some(Err(e)) => app.state.error(format!("The table could not be written: {e}")),
                    None => {}
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => s.exporting = None,
        }
    }
    start_load(app, ctx);
    export::poll(app, ctx);

    // The settings changed elsewhere (project screen, training screen).
    let rules = app.analysis.rules_text();
    if rules != app.analysis.count.seen_rules {
        app.analysis.count.seen_rules = rules;
        app.analysis.count.own_settings = false;
        app.analysis.count.pending_save = None;
        if let Some(settings) = app.analysis.settings {
            let s = &mut app.analysis.count;
            s.pick.split = settings.split.is_some();
            if let Some(t) = &mut s.picks {
                t.apply_rules(&settings.rules);
            }
            if let Some(o) = &mut s.other {
                o.table.apply_rules(&settings.rules);
            }
            s.refresh();
        }
    }
    draft::sync(app);
    start_pick(app, ctx);
    update_slice(app, ctx);
    // The whole overlay is taken over when the 3-D view is drawn.
    let count = &app.analysis.count;
    if count.busy() || (count.draw.full.is_some() && app.shows_volume()) {
        repaint_soon(ctx);
    }
}

/// Make the picture of the overlay for the slice that is on the screen.
fn update_slice(app: &mut RvoxApp, ctx: &egui::Context) {
    let shown = app.shows_slices();
    let s = &mut app.analysis.count;
    let Some(volume) = app.state.volume.as_ref() else { return };
    if !shown || (s.shown == Shown::Picks && s.picking.is_some()) {
        return;
    }
    let slice = app.slice.slice_ref();
    if s.draw.slice.as_ref().is_some_and(|(shown, rev, _)| *shown == slice && *rev == s.draw.rev) {
        return;
    }
    let items = s.items(volume.dims(), volume.spacing_um());
    let d = volume.dims();
    let (origin, size, image) = match slice.axis {
        Axis::Z => ([0, 0, slice.index.min(d.z - 1)], [d.x, d.y, 1], [d.x, d.y]),
        Axis::Y => ([0, slice.index.min(d.y - 1), 0], [d.x, 1, d.z], [d.x, d.z]),
        Axis::X => ([slice.index.min(d.x - 1), 0, 0], [1, d.y, d.z], [d.y, d.z]),
    };
    let region = VoxelBox::new(origin, size);
    let block = if items.is_empty() { None } else { s.compose(region, &items, &mut None).ok() };
    let Some(block) = block else {
        s.draw.slice = None;
        return;
    };
    let colors = overlay::colors();
    // A box one voxel thick has the voxels in the order of the pixels of its slice.
    let pixels = block
        .data
        .iter()
        .map(|&k| match usize::from(k).checked_sub(1).and_then(|i| colors.get(i)) {
            Some(c) => Color32::from_rgba_unmultiplied(c[0], c[1], c[2], SLICE_ALPHA),
            None => Color32::TRANSPARENT,
        })
        .collect();
    let picture = egui::ColorImage::new([image[0] as usize, image[1] as usize], pixels);
    let rev = s.draw.rev;
    let texture = match s.draw.slice.take() {
        Some((_, _, mut t)) => {
            t.set(picture, SLICE_TEXTURE_OPTIONS);
            t
        }
        None => ctx.load_texture("count_overlay", picture, SLICE_TEXTURE_OPTIONS),
    };
    s.draw.slice = Some((slice, rev, texture));
}

/// The colours of the objects in the 3-D view.
pub(in crate::app) fn overlay_style() -> rvox_render::OverlayStyle {
    rvox_render::OverlayStyle { colors: overlay::colors(), opacity: 1.0, enabled: true, labelled_only: false }
}

/// Before the 3-D picture is rendered: bring the overlay of the renderer up to date.
pub(in crate::app) fn sync_overlay(app: &mut RvoxApp) {
    let s = &mut app.analysis.count;
    let Some(g) = app.gpu.as_mut() else { return };
    let Some(volume) = app.state.volume.clone() else { return };
    let style = overlay_style();
    let dims = volume.dims();

    // A whole overlay that was made in a thread is ready.
    if let Some(full) = &s.draw.full {
        let result = match full.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(rvox_core::Error::other("the overlay thread stopped")),
        };
        let Some(full) = s.draw.full.take() else { return };
        // The texture of the start of the thread is there, unless it was taken away meanwhile.
        let size = dims.decimated(g.renderer.overlay_factor());
        match result.and_then(|labels| g.renderer.write_overlay_reduced(&g.rs.queue, VoxelBox::of_dims(size), &labels)) {
            Ok(()) => {
                g.renderer.set_overlay_style(&g.rs.queue, &style);
                (s.draw.on_gpu, s.draw.drawn_rev, s.draw.drawn) = (true, full.rev, full.drawn);
                app.state.invalidate_render();
            }
            Err(e) => {
                s.draw.failed = true;
                app.state.error(format!("The objects cannot be shown in the 3-D view: {e}"));
                return;
            }
        }
    }
    let nothing_new = s.draw.drawn_rev == s.draw.rev && !s.draw.remake;
    let picker_away = s.shown == Shown::Picks && s.picking.is_some();
    // A scan that was opened just now is not on the card yet: its objects wait for it.
    if s.draw.failed || nothing_new || picker_away || g.upload.is_some() || g.renderer.volume_dims() != Some(dims) {
        return;
    }
    let items = s.items(dims, volume.spacing_um());
    let signatures: HashSet<Signature> = items.iter().map(Item::signature).collect();
    if s.draw.remake {
        s.draw.remake = false;
        s.draw.on_gpu = false;
        s.draw.drawn.clear();
        g.renderer.clear_overlay();
    }
    if items.is_empty() {
        g.renderer.clear_overlay();
        (s.draw.on_gpu, s.draw.drawn_rev) = (false, s.draw.rev);
        s.draw.drawn.clear();
        app.state.invalidate_render();
        return;
    }
    // The boxes where something appeared, went away or changed its colour.
    let mut dirty: Vec<VoxelBox> = signatures
        .symmetric_difference(&s.draw.drawn)
        .map(|&(origin, size, _, _)| VoxelBox::new(origin, size))
        .collect();
    // An empty texture first: the card may have no room for one byte per voxel, and then the
    // labels are made for a smaller one.
    if !s.draw.on_gpu {
        g.renderer.set_overlay_rank(overlay::rank());
        if let Err(e) = g.renderer.begin_overlay(&g.rs.device, dims) {
            s.draw.failed = true;
            app.state.error(format!("The objects cannot be shown in the 3-D view: {e}"));
            return;
        }
        g.renderer.set_overlay_style(&g.rs.queue, &style);
    }
    let factor = g.renderer.overlay_factor();
    if factor > 1 && app.analysis.told_reduced != Some(app.state.volume_gen()) {
        app.analysis.told_reduced = Some(app.state.volume_gen());
        app.state.info(super::overlay_reduced_words(factor));
    }
    if let Some((path, particle)) = s.label_source()
        && (!s.draw.on_gpu || dirty.len() > MAX_DIRTY_BOXES)
    {
        let (path, items) = (path.to_path_buf(), items.clone());
        let (tx, rx) = channel();
        let cancel = CancelToken::new();
        let stop = cancel.clone();
        let reduce = g.renderer.overlay_reduction();
        let scratch = s.label_scratch();
        std::thread::spawn(move || {
            let result = overlay::compose_file(&path, dims, particle, &items, reduce, &stop);
            drop(scratch);
            let _ = tx.send(result);
        });
        s.draw.full = Some(FullJob { rx, cancel, rev: s.draw.rev, drawn: signatures });
        return;
    }
    let result: rvox_core::Result<()> = (|| {
        if !s.draw.on_gpu {
            s.draw.on_gpu = true;
            dirty = items.iter().map(|i| i.bbox).collect();
        }
        let mut reader = None;
        for &region in &dirty {
            // Voxels that are reduced together are drawn together.
            let region = g.renderer.overlay_box(region);
            let block = s.compose(region, &items, &mut reader)?;
            g.renderer.update_overlay(&g.rs.queue, region, &block.data)?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        s.draw.failed = true;
        app.state.error(format!("The objects cannot be shown in the 3-D view: {e}"));
    }
    (s.draw.drawn_rev, s.draw.drawn) = (s.draw.rev, signatures);
    app.state.invalidate_render();
}

/// Add the rays of the brush at `pos` to the current stroke.
fn spray_at(app: &mut RvoxApp, pos: egui::Pos2, rect: egui::Rect, vp: Vec2) {
    let Some(um) = um_per_point(app, vp) else { return };
    let Some(voxel_um) = app.state.volume.as_ref().map(|v| v.spacing_um().into_iter().fold(f64::INFINITY, f64::min))
    else {
        return;
    };
    let camera = app.state.camera;
    // Brush radius on screen = half the brush width in um / um per screen point.
    // Example: a brush of 200 um at 4 um per point has a radius of 25 points.
    let radius = ((app.analysis.count.pick.brush_um / 2.0 / um) as f32).clamp(0.5, vp.max_element());
    // One ray per voxel as seen on screen, but not denser than 12 rays along the radius or one
    // every 1.5 points.
    let spacing = ((voxel_um / um) as f32).max(radius / 12.0).max(1.5);
    let s = &mut app.analysis.count;
    let fresh = s.stroke.as_ref().is_none_or(|k| k.camera != camera);
    if fresh {
        s.strokes += 1;
        s.stroke = Some(Stroke { id: s.strokes, last: pos, cells: HashSet::new(), camera });
    }
    let Some(stroke) = s.stroke.as_mut() else { return };
    // Brush positions along the way since the last frame, half a radius apart, so that a fast
    // drag leaves no gaps.
    let way = pos - stroke.last;
    let steps = (way.length() / (radius * 0.5).max(spacing)).ceil().clamp(1.0, 64.0) as u32;
    let mut points = Vec::new();
    for i in 0..=steps {
        let at = stroke.last + way * (i as f32 / steps as f32);
        for p in rvox_pick::brush_points([at.x, at.y], radius, spacing) {
            let cell = ((p[0] / spacing).round() as i32, (p[1] / spacing).round() as i32);
            if rect.contains(egui::pos2(p[0], p[1])) && stroke.cells.insert(cell) {
                points.push(Vec2::new(p[0] - rect.min.x, p[1] - rect.min.y));
            }
        }
    }
    stroke.last = pos;
    let id = stroke.id;
    if points.is_empty() {
        return;
    }
    let new: Vec<Ray> = points.into_iter().map(|p| screen_ray(app, p, vp)).collect();
    match app.analysis.count.queue.back_mut() {
        Some(PickOp::Spray { rays, stroke }) if *stroke == id => rays.extend(new),
        _ => app.analysis.count.queue.push_back(PickOp::Spray { rays: new, stroke: id }),
    }
}

/// Finish sampling the current spray stroke. Queued rays still run in `poll`.
pub(in crate::app) fn finish_spray_stroke(app: &mut RvoxApp) {
    app.analysis.count.stroke = None;
}

/// Pointer input of the 3-D viewport. `rect` is the viewport on screen, `vp` its size.
/// Returns true when a pick tool used the left button, so that the camera must not orbit.
pub(in crate::app) fn viewport_input(app: &mut RvoxApp, resp: &egui::Response, rect: egui::Rect, vp: Vec2) -> bool {
    let tool = app.analysis.count.pick.tool;
    if tool == PickTool::Orbit || !ready(app) {
        finish_spray_stroke(app);
        return false;
    }
    let ctx = resp.ctx.clone();
    let (modifiers, primary, others, l) = ctx.input(|i| {
        let p = &i.pointer;
        (i.modifiers, p.primary_down(), p.secondary_down() || p.middle_down(), i.key_down(Key::L))
    });
    // Alt + drag turns the view, Shift carves, L moves the light; the other buttons move the
    // camera.
    if modifiers.alt || modifiers.shift || others || (l && !ctx.egui_wants_keyboard_input()) {
        finish_spray_stroke(app);
        return false;
    }
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    let pos = resp.interact_pointer_pos();
    let pressed = resp.is_pointer_button_down_on() && primary;
    match tool {
        PickTool::Wand | PickTool::Erase => {
            if resp.clicked_by(PointerButton::Primary)
                && let Some(p) = pos
            {
                let ray = screen_ray(app, Vec2::new(p.x - rect.min.x, p.y - rect.min.y), vp);
                let op = if tool == PickTool::Wand { PickOp::Click(ray) } else { PickOp::Erase(ray) };
                app.analysis.count.queue.push_back(op);
            }
        }
        PickTool::Spray => match pos {
            Some(p) if pressed => spray_at(app, p, rect, vp),
            _ => finish_spray_stroke(app),
        },
        PickTool::Orbit => {}
    }
    start_pick(app, &ctx);
    if app.analysis.count.busy() {
        repaint_soon(&ctx);
    }
    pressed || resp.dragged_by(PointerButton::Primary) || resp.clicked_by(PointerButton::Primary)
}

/// Drawn over the 3-D picture: the brush circle and notes of the pick tools.
pub(in crate::app) fn paint_viewport(app: &RvoxApp, painter: &egui::Painter, rect: egui::Rect, vp: Vec2) {
    let s = &app.analysis.count;
    let help = match s.pick.tool {
        PickTool::Orbit => return,
        PickTool::Wand => "Click one object to pick it. Hold Space to turn the view.",
        PickTool::Spray => "Drag over the objects to pick them. Hold Space to turn the view.",
        PickTool::Erase => "Click a picked object to take it away. Hold Space to turn the view.",
    };
    if !ready(app) {
        return;
    }
    let font = egui::FontId::proportional(14.0);
    let galley = painter.layout(help.to_string(), font, Color32::WHITE, (rect.width() - 24.0).max(60.0));
    let at = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.top() + 10.0);
    let back = egui::Rect::from_min_size(at, galley.size()).expand2(egui::vec2(8.0, 4.0));
    painter.rect_filled(back, 4.0, Color32::from_black_alpha(170));
    painter.galley(at, galley, Color32::WHITE);

    let Some(p) = painter.ctx().input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p)) else { return };
    let dark = egui::Stroke::new(3.0, Color32::from_black_alpha(160));
    let light = egui::Stroke::new(1.2, Color32::WHITE);
    for stroke in [dark, light] {
        match s.pick.tool {
            PickTool::Spray => {
                if let Some(um) = um_per_point(app, vp) {
                    painter.circle_stroke(p, ((s.pick.brush_um / 2.0 / um) as f32).max(2.0), stroke);
                }
            }
            PickTool::Wand => {
                for d in [egui::vec2(9.0, 0.0), egui::vec2(0.0, 9.0)] {
                    painter.line_segment([p - d, p + d], stroke);
                }
            }
            PickTool::Erase => {
                for d in [egui::vec2(6.0, 6.0), egui::vec2(6.0, -6.0)] {
                    painter.line_segment([p - d, p + d], stroke);
                }
            }
            PickTool::Orbit => {}
        }
    }
}

/// A line when the screen has nothing to work on. True when it can go on.
fn check_ready(app: &RvoxApp, ui: &mut egui::Ui) -> bool {
    if app.state.volume.is_none() {
        ui.label("Open a scan first.");
    } else if app.state.preview_only {
        ui.label("Wait until the scan has loaded completely.");
    }
    ready(app)
}

/// The tools that pick objects in the 3-D view.
fn pick_part(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let s = &mut app.analysis.count;
    let run = s.picking.as_ref().filter(|j| j.find).map(|j| RunView {
        label: "Looking for similar objects".to_string(),
        fraction: (j.progress.total() > 0).then(|| j.progress.fraction()),
    });
    let view = PickView {
        have_scan: true,
        picks: s.counts.0 as u32,
        found: s.counts.1 as u32,
        can_undo: !s.history.is_empty(),
        value_max: s.value_max,
        run,
    };
    let split = s.pick.split;
    let action = pick_panel(ui, &mut s.pick, &view);
    let new_split = s.pick.split;
    match action {
        Some(PickAction::FindSimilar) => s.queue.push_back(PickOp::FindSimilar),
        Some(PickAction::Undo) => s.queue.push_back(PickOp::Undo),
        Some(PickAction::Clear) => {
            if let Some(j) = &s.picking {
                j.cancel.cancel();
            }
            s.queue.clear();
            s.queue.push_back(PickOp::Clear);
        }
        Some(PickAction::Cancel) => {
            s.queue.clear();
            if let Some(j) = &s.picking {
                j.cancel.cancel();
            }
        }
        None => {}
    }
    if split != new_split
        && let Some(mut settings) = app.analysis.settings
        && let Some(volume) = app.state.volume.as_ref()
    {
        settings.split = new_split
            .then(|| job::target_um(&settings).and_then(|d| job::settings_for(volume, d, (1, None), true).split))
            .flatten();
        let own = app.analysis.count.own_settings;
        set_settings(app, settings, own);
        keep_limits(app);
    }
    start_pick(app, ui.ctx());
}

/// The colours of the views, with their names. `outside`: some objects are left out by the
/// surface rule.
fn legend(ui: &mut egui::Ui, outside: bool) {
    let names = [
        (OVERLAY_PICKED, "picked"),
        (OVERLAY_FOUND, "found"),
        (OVERLAY_CLUMP, "clump"),
        (OVERLAY_REJECTED, "rejected"),
        (OVERLAY_SELECTED, "selected"),
        (OVERLAY_OUTSIDE, "left out by the surface rule"),
    ];
    let colors = overlay::colors();
    let row = ui.horizontal_wrapped(|ui| {
        for (value, name) in names.into_iter().filter(|&(v, _)| v != OVERLAY_OUTSIDE || outside) {
            let c = colors[usize::from(value - 1)];
            ui.spacing_mut().item_spacing.x = 4.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(c[0], c[1], c[2]));
            ui.label(egui::RichText::new(name).small());
            ui.add_space(6.0);
        }
    });
    tip(row.response, "count.legend");
}

/// Where the objects of the table came from, in one line.
fn method_line(s: &Screen, chosen: Option<&str>) -> String {
    match (s.shown, &s.other) {
        (Shown::Other, Some(o)) => {
            let made = match &o.method {
                Some(Method::Picks) => "picks in the 3-D view".to_string(),
                Some(Method::Mask) => "the mask".to_string(),
                Some(Method::Classifier(c)) => format!("the classifier {} v{}", c.name, c.version),
                None => "the classifier of this session, which is not saved".to_string(),
            };
            // How its classes were made.
            let made = match (o.table.summary().second_pass, o.table.summary().smoothing) {
                (false, 0) => made,
                (second, radius) => format!("{made}, {}", rvox_core::neighbours_words(second, radius)),
            };
            let made = match super::train::changed_words(o.table.summary()) {
                Some(words) => format!("{made}: {words}"),
                None => made,
            };
            let made = match rvox_core::ThresholdRule::from_text(&o.mask) {
                Some(rule) if matches!(o.method, Some(Method::Mask)) => format!("{made} ({})", rule.words()),
                Some(rule) => format!("{made}, inside the mask ({})", rule.words()),
                None => made,
            };
            let balls = if o.labels.is_none() { " Objects show as balls of their volume." } else { "" };
            let stored = if o.stored { "Stored result, from " } else { "Counted from " };
            let chosen = chosen.filter(|_| !matches!(o.method, Some(Method::Mask)));
            // Said only when the count is of another class than the one that is chosen now.
            let counted = &o.table.summary().counted_class;
            let other = match chosen {
                Some(now) if !counted.is_empty() && counted != now => {
                    format!(" It counts the class \"{counted}\". Count again to count \"{now}\".")
                }
                _ => String::new(),
            };
            format!("{stored}{made}.{balls}{other}")
        }
        _ => "Counted from your picks in the 3-D view.".to_string(),
    }
}

/// What the surface rule part says: why it cannot be used, or what it does now.
fn surface_view(s: &Screen, settings: Option<&CountSettings>, specimen: Option<Option<u8>>) -> SurfaceView {
    // `specimen`: None = no classifier; Some(None) = the classifier has no specimen class.
    let why_not = match specimen {
        _ if s.is_from_mask() => Some("Off: the objects come from the mask, and a mask has no class for the specimen."),
        None => Some("Needs a classifier with a class for the specimen. It does not act on picked objects alone."),
        Some(None) => {
            Some("The classifier has no class with \"specimen\" in its name, so the program does not know where the specimen is.")
        }
        Some(_) => None,
    };
    let rule_on = settings.is_some_and(|s| s.shell_um.is_some());
    let other_rule = s.shown == Shown::Other
        && s.counting.is_none()
        && s.other.as_ref().zip(settings).is_some_and(|(o, set)| o.surface != surface_of(set));
    let note = match (&s.other, s.shown) {
        _ if other_rule => "This count was made with another surface rule. Count again to apply the rule.".to_string(),
        _ if !rule_on || why_not.is_some() => String::new(),
        (_, Shown::Picks) if s.picks.is_some() => {
            "The rule does not act on the picked objects. It acts on a count from the classifier.".to_string()
        }
        (Some(o), Shown::Other) if o.stored && o.dropped.is_empty() => {
            "Stored result: the objects that the rule left out are not stored. Count again to see them.".to_string()
        }
        (Some(_), Shown::Other) => {
            format!("The rule leaves out {} (red in the views).", plural(s.dropped().len(), "object", "objects"))
        }
        _ => "The rule acts on the next count from the classifier.".to_string(),
    };
    // A distance to start with: the diameter of one particle.
    let start_um = settings.and_then(job::target_um).map_or(50.0, |d| d.round().max(1.0));
    SurfaceView { why_not: why_not.map(str::to_string), note, start_um }
}

/// Why the count that is shown cannot be stored in a project now; `None` = it can, or there
/// is nothing to store.
fn save_blocked(analysis: &super::Analysis) -> Option<String> {
    let s = &analysis.count;
    s.table()?;
    if analysis.workspace.is_none() || analysis.scan.is_none() {
        return Some(
            "Not stored: there is no project for this dataset. The count stays until you close the program or open \
             another dataset. \"Export table...\" writes it to a file."
                .to_string(),
        );
    }
    let unsaved = s.shown == Shown::Other
        && s.other.as_ref().is_some_and(|o| o.method.is_none() && saved_version_of(analysis.classifier.as_ref(), o.model.as_deref()).is_none());
    unsaved.then(|| "Not stored: the classifier is not saved. Save it in step 2, Train. Then click Save result.".to_string())
}

/// What the step shows.
fn view_of(app: &RvoxApp) -> CountView {
    let scan = scan_name(app);
    let counts_with = classifier_for_count(&app.analysis).map(|(_, reference)| match reference {
        Some(r) => format!("Counts with the classifier {} v{}.", r.name, r.version),
        None => "Counts with the classifier of this session, which is not saved.".to_string(),
    });
    let has_classifier = counts_with.is_some();
    // The choice of the class to count, with the classes of the classifier that counts.
    let (classes, class, class_warning) = match classifier_for_count(&app.analysis) {
        Some((c, _)) => {
            let names: Vec<String> = c.classes.iter().map(|k| k.name.clone()).collect();
            match class_indices(&c.classes, app.analysis.chosen_class(&c.name)) {
                Ok((i, _)) => (names, Some(usize::from(i)).filter(|&i| i < c.classes.len()), String::new()),
                Err(name) => (names, None, missing_class_words(&name)),
            }
        }
        None => (Vec::new(), None, String::new()),
    };
    let save_blocked = save_blocked(&app.analysis);
    let mask_line = if has_classifier { super::mask::count_line(app) } else { String::new() };
    let draft_view = draft::view(app);
    let (volume_blocked, volume_run) = (export::why_not(app).map(str::to_string), export::run_view(app));
    let s = &app.analysis.count;
    let table = s.table();
    let summary = table.map(|t| t.summary().clone()).unwrap_or_default();
    let (picked, found) = match (s.shown, table) {
        (Shown::Picks, _) => (s.counts.0 as u32, s.counts.1 as u32),
        (Shown::Other, Some(t)) => {
            let picked = t.objects().iter().filter(|o| o.state == ObjectState::Picked).count() as u32;
            (picked, summary.objects.saturating_sub(picked))
        }
        (Shown::Other, None) => (0, 0),
    };
    let count = table.map(|_| summary.total);
    let specimen = classifier_for_count(&app.analysis).map(|(c, _)| app.analysis.classes_of(c).1);
    let surface = surface_view(&app.analysis.count, app.analysis.settings.as_ref(), specimen);
    let tiling_line = match (s.shown, &s.other) {
        (Shown::Other, Some(o)) => o.tiling_line.clone(),
        _ => String::new(),
    };
    let run = s.counting.as_ref().map(|j| {
        let second = j.progress.second.load(Ordering::Relaxed);
        let skipped = j.progress.skipped.load(Ordering::Relaxed);
        let (label, p) = if second {
            ("Step 2 of 2: making objects", &j.progress.objects)
        } else {
            (if j.from_mask { "Step 1 of 2: writing the voxels of the mask" } else { "Step 1 of 2: giving every voxel a class" }, &j.progress.classify)
        };
        let label = if !second && skipped > 0 { format!("{label} ({})", super::skipped_words(skipped)) } else { label.to_string() };
        RunView { label, fraction: (p.total() > 0).then(|| p.fraction()) }
    });
    CountView {
        scan,
        count,
        picked,
        found,
        clumps: summary.clumps,
        in_clumps: summary.in_clumps,
        rejected: summary.rejected,
        to_review: summary.to_review,
        histogram: s.lists.bins.clone(),
        sphericity: s.lists.round.clone(),
        elongation: s.lists.long.clone(),
        longest: s.lists.longest,
        out_round: s.lists.out_by_shape.0,
        out_long: s.lists.out_by_shape.1,
        surface,
        accent: crate::palette::tint(crate::palette::color_of("Count")),
        clump_rule: app.analysis.settings.as_ref().map(CountSettings::clump_rule),
        shape_start: {
            let start = rvox_objects::ObjectRules::default();
            (start.min_sphericity, start.max_elongation)
        },
        tiling_line,
        has_classifier_result: has_classifier,
        classifier_line: counts_with.unwrap_or_default(),
        classes,
        class,
        class_warning,
        from_mask: s.is_from_mask() || s.counting.as_ref().is_some_and(|j| j.from_mask),
        mask_line,
        save_blocked,
        draft: draft_view,
        volume_blocked,
        volume_run,
        run,
    }
}

/// The controls follow the settings, except while one is being dragged or typed.
fn follow_settings(app: &mut RvoxApp, ui: &egui::Ui) {
    let s = &mut app.analysis.count;
    // The surface controls follow the settings; a choice made before there are settings stays.
    if let Some(settings) = &app.analysis.settings
        && !ui.ctx().egui_wants_keyboard_input()
        && !ui.ctx().input(|i| i.pointer.primary_down())
    {
        s.limits.surface = match (settings.shell_um, settings.shell_side) {
            (None, _) => SurfaceMode::Off,
            (Some(_), ShellSide::Near) => SurfaceMode::Near,
            (Some(_), ShellSide::Away) => SurfaceMode::Away,
        };
        s.limits.surface_um = settings.shell_um.unwrap_or(s.limits.surface_um);
    }
    // The limits follow the settings, except while one is being dragged.
    if s.limits.drag_upper.is_none()
        && s.limits.drag_round.is_none()
        && s.limits.drag_long.is_none()
        && let Some(settings) = &app.analysis.settings
        && !ui.ctx().egui_wants_keyboard_input()
        && !ui.ctx().input(|i| i.pointer.primary_down())
    {
        (s.limits.min_um, s.limits.max_um) = (settings.rules.min_diameter_um, settings.rules.max_diameter_um);
        (s.limits.min_sphericity, s.limits.max_elongation) = (settings.rules.min_sphericity, settings.rules.max_elongation);
    }
}

/// The lines below the count: where the objects come from, and the colours of the views.
fn lines_below(app: &RvoxApp, ui: &mut egui::Ui, counted: bool) {
    if let Some(step) = app.state.volume.as_ref().map(|v| v.meta.decimation).filter(|&s| s > 1) {
        rvox_ui_help::warn_line(ui, &super::reduced_words(step));
    }
    if !counted {
        return;
    }
    let s = &app.analysis.count;
    let chosen = classifier_for_count(&app.analysis)
        .and_then(|(c, _)| class_indices(&c.classes, app.analysis.chosen_class(&c.name)).ok().and_then(|(i, _)| c.classes.get(usize::from(i))))
        .map(|c| c.name.clone());
    ui.add_space(4.0);
    let line = ui.add(egui::Label::new(egui::RichText::new(method_line(s, chosen.as_deref())).small()).wrap());
    tip(line, "count.method");
    legend(ui, !app.analysis.count.dropped().is_empty());
    if let Some(g) = app.gpu.as_ref()
        && app.analysis.count.draw.on_gpu
        && g.renderer.overlay_factor() > 1
    {
        ui.add(egui::Label::new(egui::RichText::new(super::overlay_reduced_words(g.renderer.overlay_factor())).small()).wrap());
    }
}

fn act(app: &mut RvoxApp, ui: &egui::Ui, action: Option<CountAction>) {
    match action {
        Some(CountAction::SetLimits { min_um, max_um }) => {
            change_rules(app, |r| (r.min_diameter_um, r.max_diameter_um) = (min_um, max_um));
        }
        Some(CountAction::SetShape { min_sphericity, max_elongation }) => {
            change_rules(app, |r| (r.min_sphericity, r.max_elongation) = (min_sphericity, max_elongation));
        }
        Some(CountAction::SetClumpRule(on)) => change_settings(app, |s| s.set_clump_rule(on)),
        Some(CountAction::SetSurface) => change_surface(app, ui.ctx()),
        Some(CountAction::CountFromClassifier) => start_count(app, ui.ctx()),
        Some(CountAction::SetClass(i)) => set_count_class(app, i),
        Some(CountAction::SaveResult) => save(app),
        Some(CountAction::LoadDraft) => draft::load(app),
        Some(CountAction::DiscardDraft) => draft::discard(app),
        Some(CountAction::ExportTable) => export_table(app, ui.ctx()),
        Some(CountAction::ExportVolume) => export::open(app),
        Some(CountAction::CancelVolume) => export::cancel(app),
        Some(CountAction::Cancel) => {
            if let Some(j) = &app.analysis.count.counting {
                j.cancel.cancel();
            }
        }
        None => {}
    }
}

/// The user chose the class to count. The count on the screen stays: the settings change, so
/// that a count of another class shows as not current.
fn set_count_class(app: &mut RvoxApp, index: usize) {
    let Some((classifier, class)) = classifier_for_count(&app.analysis)
        .and_then(|(c, _)| Some((c.name.clone(), c.classes.get(index)?.name.clone())))
    else {
        return;
    };
    if let Err(e) = app.analysis.choose_class(&classifier, &class) {
        app.state.warn(format!("The class to count could not be kept in the project: {e}"));
    }
    // Size limits that the program made from the objects of the other class do not fit this one:
    // without a smallest object of a project, the next count makes new ones.
    let target = app.analysis.workspace.as_ref().and_then(|w| w.store().project().target);
    if app.analysis.count.own_settings && target.is_none() {
        app.analysis.count.own_settings = false;
        app.analysis.settings = None;
        app.analysis.count.seen_rules = String::new();
        app.analysis.touch();
        return;
    }
    let classes = classifier_for_count(&app.analysis).map(|(c, _)| app.analysis.classes_of(c));
    if let (Some(classes), Some(mut settings)) = (classes, app.analysis.settings) {
        (settings.particle_class, settings.specimen_class) = classes;
        let own = app.analysis.count.own_settings;
        set_settings(app, settings, own);
    } else {
        app.analysis.touch();
    }
}

/// The user changed a size or shape limit: class the objects of the table again.
fn change_rules(app: &mut RvoxApp, change: impl FnOnce(&mut rvox_objects::ObjectRules)) {
    change_settings(app, |s| change(&mut s.rules));
}

/// The same for a rule that is kept with the settings.
fn change_settings(app: &mut RvoxApp, change: impl FnOnce(&mut CountSettings)) {
    let Some(mut settings) = app.analysis.settings else { return };
    change(&mut settings);
    // Limits that the user set stay with the program.
    set_settings(app, settings, false);
    let s = &mut app.analysis.count;
    if let Some(t) = s.table_mut() {
        t.apply_rules(&settings.rules);
        s.touched();
        s.refresh();
        app.state.invalidate_render();
    }
    keep_limits(app);
}

/// Keep the limits of the project, so that they are there again when it is opened.
fn keep_limits(app: &mut RvoxApp) {
    let (Some(w), Some(settings)) = (app.analysis.workspace.as_ref(), app.analysis.settings) else { return };
    let Some(target) = w.store().project().target else { return };
    if app.analysis.read_only() {
        return;
    }
    let kept = CountLimits::of(&settings, target.diameter_um).text().and_then(|t| w.store().write_count_limits(&t));
    if let Err(e) = kept {
        app.state.warn(format!("The limits of the count could not be kept: {e}"));
    }
}

/// The step Review.
pub(super) fn review_step(app: &mut RvoxApp, ui: &mut egui::Ui) {
    method::control(app, ui);
    if !check_ready(app, ui) {
        return;
    }
    let s = &mut app.analysis.count;
    if s.table().is_none() {
        ui.label("Nothing to review yet. Pick or count objects first.");
        return;
    }
    // The box "I checked this count" shows when nothing waits and no single object was
    // decided: then it is the only way to say that a person looked at the count.
    let checked = s.table().and_then(|t| {
        let marked = t.summary().checked;
        let open = t.review_status() == rvox_core::ReviewStatus::NotStarted && !t.objects().is_empty();
        (marked || open).then_some(marked)
    });
    let view = ReviewView { queue: s.lists.queue.clone(), checked };
    let action = review_panel(ui, &view, &mut s.review);
    ui.separator();
    ui.label(egui::RichText::new("All objects").strong());
    let picked = object_table(ui, &s.lists.rows, &mut s.table_view);
    if let Some(a) = action {
        decide(app, a);
    }
    if let Some(ObjectTableAction::Select(id)) = picked {
        select(app, id);
    }
}

/// The step Count: the count, the tools that pick by hand, and the fold Advanced.
pub(super) fn step(app: &mut RvoxApp, ui: &mut egui::Ui) {
    if !check_ready(app, ui) {
        return;
    }
    if app.analysis.batch.is_running() {
        ui.label("\"Run on all\" is counting. This step is off until it has ended.");
        ui.disable();
    }
    let view = view_of(app);
    follow_settings(app, ui);
    let action = count_panel(ui, &view, &mut app.analysis.count.limits);
    act(app, ui, action);
    lines_below(app, ui, view.count.is_some());
    rvox_ui_help::fold(ui, "count.by-hand", "By hand", "count.pick", |ui| pick_part(app, ui));
    rvox_ui_help::advanced(ui, "count", |ui| {
        let action = count_advanced(ui, &view, &mut app.analysis.count.limits);
        act(app, ui, action);
    });
    // What was changed here is kept at once.
    draft::sync(app);
}

pub(super) fn step_state(app: &RvoxApp) -> StepState {
    let s = &app.analysis.count;
    if s.counting.is_some() {
        return StepState { todo: "counting".into(), ..Default::default() };
    }
    let Some(t) = s.table() else { return StepState { todo: "not run".into(), ..Default::default() } };
    let n = t.summary().total as usize;
    let saved = s.displayed_result().is_some() && !s.changed(s.shown);
    let project = app.analysis.has_project() && app.analysis.scan.is_some();
    let more = if saved { " \u{b7} saved" } else if project { " \u{b7} not saved" } else { "" };
    StepState { lines: vec![StepLine { text: format!("{}{more}", plural(n, "particle", "particles")), warn: false }], todo: String::new() }
}

pub(super) fn review_state(app: &RvoxApp) -> StepState {
    let Some(t) = app.analysis.count.table() else { return StepState { todo: "nothing to review".into(), ..Default::default() } };
    let left = t.summary().to_review;
    if left > 0 {
        return StepState { todo: format!("{left} to review"), ..Default::default() };
    }
    if t.review_status() == rvox_core::ReviewStatus::Reviewed {
        return StepState { lines: vec![StepLine { text: "reviewed".into(), warn: false }], todo: String::new() };
    }
    StepState { todo: "not reviewed".into(), ..Default::default() }
}

/// Write the draft of the open scan now (a project closes).
pub(in crate::app) fn flush_draft(app: &mut RvoxApp) {
    draft::flush(app);
}

pub(super) use draft::{close_status, save_for_close};

/// Dialogs.
pub(in crate::app) fn windows(app: &mut RvoxApp, ctx: &egui::Context) {
    method::window(app, ctx);
    export::windows(app, ctx);
}

/// The program closes. Nothing becomes a result by itself; the draft of the open scan is
/// written and temporary files are removed.
pub(in crate::app) fn on_exit(app: &mut RvoxApp) {
    draft::flush(app);
    let s = &mut app.analysis.count;
    s.stop_work();
    export::on_exit(&mut s.volume_export);
    s.other = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surface_rule_is_read_from_a_settings_text() {
        let mut s = CountSettings::for_object(20.0, 2.5, 1);
        assert_eq!(surface_in_text(&s.text()), (None, ShellSide::Near));
        s.shell_um = Some(30.0);
        assert_eq!(surface_in_text(&s.text()), surface_of(&s));
        s.shell_side = ShellSide::Away;
        assert_eq!(surface_in_text(&s.text()), (Some(30.0), ShellSide::Away));
        // Without a distance the side means nothing.
        s.shell_um = None;
        assert_eq!((surface_of(&s), surface_in_text(&s.text())), ((None, ShellSide::Near), (None, ShellSide::Near)));
        assert_eq!(surface_in_text(""), (None, ShellSide::Near));
    }
}
