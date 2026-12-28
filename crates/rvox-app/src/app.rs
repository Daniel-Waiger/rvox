//! The eframe application: draws panels and the 3-D viewport and forwards
//! every action to the GUI-free [`AppState`].

use crate::cli::Cli;
use crate::export::{MovieFormat, MovieJob, render_still};
use crate::sections;
use crate::slicetab::{Layout, ORTHO_PANES, PanelEffect, SliceTab, TextureKey, axis_slot, ortho_layout, pane_crosshair, plane_color, plane_label, readout_lines};
use crate::gpu::{GpuErrors, collect_diagnostics, install_error_hooks, wgpu_configuration};
use crate::state::{AppState, Severity, describe_stats};
use anyhow::anyhow;
use egui::{Color32, Key, KeyboardShortcut, Modifiers, PointerButton, Sense};
use glam::Vec2;
use rvox_core::{CancelToken, Progress, RenderMode, Volume};
use rvox_export::ImageFormat;
use rvox_proc::Axis;
use rvox_render::VolumeRenderer;
use rvox_session::{Settings, WindowState};
use rvox_ui_help::{info_button, tip};
use rvox_ui_panels as panels;
use rvox_ui_panels::{ClipRequest, TimelineAction, ViewRequest};
use rvox_ui_slice::{ListView, MeasurePanelExtras, SLICE_TEXTURE_OPTIONS, SliceViewExtras, SliceViewInput, label_color32, measure_panel_with};
use rvox_ui_tf::{HistogramView, TfAction, TfEditor};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(crate) mod tour;
mod analysis;
mod crop;
mod update_ui;

const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Time budget per UI frame for movie export steps.
const MOVIE_BUDGET: Duration = Duration::from_millis(30);

fn v2(v: egui::Vec2) -> Vec2 {
    Vec2::new(v.x, v.y)
}

/// Text of the light marker: it says why moving the light does not change the picture.
fn light_note(enabled: bool, mode: RenderMode) -> &'static str {
    if !enabled {
        "Light (Lighting is off: no effect)"
    } else if !matches!(mode, RenderMode::Composite | RenderMode::Isosurface) {
        "Light (no effect in this mode)"
    } else {
        "Light"
    }
}

// ------------------------------------------------------------------ GPU side

struct Target {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    id: egui::TextureId,
    size: (u32, u32),
}

/// Everything that lives on the GPU: the renderer and the offscreen image shown in the viewport.
struct Gpu {
    rs: egui_wgpu::RenderState,
    renderer: VolumeRenderer,
    target: Option<Target>,
    /// Part of the target holding the latest image, in uv coordinates.
    shown_uv: [f32; 2],
    /// Volume being sent to the GPU a few slabs per frame (keeps the UI responsive).
    upload: Option<(rvox_render::VolumeUpload, Instant)>,
}

impl Gpu {
    fn ensure_target(&mut self, want: (u32, u32)) -> Result<(), String> {
        let limit = self.rs.device.limits().max_texture_dimension_2d.max(256);
        let round = |v: u32| v.div_ceil(64).max(1) * 64;
        let tw = round(want.0).min(limit);
        let th = round(want.1).min(limit);
        if want.0 > limit || want.1 > limit {
            return Err(format!("viewport {}x{} is larger than the GPU texture limit {limit}", want.0, want.1));
        }
        if self.target.as_ref().is_some_and(|t| t.size == (tw, th)) {
            return Ok(());
        }
        if let Some(old) = self.target.take() {
            self.rs.renderer.write().free_texture(&old.id);
            old.texture.destroy();
        }
        let texture = self.rs.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rvox viewport"),
            size: wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let id = self.rs.renderer.write().register_native_texture(&self.rs.device, &view, wgpu::FilterMode::Linear);
        self.target = Some(Target { texture, view, id, size: (tw, th) });
        Ok(())
    }
}

