//! A run over a whole scan, or a box of it: tiles on one or more graphics cards, several in
//! flight on each, the labels to a file, to the overlay of the 3-D picture, or both.
//!
//! * Each card has a thread. It takes the next tile from a common list, records the features
//!   and the forest, and goes on to the next tile while the card works. So a card always has
//!   work waiting, and a faster card does more tiles.
//! * The first card can read the scan from the texture that the renderer draws, and writes the
//!   labels straight into the overlay texture. The other cards get their tiles from the
//!   processor and send the labels back, as does a run without a picture.
//! * The label file is written by another thread.
//! * Without a card, or when a card gives an error, the processor does the tiles that are left.
//!
//! The classes are the same on every way: `tests/scan.rs`.
//!
//! An overlay that is reduced ([`classify_scan_reduced`]) gets no label straight from the card:
//! each tile comes back, is reduced on the processor and sent. The tiles are then a multiple
//! of the factor on a side, so that each block of the overlay lies in one tile.
//!
//! With "Use the neighbours: Smooth the result" each tile is computed with the voxels around
//! it that vote, so that it has the classes of an untiled run: `tests/scan_smooth.rs`.
//!
//! With a second pass each tile is made for its voxels and all voxels whose votes the second
//! forest sees (`CardForest::classify`): `tests/scan_second.rs`.
//!
//! With the neighbours in use, the first pass is compared with the result on the way
//! (`scan/changes.wgsl`): `tests/scan_changes.rs`.
//!
//! With a mask, skip empty grid tiles and crop or subdivide mixed tiles. The feature filters
//! still read their full surroundings. The mask selects the output and which neighbours vote.

mod card;
mod changes;
mod focus;
mod forest;
mod masked_tiles;
mod smooth;

pub(crate) use card::{CardForest, Model};
pub use focus::Focus;

/// Full-volume GPU planning estimate for the current classifier, before hardware limits,
/// preview reduction or memory retries. Does not allocate GPU resources or evaluate features.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileEstimate {
    side: u32,
    halo: [u32; 3],
}

impl TileEstimate {
    pub fn for_classifier(model: &rvox_core::PixelClassifier) -> Option<Self> {
        let feature = model.features.halo();
        let reach = model.neighbours.reach(model.features.neighbourhood);
        let (side, context) = if model.neighbours.second_pass() {
            let second = model.second_in_use()?;
            (crate::predictor::GPU_SECOND_SIDE, crate::context::margin(&second.context))
        } else {
            (crate::predictor::GPU_RUN_SIDE, [0; 3])
        };
        let halo = std::array::from_fn(|a| feature[a].saturating_add(reach[a]).saturating_add(context[a]));
        Some(Self { side, halo })
    }

    /// Number of core voxels, including gaps and excluding feature margins.
    pub fn core_voxels(self, mask: &BitMask, cancel: &CancelToken) -> Result<u64> {
        cancel.check()?;
        let dims = mask.dims();
        let mut tiles = Tiles::new(dims, VoxelBox::of_dims(dims), self.side, [1.0; 3]);
        let ((_, pruned), _) = tiles.mask(mask, masked_tiles::MaskPlan::new(1, self.halo), cancel);
        cancel.check()?;
        Ok(dims.voxels() as u64 - pruned)
    }
}

#[test]
fn estimated_core_volume_excludes_empty_grid_cells() {
    let estimate = TileEstimate { side: 128, halo: [7; 3] };
    let mut mask = BitMask::new(Dims::new(384, 32, 32));
    mask.set(1, 4, 7, true);
    mask.set(383, 31, 6, true);
    let token = CancelToken::new();
    assert_eq!(estimate.core_voxels(&mask, &token).unwrap(), 2);
    token.cancel();
    assert!(estimate.core_voxels(&mask, &token).is_err());
}

pub(crate) use masked_tiles::crop_masked_tiles;

