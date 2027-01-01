//! The project: the Project menu, the project line and the table "All scans" of the Analysis tab,
//! the new-project dialog and the window for groups and factors.
//!
//! This screen also keeps the state that all analysis screens share: which project scan is
//! loaded (`Analysis::scan`), the voxel size of that scan on the loaded volume, the counting
//! settings (`Analysis::settings`) and the stored classifier in use.
//!
//! ## The lock
//! A project that is opened is locked (`rvox_project`), so that two programs on one shared
//! folder cannot change it at the same time. When another program holds it, a dialog offers
//! to open it read-only. The lock is released when the project is closed and when the program
//! ends; a program that crashed does not block its own computer.
//!
//! ## Environment variables (for tours and tests; a normal start does not need them)
//! * `RVOX_ANALYSIS_PROJECT=<folder>`: open this project folder at start. When it does not
//!   exist it is made there, with the folder name as its name and a smallest object of
//!   100 um. `.rvoxproj` is added to the folder name when it is missing.
//! * `RVOX_ANALYSIS_ADD_SCAN=<path>`: add this scan to that project (when it is not in it
//!   yet). Several paths can be given, separated as in `PATH` (`:` or, on Windows, `;`).
//!   The dialog "New analysis project" also starts with these scans in its list, because a
//!   tour cannot use the file dialog of the system.

use super::{Analysis, Step};
use super::super::RvoxApp;
// A group has the same colour in the tree, in the table and in the plot of the comparison.
use super::compare::GROUP_COLORS;
use super::train::grey;
use crate::sections::StepState;
use crate::state::AppState;
use rvox_core::{AnalysisProject, ClassifierRef, PixelClassifier, ReviewStatus};
use rvox_count::CountSettings;
use rvox_project::{ProjectStore, ResultStatus, SourceStatus, safe_id};
use rvox_ui_analysis as ui_analysis;
use rvox_ui_analysis::common::write_control;
use rvox_ui_analysis::{
    FactorGroupsView, FactorView, GroupRowView, GroupsAction, GroupsState, GroupsView, LevelView, LockHolderView, LockedAction, LockedView, NewProjectAction, NewProjectState, NewProjectView, NewScanView, ProjectAction, ProjectTreeState,
    GreyMark, ProjectTreeView, ResultMark, ReviewMark, ScanRowView, ScanTableAction, ScanTableState, ScanTableView, SourceMark,
    TreeGroupView, TreeScanView,
};
use rvox_ui_help::{tip, tip_with};
use rvox_workspace::{ScanRow, Workspace};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// Colour of the scans without a level.
const NO_LEVEL_COLOR: [u8; 3] = [110, 110, 110];
/// Smallest object of a project that the environment variable makes, micrometres.
const ENV_DIAMETER_UM: f64 = 100.0;

/// A lock of another computer that nobody refreshed for this long is taken over.
const LOCK_STALE_HOURS: f64 = 1.0;
/// How often the program says that it still has the project open.
const LOCK_HEARTBEAT: Duration = Duration::from_secs(60);

const NO_PROJECT: &str = "No project is open. Use Project > New project... or Project > Open project... first.";

// ------------------------------------------------------------------ state

/// State of the project screens.
#[derive(Default)]
pub(in crate::app) struct Screen {
    /// The environment variables were looked at.
    started: bool,
    /// A file dialog of the system that is open.
    picking: Option<Picking>,
    /// Scans that are being read in the background.
    probes: Vec<ProbeJob>,
    /// The dialog "New analysis project".
    new: Option<NewDialog>,
    /// Counts the new-project dialogs, so that late results of a closed one are dropped.
    new_serial: u64,
    /// The window "Groups and factors".
    groups: Option<GroupsState>,
    /// A project that another program holds, while the dialog asks what to do: its folder
    /// and what the dialog shows.
    locked: Option<(PathBuf, LockedView)>,
    loading_classifier: Option<ClassifierLoad>,
    /// The scan that the user opened from the tree or the table: id and source path.
    opening: Option<(String, PathBuf)>,
    tree_state: ProjectTreeState,
    table_state: ScanTableState,
    /// Tree and table as last read from the project.
    views: Option<Views>,
    /// Smallest object that the user is typing in the side panel.
    diameter_edit: Option<f64>,
    /// Voxel size that the user is typing in the side panel: scan id and micrometres.
    voxel_edit: Option<(String, f64)>,
    /// What the counting settings were filled from.
    filled: Option<Filled>,
    /// The real name of the loaded volume while a blind name stands in: volume generation
    /// and name.
    hidden_name: Option<(u64, String)>,
}

/// Which file dialog is open.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PickFor {
    OpenProject,
    /// The folder of a new project.
    NewFolder,
    /// Scans for the new-project dialog.
    NewScans,
    /// Scan folders for the open project.
    AddScans,
    /// Volume files for the open project.
    AddVolumes,
    /// The new place of the files of a scan.
    Relink(String),
}

struct Picking {
    what: PickFor,
    rx: Receiver<Option<Vec<PathBuf>>>,
}

/// Where the scans of a background read go.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ProbeFor {
    /// The new-project dialog with this serial number.
    Dialog(u64),
    /// The project in this folder.
    Project(PathBuf),
}

/// A scan whose size and voxel size were read.
struct Probed {
    path: PathBuf,
    view: NewScanView,
}

struct ProbeJob {
    to: ProbeFor,
    rx: Receiver<Vec<Result<Probed, String>>>,
}

#[derive(Default)]
struct NewDialog {
    serial: u64,
    state: NewProjectState,
    view: NewProjectView,
    /// The source path of each entry of `view.scans`.
    paths: Vec<PathBuf>,
}

struct ClassifierLoad {
    /// Project folder that the classifier belongs to.
    folder: PathBuf,
    /// Asked for by a click (else: the newest one, loaded when a project is opened).
    asked: bool,
    rx: Receiver<Result<(ClassifierRef, PixelClassifier), String>>,
}

/// Tree and table of the project, read when `Analysis::changes` moved.
struct Views {
    changes: u64,
    tree: ProjectTreeView,
    table: ScanTableView,
}

/// What the counting settings were last filled from.
#[derive(Clone, Debug, PartialEq)]
struct Filled {
    diameter_um: f64,
    voxel_um: f64,
    classifier: Option<(String, u32)>,
}

impl Screen {
    pub(super) fn preflight_busy(&self) -> bool {
        !self.probes.is_empty() || self.opening.is_some() || self.loading_classifier.is_some()
    }

    pub(super) fn recovery_conflict(&self) -> bool {
        self.picking.is_some() || self.preflight_busy()
    }

    /// A recovery scan can keep its opening hint so a selected TIFF slice still identifies
    /// the correct project scan. Other pending project actions must settle before replay.
    pub(in crate::app) fn recovery_replay_conflict(&self) -> bool {
        self.picking.is_some() || !self.probes.is_empty() || self.loading_classifier.is_some() || self.has_dialog()
    }

    /// A dialog that `Esc` closes is open.
    pub(super) fn has_dialog(&self) -> bool {
        self.new.is_some() || self.locked.is_some() || self.groups.is_some()
    }
}

// ------------------------------------------------------------------ hooks

/// The loaded volume changed.
pub(in crate::app) fn on_volume(app: &mut RvoxApp) {
    match_loaded_scan(app);
    // The loader's last message names the scan files. A blind project says its own name.
    if let (Some(w), Some(id)) = (&app.analysis.workspace, &app.analysis.scan)
        && w.store().project().blind
        && !app.state.preview_only
    {
        let text = format!("Loaded {}.", w.display_name(id));
        app.state.info(text);
    }
    // The other screens are told about the volume after this one: they see settings that fit.
    sync_settings(app);
}

