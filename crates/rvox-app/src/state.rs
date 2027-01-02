//! GUI-free application state and controller. Every user action is a method
//! here, so the behaviour is unit-testable without a window or a GPU. The
//! eframe `App` only draws panels and forwards actions to this type.

use glam::{Vec2, Vec3};
use rvox_anim::AnimState;
use rvox_cache::Cache;
use rvox_core::{
    Dims,
    Animation, CameraState, Decimation, Easing, Histogram, Keyframe, LoadOptions, Project, RenderSettings, TfLut,
    TransferFunction, Volume,
};
use rvox_loader::{LoadEvent, LoadHandle, LoadInfo, LoadSource, LoadStats};
use rvox_session::Settings;
use rvox_system::limits::{Limits, Scan};
use rvox_ui_panels::{TimelineState, ViewRequest};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Length of the baked transfer-function table.
pub const LUT_LEN: usize = 4096;
/// The camera counts as "moving" until this long after the last input.
pub const INTERACT_IDLE: Duration = Duration::from_millis(180);
/// While interacting, viewports above this many pixels render at reduced resolution.
pub const REDUCE_ABOVE_PIXELS: u64 = 1_000_000;
pub const REDUCED_SCALE: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug)]
pub struct StatusMessage {
    pub severity: Severity,
    pub text: String,
    pub at: Instant,
}

/// A load running in the background.
pub struct ActiveLoad {
    pub handle: LoadHandle,
    pub path: PathBuf,
    pub started: Instant,
    /// Keep the current camera / window / transfer function (project open).
    pub keep_view: bool,
    /// The options submitted with this particular load.
    options: LoadOptions,
    /// Recovery messages omit the source path, scan name and loader errors that may name either.
    recovery: bool,
    /// The scan still in the viewer while this request has no volume of its own.
    previous: Option<PreviousDataset>,
    project: Option<ProjectLoad>,
    pub got_volume: bool,
    pub got_preview: bool,
    /// The last words of the status line when the load is finished.
    pub note: Option<String>,
}

struct PreviousDataset {
    generation: u64,
    path: Option<PathBuf>,
    loaded: Option<(PathBuf, LoadOptions)>,
    from_recovery: bool,
    info: Option<LoadInfo>,
    stats: Option<LoadStats>,
    time_to_preview: Option<Duration>,
}

struct ProjectLoad {
    path: Option<PathBuf>,
    view: Project,
}

/// What the GPU side must draw; produced by [`AppState::render_request`].
#[derive(Clone, Debug)]
pub struct RenderRequest {
    pub camera: CameraState,
    pub settings: RenderSettings,
    /// Size to render at (may be smaller than the full viewport while interacting).
    pub size: (u32, u32),
    pub interactive: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct RenderKey {
    camera: CameraState,
    settings: RenderSettings,
    size: (u32, u32),
    lut_gen: u64,
    volume_gen: u64,
}

pub struct AppState {
    pub settings: Settings,
    /// Where settings are stored (`None` = the per-user default directory).
    pub settings_dir: Option<PathBuf>,
    pub settings_dirty: bool,
    pub cache: Option<Arc<Cache>>,
    /// Largest 3-D texture edge of the GPU (limits the load decimation).
    pub gpu_max_dim: u32,
    /// What this computer can load. Until the system is known it sets no limit.
    pub limits: Limits,

    pub dataset_path: Option<PathBuf>,
    pub project_path: Option<PathBuf>,
    pub volume: Option<Volume>,
    pub histogram: Option<Histogram>,
    pub load_info: Option<LoadInfo>,
    pub load_stats: Option<LoadStats>,
    pub preview_only: bool,
    pub time_to_preview: Option<Duration>,

    pub tf: TransferFunction,
    pub lut: TfLut,
    pub camera: CameraState,
    pub render: RenderSettings,
    /// Crop regions of the loaded dataset.
    pub crops: crate::croplist::CropList,
    pub anim: Animation,
    pub timeline: TimelineState,
    /// Playhead time last applied to the camera.
    pub applied_time: f32,

    pub load: Option<ActiveLoad>,
    /// Provenance of the installed full volume. Cleared as soon as another load is requested.
    pub(crate) loaded_dataset: Option<(PathBuf, LoadOptions)>,
    loaded_from_recovery: bool,
    /// The line of the run log for the load in progress.
    load_job: Option<rvox_session::Job>,
    pub status: Option<StatusMessage>,
    pub history: Vec<StatusMessage>,
    pub error_dialog: Option<String>,

    pub viewport_aspect: f32,
    /// The user edited the intensity window; do not overwrite it automatically.
    pub window_touched: bool,

    interacting: bool,
    last_input: Option<Instant>,
    last_key: Option<RenderKey>,
    lut_gen: u64,
    lut_uploaded: u64,
    volume_gen: u64,
    upload_pending: bool,
}

impl AppState {
    pub fn new(settings: Settings, settings_dir: Option<PathBuf>) -> Self {
        let render = RenderSettings { quality: settings.final_quality.clamp(0.1, 4.0), ..RenderSettings::default() };
        let tf = TransferFunction::default();
        let lut = rvox_tf::bake(&tf, LUT_LEN);
        Self {
            settings,
            settings_dir,
            settings_dirty: false,
            cache: None,
            gpu_max_dim: 2048,
            limits: Limits { side: 16384, ..Limits::new(&Default::default(), LoadOptions::default()) },
            dataset_path: None,
            project_path: None,
            volume: None,
            histogram: None,
            load_info: None,
            load_stats: None,
            load_job: None,
            preview_only: false,
            time_to_preview: None,
            tf,
            lut,
            camera: default_camera(),
            render,
            crops: Default::default(),
            anim: Animation::default(),
            timeline: TimelineState::default(),
            applied_time: 0.0,
            load: None,
            loaded_dataset: None,
            loaded_from_recovery: false,
            status: None,
            history: Vec::new(),
            error_dialog: None,
            viewport_aspect: 1.0,
            window_touched: false,
            interacting: false,
            last_input: None,
            last_key: None,
            lut_gen: 1,
            lut_uploaded: 0,
            volume_gen: 0,
            upload_pending: false,
        }
    }

    // ------------------------------------------------------------ messages

    pub fn message(&mut self, severity: Severity, text: impl Into<String>) {
        let text = text.into();
        match severity {
            Severity::Info => log::info!("{text}"),
            Severity::Warn => log::warn!("{text}"),
            Severity::Error => log::error!("{text}"),
        }
        let m = StatusMessage { severity, text, at: Instant::now() };
        self.history.push(m.clone());
        if self.history.len() > 200 {
            self.history.remove(0);
        }
        self.status = Some(m);
    }
    pub fn info(&mut self, text: impl Into<String>) {
        self.message(Severity::Info, text);
    }
    pub fn warn(&mut self, text: impl Into<String>) {
        self.message(Severity::Warn, text);
    }
    /// Log an error, show it in the status bar and in an error dialog.
    pub fn error(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.message(Severity::Error, text.clone());
        self.error_dialog = Some(text);
    }

    // ------------------------------------------------------------ settings

    pub fn save_settings(&mut self) {
        let r = match &self.settings_dir {
            Some(d) => self.settings.save_to(d),
            // A test must never write into the settings of the person who runs it.
            None if cfg!(test) => Ok(()),
            None => self.settings.save(),
        };
        self.settings_dirty = false; // never retry every frame
        if let Err(e) = r {
            self.message(Severity::Warn, format!("Could not save settings: {e}"));
        }
    }

    pub fn mark_settings_dirty(&mut self) {
        self.settings_dirty = true;
    }

    /// The user changed `render.quality` (the "final" quality slider).
    pub fn sync_quality_from_render(&mut self) {
        let q = self.render.quality.clamp(0.1, 4.0);
        if (self.settings.final_quality - q).abs() > 1e-6 {
            self.settings.final_quality = q;
            self.mark_settings_dirty();
        }
    }

    /// Open (creating if needed) the on-disk cache from the settings.
    pub fn ensure_cache(&mut self) -> Option<Arc<Cache>> {
        if self.cache.is_none() {
            let dir = crate::system::cache_folder(&self.settings);
            match dir {
                Some(d) => match Cache::new(d.clone(), self.settings.cache_limit_bytes) {
                    Ok(c) => self.cache = Some(Arc::new(c)),
                    Err(e) => self.message(Severity::Warn, format!("Volume cache disabled ({}): {e}", d.display())),
                },
                None => self.message(Severity::Warn, "No cache directory available; volumes will not be cached."),
            }
        }
        self.cache.clone()
    }