// ------------------------------------------------------------- dialogs/tasks

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VolFormat {
    Nrrd,
    Mhd,
    Raw,
    TiffStack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DialogKind {
    OpenFolder,
    OpenFile,
    OpenProject,
    SaveProject,
    TfLoad,
    TfSave,
    TfImport,
    ExportImage,
    ExportMovie,
    ExportFrames,
    ExportVolume(VolFormat),
    ExportMeasurements,
    ExportGroups,
}

struct PendingDialog {
    kind: DialogKind,
    rx: Receiver<Option<PathBuf>>,
}

/// A background job without GPU access (volume export).
struct BgTask {
    label: String,
    progress: Progress,
    cancel: CancelToken,
    rx: Receiver<Result<String, String>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExportKind {
    Image,
    Movie,
    Frames,
}

struct ExportWindow {
    open: bool,
    kind: ExportKind,
    width: u32,
    height: u32,
    jpeg_quality: u8,
    seq_format: usize,
}

struct DiagWindow {
    open: bool,
    text: Option<String>,
    rx: Option<Receiver<String>>,
}

/// The tabs over the central area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    View3d,
    Slice,
    /// The scans of the analysis project (only with an open project).
    Datasets,
    /// The comparison of the groups (only with an open project).
    Compare,
}

impl Tab {
    /// Label, help topic and tour region of a tab.
    fn info(self) -> (&'static str, &'static str) {
        match self {
            Tab::View3d => ("3D view", "tabs.3d"),
            Tab::Slice => ("Slice view", "tabs.slice"),
            Tab::Datasets => ("Datasets", "tabs.datasets"),
            Tab::Compare => ("Compare", "tabs.compare"),
        }
    }
}

struct Shot {
    path: PathBuf,
    requested: bool,
    quiet_frames: u32,
    started: Instant,
    slot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

pub struct RvoxApp {
    pub state: AppState,
    gpu: Option<Gpu>,
    gpu_errors: GpuErrors,
    adapter: Option<wgpu::AdapterInfo>,
    tf_editor: TfEditor,
    hist_view: HistogramView,
    preset_names: Vec<String>,
    dialog: Option<PendingDialog>,
    task: Option<BgTask>,
    movie: Option<MovieJob>,
    export: ExportWindow,
    diag: DiagWindow,
    tab: Tab,
    slice: SliceTab,
    slice_tex: Option<egui::TextureHandle>,
    slice_key: Option<TextureKey>,
    /// Orthogonal layout: one cached texture (and its key) per pane, indexed by [`axis_slot`].
    ortho_tex: [Option<egui::TextureHandle>; 3],
    ortho_key: [Option<TextureKey>; 3],
    /// Debug (`--cross`): crosshair voxel to apply once the full volume is there.
    cross_pending: Option<[u32; 3]>,
    /// Volume generation the slice tab has been told about.
    slice_gen: u64,
    /// Debug (`--demo-measurements`): add the demo measurements as soon as the full volume is there.
    demo_pending: bool,
    show_side: bool,
    show_timeline: bool,
    show_about: bool,
    /// The user chose Tools > Clear volume cache and must confirm.
    confirm_clear_cache: bool,
    show_help: bool,
    show_log: bool,
    settings_dirty_since: Option<Instant>,
    window: WindowState,
    viewport_px: (u32, u32),
    shot: Option<Shot>,
    /// Clip-box face being pushed with Shift + left drag.
    clip_drag: Option<crate::clipdrag::ClipDrag>,
    /// Clip-box face under the cursor while Shift is held (highlighted).
    clip_hover: Option<crate::clipdrag::Face>,
    /// The left button is moving the light (the drag started with L held).
    light_drag: bool,
    /// Draw the light marker in the 3-D view (L is held or the light is being moved).
    light_marker: bool,
    /// Debug (`--carve`): face kept highlighted for screenshots.
    debug_face: Option<crate::clipdrag::Face>,
    /// Debug (`--sections`): force all side-panel sections open or closed.
    sections_force: Option<bool>,
    /// Debug (`--hover`): help topic whose tooltip is shown as if hovered.
    hover: Option<String>,
    /// Most recent finished movie / frame export (file or folder).
    last_export: Option<PathBuf>,
    /// "Export finished" window: summary text of the export just completed.
    export_done: Option<String>,
    /// Scripted tour (`--tour`): injects input and captures pictures.
    tour: Option<tour::Tour>,
    /// Software updates: the background work and the update window.
    update: crate::update::Updater,
    /// The analysis screens (project, train, count, compare).
    analysis: analysis::Analysis,
    /// Crop regions: the handles, the save window and the running save.
    crop: crop::Screen,
}

impl RvoxApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cli: &Cli, settings: Settings) -> Self {
        let mut state = AppState::new(settings, None);
        let tour = tour::Tour::from_cli(cli);
        if let Some(t) = &tour {
            state.settings_dir = Some(t.settings_dir());
        }
        let errors = GpuErrors::default();
        let mut gpu = None;
        let mut adapter = None;
        match &cc.wgpu_render_state {
            Some(rs) => {
                install_error_hooks(&rs.device, &errors);
                let info = rs.adapter.get_info();
                log::info!("GUI GPU: {} ({:?}, {:?}) target format {:?}", info.name, info.backend, info.device_type, rs.target_format);
                match VolumeRenderer::new(&rs.device, &rs.queue, TARGET_FORMAT) {
                    Ok(renderer) => {
                        state.gpu_max_dim = VolumeRenderer::max_volume_dim(&rs.device);
                        gpu = Some(Gpu { rs: rs.clone(), renderer, target: None, shown_uv: [1.0, 1.0], upload: None });
                    }
                    Err(e) => state.error(format!("The 3-D renderer could not start: {e}")),
                }
                if info.device_type == wgpu::DeviceType::Cpu {
                    state.warn("Only a software graphics adapter is available: 3-D rendering will be very slow. See Tools > Diagnostics.");
                }
                adapter = Some(info);
            }
            None => state.error("No GPU backend is available: the program cannot draw 3-D views. See Tools > Diagnostics."),
        }
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        if (state.settings.ui_scale - 1.0).abs() > 0.01 {
            cc.egui_ctx.set_zoom_factor(state.settings.ui_scale.clamp(0.5, 3.0));
        }
        if let Some(n) = cli.phantom {
            state.load_phantom(n);
        } else if let Some(p) = &cli.path {
            state.open_path(p);
        }
        let mut debug_face = None;
        if let Some(spec) = &cli.carve {
            let parts: Vec<&str> = spec.split(':').collect();
            if let [axis, side, pos] = parts[..]
                && let (Some(axis), Ok(pos)) = (["x", "y", "z"].iter().position(|a| *a == axis), pos.parse::<f32>())
            {
                let max_side = side == "max";
                let b = &mut state.render.clip_box;
                if max_side { b.max[axis] = pos.clamp(0.0, 1.0) } else { b.min[axis] = pos.clamp(0.0, 1.0) }
                debug_face = Some(crate::clipdrag::Face { axis, max_side });
            }
        }
        let mut tab = match cli.tab.as_deref() {
            Some("slice") => Tab::Slice,
            Some("3d") | None => Tab::View3d,
            Some(other) => {
                log::warn!("unknown tab {other:?} in --tab (use 3d or slice)");
                Tab::View3d
            }
        };
        let mut show_about = false;
        let mut show_log = false;
        let mut export_open = false;
        let mut diag_open = false;
        for w in &cli.show {
            match w.as_str() {
                "slices" => tab = Tab::Slice,
                "about" => show_about = true,
                "log" => show_log = true,
                "export" => export_open = true,
                "diagnostics" => diag_open = true,
                other => log::warn!("unknown window {other:?} in --show"),
            }
        }
        let shot = cli.screenshot_and_exit.clone().map(|path| Shot {
            path,
            requested: false,
            quiet_frames: 0,
            started: Instant::now(),
            slot: Arc::new(Mutex::new(None)),
        });
        let window = state.settings.window;
        let mut app = Self {
            state,
            gpu,
            gpu_errors: errors,
            adapter,
            tf_editor: TfEditor::new(),
            hist_view: HistogramView::new(),
            preset_names: rvox_tf::preset_names(),
            dialog: None,
            task: None,
            movie: None,
            export: ExportWindow { open: false, kind: ExportKind::Image, width: 1920, height: 1080, jpeg_quality: 90, seq_format: 0 },
            diag: DiagWindow { open: false, text: None, rx: None },
            tab,
            slice: SliceTab::new(),
            slice_tex: None,
            slice_key: None,
            ortho_tex: [None, None, None],
            ortho_key: [None; 3],
            cross_pending: cli.cross.as_deref().and_then(|c| {
                let r = crate::cli::parse_cross(c);
                if r.is_none() {
                    log::warn!("bad --cross {c:?} (use x,y,z voxel indices)");
                }
                r
            }),
            slice_gen: 0,
            demo_pending: cli.demo_measurements,
            show_side: true,
            show_timeline: true,
            show_about: false,
            confirm_clear_cache: false,
            show_help: false,
            show_log: false,
            settings_dirty_since: None,
            window,
            viewport_px: (0, 0),
            shot,
            clip_drag: None,
            clip_hover: None,
            light_drag: false,
            light_marker: false,
            debug_face,
            hover: cli.hover.clone(),
            sections_force: match cli.sections.as_deref() { Some("open") => Some(true), Some("closed") => Some(false), _ => None },
            last_export: None,
            export_done: None,
            tour,
            update: crate::update::Updater::for_this_program(),
            analysis: analysis::Analysis::new(),
            crop: crop::Screen::default(),
        };
        match cli.plane.as_deref() {
            Some("xy") | None => {}
            Some("xz") => app.slice.plane = Axis::Y,
            Some("yz") => app.slice.plane = Axis::X,
            Some("ortho") => app.slice.layout = Layout::Ortho,
            Some(other) => log::warn!("unknown plane {other:?} in --plane (use xy, xz, yz or ortho)"),
        }
        match cli.measure_view.as_deref() {
            Some("bylabel") => app.slice.panel.view = ListView::ByLabel,
            Some("all") | None => {}
            Some(other) => log::warn!("unknown view {other:?} in --measure-view (use all or bylabel)"),
        }
        app.show_about = show_about;
        app.show_log = show_log;
        app.export.open = export_open;
        if diag_open {
            app.open_diagnostics();
        }
        app
    }

    // ------------------------------------------------------------ dialogs

    fn open_dialog(&mut self, ctx: &egui::Context, kind: DialogKind) {
        if self.dialog.is_some() {
            self.state.warn("A file dialog is already open.");
            return;
        }
        let start = self.state.settings.last_open_folder.clone();
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        let proj_name = self.state.dataset_path.as_ref().and_then(|p| p.file_name()).map(|n| format!("{}.rvox.json", n.to_string_lossy()));
        let vol_name = self.state.volume.as_ref().map(|v| v.meta.name.clone()).unwrap_or_else(|| "volume".into());
        let csv_name = format!("{}_measurements.csv", if vol_name.is_empty() { "volume" } else { vol_name.as_str() });
        let groups_name = format!("{}_measurement_summary.csv", if vol_name.is_empty() { "volume" } else { vol_name.as_str() });
        std::thread::spawn(move || {
            let mut d = rfd::FileDialog::new();
            if let Some(s) = start.filter(|s| s.exists()) {
                d = d.set_directory(s);
            }
            let out = match kind {
                DialogKind::OpenFolder => d.set_title("Open dataset folder").pick_folder(),
                DialogKind::OpenFile => d
                    .set_title("Open slice or volume file")
                    .add_filter("Images and volumes", &["bmp", "tif", "tiff", "png", "jpg", "jpeg", "nrrd", "nhdr", "mhd", "mha", "raw", "vol"])
                    .add_filter("All files", &["*"])
                    .pick_file(),
                DialogKind::OpenProject => d.set_title("Open project").add_filter("RVox project", &["json"]).pick_file(),
                DialogKind::SaveProject => d
                    .set_title("Save project")
                    .set_file_name(proj_name.unwrap_or_else(|| "project.rvox.json".into()))
                    .add_filter("RVox project", &["json"])
                    .save_file(),
                DialogKind::TfLoad => d.set_title("Load transfer function").add_filter("Transfer function", &["json"]).pick_file(),
                DialogKind::TfSave => d.set_title("Save transfer function").set_file_name("transfer.json").add_filter("Transfer function", &["json"]).save_file(),
                DialogKind::TfImport => d.set_title("Import a transfer function").add_filter("Transfer function (.tf)", &["tf"]).pick_file(),
                DialogKind::ExportImage => d
                    .set_title("Export image")
                    .set_file_name("rvox.png")
                    .add_filter("PNG", &["png"])
                    .add_filter("TIFF", &["tif", "tiff"])
                    .add_filter("JPEG", &["jpg", "jpeg"])
                    .add_filter("BMP", &["bmp"])
                    .save_file(),
                DialogKind::ExportMovie => d
                    .set_title("Export movie")
                    .set_file_name("rvox.mp4")
                    .add_filter("MP4 movie (H.264)", &["mp4"])
                    .add_filter("AVI movie (Motion JPEG)", &["avi"])
                    .save_file(),
                DialogKind::ExportMeasurements => d.set_title("Export measurements").set_file_name(csv_name).add_filter("CSV table", &["csv"]).save_file(),
                DialogKind::ExportGroups => d.set_title("Export per-label summary").set_file_name(groups_name).add_filter("CSV table", &["csv"]).save_file(),
                DialogKind::ExportFrames => d.set_title("Choose a folder for the image sequence").pick_folder(),
                DialogKind::ExportVolume(VolFormat::TiffStack) => d.set_title("Choose a folder for the TIFF stack").pick_folder(),
                DialogKind::ExportVolume(f) => {
                    let (ext, name) = match f {
                        VolFormat::Nrrd => ("nrrd", "NRRD"),
                        VolFormat::Mhd => ("mhd", "MetaImage"),
                        _ => ("raw", "Raw"),
                    };
                    d.set_title("Export volume").set_file_name(format!("{vol_name}.{ext}")).add_filter(name, &[ext]).save_file()
                }
            };
            let _ = tx.send(out);
            ctx.request_repaint();
        });
        self.dialog = Some(PendingDialog { kind, rx });
    }

    fn poll_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &self.dialog else { return };
        let res = match d.rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => None,
        };
        let kind = d.kind;
        self.dialog = None;
        let Some(path) = res else { return };
        if let Some(parent) = path.parent().filter(|p| p.exists()) {
            self.state.settings.last_open_folder = Some(parent.to_path_buf());
            self.state.mark_settings_dirty();
        }
        match kind {
            DialogKind::OpenFolder | DialogKind::OpenFile => self.state.open_path(&path),
            DialogKind::OpenProject => self.state.open_project(&path),
            DialogKind::SaveProject => {
                let p = if path.to_string_lossy().to_ascii_lowercase().ends_with(".json") { path } else { PathBuf::from(format!("{}.rvox.json", path.display())) };
                self.state.save_project(&p);
            }
            DialogKind::TfLoad => self.state.load_tf_file(&path),
            DialogKind::TfSave => self.state.save_tf_file(&path),
            DialogKind::TfImport => self.state.import_ctvox_tf(&path),
            DialogKind::ExportImage => self.export_image(&path),
            DialogKind::ExportMovie => {
                let p = if path.extension().is_none() { path.with_extension("mp4") } else { path };
                let fmt = MovieFormat::for_path(&p, self.export.jpeg_quality);
                self.start_movie(&p, fmt);
            }
            DialogKind::ExportFrames => {
                let format = match self.export.seq_format {
                    1 => ImageFormat::Tiff,
                    2 => ImageFormat::Jpeg { quality: self.export.jpeg_quality },
                    _ => ImageFormat::Png,
                };
                self.start_movie(&path, MovieFormat::Sequence { format });
            }
            DialogKind::ExportVolume(f) => self.export_volume(path, f),
            DialogKind::ExportMeasurements => self.export_measurements(path),
            DialogKind::ExportGroups => self.export_groups(path),
        }
        ctx.request_repaint();
    }

    // ------------------------------------------------------------- exports

    fn export_groups(&mut self, path: PathBuf) {
        let path = if path.extension().is_none() { path.with_extension("csv") } else { path };
        let Some(v) = self.state.volume.clone() else {
            self.state.warn("There is no volume, so the summary cannot be exported.");
            return;
        };
        match self.slice.save_groups(&path, &v) {
            Ok(n) => self.state.info(format!("Summary of {n} label groups saved to {}", path.display())),
            Err(e) => self.state.error(format!("Could not save the summary to {}: {e}", path.display())),
        }
    }

    fn export_measurements(&mut self, path: PathBuf) {
        let path = if path.extension().is_none() { path.with_extension("csv") } else { path };
        let Some(v) = &self.state.volume else {
            self.state.warn("There is no volume, so the measurements cannot be exported.");
            return;
        };
        match self.slice.save_csv(&path, v) {
            Ok(n) => self.state.info(format!("{n} measurements saved to {}", path.display())),
            Err(e) => self.state.error(format!("Could not save the measurements to {}: {e}", path.display())),
        }
    }

    fn export_ready(&mut self) -> bool {
        if self.gpu.is_none() {
            self.state.error("Export needs the GPU renderer, which is not available.");
            return false;
        }
        if self.state.volume.is_none() {
            self.state.warn("Open a dataset first.");
            return false;
        }
        if self.state.preview_only {
            self.state.warn("Wait until the full-resolution data has loaded before exporting.");
            return false;
        }
        true
    }

    fn export_image(&mut self, path: &Path) {
        if !self.export_ready() {
            return;
        }
        let (Some(gpu), Some(v)) = (self.gpu.as_mut(), self.state.volume.as_ref()) else { return };
        let size = (self.export.width.clamp(16, 16384), self.export.height.clamp(16, 16384));
        let t = Instant::now();
        let r = render_still(
            &mut gpu.renderer,
            &gpu.rs.device,
            &gpu.rs.queue,
            size,
            &self.state.camera,
            &self.state.render,
            v.world_size(),
            v.um_per_world_unit(),
            path,
        );
        match r {
            Ok(()) => self.state.info(format!("Image {}x{} saved to {} ({:.1} s)", size.0, size.1, path.display(), t.elapsed().as_secs_f32())),
            Err(e) => self.state.error(format!("Could not export the image: {e}")),
        }
    }

    fn start_movie(&mut self, path: &Path, format: MovieFormat) {
        if !self.export_ready() {
            return;
        }
        if self.movie.is_some() {
            self.state.warn("A movie export is already running.");
            return;
        }
        let Some(v) = self.state.volume.as_ref() else { return };
        let size = (self.export.width.clamp(16, 16384), self.export.height.clamp(16, 16384));
        match MovieJob::new(&self.state.anim, &self.state.render, size, v.world_size(), v.um_per_world_unit(), path, format) {
            Ok(job) => {
                self.state.info(format!("Exporting {} frames at {}x{} ...", job.total(), size.0, size.1));
                self.movie = Some(job);
            }
            Err(e) => self.state.error(format!("Could not start the export: {e}")),
        }
    }

    fn pump_movie(&mut self) {
        let Some(mut job) = self.movie.take() else { return };
        let Some(gpu) = self.gpu.as_mut() else { return };
        let t0 = Instant::now();
        loop {
            match job.step(&mut gpu.renderer, &gpu.rs.device, &gpu.rs.queue) {
                Ok(true) => {
                    let output = job.output.clone();
                    match job.finish() {
                        Ok(s) => {
                            self.state.info(format!("Export finished: {s}"));
                            self.last_export = Some(output);
                            self.export_done = Some(s);
                        }
                        Err(e) => self.state.error(format!("Export failed while finishing the file: {e}")),
                    }
                    return;
                }
                Ok(false) => {
                    if t0.elapsed() > MOVIE_BUDGET {
                        self.movie = Some(job);
                        return;
                    }
                }
                Err(e) => {
                    let partial = job.finish().unwrap_or_default();
                    self.state.error(format!("Export stopped: {e}. Written so far: {partial}"));
                    return;
                }
            }
        }
    }

    fn cancel_movie(&mut self) {
        if let Some(job) = self.movie.take() {
            let done = job.done();
            match job.finish() {
                Ok(s) => self.state.info(format!("Export cancelled after {done} frames ({s})")),
                Err(e) => self.state.warn(format!("Export cancelled; closing the file reported: {e}")),
            }
        }
    }

    fn export_volume(&mut self, path: PathBuf, fmt: VolFormat) {
        if self.task.is_some() {
            self.state.warn("A volume export is already running.");
            return;
        }
        let Some(v) = self.state.volume.clone() else {
            self.state.warn("Open a dataset first.");
            return;
        };
        if self.state.preview_only {
            self.state.warn("Wait until the full-resolution data has loaded before exporting.");
            return;
        }
        let d = v.dims();
        let label = format!("Exporting volume {}x{}x{} to {}", d.x, d.y, d.z, path.display());
        self.state.info(label.clone());
        let progress = Progress::default();
        let cancel = CancelToken::new();
        let (tx, rx) = channel();
        let (p, c) = (progress.clone(), cancel.clone());
        std::thread::spawn(move || {
            let r = write_volume(&v, &path, fmt, &c, &p);
            let _ = tx.send(r);
        });
        self.task = Some(BgTask { label, progress, cancel, rx });
    }

    fn poll_task(&mut self) {
        let Some(t) = &self.task else { return };
        match t.rx.try_recv() {
            Ok(Ok(msg)) => {
                self.state.info(msg);
                self.task = None;
            }
            Ok(Err(e)) => {
                self.state.error(format!("Volume export failed: {e}"));
                self.task = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(_) => {
                self.state.error("The volume export stopped unexpectedly.");
                self.task = None;
            }
        }
    }

    // --------------------------------------------------------- per-frame logic

    fn begin_frame(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.state.poll_load();
        for e in self.gpu_errors.drain() {
            self.state.error(e);
        }
        self.poll_dialog(ctx);
        self.poll_task();
        self.pump_movie();
        analysis::poll(self, ctx);
        crop::poll(self, ctx);
        if self.state.tick_interaction(now) {
            self.state.invalidate_render();
        }
        self.state.sync_animation();

        // Drag and drop.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if let Some(p) = dropped.into_iter().next() {
            self.state.open_path(&p);
        }

        // Shortcuts.
        let open_sc = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
        let fit_sc = KeyboardShortcut::new(Modifiers::NONE, Key::F);
        let (open, fit, esc) = ctx.input_mut(|i| (i.consume_shortcut(&open_sc), i.consume_shortcut(&fit_sc), i.key_pressed(Key::Escape)));
        if open {
            self.open_dialog(ctx, DialogKind::OpenFolder);
        }
        if fit && !ctx.egui_wants_keyboard_input() && self.tab == Tab::View3d {
            self.state.fit_camera();
        }
        let (t1, t2) = ctx.input_mut(|i| {
            (i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Num1)), i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Num2)))
        });
        if t1 {
            self.set_tab(Tab::View3d);
        }
        if t2 {
            self.set_tab(Tab::Slice);
        }
        self.sync_slice_tab();
        if esc && self.state.is_loading() {
            self.state.cancel_load();
        }

        // Window geometry, settings persistence (debounced).
        ctx.input(|i| {
            let vp = i.viewport();
            if let Some(r) = vp.inner_rect
                && vp.maximized != Some(true)
                && r.width() > 100.0
                && r.height() > 100.0
            {
                self.window.width = r.width();
                self.window.height = r.height();
            }
            self.window.maximized = vp.maximized.unwrap_or(false);
        });
        if self.state.settings_dirty {
            let since = *self.settings_dirty_since.get_or_insert(now);
            if now.duration_since(since) > Duration::from_millis(1500) {
                self.state.settings.window = self.window;
                self.state.save_settings();
                self.settings_dirty_since = None;
            }
        } else {
            self.settings_dirty_since = None;
        }
        self.drive_screenshot(ctx);
    }

    fn set_tab(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            if tab != Tab::View3d {
                // The hidden timeline cannot advance playback.
                self.state.timeline.playing = false;
            }
        }
    }

    /// Keep the slice tab's measurements valid for the volume now loaded; run the debug demo.
    fn sync_slice_tab(&mut self) {
        let gen_now = self.state.volume_gen();
        if gen_now != self.slice_gen {
            self.slice_gen = gen_now;
            if let Some((sev, text)) = self.slice.on_volume(self.state.volume.as_ref()) {
                self.state.message(sev, text);
            }
            self.slice.set_plane(self.slice.plane, self.state.volume.as_ref());
        }
        self.slice.enforce_preview(self.state.preview_only);
        if self.demo_pending
            && !self.state.preview_only
            && let Some(v) = self.state.volume.clone()
        {
            self.demo_pending = false;
            let made = self.slice.add_demo_measurements(&v).and_then(|_| self.slice.add_demo_measurements_orthogonal(&v));
            match made {
                Ok(n) => self.state.info(format!("{n} demo measurements added.")),
                Err(e) => self.state.error(format!("Demo measurements failed: {e}")),
            }
        }
        if !self.demo_pending
            && !self.state.preview_only
            && let Some(c) = self.cross_pending
            && let Some(v) = self.state.volume.as_ref()
        {
            self.cross_pending = None;
            for (axis, i) in [(Axis::X, c[0]), (Axis::Y, c[1]), (Axis::Z, c[2])] {
                self.slice.set_index_of(axis, i, v);
            }
        }
    }

    fn drive_screenshot(&mut self, ctx: &egui::Context) {
        let ready = !self.state.is_loading() && self.movie.is_none() && self.upload_fraction().is_none();
        let Some(shot) = &mut self.shot else { return };
        if ready { shot.quiet_frames += 1 } else { shot.quiet_frames = 0 }
        if !shot.requested && (shot.quiet_frames >= 12 || shot.started.elapsed() > Duration::from_secs(120)) {
            shot.requested = true;
            let slot = shot.slot.clone();
            let c = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(img);
                }
                c.request_repaint();
            })));
        }
        let img = shot.slot.lock().ok().and_then(|mut s| s.take());
        if let Some(img) = img {
            let [w, h] = img.resolution();
            let rgba: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
            let r = rvox_core::Frame::new(w as u32, h as u32, rgba)
                .and_then(|f| rvox_export::save_frame(&f, &shot.path, ImageFormat::Png));
            match r {
                Ok(()) => log::info!("screenshot {w}x{h} saved to {}", shot.path.display()),
                Err(e) => log::error!("could not save the screenshot: {e}"),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            self.shot = None;
        }
    }

    // --------------------------------------------------------------- menu

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        rvox_ui_help::record_rect(&ctx, "region.panel.menubar", ui.max_rect());
        egui::MenuBar::new().ui(ui, |ui| {
            let m_file = ui.menu_button("File", |ui| {
                if tip(ui.button("Open folder..."), "menu.file.open-folder").clicked() {
                    self.open_dialog(&ctx, DialogKind::OpenFolder);
                    ui.close();
                }
                if tip(ui.button("Open file..."), "menu.file.open-file").clicked() {
                    self.open_dialog(&ctx, DialogKind::OpenFile);
                    ui.close();
                }
                let recent_menu = ui.menu_button("Open recent", |ui| {
                    let recent = self.state.settings.recent_files.clone();
                    if recent.is_empty() {
                        ui.weak("No recent datasets");
                    }
                    for p in recent {
                        if ui.button(p.display().to_string()).clicked() {
                            self.state.open_path(&p);
                            ui.close();
                        }
                    }
                });
                tip(recent_menu.response, "menu.file.open-recent");
                ui.separator();
                if tip(ui.button("Open project..."), "menu.file.open-project").clicked() {
                    self.open_dialog(&ctx, DialogKind::OpenProject);
                    ui.close();
                }
                if tip(ui.button("Save project..."), "menu.file.save-project").clicked() {
                    self.open_dialog(&ctx, DialogKind::SaveProject);
                    ui.close();
                }
                ui.separator();
                if tip(ui.button("Export screenshot..."), "menu.file.export-screenshot").clicked() {
                    self.open_export(ExportKind::Image);
                    ui.close();
                }
                if tip(ui.button("Export movie / frames..."), "menu.file.export-movie").clicked() {
                    self.open_export(ExportKind::Movie);
                    ui.close();
                }
                let playable = self.last_export.as_deref().is_some_and(crate::player::browser_can_play);
                if tip(ui.add_enabled(playable, egui::Button::new("Play last movie in web browser")), "menu.file.play-last-movie").clicked() {
                    self.play_last_export();
                    ui.close();
                }
                if tip(ui.add_enabled(self.last_export.is_some(), egui::Button::new("Show last export in folder")), "menu.file.show-last-export").clicked() {
                    self.show_last_export();
                    ui.close();
                }
                let export_menu = ui.menu_button("Export volume", |ui| {
                    for (label, f, topic) in [
                        ("NRRD (.nrrd)", VolFormat::Nrrd, "menu.file.export-volume.nrrd"),
                        ("MetaImage (.mhd + .raw)", VolFormat::Mhd, "menu.file.export-volume.mhd"),
                        ("Raw (.raw)", VolFormat::Raw, "menu.file.export-volume.raw"),
                        ("TIFF stack (folder)", VolFormat::TiffStack, "menu.file.export-volume.tiff"),
                    ] {
                        if tip(ui.button(label), topic).clicked() {
                            self.open_dialog(&ctx, DialogKind::ExportVolume(f));
                            ui.close();
                        }
                    }
                });
                tip(export_menu.response, "menu.file.export-volume");
                ui.separator();
                if tip(ui.button("Quit"), "menu.file.quit").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            let m_project = ui.menu_button("Project", |ui| analysis::project::menu(self, ui));
            tip(m_project.response, "menu.project");
            tip(m_file.response, "menu.file");
            let m_view = ui.menu_button("View", |ui| {
                let views_menu = ui.menu_button("Standard views", |ui| {
                    for (label, r, topic) in [
                        ("Front", ViewRequest::Front, "camera.view.front"),
                        ("Back", ViewRequest::Back, "camera.view.back"),
                        ("Left", ViewRequest::Left, "camera.view.left"),
                        ("Right", ViewRequest::Right, "camera.view.right"),
                        ("Top", ViewRequest::Top, "camera.view.top"),
                        ("Bottom", ViewRequest::Bottom, "camera.view.bottom"),
                        ("Isometric", ViewRequest::Isometric, "camera.view.iso"),
                        ("Slice direction", ViewRequest::Slice, "camera.view.slice"),
                    ] {
                        if tip(ui.button(label), topic).clicked() {
                            self.state.request_view(r);
                            ui.close();
                        }
                    }
                });
                tip(views_menu.response, "menu.view.standard-views");
                if tip(ui.button("Fit to window"), "menu.view.fit").clicked() {
                    self.state.fit_camera();
                    ui.close();
                }
                let proj_menu = ui.menu_button("Projection", |ui| {
                    use rvox_core::Projection::*;
                    let cur = self.state.camera.projection;
                    if tip(ui.radio(cur == Perspective, "Perspective"), "camera.projection").clicked() {
                        self.state.set_projection(Perspective);
                    }
                    if tip(ui.radio(cur == Orthographic, "Orthographic"), "camera.projection").clicked() {
                        self.state.set_projection(Orthographic);
                    }
                });
                tip(proj_menu.response, "menu.view.projection");
                ui.separator();
                tip(ui.checkbox(&mut self.state.render.show_bbox, "Bounding box"), "menu.view.box");
                tip(ui.checkbox(&mut self.state.render.show_axes, "Axes"), "menu.view.axes");
                tip(ui.checkbox(&mut self.state.render.show_scale_bar, "Scale bar"), "menu.view.scale-bar");
                ui.separator();
                if tip(ui.radio(self.tab == Tab::View3d, "3D view"), "menu.view.tab-3d").clicked() {
                    self.set_tab(Tab::View3d);
                    ui.close();
                }
                if tip(ui.radio(self.tab == Tab::Slice, "Slice view"), "menu.view.tab-slice").clicked() {
                    self.set_tab(Tab::Slice);
                    ui.close();
                }
                ui.separator();
                tip(ui.checkbox(&mut self.show_side, "Side panel"), "menu.view.side-panel");
                tip(ui.add_enabled(self.tab == Tab::View3d, egui::Checkbox::new(&mut self.show_timeline, "Timeline")), "menu.view.timeline");
            });
            tip(m_view.response, "menu.view");
            let m_tools = ui.menu_button("Tools", |ui| {
                if tip(ui.button("Diagnostics..."), "menu.tools.diagnostics").clicked() {
                    self.open_diagnostics();
                    ui.close();
                }
                if tip(ui.button("Show log"), "menu.tools.log").clicked() {
                    self.show_log = true;
                    ui.close();
                }
                if tip(ui.button("Open log folder"), "menu.tools.log-folder").clicked() {
                    self.open_log_folder();
                    ui.close();
                }
                ui.separator();
                if tip(ui.button("Clear volume cache"), "menu.tools.clear-cache").clicked() {
                    self.confirm_clear_cache = true;
                    ui.close();
                }
            });
            tip(m_tools.response, "menu.tools");
            let m_help = ui.menu_button("Help", |ui| {
                if tip(ui.button("User manual"), "menu.help.manual").clicked() {
                    rvox_ui_help::request_manual(&ctx, "");
                    ui.close();
                }
                if tip(ui.button("Mouse controls"), "menu.help.mouse-controls").clicked() {
                    self.show_help = true;
                    ui.close();
                }
                ui.separator();
                if tip(ui.button("Check for updates..."), "menu.help.check-updates").clicked() {
                    let ctx = ctx.clone();
                    self.update.check_now(move || ctx.request_repaint());
                    ui.close();
                }
                if tip(ui.button("What's new..."), "menu.help.whats-new").clicked() {
                    self.update.show_whats_new();
                    ui.close();
                }
                if tip(ui.add_enabled(self.update.has_previous(), egui::Button::new("Go back to the previous version...")), "menu.help.go-back").clicked() {
                    self.update.ask_go_back();
                    ui.close();
                }
                ui.separator();
                if tip(ui.button("About RVox"), "menu.help.about").clicked() {
                    self.show_about = true;
                    ui.close();
                }
            });
            tip(m_help.response, "menu.help");
        });
    }

    /// Open the user manual at `topic` in the web browser (the start page for an empty topic).
    fn open_manual(&mut self, topic: &str) {
        match crate::manual::open_manual(topic) {
            Ok(crate::manual::Opened::Local(_)) => self.state.info("Opened the user manual in the web browser."),
            Ok(crate::manual::Opened::Online(tried)) => self.state.warn(crate::manual::not_found_message(&tried)),
            Err(e) => self.state.warn(format!("Could not open the user manual: {e}")),
        }
    }

    fn open_export(&mut self, kind: ExportKind) {
        self.export.kind = kind;
        if kind == ExportKind::Image || self.export.width == 0 {
            let (w, h) = self.viewport_px;
            if w > 0 && h > 0 {
                self.export.width = w;
                self.export.height = h;
            }
        }
        self.export.open = true;
    }

    fn open_diagnostics(&mut self) {
        self.diag.open = true;
        let settings = self.state.settings.clone();
        let adapter = self.adapter.clone();
        let (tx, rx) = channel();
        self.diag.text = None;
        self.diag.rx = Some(rx);
        std::thread::spawn(move || {
            let text = collect_diagnostics(&settings, adapter.as_ref()).to_text();
            let _ = tx.send(text);
        });
    }

    fn open_log_folder(&mut self) {
        let dir = rvox_session::log_path().and_then(|p| p.parent().map(Path::to_path_buf)).or_else(rvox_session::default_log_dir);
        match dir {
            Some(d) => {
                let r = if cfg!(windows) { std::process::Command::new("explorer").arg(&d).spawn() } else { std::process::Command::new("xdg-open").arg(&d).spawn() };
                if let Err(e) = r {
                    self.state.warn(format!("Could not open the log folder {}: {e}", d.display()));
                }
            }
            None => self.state.warn("There is no log folder."),
        }
    }

    // ----------------------------------------------------------- panels

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            rvox_ui_help::record_rect(ui.ctx(), "region.panel.status", ui.max_rect().expand(8.0));
            let mut cancel_load = false;
            if let Some(l) = &self.state.load {
                let label = if l.got_preview { "Loading full resolution" } else { "Loading" };
                cancel_load = panels::progress_row(ui, label, l.handle.progress());
            }
            let mut cancel_movie = false;
            if let Some(m) = &self.movie {
                ui.horizontal(|ui| {
                    ui.label(format!("Exporting frame {}/{}", m.done(), m.total()));
                    ui.add(egui::ProgressBar::new(m.fraction()).desired_width(200.0));
                    cancel_movie = tip(ui.button("Cancel export"), "status.cancel").clicked();
                });
            }
            let mut cancel_task = false;
            if let Some(t) = &self.task {
                ui.horizontal(|ui| {
                    ui.label(&t.label);
                    ui.add(egui::ProgressBar::new(t.progress.fraction()).animate(t.progress.total() == 0).desired_width(160.0));
                    cancel_task = tip(ui.button("Cancel"), "status.cancel").clicked();
                });
            }
            ui.horizontal(|ui| {
                match &self.state.status {
                    Some(m) => {
                        let color = match m.severity {
                            Severity::Info => ui.visuals().text_color(),
                            Severity::Warn => Color32::from_rgb(230, 170, 40),
                            Severity::Error => Color32::from_rgb(235, 90, 80),
                        };
                        tip(ui.add(egui::Label::new(egui::RichText::new(&m.text).color(color)).truncate()), "status.message");
                    }
                    None => {
                        tip(ui.weak("Ready. Drop a dataset folder or file onto the window to open it."), "viewport.drop");
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let gpu = match &self.adapter {
                        Some(a) => ui.label(format!("GPU: {} ({:?})", a.name, a.backend)),
                        None => ui.colored_label(Color32::from_rgb(235, 90, 80), "GPU: none"),
                    };
                    tip(gpu, "status.gpu");
                    if let Some(s) = &self.state.load_stats {
                        ui.separator();
                        tip(ui.label(describe_stats(s)), "status.stats");
                    } else if let Some(p) = self.state.time_to_preview {
                        ui.separator();
                        tip(ui.label(format!("preview in {} ms", p.as_millis())), "status.stats");
                    }
                });
            });
            if cancel_load {
                self.state.cancel_load();
            }
            if cancel_movie {
                self.cancel_movie();
            }
            if cancel_task && let Some(t) = &self.task {
                t.cancel.cancel();
            }
        });
    }

    fn timeline_panel(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::Panel::bottom("timeline").resizable(false).show(ui, |ui| {
            rvox_ui_help::record_rect(ui.ctx(), "region.panel.timeline", ui.max_rect().expand(8.0));
            let force = self.sections_force;
            let shown = sections::section(ui, "Flight recorder", true, force, |ui| {
                panels::timeline_panel(ui, &mut self.state.anim, &mut self.state.timeline)
            });
            if shown.is_none() {
                // The timeline advances playback itself, so a collapsed panel cannot play.
                self.state.timeline.playing = false;
            }
            ui.add_space(4.0);
            match shown.flatten() {
                Some(TimelineAction::AddKeyframe) => self.state.add_keyframe(),
                Some(TimelineAction::UpdateKeyframe(i)) => self.state.update_keyframe(i),
                Some(TimelineAction::RemoveKeyframe(i)) => self.state.remove_keyframe(i),
                Some(TimelineAction::GotoKeyframe(i)) => self.state.goto_keyframe(i),
                Some(TimelineAction::MakeTurntable) => self.state.make_turntable(6.0),
                Some(TimelineAction::ExportMovie) => self.open_export(ExportKind::Movie),
                Some(TimelineAction::ExportFrames) => self.open_export(ExportKind::Frames),
                Some(TimelineAction::Clear) => self.state.clear_animation(),
                None => {}
            }
        });
        let _ = ctx;
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let force = self.sections_force;
        // The Slice tab needs room for the measurement table, so it keeps its own width.
        let (id, default, max) = if self.tab == Tab::Slice { ("side_slice", 860.0, 1100.0) } else { ("side", 360.0, 640.0) };
        egui::Panel::right(id).default_size(default).size_range(280.0..=max).show(ui, |ui| {
            rvox_ui_help::record_rect(ui.ctx(), "region.panel.side", ui.max_rect().expand(8.0));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // On the Slice tab the Dataset section starts closed, so that Measure is in view.
                sections::section(ui, "Dataset", self.tab != Tab::Slice, force, |ui| {
                    let extra = self.info_lines();
                    let stack = self.state.load_info.as_ref().and_then(|i| i.stack.as_deref());
                    panels::info_panel(ui, self.state.volume.as_ref(), stack, &extra);
                });
                if self.tab == Tab::Slice {
                    self.slice_sections(ui, force);
                    analysis::train::sections(self, ui, force);
                    return;
                }
                if self.tab == Tab::Datasets {
                    analysis::project::side(self, ui, force);
                    return;
                }
                if self.tab == Tab::Compare {
                    analysis::compare::side(self, ui, force);
                    return;
                }
                sections::section(ui, "Load options", false, force, |ui| {
                    let stack = self.state.load_info.as_ref().and_then(|i| i.stack.as_deref());
                    if panels::load_options_panel(ui, &mut self.state.settings.load_options, stack) {
                        self.state.mark_settings_dirty();
                    }
                    ui.horizontal(|ui| {
                        if tip(ui.add_enabled(self.state.dataset_path.is_some(), egui::Button::new("Reload with these options")), "load.reload").clicked() {
                            self.state.reload();
                        }
                    });
                });
                sections::section(ui, "Render", true, force, |ui| {
                    let old = self.state.render;
                    let rotation = self.state.camera.rotation;
                    if panels::render_panel_in_view(ui, &mut self.state.render, rotation) {
                        self.state.note_render_edit(&old);
                    }
                    ui.horizontal(|ui| {
                        tip(ui.label("Quality while moving"), "render.interactive-quality");
                        if tip(ui.add(egui::Slider::new(&mut self.state.settings.interactive_quality, 0.1..=2.0).logarithmic(true)), "render.interactive-quality").changed() {
                            self.state.mark_settings_dirty();
                        }
                    });
                });
                sections::section(ui, "Transfer function", true, force, |ui| {
                    if let Some(h) = &self.state.histogram
                        && self.hist_view.show(ui, h, &mut self.state.render.window)
                    {
                        self.state.window_touched = true;
                    }
                    let names: Vec<&str> = self.preset_names.iter().map(String::as_str).collect();
                    self.tf_editor.window = self.state.render.window;
                    let out = self.tf_editor.show(ui, &mut self.state.tf, self.state.histogram.as_ref(), Some(&self.state.lut), &names);
                    if out.changed {
                        self.state.rebake();
                    }
                    match out.action {
                        Some(TfAction::PresetChosen(i)) => {
                            if let Some(n) = self.preset_names.get(i).cloned() {
                                self.state.apply_preset(&n);
                            }
                        }
                        Some(TfAction::LoadRequested) => self.open_dialog(&ctx, DialogKind::TfLoad),
                        Some(TfAction::SaveRequested) => self.open_dialog(&ctx, DialogKind::TfSave),
                        Some(TfAction::ImportCtvoxRequested) => self.open_dialog(&ctx, DialogKind::TfImport),
                        Some(TfAction::ResetRequested) => self.state.reset_tf(),
                        None => {}
                    }
                });
                sections::section(ui, "Clipping", false, force, |ui| {
                    let r = &mut self.state.render;
                    let out = panels::clip_panel(ui, &mut r.clip_box, &mut r.clip_plane);
                    if out.request == Some(ClipRequest::PlaneFromView) {
                        self.state.plane_from_view();
                    }
                });
                crop::section(self, ui, force);
                sections::section(ui, "Camera", true, force, |ui| {
                    let out = panels::camera_panel(ui, &mut self.state.camera);
                    if let Some(r) = out.request {
                        self.state.request_view(r);
                    }
                });
                analysis::predict3d::section(self, ui, force);
                analysis::count::sections(self, ui, force);
            });
        });
    }

    fn slice_sections(&mut self, ui: &mut egui::Ui, force: Option<bool>) {
        let ctx = ui.ctx().clone();
        let vol = self.state.volume.clone();
        sections::section(ui, "Slice view", true, force, |ui| {
            let Some(v) = &vol else {
                ui.weak("Open a dataset to see its slices.");
                return;
            };
            ui.horizontal(|ui| {
                ui.label("Plane");
                for (axis, name) in [(Axis::Z, "XY"), (Axis::Y, "XZ"), (Axis::X, "YZ")] {
                    debug_assert_eq!(plane_label(axis), name);
                    let topic = match axis {
                        Axis::Z => "slice.plane.xy",
                        Axis::Y => "slice.plane.xz",
                        Axis::X => "slice.plane.yz",
                    };
                    if tip(ui.selectable_label(!self.slice.is_ortho() && self.slice.plane == axis, name), topic).clicked() {
                        self.slice.set_layout(Layout::Single, Some(v));
                        self.slice.set_plane(axis, Some(v));
                    }
                }
                if tip(ui.selectable_label(self.slice.is_ortho(), "Ortho"), "slice.ortho").clicked() {
                    self.slice.set_layout(Layout::Ortho, Some(v));
                }
            });
            if self.slice.is_ortho() {
                for (axis, label) in [(Axis::Z, "XY slice (z)"), (Axis::Y, "XZ slice (y)"), (Axis::X, "YZ slice (x)")] {
                    let n = rvox_proc::slice_count(v, axis).max(1);
                    let mut idx = self.slice.index[axis_slot(axis)];
                    let src = self.slice.source_slice_of(axis, v);
                    ui.horizontal(|ui| {
                        tip(ui.add_sized([92.0, 18.0], egui::Label::new(egui::RichText::new(label).color(plane_color(axis)))), "slice.ortho.index");
                        ui.spacing_mut().slider_width = (ui.available_width() - if src.is_some() { 190.0 } else { 110.0 }).max(80.0);
                        if tip(ui.add(egui::Slider::new(&mut idx, 0..=n - 1)), "slice.ortho.index").changed() {
                            self.slice.set_index_of(axis, idx, v);
                        }
                        tip(ui.weak(format!("/ {}", n - 1)), "slice.last");
                        if let Some(src) = src {
                            tip(ui.weak(format!("(source {src})")), "slice.source");
                        }
                    });
                }
                tip(ui.checkbox(&mut self.slice.crosshair, "Crosshair"), "slice.crosshair");
            } else {
                let n = rvox_proc::slice_count(v, self.slice.plane).max(1);
                let mut idx = self.slice.current_index();
                ui.horizontal(|ui| {
                    tip(ui.label("Slice"), "slice.index");
                    ui.spacing_mut().slider_width = (ui.available_width() - 110.0).max(80.0);
                    if tip(ui.add(egui::Slider::new(&mut idx, 0..=n - 1)), "slice.index").changed() {
                        self.slice.set_index(idx, v);
                    }
                    tip(ui.weak(format!("/ {}", n - 1)), "slice.last");
                });
                if let Some(src) = self.slice.source_slice(v) {
                    tip(ui.weak(format!("Source dataset slice {src} (loaded slice {})", self.slice.current_index())), "slice.source");
                }
            }
            // Intensity window, shared with the 3-D view.
            let max = v.voxel_type().max_value() as f32;
            let old = self.state.render;
            let mut lo = self.state.render.window[0] * max;
            let mut hi = self.state.render.window[1] * max;
            let mut changed = false;
            ui.horizontal(|ui| {
                tip(ui.label("Window"), "slice.window");
                changed |= tip(ui.add(egui::DragValue::new(&mut lo).range(0.0..=max).speed(max / 400.0).max_decimals(0).update_while_editing(false)), "slice.window").changed();
                ui.label("to");
                changed |= tip(ui.add(egui::DragValue::new(&mut hi).range(0.0..=max).speed(max / 400.0).max_decimals(0).update_while_editing(false)), "slice.window").changed();
                if tip(ui.small_button("Auto"), "slice.window-auto").clicked()
                    && let Some(h) = &self.state.histogram
                {
                    let w = rvox_proc::auto_window(h, 0.5, 99.9);
                    lo = w[0] * max;
                    hi = w[1] * max;
                    changed = true;
                }
            });
            if changed {
                let lo = lo.clamp(0.0, max - 1.0);
                let hi = hi.clamp(lo + 1.0, max);
                self.state.render.window = [lo / max, hi / max];
                self.state.note_render_edit(&old);
            }
            ui.weak("The window is shared with the 3-D view.");
            tip(ui.checkbox(&mut self.slice.colours, "Use transfer-function colours"), "slice.colours");
            if tip(ui.button(if self.slice.is_ortho() { "Fit images to views" } else { "Fit image to view" }), "slice.fit").clicked() {
                self.slice.fit();
            }
        });
        sections::section(ui, "Measure", true, force, |ui| {
            let preview = self.state.preview_only;
            if preview {
                let why = if self.state.is_loading() { "Measuring is off: full resolution is still loading." } else { "Measuring is off: only the preview is loaded. Open the dataset again for full resolution." };
                ui.colored_label(Color32::from_rgb(240, 200, 80), why);
            }
            let hover = self.slice.hover_text.clone();
            let mut action = None;
            ui.add_enabled_ui(!preview && vol.is_some(), |ui| {
                let s = &mut self.slice;
                new_label_row(ui, &mut s.new_label, &s.list);
                if let Some(v) = vol.as_ref() {
                    s.groups(v);
                }
                let groups: &[rvox_measure::LabelSummary] = s.groups_cache.as_ref().map(|(_, g)| g.as_slice()).unwrap_or(&[]);
                action = measure_panel_with(ui, &mut s.panel, &mut s.tool, &mut s.opts, &s.list, s.selected, hover.as_deref(), MeasurePanelExtras { groups });
            });
            if let Some(a) = action {
                let (effect, note) = self.slice.apply_panel_action(a, vol.as_ref());
                if let Some((sev, text)) = note {
                    self.state.message(sev, text);
                }
                match effect {
                    PanelEffect::CopyText(t) => ctx.copy_text(t),
                    PanelEffect::ExportCsv => self.open_dialog(&ctx, DialogKind::ExportMeasurements),
                    PanelEffect::ExportGroupsCsv => self.open_dialog(&ctx, DialogKind::ExportGroups),
                    PanelEffect::None => {}
                }
            }
        });
    }

    fn info_lines(&self) -> Vec<(String, String)> {
        let mut v = Vec::new();
        if self.state.preview_only {
            let state = if self.state.is_loading() { "low-resolution preview; full data is loading" } else { "low-resolution preview only; loading stopped" };
            v.push(("State".into(), state.into()));
        }
        if let Some(p) = self.state.time_to_preview {
            v.push(("Time to preview".into(), format!("{} ms", p.as_millis())));
        }
        if let Some(s) = &self.state.load_stats {
            v.push(("Load time".into(), format!("{:.2} s", s.elapsed.as_secs_f64())));
            v.push(("Throughput".into(), if s.from_cache { "from cache".into() } else { format!("{:.0} MB/s", s.mb_per_s) }));
            v.push(("Files read".into(), format!("{} ({:.1} MB)", s.files_read, s.bytes_read as f64 / 1_048_576.0)));
            v.push(("Threads".into(), s.threads.to_string()));
            v.push(("Decimation step".into(), s.step.to_string()));
            v.push(("Cache".into(), if s.from_cache { "hit".into() } else { "miss".into() }));
        }
        v
    }

    // ---------------------------------------------------------- viewport

    fn central(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let avail = ui.available_size_before_wrap();
            let (rect, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
            let ctx = ui.ctx().clone();
            let ppp = ctx.pixels_per_point();
            let vp = Vec2::new(rect.width().max(1.0), rect.height().max(1.0));
            let full = ((rect.width() * ppp).round().max(0.0) as u32, (rect.height() * ppp).round().max(0.0) as u32);
            self.viewport_px = full;
            self.state.viewport_aspect = vp.x / vp.y;
            let now = Instant::now();

            // Carving: Shift + left drag pushes the clip-box face under the cursor.
            let shift = ctx.input(|i| i.modifiers.shift);
            let local = |pos: egui::Pos2| v2(pos - rect.min);
            if resp.drag_started_by(PointerButton::Primary) && shift {
                let origin = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
                self.clip_drag = origin.and_then(|o| self.state.begin_clip_drag(local(o), vp));
            }
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.clip_drag = None;
            }
            self.clip_hover = match (&self.clip_drag, shift, resp.hover_pos()) {
                (Some(d), _, _) => Some(d.face),
                (None, true, Some(pos)) => self.state.clip_face_at(local(pos), vp),
                _ => self.debug_face,
            };
            if self.clip_hover.is_some() {
                ctx.set_cursor_icon(if self.clip_drag.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
            }

            // Light: with L held, the left button places the light instead of turning the camera.
            // The drag stays a light drag until the button is released.
            let l_down = self.state.volume.is_some() && !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_down(Key::L) && !i.modifiers.command && !i.modifiers.shift);
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.light_drag = false;
            } else if l_down && self.clip_drag.is_none() && resp.is_pointer_button_down_on() {
                self.light_drag = true;
            }
            let place_light = self.light_drag || (l_down && resp.clicked());
            self.light_marker = l_down || self.light_drag;
            if self.light_marker && (resp.hovered() || self.light_drag) {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            }

            // Camera input. The handles of a crop region and the pick tools of the Count screen can
            // take the left button.
            let picking = crop::viewport_input(self, &resp, rect, vp) || analysis::count::viewport_input(self, &resp, rect, vp);
            if picking {
                // The tool used the pointer.
            } else if place_light {
                if let Some(pos) = resp.interact_pointer_pos() {
                    self.state.place_light(panels::overlay::viewport_light_dir(pos, rect), now);
                }
            } else if let Some(drag) = self.clip_drag {
                if let Some(pos) = resp.interact_pointer_pos() {
                    self.state.update_clip_drag(&drag, local(pos), now);
                }
            } else if resp.dragged_by(PointerButton::Primary) && shift {
                // Shift-drag that missed the box: do nothing rather than orbit by surprise.
            } else if resp.dragged_by(PointerButton::Primary) {
                self.state.orbit(v2(resp.drag_delta()), vp, now);
            } else if resp.dragged_by(PointerButton::Secondary) || resp.dragged_by(PointerButton::Middle) {
                self.state.pan(v2(resp.drag_delta()), vp, now);
            }
            if resp.hovered() {
                let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.01
                    && let Some(p) = resp.hover_pos()
                {
                    let factor = (scroll * 0.0025).exp();
                    self.state.zoom_at(factor, v2(p - rect.min), vp, now);
                }
            }
            if resp.double_clicked() && !l_down && !picking {
                if shift {
                    self.state.reset_clip_box();
                } else {
                    self.state.fit_camera();
                }
            }
            if self.state.is_interacting() {
                ctx.request_repaint_after(crate::state::INTERACT_IDLE + Duration::from_millis(20));
            }

            analysis::predict3d::sync_overlay(self);
            crop::sync_view(self);
            self.render_viewport(full);

            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0.0, Color32::BLACK);
            if let Some(g) = &self.gpu
                && let Some(t) = &g.target
            {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(g.shown_uv[0], g.shown_uv[1]));
                painter.image(t.id, rect, uv, Color32::WHITE);
            }
            self.paint_overlays(&painter, rect, vp);
            crop::paint_viewport(self, &painter, rect, vp);
            analysis::count::paint_viewport(self, &painter, rect, vp);
            analysis::predict3d::paint_viewport(self, &painter, rect);
            self.paint_welcome(ui, rect);
            if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                painter.rect_filled(rect, 0.0, Color32::from_black_alpha(160));
                painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Drop to open", egui::FontId::proportional(28.0), Color32::WHITE);
            }
        });
    }

    /// Compact tab strip over the central area.
    fn tab_strip(&mut self, ui: &mut egui::Ui) {
        // The analysis tabs exist only with an open project.
        if !self.analysis.has_project() && matches!(self.tab, Tab::Datasets | Tab::Compare) {
            self.tab = Tab::View3d;
        }
        let mut want = self.tab;
        let tabs: &[Tab] = if self.analysis.has_project() { &[Tab::View3d, Tab::Slice, Tab::Datasets, Tab::Compare] } else { &[Tab::View3d, Tab::Slice] };
        let active_topic = self.tab.info().1;
        egui::Panel::top("tabs").resizable(false).exact_size(30.0).frame(egui::Frame::new().fill(Color32::from_gray(20))).show(ui, |ui| {
            rvox_ui_help::record_rect(ui.ctx(), "region.panel.tabs", ui.max_rect());
            ui.horizontal_centered(|ui| {
                ui.add_space(6.0);
                for &tab in tabs {
                    let (label, topic) = tab.info();
                    let active = self.tab == tab;
                    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(14.0), Color32::WHITE);
                    let size = egui::vec2(galley.size().x + 28.0, 26.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    let resp = tip(resp, topic);
                    let fill = if active {
                        Color32::from_gray(52)
                    } else if resp.hovered() {
                        Color32::from_gray(36)
                    } else {
                        Color32::from_gray(26)
                    };
                    let text = if active { Color32::WHITE } else { Color32::from_gray(150) };
                    ui.painter().rect_filled(rect, egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, fill);
                    if active {
                        let bar = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 3.0), rect.right_bottom());
                        ui.painter().rect_filled(bar, 0.0, Color32::from_rgb(110, 150, 230));
                    }
                    ui.painter().text(rect.center() - egui::vec2(0.0, 1.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(14.0), text);
                    if resp.clicked() {
                        want = tab;
                    }
                    ui.add_space(2.0);
                }
                // One "i" button that follows the active tab.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(8.0);
                    info_button(ui, active_topic);
                });
            });
        });
        self.set_tab(want);
    }

    /// Compute the RGBA image of one slice with the current window and (optionally) colours.
    /// `None` (after telling the user) when it cannot be shown.
    fn build_slice_image(&mut self, ctx: &egui::Context, vol: &Volume, axis: Axis, index: u32) -> Option<egui::ColorImage> {
        let (w, h) = rvox_proc::slice_dims(vol, axis);
        let max_side = ctx.input(|i| i.max_texture_side) as u32;
        if w > max_side || h > max_side {
            self.state.error(format!("The slice is {w}x{h} pixels, larger than the graphics card allows ({max_side})."));
            return None;
        }
        let lut = self.slice.colours.then_some(&self.state.lut);
        match rvox_proc::slice_to_frame(vol, axis, index, self.state.render.window, lut) {
            Ok(f) => Some(egui::ColorImage::from_rgba_unmultiplied([f.width as usize, f.height as usize], &f.rgba)),
            Err(e) => {
                log::warn!("slice image failed: {e}");
                self.state.warn(format!("The slice image could not be computed: {e}"));
                None
            }
        }
    }

    /// Make the slice image match the plane, slice, window and (optionally) colours.
    fn refresh_slice_texture(&mut self, ctx: &egui::Context, vol: &Volume) {
        let key = self.slice.texture_key(self.state.volume_gen(), self.state.render.window, self.state.lut_gen());
        if self.slice_key == Some(key) {
            return;
        }
        self.slice_key = Some(key);
        let slice = self.slice.slice_ref();
        match self.build_slice_image(ctx, vol, slice.axis, slice.index) {
            Some(img) => match &mut self.slice_tex {
                Some(t) => t.set(img, SLICE_TEXTURE_OPTIONS),
                None => self.slice_tex = Some(ctx.load_texture("slice_view", img, SLICE_TEXTURE_OPTIONS)),
            },
            None => self.slice_tex = None,
        }
    }

    /// Orthogonal layout: the same for the pane of plane `axis`. Recomputed only when that
    /// pane's own inputs (volume, slice, window, colours) changed.
    fn refresh_ortho_texture(&mut self, ctx: &egui::Context, vol: &Volume, axis: Axis) {
        let slot = axis_slot(axis);
        let key = self.slice.texture_key_for(axis, self.state.volume_gen(), self.state.render.window, self.state.lut_gen());
        if self.ortho_key[slot] == Some(key) {
            return;
        }
        self.ortho_key[slot] = Some(key);
        match self.build_slice_image(ctx, vol, axis, self.slice.index[slot]) {
            Some(img) => match &mut self.ortho_tex[slot] {
                Some(t) => t.set(img, SLICE_TEXTURE_OPTIONS),
                None => self.ortho_tex[slot] = Some(ctx.load_texture(format!("slice_ortho_{slot}"), img, SLICE_TEXTURE_OPTIONS)),
            },
            None => self.ortho_tex[slot] = None,
        }
    }

    fn central_slice(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let ctx = ui.ctx().clone();
            let rect = ui.available_rect_before_wrap();
            let vol = self.state.volume.clone();
            let Some(v) = vol else {
                self.slice_tex = None;
                self.slice_key = None;
                self.ortho_tex = [None, None, None];
                self.ortho_key = [None; 3];
                ui.painter().rect_filled(rect, 0.0, Color32::from_gray(16));
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "Open a dataset to see its slices.", egui::FontId::proportional(18.0), Color32::GRAY);
                return;
            };
            if self.slice.is_ortho() {
                self.central_ortho(ui, &ctx, &v, rect);
                return;
            }
            self.refresh_slice_texture(&ctx, &v);
            let slice = self.slice.slice_ref();
            analysis::train::prepare_slice(self, &ctx, &v, slice);
            let (w, h) = rvox_proc::slice_dims(&v, slice.axis);
            let frame = rvox_measure::VoxelFrame::from_volume(&v);
            let input = SliceViewInput {
                texture: self.slice_tex.as_ref(),
                slice,
                image_size: [w, h],
                pixel_size_um: frame.pixel_size_um(slice.axis),
                slice_count: rvox_proc::slice_count(&v, slice.axis),
                tool: self.slice.tool,
                measurements: &self.slice.list,
                selected: self.slice.selected,
                wand_preview: None,
            };
            let extras = SliceViewExtras { highlight_label: self.slice.highlight_label.clone(), ..Default::default() };
            let paint = analysis::slice_paint(&self.analysis, slice);
            let out = self.slice.viewer.show_painted(ui, input, extras, paint);
            analysis::train::after_slice(self, &out, &v, slice);
            let before = self.slice.hover_text.clone();
            if let Some((sev, text)) = self.slice.apply_viewer_output(&out, &v, self.state.preview_only) {
                self.state.message(sev, text);
            }
            if before != self.slice.hover_text || out.slice_delta != 0 || out.finished.is_some() {
                ctx.request_repaint();
            }
            if self.state.preview_only {
                ui.painter().text(
                    rect.left_top() + egui::vec2(12.0, 10.0),
                    egui::Align2::LEFT_TOP,
                    if self.state.is_loading() { "Preview (low resolution) - full data loading ... measuring is off" } else { "Preview only (low resolution) - loading stopped. Open the dataset again to measure." },
                    egui::FontId::proportional(14.0),
                    Color32::from_rgb(240, 200, 80),
                );
            }
        });
    }

    /// The orthogonal layout: XY, XZ, YZ and a read-out pane in a 2 x 2 grid, each image in its
    /// own viewer, linked by the crosshair.
    fn central_ortho(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, v: &Volume, rect: egui::Rect) {
        let sp = v.spacing_um();
        let d = v.dims();
        let phys = [d.x as f64 * sp[0], d.y as f64 * sp[1], d.z as f64 * sp[2]];
        let rects = ortho_layout(rect.size(), phys, 4.0);
        ui.painter().rect_filled(rect, 0.0, Color32::from_gray(8));
        let frame = rvox_measure::VoxelFrame::from_volume(v);
        let before_hover = self.slice.hover_text.clone();
        let before_idx = self.slice.index;
        let mut repaint = false;
        self.slice.begin_ortho_frame();
        for (i, axis) in ORTHO_PANES.into_iter().enumerate() {
            let slot = axis_slot(axis);
            self.refresh_ortho_texture(ctx, v, axis);
            let r = rects[i].translate(rect.min.to_vec2());
            let slice = self.slice.slice_of(axis);
            analysis::train::prepare_slice(self, ctx, v, slice);
            let (w, h) = rvox_proc::slice_dims(v, axis);
            let input = SliceViewInput {
                texture: self.ortho_tex[slot].as_ref(),
                slice,
                image_size: [w, h],
                pixel_size_um: frame.pixel_size_um(axis),
                slice_count: rvox_proc::slice_count(v, axis),
                tool: self.slice.tool,
                measurements: &self.slice.list,
                selected: self.slice.selected,
                wand_preview: None,
            };
            let extras = SliceViewExtras { crosshair: self.slice.crosshair.then(|| pane_crosshair(axis, self.slice.index)), accent: Some(plane_color(axis)), highlight_label: self.slice.highlight_label.clone() };
            let viewer = &mut self.slice.ortho_viewers[slot];
            let paint = analysis::slice_paint(&self.analysis, slice);
            let out = ui.scope_builder(egui::UiBuilder::new().id_salt(("ortho_pane", i)).max_rect(r), |ui| viewer.show_painted(ui, input, extras, paint)).inner;
            analysis::train::after_slice(self, &out, v, slice);
            if let Some((sev, text)) = self.slice.apply_pane_output(axis, &out, v, self.state.preview_only) {
                self.state.message(sev, text);
            }
            repaint |= out.slice_delta != 0 || out.finished.is_some() || out.picked.is_some();
        }
        self.slice.end_ortho_frame();
        self.paint_readout(ui, rects[3].translate(rect.min.to_vec2()), v);
        if repaint || before_hover != self.slice.hover_text || before_idx != self.slice.index {
            ctx.request_repaint();
        }
        if self.state.preview_only {
            ui.painter().text(
                rect.left_top() + egui::vec2(12.0, 10.0),
                egui::Align2::LEFT_TOP,
                if self.state.is_loading() { "Preview (low resolution) - full data loading ... measuring is off" } else { "Preview only (low resolution) - loading stopped. Open the dataset again to measure." },
                egui::FontId::proportional(14.0),
                Color32::from_rgb(240, 200, 80),
            );
        }
    }

    /// Bottom-right pane of the orthogonal layout: crosshair position, value and a reminder of the controls.
    fn paint_readout(&self, ui: &egui::Ui, r: egui::Rect, v: &Volume) {
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 0.0, Color32::from_gray(20));
        painter.rect_stroke(r, 0.0, egui::Stroke::new(1.0, Color32::from_gray(48)), egui::StrokeKind::Inside);
        let mut y = r.top() + 10.0;
        let x = r.left() + 12.0;
        painter.text(egui::pos2(x, y), egui::Align2::LEFT_TOP, "Crosshair", egui::FontId::proportional(15.0), Color32::WHITE);
        y += 24.0;
        for (n, line) in readout_lines(v, self.slice.index).iter().enumerate() {
            let color = if n == 0 { Color32::from_gray(200) } else { Color32::from_gray(225) };
            let g = painter.layout(line.clone(), egui::FontId::monospace(13.0), color, (r.width() - 24.0).max(40.0));
            let h = g.size().y;
            painter.galley(egui::pos2(x, y), g, color);
            y += h + 3.0;
        }
        y += 8.0;
        let tip = "Pointer tool: click or drag in a view to move the crosshair. The wheel steps the slice of the view under the pointer.";
        let g = painter.layout(tip.to_string(), egui::FontId::proportional(12.5), Color32::from_gray(150), (r.width() - 24.0).max(40.0));
        // The reminder is shown only when it fits; the numbers above matter more.
        if y + g.size().y <= r.bottom() - 6.0 {
            painter.galley(egui::pos2(x, y), g, Color32::from_gray(150));
        }
    }

    /// Progress of a GPU volume upload in flight, if any.
    fn upload_fraction(&self) -> Option<f32> {
        self.gpu.as_ref().and_then(|g| g.upload.as_ref()).map(|(u, _)| u.fraction())
    }

    fn render_viewport(&mut self, full: (u32, u32)) {
        let Some(gpu) = self.gpu.as_mut() else { return };
        if let Some(v) = self.state.take_upload() {
            // A newer volume replaces any upload still in flight.
            gpu.upload = None;
            match gpu.renderer.begin_upload(&gpu.rs.device, &v) {
                Ok(up) => gpu.upload = Some((up, Instant::now())),
                Err(e) => self.state.error(format!("The volume could not be shown: {e}")),
            }
        }
        if let Some((up, t0)) = gpu.upload.as_mut() {
            // Nothing on screen yet: spend longer per frame to show data sooner.
            let budget = if gpu.renderer.has_volume() { Duration::from_millis(12) } else { Duration::from_millis(40) };
            match gpu.renderer.continue_upload(&gpu.rs.device, &gpu.rs.queue, up, budget) {
                Ok(true) => {
                    log::info!(
                        "volume ({} MB) uploaded to the GPU in {} ms",
                        up.volume().byte_len() >> 20,
                        t0.elapsed().as_millis()
                    );
                    gpu.upload = None;
                    self.state.invalidate_render();
                }
                Ok(false) => {}
                Err(e) => {
                    gpu.upload = None;
                    self.state.error(format!("The volume could not be shown: {e}"));
                }
            }
        }
        if let Some(lut) = self.state.take_lut() {
            gpu.renderer.set_lut(&gpu.rs.device, &gpu.rs.queue, &lut);
        }
        let Some(req) = self.state.render_request(full) else { return };
        if let Err(e) = gpu.ensure_target(full) {
            self.state.message(Severity::Error, e);
            return;
        }
        let Some(t) = &gpu.target else { return };
        let r = gpu.renderer.render(&gpu.rs.device, &gpu.rs.queue, &t.view, req.size, &req.camera, &req.settings);
        match r {
            Ok(()) => {
                gpu.shown_uv = [req.size.0 as f32 / t.size.0 as f32, req.size.1 as f32 / t.size.1 as f32];
            }
            Err(e) => self.state.message(Severity::Error, format!("Rendering failed: {e}")),
        }
    }

    fn paint_overlays(&self, painter: &egui::Painter, rect: egui::Rect, vp: Vec2) {
        let Some(v) = &self.state.volume else { return };
        let s = &self.state.render;
        if s.show_bbox {
            let vpm = self.state.camera.view_proj(vp.x / vp.y);
            panels::paint_bounding_box(painter, rect, vpm, v.world_size(), &s.clip_box, Color32::from_white_alpha(140));
        }
        if s.show_axes {
            panels::paint_axes_gizmo(painter, rect, self.state.camera.rotation);
        }
        if s.show_scale_bar
            && let Some(upp) = self.state.um_per_pixel(vp)
        {
            panels::paint_scale_bar(painter, rect, upp);
        }
        if let Some(face) = self.clip_hover {
            let corners = crate::clipdrag::face_corners(face, &s.clip_box, v.world_size());
            let pts: Vec<egui::Pos2> = corners
                .iter()
                .filter_map(|c| rvox_camera::world_to_screen(&self.state.camera, *c, vp))
                .map(|p| rect.min + egui::vec2(p.x, p.y))
                .collect();
            if pts.len() == 4 {
                let active = self.clip_drag.is_some();
                let fill = Color32::from_rgba_unmultiplied(255, 190, 60, if active { 46 } else { 28 });
                let stroke = egui::Stroke::new(2.0, Color32::from_rgb(255, 190, 60));
                painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
            }
            if self.clip_drag.is_some() {
                let c = s.clip_box.normalized();
                let pos = if face.max_side { c.max[face.axis] } else { c.min[face.axis] };
                let um = pos as f64 * v.physical_size_um()[face.axis];
                let dist = if um >= 1000.0 { format!("{:.2} mm", um / 1000.0) } else { format!("{um:.0} \u{b5}m") };
                painter.text(
                    rect.center_top() + egui::vec2(0.0, 10.0),
                    egui::Align2::CENTER_TOP,
                    format!("Cut {} at {dist} ({:.0}%)", face.label(), pos * 100.0),
                    egui::FontId::proportional(14.0),
                    Color32::from_rgb(255, 190, 60),
                );
            }
        }
        if self.light_marker {
            let seen = panels::light::dir_in_view(s.lighting.light_dir, s.lighting.space, self.state.camera.rotation);
            panels::paint_light_marker(painter, rect, seen, light_note(s.lighting.enabled, s.mode));
        }
        if self.state.preview_only {
            painter.text(
                rect.left_top() + egui::vec2(12.0, 10.0),
                egui::Align2::LEFT_TOP,
                if self.state.is_loading() { "Preview (low resolution) - full data loading ..." } else { "Preview only (low resolution) - loading stopped. Open the dataset again for full resolution." },
                egui::FontId::proportional(14.0),
                Color32::from_rgb(240, 200, 80),
            );
        }
        if !self.state.preview_only
            && let Some(f) = self.upload_fraction()
        {
            painter.text(
                rect.left_top() + egui::vec2(12.0, 10.0),
                egui::Align2::LEFT_TOP,
                format!("Sending full resolution to the graphics card ... {:.0}%", f * 100.0),
                egui::FontId::proportional(14.0),
                Color32::from_rgb(240, 200, 80),
            );
        }
    }

    fn paint_welcome(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        if self.state.volume.is_some() || self.state.is_loading() {
            if self.state.volume.is_none() {
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "Opening dataset ...", egui::FontId::proportional(22.0), Color32::LIGHT_GRAY);
            }
            return;
        }
        let ctx = ui.ctx().clone();
        let inner = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width().min(520.0), rect.height().min(420.0)));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                ui.label(egui::RichText::new("RVox").size(34.0).strong());
                ui.label("Drop a dataset folder, slice file or project here, or:");
                ui.add_space(6.0);
                if ui.button("Open folder...").clicked() {
                    self.open_dialog(&ctx, DialogKind::OpenFolder);
                }
                let recent: Vec<PathBuf> = self.state.settings.recent_files.iter().take(8).cloned().collect();
                if !recent.is_empty() {
                    ui.add_space(10.0);
                    ui.weak("Recent datasets");
                    for p in recent {
                        if ui.link(p.display().to_string()).clicked() {
                            self.state.open_path(&p);
                        }
                    }
                }
            });
        });
    }

    // ----------------------------------------------------------- windows

    fn play_last_export(&mut self) {
        let Some(path) = self.last_export.clone() else { return };
        match crate::player::play_in_browser(&path) {
            Ok(_) => self.state.info(format!("Playing {} in the web browser", path.display())),
            Err(e) => self.state.warn(format!("Could not play the movie: {e}")),
        }
    }

    fn show_last_export(&mut self) {
        let Some(path) = self.last_export.clone() else { return };
        let r = if path.is_dir() { crate::player::open_with_default_app(&path) } else { crate::player::show_in_folder(&path) };
        if let Err(e) = r {
            self.state.warn(format!("Could not open the folder of {}: {e}", path.display()));
        }
    }

    /// Confirmation before the whole volume cache is deleted.
    fn clear_cache_window(&mut self, ctx: &egui::Context) {
        if !self.confirm_clear_cache {
            return;
        }
        let size = self.state.cache_size_text();
        let (mut yes, mut no) = (false, false);
        egui::Window::new("Clear volume cache?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.label(format!("This deletes all cached volumes ({size})."));
            ui.label("Your datasets are not changed. Each dataset loads from its slice files the next time, which takes longer.");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                yes = ui.button("Clear cache").clicked();
                no = ui.button("Cancel").clicked();
            });
        });
        if yes {
            self.state.clear_cache();
        }
        if yes || no {
            self.confirm_clear_cache = false;
        }
    }

    fn export_done_window(&mut self, ctx: &egui::Context) {
        let Some(summary) = self.export_done.clone() else { return };
        let Some(path) = self.last_export.clone() else {
            self.export_done = None;
            return;
        };
        let (mut close, mut play, mut show) = (false, false, false);
        egui::Window::new("Export finished").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.label(&summary);
            let is_file = path.is_file();
            let playable = is_file && crate::player::browser_can_play(&path);
            if is_file && !playable {
                ui.add_space(4.0);
                ui.label("AVI files need a media player. Export as MP4 to watch the movie in a web browser.");
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if playable && tip(ui.button("Play in web browser"), "export.done.play").clicked() {
                    play = true;
                }
                if tip(ui.button("Show in folder"), "export.done.show").clicked() {
                    show = true;
                }
                if tip(ui.button("Close"), "export.done.close").clicked() {
                    close = true;
                }
            });
        });
        if play {
            self.play_last_export();
        }
        if show {
            self.show_last_export();
        }
        if close || play {
            self.export_done = None;
        }
    }

    fn windows(&mut self, ctx: &egui::Context) {
        analysis::windows(self, ctx);
        crop::windows(self, ctx);
        self.export_done_window(ctx);
        self.clear_cache_window(ctx);
        // Error dialog.
        if let Some(msg) = self.state.error_dialog.clone() {
            let mut close = false;
            egui::Window::new("Something went wrong").collapsible(false).resizable(true).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.set_max_width(520.0);
                ui.label(&msg);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if tip(ui.button("OK"), "dialog.error.ok").clicked() {
                        close = true;
                    }
                    if tip(ui.button("Copy message"), "dialog.error.copy").clicked() {
                        ctx.copy_text(msg.clone());
                    }
                    if tip(ui.button("Open log folder"), "dialog.error.log-folder").clicked() {
                        self.open_log_folder();
                    }
                });
            });
            if close {
                self.state.error_dialog = None;
            }
        }
        self.diagnostics_window(ctx);
        self.export_window(ctx);
        self.update_window(ctx);
        if self.show_log {
            egui::Window::new("Log").open(&mut self.show_log).default_size([700.0, 300.0]).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    info_button(ui, "log");
                    if let Some(p) = rvox_session::log_path() {
                        ui.weak(p.display().to_string());
                    }
                });
                egui::ScrollArea::both().stick_to_bottom(true).show(ui, |ui| {
                    for l in rvox_session::recent_log_lines(300) {
                        ui.label(egui::RichText::new(l).monospace().size(11.0));
                    }
                });
            });
        }
        if self.show_about {
            egui::Window::new("About RVox").open(&mut self.show_about).collapsible(false).show(ctx, |ui| {
                ui.label(egui::RichText::new(format!("RVox {}", env!("CARGO_PKG_VERSION"))).strong());
                ui.label("GPU volume viewer for CT slice stacks.");
                ui.label("Priorities: load speed, clear errors, features.");
                if let Some(a) = &self.adapter {
                    ui.label(format!("GPU: {} ({:?})", a.name, a.backend));
                }
            });
        }
        if self.show_help {
            egui::Window::new("Mouse controls").open(&mut self.show_help).collapsible(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    info_button(ui, "help");
                    ui.weak("Keyboard and mouse");
                });
                for (k, v) in [
                    ("Left drag", "orbit"),
                    ("Right or middle drag", "pan"),
                    ("Mouse wheel", "zoom at the cursor"),
                    ("Double-click or F", "fit to window"),
                    ("Shift + left drag on a box face", "push that face in to cut into the volume"),
                    ("Shift + double-click", "undo all cuts"),
                    ("L + left drag", "move the light; a marker shows where it comes from"),
                    ("Handles of a crop region", "square: move a side; round: move the region; ring: turn it (Ctrl: steps of 15 degrees)"),
                    ("Ctrl+O", "open folder"),
                    ("Esc", "cancel loading"),
                    ("Drop folder / file", "open it"),
                    ("Ctrl+1 / Ctrl+2", "3D view / Slice view tab"),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(k).strong());
                        ui.label(v);
                    });
                }
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Slice view tab").strong().size(15.0));
                for (k, v) in [
                    ("Left button", "the active tool: line (press, drag, release), freehand (press and draw), polygon (click corners), magic wand (click a seed)"),
                    ("Polygon", "double-click, Enter or a click on the first corner closes it; Backspace removes the last corner; Esc cancels"),
                    ("Pointer tool", "click a shape to select it; click empty image to deselect; double-click fits the image"),
                    ("Ctrl + wheel, pinch", "zoom at the cursor"),
                    ("Middle or right drag", "pan"),
                    ("Wheel, Up / Down / Left / Right, PageUp / PageDown", "previous / next slice"),
                    ("Labels", "measurements with the same label form one structure (one colour, shared totals and a volume estimate); merge or rename labels in the \"By label\" view of the Measure section"),
                    ("Ortho (XY, XZ, YZ together)", "three planes linked by a crosshair; each view zooms and pans on its own"),
                    ("Ortho, Pointer tool", "click or drag in a view to move the crosshair there (sets the slice of the other two views); click a shape to select it"),
                    ("Ortho, wheel or arrow keys", "step the slice of the view under the cursor (moves its line in the other views)"),
                    ("Ortho, drawing tools", "measure in any view; the shape belongs to that view's slice; starting in another view cancels an unfinished shape"),
                ] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(k).strong());
                        ui.label(v);
                    });
                }
            });
        }
    }

    fn diagnostics_window(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.diag.rx
            && let Ok(t) = rx.try_recv()
        {
            self.diag.text = Some(t);
            self.diag.rx = None;
        }
        if !self.diag.open {
            return;
        }
        let mut open = true;
        let mut refresh = false;
        egui::Window::new("Diagnostics").open(&mut open).default_size([640.0, 420.0]).show(ctx, |ui| {
            match &self.diag.text {
                Some(t) => {
                    ui.horizontal(|ui| {
                        if tip(ui.button("Copy"), "diagnostics.copy").clicked() {
                            ctx.copy_text(t.clone());
                        }
                        if tip(ui.button("Refresh"), "diagnostics.refresh").clicked() {
                            refresh = true;
                        }
                        info_button(ui, "diagnostics");
                    });
                    egui::ScrollArea::both().show(ui, |ui| {
                        ui.label(egui::RichText::new(t).monospace().size(12.0));
                    });
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Collecting information ...");
                        info_button(ui, "diagnostics");
                    });
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
        });
        if refresh {
            self.open_diagnostics();
        }
        self.diag.open = open;
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        if !self.export.open {
            return;
        }
        let mut open = true;
        let mut go: Option<DialogKind> = None;
        let anim_frames = rvox_anim::frame_count(&self.state.anim);
        egui::Window::new("Export").open(&mut open).collapsible(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                tip(ui.selectable_value(&mut self.export.kind, ExportKind::Image, "Image"), "export.kind.image");
                tip(ui.selectable_value(&mut self.export.kind, ExportKind::Movie, "Movie"), "export.kind.movie");
                tip(ui.selectable_value(&mut self.export.kind, ExportKind::Frames, "Image sequence"), "export.kind.frames");
                info_button(ui, "export");
            });
            ui.horizontal(|ui| {
                tip(ui.label("Size"), "export.size");
                tip(ui.add(egui::DragValue::new(&mut self.export.width).range(16..=16384).suffix(" px")), "export.size");
                ui.label("x");
                tip(ui.add(egui::DragValue::new(&mut self.export.height).range(16..=16384).suffix(" px")), "export.size");
            });
            ui.horizontal(|ui| {
                for (w, h) in [(1280, 720), (1920, 1080), (3840, 2160)] {
                    if tip(ui.small_button(format!("{w}x{h}")), "export.preset").clicked() {
                        self.export.width = w;
                        self.export.height = h;
                    }
                }
            });
            if self.export.kind != ExportKind::Image {
                ui.horizontal(|ui| {
                    tip(ui.label("Frames per second"), "export.fps");
                    tip(ui.add(egui::DragValue::new(&mut self.state.anim.fps).range(1.0..=120.0)), "export.fps");
                });
                tip(ui.label(format!("{} frames, {:.1} s", anim_frames, self.state.anim.duration())), "export.frames");
                if anim_frames == 0 {
                    ui.colored_label(Color32::from_rgb(230, 170, 40), "The animation is empty: add keyframes or press Turntable in the timeline.");
                }
            }
            if self.export.kind == ExportKind::Frames {
                let fmt = egui::ComboBox::from_label("Format").selected_text(["PNG", "TIFF", "JPEG"][self.export.seq_format.min(2)]).show_ui(ui, |ui| {
                    for (i, n) in ["PNG", "TIFF", "JPEG"].iter().enumerate() {
                        ui.selectable_value(&mut self.export.seq_format, i, *n);
                    }
                });
                tip(fmt.response, "export.format");
            }
            let jpeg_frames = self.export.kind == ExportKind::Frames && self.export.seq_format == 2;
            if self.export.kind == ExportKind::Movie || jpeg_frames {
                ui.horizontal(|ui| {
                    tip(ui.label(if jpeg_frames { "JPEG quality" } else { "Movie quality" }), "export.quality");
                    tip(ui.add(egui::Slider::new(&mut self.export.jpeg_quality, 40..=100)), "export.quality");
                });
            }
            ui.add_space(4.0);
            let label = match self.export.kind {
                ExportKind::Image => "Choose file and export...",
                ExportKind::Movie => "Choose file and start...",
                ExportKind::Frames => "Choose folder and start...",
            };
            if tip(ui.button(label), "export.go").clicked() {
                go = Some(match self.export.kind {
                    ExportKind::Image => DialogKind::ExportImage,
                    ExportKind::Movie => DialogKind::ExportMovie,
                    ExportKind::Frames => DialogKind::ExportFrames,
                });
            }
            ui.weak("Overlays enabled in the View menu are burned into the output.");
        });
        if let Some(k) = go {
            self.open_dialog(ctx, k);
            open = false;
        }
        self.export.open = open;
    }
}

