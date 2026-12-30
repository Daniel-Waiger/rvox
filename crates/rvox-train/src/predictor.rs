//! A classifier that is ready to run on regions of a volume.

use crate::changes::Changes;
use crate::compute::Compute;
use crate::groups::{Centres, Proposal};
use crate::context::{context_features, margin, second_votes, votes_box};
use crate::scan::{CardForest, Model};
use crate::smooth::{Votes, grow};
use rvox_core::{
    BitMask, Block, BlockF32, BlockU8, CancelToken, Dims, Error, FeatureSet, Forest, IntensityWindow, Neighbours,
    PixelClassifier, Result, SecondPass, Volume, VoxelBox,
};
use rvox_features_gpu::GpuFeatures;
use rvox_forest_gpu::GpuForest;
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};

/// Largest tile side on the processor. Small tiles make a cancel quick.
const CPU_TILE_SIDE: u32 = 96;
/// Largest tile side on the graphics card (the device limits can make it smaller).
const GPU_TILE_SIDE: u32 = 192;
/// Bytes on the card of the tiles that it gets before the processor waits for them: see
/// [`batches`]. One tile is always taken, however large.
const BATCH_BYTES: u128 = 256 << 20;
/// Tile side of [`classify_volume`](crate::classify_volume) on the graphics card: one step
/// of the progress bar.
pub(crate) const GPU_RUN_SIDE: u32 = 128;
/// Largest tile side of a second pass on the graphics card. The first pass is made for the voxels
/// up to 28 around a tile too, so small tiles make the same voxels several times: with a side of
/// 128 it is `(184 / 128)^3 = 3` times the work, with 256 1.8 times.
pub(crate) const GPU_SECOND_SIDE: u32 = 256;
/// Largest sum of the big buffers of one tile of a second pass, in bytes.
const SECOND_BYTES: u128 = 3 << 30;
/// A tile that a card cannot make is tried again in parts while a side is longer than this.
const SMALLEST_RETRY: u32 = 64;
/// Largest tile side of a second pass on the processor.
const CPU_SECOND_SIDE: u32 = 160;
/// Largest region, in voxels, for which the graphics path also reads the class
/// probabilities back to give the uncertainty (8 million voxels, a slice of about
/// 2900 x 2900). A larger region gets labels only.
const UNCERTAINTY_MAX_VOXELS: usize = 1 << 23;
/// Largest input block (tile plus halo) on the processor, in voxels. It stops a feature
/// scale that is far too large before it fills the memory.
const CPU_MAX_INPUT_VOXELS: u128 = 1 << 27;

/// The classes of the voxels of one region.
#[derive(Clone, Debug)]
pub struct Prediction {
    /// Class index + 1 of every voxel of the region.
    pub labels: BlockU8,
    /// How unsure each answer is: 0 = clear, 1 = a tie between two classes. `None` when it
    /// was not computed (a very large region on the graphics card).
    pub uncertainty: Option<BlockF32>,
    /// With "Use the neighbours": the class + 1 that the first pass alone gives each voxel (see
    /// [`Changes`]); 0 where there is no class.
    pub first: Option<BlockU8>,
    /// The two compared: what the neighbours changed.
    pub changes: Option<Changes>,
    /// True when the whole region was computed on the graphics card.
    pub used_gpu: bool,
}


/// The graphics card part of a predictor.
struct GpuParts {
    device: wgpu::Device,
    queue: wgpu::Queue,
    features: Arc<GpuFeatures>,
    /// `None`: the groups of a proposal, which have their own shader (`cards`).
    forest: Option<GpuForest>,
}

/// A classifier ready to run. Any GPU error falls back to the CPU for that call (logged).
pub struct Predictor {
    forest: Forest,
    /// The groups of a proposal in place of the forest, which is then empty.
    groups: Option<Centres>,
    set: FeatureSet,
    window: IntensityWindow,
    /// "Use the neighbours" of the classifier.
    neighbours: Neighbours,
    /// The second pass, when the setting asks for it, and the trees of the first forest that give
    /// its votes.
    second: Option<SecondPass>,
    voting: Option<Forest>,
    gpu: Option<GpuParts>,
    /// More cards for a run over a whole scan.
    helpers: Vec<(wgpu::Device, wgpu::Queue)>,
    /// Tiles that a card has at a time.
    tiles: usize,
    /// What a run over a whole scan needs on each card, made when it is first asked for.
    cards: OnceLock<Vec<CardForest>>,
    /// Set after the first log line about a fallback, so that it is written once.
    warned: AtomicBool,
    tile_limit: Option<u32>,
    /// For a test: the card gives an error for a box of more voxels, as one without the memory.
    fail_above: Option<usize>,
    /// For a measurement: see [`leave_changes_out`](Self::leave_changes_out).
    pub(crate) uncounted: bool,
}

impl Predictor {
    /// Check the classifier and prepare the graphics card part (when `compute` has one).
    ///
    /// Errors: a broken forest, a forest that does not fit the feature set, or a feature
    /// scale or window that is not usable. A graphics card that cannot be used is no error.
    pub fn new(classifier: &PixelClassifier, compute: &Compute, window: IntensityWindow) -> Result<Self> {
        Self::build(classifier, compute, window, None)
    }

