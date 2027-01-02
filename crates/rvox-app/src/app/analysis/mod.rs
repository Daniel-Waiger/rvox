//! The analysis screens: project and scans, train a classifier, count objects, compare groups.
//!
//! `app.rs` calls the functions of this module at fixed places (the HOOKS below). Each screen
//! has its own file and its own state (`Screen`); what the screens share is in [`Analysis`].
//!
//! | Hook | Called from | For |
//! |---|---|---|
//! | [`poll`] | `begin_frame` | finished background work, the change of the loaded volume |
//! | [`project::menu`] | the menu bar | the Project menu |
//! | `batch::poll` | `poll` | "Run on all": store what the background thread counted |
//! | [`steps::side`] | the side panel of the Analysis tab | the project line, the steps, All scans |
//! | [`steps::start_page`], [`steps::picture_bar`] | the picture area of the Analysis tab | the page without a project, the choice of the picture |
//! | [`project::central`], [`compare::central`] | the picture area of All scans and Compare | the scan table, the comparison |
//! | [`slice_paint`], [`prepare_slice`], [`train::after_slice`] | the slice viewer | overlays, the brush |
//! | [`count::viewport_input`], [`count::paint_viewport`], [`predict3d::paint_viewport`] | the 3-D viewport | picking, legends |
//! | [`predict3d::sync_overlay`] | before the 3-D picture | the one overlay: the objects, the prediction or the mask |
//! | [`windows`] | `windows` | dialogs of the screens |
//! | [`on_exit`] | `on_exit` | save what is open |

use super::RvoxApp;
use rvox_core::{ClassDef, ClassifierRef, PixelClassifier};
use rvox_measure::SliceRef;
use rvox_ui_slice::SlicePaint;

mod batch;
pub(super) mod compare;
pub(super) mod count;
pub(super) mod export_csv;
pub(super) mod export_folder;
pub(super) mod mask;
pub(super) mod predict3d;
pub(super) mod project;
pub(super) mod recipe;
pub(super) mod steps;
pub(super) mod train;

pub(super) use steps::{Picture, Step};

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
    /// The chosen classes to count that are not in a project file: (project folder, classifier
    /// name) -> class name.
    session_classes: std::collections::BTreeMap<(Option<std::path::PathBuf>, String), String>,
    /// The factor that groups the scans in the tree and in the comparison.
    pub factor: String,
    /// Counts up whenever a screen changes the project, a result or the settings. A screen that
    /// keeps rows or a comparison compares this with the value it saw last.
    pub changes: u64,
    /// Volume generation for which the status line said that the colours in 3D are coarse.
    told_reduced: Option<u64>,
    /// Volume generation that the screens were told about.
    volume_gen: u64,
    /// The step of the Analysis tab that is open, or that was open before it was folded.
    pub step: Step,
    /// The current step is folded. Its picture and its tool stay.
    pub folded: bool,
    /// The picture that the user chose in place of the one of the step.
    pub view: Option<Picture>,
    /// The project line is open.
    pub project_open: bool,
    /// The user chose to work on the loaded scan without a project.
    pub without_project: bool,
    pub project: project::Screen,
    /// "Run on all" of the step All scans.
    batch: batch::Screen,
    /// The step Mask and the mask in use.
    pub mask: mask::Screen,
    pub train: train::Screen,
    pub count: count::Screen,
    /// The prediction of the whole scan in the 3D view.
    pub predict: predict3d::Screen,
    pub compare: compare::Screen,
    recipe: recipe::Screen,
}

impl Analysis {
    pub fn new() -> Self {
        Self {
            workspace: None,
            scan: None,
            classifier: None,
            settings: None,
            session_classes: Default::default(),
            factor: "Group".to_string(),
            changes: 0,
            told_reduced: None,
            volume_gen: u64::MAX,
            step: Step::default(),
            folded: false,
            view: None,
            project_open: false,
            without_project: false,
            project: Default::default(),
            batch: Default::default(),
            mask: Default::default(),
            train: Default::default(),
            count: Default::default(),
            predict: Default::default(),
            compare: Default::default(),
            recipe: Default::default(),
        }
    }

    /// True when an analysis project is open.
    pub fn has_project(&self) -> bool {
        self.workspace.is_some()
    }

    /// A dialog of the screens is open. It takes the keyboard.
    pub fn has_dialog(&self) -> bool {
        self.project.has_dialog() || self.batch.has_dialog() || self.recipe.has_dialog()
    }

    pub(in crate::app) fn recovery_conflict(&self) -> bool {
        self.has_project() || self.has_dialog() || self.project.recovery_conflict()
    }

    /// True when the open project is read-only: another program holds it. Nothing is written.
    pub fn read_only(&self) -> bool {
        self.workspace.as_ref().is_some_and(|w| w.store().is_read_only())
    }