/// Once per frame.
pub(in crate::app) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    if !app.analysis.project.started {
        app.analysis.project.started = true;
        start_from_environment(app);
    }
    poll_picking(app);
    poll_probes(app);
    poll_classifier(app);
    sync_settings(app);
    let s = &app.analysis.project;
    if s.picking.is_some() || !s.probes.is_empty() || s.loading_classifier.is_some() {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

/// The items of the Project menu.
pub(in crate::app) fn menu(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let has = app.analysis.has_project();
    if tip(ui.button("New project..."), "menu.project.new").clicked() {
        open_new_dialog(app);
        ui.close();
    }
    if tip(ui.button("Open project..."), "menu.project.open").clicked() {
        pick(app, &ctx, PickFor::OpenProject);
        ui.close();
    }
    if tip(ui.add_enabled(has, egui::Button::new("Close project")), "menu.project.close").clicked() {
        close_project(app);
        ui.close();
    }
    super::recipe::menu(app, ui);
    ui.separator();
    if write_control(ui, has, egui::Button::new("Add scans..."), "menu.project.add-scans").clicked() {
        pick(app, &ctx, PickFor::AddScans);
        ui.close();
    }
    if write_control(ui, has, egui::Button::new("Add volume files..."), "menu.project.add-volumes").clicked() {
        pick(app, &ctx, PickFor::AddVolumes);
        ui.close();
    }
    ui.separator();
    let mut blind = app.analysis.workspace.as_ref().is_some_and(|w| w.store().project().blind);
    if write_control(ui, has, egui::Checkbox::new(&mut blind, "Hide group names"), "menu.project.blind").changed() {
        set_blind(app, blind);
        ui.close();
    }
}

/// One line about the project for the closed project line.
pub(super) fn line_text(app: &RvoxApp) -> String {
    let Some(w) = app.analysis.workspace.as_ref() else { return "No project: nothing is stored".into() };
    let p = w.store().project();
    let n = p.datasets.len();
    let mut text = format!("{} \u{b7} {n} {}", p.name, if n == 1 { "scan" } else { "scans" });
    let groups = p.factors.iter().find(|f| f.name == app.analysis.factor).map_or(0, |f| f.levels.len());
    if p.blind {
        text.push_str(" \u{b7} group names hidden");
    } else if groups > 0 {
        text.push_str(&format!(" \u{b7} {groups} {}", if groups == 1 { "group" } else { "groups" }));
    }
    if let Some(id) = &app.analysis.scan {
        text.push_str(&format!(" \u{b7} open: {}", w.display_name(id)));
    }
    if app.analysis.read_only() {
        text.push_str(" \u{b7} read-only");
    }
    text
}

/// The body of the project line: the scans by group, the smallest object, the folder.
pub(super) fn project_step(app: &mut RvoxApp, ui: &mut egui::Ui) {
    if !app.analysis.has_project() {
        super::steps::no_project(app, ui);
        return;
    }
    refresh(app);
    let selected = selected_scan(app);
    let mut action = None;
    let screen = &mut app.analysis.project;
    if let Some(v) = &screen.views {
        screen.tree_state.selected = selected;
        rvox_ui_help::record_rect(ui.ctx(), "region.project", ui.available_rect_before_wrap().intersect(ui.clip_rect()));
        action = ui_analysis::project_tree(ui, &v.tree, &mut screen.tree_state);
    }
    let ctx = ui.ctx().clone();
    match action {
        Some(ProjectAction::OpenScan(id)) => open_scan(app, &id),
        Some(ProjectAction::AddScans) => pick(app, &ctx, PickFor::AddScans),
        Some(ProjectAction::EditGroups) => open_groups(app),
        None => {}
    }
    ui.separator();
    project_part(app, ui);
}

pub(super) fn scans_state(app: &RvoxApp) -> StepState {
    let Some(w) = app.analysis.workspace.as_ref() else { return StepState { todo: "needs a project".into(), ..Default::default() } };
    if let Some(place) = app.analysis.batch.place() {
        return StepState { todo: place, ..Default::default() };
    }
    let n = w.store().project().datasets.len();
    StepState { todo: format!("{n} {}", if n == 1 { "scan" } else { "scans" }), ..Default::default() }
}

/// The body of "All scans": the table is in the picture area.
pub(super) fn scans_step(app: &mut RvoxApp, ui: &mut egui::Ui) {
    if !app.analysis.has_project() {
        super::steps::needs_project(app, ui, "The table of the scans needs a project.");
        return;
    }
    ui.add(egui::Label::new("The table shows every scan with its group, its state and its count. Click the name of a scan to open it.").wrap());
}

/// The picture area of the step "All scans": the table.
pub(in crate::app) fn central(app: &mut RvoxApp, ui: &mut egui::Ui) {
    refresh(app);
    let selected = selected_scan(app);
    let mut action = None;
    egui::CentralPanel::default().show(ui, |ui| {
        super::batch::progress_area(app, ui);
        let screen = &mut app.analysis.project;
        let Some(v) = &screen.views else {
            ui.label(NO_PROJECT);
            return;
        };
        screen.table_state.selected = selected;
        egui::ScrollArea::vertical().id_salt("analysis_datasets").auto_shrink([false, false]).show(ui, |ui| {
            action = ui_analysis::scan_table(ui, &v.table, &mut screen.table_state);
        });
    });
    let ctx = ui.ctx().clone();
    match action {
        Some(ScanTableAction::Open(id)) => open_scan(app, &id),
        Some(ScanTableAction::SetLevel { scan, factor, level }) => edit(app, |w| w.set_level(&scan, &factor, &level)),
        Some(ScanTableAction::AddScans) => pick(app, &ctx, PickFor::AddScans),
        Some(ScanTableAction::AddFactor) => open_groups(app),
        Some(ScanTableAction::RunAll) => super::batch::open(app),
        Some(ScanTableAction::SetBlind(blind)) => set_blind(app, blind),
        Some(ScanTableAction::Relink(id)) => pick(app, &ctx, PickFor::Relink(id)),
        Some(ScanTableAction::Remove(id)) => remove_scan(app, &id),
        None => {}
    }
}

/// The dialog "Open project..." of the system.
pub(super) fn choose_project(app: &mut RvoxApp, ctx: &egui::Context) {
    pick(app, ctx, PickFor::OpenProject);
}

/// A project of the list on the start page.
pub(super) fn open_recent(app: &mut RvoxApp, folder: &Path) {
    if !folder.join("project.json").is_file() {
        let list = &mut app.state.settings.recent_projects;
        list.retain(|f| f != folder);
        app.state.mark_settings_dirty();
        app.state.error(format!("The project {} is not there any more. It was taken off the list.", folder.display()));
        return;
    }
    show_scans(app);
    open_project_folder(app, folder);
}

/// The Analysis tab with the table of the scans: where a project begins.
fn show_scans(app: &mut RvoxApp) {
    super::steps::go(app, Step::Scans);
    app.analysis.project_open = true;
}

/// Dialogs.
pub(in crate::app) fn windows(app: &mut RvoxApp, ctx: &egui::Context) {
    new_dialog_window(app, ctx);
    groups_window(app, ctx);
    locked_window(app, ctx);
    super::batch::windows(app, ctx);
}

/// The program closes.
pub(in crate::app) fn on_exit(app: &mut RvoxApp) {
    super::batch::on_exit(app);
    save_if_unsaved(app);
    release_lock(app);
}

// ------------------------------------------------------------------ project life

/// Is the project in memory different from `project.json`? Every screen saves after an edit,
/// so this is only the case when such a save failed or was left out.
fn has_unsaved_changes(w: &Workspace) -> bool {
    std::fs::read(w.store().folder().join("project.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<AnalysisProject>(&bytes).ok())
        .is_none_or(|disk| &disk != w.store().project())
}

fn save_if_unsaved(app: &mut RvoxApp) {
    if let Err(error) = save_for_close(app) {
        app.state.error(error);
    }
}

pub(super) fn save_for_close(app: &mut RvoxApp) -> Result<bool, String> {
    let Some(w) = app.analysis.workspace.as_mut().filter(|w| !w.store().is_read_only()) else { return Ok(false) };
    if !has_unsaved_changes(w) {
        return Ok(false);
    }
    let blind = w.store().project().blind;
    w.save().map_err(|e| super::save_error(blind, "Could not save the project.", format!("Could not save the project. {e}")))?;
    Ok(true)
}

fn release_lock(app: &mut RvoxApp) {
    if let Some(w) = app.analysis.workspace.as_mut()
        && let Err(e) = w.store_mut().unlock()
    {
        log::warn!("cannot release the project lock: {e}");
    }
}

/// Forget everything that belongs to the open project. Its lock is released.
fn drop_project(app: &mut RvoxApp) {
    save_if_unsaved(app);
    // Painted labels of the open scan go into the project while it is still locked.
    super::train::flush(app);
    super::count::flush_draft(app);
    let a = &mut app.analysis;
    a.workspace = None;
    a.scan = None;
    a.classifier = None;
    a.settings = None;
    let s = &mut a.project;
    s.views = None;
    s.opening = None;
    s.filled = None;
    s.loading_classifier = None;
    s.diameter_edit = None;
    s.voxel_edit = None;
    s.groups = None;
    s.tree_state = ProjectTreeState::default();
    s.table_state = ScanTableState::default();
    s.probes.retain(|p| !matches!(p.to, ProbeFor::Project(_)));
    a.touch();
    show_names(app);
}

fn close_project(app: &mut RvoxApp) {
    if app.analysis.has_project() {
        drop_project(app);
        // The table and the plot are gone without a project; the start page shows.
        app.analysis.without_project = false;
        super::steps::open(app, Step::Train);
        app.state.info("Project closed.");
    }
}

/// The name that goes into the lock, so that others see who has a project open.
fn user_name() -> String {
    ["USERNAME", "USER"].iter().filter_map(|k| std::env::var(k).ok()).find(|n| !n.trim().is_empty()).unwrap_or_else(|| "unknown user".into())
}

/// What the dialog says about a project that could not be locked.
fn locked_view(folder: &Path, error: &str) -> LockedView {
    LockedView {
        project: folder.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        holder: ProjectStore::lock_info(folder).map(|i| LockHolderView { owner: i.owner, host: i.host, pid: i.pid, since: i.since }),
        error: error.to_string(),
    }
}

/// Lock `w` and make it the open project; a read-only `w` takes no lock. `message` is said
/// when it is installed. False when the lock was not taken: the dialog then asks what to do,
/// and the project of before stays.
fn install_project(app: &mut RvoxApp, mut w: Workspace, message: Option<String>) -> bool {
    let folder = w.store().folder().to_path_buf();
    // The same project again (for example to change one that is open read-only, or one that
    // another program wrote): our own lock must be gone first.
    if app.analysis.workspace.as_ref().is_some_and(|now| same_place(now.store().folder(), &folder)) {
        drop_project(app);
    }
    if !w.store().is_read_only() {
        if let Err(e) = w.store_mut().lock(&user_name(), LOCK_STALE_HOURS) {
            app.analysis.project.locked = Some((folder.clone(), locked_view(&folder, &e.to_string())));
            return false;
        }
        w.store_mut().start_heartbeat(LOCK_HEARTBEAT);
    }
    app.analysis.project.locked = None;
    drop_project(app);
    let factors = &w.store().project().factors;
    if !factors.iter().any(|f| f.name == app.analysis.factor)
        && let Some(first) = factors.first()
    {
        app.analysis.factor = first.name.clone();
    }
    let warnings = w.store().warnings().join("  ");
    app.state.settings.add_recent_project(&folder);
    app.state.mark_settings_dirty();
    app.analysis.workspace = Some(w);
    app.analysis.touch();
    if let Some(message) = message {
        app.state.info(message);
    }
    match_loaded_scan(app);
    sync_settings(app);
    load_newest_classifier(app);
    if !warnings.is_empty() {
        app.state.warn(format!("Project warnings: {warnings}"));
    }
    true
}

/// The dialog of a project that another program holds.
fn locked_window(app: &mut RvoxApp, ctx: &egui::Context) {
    let Some((folder, view)) = &app.analysis.project.locked else { return };
    match ui_analysis::locked_dialog(ctx, view) {
        Some(LockedAction::OpenReadOnly) => {
            let folder = folder.clone();
            app.analysis.project.locked = None;
            match Workspace::open_read_only(&folder) {
                Ok(w) => {
                    let name = w.store().project().name.clone();
                    install_project(app, w, Some(format!("Project {name} opened read-only: nothing can be changed.")));
                }
                Err(e) => app.state.error(format!("Could not open the project {}: {e}", folder.display())),
            }
        }
        Some(LockedAction::Cancel) => app.analysis.project.locked = None,
        None => {}
    }
}

/// Open a project folder: locked for this program, or the dialog when another one holds it.
pub(super) fn open_project_folder(app: &mut RvoxApp, folder: &Path) {
    // The current project is saved first, also when the same folder is opened again.
    save_if_unsaved(app);
    match Workspace::open(folder) {
        Ok(w) => {
            let name = w.store().project().name.clone();
            install_project(app, w, Some(format!("Project {name} opened.")));
        }
        Err(e) => app.state.error(format!("Could not open the project {}: {e}", folder.display())),
    }
}

/// Recovery reads an existing workspace without switching away from any active project or
/// loading its latest classifier. The saved classifier version is verified independently.
pub(in crate::app) fn attach_recovery_workspace(a: &mut Analysis, state: &AppState, w: Workspace, scan: Option<(&str, &Path)>) -> bool {
    if a.workspace.is_some() || !w.store().is_read_only() {
        return false;
    }
    a.project.started = true;
    a.project.opening = scan.map(|(id, path)| (id.to_string(), path.to_path_buf()));
    a.workspace = Some(w);
    a.touch();
    // Establish the project's count settings context before replay replaces its defaults.
    sync_analysis_settings(a, state);
    true
}

pub(in crate::app) fn install_recovery_classifier(app: &mut RvoxApp, pin: ClassifierRef, model: PixelClassifier) {
    app.analysis.classifier = Some((pin, model));
    sync_settings(app);
    app.analysis.touch();
}

/// `RVOX_ANALYSIS_PROJECT` and `RVOX_ANALYSIS_ADD_SCAN`, see the top of this file.
fn start_from_environment(app: &mut RvoxApp) {
    let Some(folder) = std::env::var_os("RVOX_ANALYSIS_PROJECT").filter(|v| !v.is_empty()) else { return };
    let folder = PathBuf::from(folder);
    let mut with_extension = folder.clone().into_os_string();
    with_extension.push(".rvoxproj");
    let with_extension = PathBuf::from(with_extension);
    let existing = [folder.clone(), with_extension].into_iter().find(|f| f.join("project.json").is_file() || f.join("project.json.bak").is_file());
    match existing {
        Some(f) => open_project_folder(app, &f),
        None => {
            let name = folder.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "project".into());
            match Workspace::create(&folder, &name, Some(ENV_DIAMETER_UM)) {
                Ok(w) => {
                    install_project(app, w, None);
                }
                Err(e) => app.state.error(format!("Could not make the project {}: {e}", folder.display())),
            }
        }
    }
    let new: Vec<PathBuf> = environment_scans().into_iter().filter(|p| app.analysis.workspace.as_ref().is_some_and(|w| scan_at(w, p).is_none())).collect();
    if !new.is_empty() {
        add_scans(app, &new);
    }
}

fn environment_scans() -> Vec<PathBuf> {
    std::env::var_os("RVOX_ANALYSIS_ADD_SCAN")
        .map(|v| std::env::split_paths(&v).filter(|p| !p.as_os_str().is_empty()).collect())
        .unwrap_or_default()
}

// ------------------------------------------------------------------ scans

fn same_place(a: &Path, b: &Path) -> bool {
    a == b || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// The id of the project scan whose source is `path`.
fn scan_at(w: &Workspace, path: &Path) -> Option<String> {
    w.store().project().datasets.iter().map(|d| &d.id).find(|id| w.store().dataset_path(id).is_some_and(|p| same_place(&p, path))).cloned()
}

/// Which project scan the loaded volume is (None: it is not one).
fn loaded_scan(app: &RvoxApp) -> Option<String> {
    let w = app.analysis.workspace.as_ref()?;
    let source = app.state.volume.as_ref()?.meta.source.as_deref()?;
    // The scan that the user opened, when this volume comes from it. A scan of a folder with
    // several stacks is stored as its first slice file, and the volume names the folder.
    if let Some((id, path)) = &app.analysis.project.opening
        && w.store().dataset_path(id).is_some_and(|p| same_place(&p, path))
        && (same_place(source, path) || (app.state.dataset_path.as_deref() == Some(path) && path.parent().is_some_and(|d| same_place(source, d))))
    {
        return Some(id.clone());
    }
    scan_at(w, source)
}

/// Set `Analysis::scan` for the loaded volume and give the volume the voxel size of the scan.
fn match_loaded_scan(app: &mut RvoxApp) {
    let scan = loaded_scan(app);
    if let Some(id) = &scan {
        apply_voxel_size(app, id);
    }
    if app.analysis.scan != scan {
        app.analysis.scan = scan;
        app.analysis.touch();
    }
    show_names(app);
}

/// In a blind project the name of the loaded volume (in the Dataset section and in file names
/// of exports) is the blind name of the scan: the real name can tell the group. The real name
/// comes back when the names are shown again.
fn show_names(app: &mut RvoxApp) {
    let blind = match (&app.analysis.workspace, &app.analysis.scan) {
        (Some(w), Some(id)) if w.store().project().blind => Some(w.display_name(id)),
        _ => None,
    };
    let generation = app.state.volume_gen();
    let hidden = &mut app.analysis.project.hidden_name;
    // A name kept for an earlier volume is of no use.
    hidden.take_if(|(g, _)| *g != generation);
    let Some(volume) = app.state.volume.as_mut() else { return };
    match blind {
        Some(name) => {
            if hidden.is_none() {
                *hidden = Some((generation, volume.meta.name.clone()));
            }
            volume.meta.name = name;
        }
        None => {
            if let Some((_, real)) = hidden.take() {
                volume.meta.name = real;
            }
        }
    }
}

/// The voxel size of the loaded volume, when the project knows the scan's voxel size better.
///
/// The formula: `loaded voxel = scan voxel * load step`, for x, y and z. The load step keeps
/// only each step-th voxel, so one stored voxel then stands for a cube of step voxels on each
/// side. Example: a scan with 2.5 um voxels loaded at step 2 has 5 um voxels.
pub(super) fn loaded_voxel_um(scan_voxel_um: [f64; 3], step: u32) -> [f64; 3] {
    scan_voxel_um.map(|v| v * f64::from(step.max(1)))
}

fn apply_voxel_size(app: &mut RvoxApp, id: &str) {
    let Some(w) = app.analysis.workspace.as_ref() else { return };
    // A scan whose files do not say the voxel size keeps what the loader found.
    let Some(entry) = w.store().dataset(id).filter(|_| w.voxel_size_known(id)) else { return };
    let Some(v) = app.state.volume.as_mut() else { return };
    let want = loaded_voxel_um(entry.voxel_um, v.meta.decimation);
    let have = v.spacing_um();
    // The same exact spacing must feed the physical mask here and in batch.
    // Even a small difference can move a cutoff past an integer boundary.
    if want == have {
        if !v.meta.spacing_known {
            v.meta.spacing_known = true;
            app.analysis.mask.calibration_changed();
        }
        return;
    }
    match v.set_spacing_um(want) {
        Ok(()) => {
            v.meta.spacing_known = true;
            app.analysis.mask.calibration_changed();
            app.state.invalidate_render();
            app.state.info(format!("Voxel size of the project used: {} µm.", ui_analysis::common::short(want[0], 3)));
        }
        Err(e) => app.state.error(format!("The voxel size of the project cannot be used: {e}")),
    }
}

/// The scan that the tree and the table mark.
fn selected_scan(app: &RvoxApp) -> Option<String> {
    match &app.analysis.project.opening {
        Some((id, _)) if app.state.is_loading() => Some(id.clone()),
        _ => app.analysis.scan.clone(),
    }
}

/// Load a scan of the project in the viewer.
fn open_scan(app: &mut RvoxApp, id: &str) {
    let Some(w) = app.analysis.workspace.as_ref() else { return };
    let name = w.display_name(id);
    let blind = w.store().project().blind;
    let Some(path) = w.store().dataset_path(id) else { return };
    if !path.exists() {
        // The path would tell the group in a blind project.
        let place = if blind { String::new() } else { format!(" at {}", path.display()) };
        app.state.error(format!("The files of {name} are not{place} where the project expects them. Use Relink in the table of All scans."));
        return;
    }
    if app.analysis.scan.as_deref() == Some(id) && !app.state.is_loading() {
        app.state.info(format!("{name} is open already."));
        return;
    }
    app.analysis.project.opening = Some((id.to_string(), path.clone()));
    app.state.open_path(&path);
    if blind {
        app.state.info(format!("Opening {name} ..."));
    }
}

/// Say so and give true when the project is read-only. The controls that change a project are
/// off then; this is for the ways that are not a control.
fn refused_read_only(app: &mut RvoxApp) -> bool {
    let refused = app.analysis.read_only();
    if refused {
        app.state.warn("The project is open read-only: nothing was changed.");
    }
    refused
}

/// Change the project, save it at once and tell the screens.
fn edit(app: &mut RvoxApp, change: impl FnOnce(&mut Workspace) -> rvox_core::Result<()>) {
    if refused_read_only(app) {
        return;
    }
    let Some(w) = app.analysis.workspace.as_mut() else { return };
    let result = change(w).map_err(|e| e.to_string()).and_then(|()| w.save().map_err(|e| format!("Could not save the project: {e}")));
    app.analysis.touch();
    if let Err(e) = result {
        app.state.error(e);
    }
}

fn set_blind(app: &mut RvoxApp, blind: bool) {
    if refused_read_only(app) {
        return;
    }
    edit(app, |w| {
        w.set_blind(blind);
        Ok(())
    });
    show_names(app);
    // This also takes a message with a real name off the status bar.
    app.state.info(if blind { "Group names are hidden." } else { "Group names are shown." });
}

/// Add scans to the open project and save it.
pub(in crate::app) fn add_scans(app: &mut RvoxApp, paths: &[PathBuf]) {
    if refused_read_only(app) {
        return;
    }
    let Some(w) = app.analysis.workspace.as_mut() else { return };
    let warnings_before = w.store().warnings().len();
    let (mut added, mut there, mut errors) = (0, 0, Vec::new());
    for path in paths {
        if scan_at(w, path).is_some() {
            there += 1;
            continue;
        }
        match w.add_scan(path) {
            Ok(_) => added += 1,
            Err(e) => errors.push(e.to_string()),
        }
    }
    if added > 0
        && let Err(e) = w.save()
    {
        errors.push(format!("could not save the project: {e}"));
    }
    let warnings: Vec<String> = w.store().warnings()[warnings_before..].to_vec();
    app.analysis.touch();
    let mut text = format!("{added} scan(s) added to the project.");
    if there > 0 {
        text.push_str(&format!(" {there} were in it already."));
    }
    if warnings.is_empty() {
        app.state.info(text);
    } else {
        app.state.warn(format!("{text} {}", warnings.join("  ")));
    }
    if !errors.is_empty() {
        app.state.error(format!("Some scans could not be added:\n{}", errors.join("\n")));
    }
    match_loaded_scan(app);
}

fn remove_scan(app: &mut RvoxApp, id: &str) {
    if refused_read_only(app) {
        return;
    }
    if app.analysis.scan.as_deref() == Some(id) {
        app.analysis.scan = None;
    }
    edit(app, |w| w.remove_scan(id));
    match_loaded_scan(app);
}

fn relink(app: &mut RvoxApp, id: &str, to: &Path) {
    if refused_read_only(app) {
        return;
    }
    let Some(w) = app.analysis.workspace.as_mut() else { return };
    let name = w.display_name(id);
    let status = w.relink_scan(id, to);
    let saved = w.save();
    app.analysis.touch();
    match status {
        Ok(SourceStatus::Found) => app.state.info(format!("{name} points at its files again.")),
        Ok(SourceStatus::Changed) => app.state.warn(format!("{name} points at the new place, but the files there are not the ones that were added.")),
        Ok(SourceStatus::Missing) => app.state.error(format!("Nothing is at {}. {name} was not changed.", to.display())),
        Err(e) => app.state.error(format!("Could not relink {name}: {e}")),
    }
    if let Err(e) = saved {
        app.state.error(format!("Could not save the project: {e}"));
    }
    match_loaded_scan(app);
}

// ------------------------------------------------------------------ shared settings

/// The counting settings for a smallest object. `classes`: the counted class and the specimen
/// class of the classifier in use ([`super::Analysis::classes_of`]).
pub(super) fn default_settings(diameter_um: f64, voxel_um: f64, classes: (u8, Option<u8>)) -> CountSettings {
    let mut s = CountSettings::for_object(diameter_um, voxel_um, classes.0);
    s.specimen_class = classes.1;
    s
}

/// The smallest voxel edge of the loaded volume, micrometres.
fn smallest_edge(voxel_um: [f64; 3]) -> f64 {
    voxel_um.into_iter().fold(f64::INFINITY, f64::min)
}

/// Fill `Analysis::settings` from the smallest object of the project and the voxel size.
///
/// The voxel size is that of the loaded volume when it is a scan of the project (not its small
/// preview). Other data in the viewer must not change the settings, or every stored result
/// would show as older: the voxel size of before is kept then, and without one the voxel size
/// of the first scan of the project is used.
///
/// Filled when there are none, when the smallest object changed (then all anew) and when the
/// voxel size changed (then the size limits, the classes and the shell of before are kept:
/// they do not depend on the voxel size and the user may have set them). A new classifier only
/// moves the particle and the specimen class.
fn sync_settings(app: &mut RvoxApp) {
    sync_analysis_settings(&mut app.analysis, &app.state);
}

fn sync_analysis_settings(a: &mut Analysis, state: &AppState) {
    let Some(w) = a.workspace.as_ref() else { return };
    let project = w.store().project();
    let Some(target) = project.target else { return };
    let scan_is_loaded = a.scan.is_some() && !state.preview_only;
    let loaded = state.volume.as_ref().filter(|_| scan_is_loaded).map(|v| smallest_edge(v.spacing_um()));
    let kept = a.project.filled.as_ref().map(|f| f.voxel_um);
    let Some(voxel_um) = loaded.or(kept).or_else(|| project.datasets.first().map(|d| smallest_edge(d.voxel_um))) else { return };
    let now = Filled {
        diameter_um: target.diameter_um,
        voxel_um,
        classifier: a.classifier.as_ref().map(|(r, _)| (r.name.clone(), r.version)),
    };
    let before = a.project.filled.replace(now.clone());
    if a.settings.is_some() && before.as_ref() == Some(&now) {
        return;
    }
    // Without a classifier (picks only) the classes are not used.
    let classes = a.classifier.as_ref().map_or((1, None), |(_, c)| a.classes_of(c));
    let same_object = before.as_ref().is_some_and(|b| b.diameter_um == now.diameter_um);
    let same_voxel = before.as_ref().is_some_and(|b| (b.voxel_um - now.voxel_um).abs() <= 1e-9 * now.voxel_um);
    let same_classifier = before.as_ref().is_some_and(|b| b.classifier == now.classifier);
    let changed = match a.settings.as_mut() {
        Some(s) if same_object && same_voxel => {
            let changed = !same_classifier && (s.particle_class, s.specimen_class) != classes;
            if changed {
                (s.particle_class, s.specimen_class) = classes;
            }
            changed
        }
        old => {
            let mut new = default_settings(now.diameter_um, now.voxel_um, classes);
            // A project that was just opened: the limits that the user set in it before.
            if old.is_none()
                && before.is_none()
                && let Some(kept) = w.store().read_count_limits().and_then(|t| rvox_count::CountLimits::read(&t, now.diameter_um))
            {
                kept.apply(&mut new);
            }
            if let Some(old) = old.filter(|_| same_object) {
                new.rules = old.rules;
                new.shell_um = old.shell_um;
                new.shell_side = old.shell_side;
                if same_classifier {
                    (new.particle_class, new.specimen_class) = (old.particle_class, old.specimen_class);
                }
                if old.split.is_none() {
                    new.split = None;
                }
            }
            a.settings = Some(new);
            true
        }
    };
    if changed {
        a.touch();
    }
}

// ------------------------------------------------------------------ classifiers

fn start_classifier_load(app: &mut RvoxApp, name: String, version: u32, asked: bool) {
    let Some(w) = app.analysis.workspace.as_ref() else { return };
    let folder = w.store().folder().to_path_buf();
    let (tx, rx) = channel();
    let at = folder.clone();
    std::thread::spawn(move || {
        let load = || -> rvox_core::Result<(ClassifierRef, PixelClassifier)> {
            let store = ProjectStore::open_read_only(&at)?;
            let model = store.load_classifier(&name, version)?;
            let entry = store.project().classifiers.iter().find(|c| c.name == name && c.version == version);
            let entry = entry.cloned().ok_or_else(|| rvox_core::Error::NotFound(format!("no classifier {name:?} version {version}")))?;
            Ok((entry, model))
        };
        let job = rvox_session::Job::start(format!("load classifier {name} version {version}"));
        let done = load().map_err(|e| e.to_string());
        job.result(&done);
        let _ = tx.send(done);
    });
    app.analysis.project.loading_classifier = Some(ClassifierLoad { folder, asked, rx });
}

/// The classifiers of a project, the newest first.
fn newest_first(classifiers: &[ClassifierRef]) -> Vec<ClassifierRef> {
    let mut list = classifiers.to_vec();
    // RFC 3339 times in UTC sort as text.
    list.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| b.version.cmp(&a.version)).then_with(|| a.name.cmp(&b.name)));
    list
}

fn load_newest_classifier(app: &mut RvoxApp) {
    let Some(w) = app.analysis.workspace.as_ref() else { return };
    let Some(newest) = newest_first(&w.store().project().classifiers).into_iter().next() else { return };
    start_classifier_load(app, newest.name, newest.version, false);
}

fn poll_classifier(app: &mut RvoxApp) {
    let Some(load) = &app.analysis.project.loading_classifier else { return };
    let result = match load.rx.try_recv() {
        Ok(r) => r,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err("the reader stopped".to_string()),
    };
    let asked = load.asked;
    let folder = load.folder.clone();
    app.analysis.project.loading_classifier = None;
    if app.analysis.workspace.as_ref().is_none_or(|w| w.store().folder() != folder) {
        return;
    }
    match result {
        // A classifier that another screen made in the meantime is not replaced unasked.
        Ok(found) if asked || app.analysis.classifier.is_none() => {
            app.state.info(format!("Classifier {} v{} is in use.", found.0.name, found.0.version));
            app.analysis.classifier = Some(found);
            sync_settings(app);
            app.analysis.touch();
        }
        Ok(_) => {}
        Err(e) => app.state.error(format!("Could not load the classifier: {e}")),
    }
}

// ------------------------------------------------------------------ file dialogs

/// Open a file dialog of the system in its own thread.
fn pick(app: &mut RvoxApp, ctx: &egui::Context, what: PickFor) {
    if app.analysis.project.picking.is_some() {
        app.state.warn("A file dialog is already open.");
        return;
    }
    let start = app.state.settings.last_open_folder.clone();
    // A scan that is one file is looked for with a file dialog, else with a folder dialog.
    let relink_file = match (&what, &app.analysis.workspace) {
        (PickFor::Relink(id), Some(w)) => w.store().dataset_path(id).is_some_and(|p| rvox_formats::is_volume_file(&p)),
        _ => false,
    };
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    let kind = what.clone();
    std::thread::spawn(move || {
        let mut d = rfd::FileDialog::new();
        if let Some(s) = start.filter(|s| s.exists()) {
            d = d.set_directory(s);
        }
        let volumes = |d: rfd::FileDialog| d.add_filter("Volume files", &["nrrd", "nhdr", "mhd", "mha", "tif", "tiff", "raw", "vol"]).add_filter("All files", &["*"]);
        let one = |p: Option<PathBuf>| p.map(|p| vec![p]);
        let out = match kind {
            PickFor::OpenProject => one(d.set_title("Open analysis project folder").pick_folder()),
            PickFor::NewFolder => one(d.set_title("Folder of the new project").pick_folder()),
            PickFor::NewScans | PickFor::AddScans => d.set_title("Choose scan folders").pick_folders(),
            PickFor::AddVolumes => volumes(d.set_title("Choose volume files")).pick_files(),
            PickFor::Relink(_) if relink_file => one(volumes(d.set_title("Find the volume file of the scan")).pick_file()),
            PickFor::Relink(_) => one(d.set_title("Find the folder of the scan").pick_folder()),
        };
        match &out {
            Some(paths) => paths.iter().for_each(|p| crate::app::run_log::dialog_path("Choose in the project screen", Some(p))),
            None => crate::app::run_log::dialog_path("Choose in the project screen", None),
        }
        let _ = tx.send(out);
        ctx.request_repaint();
    });
    app.analysis.project.picking = Some(Picking { what, rx });
}

fn poll_picking(app: &mut RvoxApp) {
    let Some(p) = &app.analysis.project.picking else { return };
    let chosen = match p.rx.try_recv() {
        Ok(c) => c,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => None,
    };
    let what = p.what.clone();
    app.analysis.project.picking = None;
    let Some(paths) = chosen.filter(|p| !p.is_empty()) else { return };
    match what {
        PickFor::OpenProject => {
            show_scans(app);
            open_project_folder(app, &paths[0]);
        }
        PickFor::NewFolder => {
            if let Some(d) = app.analysis.project.new.as_mut() {
                d.state.folder = project_folder_in(&paths[0], &d.state.name).display().to_string();
                d.view.error = None;
            }
        }
        PickFor::NewScans => {
            if let Some(serial) = app.analysis.project.new.as_ref().map(|d| d.serial) {
                start_probe(app, ProbeFor::Dialog(serial), paths);
            }
        }
        PickFor::AddScans | PickFor::AddVolumes => {
            if let Some(folder) = app.analysis.workspace.as_ref().map(|w| w.store().folder().to_path_buf()) {
                start_probe(app, ProbeFor::Project(folder), paths);
            }
        }
        PickFor::Relink(id) => relink(app, &id, &paths[0]),
    }
}

/// The folder of a new project when the user chose `chosen`: that folder when it is empty or a
/// project folder name already, else a new folder inside it.
fn project_folder_in(chosen: &Path, name: &str) -> PathBuf {
    let is_project_name = chosen.extension().is_some_and(|e| e.eq_ignore_ascii_case("rvoxproj"));
    let is_empty = std::fs::read_dir(chosen).is_ok_and(|mut entries| entries.next().is_none());
    if is_project_name || is_empty {
        return chosen.to_path_buf();
    }
    let name = if name.trim().is_empty() { "project".to_string() } else { safe_id(name.trim()) };
    chosen.join(format!("{name}.rvoxproj"))
}

// ------------------------------------------------------------------ reading scans

/// Bytes of one voxel of a scan (1 or 2), from the header of its first slice or of the file.
fn bytes_per_voxel(path: &Path) -> u8 {
    let bytes = if path.is_file() && rvox_formats::is_volume_file(path) {
        match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
            Some("raw" | "vol") => rvox_formats::guess_raw_spec(path).map_or(1, |s| s.voxel.bytes()),
            Some("tif" | "tiff") => rvox_decode::probe(path).map_or(1, |i| i.voxel.bytes()),
            // NRRD and MetaImage: the type is a line of the text header.
            _ => {
                let mut head = Vec::new();
                if let Ok(file) = std::fs::File::open(path) {
                    let _ = std::io::Read::read_to_end(&mut std::io::Read::take(file, 4096), &mut head);
                }
                let head = String::from_utf8_lossy(&head).to_lowercase();
                if ["ushort", "uint16", "unsigned short"].iter().any(|t| head.contains(t)) { 2 } else { 1 }
            }
        }
    } else {
        rvox_dataset::open_stack(path).map_or(1, |s| s.info.voxel.bytes())
    };
    if bytes == 2 { 2 } else { 1 }
}

