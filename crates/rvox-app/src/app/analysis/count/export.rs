//! "Export object volume": a volume in which each voxel holds the id of its object (0 = none),
//! with the object table that says what each id is. The files follow the export of the
//! prediction (see `predict3d/export.rs`):
//!
//! ```text
//! objects-volume/
//!   id-map/slice_0000.tif ...   the object id of each voxel, 16 or 32 bits
//!   objects.csv                 one row per object: id, class, state, measurements, limits
//!   objects-info.json           written last: the size, the voxel size, what made the count
//! ```
//!
//! With NRRD the folder holds `id-map.nrrd` instead. The voxels have 16 bits when the largest
//! id is 65535 or less, else 32 bits. While the export runs the folder has the file
//! `EXPORT-NOT-COMPLETE.txt`; a cancelled or failed export deletes its folder.
//!
//! The voxels of picked objects are those of the picker. The voxels of a classifier count are
//! found again from its class file with the settings of the count, so that the volume holds
//! exactly the objects of the table (also the split of touching ones).
//!
//! `RVOX_OBJECTS_EXPORT=<folder>`: export into this folder without the folder dialog of the
//! system (for tours; a normal start does not need it).

use super::super::export_folder::{Unfinished, check_space, free_bytes};
use super::{CountSettings, Method, RvoxApp, Shown, repaint_soon, settings_of_table};
use rvox_core::{CancelToken, Error, ObjectRecord, Progress, Result, Volume};
use rvox_count::{Runs, object_voxels, region_runs};
use rvox_ui_analysis::{
    ExportFormat, ObjectsExportAction, ObjectsExportState, ObjectsExportView, RunView, objects_export_bytes,
    objects_export_dialog, size_text,
};
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread::JoinHandle;

/// The folder that an export makes; "-2", "-3" and so on when it is taken.
const FOLDER: &str = "objects-volume";
const INFO_FILE: &str = "objects-info.json";
const TABLE_FILE: &str = "objects.csv";
/// Most voxels of one slab that is painted at once (4 bytes each; at least one slice).
const SLAB_VOXELS: usize = 1 << 24;

/// Where the voxels of the objects come from.
enum Voxels {
    /// Picked objects: their runs, in the order of the table.
    Picks(Vec<Runs>),
    /// A classifier count: the object step runs again on its classes.
    Labels { path: PathBuf, settings: CountSettings },
}

/// What an export writes.
struct Spec {
    /// The folder that the user chose.
    folder: PathBuf,
    format: ExportFormat,
    volume: Volume,
    objects: Vec<ObjectRecord>,
    /// The object table as CSV text.
    table: String,
    /// The limits that made the classes, as (name, value).
    limits: Vec<(&'static str, String)>,
    counted_by: String,
    voxels: Voxels,
}

/// What an export wrote.
#[derive(Debug)]
struct Exported {
    folder: PathBuf,
    bits: u32,
    /// Image or volume files.
    files: usize,
    bytes: u64,
}

/// The progress of the two steps: finding the voxels, writing the files.
#[derive(Clone, Default)]
struct Steps {
    find: Progress,
    write: Progress,
    writing: Arc<AtomicBool>,
}

struct Job {
    rx: Receiver<Result<Exported>>,
    cancel: CancelToken,
    steps: Steps,
    thread: Option<JoinHandle<()>>,
}

/// The state of the export on the counting screen.
#[derive(Default)]
pub(super) struct State {
    open: bool,
    ui: ObjectsExportState,
    job: Option<Job>,
    /// The folder dialog.
    folder: Option<Receiver<Option<PathBuf>>>,
}

impl State {
    pub(super) fn busy(&self) -> bool {
        self.job.is_some() || self.folder.is_some()
    }

    /// The loaded data goes away: stop the export (its unfinished folder is deleted).
    pub(super) fn stop(&mut self) {
        if let Some(job) = &self.job {
            job.cancel.cancel();
        }
        self.open = false;
        self.folder = None;
    }
}

/// 16 bits when every id fits into them, else 32.
fn bits_for(objects: &[ObjectRecord]) -> u32 {
    if objects.iter().map(|o| o.id).max().unwrap_or(0) > u32::from(u16::MAX) { 32 } else { 16 }
}

/// Why the objects of the table that is shown cannot be written as a volume now.
pub(super) fn why_not(app: &RvoxApp) -> Option<&'static str> {
    let s = &app.analysis.count;
    s.table()?;
    match s.shown {
        Shown::Picks if s.picking.is_some() => Some("Wait until the picking has ended."),
        Shown::Picks => None,
        Shown::Other => match &s.other {
            Some(o) if matches!(o.method, Some(Method::Picks)) => {
                Some("No object volume: a stored picked result keeps no voxels. Pick the objects again to export them.")
            }
            Some(o) if o.labels.is_none() => Some("No object volume: the classes of this count are not on the disk. Count again."),
            Some(_) if app.analysis.settings.is_none() => Some("No object volume: the settings of this count are not known. Count again."),
            _ => None,
        },
    }
}