    /// As [`new`](Self::new), with feature pipelines that were built before for the same
    /// device (building them takes a moment).
    pub(crate) fn build(
        classifier: &PixelClassifier,
        compute: &Compute,
        window: IntensityWindow,
        pipelines: Option<Arc<GpuFeatures>>,
    ) -> Result<Self> {
        let set = &classifier.features;
        let forest = &classifier.forest;
        if set.channels() != forest.num_features as usize {
            return Err(Error::invalid(format!(
                "the classifier has {} feature channels, its forest needs {}",
                set.channels(),
                forest.num_features
            )));
        }
        rvox_forest::validate(forest)?;
        let usable = |s: f32| s.is_finite() && s > 0.0 && s <= rvox_features::MAX_SIGMA;
        if let Some(f) = set.features.iter().find(|f| !usable(f.sigma_vox)) {
            return Err(Error::invalid(format!("feature scale {} voxels is not usable", f.sigma_vox)));
        }
        let second = classifier.second_in_use().cloned();
        if classifier.neighbours.second_pass() && second.is_none() {
            return Err(Error::invalid("the second pass of the classifier is not trained"));
        }
        if let Some(s) = &second {
            rvox_forest::validate(&s.forest)?;
            let wanted = set.channels() + SecondPass::context_channels(&s.context, classifier.classes.len());
            if s.forest.num_features as usize != wanted || s.forest.num_classes != forest.num_classes {
                return Err(Error::invalid("the second pass of the classifier does not fit its first pass"));
            }
            if s.context.features.is_empty() || !s.context.features.iter().all(|f| usable(f.sigma_vox)) {
                return Err(Error::invalid("a scale of the second pass is not usable"));
            }
        }
        if !window.lo.is_finite() || !window.hi.is_finite() {
            return Err(Error::invalid("the intensity window is not a finite number"));
        }

        let mut p = Self {
            forest: forest.clone(),
            groups: None,
            set: set.clone(),
            window,
            neighbours: classifier.neighbours,
            voting: second.as_ref().map(|s| forest.first_trees(s.first_trees)),
            second,
            gpu: None,
            helpers: compute.helpers.clone(),
            tiles: compute.tiles,
            cards: OnceLock::new(),
            warned: AtomicBool::new(false),
            tile_limit: None,
            fail_above: None,
            uncounted: false,
        };
        if let Some((device, queue)) = &compute.gpu {
            if forest.num_classes > rvox_forest_gpu::MAX_CLASSES {
                log::info!("{} classes are too many for the GPU, the CPU is used", forest.num_classes);
            } else {
                let parts = (|| {
                    let features = match pipelines {
                        Some(f) => f,
                        None => Arc::new(GpuFeatures::new(device, queue)?),
                    };
                    let forest = Some(GpuForest::new(device, queue, forest)?);
                    Ok::<_, Error>(GpuParts { device: device.clone(), queue: queue.clone(), features, forest })
                })();
                match parts {
                    Ok(parts) => p.gpu = Some(parts),
                    Err(e) => p.fell_back(&e),
                }
            }
        }
        Ok(p)
    }

    /// The groups of a proposal ("Propose classes") as a classifier: the label of a voxel is the
    /// number of its group (1, 2, ...). `p` must be for the voxel size of the scan
    /// ([`Proposal::at_voxel_size`]).
    pub fn of_groups(p: &Proposal, compute: &Compute, window: IntensityWindow) -> Result<Self> {
        let set = &p.features;
        if set.features.iter().any(|f| !(f.sigma_vox.is_finite() && f.sigma_vox > 0.0 && f.sigma_vox <= rvox_features::MAX_SIGMA)) {
            return Err(Error::invalid("a feature scale of the proposal is not usable"));
        }
        let mut out = Self {
            forest: Forest { num_classes: p.groups.len() as u32, num_features: set.channels() as u32, tree_roots: Vec::new(), nodes: Vec::new(), leaf_probs: Vec::new() },
            groups: Some(p.rule()),
            set: set.clone(),
            window,
            neighbours: Neighbours::default(),
            second: None,
            voting: None,
            gpu: None,
            helpers: compute.helpers.clone(),
            tiles: compute.tiles,
            cards: OnceLock::new(),
            warned: AtomicBool::new(false),
            tile_limit: None,
            fail_above: None,
            uncounted: false,
        };
        if let Some((device, queue)) = &compute.gpu {
            match GpuFeatures::new(device, queue) {
                Ok(f) => out.gpu = Some(GpuParts { device: device.clone(), queue: queue.clone(), features: Arc::new(f), forest: None }),
                Err(e) => out.fell_back(&e),
            }
        }
        Ok(out)
    }

    /// The feature pipelines, to use them again for the next classifier.
    pub(crate) fn pipelines(&self) -> Option<Arc<GpuFeatures>> {
        self.gpu.as_ref().map(|g| g.features.clone())
    }

    /// Cut regions into tiles of at most `side` voxels per axis (0 counts as 1). Smaller
    /// tiles need less memory and react faster to a cancel; the classes do not change.
    pub fn set_tile_limit(&mut self, side: u32) {
        self.tile_limit = Some(side.max(1));
    }

    /// For a test: act like a card that has no memory for a box of more than `voxels` voxels.
    #[doc(hidden)]
    pub fn fail_above(&mut self, voxels: usize) {
        self.fail_above = Some(voxels);
    }

    /// For a measurement: a run over a scan does not count what the neighbours changed.
    #[doc(hidden)]
    pub fn leave_changes_out(&mut self) {
        self.uncounted = true;
    }

    /// The error of [`fail_above`](Self::fail_above), when it is set.
    pub(crate) fn check_memory(&self, at: VoxelBox) -> Result<()> {
        match self.fail_above {
            Some(most) if at.voxels() > most => Err(Error::Gpu("not enough GPU memory (a test)".into())),
            _ => Ok(()),
        }
    }

    /// How far the smoothing of this classifier reaches on each axis; all 0 without it.
    pub(crate) fn reach(&self) -> [u32; 3] {
        self.neighbours.reach(self.set.neighbourhood)
    }

    /// Something follows the first pass: smoothing, a second pass, or both.
    pub(crate) fn uses_neighbours(&self) -> bool {
        self.neighbours.smoothing() > 0 || self.second.is_some()
    }

    pub(crate) fn classes(&self) -> usize {
        self.forest.num_classes as usize
    }

    /// How far around a voxel the second pass looks at the votes of the first one; all 0 without a
    /// second pass.
    pub(crate) fn context_margin(&self) -> [u32; 3] {
        self.second.as_ref().map_or([0; 3], |s| margin(&s.context))
    }

