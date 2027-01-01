//! Session data within the recovery journal. The journal never owns scan voxels or project results.

use crate::app::{RvoxApp, Tab, analysis};
use crate::app::analysis::train::recovery as training;
use crate::croplist::CropLook;
use crate::slicetab::Layout;
use crate::state::AppState;
use rvox_core::{Animation, CameraState, ClassifierRef, Dims, LoadQuality, MaskRule, PixelClassifier, Project, RenderSettings, Roi, Volume, VoxelType};
use rvox_count::recipe::{CountRules, Recipe, RecipeSettings};
use rvox_count::{CountSettings, ShellSide};
use rvox_measure::{MeasureList, MeasureOptions, Tool, clean_label};
use rvox_proc::Axis;
use rvox_workspace::Workspace;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const VERSION: u32 = 1;
const NO_SOURCE: &str = "The scan files could not be verified. Scan-dependent edits are still in the recovery copy.";
const NO_BASELINE: &str = "The scan files could not be sampled when this scan was loaded. Reload the scan to establish a recovery baseline.";
const CHANGED_SOURCE: &str = "The scan files have changed. Scan-dependent edits are still in the recovery copy.";
const CHANGED_FRAME: &str = "The loaded scan differs in geometry, calibration or sampling. Scan-dependent edits are still in the recovery copy.";
const NO_PROJECT: &str = "The linked analysis project or scan could not be verified.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SourceProbe {
    generation: u64,
    load_path: PathBuf,
    source_path: PathBuf,
}

#[derive(Default)]
pub(super) struct SourceCache {
    recent: BTreeMap<u64, (SourceProbe, Result<String, &'static str>)>,
    discarded_through: Option<u64>,
}

impl SourceCache {
    pub(super) fn probe(&mut self, probe: SourceProbe) -> Result<(), String> {
        self.fingerprint(probe).map(|_| ()).map_err(str::to_owned)
    }

    fn fingerprint(&mut self, probe: SourceProbe) -> Result<String, &'static str> {
        if let Some((previous, fingerprint)) = self.recent.get(&probe.generation) {
            return if previous == &probe { fingerprint.clone() } else { Err(CHANGED_SOURCE) };
        }
        if self.discarded_through.is_some_and(|n| probe.generation <= n) {
            return Err(NO_SOURCE);
        }
        let result = fingerprint(&probe.load_path, &probe.source_path).map_err(|_| NO_BASELINE);
        self.recent.insert(probe.generation, (probe, result.clone()));
        if self.recent.len() > 8 {
            self.discarded_through = self.recent.pop_first().map(|(key, _)| key);
        }
        result
    }
}

impl SourceProbe {
    fn loaded(state: &AppState) -> Option<Self> {
        let (path, _) = state.loaded_dataset.as_ref()?;
        if state.is_loading() || state.preview_only || Some(path) != state.dataset_path.as_ref() {
            return None;
        }
        let source_path = state.volume.as_ref()?.meta.source.as_ref()?;
        Some(Self { generation: state.volume_gen(), load_path: std::path::absolute(path).ok()?, source_path: std::path::absolute(source_path).ok()? })
    }
}

fn fingerprint(load_path: &Path, source_path: &Path) -> Result<String, &'static str> {
    std::fs::metadata(load_path).map_err(|_| NO_SOURCE)?;
    rvox_project::fingerprint(source_path).map_err(|_| NO_SOURCE)
}

#[derive(Clone)]
pub(super) struct VerificationProbe {
    load_path: PathBuf,
    source_path: PathBuf,
    fingerprint: String,
}