use crate::changes::Changes;
use crate::predictor::Predictor;
use card::Card;
use focus::Tiles;
use rvox_core::{BitMask, Block, BlockU8, CancelToken, Dims, Error, LabelReduction, Progress, Result, Volume, VoxelBox};
use rvox_labels::DenseWriter;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::Instant;

/// Labels that wait for the disk, in voxels. When the disk is slower than the cards for that
/// long, the cards wait: 512 MB are 256 tiles of 128 x 128 x 128 voxels.
const WAITING_VOXELS: usize = 512 << 20;

/// The 3-D picture that shows a run while it goes on. The textures belong to the first card
/// of the [`Compute`](crate::Compute).
#[derive(Clone, Debug)]
pub struct Show {
    /// The overlay: `R8Uint`, one label per voxel, of the size of the scan, with the usage
    /// `COPY_DST`. All 0 at the start.
    pub labels: wgpu::Texture,
    /// The scan as the renderer holds it, and its largest raw value: `R8Unorm` and 255, or
    /// `R16Unorm` and 65535. `None`: the processor sends the tiles.
    pub volume: Option<(wgpu::TextureView, u32)>,
}

/// What to classify and where the labels go.
#[derive(Clone, Copy, Debug)]
pub struct ScanRequest<'a> {
    pub volume: &'a Volume,
    /// The voxels to classify; all others get 0, "not classified".
    pub region: VoxelBox,
    /// The label file (`DenseWriter<u8>`). It gets its name at the end, also after a cancel
    /// (tiles that were not done are 0 then), but not after an error.
    pub file: Option<&'a Path>,
    pub show: Option<&'a Show>,
    /// Which tiles come first; the caller can change it during the run. `None`: in order.
    pub focus: Option<&'a Focus>,
}

/// A mask for a run: only its voxels get a class.
#[derive(Clone, Copy, Debug)]
pub struct Inside<'a> {
    /// Of the size of the scan. Feature filters see the surrounding voxels. With smoothing
    /// or a second pass, only voxels in the mask contribute votes.
    pub mask: &'a BitMask,
    /// Gets the number of tiles that are left out because they hold no voxel of the mask, as
    /// soon as it is known: before the first tile is classified.
    pub skipped: Option<&'a AtomicU32>,
}

/// What a run did.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanRun {
    /// Voxels of the tiles that got a class. With a mask, voxels outside it are counted here when
    /// their tile holds a voxel of the mask.
    pub voxels: u64,
    /// Number of masked voxels in the requested region, when mask planning finished.
    pub mask_voxels: Option<u64>,
    /// Grid tiles without a voxel of the mask: they were not classified.
    pub skipped: u32,
    /// All requested work finished, including skipped space outside the mask.
    pub complete: bool,
    /// Tiles that got a class.
    pub tiles: u32,
    /// Tiles of one single grey value, which were classified by one voxel.
    pub even_tiles: u32,
    /// Graphics cards that did tiles; 0: the processor did all.
    pub cards: u32,
    /// True when no tile was left to the processor.
    pub used_gpu: bool,
    /// Tiles whose voxels were read from the texture of the renderer.
    pub from_texture: u32,
    pub seconds: f32,
    /// Seconds until the labels of the first tile were there.
    pub first_seconds: f32,
    /// What "Use the neighbours" changed in the tiles that got a class, for the whole and for each
    /// slice. `None`: the classifier does not use the neighbours.
    pub changes: Option<Changes>,
}

/// The labels of a finished tile, for the file.
struct Done {
    tile: VoxelBox,
    labels: BlockU8,
}

/// The label of an even tile, and that of the first pass when the neighbours are used.
type Even = (u8, Option<u8>);

/// What the threads of a run share.
struct Shared<'a> {
    p: &'a Predictor,
    request: ScanRequest<'a>,
    /// All other voxels get the label 0.
    mask: Option<&'a BitMask>,
    /// How the labels for the overlay are reduced.
    reduce: LabelReduction,
    tiles: Mutex<Tiles>,
    cancel: &'a CancelToken,
    progress: Option<&'a Progress>,
    started: Instant,
    sum: Mutex<ScanRun>,
    /// The first error of the file: it ends the run.
    broken: Mutex<Option<Error>>,
    /// The label of a tile that has one grey value only, for each such value.
    even: Mutex<HashMap<u32, Even>>,
    changes: Option<Mutex<Changes>>,
}