/// Size and voxel size of a scan, without reading the voxels and without changing a project.
/// The rules are those of the project: the scan is added to a project in a temporary folder,
/// which is removed again.
fn probe(path: &Path) -> Result<Probed, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let temp = std::env::temp_dir().join(format!("rvox-probe-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&temp);
    let read = || -> rvox_core::Result<Probed> {
        let mut w = Workspace::create(&temp.join("probe"), "probe", None)?;
        let id = w.add_scan(path)?;
        let missing = || rvox_core::Error::NotFound(format!("{} could not be read", path.display()));
        let d = w.store().dataset(&id).ok_or_else(missing)?;
        let stored = w.store().dataset_path(&id).ok_or_else(missing)?;
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let voxel_um = if w.voxel_size_known(&id) { smallest_edge(d.voxel_um) } else { 0.0 };
        let view = NewScanView { name, voxel_um, dims: d.dims.as_array(), bytes_per_voxel: bytes_per_voxel(&stored) };
        Ok(Probed { path: stored, view })
    };
    let result = read().map_err(|e| e.to_string());
    let _ = std::fs::remove_dir_all(&temp);
    result
}

fn start_probe(app: &mut RvoxApp, to: ProbeFor, paths: Vec<PathBuf>) {
    let (tx, rx) = channel();
    app.state.info(format!("Reading {} scan(s) ...", paths.len()));
    std::thread::spawn(move || {
        let job = rvox_session::Job::start(format!("read {} scan(s)", paths.len()));
        let found = paths.iter().map(|p| probe(p)).collect();
        job.ok("read");
        let _ = tx.send(found);
    });
    app.analysis.project.probes.push(ProbeJob { to, rx });
}

fn poll_probes(app: &mut RvoxApp) {
    let mut done = Vec::new();
    app.analysis.project.probes.retain(|job| match job.rx.try_recv() {
        Ok(result) => {
            done.push((job.to.clone(), result));
            false
        }
        Err(TryRecvError::Empty) => true,
        Err(TryRecvError::Disconnected) => false,
    });
    for (to, results) in done {
        let mut good = Vec::new();
        let mut errors = Vec::new();
        for r in results {
            match r {
                Ok(p) => good.push(p),
                Err(e) => errors.push(e),
            }
        }
        match to {
            ProbeFor::Dialog(serial) => {
                let Some(d) = app.analysis.project.new.as_mut().filter(|d| d.serial == serial) else { continue };
                let n = good.len();
                for p in good {
                    if !d.paths.contains(&p.path) {
                        d.paths.push(p.path);
                        d.view.scans.push(p.view);
                    }
                }
                d.view.error = (!errors.is_empty()).then(|| errors.join("\n"));
                app.state.info(format!("{n} scan(s) read."));
            }
            ProbeFor::Project(folder) => {
                if app.analysis.workspace.as_ref().is_none_or(|w| w.store().folder() != folder) {
                    continue;
                }
                if !good.is_empty() {
                    let paths: Vec<PathBuf> = good.into_iter().map(|p| p.path).collect();
                    add_scans(app, &paths);
                }
                if !errors.is_empty() {
                    app.state.error(format!("Some scans could not be added:\n{}", errors.join("\n")));
                }
            }
        }
    }
}

// ------------------------------------------------------------------ new project

pub(super) fn open_new_dialog(app: &mut RvoxApp) {
    let s = &mut app.analysis.project;
    s.new_serial += 1;
    let serial = s.new_serial;
    s.new = Some(NewDialog { serial, ..Default::default() });
    let scans = environment_scans();
    if !scans.is_empty() {
        start_probe(app, ProbeFor::Dialog(serial), scans);
    }
}

fn new_dialog_window(app: &mut RvoxApp, ctx: &egui::Context) {
    let Some(d) = app.analysis.project.new.as_mut() else { return };
    match ui_analysis::new_project_dialog(ctx, &mut d.state, &d.view) {
        Some(NewProjectAction::BrowseFolder) => pick(app, ctx, PickFor::NewFolder),
        Some(NewProjectAction::AddScans) => pick(app, ctx, PickFor::NewScans),
        Some(NewProjectAction::Create) => create_project(app),
        Some(NewProjectAction::Cancel) => app.analysis.project.new = None,
        None => {}
    }
}

fn create_project(app: &mut RvoxApp) {
    let s = &mut app.analysis.project;
    let Some(d) = s.new.as_mut() else { return };
    if s.probes.iter().any(|p| p.to == ProbeFor::Dialog(d.serial)) {
        d.view.error = Some("The scans are still being read. Try again in a moment.".into());
        return;
    }
    let folder = PathBuf::from(d.state.folder.trim());
    let name = d.state.name.trim().to_string();
    let diameter = d.state.diameter_um;
    let paths = d.paths.clone();
    match Workspace::create(&folder, &name, Some(diameter)) {
        Ok(w) => {
            app.analysis.project.new = None;
            let message = format!("Project {name} made in {}.", w.store().folder().display());
            if install_project(app, w, Some(message)) && !paths.is_empty() {
                add_scans(app, &paths);
            }
            show_scans(app);
        }
        Err(e) => d.view.error = Some(e.to_string()),
    }
}

// ------------------------------------------------------------------ groups and factors

fn open_groups(app: &mut RvoxApp) {
    if app.analysis.has_project() {
        app.analysis.project.groups.get_or_insert_with(Default::default);
    }
}

/// What the window "Groups and factors" shows.
fn groups_view(w: &Workspace, group_by: &str) -> GroupsView {
    let p = w.store().project();
    GroupsView {
        factors: p
            .factors
            .iter()
            .map(|f| FactorGroupsView {
                name: f.name.clone(),
                groups: f
                    .levels
                    .iter()
                    .enumerate()
                    .map(|(i, l)| GroupRowView { name: l.clone(), color: GROUP_COLORS[i % GROUP_COLORS.len()], scans: w.level_size(&f.name, l) as u32 })
                    .collect(),
            })
            .collect(),
        group_by: group_by.to_string(),
        blind: p.blind,
    }
}

fn groups_window(app: &mut RvoxApp, ctx: &egui::Context) {
    let a = &mut app.analysis;
    let (Some(state), Some(w)) = (a.project.groups.as_mut(), a.workspace.as_ref()) else { return };
    let view = groups_view(w, &a.factor);
    let mut action = None;
    let mut open = true;
    egui::Window::new("Groups and factors")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width(380.0);
            action = ui_analysis::groups_panel(ui, &view, state);
        });
    if !open {
        app.analysis.project.groups = None;
    }
    if let Some(action) = action {
        apply_groups(app, action);
    }
}