/// The voxels of the objects of the table that is shown.
fn voxels(app: &RvoxApp) -> Option<Voxels> {
    let s = &app.analysis.count;
    let table = s.table()?;
    match s.shown {
        Shown::Picks => {
            // Object `id` is region `id - 1` of the list "picked, then found".
            let regions: Vec<_> = s.picker.picked().iter().chain(s.picker.found()).collect();
            let runs = table.objects().iter().map(|o| regions.get((o.id as usize).wrapping_sub(1)).map(|r| region_runs(r)));
            runs.collect::<Option<Vec<_>>>().map(Voxels::Picks)
        }
        Shown::Other => {
            let o = s.other.as_ref()?;
            let mut settings = app.analysis.settings?;
            settings.particle_class = o.particle.checked_sub(1)?;
            settings.specimen_class = settings.specimen_class.filter(|&c| c != settings.particle_class);
            Some(Voxels::Labels { path: o.labels.clone()?, settings })
        }
    }
}

fn spec(app: &RvoxApp, folder: PathBuf, format: ExportFormat) -> Option<Spec> {
    if why_not(app).is_some() {
        return None;
    }
    let s = &app.analysis.count;
    let objects = s.table()?.objects().to_vec();
    let limits = settings_of_table(app).map(|s| s.limit_columns()).unwrap_or_default();
    let counted_by = match (s.shown, &s.other) {
        (Shown::Other, Some(o)) => match &o.method {
            Some(Method::Classifier(c)) => format!("classifier {} v{}", c.name, c.version),
            Some(Method::Mask) => rvox_project::MASK_NAME.to_string(),
            _ => "a classifier that is not saved".to_string(),
        },
        _ => "picked by hand".to_string(),
    };
    Some(Spec {
        folder,
        format,
        volume: app.state.volume.clone()?,
        table: rvox_objects::objects_to_csv_with(&objects, &limits),
        objects,
        limits,
        counted_by,
        voxels: voxels(app)?,
    })
}

/// One run of an object: slice, row, first voxel, voxel after the last, id.
type Painted = [u32; 5];

/// Set the voxels of `slab` (the slices from `z0` on) from the runs, sorted by slice.
fn paint(slab: &mut [u32], nx: usize, ny: usize, z0: u32, runs: &[Painted]) {
    slab.fill(0);
    let depth = (slab.len() / (nx * ny).max(1)) as u32;
    let first = runs.partition_point(|r| r[0] < z0);
    for &[z, y, from, to, id] in runs[first..].iter().take_while(|r| r[0] < z0 + depth) {
        let row = nx * (y as usize + ny * (z - z0) as usize);
        slab[row + from as usize..row + to as usize].fill(id);
    }
}

/// The contents of the info file. It holds no folder of this computer and no user name.
fn info(spec: &Spec, bits: u32) -> serde_json::Value {
    let limits: serde_json::Map<String, serde_json::Value> =
        spec.limits.iter().map(|(n, v)| ((*n).to_string(), serde_json::Value::String(v.clone()))).collect();
    serde_json::json!({
        "program": "RVox",
        "program_version": env!("CARGO_PKG_VERSION"),
        "counted_by": spec.counted_by,
        "objects": spec.objects.len(),
        "size_voxels_xyz": spec.volume.dims().as_array(),
        "voxel_size_um_xyz": spec.volume.spacing_um(),
        "decimation_step": spec.volume.meta.decimation.max(1),
        "resolution": "The size and the voxel size are those of the volume as it was loaded. With a decimation step above 1, one voxel here stands for that many voxels of the stored scan on each axis.",
        "slice_numbering": "TIFF files are XY slices numbered from 0, as in the program.",
        "volume": match spec.format { ExportFormat::TiffSlices => "id-map", ExportFormat::Nrrd => "id-map.nrrd" },
        "bits_per_voxel": bits,
        "values": "the id of the object of the voxel, 0 = no object",
        "table": TABLE_FILE,
        "table_note": "The column id is the value in the volume. Rejected objects, debris and elongated objects have their voxels too: the columns class and state say what counts.",
        "limits": limits,
    })
}

