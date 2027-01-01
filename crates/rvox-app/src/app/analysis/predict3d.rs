//! The prediction of the whole scan in the 3D view, and its export.
//!
//! The classifier of the training screen (trained in this session or loaded from a project)
//! gives every voxel a class, on a click and in a thread. The classes go to the overlay of the
//! renderer, which has room for one overlay: this one or the counted objects.
//!
//! The picture fills while the run goes on: the graphics card of the window reads the scan from
//! the texture that the renderer draws and writes the classes into the overlay texture
//! (`rvox_train::classify_scan`); the window only draws the picture again now and then. The
//! classes go into a label file at the same time, for the export and for the way back from the
//! counted objects.
//!
//! * `predict3d/state.rs` - the rules: which overlay, which classes, current or not.
//! * `predict3d/job.rs` - the work in threads: classification, reading the result in slabs.
//! * `predict3d/export.rs` - the class map and the masks as files.
//! * this file - the state of the screen and the hooks of `app.rs`.
//!
//! `RVOX_PREDICTION_EXPORT=<folder>`: export into this folder without the folder dialog of the
//! system (for tours; a normal start does not need it).

mod export;
mod job;
mod state;

use super::super::RvoxApp;
use super::count;
use egui::Color32;
use export::{ExportSpec, Exported};
use job::{LabelFile, Rule, Slab, Work};
use rvox_core::{CancelToken, ClassDef, Dims, Progress, VoxelBox};
use rvox_render::{OverlayStyle, OverlayTexture};
use rvox_train::{Focus, ScanRun, Show};
use rvox_ui_analysis::{
    ExportAction, ExportState, ExportView, OverlayChoice, PredictionAction, PredictionClassView, PredictionResultView,
    PredictionState, PredictionView, RunView, export_dialog, prediction_panel, size_text,
};
use state::{Chooser, Coverage, Visibility, classes_to_show, clip_text, clip_voxels, is_current, look_at, percent};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Most bytes of labels that one call sends to the graphics card (at least one slice).
const CHUNK_BYTES: usize = 8 << 20;
/// Time that one frame spends on sending labels.
const SEND_BUDGET: Duration = Duration::from_millis(8);
/// Time between two pictures while the prediction fills. Each picture takes time of the
/// graphics card that classifies.
const FILL_LOOK: Duration = Duration::from_millis(500);

/// A classification that runs.
struct Run {
    rx: Receiver<rvox_core::Result<ScanRun>>,
    /// Tiles without a voxel of the mask, as soon as they are counted.
    skipped: Arc<AtomicU32>,
    cancel: CancelToken,
    progress: Progress,
    thread: Option<JoinHandle<()>>,
    /// The overlay that fills. `None`: it could not be made, the classes go to the file only.
    overlay: Option<OverlayTexture>,
    focus: Arc<Focus>,
    /// The time of the last picture, and the tiles that it could show.
    drawn: Option<(Instant, u64)>,
    /// The time of the last frame, and the longest time between two frames before the first tile
    /// was done (the overlay is made then) and after it.
    frame: Instant,
    longest: [Duration; 2],
}

/// A prediction of the loaded volume. It is there from the start of the run that makes it.
#[derive(Clone)]
struct Made {
    file: Arc<LabelFile>,
    dims: Dims,
    spacing_um: [f64; 3],
    step: u32,
    /// The number of the classifier that made it (see `train::Screen::model`).
    model_rev: u64,
    /// The number of the mask that it was made with (see `mask::Screen::rev`), and the mask in
    /// words; empty without one.
    mask_rev: u64,
    mask: String,
    masked: bool,
    /// These are the groups of "Propose classes": `model_rev` is the number of the proposal.
    groups: bool,
    /// The classes of that classifier.
    classes: Vec<ClassDef>,
    /// Name and version of that classifier, when it is a stored one.
    classifier: Option<(String, u32)>,
    /// "Use the neighbours" of the classes.
    neighbours: rvox_core::Neighbours,
    /// The voxels that the user asked for.
    region: VoxelBox,
    /// The voxels that have a class.
    coverage: Coverage,
    /// Where it was made: "the graphics card", "2 graphics cards", "the processor".
    device: String,
    seconds: f32,
    /// Which class a block of a reduced picture takes.
    rank: [u8; 256],
}

/// The labels on their way to the graphics card.
struct Upload {
    rx: Receiver<rvox_core::Result<Slab>>,
    /// The size of the overlay texture in stored texels.
    dims: Dims,
    /// The slab in work.
    slab: Option<Slab>,
    /// The first slice that is not sent yet.
    next_z: u32,
    started: Instant,
    /// The longest time that one frame spent here.
    longest: Duration,
}

struct ExportJob {
    rx: Receiver<rvox_core::Result<Exported>>,
    cancel: CancelToken,
    progress: Progress,
    thread: Option<JoinHandle<()>>,
    started: Instant,
}

/// What the overlay of the renderer holds.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Owner {
    #[default]
    Objects,
    Prediction,
    /// The kept voxels, while the step Mask shows the 3D view.
    Mask,
}

/// What gives the voxels their colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Classifier,
    /// The groups of "Propose classes".
    Groups,
}

/// State of the 3-D prediction.
#[derive(Default)]
pub(in crate::app) struct Screen {
    ui: PredictionState,
    export_ui: ExportState,
    export_open: bool,
    visibility: Visibility,
    chooser: Chooser,
    run: Option<Run>,
    result: Option<Made>,
    owner: Owner,
    upload: Option<Upload>,
    /// The number of the mask that is on the graphics card, or on its way with `upload`, and
    /// whether all of it is there.
    mask_there: Option<(u64, bool)>,
    /// All labels of `result` are on the graphics card.
    on_gpu: bool,
    /// The graphics card refused the labels: not tried again until the user asks.
    failed: bool,
    /// The style that was set last, to draw again only when it changes.
    style: Option<OverlayStyle>,
    export: Option<ExportJob>,
    /// The folder dialog of the export.
    folder: Option<Receiver<Option<PathBuf>>>,
    message: Option<String>,
    /// "Show in 3D" was clicked before the scan was on the graphics card: start when it is.
    wanted: Option<Source>,
    /// Number of temporary label files made.
    runs: u32,
}