/// Do what the window asked for. The change is saved at once.
fn apply_groups(app: &mut RvoxApp, action: GroupsAction) {
    match action {
        GroupsAction::AddGroup { factor, group } => edit(app, |w| w.add_level(&factor, &group)),
        GroupsAction::AddFactor { name, groups } => {
            edit(app, |w| w.add_factor(&name, &groups.iter().map(String::as_str).collect::<Vec<_>>()));
        }
        GroupsAction::RenameGroup { factor, from, to } => {
            let mut scans = None;
            edit(app, |w| w.rename_level(&factor, &from, &to).map(|n| scans = Some(n)));
            let Some(scans) = scans else { return };
            // A folded group of the tree stays folded under its new name.
            if app.analysis.factor == factor && app.analysis.project.tree_state.closed.remove(&from) {
                app.analysis.project.tree_state.closed.insert(to.clone());
            }
            app.state.info(format!("Group {from} is now {to} ({scans} scan(s))."));
        }
        GroupsAction::RenameFactor { from, to } => {
            let mut done = false;
            edit(app, |w| w.rename_factor(&from, &to).map(|_| done = true));
            if done && app.analysis.factor == from {
                app.analysis.factor = to;
                app.analysis.touch();
            }
        }
        GroupsAction::DeleteGroup { factor, group, move_to } => {
            let mut scans = None;
            edit(app, |w| w.remove_level(&factor, &group, move_to.as_deref()).map(|n| scans = Some(n)));
            let Some(scans) = scans else { return };
            let moved = match (&move_to, scans) {
                (_, 0) => String::new(),
                (Some(to), n) => format!(" {n} scan(s) moved to {to}."),
                (None, n) => format!(" {n} scan(s) have no group now."),
            };
            app.state.info(format!("Group {group} deleted.{moved}"));
        }
        GroupsAction::DeleteFactor { factor } => {
            edit(app, |w| w.remove_factor(&factor).map(|_| ()));
            let factors = app.analysis.workspace.as_ref().map(|w| w.store().project().factors.clone()).unwrap_or_default();
            if !factors.iter().any(|f| f.name == app.analysis.factor)
                && let Some(first) = factors.first()
            {
                app.analysis.factor = first.name.clone();
                app.analysis.touch();
            }
        }
        GroupsAction::GroupBy(name) => {
            app.analysis.factor = name;
            app.analysis.touch();
        }
        GroupsAction::Close => app.analysis.project.groups = None,
    }
}