    pub(super) fn blind(&self) -> bool {
        self.workspace.as_ref().is_some_and(|w| w.store().project().blind)
    }

    /// Tell every screen that the project, a result or the settings changed.
    pub fn touch(&mut self) {
        self.changes = self.changes.wrapping_add(1);
    }

    /// The text of the counting settings in force ("" when there are none), for result states.
    pub fn rules_text(&self) -> String {
        self.settings.as_ref().map(|s| s.text()).unwrap_or_default()
    }

    /// The text of the rule of the mask in force: that of the mask of the open scan, else that of
    /// the project; empty without one.
    pub fn mask_text(&self) -> String {
        let of_project = || Some(self.workspace.as_ref()?.store().project().mask?.for_scan().text());
        self.mask.text().or_else(of_project).unwrap_or_default()
    }

    /// The counting settings and the mask in force, to compare stored results with.
    pub fn status_text(&self) -> String {
        rvox_project::with_mask(&self.rules_text(), &self.mask_text())
    }

    /// Name of the classifier in use, for result states.
    pub fn classifier_name(&self) -> Option<&str> {
        self.classifier.as_ref().map(|(r, _)| r.name.as_str())
    }

    pub(in crate::app) fn recovery_recipe(&self) -> (u64, Option<&rvox_count::recipe::Recipe>) {
        self.recipe.recovery_editor()
    }

    pub(in crate::app) fn recover_recipe(&mut self, recipe: rvox_count::recipe::Recipe) {
        self.recipe.seed(recipe);
    }

    pub(in crate::app) fn recovery_class(&self, classifier: &str) -> Option<&str> {
        self.chosen_class(classifier)
    }

    pub(in crate::app) fn recover_class(&mut self, classifier: String, class: String) {
        let folder = self.workspace.as_ref().map(|w| w.store().folder().to_path_buf());
        self.session_classes.insert((folder, classifier), class);
    }
}

/// The class that is counted when the user chose none for a classifier: the class named
/// "Particle" (upper and lower case do not matter); else the first class with "particle",
/// "grain" or "object" in its name; else the SECOND class (the first one is usually the
/// background), or the only class. This is only the start of the choice "Count the class".
pub(super) fn default_count_class(classes: &[ClassDef]) -> u8 {
    let index = |i: Option<usize>| i.and_then(|i| u8::try_from(i).ok());
    let exact = classes.iter().position(|c| c.name.trim().eq_ignore_ascii_case("particle"));
    let words = classes.iter().position(|c| ["particle", "grain", "object"].iter().any(|w| c.name.to_lowercase().contains(w)));
    index(exact).or_else(|| index(words)).unwrap_or(u8::from(classes.len() != 1))
}

/// The counted class and the specimen class. `chosen`: the name that the user chose; `None`
/// takes [`default_count_class`]. The specimen class is the first class with "specimen" in its
/// name that is not the counted one. Error with the name when the chosen class is not there.
pub(super) fn class_indices(classes: &[ClassDef], chosen: Option<&str>) -> Result<(u8, Option<u8>), String> {
    let particle = match chosen {
        Some(name) => classes
            .iter()
            .position(|c| c.name == name)
            .and_then(|i| u8::try_from(i).ok())
            .ok_or_else(|| name.to_string())?,
        None => default_count_class(classes),
    };
    let specimen = classes
        .iter()
        .position(|c| c.name.to_lowercase().contains("specimen"))
        .and_then(|i| u8::try_from(i).ok())
        .filter(|&s| s != particle);
    Ok((particle, specimen))
}

/// The words for a stored class that a classifier does not have any more.
pub(super) fn missing_class_words(name: &str) -> String {
    format!("The class \"{name}\" is not in this classifier. Choose the class to count.")
}

impl Analysis {
    /// The class that the user chose for the classifier of this name; `None`: none yet.
    pub(super) fn chosen_class(&self, classifier: &str) -> Option<&str> {
        let folder = self.workspace.as_ref().map(|w| w.store().folder().to_path_buf());
        let here = self.session_classes.get(&(folder, classifier.to_string()));
        here.or_else(|| self.workspace.as_ref()?.store().project().count_classes.get(classifier)).map(String::as_str)
    }

    /// The counted class and the specimen class of a classifier: of the chosen class, else (also
    /// when the chosen one is not there, and then nothing is counted) of the default class.
    pub(super) fn classes_of(&self, classifier: &PixelClassifier) -> (u8, Option<u8>) {
        class_indices(&classifier.classes, self.chosen_class(&classifier.name))
            .or_else(|_| class_indices(&classifier.classes, None))
            .unwrap_or((0, None))
    }