impl Screen {
    /// Draw these colours in the 3D view.
    pub(super) fn choose_layer(&mut self, choice: OverlayChoice) {
        self.chooser.choose(choice);
        if choice == OverlayChoice::Prediction {
            self.failed = false;
        }
    }

    /// A whole scan is being classified.
    pub(in crate::app) fn is_running(&self) -> bool {
        self.run.is_some()
    }

    pub(super) fn close_status(&self, warnings: &mut Vec<&'static str>) -> bool {
        if self.is_running() {
            warnings.push("A 3D prediction is still running.");
        }
        let exporting = self.export.is_some() || self.folder.is_some();
        if exporting {
            warnings.push("A prediction export is still in progress.");
        } else if self.result.is_some() {
            warnings.push("The current 3D prediction is temporary. Export it from Analysis if you need to keep a copy.");
        }
        exporting
    }

    /// The whole scan was asked for, not the clip box.
    fn whole(&self) -> bool {
        self.result.as_ref().is_none_or(|m| m.region == VoxelBox::of_dims(m.dims))
    }

    /// The result is that of proposed groups.
    fn is_groups(&self) -> bool {
        self.result.as_ref().is_some_and(|m| m.groups)
    }

    fn layer(&self) -> OverlayChoice {
        self.chooser.layer(self.result.is_some())
    }

    /// Let go of a run that is not wanted any more. Its thread ends by itself; it holds what it
    /// needs.
    fn stop_run(&mut self) {
        if let Some(run) = self.run.take() {
            run.cancel.cancel();
        }
    }

    /// Stop the classification and the sending and forget the result.
    fn drop_result(&mut self) {
        self.wanted = None;
        self.stop_run();
        self.upload = None;
        self.on_gpu = false;
        self.failed = false;
        self.result = None;
        self.export_open = false;
        self.folder = None;
        self.message = None;
    }
}

fn temp_folder() -> PathBuf {
    std::env::temp_dir().join(format!("rvox-predict-{}", std::process::id()))
}

/// The loaded volume changed: the prediction was of the one before. A running export goes on;
/// it has everything that it needs.
pub(super) fn on_volume(app: &mut RvoxApp) {
    let s = &mut app.analysis.predict;
    s.drop_result();
    s.chooser = Chooser::default();
    // The count screen has removed the overlay of the renderer.
    s.owner = Owner::Objects;
    s.mask_there = None;
    s.style = None;
}

/// The renderer holds the loaded scan. It gets it when the 3D view is shown for the first time, so
/// a user who worked on the slices only has to wait a moment. (Without a card: true.)
fn on_card(app: &RvoxApp) -> bool {
    let dims = app.state.volume.as_ref().map(|v| v.dims());
    app.gpu.as_ref().is_none_or(|g| g.upload.is_none() && g.renderer.volume_dims() == dims)
}

/// Why a prediction cannot be made now.
fn why_not(app: &RvoxApp, source: Source) -> Option<&'static str> {
    let classifier = source == Source::Classifier;
    if app.state.volume.is_none() {
        Some("Open a scan first.")
    } else if app.state.preview_only {
        Some("Wait until the scan has loaded completely.")
    } else if !on_card(app) {
        Some("Wait until the scan is on the graphics card.")
    } else if !classifier && app.analysis.train.proposal().is_none() {
        Some("Propose groups first.")
    } else if classifier && app.analysis.train.model().0.is_none() {
        Some("Train a classifier first: paint some voxels of two classes or more on the slices.")
    } else if let Some(why) = app.analysis.train.not_ready().filter(|_| classifier) {
        Some(why)
    } else if app.analysis.batch.is_running() || (count::job::count_running() && app.analysis.predict.run.is_none()) {
        Some("Wait until the count has ended.")
    } else if app.gpu.is_none() {
        Some("The 3D view is not available.")
    } else {
        None
    }
}

/// Give the one overlay of the renderer to the objects or to the prediction. True when it
/// changed hands.
fn hand_over(app: &mut RvoxApp, want: Owner) -> bool {
    let Some(g) = app.gpu.as_mut() else { return false };
    if want == app.analysis.predict.owner {
        return false;
    }
    g.renderer.clear_overlay();
    if app.analysis.predict.owner == Owner::Objects {
        app.analysis.count.release_overlay();
    }
    app.analysis.predict.upload = None;
    app.analysis.predict.on_gpu = false;
    app.analysis.predict.mask_there = None;
    app.analysis.predict.owner = want;
    app.analysis.predict.style = None;
    app.state.invalidate_render();
    true
}

/// What the user looks at, for the order of the tiles.
fn focus_of(app: &RvoxApp, volume: &rvox_core::Volume) -> (VoxelBox, [f32; 3]) {
    let (clip, dims) = (&app.state.render.clip_box, volume.dims());
    (clip_voxels(clip, dims), look_at(&app.state.camera, clip, volume.world_size(), dims))
}

/// Masked labels use the dense class texture shared with the live classifier. Budget
/// the display independently of its full-resolution file, including when it is restored.
fn begin_prediction_overlay(g: &mut super::super::Gpu, dims: Dims, masked: bool) -> rvox_core::Result<()> {
    if masked {
        let free = rvox_render::free_memory(&g.rs.adapter);
        g.renderer.begin_class_preview(&g.rs.device, dims, free)
    } else {
        g.renderer.begin_overlay(&g.rs.device, dims)
    }
}