// ------------------------------------------------------------------ views

fn result_mark(status: &ResultStatus) -> ResultMark {
    match status {
        ResultStatus::None => ResultMark::None,
        ResultStatus::Current => ResultMark::Current,
        ResultStatus::Stale(_) => ResultMark::Older,
    }
}

fn review_mark(review: ReviewStatus, to_review: u32) -> ReviewMark {
    match review {
        ReviewStatus::NotStarted => ReviewMark::None,
        ReviewStatus::InReview => ReviewMark::InProgress { left: to_review },
        ReviewStatus::Reviewed => ReviewMark::Done,
    }
}

/// Which classes the results of the table counted: one line, empty when none is recorded.
fn counted_line<'a>(classes: impl Iterator<Item = &'a str>) -> String {
    let mut used = std::collections::BTreeMap::<&str, usize>::new();
    for class in classes.filter(|c| !c.is_empty()) {
        *used.entry(class).or_default() += 1;
    }
    let scans = |n: usize| if n == 1 { "scan" } else { "scans" };
    match used.len() {
        0 => String::new(),
        1 => used.keys().map(|c| format!("Counted class of these results: \"{c}\".")).collect(),
        _ => {
            let parts: Vec<String> = used.iter().map(|(c, &n)| format!("\"{c}\" ({n} {})", scans(n))).collect();
            format!("The results counted different classes: {}.", parts.join(", "))
        }
    }
}