    /// Keep the choice of the counted class: in the project when it can be written, else until
    /// the program closes. Error when the project file cannot be written.
    pub(super) fn choose_class(&mut self, classifier: &str, class: &str) -> rvox_core::Result<()> {
        let folder = self.workspace.as_ref().map(|w| w.store().folder().to_path_buf());
        let key = (folder, classifier.to_string());
        match self.workspace.as_mut().filter(|w| !w.store().is_read_only()) {
            Some(w) => {
                self.session_classes.remove(&key);
                let classes = &mut w.store_mut().project_mut().count_classes;
                if classes.get(classifier).is_some_and(|c| c == class) {
                    return Ok(());
                }
                classes.insert(classifier.to_string(), class.to_string());
                w.save()
            }
            None => {
                self.session_classes.insert(key, class.to_string());
                Ok(())
            }
        }
    }
}

/// The warning of the screens that paint and count when the scan is loaded reduced.
pub(super) fn reduced_words(step: u32) -> String {
    format!(
        "The scan is loaded at reduced resolution (1/{step}). For work that you keep: click Load options in the section Dataset, set Decimation to 1 and reload."
    )
}

/// The line for a picture whose colours are reduced by `factor` per axis.
pub(super) fn overlay_reduced_words(factor: u32) -> String {
    format!(
        "The colours in 3D have {}, because the graphics card has too little free memory. Counts and exports are not changed.",
        super::crop::share_text(factor)
    )
}

/// Only the empty tiles of the original grid. Occupied ones can become several work tiles.
pub(super) fn skipped_words(skipped: u32) -> String {
    format!("{skipped} empty tiles skipped")
}

/// Where heavy analysis work runs: the graphics card of the window, or the CPU without one.
pub(super) fn compute(app: &RvoxApp) -> rvox_train::Compute {
    match &app.gpu {
        Some(g) => {
            let s = &app.state.settings;
            rvox_train::Compute::gpu(&g.rs.device, &g.rs.queue).with_tiles(s.tiles as usize).on_one_card(!s.all_cards)
        }
        None => rvox_train::Compute::cpu(),
    }
}

/// The same, and all other graphics cards of the same model, for a run over a whole scan. The
/// other cards are opened at the first call, which takes a moment: call this in the thread of
/// the run. The setting "Cards for predictions: One" of the system check and `RVOX_ONE_CARD` (any
/// value, for measurements) keep to the card of the window.
pub(super) fn with_all_cards(compute: rvox_train::Compute) -> rvox_train::Compute {
    type Card = (wgpu::Device, wgpu::Queue);
    static OTHERS: std::sync::Mutex<Vec<(String, Vec<Card>)>> = std::sync::Mutex::new(Vec::new());
    let Some(info) = compute.adapter_info() else { return compute };
    if compute.is_one_card() || std::env::var_os("RVOX_ONE_CARD").is_some() {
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
    // Before the step Train: it then trains and colours inside the new mask.
    mask::poll(app, ctx);
    train::poll(app, ctx);
    // Before the count screen: it then reads a result that the run stored in this frame.
    batch::poll(app, ctx);
    count::poll(app, ctx);
    // After the count screen: it sees the objects that arrived in this frame.
    predict3d::poll(app, ctx);
    compare::poll(app, ctx);
    let project = app.analysis.workspace.as_ref().map(|w| w.store().folder());
    app.analysis.recipe.poll_file_task(project);
}

/// Before a slice is shown: make or refresh its overlay textures.
pub(super) fn prepare_slice(app: &mut RvoxApp, ctx: &egui::Context, volume: &rvox_core::Volume, slice: SliceRef) {
    if app.analysis.mask.is_painting() {
        mask::prepare_slice(app, ctx, volume, slice);
    } else {
        train::prepare_slice(app, ctx, volume, slice);
    }
}

/// What the slice viewer draws over a slice: the overlays of the screens and the brush.
pub(super) fn slice_paint(analysis: &Analysis, slice: SliceRef) -> SlicePaint<'_> {
    if analysis.mask.is_painting() {
        // The kept voxels alone: other colours would be mistaken for them.
        return SlicePaint { below: analysis.mask.layer(slice), ..Default::default() };
    }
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
    recipe::windows(app, ctx);
}

pub(super) struct CloseStatus {
    pub warnings: Vec<&'static str>,
    pub can_save: bool,
    training_can_save: bool,
}

fn save_error(blind: bool, message: &str, error: String) -> String {
    if blind { format!("{message} Check project write access and try again.") } else { error }
}