/// Classify the scan, or the part of it in the clip box, in a thread. The picture fills
/// meanwhile.
fn start(app: &mut RvoxApp, ctx: &egui::Context, source: Source) {
    if why_not(app, source).is_some() || app.analysis.predict.run.is_some() {
        return;
    }
    let Some(volume) = app.state.volume.clone() else { return };
    let mut classifier = None;
    let (mut inside, mask_rev) = (app.analysis.mask.inside(), app.analysis.mask.rev());
    let (rule, model_rev, classes, neighbours, class_rank) = match source {
        Source::Classifier => {
            let (Some(model), rev, _) = app.analysis.train.model() else { return };
            let model = model.clone();
            classifier = app.analysis.classifier.as_ref().filter(|(_, c)| c.same_answers(&model)).map(|(r, _)| (r.name.clone(), r.version));
            let rank = rank_of_classes(&model.classes, app.analysis.classes_of(&model));
            (Rule::Classifier(Box::new(model.clone())), rev, model.classes, model.neighbours, rank)
        }
        Source::Groups => {
            // The mask that the groups were found in, not the one of the training.
            let Some((proposal, mask, rev)) = app.analysis.train.proposal() else { return };
            inside = mask;
            let shares: Vec<f32> = proposal.groups.iter().map(|g| g.share).collect();
            (Rule::Groups(Box::new(proposal)), rev, app.analysis.train.groups_as_classes(), Default::default(), rank_of_groups(&shares))
        }
    };
    let compute = super::compute(app);
    let dims = volume.dims();
    let (clip, near) = focus_of(app, &volume);
    let region = if app.analysis.predict.ui.only_clip { clip } else { VoxelBox::of_dims(dims) };

    // The prediction that is shown now makes room.
    app.analysis.predict.drop_result();
    app.analysis.predict.chooser.prediction_made();
    app.analysis.count.orbit();
    hand_over(app, Owner::Prediction);
    let mask_words = app.analysis.mask.in_words().filter(|_| inside.is_some()).map_or_else(String::new, |(w, _)| w.to_string());
    let Some(g) = app.gpu.as_mut() else { return };
    // The old overlay goes first: a card may not have room for two (one byte for each voxel).
    g.renderer.clear_overlay();
    let _ = g.rs.device.poll(wgpu::PollType::Poll);
    g.renderer.set_overlay_rank(class_rank);
    let masked = inside.is_some();
    let empty = begin_prediction_overlay(g, dims, masked).map(|()| g.renderer.overlay_texture());
    let volume_texture = g.renderer.volume_texture();
    let reduce = g.renderer.overlay_reduction();
    let s = &mut app.analysis.predict;
    s.style = None;
    let overlay = match empty {
        Ok(o) => o,
        Err(e) => {
            // For example a card without room for a second volume.
            log::warn!("the prediction cannot fill the 3D view, it is made as a file only: {e}");
            s.message = Some(format!("The prediction cannot be shown in the 3D view, but you can export it: {e}"));
            s.failed = true;
            None
        }
    };
    let show = overlay.as_ref().map(|o| Show { labels: o.texture().clone(), volume: volume_texture });
    s.runs += 1;
    let path = temp_folder().join(format!("prediction-{}.rvseg", s.runs));
    let made = Made {
        file: Arc::new(LabelFile(path.clone())),
        dims,
        spacing_um: volume.spacing_um(),
        step: volume.meta.decimation.max(1),
        model_rev,
        mask_rev,
        mask: mask_words,
        masked,
        groups: source == Source::Groups,
        classes,
        rank: class_rank,
        classifier,
        neighbours,
        region,
        coverage: Coverage::Stopped(0.0),
        device: String::new(),
        seconds: 0.0,
    };
    let (tx, rx) = channel();
    let cancel = CancelToken::new();
    let progress = Progress::default();
    let focus = Arc::new(Focus::new(clip, near));
    let (stop, report, ctx) = (cancel.clone(), progress.clone(), ctx.clone());
    let file = made.file.clone();
    let skipped = Arc::new(AtomicU32::new(0));
    let work = Work { volume, rule, compute, path, region, inside, skipped: skipped.clone(), show, reduce, focus: focus.clone() };
    let thread = std::thread::spawn(move || {
        // The file is deleted only after this thread has stopped writing it.
        let _file = file;
        let d = work.volume.dims();
        let what = if source == Source::Groups { "proposed groups" } else { "prediction" };
        let job = rvox_session::Job::start(format!("{what} in 3D of a scan of {} x {} x {} voxels", d.x, d.y, d.z));
        let done = job::classify(work, &stop, &report);
        match &done {
            Ok(r) => job.ok(format!("{} voxels, {}", r.voxels, if r.complete { "complete" } else { "not complete" })),
            Err(e) => job.failed(e),
        }
        let _ = tx.send(done);
        ctx.request_repaint();
    });
    s.result = Some(made);
    s.run =
        Some(Run { rx, skipped, cancel, progress, thread: Some(thread), overlay, focus, drawn: None, frame: Instant::now(), longest: [Duration::ZERO; 2] });
}

fn finish_run(app: &mut RvoxApp, run: Run, outcome: rvox_core::Result<ScanRun>) {
    let s = &mut app.analysis.predict;
    let done = match outcome {
        Ok(done) if done.voxels > 0 => done,
        Ok(done) if done.complete => {
            s.drop_result();
            app.state.warn("No voxel of the mask is in this part of the scan: there is nothing to predict.");
            app.state.invalidate_render();
            return;
        }
        Ok(_) => {
            s.drop_result();
            app.state.info("Prediction stopped.");
            app.state.invalidate_render();
            return;
        }
        Err(e) => {
            s.drop_result();
            s.message = Some(format!("The prediction failed: {e}"));
            app.state.error(format!("The prediction failed: {e}"));
            app.state.invalidate_render();
            return;
        }
    };
    let Some(made) = &mut s.result else { return };
    made.coverage = match (done.complete, made.region == VoxelBox::of_dims(made.dims)) {
        (false, _) => Coverage::Stopped((done.voxels as f64 / made.dims.voxels().max(1) as f64) as f32),
        (true, true) => Coverage::Whole,
        (true, false) => Coverage::Box(made.region),
    };
    made.device = match done.cards {
        _ if !done.used_gpu => "the processor".to_string(),
        0 | 1 => "the graphics card".to_string(),
        n => format!("{n} graphics cards"),
    };
    made.seconds = done.seconds;
    let d = made.dims;
    log::info!(
        "prediction of {} of {}x{}x{} voxels ({} tiles skipped) made in {:.1} s on {} ({:.0} million voxels/s); first tile after {:.2} s; {} tiles, \
         {} read from the volume texture, {} of one grey value; longest time between two frames {} ms at the start, {} ms after it",
        done.voxels,
        d.x,
        d.y,
        d.z,
        done.skipped,
        done.seconds,
        made.device,
        done.voxels as f32 / done.seconds.max(1e-3) / 1e6,
        done.first_seconds,
        done.tiles,
        done.from_texture,
        done.even_tiles,
        run.longest[0].as_millis(),
        run.longest[1].as_millis()
    );
    let of = if made.groups { "groups" } else { "prediction" };
    let is = if made.groups { "are" } else { "is" };
    let area = match made.coverage {
        Coverage::Whole if done.mask_voxels.is_some() => "inside the mask",
        Coverage::Whole => "of the whole scan",
        _ => "inside the clip box",
    };
    let text = match &made.coverage {
        Coverage::Stopped(share) => format!("Prediction stopped. Finished tiles cover {} % of the scan.", percent(*share)),
        _ => {
            let mut text = format!("The {of} {area} {is} ready ({:.1} s on {}).", done.seconds, made.device);
            if let Some(kept) = done.mask_voxels {
                let total = made.region.voxels() as f64;
                text.push_str(&format!(
                    " Mask kept {:.1} %. Tiles covered {:.1} % before filter margins.",
                    100.0 * kept as f64 / total, 100.0 * done.voxels as f64 / total
                ));
            }
            text
        }
    };
    let text = match &run.overlay {
        Some(overlay) if overlay.factor() > 1 => format!("{text} {}", preview_reduced_words(overlay.factor(), overlay.budget_limited())),
        _ => text,
    };
    app.state.info(text);
    // The overlay is complete when it is still the prediction's; else the file has the classes.
    s.on_gpu = run.overlay.is_some() && s.owner == Owner::Prediction && app.gpu.as_ref().is_some_and(|g| g.renderer.has_overlay());
    app.state.invalidate_render();
}