impl VerificationProbe {
    pub(super) fn verify(&self) -> Result<(), String> {
        let now = fingerprint(&self.load_path, &self.source_path)?;
        if !self.fingerprint.is_empty() && now == self.fingerprint {
            Ok(())
        } else {
            Err(CHANGED_SOURCE.to_owned())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Geometry {
    dims: Dims,
    source_dims: Option<Dims>,
    sampled_dims: Dims,
    roi: Option<Roi>,
    step: u32,
    decimation: u32,
    voxel: VoxelType,
    spacing_um: [f64; 3],
    spacing_known: bool,
    quality: LoadQuality,
}

impl Geometry {
    fn loaded(state: &AppState) -> Option<Self> {
        let (_, options) = state.loaded_dataset.as_ref()?;
        let (volume, info) = (state.volume.as_ref()?, state.load_info.as_ref()?);
        Some(Self {
            dims: volume.dims(),
            source_dims: volume.meta.source_dims,
            sampled_dims: info.source_dims,
            roi: volume.meta.roi,
            step: info.step,
            decimation: volume.meta.decimation,
            voxel: volume.voxel_type(),
            spacing_um: volume.spacing_um(),
            spacing_known: volume.meta.spacing_known,
            quality: options.quality,
        })
    }

    fn fits(&self, opts: &rvox_core::LoadOptions) -> bool {
        let ds = self.dims.as_array();
        let bytes = ds.iter().try_fold(self.voxel.bytes() as u64, |count, &n| count.checked_mul(u64::from(n)));
        self.step > 0 && !ds.contains(&0) && self.dims.max_dim() <= opts.max_dim && bytes.is_some_and(|n| n <= opts.max_bytes)
    }
}

/// Small verification of the loaded samples in addition to the source's sampled fingerprint.
/// This also samples payload values when a volume file references a separate data file.
fn loaded_samples(volume: &Volume) -> [u32; 27] {
    let points = volume.dims().as_array().map(|n| [0, n / 2, n.saturating_sub(1)]);
    std::array::from_fn(|i| volume.get(points[0][i % 3], points[1][i / 3 % 3], points[2][i / 9]))
}

#[derive(Serialize, Deserialize)]
struct Source {
    load_path: PathBuf,
    source_path: PathBuf,
    fingerprint: String,
    geometry: Geometry,
    samples: [u32; 27],
    #[serde(skip)]
    generation: u64,
}

impl Source {
    fn matches_loaded(&self, state: &AppState) -> bool {
        let Some(probe) = SourceProbe::loaded(state) else { return false };
        probe.load_path == self.load_path && probe.source_path == self.source_path
            && Geometry::loaded(state).is_some_and(|g| g == self.geometry)
            && state.volume.as_ref().is_some_and(|v| loaded_samples(v) == self.samples)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct AnalysisLink {
    folder: PathBuf,
    scan: Option<String>,
    scan_fingerprint: Option<String>,
}

impl AnalysisLink {
    fn capture(app: &RvoxApp) -> Option<Self> {
        let store = app.analysis.workspace.as_ref()?.store();
        let scan = app.analysis.scan.clone();
        let scan_fingerprint = scan.as_ref().and_then(|id| store.dataset(id)).map(|d| d.fingerprint.clone());
        Some(Self { folder: store.folder().to_path_buf(), scan, scan_fingerprint })
    }

    fn matches(&self, workspace: &Workspace, source: Option<&Source>) -> bool {
        let Some(id) = &self.scan else { return true };
        let store = workspace.store();
        let (Some(path), Some(scan), Some(source)) = (store.dataset_path(id), store.dataset(id), source) else { return false };
        let same_path = |a: &Path, b: &Path| {
            a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
        };
        self.scan_fingerprint.as_deref() == Some(scan.fingerprint.as_str())
            && (same_path(&path, &source.load_path) || same_path(&path, &source.source_path))
    }
}

fn matches_recovery_workspace(expected: Option<&AnalysisLink>, active: Option<&Workspace>) -> bool {
    match (expected, active) {
        (Some(link), Some(workspace)) => {
            let store = workspace.store();
            store.is_read_only() && store.folder() == link.folder.as_path()
        }
        (None, None) => true,
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Classifier {
    reference: ClassifierRef,
    counted_class: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Count {
    particle: u8,
    specimen: Option<u8>,
    shell_um: Option<f64>,
    shell_away: bool,
    rules: CountRules,
}

impl From<CountSettings> for Count {
    fn from(s: CountSettings) -> Self {
        Self { particle: s.particle_class, specimen: s.specimen_class, shell_um: s.shell_um, shell_away: s.shell_side == ShellSide::Away, rules: s.into() }
    }
}

impl Count {
    fn settings(self, model: Option<&PixelClassifier>) -> Option<CountSettings> {
        let (rules, split, tiling) = self.rules.checked_configuration().ok()?;
        if self.shell_um.is_some_and(|s| !s.is_finite() || s < 0.0) || self.specimen == Some(self.particle) {
            return None;
        }
        if let Some(model) = model {
            let class_ok = |i| usize::from(i) < model.classes.len();
            if !class_ok(self.particle) || self.specimen.is_some_and(|id| !class_ok(id)) {
                return None;
            }
        }
        Some(CountSettings {
            particle_class: self.particle,
            specimen_class: self.specimen,
            shell_um: self.shell_um,
            shell_side: if self.shell_away { ShellSide::Away } else { ShellSide::Near },
            rules,
            split,
            tiling,
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Editor {
    title: String,
    settings: RecipeSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct SliceView {
    plane: Axis,
    layout: Layout,
    index: [u32; 3],
    colours: bool,
    crosshair: bool,
    tool: Tool,
    options: MeasureOptions,
    selected: Option<u32>,
}

impl SliceView {
    fn capture(app: &RvoxApp) -> Self {
        let s = &app.slice;
        Self { plane: s.plane, layout: s.layout, index: s.index, colours: s.colours, crosshair: s.crosshair, tool: s.tool, options: s.opts, selected: s.selected }
    }

    fn restore(self, app: &mut RvoxApp, list: MeasureList) {
        let s = &mut app.slice;
        let volume = app.state.volume.as_ref().expect("validated volume");
        s.index = self.index;
        s.set_layout(self.layout, Some(volume));
        s.set_plane(self.plane, Some(volume));
        s.colours = self.colours;
        s.crosshair = self.crosshair;
        s.tool = self.tool;
        s.opts = self.options;
        s.restore_measurements(list, self.selected);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Page {
    View3d,
    Slice,
    Analysis,
}

impl From<Tab> for Page {
    fn from(tab: Tab) -> Self {
        match tab {
            Tab::View3d => Self::View3d,
            Tab::Slice => Self::Slice,
            Tab::Analysis => Self::Analysis,
        }
    }
}

impl From<Page> for Tab {
    fn from(page: Page) -> Self {
        match page {
            Page::View3d => Self::View3d,
            Page::Slice => Self::Slice,
            Page::Analysis => Self::Analysis,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    version: u32,
    source: Option<Source>,
    view: Project,
    view_file: Option<PathBuf>,
    page: Page,
    time: f32,
    keyframe: Option<usize>,
    crop: Option<usize>,
    crop_look: CropLook,
    show_crops: bool,
    circular_crops: bool,
    measurements: MeasureList,
    new_measure_label: String,
    slice: SliceView,
    analysis: Option<AnalysisLink>,
    classifier: Option<Classifier>,
    mask: (Option<MaskRule>, bool, f64),
    count: Option<Count>,
    editor: Option<Editor>,
    #[serde(default)]
    training: Option<training::Draft>,
}

/// Edits that must be noticed even when the camera is stationary. Geometry-independent
/// settings are small versions of their own data. The measurements use a revision counter.
#[derive(PartialEq)]
pub(super) struct Stamp {
    important: Edits,
    camera: Option<CameraState>,
    render: Option<RenderSettings>,
    time: Option<f32>,
    playback: bool,
    lut: u64,
    animation: Animation,
    crops: Vec<rvox_core::CropRegion>,
    crop: Option<usize>,
    crop_look: CropLook,
    show_crops: bool,
    circular_crops: bool,
    slice: SliceView,
    page: Tab,
}

#[derive(PartialEq)]
struct Edits {
    source: Option<SourceProbe>,
    geometry: Option<Geometry>,
    view_file: Option<PathBuf>,
    measurements: u64,
    training: (u64, u64, bool),
    new_measure_label: String,
    analysis: Option<AnalysisLink>,
    count: Option<CountSettings>,
    classifier: Option<Classifier>,
    mask: (Option<MaskRule>, bool, f64),
    editor: Option<Recipe>,
}

impl Stamp {
    pub(super) fn important_changed(&self, previous: &Self) -> bool {
        self.important.measurements != previous.important.measurements
            || self.important.training.0 != previous.important.training.0
    }
}

pub(super) struct RestoreInputs {
    source: Result<(), String>,
    workspace: Option<Workspace>,
    workspace_attached: bool,
    scan_matches: bool,
    classifier: Option<(ClassifierRef, PixelClassifier)>,
    training: Result<Option<training::Ready>, &'static str>,
    notices: Vec<&'static str>,
}

pub(super) enum RestoreLoad {
    Pending,
    Ready,
}

pub(super) fn has_unsaved_recipe(app: &RvoxApp) -> bool {
    app.analysis.recovery_recipe().1.is_some()
}

impl Snapshot {
    pub(super) fn source_probe(app: &RvoxApp) -> Option<SourceProbe> {
        SourceProbe::loaded(&app.state)
    }

    fn classifier(app: &RvoxApp) -> Option<Classifier> {
        let reference = &app.analysis.classifier.as_ref()?.0;
        Some(Classifier { reference: reference.clone(), counted_class: app.analysis.recovery_class(&reference.name).map(str::to_owned) })
    }

    fn can_capture(app: &RvoxApp, source: Option<&SourceProbe>) -> bool {
        if app.state.is_loading() {
            return false;
        }
        source.is_some() || (app.state.dataset_path.is_none() && app.state.volume.is_none()
            && (app.state.project_path.is_some() || app.analysis.has_project() || has_unsaved_recipe(app)))
    }

    pub(super) fn stamp(app: &RvoxApp) -> Option<Stamp> {
        let source = Self::source_probe(app);
        if !Self::can_capture(app, source.as_ref()) {
            return None;
        }
        let state = &app.state;
        let playing = state.timeline.playing;
        Some(Stamp {
            important: Edits {
                geometry: source.as_ref().and_then(|_| Geometry::loaded(state)),
                source,
                view_file: state.project_path.clone(),
                measurements: app.slice.measurement_revision(),
                training: training::stamp(app),
                new_measure_label: app.slice.new_label.clone(),
                analysis: AnalysisLink::capture(app),
                count: app.analysis.settings,
                classifier: Self::classifier(app),
                mask: app.analysis.mask.recovery_settings(),
                editor: app.analysis.recovery_recipe().1.cloned(),
            },
            camera: (!playing).then_some(state.camera),
            render: (!playing).then_some(state.render),
            time: (!playing).then_some(state.timeline.time),
            playback: playing,
            lut: state.lut_gen(),
            animation: state.anim.clone(),
            crops: state.crops.regions().to_vec(),
            crop: state.crops.selected_index(),
            crop_look: state.crops.look,
            show_crops: state.crops.show,
            circular_crops: state.crops.circular,
            slice: SliceView::capture(app),
            page: app.tab,
        })
    }

    pub(super) fn capture(app: &RvoxApp) -> Option<Self> {
        let probe = Self::source_probe(app);
        if !Self::can_capture(app, probe.as_ref()) || training::stroke_in_progress(app) {
            return None;
        }
        let state = &app.state;
        let source = probe.and_then(|p| Some(Source {
            load_path: p.load_path,
            source_path: p.source_path,
            fingerprint: String::new(),
            geometry: Geometry::loaded(state)?,
            samples: loaded_samples(state.volume.as_ref()?),
            generation: p.generation,
        }));
        let mut view = state.to_project();
        // The source holds the actual sampling and path. A failed load leaves no matching volume.
        view.dataset = None;
        if source.is_none() {
            view.regions.clear();
        }
        let measurements = if source.is_some() { app.slice.list.clone() } else { MeasureList::default() };
        let training = source.as_ref().and_then(|_| training::capture(app));
        let editor = app.analysis.recovery_recipe().1.map(|recipe| Editor { title: recipe.title.clone(), settings: recipe.settings.clone() });
        Some(Self {
            version: VERSION,
            source,
            view,
            view_file: state.project_path.clone(),
            page: app.tab.into(),
            time: state.timeline.time,
            keyframe: state.timeline.selected,
            crop: state.crops.selected_index(),
            crop_look: state.crops.look,
            show_crops: state.crops.show,
            circular_crops: state.crops.circular,
            measurements,
            new_measure_label: app.slice.new_label.clone(),
            slice: SliceView::capture(app),
            analysis: AnalysisLink::capture(app),
            classifier: Self::classifier(app),
            mask: app.analysis.mask.recovery_settings(),
            count: app.analysis.settings.map(Count::from),
            editor,
            training,
        })
    }

    pub(super) fn summary(&self) -> &'static str {
        if self.analysis.is_some() {
            "Analysis session"
        } else if self.source.is_some() || self.view_file.is_some() {
            "Viewing session"
        } else {
            "Recipe editing session"
        }
    }

    pub(super) fn details(&self) -> Vec<&'static str> {
        let mut details = vec!["3-D view and transfer function"];
        if !self.view.animation.keyframes.is_empty() { details.push("Animation keyframes"); }
        if !self.view.regions.is_empty() { details.push("Crop regions"); }
        if !self.measurements.is_empty() { details.push("Completed slice measurements"); }
        if self.analysis.is_some() { details.push("Analysis project link"); }
        if self.mask.0.is_some() { details.push("Applied mask rule"); }
        if self.count.is_some() || self.classifier.is_some() { details.push("Count and classifier settings"); }
        if self.editor.is_some() { details.push("Recipe editor"); }
        if self.training.is_some() { details.push("Completed training edits"); }
        details
    }

    pub(super) fn prepare_save(&mut self, cache: &mut SourceCache) -> Result<(), String> {
        if let Some(draft) = &mut self.training {
            draft.prepare_save().map_err(str::to_owned)?;
        }
        if let Some(source) = &mut self.source {
            let probe = SourceProbe { generation: source.generation, load_path: source.load_path.clone(), source_path: source.source_path.clone() };
            let baseline = cache.fingerprint(probe).map_err(str::to_owned)?;
            if !source.fingerprint.is_empty() && source.fingerprint != baseline {
                return Err(CHANGED_SOURCE.to_owned());
            }
            source.fingerprint = baseline;
        }
        Ok(())
    }

    pub(super) fn verification_probe(&self) -> Option<VerificationProbe> {
        self.source.as_ref().map(|s| VerificationProbe { load_path: s.load_path.clone(), source_path: s.source_path.clone(), fingerprint: s.fingerprint.clone() })
    }

    pub(super) fn retain_verified_source(&mut self, verified: &VerificationProbe) {
        if let Some(source) = &mut self.source
            && source.load_path == verified.load_path && source.source_path == verified.source_path
        {
            source.fingerprint.clone_from(&verified.fingerprint);
        }
    }

    pub(super) fn verify_source(&self) -> Result<(), String> {
        if self.version != VERSION || self.view.version != rvox_core::PROJECT_VERSION {
            return Err("This recovery copy uses an unsupported format.".into());
        }
        self.verification_probe().map_or(Ok(()), |p| p.verify())
    }

    pub(super) fn prepare_restore(&self) -> RestoreInputs {
        let source = self.verify_source();
        let workspace = self.analysis.as_ref().and_then(|link| Workspace::open_read_only(&link.folder).ok());
        let scan_matches = match (&self.analysis, &workspace) {
            (Some(link), Some(w)) => link.matches(w, self.source.as_ref()),
            (None, _) => true,
            _ => false,
        };
        let classifier = self.classifier.as_ref().and_then(|saved| {
            let store = workspace.as_ref()?.store();
            let want = &saved.reference;
            let pin = store.project().classifiers.iter().find(|pin| pin.name == want.name && pin.version == want.version && pin.hash == want.hash)?;
            Some((pin.clone(), store.load_classifier(&pin.name, pin.version).ok()?))
        });
        let training = if source.is_ok() && scan_matches {
            self.training.as_ref().map(training::Draft::prepare_restore).transpose()
        } else {
            Ok(None)
        };
        RestoreInputs { source, workspace, workspace_attached: false, scan_matches, classifier, training, notices: Vec::new() }
    }

    pub(super) fn begin_restore(&self, app: &mut RvoxApp, inputs: &mut RestoreInputs) -> Result<RestoreLoad, &'static str> {
        if self.version != VERSION || self.view.version != rvox_core::PROJECT_VERSION {
            return Err("This recovery copy uses an unsupported format.");
        }
        if app.state.is_loading() || app.analysis.recovery_conflict() {
            return Err("A scan load or analysis project is already open.");
        }
        let source = self.source.as_ref();
        let scan = inputs.scan_matches.then(|| self.analysis.as_ref()?.scan.as_deref()).flatten();
        if let Some(w) = inputs.workspace.take() {
            let opening = scan.zip(source.map(|s| s.load_path.as_path()));
            if !analysis::project::attach_recovery_workspace(&mut app.analysis, &app.state, w, opening) {
                return Err("An analysis project is already open.");
            }
            inputs.workspace_attached = true;
        }
        if !inputs.scan_matches {
            inputs.notices.push(NO_PROJECT);
            if self.analysis.as_ref().is_some_and(|link| link.scan.is_some()) {
                return Ok(RestoreLoad::Ready);
            }
        }
        let Some(source) = source else { return Ok(RestoreLoad::Ready) };
        if let Err(reason) = &inputs.source {
            inputs.notices.push(if reason == CHANGED_SOURCE { CHANGED_SOURCE } else { NO_SOURCE });
            return Ok(RestoreLoad::Ready);
        }
        if !source.geometry.fits(&app.state.effective_load_options()) {
            inputs.notices.push("The saved scan sampling exceeds the current load limits.");
            return Ok(RestoreLoad::Ready);
        }
        let g = &source.geometry;
        app.state.start_recovery_load(source.load_path.clone(), g.step, g.roi, g.quality);
        Ok(RestoreLoad::Pending)
    }

    pub(super) fn finish_restore(self, app: &mut RvoxApp, ctx: &egui::Context, mut inputs: RestoreInputs, sampled_source_ok: bool) -> Result<Vec<&'static str>, &'static str> {
        if app.state.is_loading() {
            return Err("The recovery scan has not finished loading.");
        }
        let project_matches = matches_recovery_workspace(self.analysis.as_ref(), app.analysis.workspace.as_ref());
        if app.analysis.project.recovery_replay_conflict() || (!project_matches && (inputs.workspace_attached || app.analysis.has_project())) {
            return Err("The analysis project changed during recovery. The original recovery entry was kept.");
        }
        if self.source.is_none() && app.state.volume.is_some() {
            return Err("A scan was opened during recovery. The original recovery entry was kept.");
        }
        if let Some(e) = self.editor {
            app.analysis.recover_recipe(Recipe { title: e.title, settings: e.settings });
        }
        if let Some(source) = &self.source {
            let matches = sampled_source_ok && inputs.source.is_ok() && Self::matches_loaded(app, source, self.analysis.as_ref());
            if !matches {
                if inputs.notices.is_empty() {
                    inputs.notices.push(if sampled_source_ok { CHANGED_FRAME } else { CHANGED_SOURCE });
                }
                return Ok(inputs.notices);
            }
        }
        app.state.apply_recovered_view(self.view, self.time, self.keyframe);
        app.state.project_path = self.view_file;
        app.tab = self.page.into();
        if let Some(i) = self.crop {
            app.state.crops.select(i);
        }
        app.state.crops.look = self.crop_look;
        app.state.crops.show = self.show_crops;
        app.state.crops.circular = self.circular_crops;
        if let Some(volume) = app.state.volume.as_ref() {
            if self.measurements.valid_for_volume(volume) {
                self.slice.restore(app, self.measurements);
                app.slice.new_label = clean_label(&self.new_measure_label);
            } else {
                inputs.notices.push("The saved measurement list did not match the recovered scan.");
            }
        }
        if !project_matches || !inputs.scan_matches {
            return Ok(inputs.notices);
        }
        let model_missing = self.classifier.is_some() && inputs.classifier.is_none();
        if let (Some(saved), Some((pin, model))) = (self.classifier, inputs.classifier) {
            if let Some(class) = saved.counted_class.filter(|name| model.classes.iter().any(|c| &c.name == name)) {
                app.analysis.recover_class(pin.name.clone(), class);
            }
            analysis::project::install_recovery_classifier(app, pin, model);
        } else if model_missing {
            inputs.notices.push("The exact saved classifier version could not be loaded.");
        }
        if let Some(count) = self.count {
            if !model_missing && let Some(settings) = count.settings(app.analysis.classifier.as_ref().map(|(_, model)| model)) {
                app.analysis.settings = Some(settings);
                app.analysis.touch();
            } else {
                inputs.notices.push("The saved count settings could not be applied.");
            }
        }
        let (mask, only_inside, resolution) = self.mask;
        if let Some(mask) = mask {
            match analysis::mask::recover_settings(app, ctx, mask, only_inside, resolution) {
                analysis::mask::Recovery::Applied => {}
                analysis::mask::Recovery::Pending => {
                    if app.analysis.mask.recovery_settings() != (Some(mask), only_inside, resolution) {
                        inputs.notices.push("The saved mask rule could not be carried forward.");
                    }
                }
                analysis::mask::Recovery::Unavailable => inputs.notices.push("The saved mask rule could not be applied."),
            }
        }
        if self.training.is_some() {
            match inputs.training {
                Ok(Some(draft)) if !model_missing => {
                    match draft.install(app) {
                        Ok(()) => inputs.notices.push("Recovered training edits remain available after quitting. File > Recover session can discard this copy."),
                        Err(e) => inputs.notices.push(e),
                    }
                }
                Err(e) => inputs.notices.push(e),
                _ => inputs.notices.push("The training draft requires the recovered scan and classifier."),
            }
        }
        Ok(inputs.notices)
    }

    fn matches_loaded(app: &RvoxApp, source: &Source, link: Option<&AnalysisLink>) -> bool {
        app.analysis.scan.as_deref() == link.and_then(|link| link.scan.as_deref()) && source.matches_loaded(&app.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{Decimation, LoadOptions, VolumeMeta};

    #[test]
    fn analysis_replay_requires_the_expected_read_only_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let a = Workspace::create(&dir.path().join("a.rvoxproj"), "First", None).unwrap();
        let b = Workspace::create(&dir.path().join("b.rvoxproj"), "Other", None).unwrap();
        let link = AnalysisLink { folder: a.store().folder().to_path_buf(), scan: None, scan_fingerprint: None };
        let expected = Workspace::open_read_only(&link.folder).unwrap();
        let other = Workspace::open_read_only(b.store().folder()).unwrap();
        assert!(matches_recovery_workspace(None, None));
        assert!(matches_recovery_workspace(Some(&link), Some(&expected)));
        assert!(!matches_recovery_workspace(Some(&link), Some(&a)));
        assert!(!matches_recovery_workspace(Some(&link), Some(&other)));
        assert!(!matches_recovery_workspace(Some(&link), None));
        assert!(!matches_recovery_workspace(None, Some(&expected)));
    }

    #[test]
    fn selected_slice_uses_the_volume_folder_fingerprint_and_keeps_one_baseline() {
        let dir = tempfile::tempdir().unwrap();
        let anchor = dir.path().join("rec0001.tif");
        let other = dir.path().join("rec0002.tif");
        std::fs::write(&anchor, b"first slice").unwrap();
        std::fs::write(&other, b"second slice").unwrap();
        let probe = SourceProbe { generation: 1, load_path: anchor, source_path: dir.path().to_path_buf() };
        let mut cache = SourceCache::default();
        let baseline = cache.fingerprint(probe.clone()).unwrap();
        std::fs::write(other, b"edited slice").unwrap();
        assert_eq!(cache.fingerprint(probe.clone()).unwrap(), baseline);
        let check = VerificationProbe { load_path: probe.load_path, source_path: probe.source_path, fingerprint: baseline };
        assert_eq!(check.verify().unwrap_err(), CHANGED_SOURCE);
    }

    fn synthetic_state() -> AppState {
        let mut state = AppState::new(rvox_session::Settings::default(), None);
        let path = std::path::absolute("recovery-synthetic.raw").unwrap();
        let full = Dims::new(16, 16, 16);
        let dims = Dims::new(8, 8, 8);
        let volume = Volume::from_u8(dims, [2.0; 3], vec![7; dims.voxels()]).unwrap().with_meta(VolumeMeta {
            source: Some(path.clone()), source_dims: Some(full), decimation: 2, spacing_known: true, ..VolumeMeta::default()
        });
        let histogram = rvox_proc::histogram(&volume);
        state.install_volume(volume, histogram, false);
        state.dataset_path = Some(path.clone());
        state.loaded_dataset = Some((path, LoadOptions { decimation: Decimation::Fixed(2), quality: LoadQuality::Best, ..LoadOptions::default() }));
        state.load_info = Some(rvox_loader::LoadInfo { name: "synthetic".into(), stack: None, source_dims: full, target_dims: dims, step: 2, voxel: VoxelType::U8, from_cache: false });
        state
    }

    #[test]
    fn recovered_geometry_tracks_loaded_options_calibration_and_active_source() {
        let mut state = synthetic_state();
        let probe = SourceProbe::loaded(&state).unwrap();
        let source = Source {
            generation: probe.generation,
            load_path: probe.load_path,
            source_path: probe.source_path,
            fingerprint: "test fingerprint".to_owned(),
            geometry: Geometry::loaded(&state).unwrap(),
            samples: loaded_samples(state.volume.as_ref().unwrap()),
        };
        let roundtrip: Source = serde_json::from_slice(&serde_json::to_vec(&source).unwrap()).unwrap();
        state.settings.load_options = LoadOptions { decimation: Decimation::Fixed(17), quality: LoadQuality::Fast, ..Default::default() };
        assert_eq!(roundtrip.geometry.step, 2);
        assert_eq!(roundtrip.geometry.quality, LoadQuality::Best);
        assert!(roundtrip.matches_loaded(&state));
        state.volume.as_mut().unwrap().set_spacing_um([3.0; 3]).unwrap();
        assert!(!roundtrip.matches_loaded(&state));
        state.volume.as_mut().unwrap().set_spacing_um([2.0; 3]).unwrap();
        state.dataset_path = Some("other.raw".into());
        assert!(SourceProbe::loaded(&state).is_none());
        assert!(!roundtrip.matches_loaded(&state));
    }

    #[test]
    fn restored_count_rules_preserve_unlimited_values() {
        let mut original = CountSettings::for_object(50.0, 0.5, 2);
        original.set_clump_rule(false);
        let saved = serde_json::to_vec(&Count::from(original)).unwrap();
        let restored: Count = serde_json::from_slice(&saved).unwrap();
        assert_eq!(restored.settings(None), Some(original));
    }
}