    /// Size of the volume cache as text, for the confirmation ("31.2 GB in 14 entries").
    pub fn cache_size_text(&mut self) -> String {
        match self.ensure_cache() {
            Some(c) => {
                let n = c.entries().map(|e| e.len()).unwrap_or(0);
                format!("{:.1} GB in {n} entries", c.size_bytes() as f64 / (1u64 << 30) as f64)
            }
            None => "no cache folder".into(),
        }
    }

    pub fn clear_cache(&mut self) {
        match self.ensure_cache() {
            Some(c) => match c.clear() {
                Ok(n) => self.info(format!("Cache cleared: {n} entries removed.")),
                Err(e) => self.message(Severity::Error, format!("Could not clear the cache: {e}")),
            },
            None => self.warn("There is no cache to clear."),
        }
    }

    // ------------------------------------------------------------- loading

    pub fn is_loading(&self) -> bool {
        self.load.is_some()
    }

    /// Options for the next load: the user's options limited to what the computer can hold.
    pub fn effective_load_options(&self) -> LoadOptions {
        self.limit_load_options(&self.settings.load_options)
    }

    fn limit_load_options(&self, requested: &LoadOptions) -> LoadOptions {
        let mut o = self.limits.hold(requested);
        o.max_dim = o.max_dim.min(self.gpu_max_dim.max(64));
        o
    }

    /// Open a dataset folder, a slice/volume file or a project file.
    pub fn open_path(&mut self, path: &Path) {
        let lower = path.to_string_lossy().to_ascii_lowercase();
        if lower.ends_with(".json") {
            self.open_project(path);
        } else {
            self.start_load(path.to_path_buf(), false);
        }
    }

    /// Open a scan that is small by intent (a substack that was just saved) at full resolution
    /// and whole, whatever the load step and the region of interest of Load options are. Only
    /// this load: Load options stay as they are. `dims`, `bytes_per_voxel`: of the scan.
    pub fn open_whole(&mut self, path: &Path, dims: Dims, bytes_per_voxel: usize) {
        let set = self.effective_load_options();
        if dims.max_dim() > set.max_dim {
            self.start_load(path.to_path_buf(), false);
            self.warn(format!(
                "The substack is larger than {} voxels on a side: it is loaded with your Load options, not at full resolution.",
                set.max_dim
            ));
            return;
        }
        let note = whole_note(&set, dims, bytes_per_voxel);
        let whole = LoadOptions { decimation: Decimation::Fixed(1), roi: None, ..set };
        self.start_load_with(path.to_path_buf(), false, whole, false);
        if let (Some(l), Some(text)) = (&mut self.load, &note) {
            l.note = Some(text.clone());
        }
        if let Some(text) = note {
            self.info(text);
        }
    }

    /// Start loading `path`, cancelling any load in progress.
    pub fn start_load(&mut self, path: PathBuf, keep_view: bool) {
        let opts = self.effective_load_options();
        self.start_load_with(path, keep_view, opts, false);
    }

    /// Recreate the loaded sampling grid while retaining this machine's limits.
    pub(crate) fn start_recovery_load(&mut self, path: PathBuf, step: u32, roi: Option<rvox_core::Roi>, quality: rvox_core::LoadQuality) {
        let opts = LoadOptions { decimation: Decimation::Fixed(step), roi, quality, preview: false, ..self.effective_load_options() };
        self.start_load_with(path, false, opts, true);
    }

    fn start_load_with(&mut self, path: PathBuf, keep_view: bool, opts: LoadOptions, recovery: bool) {
        self.abandon_load();
        let previous = self.volume.as_ref().map(|_| PreviousDataset {
            generation: self.volume_gen,
            path: self.dataset_path.clone(),
            loaded: self.loaded_dataset.clone(),
            from_recovery: self.loaded_from_recovery,
            info: self.load_info.clone(),
            stats: self.load_stats.clone(),
            time_to_preview: self.time_to_preview,
        });
        // Preserve the crop frame of the volume still on screen. Switch it on the first
        // replacement volume, so cancellation also preserves any intervening crop edits.
        if previous.is_none() {
            self.crops.switch_dataset(self.dataset_path.take(), Some(path.clone()));
        }
        let cache = if opts.use_cache { self.ensure_cache() } else { None };
        self.load_job = Some(if recovery {
            rvox_session::Job::start("load recovered scan")
        } else {
            rvox_session::Job::start(format!("load {} (max_dim {}, cache {})", path.display(), opts.max_dim, cache.is_some()))
        });
        self.loaded_dataset = None;
        self.loaded_from_recovery = false;
        let handle = rvox_loader::start_load(LoadSource::Path(path.clone()), opts.clone(), cache);
        self.load = Some(ActiveLoad {
            handle,
            path: path.clone(),
            started: Instant::now(),
            keep_view,
            options: opts,
            recovery,
            previous,
            project: None,
            got_volume: false,
            got_preview: false,
            note: None,
        });
        if !recovery {
            self.settings.last_open_folder =
                Some(if path.is_dir() { path.clone() } else { path.parent().map(Path::to_path_buf).unwrap_or_else(|| path.clone()) });
        }
        self.dataset_path = Some(path.clone());
        if recovery {
            self.info("Opening recovered scan ...");
        } else {
            self.info(format!("Opening {} ...", path.display()));
        }
    }

    /// Reload the current dataset (e.g. after changing the load options).
    pub fn reload(&mut self) {
        match self.dataset_path.clone() {
            Some(p) => self.start_load(p, true),
            None => self.warn("Nothing to reload: open a dataset first."),
        }
    }

    pub fn cancel_load(&mut self) {
        if self.load.is_some() {
            self.abandon_load();
            self.info("Loading cancelled.");
        }
    }

    fn abandon_load(&mut self) {
        let Some(load) = self.load.take() else { return };
        load.handle.cancel();
        drop(self.load_job.take());
        if let Some(previous) = load.previous.filter(|p| p.generation == self.volume_gen) {
            self.dataset_path = previous.path;
            self.loaded_dataset = previous.loaded;
            self.loaded_from_recovery = previous.from_recovery;
            self.load_info = previous.info;
            self.load_stats = previous.stats;
            self.time_to_preview = previous.time_to_preview;
        } else if !load.got_volume {
            self.crops.switch_dataset(self.dataset_path.take(), None);
            self.load_info = None;
            self.load_stats = None;
            self.time_to_preview = None;
        }
    }

    /// Poll the loader (call every frame). Returns true when something changed.
    pub fn poll_load(&mut self) -> bool {
        let mut changed = false;
        while let Some(ev) = self.load.as_ref().and_then(|l| l.handle.try_recv()) {
            self.handle_event(ev);
            changed = true;
        }
        changed
    }

