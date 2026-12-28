//! The analysis screens: project and scans, train a classifier, count objects, compare groups.
//!
//! `app.rs` calls the functions of this module at fixed places (the HOOKS below). Each screen
//! has its own file and its own state (`Screen`); what the screens share is in [`Analysis`].
//!
//! | Hook | Called from | For |
//! |---|---|---|
//! | [`poll`] | `begin_frame` | finished background work, the change of the loaded volume |
//! | [`project::menu`] | the menu bar | the Project menu |
//! | [`project::left_panel`] | before the side panel | the project tree |
//! | `batch::poll` | `poll` | "Run on all": store what the background thread counted |
//! | [`project::central`], [`compare::central`] | the Datasets and Compare tabs | the scan table, the comparison |
//! | [`project::side`], [`compare::side`] | the side panel of those tabs | their sections |
//! | [`train::sections`] | the side panel of the Slice tab | Classifier, Features, Training |
//! | [`slice_paint`], [`train::prepare_slice`], [`train::after_slice`] | the slice viewer | overlays, the brush |
//! | [`count::sections`] | the side panel of the 3D tab | Pick, Count, Review |
//! | [`predict3d::section`] | the side panel of the 3D tab | Prediction |
//! | [`count::viewport_input`], [`count::paint_viewport`], [`predict3d::paint_viewport`] | the 3-D viewport | picking, legends |
//! | [`predict3d::sync_overlay`] | before the 3-D picture | the one overlay: the objects or the prediction |
//! | [`windows`] | `windows` | dialogs of the screens |
//! | [`on_exit`] | `on_exit` | save what is open |

use super::RvoxApp;
use rvox_core::{ClassDef, ClassifierRef, PixelClassifier};
use rvox_measure::SliceRef;
use rvox_ui_slice::SlicePaint;

mod batch;
pub(super) mod compare;
pub(super) mod count;
pub(super) mod export_folder;
pub(super) mod predict3d;
pub(super) mod project;
pub(super) mod train;

/// What the analysis screens share.
pub(super) struct Analysis {
    /// The open analysis project.
    pub workspace: Option<rvox_workspace::Workspace>,
    /// Id of the project scan that is loaded in the viewer (None: the loaded data is not a
    /// scan of the project).
    pub scan: Option<String>,
    /// The classifier in use: its stored version and the model.
    pub classifier: Option<(ClassifierRef, PixelClassifier)>,
    /// The counting settings in force (size limits, split, shell); None until a target size is known.
    pub settings: Option<rvox_count::CountSettings>,
    /// The factor that groups the scans in the tree and in the comparison.
    pub factor: String,
    /// Counts up whenever a screen changes the project, a result or the settings. A screen that
    /// keeps rows or a comparison compares this with the value it saw last.
    pub changes: u64,
    /// Volume generation that the screens were told about.
    volume_gen: u64,
    pub project: project::Screen,
    /// "Run on all" of the Datasets tab.
    batch: batch::Screen,
    pub train: train::Screen,
    pub count: count::Screen,
    /// The prediction of the whole scan in the 3D view.
    pub predict: predict3d::Screen,
    pub compare: compare::Screen,
}

impl Analysis {
    pub fn new() -> Self {
        Self {
            workspace: None,
            scan: None,
            classifier: None,
            settings: None,
            factor: "Group".to_string(),
            changes: 0,
            volume_gen: u64::MAX,
            project: Default::default(),
            batch: Default::default(),
            train: Default::default(),
            count: Default::default(),
            predict: Default::default(),
            compare: Default::default(),
        }
    }

    /// True when an analysis project is open.
    pub fn has_project(&self) -> bool {
        self.workspace.is_some()
    }

    /// True when the open project is read-only: another program holds it. Nothing is written.
    pub fn read_only(&self) -> bool {
        self.workspace.as_ref().is_some_and(|w| w.store().is_read_only())
    }

    /// Tell every screen that the project, a result or the settings changed.
    pub fn touch(&mut self) {
        self.changes = self.changes.wrapping_add(1);
    }

    /// The text of the counting settings in force ("" when there are none), for result states.
    pub fn rules_text(&self) -> String {
        self.settings.as_ref().map(|s| s.text()).unwrap_or_default()
    }

    /// Name of the classifier in use, for result states.
    pub fn classifier_name(&self) -> Option<&str> {
        self.classifier.as_ref().map(|(r, _)| r.name.as_str())
    }
}