/// Write the files of `spec`. After an error or a cancel nothing of this export is left.
fn export(spec: Spec, cancel: &CancelToken, steps: &Steps) -> Result<Exported> {
    cancel.check()?;
    let dims = spec.volume.dims();
    let bits = bits_for(&spec.objects);
    let need = objects_export_bytes(dims.as_array(), bits);
    check_space(need, free_bytes(&spec.folder))?;
    let found = match &spec.voxels {
        Voxels::Picks(runs) => runs.clone(),
        Voxels::Labels { path, settings } => {
            object_voxels(path, &spec.volume, settings, &spec.objects, cancel, Some(&steps.find))?
        }
    };
    let mut runs: Vec<Painted> = Vec::new();
    for (o, list) in spec.objects.iter().zip(&found) {
        for &[z, y, from, to] in list {
            if z >= dims.z || y >= dims.y || to > dims.x || from > to {
                return Err(Error::invalid("an object does not fit the loaded volume"));
            }
            runs.push([z, y, from, to, o.id]);
        }
    }
    drop(found);
    runs.sort_unstable();
    steps.write.set_total(u64::from(dims.z));
    steps.writing.store(true, Ordering::Relaxed);

    let unfinished = Unfinished::create(&spec.folder, FOLDER)?;
    let root = unfinished.path();
    enum Target {
        Slices(PathBuf),
        Volume(PathBuf, File),
    }
    let mut target = match spec.format {
        ExportFormat::TiffSlices => {
            let folder = root.join("id-map");
            std::fs::create_dir(&folder).map_err(|e| Error::io(&folder, e))?;
            Target::Slices(folder)
        }
        ExportFormat::Nrrd => {
            let path = root.join("id-map.nrrd");
            let make = if bits == 16 { rvox_formats::create_nrrd_u16 } else { rvox_formats::create_nrrd_u32 };
            let file = make(&path, dims, spec.volume.spacing_um())?;
            Target::Volume(path, file)
        }
    };
    let slice = dims.slice_len();
    let depth = (SLAB_VOXELS / slice.max(1)).clamp(1, 64) as u32;
    let mut slab = Vec::new();
    let mut z0 = 0;
    while z0 < dims.z {
        cancel.check()?;
        let n = depth.min(dims.z - z0);
        slab.resize(slice * n as usize, 0u32);
        paint(&mut slab, dims.x as usize, dims.y as usize, z0, &runs);
        for (i, voxels) in slab.chunks_exact(slice).enumerate() {
            cancel.check()?;
            // Ids of a 16-bit export are at most 65535 (see `bits_for`).
            let narrow = || voxels.iter().map(|&v| v as u16).collect::<Vec<u16>>();
            match &mut target {
                Target::Slices(folder) => {
                    let path = folder.join(format!("slice_{:04}.tif", z0 as usize + i));
                    if bits == 16 {
                        rvox_formats::write_tiff_gray16(&path, dims.x, dims.y, &narrow())?;
                    } else {
                        rvox_formats::write_tiff_gray32(&path, dims.x, dims.y, voxels)?;
                    }
                }
                Target::Volume(path, file) => {
                    let bytes: Vec<u8> = if bits == 16 {
                        narrow().iter().flat_map(|v| v.to_le_bytes()).collect()
                    } else {
                        voxels.iter().flat_map(|v| v.to_le_bytes()).collect()
                    };
                    file.write_all(&bytes).map_err(|e| Error::io(path.as_path(), e))?;
                }
            }
            steps.write.add(1);
        }
        z0 += n;
    }
    // The files are closed before the folder is declared complete.
    drop(target);
    cancel.check()?;
    let table = root.join(TABLE_FILE);
    std::fs::write(&table, &spec.table).map_err(|e| Error::io(&table, e))?;
    let path = root.join(INFO_FILE);
    let text = serde_json::to_string_pretty(&info(&spec, bits)).map_err(|e| Error::other(e.to_string()))?;
    std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
    let folder = unfinished.keep()?;
    let files = match spec.format {
        ExportFormat::TiffSlices => dims.z as usize,
        ExportFormat::Nrrd => 1,
    };
    Ok(Exported { folder, bits, files, bytes: need })
}

// ------------------------------------------------------------- on the screen

/// "Export object volume..." was clicked.
pub(super) fn open(app: &mut RvoxApp) {
    if app.analysis.count.volume_export.busy() {
        app.state.warn("An export of the object volume is already running.");
        return;
    }
    app.analysis.count.volume_export.open = true;
}