    /// Apply one loader event (also used directly by tests).
    pub fn handle_event(&mut self, ev: LoadEvent) {
        let recovery = self.load.as_ref().is_some_and(|l| l.recovery);
        match ev {
            LoadEvent::Started(info) => {
                if let Some(why) = self.too_large(&info) {
                    if let Some(j) = self.load_job.take() {
                        j.ok("stopped: too large for this computer");
                    }
                    self.abandon_load();
                    self.warn(&why);
                    self.error_dialog = Some(why);
                    return;
                }
                self.info(format!(
                    "Loading {}: {} x {} x {} voxels, step {}{}",
                    if recovery { "recovered scan" } else { info.name.as_str() },
                    info.target_dims.x,
                    info.target_dims.y,
                    info.target_dims.z,
                    info.step,
                    if info.from_cache { " (from cache)" } else { "" }
                ));
                self.load_info = Some(info);
                self.load_stats = None;
                self.time_to_preview = None;
            }
            LoadEvent::Preview { volume, histogram, elapsed } => {
                self.time_to_preview = Some(elapsed);
                self.install_volume(volume, histogram, true);
                self.info(format!("Preview ready in {} ms; loading full resolution ...", elapsed.as_millis()));
            }
            LoadEvent::Finished(loaded) => {
                let loaded = *loaded;
                let name = if recovery { "recovered scan".to_owned() } else { loaded.volume.meta.name.clone() };
                self.install_volume(loaded.volume, loaded.histogram, false);
                self.time_to_preview = loaded.stats.time_to_preview.or(self.time_to_preview);
                self.info(format!("Loaded {name}: {}", describe_stats(&loaded.stats)));
                if let Some(v) = &self.volume {
                    let (d, sp) = (v.dims(), v.spacing_um());
                    let at = if recovery { name } else { self.dataset_path.as_ref().map(|p| p.display().to_string()).unwrap_or_default() };
                    log::info!(target: rvox_session::STEP, "dataset loaded: {at}, {} x {} x {} voxels of {:.3} x {:.3} x {:.3} um, {:.2} s", d.x, d.y, d.z, sp[0], sp[1], sp[2], loaded.stats.elapsed.as_secs_f64());
                }
                if let Some(j) = self.load_job.take() {
                    j.ok(describe_stats(&loaded.stats));
                }
                self.load_stats = Some(loaded.stats);
                self.load_info = Some(loaded.info);
                if let Some(l) = self.load.take() {
                    self.loaded_dataset = Some((l.path.clone(), l.options));
                    self.loaded_from_recovery = l.recovery;
                    if !l.recovery {
                        let p = self.dataset_path.clone().unwrap_or(l.path);
                        self.settings.add_recent(p);
                        self.save_settings();
                    }
                    if let Some(note) = l.note {
                        self.info(note);
                    }
                }
            }
            LoadEvent::Failed(msg) => {
                let msg = if recovery { "the recovery scan could not be loaded".to_owned() } else { msg };
                if let Some(j) = self.load_job.take() {
                    j.failed(&msg);
                }
                let had_preview = self.load.as_ref().is_some_and(|l| l.got_volume);
                self.abandon_load();
                if had_preview {
                    self.error(format!("Loading failed: {msg}. The low-resolution preview is still shown."));
                } else {
                    self.error(format!("Could not open the dataset: {msg}"));
                }
            }
            LoadEvent::Cancelled => {
                self.abandon_load();
                self.info("Loading cancelled.");
            }
        }
    }

    /// The open scan at full size, for the table of Load options.
    pub fn load_scan(&self) -> Option<rvox_ui_panels::LoadScan> {
        let i = self.load_info.as_ref()?;
        match &i.stack {
            Some(s) => Some(rvox_ui_panels::LoadScan { full: s.dims(), voxel: s.info.voxel, one_file: false }),
            // The size of a single file is known only when all of it was loaded.
            None => (self.volume.as_ref()?.meta.roi.is_none()).then_some(rvox_ui_panels::LoadScan { full: i.source_dims, voxel: i.voxel, one_file: true }),
        }
    }

    /// Why a load that has just begun cannot end well: main memory cannot hold it.
    fn too_large(&self, info: &LoadInfo) -> Option<String> {
        // The cache is a mapped file; a single volume file is there already when it reports.
        let load = self.load.as_ref()?;
        if info.from_cache || info.stack.is_none() {
            return None;
        }
        let scan = Scan { dims: info.source_dims, voxel: info.voxel, one_file: false };
        let need = self.limits.need(&scan, info.step, load.options.quality, 1).volume;
        let most = self.limits.memory_most().filter(|m| need > *m)?;
        let (step, _) = self.limits.auto_reason(&scan, &load.options);
        Some(format!(
            "The scan was not loaded: with step {} it needs {} of memory, and this computer can give {}. Choose Auto (1/{step}) or a region of interest in File > Load options.",
            info.step,
            rvox_system::gb(need),
            rvox_system::gb(most)
        ))
    }

    /// Swap a (preview or full) volume in. First volume of a load fits the camera.
    pub fn install_volume(&mut self, volume: Volume, histogram: Histogram, preview: bool) {
        self.loaded_dataset = None;
        self.loaded_from_recovery = false;
        let (keep_view, first, project) = match &mut self.load {
            Some(l) => {
                let first = !l.got_volume;
                if let Some(previous) = l.previous.take() {
                    self.crops.switch_dataset(previous.path, Some(l.path.clone()));
                }
                l.got_volume = true;
                l.got_preview |= preview;
                (l.keep_view, first, l.project.take())
            }
            None => (false, true, None),
        };
        if let Some(project) = project {
            self.install_project_view(project);
        }
        if first && !keep_view {
            self.camera = default_camera();
            rvox_camera::fit(&mut self.camera, volume.world_size(), self.viewport_aspect);
        }
        if !keep_view && !self.window_touched {
            self.render.window = rvox_proc::auto_window(&histogram, 0.5, 99.9);
        }
        self.preview_only = preview;
        self.crops.volume_at(crate::croplist::corner_um(&volume));
        self.volume = Some(volume);
        self.histogram = Some(histogram);
        self.volume_gen += 1;
        self.upload_pending = true;
        self.last_key = None;
    }

    /// Show the built-in phantom as if it had been loaded (debug / tests).
    pub fn load_phantom(&mut self, n: u32) {
        self.load_noisy_phantom(n.min(512), 0);
    }