    /// The classes of `region` with a mask: with smoothing or a second pass the voxels outside it
    /// do not vote. Labels outside the mask are always zero. Uncertainty is only defined
    /// for voxels that have a label.
    pub fn classify_inside(&self, volume: &Volume, region: VoxelBox, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Prediction> {
        let mut result = self.run_inside(volume, region, mask, cancel, region.voxels() <= UNCERTAINTY_MAX_VOXELS)?;
        if let Some(m) = mask {
            m.clear_outside(region, &mut result.labels.data)?;
        }
        Ok(result)
    }

    /// Classes of the voxels of `region` (inside the volume). Tiles inside as the limits need.
    pub fn classify(&self, volume: &Volume, region: VoxelBox, cancel: &CancelToken) -> Result<Prediction> {
        self.run(volume, region, cancel, region.voxels() <= UNCERTAINTY_MAX_VOXELS)
    }

    /// Side of the tiles of a run over the whole volume.
    pub(crate) fn run_side(&self) -> u32 {
        let limit = self.tile_limit.unwrap_or(u32::MAX);
        let second = self.second.is_some();
        let Some(gpu) = &self.gpu else { return if second { CPU_SECOND_SIDE } else { CPU_TILE_SIDE }.min(limit) };
        let mut side = if second { GPU_SECOND_SIDE } else { GPU_RUN_SIDE }.min(limit);
        // With smoothing the card holds the voxels around the tile too.
        let reach = self.reach();
        while side > 16 && !self.fits_voted(gpu, [0, 1, 2].map(|a| side + 2 * reach[a])) {
            // Small steps with a second pass: each step down makes more voxels twice.
            side = if second && side > 64 { side.next_multiple_of(32) - 32 } else { side.div_ceil(2) };
        }
        side
    }

    /// The graphics cards of a run over a whole scan, the first one is that of the window.
    /// Empty: without a card, or when the classifier does not fit the fast shader. The parts
    /// are made at the first call.
    pub(crate) fn cards(&self) -> &[CardForest] {
        self.cards.get_or_init(|| {
            let Some(main) = &self.gpu else { return Vec::new() };
            if let Some(groups) = &self.groups {
                let mut cards = Vec::new();
                for (device, queue, features) in std::iter::once((&main.device, &main.queue, Some(main.features.clone()))).chain(self.helpers.iter().map(|h| (&h.0, &h.1, None))) {
                    let features = features.map_or_else(|| GpuFeatures::new(device, queue).map(Arc::new), Ok);
                    match features.and_then(|f| CardForest::of_groups(device, queue, f, groups)) {
                        Ok(c) => cards.push(c),
                        Err(e) => log::warn!("a graphics card cannot be used for the groups: {e}"),
                    }
                    if cards.is_empty() {
                        // The first card is that of the window, or there is none.
                        break;
                    }
                }
                return cards;
            }
            let model = Model {
                forest: self.voting.as_ref().unwrap_or(&self.forest),
                second: self.second.as_ref().map(|s| (&s.forest, &s.context)),
                smooth: self.neighbours.smoothing() > 0,
            };
            let first = match CardForest::new(&main.device, &main.queue, main.features.clone(), model) {
                Ok(Some(c)) => c,
                Ok(None) => {
                    log::info!("the classifier is too large for the fast shader, the general one is used");
                    return Vec::new();
                }
                Err(e) => {
                    log::warn!("the fast shader cannot be used, the general one is used: {e}");
                    return Vec::new();
                }
            };
            let mut cards = vec![first];
            for (device, queue) in &self.helpers {
                let made = GpuFeatures::new(device, queue).and_then(|f| CardForest::new(device, queue, Arc::new(f), model));
                match made {
                    Ok(Some(c)) => cards.push(c),
                    Ok(None) => {}
                    Err(e) => log::warn!("a second graphics card cannot be used: {e}"),
                }
            }
            cards
        })
    }

    /// The queue of the first card.
    /// The graphics card does the work (as long as it gives no error).
    pub(crate) fn is_gpu(&self) -> bool {
        self.gpu.is_some()
    }

    /// Tiles that a card has at a time in a run over a whole scan.
    pub(crate) fn tiles_at_a_time(&self) -> usize {
        self.tiles
    }

    pub(crate) fn main_queue(&self) -> Option<&wgpu::Queue> {
        self.gpu.as_ref().map(|g| &g.queue)
    }

    pub(crate) fn features(&self) -> &FeatureSet {
        &self.set
    }

    pub(crate) fn window(&self) -> IntensityWindow {
        self.window
    }

    /// As [`classify`](Self::classify). `gpu_uncertainty`: also read the probabilities back
    /// on the graphics path (the processor path gives the uncertainty without extra cost).
    pub(crate) fn run(
        &self,
        volume: &Volume,
        region: VoxelBox,
        cancel: &CancelToken,
        gpu_uncertainty: bool,
    ) -> Result<Prediction> {
        self.run_inside(volume, region, None, cancel, gpu_uncertainty)
    }

    /// [`run`](Self::run) with the mask of [`classify_inside`](Self::classify_inside).
    pub(crate) fn run_inside(
        &self,
        volume: &Volume,
        region: VoxelBox,
        mask: Option<&BitMask>,
        cancel: &CancelToken,
        gpu_uncertainty: bool,
    ) -> Result<Prediction> {
        cancel.check()?;
        let dims = volume.dims().as_array();
        let inside = (0..3).all(|a| region.origin[a].checked_add(region.size[a]).is_some_and(|end| end <= dims[a]));
        if mask.is_some_and(|m| m.dims() != volume.dims()) {
            return Err(Error::invalid("the mask and the volume have different sizes"));
        }
        if !inside {
            return Err(Error::invalid(format!("region {region:?} is outside the volume {dims:?}")));
        }
        if region.is_empty() {
            return Ok(Prediction { labels: Block::new(region.size), uncertainty: None, first: None, changes: None, used_gpu: false });
        }
        if let Some(groups) = &self.groups {
            return self.run_groups(groups, volume, region, mask, cancel);
        }
        if self.uses_neighbours() {
            return self.run_voted(volume, region, mask, cancel);
        }
        if let Some(gpu) = &self.gpu {
            match self.run_gpu(gpu, volume, region, mask, cancel, gpu_uncertainty) {
                Ok(p) => return Ok(p),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                // Any other error: do the whole call again on the processor.
                Err(e) => self.fell_back(&e),
            }
        }
        self.run_cpu(volume, region, mask, cancel)
    }

    /// The group of each voxel of `region`.
    fn run_groups(&self, groups: &Centres, volume: &Volume, region: VoxelBox, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Prediction> {
        let mut labels: BlockU8 = Block::new(region.size);
        let limit = self.tile_limit.unwrap_or(u32::MAX);
        if let (Some(gpu), Some(card)) = (&self.gpu, self.cards().first()) {
            let tiles = plan_tiles(region, GPU_TILE_SIDE.min(limit), |t| self.fits(gpu, t)).unwrap_or_default();
            let tiles = masked_boxes(tiles, mask, cancel)?;
            let done = batches(&tiles, |t| self.label_cost(t)).into_iter().try_for_each(|tiles| {
                tiles.iter().try_for_each(|&tile| self.check_memory(tile))?;
                card.labels(volume, tiles, &self.set, self.window, cancel, |tile, of| paste(&mut labels, region, tile, &of.data))
            });
            match done {
                Ok(()) if !tiles.is_empty() => return Ok(Prediction { labels, uncertainty: None, first: None, changes: None, used_gpu: true }),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Ok(()) => self.fell_back(&Error::Gpu("the buffer limits of this device are too small for one tile".into())),
                Err(e) => self.fell_back(&e),
            }
        }
        let fits = |t: [u32; 3]| rvox_features::largest_input(&self.set, t) <= CPU_MAX_INPUT_VOXELS;
        let tiles = plan_tiles(region, CPU_TILE_SIDE.min(limit), fits).ok_or_else(|| Error::invalid("the largest feature scale is too large, choose smaller scales"))?;
        let tiles = masked_boxes(tiles, mask, cancel)?;
        for tile in tiles {
            cancel.check()?;
            let features = rvox_features::compute_region(volume, tile, &self.set, self.window, cancel)?;
            let of: Vec<u8> = (0..tile.voxels()).map(|v| groups.nearest(|c| features[c].data[v]).0).collect();
            paste(&mut labels, region, tile, &of);
        }
        Ok(Prediction { labels, uncertainty: None, first: None, changes: None, used_gpu: false })
    }

    /// Write one log line for the first fallback of this predictor.
    fn fell_back(&self, error: &Error) {
        if !self.warned.swap(true, Ordering::Relaxed) {
            log::warn!("the GPU cannot classify, the CPU is used instead: {error}");
        }
    }

    /// A tile of this size (without its halo) fits the buffers of the card.
    fn fits(&self, gpu: &GpuParts, t: [u32; 3]) -> bool {
        let limits = gpu.device.limits();
        let halo = self.set.halo();
        // Every buffer holds 4-byte numbers: the largest number of values in one buffer is
        // the smaller byte limit / 4. Example: 128 MiB give 33 554 432 values. The shaders
        // count them with 32 bits.
        let values = u128::from((limits.max_buffer_size.min(limits.max_storage_buffer_binding_size) / 4).min(u32::MAX.into()));
        // Numbers per core voxel in the largest buffer: one per feature channel, at least 6
        // (the texture feature keeps 6 products per voxel).
        let per_voxel = self.set.channels().max(6) as u128;
        let forest_voxels = gpu.forest.as_ref().map_or(values, |f| u128::from(f.max_voxels()));
        let groups = limits.max_compute_workgroups_per_dimension;
        // With large scales on a reduced copy, the largest input block of any level counts.
        let reduced = self.set.is_reduced();
        // Input block = tile plus the halo on both sides of each axis.
        let halo = if reduced { [0, 0, 0] } else { halo };
        let input = [0, 1, 2].map(|a| u128::from(t[a]) + 2 * u128::from(halo[a]));
        let core: u128 = t.iter().map(|&v| u128::from(v)).product();
        let largest = if reduced { rvox_features::largest_input(&self.set, t) } else { input.iter().product::<u128>() };
        // The full-size level of a reduced set has its own, smaller halo.
        let input = if reduced {
            let full = rvox_features::levels(&self.set).iter().find(|l| l.factor == 1).map_or([0; 3], |l| l.set.halo());
            [0, 1, 2].map(|a| u128::from(t[a]) + 2 * u128::from(full[a]))
        } else {
            input
        };
        largest <= values
            && core * per_voxel <= values
            && core <= forest_voxels
            // One workgroup covers 8 x 8 voxels of one slice.
            && input[0].div_ceil(8) <= groups.into()
            && input[1].div_ceil(8) <= groups.into()
            && input[2] <= groups.into()
    }

    fn run_gpu(
        &self,
        gpu: &GpuParts,
        volume: &Volume,
        region: VoxelBox,
        mask: Option<&BitMask>,
        cancel: &CancelToken,
        with_uncertainty: bool,
    ) -> Result<Prediction> {
        let forest = gpu.forest.as_ref().ok_or_else(|| Error::Gpu("there is no forest".into()))?;
        let fits = |t: [u32; 3]| self.fits(gpu, t);
        let side = GPU_TILE_SIDE.min(self.tile_limit.unwrap_or(u32::MAX));
        let tiles = plan_tiles(region, side, fits)
            .ok_or_else(|| Error::Gpu("the buffer limits of this device are too small for one tile".into()))?;
        let tiles = masked_boxes(tiles, mask, cancel)?;

        let mut labels: BlockU8 = Block::new(region.size);
        let mut unsure: Option<BlockF32> = with_uncertainty.then(|| Block::new(region.size));
        for tiles in batches(&tiles, |t| self.label_cost(t)) {
            self.forest_batch(gpu, forest, volume, tiles, with_uncertainty, cancel, |tile, classes, probs| {
                paste(&mut labels, region, tile, &classes);
                if let Some(unsure) = &mut unsure {
                    paste(unsure, region, tile, &uncertainty(&probs, tile.voxels(), self.forest.num_classes as usize));
                }
            })?;
        }
        Ok(Prediction { labels, uncertainty: unsure, first: None, changes: None, used_gpu: true })
    }

    /// Run the forest over some boxes on the card and read them back with one wait. `each` takes
    /// the classes of one box after the other, and its probabilities when `with_probs` asks for
    /// them (else an empty list).
    #[allow(clippy::too_many_arguments)]
    fn forest_batch(
        &self,
        gpu: &GpuParts,
        forest: &GpuForest,
        volume: &Volume,
        boxes: &[VoxelBox],
        with_probs: bool,
        cancel: &CancelToken,
        mut each: impl FnMut(VoxelBox, Vec<u8>, Vec<f32>),
    ) -> Result<()> {
        let _keep = gpu.features.keep_buffers();
        let mut made = Vec::with_capacity(boxes.len());
        for &at in boxes {
            cancel.check()?;
            let features = if self.set.is_reduced() {
                let levels = rvox_features::tile_levels(volume, at, &self.set, self.window)?;
                gpu.features.compute_levels_to_buffer(&levels, self.window, &self.set)?
            } else {
                let raw = rvox_features::tile_input_raw(volume, at, &self.set);
                gpu.features.compute_raw_to_buffer(&raw, self.window, &self.set)?
            };
            made.push(forest.predict(&features.buffer, features.voxels, features.channels)?);
            gpu.features.recycle(features);
        }
        let mut sources = Vec::new();
        for (p, at) in made.iter().zip(boxes) {
            // A copy takes whole words.
            sources.push((&p.labels, (at.voxels() as u64).next_multiple_of(4)));
            if with_probs {
                sources.push((&p.probs, p.voxels as u64 * u64::from(p.classes) * 4));
            }
        }
        let mut read = forest.read_many(&sources)?.into_iter();
        cancel.check()?;
        for &at in boxes {
            let mut classes = read.next().ok_or_else(|| Error::Gpu("labels of a tile are missing".into()))?;
            classes.truncate(at.voxels());
            let probs: Vec<f32> = if with_probs { read.next().map(|b| bytemuck::pod_collect_to_vec(&b)).unwrap_or_default() } else { Vec::new() };
            if classes.len() != at.voxels() || (with_probs && probs.len() != at.voxels() * self.forest.num_classes as usize) {
                return Err(Error::Gpu(format!("too few values came back for {} voxels", at.voxels())));
            }
            each(at, classes, probs);
        }
        Ok(())
    }

    /// Bytes on the card of a tile in work whose classes are read: its input, the feature values,
    /// and the classes and probabilities with their copies for the processor.
    fn label_cost(&self, t: VoxelBox) -> u128 {
        // Two bytes for a voxel of the input, four for one of a reduced copy.
        let input = rvox_features::largest_input(&self.set, t.size).saturating_mul(4);
        let classes = u128::from(self.forest.num_classes);
        input + t.voxels() as u128 * (8 * classes + 2)
    }

    /// As [`label_cost`](Self::label_cost) for a tile whose votes are read.
    fn vote_cost(&self, at: VoxelBox) -> u128 {
        let m = self.context_margin();
        let first = [0, 1, 2].map(|a| at.size[a] + 2 * m[a]);
        let input = rvox_features::largest_input(&self.set, first).saturating_mul(4);
        // The votes of a voxel: its class and one byte for each class, in words of 4 bytes.
        let votes = (u128::from(self.forest.num_classes) + 1).div_ceil(4) * 4;
        input + at.voxels() as u128 * 2 * votes
    }

    /// [`fits`](Self::fits) for a tile whose votes are made: with a second pass its first pass
    /// covers more voxels.
    fn fits_voted(&self, gpu: &GpuParts, t: [u32; 3]) -> bool {
        let Some(second) = &self.second else { return self.fits(gpu, t) };
        let m = margin(&second.context);
        let first = [0, 1, 2].map(|a| t[a] + 2 * m[a]);
        let voxels = |t: [u32; 3]| t.iter().map(|&v| u128::from(v)).product::<u128>();
        self.fits(gpu, first) && self.fits(gpu, t) && self.second_bytes(voxels(t), voxels(first)) <= SECOND_BYTES
    }

    /// Bytes of the large buffers of a tile of a second pass on the card: the image features, the
    /// input and the two work buffers of the first pass, its votes, and the context.
    fn second_bytes(&self, tile: u128, first: u128) -> u128 {
        let Some(second) = &self.second else { return 0 };
        let classes = second.forest.num_classes as usize;
        let context = SecondPass::context_channels(&second.context, classes) + second.context.channels();
        first * (4 * (self.set.channels() as u128 + 3) + (classes as u128 + 1).div_ceil(4) * 4) + tile * 4 * context as u128
    }

    /// The classes from the votes of the last pass: the votes of each tile and the voxels around it
    /// that count, then the sums on the processor (over one voxel without smoothing). A run over a
    /// whole scan sums on the card (`scan/smooth.wgsl`); the two give the same classes.
    fn run_voted(&self, volume: &Volume, region: VoxelBox, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Prediction> {
        let reach = self.reach();
        let grown = |t: [u32; 3]| [0, 1, 2].map(|a| t[a] + 2 * reach[a]);
        let limit = self.tile_limit.unwrap_or(u32::MAX);
        let side = match (self.gpu.is_some(), self.second.is_some()) {
            (true, false) => GPU_RUN_SIDE,
            // A slice is thin: its tiles can be wide.
            (true, true) => 2 * GPU_SECOND_SIDE,
            (false, false) => CPU_TILE_SIDE,
            (false, true) => CPU_SECOND_SIDE,
        }
        .min(limit);
        let fits = |t: [u32; 3]| match &self.gpu {
            Some(gpu) => self.fits_voted(gpu, grown(t)),
            None => {
                let m = self.context_margin();
                rvox_features::largest_input(&self.set, [0, 1, 2].map(|a| grown(t)[a] + 2 * m[a])) <= CPU_MAX_INPUT_VOXELS
            }
        };
        let tiles = plan_tiles(region, side, fits)
            .ok_or_else(|| Error::invalid("the largest feature scale is too large, choose smaller scales"))?;
        let tiles = masked_boxes(tiles, mask, cancel)?;
        let mut labels: BlockU8 = Block::new(region.size);
        let mut first: BlockU8 = Block::new(region.size);
        let mut unsure: BlockF32 = Block::new(region.size);
        let mut changes = Changes::new(self.classes());
        let used_gpu = self.voted_tiles(volume, &tiles, mask, cancel, |tile, classes, of_first, u| {
            changes.add_box(tile, &of_first, &classes);
            paste(&mut labels, region, tile, &classes);
            paste(&mut first, region, tile, &of_first);
            paste(&mut unsure, region, tile, &u);
        })?;
        Ok(Prediction { labels, uncertainty: Some(unsure), first: Some(first), changes: Some(changes), used_gpu })
    }

    /// The work of [`run_voted`](Self::run_voted) for some boxes, which must fit the card. `each`
    /// takes for one box after the other the classes, the classes of the first pass and how unsure
    /// they are. True: the card did all.
    fn voted_tiles(
        &self,
        volume: &Volume,
        tiles: &[VoxelBox],
        mask: Option<&BitMask>,
        cancel: &CancelToken,
        mut each: impl FnMut(VoxelBox, Vec<u8>, Vec<u8>, Vec<f32>),
    ) -> Result<bool> {
        let reach = self.reach();
        let mut used_gpu = self.gpu.is_some();
        let _keep = self.gpu.as_ref().map(|g| g.features.keep_buffers());
        // The next batch is the last one.
        let mut todo: Vec<Vec<VoxelBox>> = batches(tiles, |t| self.vote_cost(grow(t, reach, volume.dims()))).into_iter().rev().map(<[_]>::to_vec).collect();
        while let Some(batch) = todo.pop() {
            cancel.check()?;
            let at: Vec<VoxelBox> = batch.iter().map(|&t| grow(t, reach, volume.dims())).collect();
            let (votes, by_card) = match self.votes_gpu(volume, &at, mask, cancel) {
                Some(Ok(v)) => (v, true),
                Some(Err(Error::Cancelled)) => return Err(Error::Cancelled),
                // Perhaps the card has no memory for so much at once: tile by tile.
                Some(Err(e)) if batch.len() > 1 => {
                    log::debug!("{} tiles are made one by one: {e}", batch.len());
                    todo.extend(batch.iter().rev().map(|&t| vec![t]));
                    continue;
                }
                // Or none for a tile of this size: in parts.
                Some(Err(e)) if batch[0].size.iter().any(|&s| s > SMALLEST_RETRY) => {
                    log::debug!("a tile of {:?} voxels is made in parts: {e}", batch[0].size);
                    todo.extend(parts_of(batch[0]).into_iter().map(|p| vec![p]));
                    continue;
                }
                other => {
                    if let Some(Err(e)) = other {
                        self.fell_back(&e);
                    }
                    let votes = at.iter().map(|&at| self.votes_cpu(volume, at, mask, cancel)).collect::<Result<Vec<_>>>()?;
                    (votes, false)
                }
            };
            used_gpu &= by_card;
            for (tile, votes) in batch.into_iter().zip(votes) {
                cancel.check()?;
                let (classes, u) = votes.smooth(tile, reach, mask);
                each(tile, classes, votes.first_of(tile, mask), u);
            }
        }
        Ok(used_gpu)
    }

    /// The classes of some small boxes, and those of the
    /// first pass when the neighbours are used, with few waits for the card: for looks at many places
    /// of a scan. Voxels outside the mask get the class 0.
    pub(crate) fn classify_boxes(
        &self,
        volume: &Volume,
        boxes: &[VoxelBox],
        mask: Option<&BitMask>,
        cancel: &CancelToken,
        mut each: impl FnMut(VoxelBox, Vec<u8>, Option<Vec<u8>>),
    ) -> Result<()> {
        if self.uses_neighbours() {
            return self.voted_tiles(volume, boxes, mask, cancel, |at, classes, first, _| each(at, classes, Some(first))).map(|_| ());
        }
        let mut cut = |at: VoxelBox, mut classes: Vec<u8>| -> Result<()> {
            mask.map_or(Ok(()), |m| m.clear_outside(at, &mut classes))?;
            each(at, classes, None);
            Ok(())
        };
        if let Some(gpu) = &self.gpu
            && let Some(forest) = &gpu.forest
        {
            let mut done: Vec<(VoxelBox, Vec<u8>)> = Vec::with_capacity(boxes.len());
            let made = batches(boxes, |t| self.label_cost(t))
                .into_iter()
                .try_for_each(|b| self.forest_batch(gpu, forest, volume, b, false, cancel, |at, classes, _| done.push((at, classes))));
            match made {
                Ok(()) => return done.into_iter().try_for_each(|(at, classes)| cut(at, classes)),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => self.fell_back(&e),
            }
        }
        boxes.iter().try_for_each(|&at| cut(at, self.run_cpu(volume, at, mask, cancel)?.labels.data))
    }

    /// The votes of the last pass for the voxels of `at`, on the processor.
    fn votes_cpu(&self, volume: &Volume, at: VoxelBox, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Votes> {
        let first_at = self.second.as_ref().map_or(at, |s| votes_box(at, &s.context, volume.dims()));
        let features = rvox_features::compute_region(volume, first_at, &self.set, self.window, cancel)?;
        let first = Votes::from_features(first_at, self.voting.as_ref().unwrap_or(&self.forest), &features);
        match &self.second {
            None => Ok(first),
            Some(s) => {
                let votes = second_votes(&first, &features, at, &s.context, &s.forest, mask, cancel)?;
                Ok(Votes { first: Some(first.first_of(at, None)), ..votes })
            }
        }
    }

    /// The context features of the voxels of `core` with the votes of this classifier, which has one
    /// pass: what a second pass is trained on.
    pub(crate) fn context(&self, volume: &Volume, core: VoxelBox, context: &FeatureSet, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Vec<BlockF32>> {
        if let Some(card) = self.cards().first() {
            match card.context(volume, core, &self.set, self.window, context, mask, cancel) {
                Ok(c) => return Ok(c),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => self.fell_back(&e),
            }
        }
        let at = votes_box(core, context, volume.dims());
        let features = rvox_features::compute_region(volume, at, &self.set, self.window, cancel)?;
        context_features(&Votes::from_features(at, &self.forest, &features), core, context, mask, cancel)
    }

    /// The votes of some boxes from the graphics card, with one wait: with the fast shader, else
    /// with the general one. `None`: there is no card, or a forest of a second pass that does not
    /// fit the fast one.
    fn votes_gpu(&self, volume: &Volume, at: &[VoxelBox], mask: Option<&BitMask>, cancel: &CancelToken) -> Option<Result<Vec<Votes>>> {
        let gpu = self.gpu.as_ref()?;
        let forest = gpu.forest.as_ref()?;
        if let Err(e) = at.iter().try_for_each(|&at| self.check_memory(at)) {
            return Some(Err(e));
        }
        if let Some(card) = self.cards().first() {
            return Some(card.votes(volume, at, &self.set, self.window, mask, cancel));
        }
        if self.second.is_some() {
            return None;
        }
        let mut votes = Vec::with_capacity(at.len());
        let made = self.forest_batch(gpu, forest, volume, at, true, cancel, |at, _, probs| {
            let n = at.voxels();
            votes.push(Votes::from_probs(at, self.forest.num_classes as usize, |c, v| probs[c * n + v]));
        });
        Some(made.map(|()| votes))
    }

    fn run_cpu(&self, volume: &Volume, region: VoxelBox, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Prediction> {
        let fits = |t: [u32; 3]| rvox_features::largest_input(&self.set, t) <= CPU_MAX_INPUT_VOXELS;
        let side = CPU_TILE_SIDE.min(self.tile_limit.unwrap_or(u32::MAX));
        let tiles = plan_tiles(region, side, fits)
            .ok_or_else(|| Error::invalid("the largest feature scale is too large, choose smaller scales"))?;
        let tiles = masked_boxes(tiles, mask, cancel)?;

        let mut labels: BlockU8 = Block::new(region.size);
        let mut unsure: BlockF32 = Block::new(region.size);
        for tile in tiles {
            cancel.check()?;
            let features = rvox_features::compute_region(volume, tile, &self.set, self.window, cancel)?;
            let (classes, u) = rvox_forest::classify_blocks(&self.forest, &features, cancel)?;
            paste(&mut labels, region, tile, &classes.data);
            paste(&mut unsure, region, tile, &u.data);
        }
        Ok(Prediction { labels, uncertainty: Some(unsure), first: None, changes: None, used_gpu: false })
    }
}

/// Split `tiles` into runs that the card gets at once, each of at most [`BATCH_BYTES`] by `cost`
/// (a single larger tile is a run of its own). The processor waits once for each run, not once for
/// each tile: in the window a wait lasts until the next picture is on the screen, 30 to 90 ms.
fn batches(tiles: &[VoxelBox], cost: impl Fn(VoxelBox) -> u128) -> Vec<&[VoxelBox]> {
    let mut out = Vec::new();
    let (mut from, mut bytes) = (0, 0u128);
    for (i, &t) in tiles.iter().enumerate() {
        let more = cost(t);
        if i > from && bytes.saturating_add(more) > BATCH_BYTES {
            out.push(&tiles[from..i]);
            (from, bytes) = (i, 0);
        }
        bytes = bytes.saturating_add(more);
    }
    if from < tiles.len() {
        out.push(&tiles[from..]);
    }
    out
}

/// Shrink output boxes only. Feature and neighbourhood readers still see the original
/// volume and mask, so a boundary voxel keeps its full context.
fn masked_boxes(tiles: Vec<VoxelBox>, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Vec<VoxelBox>> {
    match mask {
        Some(m) => crate::scan::crop_masked_tiles(tiles, m, cancel),
        None => Ok(tiles),
    }
}

/// Cut `region` into tiles of at most `side` voxels per axis that all pass `fits`. The
/// longest side is halved until the tile fits (z first when sides are equal). `None` when
/// not even one voxel fits.
fn plan_tiles(region: VoxelBox, side: u32, fits: impl Fn([u32; 3]) -> bool) -> Option<Vec<VoxelBox>> {
    let mut tile = region.size.map(|s| s.min(side.max(1)));
    while !fits(tile) {
        // `max_by_key` takes the last of equal values: z, then y, then x.
        let axis = (0..3).max_by_key(|&a| tile[a])?;
        if tile[axis] <= 1 {
            return None;
        }
        tile[axis] = tile[axis].div_ceil(2);
    }
    let size = Dims::new(region.size[0], region.size[1], region.size[2]);
    let mut tiles = VoxelBox::tiles(size, tile);
    for t in &mut tiles {
        for (o, start) in t.origin.iter_mut().zip(region.origin) {
            *o += start;
        }
    }
    Some(tiles)
}

/// The tile cut in the middle of each side that is longer than one voxel.
fn parts_of(tile: VoxelBox) -> Vec<VoxelBox> {
    let half = tile.size.map(|s| s.div_ceil(2).max(1));
    let mut parts = VoxelBox::tiles(Dims::new(tile.size[0], tile.size[1], tile.size[2]), half);
    for p in &mut parts {
        p.origin = [0, 1, 2].map(|a| p.origin[a] + tile.origin[a]);
    }
    parts
}

/// Copy the values of one tile (layout of the tile box) into the block of the region.
fn paste<T: Copy>(out: &mut Block<T>, region: VoxelBox, tile: VoxelBox, values: &[T]) {
    let [sx, sy, sz] = tile.size;
    let off = [0, 1, 2].map(|a| tile.origin[a] - region.origin[a]);
    let mut lines = values.chunks_exact(sx as usize);
    for z in 0..sz {
        for y in 0..sy {
            let Some(line) = lines.next() else { return };
            let at = out.index(off[0], off[1] + y, off[2] + z);
            out.data[at..at + line.len()].copy_from_slice(line);
        }
    }
}

/// Uncertainty of every voxel from the class probabilities of the graphics card
/// (`probs[class * voxels + voxel]`).
///
/// Formula: `uncertainty = 1 - (p1 - p2)`, the same as on the processor, where `p1` is the
/// largest and `p2` the second largest class probability of the voxel. In words: how close
/// the second choice is to the first one; 0 is a clear answer, 1 a tie. Example:
/// (0.7, 0.2, 0.1) gives `1 - 0.5 = 0.5`.
fn uncertainty(probs: &[f32], voxels: usize, classes: usize) -> Vec<f32> {
    (0..voxels)
        .map(|v| {
            let (mut p1, mut p2) = (0.0f32, 0.0f32);
            for c in 0..classes {
                let p = probs[c * voxels + v];
                if p > p1 {
                    (p1, p2) = (p, p1);
                } else if p > p2 {
                    p2 = p;
                }
            }
            (1.0 - (p1 - p2)).clamp(0.0, 1.0)
        })
        .collect()
}

#[cfg(test)]
#[path = "../examples/common/mod.rs"]
mod training_example;

#[cfg(test)]
mod tests {
    #[test]
    fn training_keeps_own_votes_outside_the_neighbour_mask() {
        use rvox_render::{BackendPref, GpuContext};
        let Ok(g) = GpuContext::new_headless(BackendPref::Auto) else { return };
        let features = training_example::features(false, 1);
        let c = training_example::classifier(&features, 60, 3000, 10);
        let p = Predictor::new(&c, &Compute::gpu(&g.device, &g.queue), IntensityWindow::default()).unwrap();
        let card = p.cards().first().unwrap();
        let dims = Dims::new(20, 19, 18);
        let v = training_example::scan(dims, 60, false);
        let at = VoxelBox::new([5, 6, 7], [3, 2, 2]);
        let empty = BitMask::new(dims);
        let context = SecondPass::new_context(features.neighbourhood);
        let cancel = CancelToken::new();
        let run = |m| card.context(&v, at, &features, IntensityWindow::default(), &context, m, &cancel).unwrap();
        let (plain, masked) = (run(None), run(Some(&empty)));
        assert!(plain.iter().step_by(context.channels() + 1).any(|b| b.data.iter().any(|v| *v > 0.0)));
        for i in (0..plain.len()).step_by(context.channels() + 1) {
            assert_eq!(plain[i].data, masked[i].data);
        }
    }

    use super::*;

    #[test]
    fn tiles_cover_the_region_once() {
        let region = VoxelBox::new([3, 4, 5], [10, 7, 1]);
        let tiles = plan_tiles(region, 4, |_| true).unwrap();
        assert_eq!(tiles.len(), 3 * 2);
        assert_eq!(tiles[0], VoxelBox::new([3, 4, 5], [4, 4, 1]));
        assert_eq!(tiles.iter().map(|t| t.voxels()).sum::<usize>(), 70);
        assert!(tiles.iter().all(|t| region.intersect(t) == *t));
        // A limit on the voxels halves the longest side: 10 x 7 -> 5 x 7 -> 5 x 4.
        let tiles = plan_tiles(region, 100, |t| t[0] * t[1] * t[2] <= 20).unwrap();
        assert_eq!(tiles[0].size, [5, 4, 1]);
        assert!(plan_tiles(region, 100, |_| false).is_none());
    }

    #[test]
    fn batches_keep_the_order_and_the_limit() {
        let tiles = VoxelBox::tiles(Dims::new(10, 1, 1), [1, 1, 1]);
        let third = BATCH_BYTES / 3;
        let runs = batches(&tiles, |t| if t.origin[0] == 4 { 2 * BATCH_BYTES } else { third });
        assert_eq!(runs.iter().map(|r| r.len()).collect::<Vec<_>>(), [3, 1, 1, 3, 2]);
        assert_eq!(runs.concat(), tiles);
        assert!(batches(&[], |_| 1).is_empty());
    }

    #[test]
    fn paste_places_a_tile() {
        let region = VoxelBox::new([1, 1, 1], [4, 3, 2]);
        let mut out: BlockU8 = Block::new(region.size);
        paste(&mut out, region, VoxelBox::new([3, 2, 2], [2, 2, 1]), &[1, 2, 3, 4]);
        assert_eq!((out.get(2, 1, 1), out.get(3, 1, 1), out.get(2, 2, 1), out.get(3, 2, 1)), (1, 2, 3, 4));
        assert_eq!(out.data.iter().filter(|&&v| v != 0).count(), 4);
    }

    #[test]
    fn uncertainty_hand_values() {
        // Two voxels, three classes: (0.7, 0.2, 0.1) and (0.5, 0.5, 0).
        let u = uncertainty(&[0.7, 0.5, 0.2, 0.5, 0.1, 0.0], 2, 3);
        assert!((u[0] - 0.5).abs() < 1e-6);
        assert_eq!(u[1], 1.0);
    }
}
