//! Write a prediction to files: the class map, one mask for each class, and an info file.
//!
//! The export makes a new folder in the folder that the user chose:
//!
//! ```text
//! prediction/
//!   class-map/slice_0000.tif ...      the class number of each voxel (1 = first class)
//!   masks/1_<class name>/slice_0000.tif ...   255 in the class, 0 elsewhere
//!   prediction-info.json              written last: the classes, the size, the classifier
//! ```
//!
//! With NRRD files the folder holds `class-map.nrrd` and `mask-1_<class name>.nrrd` instead.
//! While the export runs the folder has the file `EXPORT-NOT-COMPLETE.txt`. A cancelled or
//! failed export deletes its folder.

use super::super::export_folder::{Unfinished, check_space, free_bytes};
#[cfg(test)]
use super::super::export_folder::MARKER_FILE;
use rvox_core::{CancelToken, ClassDef, Dims, Error, Progress, Result, VoxelBox};
use rvox_labels::DenseReader;
use rvox_ui_analysis::{ExportFormat, ExportState, export_bytes};
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

/// The folder that an export makes; "-2", "-3" and so on when it is taken.
const FOLDER: &str = "prediction";
pub const INFO_FILE: &str = "prediction-info.json";
/// Slices of one slab that is read at once (at most this many voxels).
const SLAB_VOXELS: usize = 1 << 27;

/// What an export writes.
#[derive(Clone, Debug)]
pub struct ExportSpec {
    /// The label file of the prediction: class number of each voxel.
    pub labels: PathBuf,
    /// The folder that the user chose.
    pub folder: PathBuf,
    pub what: ExportState,
    pub dims: Dims,
    pub spacing_um: [f64; 3],
    /// The loaded volume has every `step`-th voxel of the stored scan.
    pub step: u32,
    /// Entry `k - 1` is the class with number `k`.
    pub classes: Vec<ClassDef>,
    /// Name and version of the classifier, when it is a stored one.
    pub classifier: Option<(String, u32)>,
    /// Radius of "Smooth the result" of the classes; 0: not smoothed.
    pub neighbours: rvox_core::Neighbours,
    /// The prediction was made with the classifier in force.
    pub current: bool,
    /// The box of voxels that have a class; all others are 0. `None`: every voxel has one.
    pub region: Option<VoxelBox>,
}

/// What an export wrote.
#[derive(Clone, Debug)]
pub struct Exported {
    pub folder: PathBuf,
    /// Image or volume files, without the info file.
    pub files: usize,
    pub bytes: u64,
}

/// A class name as a part of a file name: every sign that a file system can refuse becomes
/// `_`. The number in front keeps the names of two classes apart.
pub fn safe_name(number: usize, class: &str) -> String {
    let clean: String = class
        .trim()
        .chars()
        .take(40)
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if clean.is_empty() { number.to_string() } else { format!("{number}_{clean}") }
}

/// One volume that is written: all voxels of the class map, or the mask of one class.
struct Output {
    /// Class number of a mask; `None` for the class map.
    class: Option<u8>,
    to: Target,
}

enum Target {
    /// A folder of TIFF slices.
    Slices(PathBuf),
    /// An NRRD file.
    Volume(PathBuf, File),
}

impl Output {
    /// Write the slices of a slab. `z`: number of its first slice.
    fn write(&mut self, labels: &[u8], dims: Dims, z: u32, cancel: &CancelToken, progress: &Progress) -> Result<()> {
        let slice = dims.slice_len();
        let mut mask = Vec::new();
        for (i, voxels) in labels.chunks_exact(slice).enumerate() {
            cancel.check()?;
            let pixels = match self.class {
                None => voxels,
                Some(k) => {
                    mask.clear();
                    mask.extend(voxels.iter().map(|&v| if v == k { 255u8 } else { 0 }));
                    &mask
                }
            };
            match &mut self.to {
                Target::Slices(folder) => {
                    let path = folder.join(format!("slice_{:04}.tif", z as usize + i));
                    rvox_formats::write_tiff_gray8(&path, dims.x, dims.y, pixels)?;
                }
                Target::Volume(path, file) => file.write_all(pixels).map_err(|e| Error::io(path.as_path(), e))?,
            }
            progress.add(slice as u64);
        }
        Ok(())
    }
}