    /// The phantom with noise of at most `noise` grey values up and down, the same on every run
    /// (for tours: a scan without noise is no test of a classifier). Up to 1600 voxels per axis.
    pub fn load_noisy_phantom(&mut self, n: u32, noise: u8) {
        self.abandon_load();
        let mut v = rvox_core::phantom::cube(n.clamp(8, 1600));
        if noise > 0 {
            let mut data = v.as_u8().unwrap_or_default().to_vec();
            let (span, slice) = (u64::from(noise) * 2 + 1, v.dims().slice_len());
            std::thread::scope(|scope| {
                let threads = std::thread::available_parallelism().map_or(4, |t| t.get());
                let part = v.dims().z.div_ceil(threads as u32).max(1) as usize * slice;
                for (t, voxels) in data.chunks_mut(part).enumerate() {
                    scope.spawn(move || {
                        for (i, value) in voxels.iter_mut().enumerate() {
                            // A number that looks random, from the place of the voxel.
                            let mut h = ((t * part + i) as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                            h = (h ^ (h >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                            let step = ((h >> 33) % span) as i16 - i16::from(noise);
                            *value = (i16::from(*value) + step).clamp(0, 255) as u8;
                        }
                    });
                }
            });
            if let Ok(noisy) = rvox_core::Volume::from_u8(v.dims(), v.spacing_um(), data) {
                v = noisy.with_meta(v.meta.clone());
            }
        }
        let h = rvox_proc::histogram(&v);
        self.crops.switch_dataset(self.dataset_path.take(), None);
        self.install_volume(v, h, false);
        self.load_info = None;
    }

    /// Counter that changes whenever the baked transfer function changes.
    pub fn lut_gen(&self) -> u64 {
        self.lut_gen
    }

    /// Counter that changes whenever a different volume is installed.
    pub fn volume_gen(&self) -> u64 {
        self.volume_gen
    }

    /// The volume the GPU must upload next, if any (consumes the request).
    pub fn take_upload(&mut self) -> Option<Volume> {
        if self.upload_pending {
            self.upload_pending = false;
            self.volume.clone()
        } else {
            None
        }
    }

    // ---------------------------------------------------------- projects

    pub fn to_project(&self) -> Project {
        let previous = self.load.as_ref().and_then(|load| load.previous.as_ref()).filter(|p| p.generation == self.volume_gen);
        let (path, loaded, from_recovery) = match previous {
            Some(p) => (&p.path, &p.loaded, p.from_recovery),
            None => (&self.dataset_path, &self.loaded_dataset, self.loaded_from_recovery),
        };
        let dataset = path.clone().map(|path| {
            let load = loaded.as_ref()
                .filter(|(loaded, _)| from_recovery && loaded == &path)
                .map_or_else(|| self.settings.load_options.clone(), |(_, options)| options.clone());
            rvox_core::DatasetRef { path, load }
        });
        Project {
            version: rvox_core::PROJECT_VERSION,
            dataset,
            tf: self.tf.clone(),
            camera: self.camera,
            render: self.render,
            animation: self.anim.clone(),
            regions: self.crops.from_scan_corner(),
        }
    }

    pub fn save_project(&mut self, path: &Path) -> Result<(), String> {
        match rvox_session::save_project(path, &self.to_project()) {
            Ok(()) => {
                self.project_path = Some(path.to_path_buf());
                Ok(())
            }
            Err(e) => Err(format!("Could not save the project: {e}")),
        }
    }

    pub fn open_project(&mut self, path: &Path) {
        match rvox_session::load_project(path) {
            Ok(p) => self.apply_project_at(p, Some(path.to_path_buf())),
            Err(e) => self.error(format!("Could not open the project {}: {e}", path.display())),
        }
    }

    pub fn apply_project(&mut self, p: Project) {
        self.apply_project_at(p, None);
    }

    fn apply_project_at(&mut self, p: Project, path: Option<PathBuf>) {
        if let Some(ds) = &p.dataset {
            let opts = self.limit_load_options(&ds.load);
            self.start_load_with(ds.path.clone(), true, opts, false);
            if let Some(load) = &mut self.load {
                load.project = Some(ProjectLoad { path, view: p });
            }
        } else {
            self.abandon_load();
            self.install_project_view(ProjectLoad { path, view: p });
            if let Some(volume) = &self.volume {
                self.crops.volume_at(crate::croplist::corner_um(volume));
            }
        }
    }

    fn install_project_view(&mut self, project: ProjectLoad) {
        let Project { dataset, regions, tf, camera, render, animation, .. } = project.view;
        self.set_project_view(tf, camera, render, animation);
        self.sync_quality_from_render();
        self.crops.replace(regions);
        if let Some(dataset) = dataset {
            self.settings.load_options = dataset.load;
        }
        if let Some(path) = project.path {
            self.info(format!("Project {} opened.", path.display()));
            self.project_path = Some(path);
        }
    }

    pub(crate) fn apply_recovered_view(&mut self, p: Project, time: f32, selected: Option<usize>) {
        self.set_project_view(p.tf, p.camera, p.render, p.animation);
        self.timeline.time = time.clamp(0.0, self.anim.duration());
        self.timeline.selected = selected.filter(|&i| i < self.anim.keyframes.len());
        self.applied_time = self.timeline.time;
        self.crops.replace(p.regions);
        if let Some(volume) = &self.volume {
            self.crops.volume_at(crate::croplist::corner_um(volume));
        }
    }

    fn set_project_view(&mut self, tf: TransferFunction, camera: CameraState, render: RenderSettings, animation: Animation) {
        self.tf = tf;
        self.camera = camera;
        self.render = render;
        self.anim = animation;
        self.timeline = TimelineState::default();
        self.applied_time = self.timeline.time;
        self.window_touched = true;
        self.rebake();
        self.last_key = None;
    }

    // ----------------------------------------------------- transfer function

    pub fn rebake(&mut self) {
        rvox_tf::sanitize_tf(&mut self.tf);
        self.lut = rvox_tf::bake(&self.tf, LUT_LEN);
        self.lut_gen += 1;
    }

    pub fn set_tf(&mut self, tf: TransferFunction) {
        self.tf = tf;
        self.rebake();
    }

    pub fn apply_preset(&mut self, name: &str) -> bool {
        match rvox_tf::preset(name) {
            Some(tf) => {
                self.set_tf(tf);
                true
            }
            None => {
                self.warn(format!("Unknown transfer-function preset {name:?}"));
                false
            }
        }
    }

    pub fn reset_tf(&mut self) {
        self.set_tf(TransferFunction::default());
    }

    pub fn load_tf_file(&mut self, path: &Path) {
        match rvox_tf::load(path) {
            Ok(tf) => {
                self.set_tf(tf);
                self.info(format!("Transfer function loaded from {}", path.display()));
            }
            Err(e) => self.error(format!("Could not load the transfer function: {e}")),
        }
    }

    pub fn save_tf_file(&mut self, path: &Path) {
        match rvox_tf::save(path, &self.tf) {
            Ok(()) => self.info(format!("Transfer function saved to {}", path.display())),
            Err(e) => self.error(format!("Could not save the transfer function: {e}")),
        }
    }

    pub fn import_ctvox_tf(&mut self, path: &Path) {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "imported".into());
        let r = std::fs::read(path)
            .map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|b| rvox_tf::import_ctvox_tf(&b, &name).map_err(|e| e.to_string()));
        match r {
            Ok(tf) => {
                self.set_tf(tf);
                self.info(format!("Imported the transfer function {}", path.display()));
            }
            Err(e) => self.error(format!("Could not import the transfer function: {e}")),
        }
    }

    /// Take the baked LUT if it changed since the last upload.
    pub fn take_lut(&mut self) -> Option<TfLut> {
        if self.lut_uploaded != self.lut_gen {
            self.lut_uploaded = self.lut_gen;
            Some(self.lut.clone())
        } else {
            None
        }
    }

    /// Call after panels edited `render`; remembers manual window edits.
    pub fn note_render_edit(&mut self, old: &RenderSettings) {
        if old.window != self.render.window {
            self.window_touched = true;
        }
        if old.quality != self.render.quality {
            self.sync_quality_from_render();
        }
    }

    pub fn world_size(&self) -> Vec3 {
        self.volume.as_ref().map(|v| v.world_size()).unwrap_or(Vec3::ONE)
    }

    /// Micrometres per screen pixel (point) at the camera target for a viewport of `viewport`.
    pub fn um_per_pixel(&self, viewport: Vec2) -> Option<f64> {
        let v = self.volume.as_ref()?;
        let upp = v.um_per_world_unit() * rvox_camera::world_units_per_pixel(&self.camera, viewport) as f64;
        (upp.is_finite() && upp > 0.0).then_some(upp)
    }

    // -------------------------------------------------------------- camera

    pub fn fit_camera(&mut self) {
        let ws = self.world_size();
        rvox_camera::fit(&mut self.camera, ws, self.viewport_aspect);
    }

    pub fn request_view(&mut self, r: ViewRequest) {
        use rvox_camera::StandardView as S;
        let v = match r {
            ViewRequest::Front => S::Front,
            ViewRequest::Back => S::Back,
            ViewRequest::Left => S::Left,
            ViewRequest::Right => S::Right,
            ViewRequest::Top => S::Top,
            ViewRequest::Bottom => S::Bottom,
            ViewRequest::Isometric => S::Isometric,
            ViewRequest::Slice => S::Slice,
            ViewRequest::Fit => {
                self.fit_camera();
                return;
            }
        };
        rvox_camera::set_view(&mut self.camera, v);
    }

    pub fn set_projection(&mut self, p: rvox_core::Projection) {
        self.camera.projection = p;
    }

    pub fn orbit(&mut self, delta: Vec2, viewport: Vec2, now: Instant) {
        rvox_camera::orbit(&mut self.camera, delta, viewport);
        self.touch_interaction(now);
    }
    pub fn pan(&mut self, delta: Vec2, viewport: Vec2, now: Instant) {
        rvox_camera::pan(&mut self.camera, delta, viewport);
        self.touch_interaction(now);
    }
    pub fn zoom_at(&mut self, factor: f32, cursor: Vec2, viewport: Vec2, now: Instant) {
        rvox_camera::zoom_at(&mut self.camera, factor, cursor, viewport);
        self.touch_interaction(now);
    }

    /// Put the light where the viewer sees `view_dir` (L + drag in the 3-D view). A light that is
    /// fixed to the specimen is stored in specimen (world) coordinates.
    pub fn place_light(&mut self, view_dir: Vec3, now: Instant) {
        let l = &mut self.render.lighting;
        let dir = rvox_ui_panels::light::dir_from_view(view_dir, l.space, self.camera.rotation);
        if dir != l.light_dir {
            l.light_dir = dir;
            self.touch_interaction(now);
        }
    }

    /// Cutting plane facing the viewer: removes everything nearer than the target.
    pub fn plane_from_view(&mut self) {
        self.render.clip_plane.normal = -self.camera.forward();
        self.render.clip_plane.offset = self.render.clip_plane.normal.dot(self.camera.target);
        self.render.clip_plane.enabled = true;
    }

    // ------------------------------------------------------------- carving

    /// Grab the clip-box face under `px` (Shift + left press in the viewport).
    pub fn begin_clip_drag(&self, px: Vec2, viewport: Vec2) -> Option<crate::clipdrag::ClipDrag> {
        let v = self.volume.as_ref()?;
        crate::clipdrag::ClipDrag::begin(&self.camera, &self.render.clip_box, v.world_size(), px, viewport)
    }

    /// The clip-box face under `px`, for hover highlighting.
    pub fn clip_face_at(&self, px: Vec2, viewport: Vec2) -> Option<crate::clipdrag::Face> {
        let v = self.volume.as_ref()?;
        crate::clipdrag::pick_face(&self.camera, &self.render.clip_box, v.world_size(), px, viewport).map(|(f, _)| f)
    }

    /// Move the grabbed face to follow the cursor at `px`.
    pub fn update_clip_drag(&mut self, drag: &crate::clipdrag::ClipDrag, px: Vec2, now: Instant) {
        if drag.apply(&mut self.render.clip_box, px) {
            self.touch_interaction(now);
        }
    }

    /// Undo all carving: show the whole volume again.
    pub fn reset_clip_box(&mut self) {
        self.render.clip_box = rvox_core::ClipBox::default();
    }

    // --------------------------------------------------------- interaction

    pub fn touch_interaction(&mut self, now: Instant) {
        self.interacting = true;
        self.last_input = Some(now);
    }

    pub fn is_interacting(&self) -> bool {
        self.interacting
    }

    /// End the interaction when input has been idle long enough. Returns true
    /// when the state just changed (a refined render is now due).
    pub fn tick_interaction(&mut self, now: Instant) -> bool {
        if self.interacting && self.last_input.is_none_or(|t| now.saturating_duration_since(t) >= INTERACT_IDLE) {
            self.interacting = false;
            return true;
        }
        false
    }

    fn draft_mode(&self) -> bool {
        self.interacting || self.timeline.playing
    }

    /// Quality to render with right now.
    pub fn effective_quality(&self) -> f32 {
        if self.draft_mode() {
            self.settings.interactive_quality.min(self.render.quality).max(0.05)
        } else {
            self.render.quality
        }
    }

    /// What to draw for a viewport of `full` pixels, or `None` when the image
    /// on screen is already up to date.
    pub fn render_request(&mut self, full: (u32, u32)) -> Option<RenderRequest> {
        if full.0 == 0 || full.1 == 0 {
            return None;
        }
        let interactive = self.draft_mode();
        let mut size = full;
        if interactive && full.0 as u64 * full.1 as u64 > REDUCE_ABOVE_PIXELS {
            size = (((full.0 as f32 * REDUCED_SCALE) as u32).max(1), ((full.1 as f32 * REDUCED_SCALE) as u32).max(1));
        }
        let mut settings = self.render;
        settings.quality = self.effective_quality();
        let key = RenderKey { camera: self.camera, settings, size, lut_gen: self.lut_gen, volume_gen: self.volume_gen };
        if self.last_key.as_ref() == Some(&key) {
            return None;
        }
        self.last_key = Some(key);
        Some(RenderRequest { camera: self.camera, settings, size, interactive })
    }

    /// Force the next `render_request` to produce a render (texture recreated, device recovered).
    pub fn invalidate_render(&mut self) {
        self.last_key = None;
    }

    // ----------------------------------------------------------- animation

    pub fn state_for_keyframe(&self) -> AnimState {
        AnimState {
            camera: self.camera,
            clip_box: self.render.clip_box,
            clip_plane: self.render.clip_plane,
            lighting: Some(self.render.lighting),
        }
    }

    pub fn apply_anim_state(&mut self, s: &AnimState) {
        self.camera = s.camera;
        self.render.clip_box = s.clip_box;
        self.render.clip_plane = s.clip_plane;
        // A keyframe without a light (older project, turntable) leaves the light as it is.
        if let Some(light) = s.lighting {
            self.render.lighting = light;
        }
    }

    /// Apply the animation at the playhead if it moved. Returns true when applied.
    pub fn sync_animation(&mut self) -> bool {
        if self.anim.keyframes.is_empty() {
            self.applied_time = self.timeline.time;
            return false;
        }
        if self.timeline.playing || (self.timeline.time - self.applied_time).abs() > 1e-6 {
            self.applied_time = self.timeline.time;
            if let Some(s) = rvox_anim::sample(&self.anim, self.timeline.time) {
                self.apply_anim_state(&s);
                return true;
            }
        }
        false
    }

    pub fn add_keyframe(&mut self) {
        let dur = self.anim.duration();
        let near = self.anim.keyframes.iter().any(|k| (k.time - self.timeline.time).abs() < 0.05);
        let time = if self.anim.keyframes.is_empty() {
            0.0
        } else if near {
            dur + 1.0
        } else {
            self.timeline.time
        };
        let s = self.state_for_keyframe();
        let kf = Keyframe {
            time,
            camera: s.camera,
            clip_box: s.clip_box,
            clip_plane: s.clip_plane,
            easing: Easing::default(),
            lighting: s.lighting,
        };
        rvox_anim::insert_keyframe(&mut self.anim, kf);
        self.timeline.time = time;
        self.applied_time = time;
    }

    pub fn update_keyframe(&mut self, i: usize) {
        if let Some(k) = self.anim.keyframes.get_mut(i) {
            k.camera = self.camera;
            k.clip_box = self.render.clip_box;
            k.clip_plane = self.render.clip_plane;
            k.lighting = Some(self.render.lighting);
        }
    }

    pub fn remove_keyframe(&mut self, i: usize) {
        if rvox_anim::remove_keyframe(&mut self.anim, i) {
            self.timeline.selected = None;
            self.timeline.time = self.timeline.time.min(self.anim.duration());
        }
    }

    pub fn goto_keyframe(&mut self, i: usize) {
        if let Some(k) = self.anim.keyframes.get(i) {
            let s = AnimState::from(k);
            self.timeline.time = k.time;
            self.applied_time = k.time;
            self.apply_anim_state(&s);
        }
    }

    pub fn clear_animation(&mut self) {
        let fps = self.anim.fps;
        self.anim = Animation { fps, ..Animation::default() };
        self.timeline = TimelineState::default();
        self.applied_time = 0.0;
    }

    /// Replace the animation by a 360-degree turntable around the scan axis.
    pub fn make_turntable(&mut self, seconds: f32) {
        let mut a = rvox_anim::turntable(&self.camera, Vec3::Z, 1.0, seconds.clamp(0.5, 600.0));
        for k in &mut a.keyframes {
            k.clip_box = self.render.clip_box;
            k.clip_plane = self.render.clip_plane;
            k.lighting = Some(self.render.lighting);
        }
        a.fps = self.anim.fps;
        self.anim = a;
        self.timeline = TimelineState::default();
        self.applied_time = 0.0;
    }
}

/// Default orientation: isometric, so the scan axis (+Z) is vertical.
pub fn default_camera() -> CameraState {
    let mut c = CameraState::default();
    rvox_camera::set_view(&mut c, rvox_camera::StandardView::Isometric);
    c
}

/// What to say when a scan is opened whole although Load options ask for less; `None` when
/// they would load it whole and at full resolution anyway.
fn whole_note(set: &LoadOptions, dims: Dims, bytes_per_voxel: usize) -> Option<String> {
    let step = set.resolve_step(dims, bytes_per_voxel);
    match set.decimation {
        Decimation::Fixed(s) if s > 1 => Some(format!(
            "The substack is loaded at full resolution. The load step was set back for this load only: Load options stay at 1/{s}."
        )),
        _ if step > 1 || set.roi.is_some() => {
            Some("The substack is loaded whole and at full resolution, without the limits of Load options.".to_string())
        }
        _ => None,
    }
}

/// One-line summary of a finished load for the status bar and logs.
pub fn describe_stats(s: &LoadStats) -> String {
    let mut out = String::new();
    if let Some(p) = s.time_to_preview {
        out += &format!("preview {} ms, ", p.as_millis());
    }
    out += &format!("total {:.2} s", s.elapsed.as_secs_f64());
    if s.from_cache {
        out += ", from cache";
    } else {
        out += &format!(", {:.0} MB/s, {} files, {} threads", s.mb_per_s, s.files_read, s.threads);
    }
    if s.step > 1 {
        out += &format!(", decimated 1/{}", s.step);
    }
    out
}

/// Decimation label for the UI.
pub fn decimation_label(d: Decimation) -> String {
    match d {
        Decimation::Auto => "auto".into(),
        Decimation::Fixed(s) => format!("1/{s}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_a_recovered_view_keeps_its_actual_sampling_without_changing_defaults() {
        let mut state = AppState::new(Settings::default(), None);
        let requested = state.settings.load_options.clone();
        let loaded = LoadOptions { decimation: Decimation::Fixed(3), quality: rvox_core::LoadQuality::Best, ..requested.clone() };
        let path = PathBuf::from("recovered.raw");
        state.dataset_path = Some(path.clone());
        state.loaded_dataset = Some((path, loaded.clone()));
        state.loaded_from_recovery = true;
        assert_eq!(state.to_project().dataset.unwrap().load, loaded);
        assert_eq!(state.settings.load_options, requested);
        state.loaded_from_recovery = false;
        assert_eq!(state.to_project().dataset.unwrap().load, requested);
    }
    use rvox_core::{Dims, VoxelType};
    use rvox_loader::Loaded;

    fn state() -> AppState {
        AppState::new(Settings::default(), None)
    }

    fn phantom() -> (Volume, Histogram) {
        let v = rvox_core::phantom::cube(24);
        let h = rvox_proc::histogram(&v);
        (v, h)
    }

    fn info() -> LoadInfo {
        LoadInfo {
            name: "x".into(),
            stack: None,
            source_dims: Dims::new(24, 24, 24),
            target_dims: Dims::new(24, 24, 24),
            step: 1,
            voxel: VoxelType::U8,
            from_cache: false,
        }
    }

    fn fake_load(st: &mut AppState) {
        let h = rvox_loader::start_load(LoadSource::Path("nonexistent-dir-for-test".into()), LoadOptions::default(), None);
        st.load = Some(ActiveLoad { handle: h, path: "d".into(), started: Instant::now(), keep_view: false, options: LoadOptions::default(), recovery: false, previous: None, project: None, got_volume: false, got_preview: false, note: None });
    }

    fn previously_loaded() -> AppState {
        let mut st = state();
        st.settings.load_options.use_cache = false;
        let (volume, histogram) = phantom();
        let roi = rvox_core::Roi { x0: 9, y0: 6, z0: 4, x1: 57, y1: 54, z1: 52 };
        let path = PathBuf::from("original.raw");
        let meta = rvox_core::VolumeMeta { source: Some(path.clone()), roi: Some(roi), decimation: 2, ..volume.meta.clone() };
        st.install_volume(volume.with_meta(meta), histogram, false);
        let options = LoadOptions { decimation: Decimation::Fixed(2), roi: Some(roi), ..st.settings.load_options.clone() };
        st.dataset_path = Some(path.clone());
        st.loaded_dataset = Some((path, options));
        st.loaded_from_recovery = true;
        st.load_info = Some(LoadInfo { name: "original".into(), step: 2, ..info() });
        st.load_stats = Some(LoadStats { files_read: 9, ..Default::default() });
        st.time_to_preview = Some(Duration::from_millis(42));
        st
    }

    #[test]
    fn failed_and_cancelled_requests_restore_the_installed_volume_and_live_crops() {
        for failure in [Some(LoadEvent::Failed("missing".into())), Some(LoadEvent::Cancelled), None] {
            let mut st = previously_loaded();
            let generation = st.volume_gen();
            let mut crop = crate::croplist::new_region("ROI crop".into(), rvox_core::CropShape::Box, st.volume.as_ref().unwrap(), &st.render.clip_box);
            st.crops.add(crop.clone());
            st.start_load("first.raw".into(), false);
            st.handle_event(LoadEvent::Started(info()));
            crop.name = "edited while loading".into();
            st.crops.change("name", crop.clone());
            let scan_regions = st.crops.from_scan_corner();
            st.start_load("second.raw".into(), false);
            st.handle_event(LoadEvent::Started(info()));
            assert_eq!(st.to_project().dataset.unwrap().path, Path::new("original.raw"));
            if let Some(event) = failure {
                st.handle_event(event);
            } else {
                st.cancel_load();
            }
            assert_eq!(st.volume_gen(), generation);
            assert_eq!(st.dataset_path.as_deref(), Some(Path::new("original.raw")));
            assert_eq!(st.load_info.as_ref().unwrap().name, "original");
            assert_eq!(st.load_stats.as_ref().unwrap().files_read, 9);
            assert_eq!(st.time_to_preview, Some(Duration::from_millis(42)));
            assert!(st.loaded_from_recovery);
            assert_eq!(st.to_project().dataset.unwrap().load.decimation, Decimation::Fixed(2));
            assert_eq!(st.crops.selected(), Some(&crop));
            assert_eq!(st.crops.from_scan_corner(), scan_regions);
            assert!(st.crops.can_undo());
        }
    }

    #[test]
    fn a_new_preview_supersedes_previous_provenance_even_when_loading_later_fails() {
        let mut st = previously_loaded();
        let generation = st.volume_gen();
        let (volume, histogram) = phantom();
        st.start_load("preview.raw".into(), false);
        st.handle_event(LoadEvent::Started(info()));
        st.handle_event(LoadEvent::Preview { volume, histogram, elapsed: Duration::from_millis(1) });
        st.start_load("after-preview.raw".into(), false);
        st.handle_event(LoadEvent::Started(LoadInfo { name: "after-preview".into(), ..info() }));
        st.handle_event(LoadEvent::Failed("missing".into()));
        assert!(st.preview_only);
        assert_ne!(st.volume_gen(), generation);
        assert_eq!(st.dataset_path.as_deref(), Some(Path::new("preview.raw")));
        assert_eq!(st.load_info.as_ref().unwrap().name, "x");
        assert!(st.loaded_dataset.is_none() && !st.loaded_from_recovery);
    }

    #[test]
    fn a_viewing_project_applies_its_view_and_binding_on_its_first_volume() {
        let mut st = previously_loaded();
        st.project_path = Some("original.rvox.json".into());
        st.applied_time = 3.0;
        st.timeline.time = 3.0;
        let original = st.to_project();
        let options = LoadOptions { decimation: Decimation::Fixed(7), ..st.settings.load_options.clone() };
        let crop = crate::croplist::new_region("new project crop".into(), rvox_core::CropShape::Box, st.volume.as_ref().unwrap(), &st.render.clip_box);
        let mut view = state();
        assert!(view.apply_preset("Bone"));
        view.add_keyframe();
        view.camera.distance = 17.0;
        view.render.opacity_scale = 0.7;
        let project = Project {
            dataset: Some(rvox_core::DatasetRef { path: "new.raw".into(), load: options.clone() }),
            regions: vec![crop.clone()],
            ..view.to_project()
        };
        st.apply_project_at(project.clone(), Some("new.rvox.json".into()));
        assert_eq!(st.load.as_ref().unwrap().options.decimation, Decimation::Fixed(7));
        assert_eq!(st.to_project(), original);
        st.handle_event(LoadEvent::Failed("missing".into()));
        assert_eq!(st.to_project(), original);
        assert_eq!(st.timeline.time, 3.0);
        assert_eq!(st.project_path.as_deref(), Some(Path::new("original.rvox.json")));
        assert_ne!(st.settings.load_options, options);
        st.apply_project_at(project.clone(), Some("new.rvox.json".into()));
        let (volume, histogram) = phantom();
        st.handle_event(LoadEvent::Preview { volume: volume.clone(), histogram: histogram.clone(), elapsed: Duration::ZERO });
        assert_eq!(st.project_path.as_deref(), Some(Path::new("new.rvox.json")));
        assert_eq!(st.crops.selected(), Some(&crop));
        assert_eq!(st.settings.load_options, options);
        assert_eq!(st.to_project(), project);
        assert!(!st.sync_animation(), "opening a project does not apply a keyframe from its reset playhead");
        st.camera.distance = 18.0;
        st.handle_event(LoadEvent::Finished(Box::new(Loaded { volume, histogram, stats: LoadStats::default(), info: info() })));
        assert_eq!(st.camera.distance, 18.0, "the full pass keeps changes made after the preview");
    }

    #[test]
    fn a_source_less_project_supersedes_an_earlier_project_load() {
        let mut st = previously_loaded();
        let old_generation = st.volume_gen();
        let original_options = st.settings.load_options.clone();
        let pending = Project {
            dataset: Some(rvox_core::DatasetRef { path: "pending.raw".into(), load: LoadOptions { decimation: Decimation::Fixed(7), ..original_options.clone() } }),
            ..Default::default()
        };
        st.apply_project_at(pending, Some("pending.rvox.json".into()));
        let mut view = state();
        view.camera.distance = 32.0;
        let crop = crate::croplist::new_region("replacement crop".into(), rvox_core::CropShape::Box, st.volume.as_ref().unwrap(), &st.render.clip_box);
        let project = Project { regions: vec![crop], ..view.to_project() };
        st.apply_project_at(project.clone(), Some("replacement.rvox.json".into()));
        assert!(!st.is_loading() && !st.poll_load());
        assert_eq!(st.volume_gen(), old_generation);
        assert_eq!(st.dataset_path.as_deref(), Some(Path::new("original.raw")));
        assert_eq!(st.project_path.as_deref(), Some(Path::new("replacement.rvox.json")));
        assert_eq!(st.camera, project.camera);
        assert_eq!(st.settings.load_options, original_options);
        assert_eq!(st.crops.from_scan_corner(), project.regions);
    }

    #[test]
    fn preview_then_finished_state_transitions() {
        let mut st = state();
        fake_load(&mut st);
        st.dataset_path = Some("d".into());
        let (v, h) = phantom();
        let d0 = st.camera.distance;
        st.handle_event(LoadEvent::Started(info()));
        assert!(st.load_info.is_some());
        st.handle_event(LoadEvent::Preview { volume: v.clone(), histogram: h.clone(), elapsed: Duration::from_millis(40) });
        assert!(st.preview_only && st.volume.is_some());
        assert!(st.take_upload().is_some());
        assert!(st.take_upload().is_none(), "upload is consumed once");
        assert_ne!(st.camera.distance, d0, "camera fitted on first volume");
        let fitted = st.camera;
        let stats = LoadStats { elapsed: Duration::from_secs(1), ..Default::default() };
        st.handle_event(LoadEvent::Finished(Box::new(Loaded { volume: v, histogram: h, stats, info: info() })));
        assert!(!st.preview_only && st.load.is_none());
        assert_eq!(st.camera, fitted, "full volume keeps the camera");
        assert!(st.take_upload().is_some());
        assert_eq!(st.settings.recent_files.len(), 1, "added to recent files");
        assert!(st.load_stats.is_some());
        assert_eq!(st.time_to_preview, Some(Duration::from_millis(40)));
    }

    #[test]
    fn crop_regions_go_into_the_project_file() {
        let mut st = state();
        st.load_phantom(24);
        let r = crate::croplist::new_region("part".into(), rvox_core::CropShape::Cylinder, st.volume.as_ref().unwrap(), &st.render.clip_box);
        st.crops.add(r.clone());
        let p = st.to_project();
        assert_eq!(p.regions, vec![r.clone()]);
        let mut other = state();
        other.apply_project(p);
        assert_eq!(other.crops.selected(), Some(&r));
        // Another dataset has no regions of this one.
        other.start_load("nonexistent-dir-for-test".into(), false);
        assert!(other.crops.regions().is_empty());
    }

    #[test]
    fn failure_is_reported_and_keeps_preview() {
        let mut st = state();
        fake_load(&mut st);
        st.handle_event(LoadEvent::Failed("boom".into()));
        assert!(st.error_dialog.as_deref().unwrap().contains("boom"));
        assert!(st.load.is_none());
        assert_eq!(st.status.as_ref().unwrap().severity, Severity::Error);
        let mut st = state();
        fake_load(&mut st);
        let (v, h) = phantom();
        st.handle_event(LoadEvent::Preview { volume: v, histogram: h, elapsed: Duration::ZERO });
        st.handle_event(LoadEvent::Failed("disk gone".into()));
        assert!(st.error_dialog.as_deref().unwrap().contains("preview is still shown"));
        assert!(st.volume.is_some());
    }

    #[test]
    fn auto_window_unless_touched() {
        let mut st = state();
        let (v, h) = phantom();
        st.install_volume(v.clone(), h.clone(), false);
        assert_ne!(st.render.window, [0.0, 1.0]);
        let mut st = state();
        st.render.window = [0.1, 0.2];
        st.note_render_edit(&RenderSettings::default());
        st.install_volume(v, h, false);
        assert_eq!(st.render.window, [0.1, 0.2]);
    }

    #[test]
    fn render_only_when_something_changed() {
        let mut st = state();
        let now = Instant::now();
        assert!(st.render_request((800, 600)).is_some());
        assert!(st.render_request((800, 600)).is_none(), "nothing changed");
        assert!(st.render_request((801, 600)).is_some(), "resize");
        st.orbit(Vec2::new(10.0, 0.0), Vec2::new(800.0, 600.0), now);
        let r = st.render_request((800, 600)).expect("camera moved");
        assert!(r.interactive);
        st.rebake();
        assert!(st.render_request((800, 600)).is_some(), "LUT changed");
        let (v, h) = phantom();
        st.install_volume(v, h, false);
        assert!(st.render_request((800, 600)).is_some(), "volume changed");
        st.render.opacity_scale = 0.5;
        assert!(st.render_request((800, 600)).is_some(), "settings changed");
        assert!(st.render_request((0, 600)).is_none(), "empty viewport");
    }

    #[test]
    fn placing_the_light_stores_it_in_the_space_of_the_light() {
        let mut st = AppState::new(Settings::default(), None);
        st.camera.rotation = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let t0 = Instant::now();
        st.place_light(Vec3::Z, t0);
        assert_eq!(st.render.lighting.light_dir, Vec3::Z);
        assert!(st.is_interacting(), "draft quality while the light moves");
        assert!(st.tick_interaction(t0 + Duration::from_secs(1)));
        st.place_light(Vec3::Z, t0);
        assert!(!st.is_interacting(), "no change, no draft picture");
        // Fixed to the specimen: "at the viewer" is world +X for this camera.
        st.render.lighting.space = rvox_core::LightSpace::Specimen;
        st.place_light(Vec3::Z, t0);
        assert!((st.render.lighting.light_dir - Vec3::X).length() < 1e-6, "{:?}", st.render.lighting.light_dir);
    }

    #[test]
    fn quality_switches_while_interacting() {
        let mut st = state();
        st.settings.interactive_quality = 0.4;
        st.render.quality = 2.0;
        let t0 = Instant::now();
        assert_eq!(st.effective_quality(), 2.0);
        st.zoom_at(1.1, Vec2::new(10.0, 10.0), Vec2::new(100.0, 100.0), t0);
        assert!(st.is_interacting());
        assert_eq!(st.effective_quality(), 0.4);
        let r = st.render_request((1920, 1080)).unwrap();
        assert_eq!(r.settings.quality, 0.4);
        assert!(r.size.0 < 1920, "reduced resolution while interacting");
        assert!(!st.tick_interaction(t0 + Duration::from_millis(50)), "still interacting");
        assert!(st.tick_interaction(t0 + Duration::from_millis(400)), "idle ends interaction");
        let r = st.render_request((1920, 1080)).expect("refine render due");
        assert_eq!(r.settings.quality, 2.0);
        assert_eq!(r.size, (1920, 1080));
        assert!(!r.interactive);
    }

    #[test]
    fn quality_slider_updates_settings() {
        let mut st = state();
        let old = st.render;
        st.render.quality = 3.0;
        st.note_render_edit(&old);
        assert_eq!(st.settings.final_quality, 3.0);
        assert!(st.settings_dirty);
    }

    #[test]
    fn settings_round_trip_through_temp_dir() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = AppState::new(Settings::default(), Some(dir.path().to_path_buf()));
        st.settings.add_recent("D:/scans/a");
        st.settings.final_quality = 1.5;
        st.save_settings();
        assert!(!st.settings_dirty);
        let loaded = Settings::load_from(dir.path());
        assert_eq!(loaded.recent_files, st.settings.recent_files);
        assert_eq!(loaded.final_quality, 1.5);
        let st2 = AppState::new(loaded, Some(dir.path().to_path_buf()));
        assert_eq!(st2.render.quality, 1.5, "final quality seeds the render quality");
    }

    #[test]
    fn project_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = AppState::new(Settings { cache_dir: Some(dir.path().join("c")), ..Settings::default() }, None);
        st.dataset_path = Some(dir.path().to_path_buf());
        st.apply_preset("Bone");
        st.render.opacity_scale = 0.7;
        let file = dir.path().join("p.rvox.json");
        st.save_project(&file).unwrap();
        assert!(file.exists());
        let mut st2 = AppState::new(Settings { cache_dir: Some(dir.path().join("c")), ..Settings::default() }, None);
        let previous = st2.to_project();
        st2.open_project(&file);
        assert!(st2.load.is_some(), "project starts loading its dataset");
        assert_eq!(st2.to_project().tf, previous.tf);
        let (volume, histogram) = phantom();
        st2.handle_event(LoadEvent::Finished(Box::new(Loaded { volume, histogram, stats: LoadStats::default(), info: info() })));
        assert_eq!(st2.tf.name, "Bone");
        assert_eq!(st2.render.opacity_scale, 0.7);
        assert_eq!(st2.project_path.as_ref(), Some(&file));
        assert!(st2.window_touched);
        let mut st3 = state();
        st3.open_project(&dir.path().join("missing.json"));
        assert!(st3.error_dialog.is_some());
    }