fn table_row(row: &ScanRow, factors: &[FactorView], voxel_known: bool) -> ScanRowView {
    ScanRowView {
        id: row.id.clone(),
        name: row.display.clone(),
        levels: factors.iter().map(|f| row.levels.get(&f.name).cloned().unwrap_or_default()).collect(),
        voxel_um: if voxel_known { row.voxel_um } else { 0.0 },
        resolution: row.resolution,
        has_labels: row.has_labels,
        labels_note: String::new(),
        result: result_mark(&row.result),
        result_note: match &row.classifier {
            Some((name, 0)) => name.clone(),
            Some((_, version)) => format!("v{version}"),
            None => String::new(),
        },
        changed: row.summary.as_ref().and_then(|s| Some((s.changed?, s.changed_most.clone()))),
        count: row.summary.as_ref().map(|s| s.total),
        draft: row.draft,
        review: review_mark(row.review, row.summary.as_ref().map_or(0, |s| s.to_review)),
        source: match row.source {
            SourceStatus::Found => SourceMark::Found,
            SourceStatus::Missing => SourceMark::Moved,
            SourceStatus::Changed => SourceMark::Changed,
        },
        grey: GreyMark::NotChecked,
    }
}

/// The grey-scale state of the scans `ids`. They are compared with the scans that the
/// classifier in use learned from (`trained_on`); without such a scan with stored levels, with
/// all checked scans of the project.
fn grey_marks(w: &Workspace, ids: &[String], trained_on: &[String]) -> Vec<GreyMark> {
    let mine: Vec<Option<rvox_train::GreyProfile>> = ids.iter().map(|id| grey::load(w, id)).collect();
    // The reference scans with their levels: the training scans that are checked, else all.
    let mut references: Vec<(&str, rvox_train::GreyProfile)> =
        trained_on.iter().filter_map(|id| grey::load(w, id).map(|p| (id.as_str(), p))).collect();
    if references.is_empty() {
        references = ids.iter().zip(&mine).filter_map(|(id, p)| p.map(|p| (id.as_str(), p))).collect();
    }
    let levels: Vec<rvox_train::GreyProfile> = references.iter().map(|r| r.1).collect();
    ids.iter()
        .zip(&mine)
        .map(|(id, p)| {
            let Some(p) = p else { return GreyMark::NotChecked };
            // The only reference is the scan itself.
            if references.iter().all(|r| r.0 == id) {
                return GreyMark::Alone;
            }
            match rvox_train::grey_difference(p, &levels) {
                None => GreyMark::Alone,
                Some(d) if d.differs() => {
                    let short = if d.shift > rvox_train::GREY_LIMIT { grey::percent(d.shift) } else { "log window".into() };
                    GreyMark::Differs { short, words: grey::words(&d) }
                }
                Some(d) => GreyMark::Same(grey::percent(d.shift)),
            }
        })
        .collect()
}