/// The contents of the info file. It holds no folder of this computer and no user name.
fn info(spec: &ExportSpec) -> serde_json::Value {
    let classes: Vec<serde_json::Value> = spec
        .classes
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mask = spec.what.masks.then(|| {
                let name = safe_name(i + 1, &c.name);
                match spec.what.format {
                    ExportFormat::TiffSlices => format!("masks/{name}"),
                    ExportFormat::Nrrd => format!("mask-{name}.nrrd"),
                }
            });
            serde_json::json!({ "number": i + 1, "name": c.name, "colour_rgb": c.color, "mask": mask })
        })
        .collect();
    let class_map = spec.what.class_map.then_some(match spec.what.format {
        ExportFormat::TiffSlices => "class-map",
        ExportFormat::Nrrd => "class-map.nrrd",
    });
    serde_json::json!({
        "program": "RVox",
        "program_version": env!("CARGO_PKG_VERSION"),
        "prediction_current": spec.current,
        "classifier": spec.classifier.as_ref().map(|(name, version)| serde_json::json!({ "name": name, "version": version })),
        "second_pass": spec.neighbours.second_pass(),
        "smooth_the_result_radius_voxels": spec.neighbours.smoothing(),
        "size_voxels_xyz": spec.dims.as_array(),
        "voxel_size_um_xyz": spec.spacing_um,
        "decimation_step": spec.step,
        "resolution": "The size and the voxel size are those of the volume as it was loaded. With a decimation step above 1, one voxel here stands for that many voxels of the stored scan on each axis.",
        "slice_numbering": "TIFF files are XY slices numbered from 0, as in the program.",
        "class_map": class_map,
        "class_map_values": match spec.region {
            None => "the class number of the voxel",
            Some(_) => "the class number of the voxel; 0 = not classified, the voxel is outside classified_box",
        },
        "mask_values": match spec.region {
            None => "255 = the voxel has the class, 0 = it has not",
            Some(_) => "255 = the voxel has the class, 0 = it has not or it was not classified (outside classified_box)",
        },
        "whole_scan_classified": spec.region.is_none(),
        "classified_box": spec.region.map(|b| serde_json::json!({ "first_voxel_xyz": b.origin, "size_voxels_xyz": b.size })),
        "classes": classes,
    })
}

/// Write the files of `spec`. The progress counts voxels of all volumes together. After an
/// error or a cancel nothing of this export is left.
pub fn export(spec: &ExportSpec, cancel: &CancelToken, progress: &Progress) -> Result<Exported> {
    cancel.check()?;
    let need = export_bytes(spec.dims.as_array(), spec.classes.len() as u32, &spec.what);
    if need == 0 {
        return Err(Error::invalid("nothing was chosen to export"));
    }
    check_space(need, free_bytes(&spec.folder))?;
    let mut reader = DenseReader::<u8>::open(&spec.labels)?;
    if reader.dims() != spec.dims {
        return Err(Error::invalid("the prediction has another size than the loaded scan"));
    }
    progress.set_done(0);
    progress.set_total(need);

    let unfinished = Unfinished::create(&spec.folder, FOLDER)?;
    let root = unfinished.path();
    let folder = |path: PathBuf| std::fs::create_dir_all(&path).map_err(|e| Error::io(&path, e)).map(|()| Target::Slices(path));
    let volume = |path: PathBuf| {
        rvox_formats::create_nrrd_u8(&path, spec.dims, spec.spacing_um).map(|file| Target::Volume(path, file))
    };
    let mut outputs = Vec::new();
    if spec.what.class_map {
        let to = match spec.what.format {
            ExportFormat::TiffSlices => folder(root.join("class-map"))?,
            ExportFormat::Nrrd => volume(root.join("class-map.nrrd"))?,
        };
        outputs.push(Output { class: None, to });
    }
    if spec.what.masks {
        for (i, c) in spec.classes.iter().enumerate() {
            let name = safe_name(i + 1, &c.name);
            let to = match spec.what.format {
                ExportFormat::TiffSlices => folder(root.join("masks").join(name))?,
                ExportFormat::Nrrd => volume(root.join(format!("mask-{name}.nrrd")))?,
            };
            outputs.push(Output { class: u8::try_from(i + 1).ok(), to });
        }
    }
    let files = match spec.what.format {
        ExportFormat::TiffSlices => outputs.len() * spec.dims.z as usize,
        ExportFormat::Nrrd => outputs.len(),
    };

    let dims = spec.dims;
    let depth = (SLAB_VOXELS / dims.slice_len().max(1)).clamp(1, 128) as u32;
    let mut z = 0;
    while z < dims.z {
        cancel.check()?;
        let region = VoxelBox::new([0, 0, z], [dims.x, dims.y, depth.min(dims.z - z)]);
        let slab = reader.read_box(region)?;
        // One thread for each volume: they write different files from the same labels.
        std::thread::scope(|scope| {
            let writers: Vec<_> = outputs
                .iter_mut()
                .map(|out| {
                    let labels = &slab.data;
                    scope.spawn(move || out.write(labels, dims, z, cancel, progress))
                })
                .collect();
            writers.into_iter().try_for_each(|w| w.join().map_err(|_| Error::other("a writer of the export stopped"))?)
        })?;
        z += region.size[2];
    }
    // The files are closed before the folder is declared complete.
    drop(outputs);
    cancel.check()?;
    let path = root.join(INFO_FILE);
    let text = serde_json::to_string_pretty(&info(spec)).map_err(|e| Error::other(e.to_string()))?;
    std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
    let folder = unfinished.keep()?;
    Ok(Exported { folder, files, bytes: need })
}

#[cfg(test)]
mod tests;