    #[test]
    fn presets_and_tf_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = state();
        let g0 = st.lut_gen;
        assert!(st.apply_preset("bone"));
        assert!(st.lut_gen > g0);
        assert!(st.take_lut().is_some() && st.take_lut().is_none());
        assert!(!st.apply_preset("nope"));
        let f = dir.path().join("t.json");
        st.save_tf_file(&f);
        st.reset_tf();
        st.load_tf_file(&f);
        assert_eq!(st.tf.name, "Bone");
        st.import_ctvox_tf(&dir.path().join("none.tf"));
        assert!(st.error_dialog.is_some());
    }

    #[test]
    fn keyframes_and_turntable() {
        let mut st = state();
        st.add_keyframe();
        st.orbit(Vec2::new(40.0, 0.0), Vec2::new(800.0, 600.0), Instant::now());
        st.add_keyframe();
        assert_eq!(st.anim.keyframes.len(), 2);
        let end = st.camera;
        st.goto_keyframe(0);
        assert_ne!(st.camera, end);
        st.timeline.time = st.anim.duration();
        assert!(st.sync_animation());
        assert!((st.camera.rotation.dot(end.rotation)).abs() > 0.999);
        st.remove_keyframe(1);
        assert_eq!(st.anim.keyframes.len(), 1);
        st.make_turntable(4.0);
        assert!(st.anim.looped && st.anim.duration() == 4.0);
        st.clear_animation();
        assert!(st.anim.keyframes.is_empty());
    }