/// Once per frame while a run goes on: follow the view, and draw what was added.
fn watch_run(app: &mut RvoxApp) {
    let Some(volume) = app.state.volume.clone() else { return };
    let (first, near) = focus_of(app, &volume);
    let shown = app.shows_volume() && app.analysis.predict.layer() == OverlayChoice::Prediction;
    let Some(run) = &mut app.analysis.predict.run else { return };
    let now = Instant::now();
    let longest = &mut run.longest[usize::from(run.drawn.is_some())];
    *longest = (*longest).max(now - run.frame);
    run.frame = now;
    run.focus.set(first, near);
    let done = run.progress.done();
    let due = match run.drawn {
        None => done > 0,
        Some((at, seen)) => done > seen && now - at >= FILL_LOOK,
    };
    if shown && due {
        run.drawn = Some((now, done));
        app.state.invalidate_render();
    }
}

/// Once per frame.
pub(super) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    if on_card(app)
        && let Some(source) = app.analysis.predict.wanted.take()
    {
        show_source(app, ctx, source);
    }
    if let Some(run) = &app.analysis.predict.run {
        let outcome = match run.rx.try_recv() {
            Ok(o) => Some(o),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(rvox_core::Error::other("the work stopped with an internal error"))),
        };
        if let Some(outcome) = outcome
            && let Some(run) = app.analysis.predict.run.take()
        {
            finish_run(app, run, outcome);
        }
    }
    watch_run(app);

    if let Some(rx) = &app.analysis.predict.folder {
        match rx.try_recv() {
            Ok(folder) => {
                app.analysis.predict.folder = None;
                if let Some(folder) = folder {
                    start_export(app, ctx, folder);
                }
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
            Err(TryRecvError::Disconnected) => app.analysis.predict.folder = None,
        }
    }

    if let Some(job) = &app.analysis.predict.export {
        let outcome = match job.rx.try_recv() {
            Ok(o) => Some(o),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(rvox_core::Error::other("the export stopped with an internal error"))),
        };
        if let Some(outcome) = outcome {
            let seconds = job.started.elapsed().as_secs_f32();
            app.analysis.predict.export = None;
            match outcome {
                Ok(done) => {
                    log::info!("prediction exported: {} files, {} bytes, {seconds:.1} s", done.files, done.bytes);
                    app.state.info(format!(
                        "Prediction exported to {} ({} files, {}).",
                        done.folder.display(),
                        done.files,
                        size_text(done.bytes)
                    ));
                }
                Err(rvox_core::Error::Cancelled) => app.state.info("Export stopped. Its unfinished folder was deleted."),
                Err(e) => app.state.error(format!("The prediction was not exported: {e}")),
            }
        }
    }

    let (rev, objects, pick_tool) = app.analysis.count.watch();
    app.analysis.predict.chooser.watch(rev, objects, pick_tool);
    // Progress bars move, and the labels go to the card a part in each frame.
    let s = &app.analysis.predict;
    let sending = s.run.is_none() && app.shows_volume() && s.layer() == OverlayChoice::Prediction && !s.on_gpu && !s.failed;
    let mask_waits = super::mask::in_3d(app) && s.owner == Owner::Mask && s.mask_there.is_some_and(|(_, all)| !all);
    if sending && !super::mask::in_3d(app) || mask_waits {
        ctx.request_repaint();
    } else if s.run.is_some() {
        // Not more frames than the progress needs: while the window hands a frame to the
        // screen, no thread can give the graphics card work. With a frame at every refresh of
        // the screen, one card did 63 million voxels/s in place of 290.
        ctx.request_repaint_after(Duration::from_millis(100));
    } else if s.export.is_some() {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

/// Send the next part of the labels. An error ends the sending.
fn send(app: &mut RvoxApp) -> Result<(), rvox_core::Error> {
    let s = &mut app.analysis.predict;
    let (Some(made), Some(g)) = (&s.result, app.gpu.as_mut()) else { return Ok(()) };
    let dims = made.dims;
    let begun = Instant::now();
    if s.upload.is_none() {
        // A cancelled upload can still have a partial texture on the card.
        g.renderer.clear_overlay();
        let _ = g.rs.device.poll(wgpu::PollType::Poll);
        g.renderer.set_overlay_rank(made.rank);
        begin_prediction_overlay(g, dims, made.masked)?;
        // The new overlay is empty; it is not shown before it is full.
        s.style = None;
        let reduce = g.renderer.overlay_reduction();
        let rx = job::read_slabs(made.file.0.clone(), dims, reduce);
        let dims = dims.decimated(reduce.factor);
        s.upload = Some(Upload { rx, dims, slab: None, next_z: 0, started: begun, longest: Duration::ZERO });
    }
    let Some(up) = &mut s.upload else { return Ok(()) };
    if pump(up, g, begun)? {
        s.upload = None;
        s.on_gpu = true;
        app.state.invalidate_render();
    }
    Ok(())
}

/// Send the next slabs of labels. True when all are sent.
fn pump(up: &mut Upload, g: &mut super::super::Gpu, begun: Instant) -> Result<bool, rvox_core::Error> {
    // Texture texels: one byte each, including when it stores eight bits of a binary mask.
    let dims = up.dims;
    let slice = dims.slice_len();
    let per_call = (CHUNK_BYTES / slice.max(1)).max(1) as u32;
    while up.next_z < dims.z && begun.elapsed() < SEND_BUDGET {
        if up.slab.is_none() {
            match up.rx.try_recv() {
                Ok(slab) => up.slab = Some(slab?),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Err(rvox_core::Error::other("the prediction could not be read")),
            }
        }
        let Some(slab) = &up.slab else { break };
        let end = slab.z + slab.labels.size[2];
        let n = per_call.min(end - up.next_z);
        let from = (up.next_z - slab.z) as usize * slice;
        let region = VoxelBox::new([0, 0, up.next_z], [dims.x, dims.y, n]);
        g.renderer.write_overlay_reduced(&g.rs.queue, region, &slab.labels.data[from..from + n as usize * slice])?;
        // Lets wgpu free the staging memory of finished parts.
        let _ = g.rs.device.poll(wgpu::PollType::Poll);
        up.next_z += n;
        if up.next_z >= end {
            up.slab = None;
        }
    }
    up.longest = up.longest.max(begun.elapsed());
    if up.next_z >= dims.z {
        log::info!(
            "overlay ({} MB) sent to the GPU in {} ms, longest step on the window thread {} ms",
            dims.voxels() >> 20,
            up.started.elapsed().as_millis(),
            up.longest.as_millis()
        );
        return Ok(true);
    }
    Ok(false)
}

/// The step Mask shows the 3D view: bring the kept voxels to the graphics card, a part in each
/// frame.
fn sync_mask(app: &mut RvoxApp) {
    hand_over(app, Owner::Mask);
    let built = super::mask::for_3d(app);
    let Some(volume) = app.state.volume.as_ref() else { return };
    let dims = volume.dims();
    let color = crate::palette::mask_color(crate::palette::current());
    let s = &mut app.analysis.predict;
    let Some(g) = app.gpu.as_mut() else { return };
    if g.upload.is_some() || g.renderer.volume_dims() != Some(dims) {
        return;
    }
    let mut changed = false;
    let result = (|| {
        let Some(built) = built else {
            // It is made now, or the controls keep nothing.
            if s.mask_there.take().is_some() {
                s.upload = None;
                g.renderer.clear_overlay();
            }
            return Ok(());
        };
        if s.mask_there.map(|m| m.0) != Some(built.serial) {
            s.mask_there = Some((built.serial, false));
            s.upload = None;
            g.renderer.clear_overlay();
            let _ = g.rs.device.poll(wgpu::PollType::Poll);
            let free = rvox_render::free_memory(&g.rs.adapter);
            g.renderer.begin_mask_preview(&g.rs.device, dims, free)?;
            let texture = g.renderer.overlay_texture().expect("mask overlay was created");
            let rx = job::mask_slabs(built.mask.clone(), texture.factor());
            s.upload = Some(Upload { rx, dims: texture.storage_dims(), slab: None, next_z: 0, started: Instant::now(), longest: Duration::ZERO });
        }
        if let Some(up) = &mut s.upload
            && pump(up, g, Instant::now())?
        {
            s.upload = None;
            s.mask_there = Some((built.serial, true));
            changed = true;
        }
        Ok::<(), rvox_core::Error>(())
    })();
    if let Err(e) = result {
        s.upload = None;
        // Not tried again for this mask.
        if let Some(m) = &mut s.mask_there {
            m.1 = true;
        }
        g.renderer.clear_overlay();
        app.state.error(format!("The mask cannot be shown in the 3D view: {e}"));
    }
    let style = OverlayStyle {
        colors: vec![[color.r(), color.g(), color.b(), 255]],
        opacity: 0.8,
        enabled: s.mask_there.is_some_and(|m| m.1) && g.renderer.has_overlay(),
        labelled_only: false,
    };
    g.renderer.set_overlay_style(&g.rs.queue, &style);
    if changed || s.style.as_ref() != Some(&style) {
        s.style = Some(style);
        app.state.invalidate_render();
    }
}

/// Before the 3-D picture is rendered: the overlay of the renderer is brought up to date, with
/// the counted objects or with the prediction.
pub(in crate::app) fn sync_overlay(app: &mut RvoxApp) {
    if super::mask::in_3d(app) {
        sync_mask(app);
        return;
    }
    let layer = app.analysis.predict.layer();
    let want = match layer {
        OverlayChoice::Objects => Owner::Objects,
        OverlayChoice::Prediction => Owner::Prediction,
        // Nothing is shown: keep what is there, so that it comes back at once.
        OverlayChoice::Off if app.analysis.predict.owner == Owner::Mask => Owner::Objects,
        OverlayChoice::Off => app.analysis.predict.owner,
    };
    hand_over(app, want);
    let Some(g) = app.gpu.as_mut() else { return };
    let dims = app.state.volume.as_ref().map(|v| v.dims());
    if dims.is_none() || g.upload.is_some() || g.renderer.volume_dims() != dims {
        return;
    }
    match want {
        Owner::Objects | Owner::Mask => count::sync_overlay(app),
        Owner::Prediction => {
            let s = &app.analysis.predict;
            if let Some(run) = &s.run {
                // The picture shows the overlay that fills, also after the objects had the place.
                if let Some(o) = &run.overlay
                    && !g.renderer.has_overlay()
                    && let Err(e) = g.renderer.use_overlay(&g.rs.device, o.clone())
                {
                    log::warn!("the prediction cannot be shown while it is made: {e}");
                }
            } else if layer == OverlayChoice::Prediction && !s.on_gpu && !s.failed && s.result.is_some() && let Err(e) = send(app) {
                let s = &mut app.analysis.predict;
                (s.upload, s.failed) = (None, true);
                if let Some(g) = app.gpu.as_mut() {
                    g.renderer.clear_overlay();
                }
                app.analysis.predict.message = Some(format!("The prediction cannot be shown in the 3D view: {e}"));
                app.state.error(format!("The prediction cannot be shown in the 3D view: {e}"));
            }
        }
    }
    let style = match want {
        Owner::Objects | Owner::Mask => OverlayStyle { enabled: layer != OverlayChoice::Off, ..count::overlay_style() },
        Owner::Prediction => {
            let classes = shown_classes(app);
            let s = &app.analysis.predict;
            OverlayStyle {
                colors: s.visibility.colors(&classes),
                opacity: s.ui.opacity,
                enabled: layer == OverlayChoice::Prediction && (s.on_gpu || filling(s)),
                labelled_only: s.ui.only_checked,
            }
        }
    };
    let Some(g) = app.gpu.as_mut() else { return };
    // Every frame: the count screen sets its own style when it sends its objects.
    g.renderer.set_overlay_style(&g.rs.queue, &style);
    if app.analysis.predict.style.as_ref() != Some(&style) {
        app.analysis.predict.style = Some(style);
        app.state.invalidate_render();
    }
}

/// The overlay on the graphics card is the one of a run that goes on.
fn filling(s: &Screen) -> bool {
    s.owner == Owner::Prediction && s.run.as_ref().is_some_and(|r| r.overlay.is_some())
}

/// The prediction is current: the classifier (or the proposal) that made it is in force.
fn current(app: &RvoxApp) -> bool {
    if let Some(m) = app.analysis.predict.result.as_ref().filter(|m| m.groups) {
        return app.analysis.train.proposal().is_some_and(|(_, _, rev)| rev == m.model_rev);
    }
    let (model, rev, _) = app.analysis.train.model();
    let mask = app.analysis.mask.rev();
    app.analysis.predict.result.as_ref().is_some_and(|m| m.mask_rev == mask && is_current(m.model_rev, rev, model.is_some()))
}

/// The classes of the prediction with the names and colours of now.
fn shown_classes(app: &RvoxApp) -> Vec<ClassDef> {
    let (_, _, now) = app.analysis.train.model();
    let current = current(app);
    let groups = app.analysis.train.groups_as_classes();
    app.analysis.predict.result.as_ref().map_or_else(Vec::new, |m| classes_to_show(&m.classes, if m.groups { &groups } else { now }, current))
}

fn view(app: &RvoxApp) -> PredictionView {
    let s = &app.analysis.predict;
    let why = why_not(app, Source::Classifier);
    let result = s.result.as_ref().map(|m| {
        let d = m.dims;
        let summary = if s.run.is_some() {
            format!("{} x {} x {} voxels.", d.x, d.y, d.z)
        } else {
            format!("{} x {} x {} voxels, made in {:.1} s on {}.", d.x, d.y, d.z, m.seconds, m.device)
        };
        let summary = if m.mask.is_empty() { summary } else { format!("{summary} Only inside the mask: {}.", m.mask) };
        PredictionResultView {
            current: current(app),
            summary,
            part: m.coverage.text(d),
            unfinished: !m.coverage.is_finished(),
            groups: m.groups,
            classes: shown_classes(app)
                .into_iter()
                .map(|c| PredictionClassView { shown: s.visibility.is_shown(&c.name), name: c.name, color: c.color })
                .collect(),
        }
    });
    let run = if let Some(run) = &s.run {
        let p = &run.progress;
        let what = if s.is_groups() { "group" } else { "class" };
        let label = if s.whole() { format!("Giving every voxel a {what}") } else { format!("Giving the voxels in the clip box a {what}") };
        let skipped = run.skipped.load(Ordering::Relaxed);
        let label = if skipped > 0 { format!("{label} ({})", super::skipped_words(skipped)) } else { label };
        Some(RunView { label, fraction: (p.total() > 0).then(|| p.fraction()) })
    } else {
        s.upload.as_ref().filter(|_| s.owner == Owner::Prediction).map(|up| RunView {
            label: "Sending the classes to the graphics card".into(),
            fraction: Some(up.next_z as f32 / up.dims.z.max(1) as f32),
        })
    };
    let export = s.export.as_ref().map(|j| RunView { label: "Writing the files".into(), fraction: Some(j.progress.fraction()) });
    PredictionView {
        ready: why.is_none(),
        why_not: why.map(str::to_string),
        result,
        run,
        clip: app.state.volume.as_ref().and_then(|v| clip_text(&app.state.render.clip_box, v.dims())),
        layer: s.layer(),
        has_objects: app.analysis.count.watch().1,
        export,
        message: s.message.clone(),
        note: reduced_note(app),
    }
}

/// The line about a reduced picture of the prediction; empty at full resolution.
fn reduced_note(app: &RvoxApp) -> String {
    let shown = app.gpu.as_ref().filter(|g| app.analysis.predict.owner == Owner::Prediction && g.renderer.has_overlay());
    shown.filter(|g| g.renderer.overlay_factor() > 1)
        .map_or_else(String::new, |g| preview_reduced_words(g.renderer.overlay_factor(), g.renderer.overlay_budget_limited()))
}

fn preview_reduced_words(factor: u32, budget_limited: bool) -> String {
    let resolution = super::super::crop::share_text(factor);
    let reason = if budget_limited { " to fit its graphics memory budget" } else { "" };
    format!("The 3D preview has {resolution}{reason}. Counts and exports use the scan's loaded resolution.")
}

/// Which class a block of a reduced picture takes, so that small objects do not vanish: the
/// counted class first, then the other classes, then the specimen, and the background (or air)
/// last. Label `k` is class `k - 1`.
fn rank_of_classes(classes: &[ClassDef], (counted, specimen): (u8, Option<u8>)) -> [u8; 256] {
    let mut rank = [0; 256];
    for (i, class) in classes.iter().enumerate().take(255) {
        rank[i + 1] = if i == usize::from(counted) {
            4
        } else if Some(i) == specimen.map(usize::from) {
            2
        } else if state::background_like(&class.name) {
            1
        } else {
            3
        };
    }
    rank
}

/// The same for proposed groups: the smaller a group, the higher its rank.
fn rank_of_groups(shares: &[f32]) -> [u8; 256] {
    let mut order: Vec<usize> = (0..shares.len().min(255)).collect();
    order.sort_by(|&a, &b| shares[b].total_cmp(&shares[a]));
    let mut rank = [0; 256];
    for (place, group) in order.into_iter().enumerate() {
        rank[group + 1] = place as u8 + 1;
    }
    rank
}

/// The prediction in the step Train, while the picture is the 3D view.
pub(super) fn panel(app: &mut RvoxApp, ui: &mut egui::Ui) {
    if let Some(w) = &app.analysis.train.grey.warning {
        rvox_ui_analysis::common::grey_warning(ui, w);
    }
    let view = view(app);
    let action = prediction_panel(ui, &view, &mut app.analysis.predict.ui);
    let Some(action) = action else { return };
    let ctx = ui.ctx().clone();
    ctx.request_repaint();
    match action {
        PredictionAction::Run => start(app, &ctx, Source::Classifier),
        PredictionAction::Cancel => {
            let s = &mut app.analysis.predict;
            if let Some(run) = &s.run {
                run.cancel.cancel();
            } else {
                // The sending: what was made is kept and can be shown later.
                s.upload = None;
                s.on_gpu = false;
                s.chooser.choose(OverlayChoice::Off);
                app.analysis.count.orbit();
            }
        }
        PredictionAction::Choose(choice) => {
            let s = &mut app.analysis.predict;
            s.chooser.choose(choice);
            if choice == OverlayChoice::Prediction {
                s.failed = false;
            }
            if choice != OverlayChoice::Objects {
                app.analysis.count.orbit();
            }
        }
        PredictionAction::SetShown(i, shown) => {
            if let Some(class) = shown_classes(app).get(i) {
                app.analysis.predict.visibility.set(&class.name, shown);
            }
        }
        PredictionAction::Export => app.analysis.predict.export_open = true,
        PredictionAction::CancelExport => {
            if let Some(job) = &app.analysis.predict.export {
                job.cancel.cancel();
            }
        }
    }
}

/// "Show in 3D": show the prediction, and make it when there is none of the classifier in force.
pub(super) fn show(app: &mut RvoxApp, ctx: &egui::Context) {
    show_source(app, ctx, Source::Classifier);
}

/// The same for the groups of "Propose classes".
pub(super) fn show_groups(app: &mut RvoxApp, ctx: &egui::Context) {
    show_source(app, ctx, Source::Groups);
}

fn show_source(app: &mut RvoxApp, ctx: &egui::Context, source: Source) {
    if app.analysis.predict.run.is_some() {
        return;
    }
    if current(app) && app.analysis.predict.is_groups() == (source == Source::Groups) {
        app.analysis.predict.choose_layer(OverlayChoice::Prediction);
    } else if why_not(app, source).is_none() {
        start(app, ctx, source);
    } else {
        // The scan goes to the card now that the 3D view shows: start when it is there.
        app.analysis.predict.wanted = (!on_card(app)).then_some(source);
    }
}

/// The export window.
pub(super) fn windows(app: &mut RvoxApp, ctx: &egui::Context) {
    if !app.analysis.predict.export_open {
        return;
    }
    let current = current(app);
    let Some(m) = &app.analysis.predict.result else {
        app.analysis.predict.export_open = false;
        return;
    };
    let view = ExportView { size: m.dims.as_array(), voxel_um: m.spacing_um, step: m.step, current, part: m.coverage.text(m.dims), classes: m.classes.len() as u32 };
    match export_dialog(ctx, &view, &mut app.analysis.predict.export_ui) {
        Some(ExportAction::Close) => app.analysis.predict.export_open = false,
        Some(ExportAction::Export) => {
            app.analysis.predict.export_open = false;
            choose_folder(app, ctx);
        }
        None => {}
    }
}

/// Ask for the folder of the export, in a thread.
fn choose_folder(app: &mut RvoxApp, ctx: &egui::Context) {
    if let Some(folder) = std::env::var_os("RVOX_PREDICTION_EXPORT").filter(|v| !v.is_empty()) {
        start_export(app, ctx, PathBuf::from(folder));
        return;
    }
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let dialog = rfd::FileDialog::new().set_title("Choose a folder for the exported prediction");
        let chosen = dialog.pick_folder();
        crate::app::run_log::dialog_path("Folder for the prediction", chosen.as_deref());
        let _ = tx.send(chosen);
        ctx.request_repaint();
    });
    app.analysis.predict.folder = Some(rx);
}

