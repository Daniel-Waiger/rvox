//! The work that runs away from the window: the classification of the whole scan into a label
//! file, and the reading of that file in slabs for the graphics card.

use super::super::count::job::Running;
use super::super::train::setup::{at_voxel_size, feature_window};
use super::super::with_all_cards;
use rvox_core::{Block, BlockU8, CancelToken, Dims, LabelReduction, PixelClassifier, Progress, Result, Volume, VoxelBox};
use std::sync::Arc;
use rvox_labels::DenseReader;
use rvox_train::{Compute, Focus, Predictor, ScanRequest, ScanRun, Show, classify_scan_reduced};
use std::path::PathBuf;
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

/// Everything that a run needs, owned by its thread.
pub struct Work {
    pub volume: Volume,
    pub classifier: PixelClassifier,
    pub compute: Compute,
    /// The label file: voxel value = class number (class index + 1), 0 = not classified.
    pub path: PathBuf,
    /// The voxels to classify.
    pub region: VoxelBox,
    /// The 3-D picture that shows the classes while they are made.
    pub show: Option<Show>,
    /// How the labels for the picture are reduced (factor 1: not at all).
    pub reduce: LabelReduction,
    /// What the user looks at: those tiles come first.
    pub focus: Arc<Focus>,
}

/// Classify the voxels of a region into the overlay of the 3-D view and into a label file, on
/// all graphics cards that can take part, else on the processor.
pub fn classify(work: Work, cancel: &CancelToken, progress: &Progress) -> Result<ScanRun> {
    // "Run on all" waits while this runs: one run over a whole scan at a time.
    let _running = Running::start();
    let voxel = work.volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min);
    let classifier = at_voxel_size(&work.classifier, voxel);
    let predictor = Predictor::new(&classifier, &with_all_cards(work.compute), feature_window())?;
    if let Some(folder) = work.path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| rvox_core::Error::io(folder, e))?;
    }
    let request = ScanRequest {
        volume: &work.volume,
        region: work.region,
        file: Some(&work.path),
        show: work.show.as_ref(),
        focus: Some(&work.focus),
    };
    classify_scan_reduced(&predictor, request, work.reduce, cancel, Some(progress))
}

/// Slices of the labels, from slice `z` on; `z` and the box are in voxels of the overlay, which
/// has one voxel for each block of a reduced picture.
pub struct Slab {
    pub z: u32,
    pub labels: BlockU8,
}

/// Number of slices of one slab.
pub fn slab_depth(dims: Dims) -> u32 {
    (SLAB_VOXELS / dims.slice_len().max(1)).clamp(1, SLAB_DEPTH) as u32
}

/// Read the label file slab by slab in a thread. The thread waits until a slab is taken, so
/// that at most two slabs are in memory. It ends when the receiver is dropped. `reduce`: the
/// slabs come reduced, as the overlay takes them.
pub fn read_slabs(path: PathBuf, dims: Dims, reduce: LabelReduction) -> Receiver<Result<Slab>> {
    let (send, receive) = sync_channel(0);
    std::thread::spawn(move || {
        let read = (|| {
            let mut reader = DenseReader::<u8>::open(&path)?;
            if reader.dims() != dims {
                return Err(rvox_core::Error::invalid("the prediction has another size than the loaded scan"));
            }
            // Whole blocks: a slab is a multiple of the factor deep.
            let f = reduce.factor.max(1);
            let depth = (slab_depth(dims) / f * f).max(f);
            let mut z = 0;
            while z < dims.z {
                let region = VoxelBox::new([0, 0, z], [dims.x, dims.y, depth.min(dims.z - z)]);
                let mut labels = reader.read_box(region)?;
                if f > 1 {
                    let (at, data) = reduce.apply(region, &labels.data);
                    labels = Block { size: at.size, data };
                }
                if send.send(Ok(Slab { z: z / f, labels })).is_err() {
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