    #[test]
    fn views_and_plane() {
        let mut st = state();
        st.request_view(ViewRequest::Top);
        assert_eq!(st.camera.rotation, rvox_camera::rotation(rvox_camera::StandardView::Top));
        st.plane_from_view();
        assert!(st.render.clip_plane.enabled);
        assert!((st.render.clip_plane.normal.length() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_substack_opens_at_full_resolution() {
        let dims = Dims::new(100, 100, 50);
        let set = |decimation| LoadOptions { decimation, ..Default::default() };
        let note = whole_note(&set(Decimation::Fixed(4)), dims, 1).unwrap();
        assert!(note.contains("1/4") && note.contains("full resolution"), "{note}");
        assert_eq!(whole_note(&set(Decimation::Fixed(1)), dims, 1), None);
        assert_eq!(whole_note(&set(Decimation::Auto), dims, 1), None);
        let tight = LoadOptions { max_bytes: 1000, ..set(Decimation::Auto) };
        assert!(whole_note(&tight, dims, 1).is_some());
    }

    #[test]
    fn open_path_never_panics_and_reports_errors() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings { cache_dir: Some(dir.path().join("c")), ..Settings::default() };
        let mut st = AppState::new(settings, Some(dir.path().to_path_buf()));
        st.open_path(&dir.path().join("does-not-exist"));
        assert!(st.is_loading());
        let t = Instant::now();
        while st.is_loading() && t.elapsed() < Duration::from_secs(10) {
            st.poll_load();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!st.is_loading());
        assert!(st.error_dialog.is_some(), "a missing folder is reported");
        st.start_load(dir.path().to_path_buf(), false);
        st.start_load(dir.path().to_path_buf(), false);
        st.cancel_load();
        assert!(!st.is_loading());
    }

    #[test]
    fn tests_do_not_write_the_settings_of_the_user() {
        let file = Settings::default_dir().map(|d| d.join(rvox_session::SETTINGS_FILE));
        let time = |f: &Option<PathBuf>| f.as_ref().and_then(|f| std::fs::metadata(f).ok()?.modified().ok());
        let before = time(&file);
        let mut st = state();
        st.settings.add_recent("d");
        st.save_settings();
        assert_eq!(time(&file), before);
        assert!(!st.settings_dirty && st.status.is_none());
    }

    #[test]
    fn a_load_that_main_memory_cannot_hold_is_stopped() {
        let info = |step: u32| LoadInfo {
            name: "large".into(),
            stack: Some(Arc::new(rvox_core::SliceStack {
                dir: ".".into(),
                name: "large".into(),
                files: Vec::new(),
                info: rvox_core::dataset::SliceInfo { width: 3712, height: 3712, voxel: rvox_core::VoxelType::U8, format: rvox_core::dataset::SliceFormat::Png },
                scan: Default::default(),
            })),
            source_dims: Dims::new(3712, 3712, 2511),
            target_dims: Dims::new(3712, 3712, 2511).decimated(step),
            step,
            voxel: rvox_core::VoxelType::U8,
            from_cache: false,
        };
        let mut st = previously_loaded();
        let small = rvox_system::System { threads: 8, memory: Some(16 << 30), ..Default::default() };
        st.limits = Limits::new(&small, LoadOptions::default());
        st.start_load("nonexistent-dir-for-test".into(), false);
        st.handle_event(LoadEvent::Started(info(3)));
        assert!(st.is_loading() && st.error_dialog.is_none(), "1/3 fits");
        st.handle_event(LoadEvent::Started(info(1)));
        assert!(!st.is_loading());
        assert_eq!(st.dataset_path.as_deref(), Some(Path::new("original.raw")));
        assert_eq!(st.load_info.as_ref().unwrap().name, "original");
        let text = st.error_dialog.take().unwrap();
        assert!(text.contains("needs 32.2 GB of memory") && text.contains("Choose Auto (1/3)"), "{text}");
        // An unknown computer sets no limit.
        let mut st = state();
        st.start_load("nonexistent-dir-for-test".into(), false);
        st.handle_event(LoadEvent::Started(info(1)));
        assert!(st.is_loading());
    }

    #[test]
    fn load_options_limited_by_gpu() {
        let mut st = state();
        st.gpu_max_dim = 1024;
        assert_eq!(st.effective_load_options().max_dim, 1024);
        st.gpu_max_dim = 16384;
        assert_eq!(st.effective_load_options().max_dim, st.settings.load_options.max_dim);
    }

    #[test]
    fn keyframes_store_and_restore_the_light() {
        let mut s = state();
        s.render.lighting.intensity = 0.5;
        s.render.lighting.light_dir = rvox_core::glam::Vec3::X;
        s.add_keyframe();
        s.render.lighting.intensity = 2.0;
        s.render.lighting.light_dir = rvox_core::glam::Vec3::Y;
        s.add_keyframe();
        assert_eq!(s.anim.keyframes.len(), 2);
        assert_eq!(s.anim.keyframes[0].lighting.map(|l| l.intensity), Some(0.5));
        assert_eq!(s.anim.keyframes[1].lighting.map(|l| l.intensity), Some(2.0));
        // Going to the first keyframe puts its light back.
        s.goto_keyframe(0);
        assert_eq!(s.render.lighting.intensity, 0.5);
        // Updating a keyframe takes the light of the moment.
        s.render.lighting.intensity = 1.5;
        s.update_keyframe(0);
        assert_eq!(s.anim.keyframes[0].lighting.map(|l| l.intensity), Some(1.5));
        // A keyframe without a light (older project file) does not touch the light.
        s.anim.keyframes[1].lighting = None;
        s.render.lighting.intensity = 0.25;
        s.goto_keyframe(1);
        assert_eq!(s.render.lighting.intensity, 0.25);
    }
}