/// Read the tree and the table from the project when something changed. This looks at the
/// files of every scan, so it is not done in every frame.
fn refresh(app: &mut RvoxApp) {
    let changes = app.analysis.changes;
    if app.analysis.project.views.as_ref().is_some_and(|v| v.changes == changes) {
        return;
    }
    let text = app.analysis.status_text();
    let Some(w) = app.analysis.workspace.as_ref() else {
        app.analysis.project.views = None;
        return;
    };
    // The scan that "Run on all" counts now is marked in the tree and in the table.
    let running = app.analysis.batch.running_scan();
    let mark = |r: &ScanRow| if running == Some(r.id.as_str()) { ResultMark::Running { percent: None } } else { result_mark(&r.result) };
    let project = w.store().project();
    let factors: Vec<FactorView> = project
        .factors
        .iter()
        .map(|f| FactorView {
            name: f.name.clone(),
            levels: f.levels.iter().enumerate().map(|(i, l)| LevelView { name: l.clone(), color: GROUP_COLORS[i % GROUP_COLORS.len()] }).collect(),
        })
        .collect();
    let grouped = factors.iter().find(|f| f.name == app.analysis.factor);
    let groups = w.tree(&app.analysis.factor, None, &text);

    let tree = ProjectTreeView {
        name: project.name.clone(),
        blind: project.blind,
        groups: groups
            .iter()
            .map(|g| TreeGroupView {
                level: g.level.clone(),
                color: grouped.and_then(|f| f.levels.iter().find(|l| l.name == g.level)).map_or(NO_LEVEL_COLOR, |l| l.color),
                scans: g
                    .scans
                    .iter()
                    .map(|r| TreeScanView {
                        id: r.id.clone(),
                        name: r.display.clone(),
                        has_labels: r.has_labels,
                        result: mark(r),
                        review: review_mark(r.review, r.summary.as_ref().map_or(0, |s| s.to_review)),
                        draft: r.draft.is_some(),
                    })
                    .collect(),
            })
            .collect(),
    };
    // The table shows the scans in the order in which they were added (blind: by name).
    let mut rows: Vec<&ScanRow> = groups.iter().flat_map(|g| &g.scans).collect();
    if project.blind {
        rows.sort_by(|a, b| a.display.cmp(&b.display));
    } else {
        rows.sort_by_key(|r| project.datasets.iter().position(|d| d.id == r.id));
    }
    let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
    let trained_on = app.analysis.classifier.as_ref().map_or(&[][..], |(_, c)| c.training.datasets.as_slice());
    let greys = grey_marks(w, &ids, trained_on);
    let counted = counted_line(rows.iter().filter_map(|r| r.summary.as_ref()).map(|s| s.counted_class.as_str()));
    let rows = rows
        .into_iter()
        .zip(greys)
        .map(|(r, grey)| ScanRowView { result: mark(r), grey, ..table_row(r, &factors, w.voxel_size_known(&r.id)) })
        .collect();
    let table = ScanTableView { factors, rows, blind: project.blind, running: app.analysis.batch.is_running(), counted };
    app.analysis.project.views = Some(Views { changes, tree, table });
}

// ------------------------------------------------------------------ side panel