impl Shared<'_> {
    fn stop(&self) -> bool {
        self.cancel.is_cancelled() || self.broken.lock().is_ok_and(|b| b.is_some())
    }

    fn next(&self) -> Option<VoxelBox> {
        if self.stop() {
            return None;
        }
        self.tiles.lock().ok()?.take(self.request.focus)
    }

    /// Put a tile back that a card could not do.
    fn give_back(&self, tile: VoxelBox) {
        if let Ok(mut t) = self.tiles.lock() {
            t.give_back(tile);
        }
    }

    /// Add to the changes, when they are counted.
    fn count(&self, add: impl FnOnce(&mut Changes)) {
        if let Some(c) = &self.changes
            && let Ok(mut c) = c.lock()
        {
            add(&mut c);
        }
    }

    /// Set the labels of the voxels outside the mask to 0.
    fn cut(&self, tile: VoxelBox, labels: &mut BlockU8) -> Result<()> {
        self.mask.map_or(Ok(()), |m| m.clear_outside(tile, &mut labels.data))
    }

    /// The labels of `tile` are where they belong (on the way to the file is enough).
    fn done(&self, tile: VoxelBox, note: impl FnOnce(&mut ScanRun)) {
        if let Ok(mut s) = self.sum.lock() {
            if s.tiles == 0 {
                s.first_seconds = self.started.elapsed().as_secs_f32();
            }
            s.tiles += 1;
            s.voxels += tile.voxels() as u64;
            note(&mut s);
        }
        if let Some(p) = self.progress {
            p.add(1);
        }
    }
}

/// Classify the voxels of `request.region`. The progress counts tiles.
///
/// A cancel is no error here: the result then says that it is not complete, and what was done
/// is in the overlay and in the file. (See [`classify_volume`](crate::classify_volume) for a
/// run that is complete or nothing.)
pub fn classify_scan(p: &Predictor, request: ScanRequest, cancel: &CancelToken, progress: Option<&Progress>) -> Result<ScanRun> {
    classify_scan_reduced(p, request, LabelReduction::new(1), cancel, progress)
}

