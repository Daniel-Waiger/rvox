//! The work that runs away from the window: the classification of the whole scan into a label
//! file, and the reading of that file in slabs for the graphics card.

use super::super::count::job::Running;
use super::super::train::setup::{at_voxel_size, feature_window};
use super::super::with_all_cards;
use rvox_core::{BitMask, Block, BlockU8, CancelToken, Dims, LabelReduction, PixelClassifier, Progress, Result, Volume, VoxelBox};
use std::sync::Arc;
use std::sync::atomic::AtomicU32;
use rvox_labels::DenseReader;
use rvox_train::{Compute, Focus, Inside, Predictor, Proposal, ScanRequest, ScanRun, Show, classify_scan_inside};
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

/// What gives each voxel its label.
pub enum Rule {
    Classifier(Box<PixelClassifier>),
    /// The groups of "Propose classes", for the voxel size of the volume.
    Groups(Box<Proposal>),
}

/// Everything that a run needs, owned by its thread.
pub struct Work {
    pub volume: Volume,
    pub rule: Rule,
    pub compute: Compute,
    /// The label file: voxel value = class number (class index + 1), 0 = not classified.
    pub path: PathBuf,
    /// The voxels to classify.
    pub region: VoxelBox,
    /// Only the voxels of this mask get a class.
    pub inside: Option<Arc<BitMask>>,
    /// Gets the number of tiles without a voxel of the mask.
    pub skipped: Arc<AtomicU32>,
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
    let compute = with_all_cards(work.compute);
    let predictor = match &work.rule {
        Rule::Classifier(c) => {
            let voxel = work.volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min);
            Predictor::new(&at_voxel_size(c, voxel), &compute, feature_window())?
        }
        Rule::Groups(p) => Predictor::of_groups(p, &compute, feature_window())?,
    };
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
    let inside = work.inside.as_deref().map(|mask| Inside { mask, skipped: Some(&work.skipped) });
    classify_scan_inside(&predictor, request, work.reduce, inside, cancel, Some(progress))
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

/// The slices `at` of a mask, reduced by `f`, as one byte per voxel. Several threads share the
/// slices. The bits are reduced before they become bytes: that is much less to unpack.
fn unpack(mask: &BitMask, at: VoxelBox, f: u32) -> Result<BlockU8> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16) as u32;
    // Whole blocks in each part.
    let part = at.size[2].div_ceil(f).div_ceil(threads).max(1) * f;
    let parts: Vec<Result<BlockU8>> = std::thread::scope(|s| {
        let running: Vec<_> = (0..at.size[2])
            .step_by(part as usize)
            .map(|z| {
                let slices = VoxelBox::new([at.origin[0], at.origin[1], at.origin[2] + z], [at.size[0], at.size[1], part.min(at.size[2] - z)]);
                s.spawn(move || mask.sub_box(slices).map(|m| m.reduced(f)).and_then(|m| m.block_u8(VoxelBox::of_dims(m.dims()))))
            })
            .collect();
        running.into_iter().map(|r| r.join().unwrap_or_else(|_| Err(rvox_core::Error::other("a thread stopped")))).collect()
    });
    let mut out = BlockU8 { size: [at.size[0].div_ceil(f), at.size[1].div_ceil(f), 0], data: Vec::new() };
    for p in parts {
        let p = p?;
        out.size[2] += p.size[2];
        out.data.extend_from_slice(&p.data);
    }
    Ok(out)
}

/// The voxels of a mask as slabs of labels (1 = kept), in the form of [`read_slabs`].
pub fn mask_slabs(mask: Arc<BitMask>, reduce: LabelReduction) -> Receiver<Result<Slab>> {
    let (send, receive) = sync_channel(0);
    std::thread::spawn(move || {
        let dims = mask.dims();
        let f = reduce.factor.max(1);
        let depth = (slab_depth(dims) / f * f).max(f);
        let mut z = 0;
        while z < dims.z {
            let region = VoxelBox::new([0, 0, z], [dims.x, dims.y, depth.min(dims.z - z)]);
            let slab = unpack(&mask, region, f);
            let failed = slab.is_err();
            if send.send(slab.map(|labels| Slab { z: z / f, labels })).is_err() || failed {
                return;
            }
            z += region.size[2];
        }
    });
    receive
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slabs_of_a_mask_are_the_reduced_mask() {
        let dims = Dims::new(70, 33, 301);
        let mut mask = BitMask::new(dims);
        for z in 0..dims.z {
            for y in 0..dims.y {
                mask.set_run(y, z, z % 60, z % 60 + y % 9);
            }
        }
        let mask = Arc::new(mask);
        for f in [1, 2, 3] {
            let want = mask.reduced(f);
            let (mut data, mut next) = (Vec::new(), 0);
            for slab in mask_slabs(mask.clone(), LabelReduction::new(f)) {
                let slab = slab.unwrap();
                assert_eq!(slab.z, next);
                next += slab.labels.size[2];
                data.extend(slab.labels.data);
            }
            assert_eq!(data, want.block_u8(VoxelBox::of_dims(want.dims())).unwrap().data, "factor {f}");
        }
    }
}