fn write_volume(v: &Volume, path: &Path, fmt: VolFormat, cancel: &CancelToken, progress: &Progress) -> Result<String, String> {
    let d = v.dims();
    let size = format!("{}x{}x{} voxels, {:?}", d.x, d.y, d.z, v.voxel_type());
    match fmt {
        VolFormat::Nrrd => rvox_formats::write_nrrd(path, v).map(|()| format!("Volume exported to {} ({size})", path.display())),
        VolFormat::Raw => rvox_formats::write_raw(path, v).map(|_| format!("Raw volume exported to {} ({size}, little endian, no header)", path.display())),
        VolFormat::Mhd => rvox_formats::write_mhd(path, v).map(|raw| format!("MetaImage exported to {} + {} ({size})", path.display(), raw.display())),
        VolFormat::TiffStack => {
            let prefix = if v.meta.name.is_empty() { "slice" } else { v.meta.name.as_str() };
            rvox_formats::write_tiff_stack(path, &format!("{prefix}_"), v, cancel, progress)
                .map(|files| format!("{} TIFF slices written to {} ({size})", files.len(), path.display()))
        }
    }
    .map_err(|e| e.to_string())
}

impl eframe::App for RvoxApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        rvox_ui_help::set_forced_hover(&ctx, self.hover.as_deref());
        self.begin_frame(&ctx);
        let mut probe = tour::PanelProbe::new(ui);
        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui));
        probe.note(ui, "region.menu");
        self.status_bar(ui);
        probe.note(ui, "region.status");
        if self.show_timeline && self.tab == Tab::View3d {
            self.timeline_panel(ui);
        }
        probe.note(ui, "region.timeline");
        if self.analysis.has_project() {
            analysis::project::left_panel(self, ui);
        }
        probe.note(ui, "region.project");
        if self.show_side {
            self.side_panel(ui);
        }
        probe.note(ui, "region.side");
        self.tab_strip(ui);
        probe.note(ui, "region.tabs");
        probe.central(ui);
        match self.tab {
            Tab::View3d => self.central(ui),
            Tab::Slice => self.central_slice(ui),
            Tab::Datasets => analysis::project::central(self, ui),
            Tab::Compare => analysis::compare::central(self, ui),
        }
        self.update_tick(&ctx);
        self.windows(&ctx);
        if let Some(topic) = rvox_ui_help::take_manual_request(&ctx) {
            self.open_manual(&topic);
        }
        tour::end_ui(self, &ctx);

        // Keep the frame loop alive only while something is in flight.
        let uploading = self.upload_fraction().is_some();
        if uploading || self.state.is_loading() || self.movie.is_some() || self.task.is_some() || self.dialog.is_some() || self.shot.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if self.state.timeline.playing {
            ctx.request_repaint();
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        tour::hook(self, ctx, raw_input);
    }

    fn on_exit(&mut self) {
        analysis::on_exit(self);
        crop::on_exit(self);
        self.update.shutdown();
        self.state.cancel_load();
        self.cancel_movie();
        if let Some(t) = &self.task {
            t.cancel.cancel();
        }
        self.state.settings.window = self.window;
        self.state.save_settings();
    }
}