fn start_export(app: &mut RvoxApp, ctx: &egui::Context, folder: PathBuf) {
    if app.analysis.predict.export.is_some() {
        app.state.warn("An export of a prediction is already running.");
        return;
    }
    let current = current(app);
    let classes = shown_classes(app);
    let s = &mut app.analysis.predict;
    let Some(made) = s.result.clone().filter(|m| s.run.is_none() && m.coverage.is_finished() && !m.groups) else {
        app.state.warn("This prediction is not complete, so it cannot be exported. Make it again.");
        return;
    };
    let spec = ExportSpec {
        labels: made.file.0.clone(),
        folder,
        what: s.export_ui.clone(),
        dims: made.dims,
        spacing_um: made.spacing_um,
        step: made.step,
        classes,
        classifier: made.classifier.clone(),
        neighbours: made.neighbours,
        current,
        region: (made.coverage != Coverage::Whole).then_some(made.region),
    };
    let (tx, rx) = channel();
    let cancel = CancelToken::new();
    let progress = Progress::default();
    let (stop, report, ctx) = (cancel.clone(), progress.clone(), ctx.clone());
    let job = rvox_session::Job::start(format!("export the prediction to {}", spec.folder.display()));
    let thread = std::thread::spawn(move || {
        // The label file stays until the export has read it, also when a new scan is opened.
        let _file = made.file;
        let done = export::export(&spec, &stop, &report);
        job.result(&done);
        let _ = tx.send(done);
        ctx.request_repaint();
    });
    s.export = Some(ExportJob { rx, cancel, progress, thread: Some(thread), started: Instant::now() });
}