/// Describe the session using the current UI state. Disk checks run only on Save.
pub(super) fn close_status(app: &RvoxApp) -> CloseStatus {
    let analysis = &app.analysis;
    let mut warnings = Vec::new();
    let writable = analysis.has_project() && !analysis.read_only();
    if analysis.read_only() {
        warnings.push("The analysis project is open read-only.");
    } else if writable {
        warnings.push("The analysis project is open. Save analysis changes checks for pending project edits.");
    }
    let batch_running = analysis.batch.is_running();
    if batch_running {
        warnings.push("Run on all is in progress. Quitting stops the run and keeps the results already finished.");
    }
    let loading = analysis.project.preflight_busy() || (writable && app.state.is_loading());
    if loading {
        warnings.push("An analysis project or scan operation is still in progress.");
    }
    let count_busy = analysis.count.close_status(&mut warnings);
    let (draft_warning, draft_can_save) = count::close_status(app);
    warnings.extend(draft_warning);
    let (training_can_save, training_busy) = train::close_status(app, &mut warnings);
    let mask_busy = mask::close_status(app, &mut warnings);
    let recipe_busy = analysis.recipe.close_status(&mut warnings);
    let predict_busy = analysis.predict.close_status(&mut warnings);
    let busy = batch_running || loading || count_busy || training_busy || mask_busy || recipe_busy || predict_busy;
    CloseStatus { warnings, can_save: (writable || draft_can_save || training_can_save) && !busy, training_can_save }
}

/// Save only the project file and supported drafts for the open project scan.
pub(super) fn save_for_close(app: &mut RvoxApp) -> Result<String, String> {
    let status = close_status(app);
    if !status.can_save {
        return Err("Saving analysis changes is unavailable. Review the analysis items shown in this dialog.".into());
    }
    let blind = app.analysis.blind();
    let mut saved = Vec::new();
    let mut errors = Vec::new();
    if project::save_for_close(app)? {
        saved.push("Analysis project changes saved.");
    }
    match count::save_for_close(app) {
        Ok(true) => saved.push("Count draft updated."),
        Ok(false) => (),
        Err(error) => errors.push(error),
    }
    if status.training_can_save && let Some(workspace) = app.analysis.workspace.as_mut() {
        match workspace.store_mut().refresh_lock() {
            Ok(()) => train::save_for_close(app, &mut saved, &mut errors),
            Err(error) => errors.push(save_error(blind, "Could not verify the project lock for training.", format!("Could not verify the project lock for training. {error}"))),
        }
    }
    if errors.is_empty() {
        if saved.is_empty() {
            saved.push("The project file matches the open project. Check the analysis items before quitting.");
        }
        Ok(saved.join("\n"))
    } else {
        errors.extend(saved.into_iter().map(str::to_string));
        Err(errors.join("\n"))
    }
}

/// The program closes: save what is open.
pub(super) fn on_exit(app: &mut RvoxApp) {
    mask::on_exit(app);
    train::on_exit(app);
    count::on_exit(app);
    predict3d::on_exit(app);
    project::on_exit(app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Forest;
    use rvox_workspace::Workspace;

    fn classifier(names: &[&str]) -> PixelClassifier {
        PixelClassifier {
            name: "k".into(),
            version: 1,
            classes: names.iter().map(|n| ClassDef { name: (*n).into(), color: [0; 3] }).collect(),
            features: Default::default(),
            forest: Forest { num_classes: 1, num_features: 1, tree_roots: vec![], nodes: vec![], leaf_probs: vec![] },
            trained_voxel_um: 1.0,
            training: Default::default(),
            neighbours: Default::default(),
            second: None,
        }
    }

    #[test]
    fn the_choice_is_kept_in_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("p");
        let mut a = Analysis::new();
        a.workspace = Some(Workspace::create(&folder, "p", Some(30.0)).unwrap());
        a.workspace.as_mut().unwrap().save().unwrap();
        // The folder gets the ending of a project.
        let folder = a.workspace.as_ref().unwrap().store().folder().to_path_buf();
        // A project without the field, as older versions wrote it: the default class.
        let file = folder.join("project.json");
        assert!(!std::fs::read_to_string(&file).unwrap().contains("count_classes"));
        let free = classifier(&["air", "wall", "bead"]);
        assert_eq!((a.chosen_class("k"), a.classes_of(&free).0), (None, 1));
        a.choose_class("k", "bead").unwrap();
        assert_eq!((a.chosen_class("k"), a.classes_of(&free).0), (Some("bead"), 2));
        drop(a);
        let mut b = Analysis::new();
        b.workspace = Some(Workspace::open(&folder).unwrap());
        assert_eq!(b.chosen_class("k"), Some("bead"));
        // The class was renamed: nothing may be counted, and the message names it.
        let renamed = classifier(&["air", "wall", "grain"]);
        assert_eq!(class_indices(&renamed.classes, b.chosen_class("k")), Err("bead".to_string()));
        // Without a project the choice lasts for the session.
        let mut c = Analysis::new();
        c.choose_class("k", "wall").unwrap();
        assert_eq!(c.chosen_class("k"), Some("wall"));
    }
}