/// The facts of the project: the smallest object, the voxel size, and the folder in the fold.
fn project_part(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let Some(w) = app.analysis.workspace.as_ref() else {
        ui.label(NO_PROJECT);
        return;
    };
    let p = w.store().project();
    let folder = w.store().folder().display().to_string();
    let target = p.target.map_or(0.0, |t| t.diameter_um);
    // The scan that is open, for its voxel size.
    let open = app.analysis.scan.as_ref().and_then(|id| {
        let d = w.store().dataset(id)?;
        Some((id.clone(), w.display_name(id), smallest_edge(d.voxel_um), w.voxel_size_known(id)))
    });

    let mut set_diameter = None;
    let mut set_voxel = None;
    egui::Grid::new("analysis_project_info").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label("Smallest object");
        let edit_value = &mut app.analysis.project.diameter_edit;
        let mut value = edit_value.unwrap_or(target);
        let field = egui::DragValue::new(&mut value).range(0.0..=1e7).speed(0.5).max_decimals(2).suffix(" µm");
        let r = write_control(ui, true, field, "project.info.diameter");
        if r.changed() {
            *edit_value = Some(value);
        }
        // Applied when the typing or dragging ends, not for every step.
        if edit_value.is_some() && !r.dragged() && !r.has_focus() {
            set_diameter = edit_value.take();
        }
        ui.end_row();
        if let Some((id, display, voxel, known)) = &open {
            ui.label("Open scan");
            ui.add(egui::Label::new(display).truncate());
            ui.end_row();
            ui.label("Its voxel size");
            let edit_value = &mut app.analysis.project.voxel_edit;
            let shown = if *known { *voxel } else { 0.0 };
            let mut value = edit_value.as_ref().filter(|(i, _)| i == id).map_or(shown, |(_, v)| *v);
            let field = egui::DragValue::new(&mut value).range(0.0..=1e6).speed(0.05).max_decimals(4).suffix(" µm");
            let r = write_control(ui, true, field, "project.info.voxel");
            if r.changed() {
                *edit_value = Some((id.clone(), value));
            }
            if edit_value.is_some() && !r.dragged() && !r.has_focus() {
                set_voxel = edit_value.take();
            }
            ui.end_row();
        }
    });
    if target <= 0.0 {
        ui.label("Set the smallest object to find: the size limits of the count come from it.");
    }
    if open.as_ref().is_some_and(|o| !o.3) {
        ui.label("The files of the open scan do not say its voxel size. Set it above.");
    }
    let (mut open_other, mut save) = (false, false);
    rvox_ui_help::advanced(ui, "project", |ui| {
        ui.horizontal(|ui| {
            ui.label("Folder");
            tip_with(ui.add(egui::Label::new(&folder).truncate()), "project.info.folder", &folder);
        });
        ui.horizontal(|ui| {
            open_other = tip(ui.button("Open..."), "project.info.open").clicked();
            save = write_control(ui, true, egui::Button::new("Save"), "project.info.save").clicked();
        });
    });

    if let Some(d) = set_diameter.filter(|d| *d != target) {
        edit(app, |w| w.set_target_diameter((d > 0.0).then_some(d)));
        sync_settings(app);
    }
    if let Some((id, v)) = set_voxel.filter(|(_, v)| *v > 0.0) {
        if app.analysis.batch.is_running() || app.analysis.predict.is_running() {
            app.state.warn("Wait for analysis to finish before changing the voxel size.");
        } else if let Some(why) = app.analysis.count.calibration_blocker() {
            app.state.warn(why);
        } else {
            let previous = app.state.volume.as_ref().map(|v| v.spacing_um());
            edit(app, |w| w.set_voxel_um(&id, [v; 3]));
            apply_voxel_size(app, &id);
            if previous != app.state.volume.as_ref().map(|v| v.spacing_um()) {
                app.analysis.count.calibration_changed();
            }
            sync_settings(app);
        }
    }
    if open_other {
        pick(app, &ctx, PickFor::OpenProject);
    }
    if save && let Some(w) = app.analysis.workspace.as_mut() {
        match w.save() {
            Ok(()) => app.state.info("Project saved."),
            Err(e) => app.state.error(format!("Could not save the project: {e}")),
        }
    }
}

/// The stored versions, in the step Train.
pub(super) fn classifier_part(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let Some(w) = app.analysis.workspace.as_ref() else {
        ui.label(NO_PROJECT);
        return;
    };
    let list = newest_first(&w.store().project().classifiers);
    if list.is_empty() {
        ui.label("No classifier is stored yet. Train one and save it.");
        return;
    }
    let used = app.analysis.classifier.as_ref().map(|(r, _)| (r.name.clone(), r.version, r.hash.clone()));
    let mut chosen = None;
    for c in &list {
        let in_use = used.as_ref().is_some_and(|u| u.0 == c.name && u.1 == c.version && u.2 == c.hash);
        // The day of an RFC 3339 time, for example "2026-12-25".
        let day = c.created.split('T').next().unwrap_or("");
        ui.horizontal(|ui| {
            let r = tip(ui.add(egui::Button::selectable(in_use, format!("{} v{}", c.name, c.version))), "project.classifier.row");
            if r.clicked() && !in_use {
                chosen = Some((c.name.clone(), c.version));
            }
            ui.weak(day);
            if in_use {
                ui.label("in use");
            }
        });
    }
    if app.analysis.project.loading_classifier.is_some() {
        ui.label("Loading ...");
    }
    if let Some((name, version)) = chosen {
        start_classifier_load(app, name, version, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{ClassDef, Dims, FeatureSet, Forest, TrainingInfo, Volume};

    #[test]
    fn attaching_a_source_less_project_preserves_replayed_count_settings_on_poll() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(&dir.path().join("test.rvoxproj"), "test", Some(20.0)).unwrap();
        let source = dir.path().join("synthetic.raw");
        std::fs::write(&source, [0u8; 8]).unwrap();
        w.store_mut().add_dataset(&source, Dims::new(2, 2, 2), [1.0; 3]).unwrap();
        w.save().unwrap();
        let w = Workspace::open_read_only(w.store().folder()).unwrap();
        let mut a = Analysis::new();
        let state = AppState::new(rvox_session::Settings::default(), None);
        assert!(attach_recovery_workspace(&mut a, &state, w, None));
        let mut restored = a.settings.unwrap();
        restored.rules.min_diameter_um = 12.0;
        a.settings = Some(restored);
        sync_analysis_settings(&mut a, &state);
        assert_eq!(a.settings, Some(restored));
    }

    #[test]
    fn an_open_project_picker_blocks_recovery_until_it_is_cleared() {
        let mut screen = Screen::default();
        let (_tx, rx) = channel();
        assert!(!screen.recovery_conflict());
        screen.picking = Some(Picking { what: PickFor::OpenProject, rx });
        assert!(screen.recovery_conflict());
        assert!(screen.recovery_replay_conflict());
        screen.picking = None;
        screen.opening = Some(("scan".into(), "slice.tif".into()));
        assert!(screen.recovery_conflict());
        assert!(!screen.recovery_replay_conflict());
    }

    fn classifier(classes: &[&str]) -> PixelClassifier {
        PixelClassifier {
            name: "c".into(),
            version: 1,
            classes: classes.iter().map(|n| ClassDef { name: (*n).into(), color: [0; 3] }).collect(),
            features: FeatureSet::default(),
            forest: Forest { num_classes: 1, num_features: 1, tree_roots: vec![], nodes: vec![], leaf_probs: vec![] },
            trained_voxel_um: 1.0,
            training: TrainingInfo::default(),
            neighbours: Default::default(),
            second: None,
        }
    }

    #[test]
    fn default_class_by_name_else_second() {
        let classes = |names: &[&str]| crate::app::analysis::class_indices(&classifier(names).classes, None).unwrap();
        // Without a name that says so, the second class is the counted class.
        assert_eq!(classes(&["a", "b"]).0, 1);
        assert_eq!(classes(&["Background", " PARTICLE "]).0, 1);
        assert_eq!(classes(&["Grains", "Background"]).0, 0);
        assert_eq!(classes(&["Particle", "Specimen", "Background"]).1, Some(1));
        // The counted class is never the specimen class.
        assert_eq!(classes(&["specimen particle", "other"]).1, None);
        assert_eq!(classes(&["specimen", "other"]).1, Some(0));
    }

    #[test]
    fn voxel_of_a_decimated_load() {
        assert_eq!(loaded_voxel_um([2.5, 2.5, 5.0], 1), [2.5, 2.5, 5.0]);
        assert_eq!(loaded_voxel_um([2.5, 2.5, 5.0], 2), [5.0, 5.0, 10.0]);
        assert_eq!(loaded_voxel_um([2.5; 3], 0), [2.5; 3]);
        assert_eq!(smallest_edge([5.0, 2.5, 4.0]), 2.5);
    }

    #[test]
    fn folder_of_a_new_project() {
        let dir = tempfile::tempdir().unwrap();
        // Empty, or named as a project: taken as it is.
        assert_eq!(project_folder_in(dir.path(), "My study"), dir.path());
        std::fs::write(dir.path().join("x"), "x").unwrap();
        assert_eq!(project_folder_in(dir.path(), "My study"), dir.path().join(format!("{}.rvoxproj", safe_id("My study"))));
        assert_eq!(project_folder_in(dir.path(), " "), dir.path().join("project.rvoxproj"));
        let named = dir.path().join("a.rvoxproj");
        assert_eq!(project_folder_in(&named, "b"), named);
    }

    #[test]
    fn probe_reads_a_scan_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("block.nrrd");
        let v = Volume::from_u8(Dims::new(4, 5, 6), [2.5; 3], vec![1; 120]).unwrap();
        rvox_formats::write_nrrd(&file, &v).unwrap();
        let p = probe(&file).unwrap();
        assert_eq!((p.view.dims, p.view.bytes_per_voxel, p.view.voxel_um), ([4, 5, 6], 1, 2.5));
        assert_eq!(p.view.name, "block.nrrd");
        assert_eq!(p.path, file);
        assert!(probe(&dir.path().join("nothing")).is_err());
        let left = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten();
        let mine = format!("rvox-probe-{}-", std::process::id());
        assert_eq!(left.filter(|e| e.file_name().to_string_lossy().starts_with(&mine)).count(), 0);
    }

    #[test]
    fn newest_classifier_first() {
        let entry = |name: &str, version: u32, created: &str| ClassifierRef {
            name: name.into(),
            version,
            file: PathBuf::new(),
            hash: String::new(),
            created: created.into(),
        };
        let list = newest_first(&[entry("a", 1, "2026-01-01T00:00:00Z"), entry("b", 1, "2026-03-01T00:00:00Z"), entry("a", 2, "2026-02-01T00:00:00Z")]);
        assert_eq!(list.iter().map(|c| (c.name.as_str(), c.version)).collect::<Vec<_>>(), [("b", 1), ("a", 2), ("a", 1)]);
    }
}