/// Start the GUI.
/// The picture for the title bar and the taskbar (`tools/make_icon.py` draws it).
/// The program file gets its icon from `build.rs`.
pub fn window_icon() -> egui::IconData {
    const PNG: &[u8] = include_bytes!("../assets/icon-256.png");
    match image::load_from_memory_with_format(PNG, image::ImageFormat::Png) {
        Ok(img) => {
            let img = img.into_rgba8();
            let (width, height) = img.dimensions();
            egui::IconData { rgba: img.into_raw(), width, height }
        }
        Err(e) => {
            log::warn!("the window icon could not be read: {e}");
            egui::IconData::default()
        }
    }
}

pub fn run(cli: Cli) -> anyhow::Result<()> {
    if let Some(script) = &cli.tour {
        let n = tour::check_file(script).map_err(|e| anyhow!("{e}"))?;
        if cli.tour_check {
            println!("{}: {n} steps, no errors", script.display());
            return Ok(());
        }
    }
    let tour_run = cli.tour.is_some();
    // A tour starts from clean settings and never writes the user's settings file.
    let settings = if tour_run { Settings::default() } else { Settings::load() };
    let backend = cli.backend.unwrap_or(settings.gpu_backend);
    let w = settings.window;
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([w.width.clamp(640.0, 8000.0), w.height.clamp(480.0, 6000.0)])
        .with_min_inner_size([640.0, 420.0])
        .with_title("RVox")
        .with_icon(window_icon())
        .with_drag_and_drop(true);
    if tour_run {
        // Fixed size and place, and no focus stolen from the person at the desk.
        viewport = viewport.with_inner_size([1600.0, 900.0]).with_position([30.0, 30.0]).with_active(false).with_resizable(true);
    } else {
        if let (Some(x), Some(y)) = (w.x, w.y) {
            viewport = viewport.with_position([x, y]);
        }
        if w.maximized {
            viewport = viewport.with_maximized(true);
        }
    }
    let options = eframe::NativeOptions { viewport, wgpu_options: wgpu_configuration(backend), ..Default::default() };
    let cli2 = cli.clone();
    eframe::run_native("RVox", options, Box::new(move |cc| Ok(Box::new(RvoxApp::new(cc, &cli2, settings)))))
        .map_err(|e| anyhow!("the window could not be created: {e}. Run `rvox diagnostics` to check the graphics setup."))?;
    match tour::outcome() {
        Some(Err(msg)) => Err(anyhow!("{msg}")),
        None if tour_run => Err(anyhow!("the window was closed before the tour finished")),
        _ => Ok(()),
    }
}

