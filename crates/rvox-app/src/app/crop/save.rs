//! Save crop regions as scans of their own.
//!
//! Each region makes one new folder in the folder that the user chose:
//!
//! ```text
//! <region name>/
//!   <region name>_rec0000.tif ...   the slices, 8 or 16 bit as in the source
//!   <region name>_rec.log           the voxel size, in the form that the program reads
//!   crop-info.json                  written last: the numbers that repeat the crop
//! ```
//!
//! A log can only name one voxel size. A volume whose voxels have three edge lengths is written
//! as one NRRD file in place of the slices and the log.
//!
//! While a save runs, its folder has the file `EXPORT-NOT-COMPLETE.txt`. A cancelled or failed
//! save deletes the folder that is not complete; the substacks before it stay.

use crate::app::analysis::export_folder::{Unfinished, check_space, free_bytes};
use rvox_core::{
    CancelToken, CropRegion, CropShape, Decimation, Dims, Error, LoadOptions, Progress, Result, Roi, SliceStack, Volume, VoxelType,
};
use rvox_loader::LoadSource;
use rvox_proc::{CutPlan, CutVoxels, MAX_CUT_THREADS, Pixels, cut};
use rvox_ui_analysis::size_text;
use std::io::{Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

pub const INFO_FILE: &str = "crop-info.json";
/// Most bytes of the source files that are in memory at a time when the voxels are copied.
const PART_BYTES: u64 = 1 << 30;

/// The slice files of a volume that was loaded at a reduced resolution.
#[derive(Clone, Debug)]
pub struct FullSource {
    pub stack: SliceStack,
    /// The part of the scan that was loaded.
    roi: Roi,
    spacing_um: [f64; 3],
}

impl FullSource {
    /// `None` when the volume has the full resolution already, or when its files are not the
    /// slices of `stack`.
    pub fn of(volume: &Volume, stack: Option<&SliceStack>) -> Option<Self> {
        let (stack, step) = (stack?, volume.meta.decimation);
        let roi = volume.meta.roi.unwrap_or(Roi::full(stack.dims())).clamped(stack.dims())?;
        let fits = roi.dims().decimated(step) == volume.dims() && stack.info.voxel == volume.voxel_type();
        (step > 1 && fits).then(|| Self { stack: stack.clone(), roi, spacing_um: volume.spacing_um().map(|s| s / f64::from(step)) })
    }
}

/// What a save writes.
#[derive(Clone, Debug)]
pub struct SaveSpec {
    pub regions: Vec<CropRegion>,
    pub volume: Volume,
    pub voxels: CutVoxels,
    /// Read the voxels from the files in place of the loaded volume.
    pub full: Option<FullSource>,
    /// The folder that the user chose.
    pub folder: PathBuf,
}

/// A substack on the disk.
#[derive(Clone, Debug)]
pub struct Saved {
    pub name: String,
    pub folder: PathBuf,
    /// What to open: the folder, or the volume file in it.
    pub scan: PathBuf,
    pub dims: Dims,
    pub bytes: u64,
}

/// The progress of the substacks in voxels, and of the files that are being read.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub cut: Progress,
    pub read: Progress,
}

/// How a region is cut out of the source of a save.
pub fn plan(region: &CropRegion, volume: &Volume, full: Option<&FullSource>, voxels: CutVoxels) -> Result<CutPlan> {
    match full {
        Some(f) => CutPlan::new(region, f.roi.dims(), f.spacing_um, voxels),
        None => CutPlan::new(region, volume.dims(), volume.spacing_um(), voxels),
    }
}

pub fn plan_bytes(plan: &CutPlan, voxel: VoxelType) -> u64 {
    plan.dims().as_array().iter().map(|&n| u64::from(n)).product::<u64>() * voxel.bytes() as u64
}

/// A region name as a folder name: every sign that a file system can refuse becomes `_`.
pub fn folder_name(region: &str) -> String {
    let clean: String = region.trim().chars().take(60).map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let device = |n: &str| {
        let n = n.to_ascii_uppercase();
        ["CON", "PRN", "AUX", "NUL"].contains(&n.as_str()) || (n.len() == 4 && (n.starts_with("COM") || n.starts_with("LPT")) && n.ends_with(|c: char| c.is_ascii_digit()))
    };
    match clean.as_str() {
        "" => "region".into(),
        n if device(n) => format!("{n}_"),
        _ => clean,
    }
}

/// Memory that programs can still use; `None` when the system does not say.
#[cfg(windows)]
pub fn free_memory() -> Option<u64> {
    /// `MEMORYSTATUSEX` of the Windows API.
    #[repr(C)]
    #[derive(Default)]
    struct Status {
        length: u32,
        load: u32,
        total: u64,
        available: u64,
        others: [u64; 5],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }
    let mut s = Status { length: size_of::<Status>() as u32, ..Default::default() };
    // SAFETY: `s` has the layout of MEMORYSTATUSEX, its first field holds its size as the function
    // demands, and it lives through the call.
    let ok = unsafe { GlobalMemoryStatusEx(&mut s) };
    (ok != 0).then_some(s.available)
}