/// Which class holds the objects to count, and which is the specimen, from the class names.
/// Every screen uses this one rule, so that the counting settings of the screens agree.
///
/// Particle class: the class named "Particle" (upper and lower case do not matter); else the
/// first class with "particle", "grain" or "object" in its name; else the SECOND class (the
/// first one is usually the background), or the only class. Specimen class: the first class
/// with "specimen" in its name that is not the particle class.
pub(super) fn class_indices(classes: &[ClassDef]) -> (u8, Option<u8>) {
    let find = |words: &[&str]| {
        classes
            .iter()
            .position(|c| words.iter().any(|w| c.name.to_lowercase().contains(w)))
            .and_then(|i| u8::try_from(i).ok())
    };
    let exact = classes.iter().position(|c| c.name.trim().eq_ignore_ascii_case("particle"));
    let particle = exact
        .and_then(|i| u8::try_from(i).ok())
        .or_else(|| find(&["particle", "grain", "object"]))
        .unwrap_or(u8::from(classes.len() != 1));
    let specimen = find(&["specimen"]).filter(|&s| s != particle);
    (particle, specimen)
}

/// [`class_indices`] of the classifier in use; without a classifier the second class and no
/// specimen (picks do not use the classes).
pub(super) fn classes_in_use(classifier: Option<&PixelClassifier>) -> (u8, Option<u8>) {
    classifier.map_or((1, None), |c| class_indices(&c.classes))
}

/// Where heavy analysis work runs: the graphics card of the window, or the CPU without one.
pub(super) fn compute(app: &RvoxApp) -> rvox_train::Compute {
    match &app.gpu {
        Some(g) => rvox_train::Compute::gpu(&g.rs.device, &g.rs.queue),
        None => rvox_train::Compute::cpu(),
    }
}

/// The same, and all other graphics cards of the same model, for a run over a whole scan. The
/// other cards are opened at the first call, which takes a moment: call this in the thread of
/// the run. `RVOX_ONE_CARD` (any value) keeps to the card of the window, for measurements.
pub(super) fn with_all_cards(compute: rvox_train::Compute) -> rvox_train::Compute {
    type Card = (wgpu::Device, wgpu::Queue);
    static OTHERS: std::sync::Mutex<Vec<(String, Vec<Card>)>> = std::sync::Mutex::new(Vec::new());
    let Some(info) = compute.adapter_info() else { return compute };
    if std::env::var_os("RVOX_ONE_CARD").is_some() {
        return compute;
    }
    let key = format!("{:?} {}", info.backend, info.device_pci_bus_id);
    let Ok(mut known) = OTHERS.lock() else { return compute };
    if let Some((_, cards)) = known.iter().find(|(k, _)| *k == key) {
        return compute.with_helpers(cards.clone());
    }
    let cards = rvox_render::same_model_cards(&info);
    log::info!("{} more graphics card(s) of the model {} for runs over a whole scan", cards.len(), info.name);
    known.push((key, cards.clone()));
    compute.with_helpers(cards)
}

/// Once per frame, before anything is drawn.
pub(super) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    // Before anything is drawn: the panels keep the controls that write off.
    rvox_ui_analysis::common::set_read_only(ctx, app.analysis.read_only());
    let generation = app.state.volume_gen();
    if generation != app.analysis.volume_gen {
        app.analysis.volume_gen = generation;
        project::on_volume(app);
        train::on_volume(app);
        count::on_volume(app);
        predict3d::on_volume(app);
    }
    project::poll(app, ctx);
    train::poll(app, ctx);
    // Before the count screen: it then reads a result that the run stored in this frame.
    batch::poll(app, ctx);
    count::poll(app, ctx);
    // After the count screen: it sees the objects that arrived in this frame.
    predict3d::poll(app, ctx);
    compare::poll(app, ctx);
}

/// What the slice viewer draws over a slice: the overlays of the screens and the brush.
pub(super) fn slice_paint(analysis: &Analysis, slice: SliceRef) -> SlicePaint<'_> {
    let mut paint = analysis.train.paint(slice);
    // The objects of the Count screen take a layer that the Train screen leaves free. The
    // layer below is cut by the wipe line, which is for the prediction only.
    let objects = analysis.count.layer(slice);
    if paint.below.is_none() && paint.wipe.is_none() {
        paint.below = objects;
    } else if paint.above.is_none() {
        paint.above = objects;
    }
    paint
}

/// Dialogs of the screens.
pub(super) fn windows(app: &mut RvoxApp, ctx: &egui::Context) {
    project::windows(app, ctx);
    train::windows(app, ctx);
    count::windows(app, ctx);
    predict3d::windows(app, ctx);
    compare::windows(app, ctx);
}

/// The program closes: save what is open.
pub(super) fn on_exit(app: &mut RvoxApp) {
    train::on_exit(app);
    count::on_exit(app);
    predict3d::on_exit(app);
    project::on_exit(app);
}