/// "Label new measurements as" row: a text field, a drop-down of the labels in use and a clear button.
fn new_label_row(ui: &mut egui::Ui, text: &mut String, list: &rvox_measure::MeasureList) {
    ui.horizontal(|ui| {
        tip(ui.label("Label new measurements as"), "measure.new-label");
    });
    ui.horizontal(|ui| {
        let w = 150.0;
        let field_id = ui.make_persistent_id("new_label_field");
        let r = ui.add(egui::TextEdit::singleline(text).id(field_id).desired_width(w).hint_text("none (unlabelled)").char_limit(rvox_measure::MAX_LABEL_CHARS));
        if r.gained_focus() {
            // Like the label fields of the list: select the old name, so that typing replaces it.
            if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), field_id) {
                let end = egui::text::CCursor::new(text.chars().count());
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
                st.store(ui.ctx(), field_id);
            }
        }
        tip(r, "measure.new-label");
        let labels = list.labels();
        ui.add_enabled_ui(!labels.is_empty(), |ui| {
            let pick = egui::ComboBox::from_id_salt("new_label_pick").selected_text("").width(8.0).show_ui(ui, |ui| {
                for l in &labels {
                    let c = list.label_color(l).map(label_color32).unwrap_or(Color32::GRAY);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 2.0, c);
                        if ui.selectable_label(rvox_measure::label_key(text) == rvox_measure::label_key(l), l).clicked() {
                            *text = l.clone();
                        }
                    });
                }
            });
            tip(pick.response, "measure.new-label.pick");
        });
        if tip(ui.add_enabled(!text.is_empty(), egui::Button::new("Clear").small()), "measure.new-label.clear").clicked() {
            text.clear();
        }
    });
}

#[cfg(test)]
mod icon_tests {
    #[test]
    fn window_icon_is_a_square_picture_with_clear_corners() {
        let icon = super::window_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        // The corner is outside the rounded tile; the centre is inside the cube.
        assert_eq!(icon.rgba[3], 0);
        let centre = (128 * 256 + 128) * 4;
        assert_eq!(icon.rgba[centre + 3], 255);
    }
}

#[cfg(test)]
mod light_tests {
    use super::*;

    #[test]
    fn marker_note_says_when_the_light_does_nothing() {
        assert_eq!(light_note(true, RenderMode::Composite), "Light");
        assert_eq!(light_note(true, RenderMode::Isosurface), "Light");
        assert!(light_note(false, RenderMode::Composite).contains("off"));
        for m in [RenderMode::Mip, RenderMode::MinIp, RenderMode::Average] {
            assert!(light_note(true, m).contains("no effect"), "{m:?}");
        }
    }
}