#[cfg(not(windows))]
pub fn free_memory() -> Option<u64> {
    None
}

/// Refuse a part of the scan that does not fit into the memory (one fifth stays free).
fn check_memory(need: u64, free: Option<u64>) -> Result<()> {
    match free {
        Some(free) if need > free / 5 * 4 => Err(Error::other(format!(
            "the box around the turned region needs {} of memory and {} is free. Make the region smaller, or save it with \"Keep the original voxels\"",
            size_text(need),
            size_text(free)
        ))),
        _ => Ok(()),
    }
}

/// Read a box of the source files at full resolution. Nothing goes into the volume cache.
fn read(full: &FullSource, window: Roi, cancel: &CancelToken, progress: &Progress) -> Result<Volume> {
    let (b, w) = (full.roi, window);
    let roi = Roi { x0: b.x0 + w.x0, y0: b.y0 + w.y0, z0: b.z0 + w.z0, x1: b.x0 + w.x1, y1: b.y0 + w.y1, z1: b.z0 + w.z1 };
    let options = LoadOptions {
        decimation: Decimation::Fixed(1),
        max_dim: u32::MAX,
        roi: Some(roi),
        preview: false,
        use_cache: false,
        threads: MAX_CUT_THREADS,
        ..Default::default()
    };
    let source = LoadSource::Stack(full.stack.clone());
    Ok(rvox_loader::load_blocking(&source, &options, None, cancel, progress, &mut |_, _| {})?.volume)
}

/// Where the slices of one substack go.
enum Target {
    Slices { folder: PathBuf, prefix: String },
    /// One file with a header of this many bytes.
    Nrrd { path: PathBuf, header: u64 },
}

impl Target {
    fn write(&self, dims: Dims, k: u32, pixels: Pixels<'_>) -> Result<()> {
        match self {
            Target::Slices { folder, prefix } => {
                let path = folder.join(format!("{prefix}{k:04}.tif"));
                match pixels {
                    Pixels::U8(p) => rvox_formats::write_tiff_gray8(&path, dims.x, dims.y, p),
                    Pixels::U16(p) => rvox_formats::write_tiff_gray16(&path, dims.x, dims.y, p),
                }
            }
            Target::Nrrd { path, header } => {
                let bytes: &[u8] = match pixels {
                    Pixels::U8(p) => p,
                    Pixels::U16(p) => bytemuck::cast_slice(p),
                };
                // Each thread has its own place in the file.
                let write = || {
                    let mut file = std::fs::OpenOptions::new().write(true).open(path)?;
                    file.seek(SeekFrom::Start(header + u64::from(k) * bytes.len() as u64))?;
                    file.write_all(bytes)
                };
                write().map_err(|e| Error::io(path, e))
            }
        }
    }
}

/// The contents of the info file: all that repeats the crop. It has the name of the scan, but no
/// folder of this computer.
fn info(spec: &SaveSpec, region: &CropRegion, plan: &CutPlan) -> serde_json::Value {
    let v = &spec.volume;
    let step = v.meta.decimation.max(1);
    let source_um = spec.full.as_ref().map_or(v.spacing_um(), |f| f.spacing_um);
    let outline = match &region.shape {
        CropShape::Freeform(o) => serde_json::json!({
            "points": o.points,
            "points_are": "fractions of half the width (x) and half the height (y) of the region, in the plane through its centre; the line is closed",
            "eye_um": o.eye,
            "eye_is": "the point where the lines of sight meet, along the axes of the region and from its centre; null = parallel lines along z",
        }),
        _ => serde_json::Value::Null,
    };
    serde_json::json!({
        "program": "RVox",
        "program_version": env!("CARGO_PKG_VERSION"),
        "source_name": v.meta.name,
        "region": {
            "name": region.name,
            "shape": region.shape.name(),
            "centre_um": region.centre_um,
            "size_um": region.size_um,
            "angles_deg": region.angles_deg,
            "outline": outline,
        },
        "region_frame": "centre: from the corner of the first voxel of the loaded volume, along its x, y and z. size: along the axes of the region; for a cylinder the two diameters and the length. angles: turns about the x axis, then the y axis, then the z axis of the volume.",
        "voxels": match (plan.is_copy(), region.permutation().is_some(), spec.voxels) {
            (false, ..) => "resampled along the axes of the region (trilinear)",
            (true, true, _) => "copied",
            (true, false, _) => "copied: the smallest upright box around the region",
        },
        "outside_of_the_shape": 0,
        "size_voxels_xyz": plan.dims().as_array(),
        "voxel_size_um_xyz": plan.spacing_um(),
        "voxel_size_known": v.meta.spacing_known,
        "first_source_voxel_xyz": plan.first_voxel(),
        "source": {
            "read_from": if spec.full.is_some() { "the slice files at full resolution" } else { "the loaded volume" },
            "voxel_size_um_xyz": source_um,
            "decimation_step": if spec.full.is_some() { 1 } else { step },
            "loaded_part_of_the_scan": v.meta.roi,
        },
    })
}