/// The progress row, while an export runs.
pub(super) fn run_view(app: &RvoxApp) -> Option<RunView> {
    let job = app.analysis.count.volume_export.job.as_ref()?;
    let writing = job.steps.writing.load(Ordering::Relaxed);
    let (label, p) = if writing {
        ("Writing the object volume", &job.steps.write)
    } else {
        ("Finding the voxels of the objects", &job.steps.find)
    };
    Some(RunView { label: label.to_string(), fraction: (p.total() > 0).then(|| p.fraction()) })
}

pub(super) fn cancel(app: &mut RvoxApp) {
    if let Some(job) = &app.analysis.count.volume_export.job {
        job.cancel.cancel();
    }
}

pub(super) fn windows(app: &mut RvoxApp, ctx: &egui::Context) {
    if !app.analysis.count.volume_export.open {
        return;
    }
    let view = match (&app.state.volume, app.analysis.count.table()) {
        (Some(v), Some(t)) if why_not(app).is_none() => ObjectsExportView {
            size: v.dims().as_array(),
            voxel_um: v.spacing_um(),
            step: v.meta.decimation.max(1),
            objects: u32::try_from(t.objects().len()).unwrap_or(u32::MAX),
            bits: bits_for(t.objects()),
        },
        _ => {
            app.analysis.count.volume_export.open = false;
            return;
        }
    };
    match objects_export_dialog(ctx, &view, &mut app.analysis.count.volume_export.ui) {
        Some(ObjectsExportAction::Close) => app.analysis.count.volume_export.open = false,
        Some(ObjectsExportAction::Export) => {
            app.analysis.count.volume_export.open = false;
            choose_folder(app, ctx);
        }
        None => {}
    }
}

/// Ask for the folder, in a thread.
fn choose_folder(app: &mut RvoxApp, ctx: &egui::Context) {
    if let Some(folder) = std::env::var_os("RVOX_OBJECTS_EXPORT").filter(|v| !v.is_empty()) {
        start(app, ctx, PathBuf::from(folder));
        return;
    }
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let dialog = rfd::FileDialog::new().set_title("Choose a folder for the object volume");
        let chosen = dialog.pick_folder();
        crate::app::run_log::dialog_path("Folder for the object volume", chosen.as_deref());
        let _ = tx.send(chosen);
        ctx.request_repaint();
    });
    app.analysis.count.volume_export.folder = Some(rx);
}

fn start(app: &mut RvoxApp, ctx: &egui::Context, folder: PathBuf) {
    let format = app.analysis.count.volume_export.ui.format;
    let Some(spec) = spec(app, folder, format) else {
        app.state.warn(why_not(app).unwrap_or("The object volume cannot be exported now."));
        return;
    };
    let (tx, rx) = channel();
    let cancel = CancelToken::new();
    let steps = Steps::default();
    let (stop, report, ctx2) = (cancel.clone(), steps.clone(), ctx.clone());
    let scratch = app.analysis.count.label_scratch();
    let job = rvox_session::Job::start("export the object volume");
    let thread = std::thread::spawn(move || {
        let done = export(spec, &stop, &report);
        drop(scratch);
        job.result(&done);
        let _ = tx.send(done);
        ctx2.request_repaint();
    });
    app.analysis.count.volume_export.job = Some(Job { rx, cancel, steps, thread: Some(thread) });
    repaint_soon(ctx);
}

/// Once per frame.
pub(super) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    if let Some(rx) = &app.analysis.count.volume_export.folder {
        match rx.try_recv() {
            Ok(folder) => {
                app.analysis.count.volume_export.folder = None;
                if let Some(folder) = folder {
                    start(app, ctx, folder);
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => app.analysis.count.volume_export.folder = None,
        }
    }
    let Some(job) = &app.analysis.count.volume_export.job else { return };
    let outcome = match job.rx.try_recv() {
        Ok(o) => o,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err(Error::other("the export stopped with an internal error")),
    };
    app.analysis.count.volume_export.job = None;
    match outcome {
        Ok(done) => app.state.info(format!(
            "Object volume exported to {} ({} {}, {} bits, {}).",
            done.folder.display(),
            done.files,
            if done.files == 1 { "file" } else { "files" },
            done.bits,
            size_text(done.bytes)
        )),
        Err(Error::Cancelled) => app.state.info("Export stopped. Its unfinished folder was deleted."),
        Err(e) => app.state.error(format!("The object volume was not exported: {e}")),
    }
}

/// The program closes: stop the export and wait until its folder is gone.
pub(super) fn on_exit(state: &mut State) {
    if let Some(job) = &mut state.job {
        job.cancel.cancel();
        if let Some(t) = job.thread.take() {
            let _ = t.join();
        }
    }
    state.job = None;
}

#[cfg(test)]
mod tests;