/// What the colours in the 3-D picture mean, when they are those of the prediction, and which
/// of the two overlays is drawn when both could be.
pub(in crate::app) fn paint_viewport(app: &RvoxApp, painter: &egui::Painter, rect: egui::Rect) {
    if super::mask::in_3d(app) {
        let (mut colored, mut words) = super::mask::legend(app);
        if let Some(up) = app.analysis.predict.upload.as_ref().filter(|_| colored) {
            colored = false;
            words = format!("Sending the mask to the graphics card: {} %", percent(up.next_z as f32 / up.dims.z.max(1) as f32));
        } else if colored && let Some(g) = app.gpu.as_ref().filter(|g| g.renderer.overlay_factor() > 1) {
            words = format!("{words} {}", preview_reduced_words(g.renderer.overlay_factor(), g.renderer.overlay_budget_limited()));
        }
        let c = crate::palette::mask_color(crate::palette::current());
        paint_legend(painter, rect, vec![(colored.then_some([c.r(), c.g(), c.b()]), words, Color32::WHITE)]);
        return;
    }
    let s = &app.analysis.predict;
    if s.result.is_none() {
        return;
    }
    let mut lines: Vec<(Option<[u8; 3]>, String, Color32)> = Vec::new();
    let amber = crate::palette::WARN;
    match s.layer() {
        OverlayChoice::Off => return,
        OverlayChoice::Objects => {
            if !app.analysis.count.watch().1 {
                return;
            }
            lines.push((None, "Colours: counted objects".into(), Color32::WHITE));
        }
        OverlayChoice::Prediction => {
            if let Some(run) = &s.run {
                if !filling(s) {
                    return;
                }
                let of = if s.whole() { "scan" } else { "clip box" };
                lines.push((None, format!("{}: {} % of the {of}", if s.is_groups() { "Groups" } else { "Prediction" }, percent(run.progress.fraction())), Color32::WHITE));
            } else if !s.on_gpu {
                return;
            } else {
                lines.push((None, if s.is_groups() { "Colours: proposed groups" } else { "Colours: prediction" }.into(), Color32::WHITE));
                match s.result.as_ref().map(|m| m.coverage) {
                    Some(Coverage::Box(_)) => lines.push((None, "Only the voxels of one box have a class".into(), amber)),
                    Some(Coverage::Stopped(share)) => {
                        lines.push((None, format!("Finished tiles cover {} % of the scan", percent(share)), amber));
                    }
                    _ => {}
                }
            }
            if !current(app) {
                let why = if s.is_groups() { "Not current: the proposed groups changed" } else { "Not current: the classifier or the mask changed" };
                lines.push((None, why.into(), amber));
            }
            let classes = shown_classes(app);
            let shown: Vec<&ClassDef> = classes.iter().filter(|c| s.visibility.is_shown(&c.name)).collect();
            if s.ui.only_checked {
                lines.push((None, "Other voxels are left out".into(), Color32::WHITE));
            }
            if shown.is_empty() {
                lines.push((None, "All classes are hidden".into(), Color32::WHITE));
            }
            lines.extend(shown.into_iter().map(|c| (Some(c.color), c.name.clone(), Color32::WHITE)));
        }
    }
    paint_legend(painter, rect, lines);
}