fn save_one(spec: &SaveSpec, region: &CropRegion, plan: &CutPlan, cancel: &CancelToken, report: &Report) -> Result<Saved> {
    let voxel = spec.volume.voxel_type();
    let (dims, um) = (plan.dims(), plan.spacing_um());
    let name = folder_name(&region.name);
    let unfinished = Unfinished::create(&spec.folder, &name)?;
    let root = unfinished.path();
    let even = um.iter().all(|s| (s - um[0]).abs() < 1e-9 * um[0]);
    let target = if even {
        Target::Slices { folder: root.clone(), prefix: format!("{name}_rec") }
    } else {
        let path = root.join(format!("{name}.nrrd"));
        let file = match voxel {
            VoxelType::U8 => rvox_formats::create_nrrd_u8(&path, dims, um)?,
            VoxelType::U16 => rvox_formats::create_nrrd_u16(&path, dims, um)?,
        };
        let header = file.metadata().map_err(|e| Error::io(&path, e))?.len();
        file.set_len(header + plan_bytes(plan, voxel)).map_err(|e| Error::io(&path, e))?;
        Target::Nrrd { path, header }
    };
    let write = |k: u32, pixels: Pixels<'_>| target.write(dims, k, pixels);
    let make = |part: &Volume, window: Roi, slices: Range<u32>| cut(part, window, plan, slices, cancel, &report.cut, &write);

    let window = plan.source_box().ok_or_else(|| Error::invalid("the region is outside of the volume"))?;
    match &spec.full {
        None => make(&spec.volume, Roi::full(spec.volume.dims()), 0..dims.z)?,
        Some(full) if plan.first_voxel().is_some() => {
            // An upright box: one part of the files after the other.
            let slice = window.dims().slice_len() as u64 * voxel.bytes() as u64;
            let depth = (PART_BYTES / slice.max(1)).clamp(1, u64::from(dims.z)) as u32;
            for z in (0..dims.z).step_by(depth as usize) {
                let slices = z..(z + depth).min(dims.z);
                match plan.source_box_of(slices.clone()) {
                    Some(w) => make(&read(full, w, cancel, &report.read)?, w, slices)?,
                    None => {
                        // These slices are outside of the volume: all voxels are 0.
                        let one = Roi { x1: window.x0 + 1, y1: window.y0 + 1, z1: window.z0 + 1, ..window };
                        let none = match voxel {
                            VoxelType::U8 => Volume::from_u8(one.dims(), um, vec![0])?,
                            VoxelType::U16 => Volume::from_u16(one.dims(), um, vec![0])?,
                        };
                        make(&none, one, slices)?;
                    }
                }
            }
        }
        Some(full) => {
            check_memory(window.dims().voxels() as u64 * voxel.bytes() as u64, free_memory())?;
            make(&read(full, window, cancel, &report.read)?, window, 0..dims.z)?;
        }
    }
    cancel.check()?;
    if even && spec.volume.meta.spacing_known {
        let path = root.join(format!("{name}_rec.log"));
        // The least that gives the loader the voxel size.
        std::fs::write(&path, format!("[Reconstruction]\nPixel Size (um)={:.6}\n", um[0])).map_err(|e| Error::io(&path, e))?;
    }
    let path = root.join(INFO_FILE);
    let text = serde_json::to_string_pretty(&info(spec, region, plan)).map_err(|e| Error::other(e.to_string()))?;
    std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
    let folder = unfinished.keep()?;
    let scan = if even { folder.clone() } else { folder.join(format!("{name}.nrrd")) };
    let shown = folder.file_name().map_or(name, |n| n.to_string_lossy().into_owned());
    Ok(Saved { name: shown, folder, scan, dims, bytes: plan_bytes(plan, voxel) })
}

/// Save all regions, one after the other. Returns those that are complete, and what stopped the
/// save.
pub fn save(spec: &SaveSpec, cancel: &CancelToken, report: &Report) -> (Vec<Saved>, Result<()>) {
    let mut saved = Vec::new();
    let mut work = || {
        // All sizes are known before the first file is written.
        let plans = spec
            .regions
            .iter()
            .map(|r| plan(r, &spec.volume, spec.full.as_ref(), spec.voxels).map_err(|e| Error::other(format!("{}: {e}", r.name))))
            .collect::<Result<Vec<_>>>()?;
        let need = plans.iter().map(|p| plan_bytes(p, spec.volume.voxel_type())).sum();
        check_space(need, free_bytes(Path::new(&spec.folder)))?;
        report.cut.set_done(0);
        report.cut.set_total(plans.iter().map(|p| p.dims().voxels() as u64).sum());
        for (r, p) in spec.regions.iter().zip(&plans) {
            cancel.check()?;
            saved.push(save_one(spec, r, p, cancel, report)?);
        }
        Ok(())
    };
    let end = work();
    (saved, end)
}

#[cfg(test)]
mod tests;