/// [`classify_scan`] with an overlay that is reduced: `show.labels` has the size
/// `dims.decimated(reduce.factor)`. The label file is at full resolution as always.
pub fn classify_scan_reduced(
    p: &Predictor,
    request: ScanRequest,
    reduce: LabelReduction,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<ScanRun> {
    classify_scan_inside(p, request, reduce, None, cancel, progress)
}

/// [`classify_scan_reduced`] with a mask. Tiles without a voxel of the mask are left out (the
/// progress does not count them), and voxels outside it get the label 0, "no class", in the file
/// and in the overlay. With `None` it is the run without a mask.
///
/// The masked region is covered by disjoint boxes. A box can include unmasked space
/// between objects. Overlay reduction never divides a display cell between boxes.
pub fn classify_scan_inside(
    p: &Predictor,
    request: ScanRequest,
    reduce: LabelReduction,
    inside: Option<Inside>,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<ScanRun> {
    let started = Instant::now();
    let dims = request.volume.dims();
    let region = request.region;
    if VoxelBox::of_dims(dims).intersect(&region) != region || region.is_empty() {
        return Err(Error::invalid(format!("the box {region:?} is empty or outside the scan")));
    }
    let mask = inside.map(|i| i.mask);
    if let Some(m) = mask.filter(|m| m.dims() != dims) {
        return Err(Error::invalid(format!("the mask has the size {:?}, the scan {dims:?}", m.dims())));
    }
    if let Some(show) = request.show {
        check_overlay(show, dims.decimated(reduce.factor))?;
    }
    let cards = p.cards();
    let mut side = p.run_side();
    if request.show.is_some() && reduce.factor > 1 {
        side = (side - side % reduce.factor).max(reduce.factor);
    }
    let mut tiles = Tiles::new(dims, region, side, request.volume.spacing_um());
    let (left_out, mask_voxels) = mask.map_or(((0, 0), None), |m| {
        let alignment = if request.show.is_some() { reduce.factor } else { 1 };
        let feature = p.features().halo();
        let reach = p.reach();
        let context = p.context_margin();
        let halo = std::array::from_fn(|a| feature[a].saturating_add(reach[a]).saturating_add(context[a]));
        tiles.mask(m, masked_tiles::MaskPlan::new(alignment, halo), cancel)
    });
    if let Some(s) = inside.and_then(|i| i.skipped) {
        s.store(left_out.0, Ordering::Relaxed);
    }
    if let Some(progress) = progress {
        progress.set_done(0);
        progress.set_total(tiles.len() as u64);
    }
    let writer = request.file.map(|path| DenseWriter::<u8>::create(path, dims)).transpose()?;
    let nothing = ScanRun {
        voxels: 0,
        mask_voxels,
        skipped: left_out.0,
        complete: false,
        tiles: 0,
        even_tiles: 0,
        cards: 0,
        used_gpu: true,
        from_texture: 0,
        seconds: 0.0,
        first_seconds: 0.0,
        changes: None,
    };
    let shared = Shared {
        p,
        request,
        mask,
        reduce,
        tiles: Mutex::new(tiles),
        cancel,
        progress,
        started,
        sum: Mutex::new(nothing),
        broken: Mutex::new(None),
        even: Mutex::default(),
        changes: (p.uses_neighbours() && !p.uncounted).then(|| Mutex::new(Changes::with_slices(p.classes(), dims))),
    };
    let writer = std::thread::scope(|scope| {
        let (send, receive) = sync_channel::<Done>((WAITING_VOXELS / (side as usize).pow(3).max(1)).clamp(2, 256));
        let writing = writer.map(|w| {
            let shared = &shared;
            scope.spawn(move || write(w, receive, shared))
        });
        let to_file = writing.is_some().then_some(send);
        let running: Vec<_> = cards
            .iter()
            .enumerate()
            .map(|(i, parts)| {
                let (shared, to_file) = (&shared, to_file.clone());
                scope.spawn(move || match Card::new(parts, shared, i == 0, to_file) {
                    Ok(mut card) => card.run(),
                    Err(e) => Err(e),
                })
            })
            .collect();
        let several = running.len() > 1;
        for (i, card) in running.into_iter().enumerate() {
            let end = card.join().unwrap_or_else(|_| Err(Error::other("the thread of a graphics card stopped")));
            if let Err(e) = end {
                log::warn!("graphics card {} stopped classifying{}: {e}", i + 1, if several { ", the others go on" } else { "" });
            }
        }
        // What the cards left: all tiles without a card, none normally.
        while let Some(tile) = shared.next() {
            if let Err(e) = on_processor(&shared, tile, to_file.as_ref()) {
                if !matches!(e, Error::Cancelled) {
                    fail(&shared, e);
                }
                break;
            }
        }
        drop(to_file);
        writing.and_then(|w| w.join().ok().flatten())
    });
    if let Some(e) = shared.broken.into_inner().ok().flatten() {
        return Err(e);
    }
    let mut run = shared.sum.into_inner().map_err(|_| Error::other("a thread of the run stopped"))?;
    run.changes = shared.changes.and_then(|c| c.into_inner().ok());
    if request.file.is_some() {
        writer.ok_or_else(|| Error::other("the label file was not written"))?.finish()?;
    }
    run.complete = run.voxels + left_out.1 == region.voxels() as u64;
    if !run.complete && !cancel.is_cancelled() {
        return Err(Error::other("some tiles were not classified"));
    }
    run.used_gpu &= run.cards > 0 || run.even_tiles == run.tiles && !cards.is_empty();
    run.seconds = started.elapsed().as_secs_f32();
    if let Some(kept) = run.mask_voxels {
        log::info!(
            "mask: {kept} of {} requested voxels kept, {} voxels in finished tile cores (excludes filter margins), {} empty grid tiles skipped, complete={}",
            region.voxels(), run.voxels, run.skipped, run.complete
        );
    }
    Ok(run)
}

fn check_overlay(show: &Show, dims: Dims) -> Result<()> {
    let t = &show.labels;
    let size = [t.width(), t.height(), t.depth_or_array_layers()];
    if size != dims.as_array() || t.format() != wgpu::TextureFormat::R8Uint || !t.usage().contains(wgpu::TextureUsages::COPY_DST) {
        return Err(Error::invalid(format!("the overlay is a {:?} texture of {size:?} voxels, the scan has {dims:?}", t.format())));
    }
    Ok(())
}

fn fail(shared: &Shared, e: Error) {
    if let Ok(mut b) = shared.broken.lock() {
        b.get_or_insert(e);
    }
}

/// The thread of the file. It gives the writer back when all labels are written.
fn write(mut w: DenseWriter<u8>, labels: Receiver<Done>, shared: &Shared) -> Option<DenseWriter<u8>> {
    // After an error the rest is taken and dropped, so that no card waits for this thread.
    let mut good = true;
    for d in labels {
        if good && let Err(e) = w.write_tile(d.tile, &d.labels) {
            fail(shared, e);
            good = false;
        }
    }
    good.then_some(w)
}

/// One tile on the way that `Predictor::run` chooses: the reference shader or the processor.
fn on_processor(shared: &Shared, tile: VoxelBox, to_file: Option<&SyncSender<Done>>) -> Result<()> {
    let mut p = shared.p.run_inside(shared.request.volume, tile, shared.mask, shared.cancel, false)?;
    shared.cut(tile, &mut p.labels)?;
    if let Some(first) = &p.first {
        shared.count(|c| c.add_box(tile, &first.data, &p.labels.data));
    }
    if let Some(show) = shared.request.show
        && let Some(queue) = shared.p.main_queue()
    {
        show_labels(queue, &show.labels, &shared.reduce, tile, &p.labels.data, tile.size[0]);
    }
    if let Some(file) = to_file {
        let _ = file.send(Done { tile, labels: p.labels });
    }
    shared.done(tile, |s| {
        s.used_gpu &= p.used_gpu;
        // The card may still do single tiles after its thread stopped.
        s.cards = s.cards.max(u32::from(p.used_gpu));
    });
    Ok(())
}

/// Send the labels of a tile to the overlay. `pitch`: bytes from one row to the next.
fn show_labels(queue: &wgpu::Queue, texture: &wgpu::Texture, reduce: &LabelReduction, mut tile: VoxelBox, labels: &[u8], mut pitch: u32) {
    let reduced;
    let mut labels = labels;
    if reduce.factor > 1 {
        let packed = block_of(tile.size, labels, pitch);
        let (at, data) = reduce.apply(tile, &packed.data);
        reduced = data;
        (tile, pitch, labels) = (at, at.size[0], &reduced);
    }
    let [x, y, z] = tile.origin;
    let to = wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x, y, z }, ..texture.as_image_copy() };
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: Some(tile.size[1]) };
    queue.write_texture(to, labels, layout, extent(tile.size));
    queue.submit(std::iter::empty());
}

fn extent(size: [u32; 3]) -> wgpu::Extent3d {
    wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: size[2] }
}

/// The rows of `labels` (`pitch` bytes apart) as the block of a tile.
fn block_of(size: [u32; 3], labels: &[u8], pitch: u32) -> BlockU8 {
    let x = size[0] as usize;
    let mut data = Vec::with_capacity(x * size[1] as usize * size[2] as usize);
    for row in labels.chunks_exact(pitch as usize) {
        data.extend_from_slice(&row[..x]);
    }
    Block { size, data }
}