/// Lines with a colour square, or in the warning colour with its sign, at the top left.
fn paint_legend(painter: &egui::Painter, rect: egui::Rect, lines: Vec<(Option<[u8; 3]>, String, Color32)>) {
    let amber = crate::palette::WARN;
    let font = egui::FontId::proportional(14.0);
    let galleys: Vec<_> = lines
        .into_iter()
        .map(|(swatch, text, colour)| (swatch, painter.layout_no_wrap(text, font.clone(), colour), colour))
        .collect();
    let width = galleys.iter().map(|(sw, g, colour)| g.size().x + if sw.is_some() || *colour == amber { 18.0 } else { 0.0 }).fold(0.0, f32::max);
    let height: f32 = galleys.iter().map(|(_, g, _)| g.size().y + 3.0).sum();
    // Below the line that the pick tools write at the top.
    let top_left = rect.left_top() + egui::vec2(12.0, 40.0);
    painter.rect_filled(egui::Rect::from_min_size(top_left, egui::vec2(width, height)).expand(7.0), 4.0, Color32::from_black_alpha(180));
    let mut y = top_left.y;
    for (swatch, galley, colour) in galleys {
        let mut x = top_left.x;
        let h = galley.size().y;
        if let Some(c) = swatch {
            let square = egui::Rect::from_center_size(egui::pos2(x + 6.0, y + h / 2.0), egui::vec2(11.0, 11.0));
            painter.rect_filled(square, 2.0, Color32::from_rgb(c[0], c[1], c[2]));
            x += 18.0;
        } else if colour == amber {
            // A warning has its sign, not only its colour.
            let place = egui::Rect::from_center_size(egui::pos2(x + 6.5, y + h / 2.0), egui::vec2(13.0, 13.0));
            rvox_ui_help::paint_warn_sign(painter, place, amber);
            x += 18.0;
        }
        painter.galley(egui::pos2(x, y), galley, colour);
        y += h + 3.0;
    }
}

/// The program closes: stop the work, delete the unfinished export and the temporary files.
pub(super) fn on_exit(app: &mut RvoxApp) {
    let s = &mut app.analysis.predict;
    if let Some(job) = &mut s.export {
        job.cancel.cancel();
        if let Some(t) = job.thread.take() {
            let _ = t.join();
        }
    }
    s.export = None;
    let run = s.run.as_mut().and_then(|r| {
        r.cancel.cancel();
        r.thread.take()
    });
    if let Some(t) = run {
        let _ = t.join();
    }
    s.drop_result();
    let _ = std::fs::remove_dir_all(temp_folder());
}
