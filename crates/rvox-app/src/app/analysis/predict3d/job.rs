//! The work that runs away from the window: the classification of the whole scan into a label
//! file, and the reading of that file in slabs for the graphics card.

use super::super::count::job::Running;
use super::super::train::setup::{at_voxel_size, feature_window};
use rvox_core::{BlockU8, CancelToken, Dims, PixelClassifier, Progress, Result, Volume, VoxelBox};
use rvox_labels::DenseReader;
use rvox_train::{Compute, Predictor, VolumeRun, classify_volume};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, sync_channel};

/// Largest slab that is read at once, in voxels (one byte each). It is also the depth of the
/// tiles of the label file, so that no tile is decoded twice.
const SLAB_VOXELS: usize = 1 << 27;
const SLAB_DEPTH: usize = 128;

/// A temporary label file of this program: it is deleted when the last user lets it go.
#[derive(Debug)]
pub struct LabelFile(pub PathBuf);

impl Drop for LabelFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Classify every voxel of `volume` into the label file `path`: voxel value = class number
/// (class index + 1). The same way as the count from a classifier: [`classify_volume`], on
/// the graphics card of `compute` when it can, else on the processor.
pub fn classify(
    volume: &Volume,
    classifier: &PixelClassifier,
    compute: &Compute,
    path: &Path,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<VolumeRun> {
    // "Run on all" waits while this runs: one run over a whole scan at a time.
    let _running = Running::start();
    let voxel = volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min);
    let classifier = at_voxel_size(classifier, voxel);
    let predictor = Predictor::new(&classifier, compute, feature_window())?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| rvox_core::Error::io(folder, e))?;
    }
    classify_volume(&predictor, volume, path, cancel, Some(progress))
}

/// The slices `z` to `z + depth - 1` of the labels.
pub struct Slab {
    pub z: u32,
    pub labels: BlockU8,
}

/// Number of slices of one slab.
pub fn slab_depth(dims: Dims) -> u32 {
    (SLAB_VOXELS / dims.slice_len().max(1)).clamp(1, SLAB_DEPTH) as u32
}

/// Read the label file slab by slab in a thread. The thread waits until a slab is taken, so
/// that at most two slabs are in memory. It ends when the receiver is dropped.
pub fn read_slabs(path: PathBuf, dims: Dims) -> Receiver<Result<Slab>> {
    let (send, receive) = sync_channel(0);
    std::thread::spawn(move || {
        let read = (|| {
            let mut reader = DenseReader::<u8>::open(&path)?;
            if reader.dims() != dims {
                return Err(rvox_core::Error::invalid("the prediction has another size than the loaded scan"));
            }
            let depth = slab_depth(dims);
            let mut z = 0;
            while z < dims.z {
                let region = VoxelBox::new([0, 0, z], [dims.x, dims.y, depth.min(dims.z - z)]);
                let labels = reader.read_box(region)?;
                if send.send(Ok(Slab { z, labels })).is_err() {
                    return Ok(());
                }
                z += region.size[2];
            }
            Ok(())
        })();
        if let Err(e) = read {
            let _ = send.send(Err(e));
        }
    });
    receive
}
