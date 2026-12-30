//! One graphics card of a run: the thread that keeps it busy.

use super::forest::{ScanForest, TileInput, label_bytes, row_pitch, vote_bytes, vote_words};
use super::smooth::Smoother;
use super::{Done, Shared, block_of, extent, show_labels};
use crate::context::{finish, votes_box};
use crate::groups::Centres;
use crate::smooth::{Votes, grow};
use rvox_core::{BitMask, Block, BlockF32, BlockU8, CancelToken, Dims, Error, FeatureSet, Forest, IntensityWindow, Result, SecondPass, Volume, VoxelBox};
use rvox_features_gpu::{GpuFeatureTile, GpuFeatures, TextureVolume, VoteImages, mask_rows};
use std::collections::VecDeque;
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

/// Tiles that a card has at a time: one in work, the others waiting. More would only make the
/// window wait longer for its turn on the card.
const IN_FLIGHT: usize = 3;
/// The same for a second pass, whose tiles are 8 times as large: about 0.15 s each.
const IN_FLIGHT_SECOND: usize = 2;
/// Longest wait for one tile.
const TIMEOUT: Duration = Duration::from_secs(120);
/// Pause between two looks at the card. (Looking in place of a blocking wait: the wait of wgpu
/// holds a lock that the window needs when it frees a texture.)
const LOOK: Duration = Duration::from_micros(300);

/// What the cards need to know of a classifier.
#[derive(Clone, Copy)]
pub(crate) struct Model<'a> {
    pub forest: &'a Forest,
    /// The forest of the second pass and the features of its vote images.
    pub second: Option<(&'a Forest, &'a FeatureSet)>,
    /// The result is smoothed.
    pub smooth: bool,
}

/// The forest of a second pass on a card.
struct Second {
    forest: ScanForest,
    context: FeatureSet,
}

/// A graphics card with the shaders and the forests of a predictor.
pub(crate) struct CardForest {
    device: wgpu::Device,
    queue: wgpu::Queue,
    features: Arc<GpuFeatures>,
    /// The first pass. It gives votes when something follows it, else classes.
    forest: ScanForest,
    second: Option<Second>,
    /// The last forest again, one that gives votes, when the other one gives classes: for the
    /// slices on screen, which show how unsure each voxel is. Made when it is first needed.
    voting: OnceLock<Option<ScanForest>>,
    /// `None`: the groups of a proposal, which give no votes.
    last: Option<Forest>,
    classes: u32,
    /// The smoothing pipelines; with them the last forest gives votes.
    smooth: Option<Smoother>,
}

impl CardForest {
    /// `None` when a forest does not fit the fast shader.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue, features: Arc<GpuFeatures>, model: Model) -> Result<Option<Self>> {
        let smooth = model.smooth.then(|| Smoother::new(device, queue)).transpose()?;
        let Some(forest) = ScanForest::new(device, queue, model.forest, model.smooth || model.second.is_some(), None)? else { return Ok(None) };
        let second = match model.second {
            None => None,
            Some((f, context)) => match ScanForest::new(device, queue, f, model.smooth, Some(context))? {
                Some(forest) => Some(Second { forest, context: context.clone() }),
                None => return Ok(None),
            },
        };
        let last = Some(model.second.map_or(model.forest, |s| s.0).clone());
        let (device, queue, classes) = (device.clone(), queue.clone(), model.forest.num_classes);
        Ok(Some(Self { device, queue, features, forest, second, voting: OnceLock::new(), last, classes, smooth }))
    }

    /// The groups of a proposal in place of a forest.
    pub(crate) fn of_groups(device: &wgpu::Device, queue: &wgpu::Queue, features: Arc<GpuFeatures>, centres: &Centres) -> Result<Self> {
        let forest = ScanForest::of_centres(device, queue, centres)?;
        let classes = u32::from(centres.group.iter().copied().max().unwrap_or(0));
        Ok(Self { device: device.clone(), queue: queue.clone(), features, forest, second: None, voting: OnceLock::new(), last: None, classes, smooth: None })
    }

    /// The labels of the voxels of some boxes, read back with one wait: the groups of the slices on
    /// screen. `each` takes the labels of one box after the other.
    ///
    /// All boxes go to the card before the first look at it. A wait lasts until the card is done
    /// with everything in its queue, the frames of the window too: about 90 ms in the window, for
    /// work of 2 ms. A wait for each box made a slice of 1024 x 1024 voxels take 3.3 s.
    pub(crate) fn labels(
        &self,
        volume: &Volume,
        boxes: &[VoxelBox],
        set: &FeatureSet,
        window: IntensityWindow,
        cancel: &CancelToken,
        mut each: impl FnMut(VoxelBox, BlockU8),
    ) -> Result<()> {
        let CardForest { device, queue, .. } = self;
        let _keep = self.features.keep_buffers();
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        use wgpu::BufferUsages as U;
        let buffer = |size, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some("rvox labels"), size, usage, mapped_at_creation: false });
        // The labels of all boxes, one after the other. (The sizes are multiples of 4.)
        let total = boxes.iter().map(|b| label_bytes(b.size)).sum();
        let staging = buffer(total, U::COPY_DST | U::MAP_READ);
        let mut from = 0;
        let made = boxes.iter().try_for_each(|&at| {
            cancel.check()?;
            let bytes = label_bytes(at.size);
            let labels = buffer(bytes, U::STORAGE | U::COPY_SRC | U::COPY_DST);
            self.classify(&|at| self.compute(volume, at, set, window), volume.dims(), at, None, &self.forest, &labels)?;
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox labels") });
            encoder.copy_buffer_to_buffer(&labels, 0, &staging, from, bytes);
            queue.submit([encoder.finish()]);
            from += bytes;
            Ok::<_, Error>(())
        });
        let state = Arc::new(AtomicU8::new(WORKING));
        let note = state.clone();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| note.store(if r.is_ok() { READY } else { FAILED }, Ordering::Release));
        if let Some(e) = [validation.pop(), memory.pop()].map(pollster::block_on).into_iter().flatten().next() {
            return Err(Error::Gpu(format!("the groups of a part of the scan could not be made: {e}")));
        }
        made?;
        wait_for(device, &state)?;
        cancel.check()?;
        let data = staging.slice(..).get_mapped_range().map_err(|e| Error::Gpu(format!("could not map the labels: {e}")))?;
        let mut from = 0;
        for &at in boxes {
            let bytes = label_bytes(at.size) as usize;
            each(at, block_of(at.size, &data[from..from + bytes], row_pitch(at.size[0])));
            from += bytes;
        }
        Ok(())
    }

    /// The last forest in the form that gives votes.
    fn voting(&self) -> Result<&ScanForest> {
        let last = self.second.as_ref().map_or(&self.forest, |s| &s.forest);
        if last.gives_votes() {
            return Ok(last);
        }
        let context = self.second.as_ref().map(|s| &s.context);
        let made = self.voting.get_or_init(|| {
            let forest = self.last.as_ref()?;
            ScanForest::new(&self.device, &self.queue, forest, true, context).unwrap_or_else(|e| {
                log::warn!("the votes shader could not be made: {e}");
                None
            })
        });
        made.as_ref().ok_or_else(|| Error::Gpu("the votes shader could not be made".into()))
    }

    /// Queue both passes for the voxels of `out`. `features_of` gives the image features of a box.
    /// `last` is the last forest; its classes or votes go into `to`.
    fn classify(
        &self,
        features_of: &dyn Fn(VoxelBox) -> Result<GpuFeatureTile>,
        dims: Dims,
        out: VoxelBox,
        mask: Option<&BitMask>,
        last: &ScanForest,
        to: &wgpu::Buffer,
    ) -> Result<()> {
        let Some(second) = &self.second else {
            let values = features_of(out)?;
            last.run(TileInput { features: &values.buffer, at: out, context: None }, out, to);
            self.features.recycle(values);
            return Ok(());
        };
        use wgpu::BufferUsages as U;
        // The first pass is made for the tile and all voxels whose votes the context needs.
        let at = votes_box(out, &second.context, dims);
        let values = features_of(at)?;
        let votes = self.features.work_buffer("rvox first votes", vote_bytes(at.size, self.classes), U::STORAGE | U::COPY_DST);
        self.forest.run(TileInput { features: &values.buffer, at, context: None }, at, &votes);
        let bits = mask.map(|m| self.mask_buffer(m, at));
        let context = self.features.compute_votes_to_buffer(&self.images(&votes, at, dims, bits.as_ref()), &self.image_bytes(), out, &second.context)?;
        last.run(TileInput { features: &values.buffer, at, context: Some((&context.buffer, &votes, mask.is_some())) }, out, to);
        self.features.recycle(values);
        self.features.recycle(context);
        self.features.recycle_buffer(votes);
        Ok(())
    }

    /// The features of a box, queued.
    fn compute(&self, volume: &Volume, at: VoxelBox, set: &FeatureSet, window: IntensityWindow) -> Result<GpuFeatureTile> {
        if set.is_reduced() {
            self.features.compute_levels_to_buffer(&rvox_features::tile_levels(volume, at, set, window)?, window, set)
        } else {
            self.features.compute_raw_to_buffer(&rvox_features::tile_input_raw(volume, at, set), window, set)
        }
    }

    /// The votes of the last pass for the voxels of some boxes, read back with one wait: for the
    /// slices on screen, which are smoothed on the processor. See [`labels`](Self::labels) for why
    /// there is one wait.
    pub(crate) fn votes(&self, volume: &Volume, boxes: &[VoxelBox], set: &FeatureSet, window: IntensityWindow, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Vec<Votes>> {
        let CardForest { device, queue, classes, .. } = self;
        let last = self.voting()?;
        let _keep = self.features.keep_buffers();
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        use wgpu::BufferUsages as U;
        let buffer = |size, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some("rvox votes"), size, usage, mapped_at_creation: false });
        // The votes of all boxes, one after the other.
        let total = boxes.iter().map(|b| vote_bytes(b.size, *classes)).sum();
        let staging = buffer(total, U::COPY_DST | U::MAP_READ);
        let mut from = 0;
        let made = boxes.iter().try_for_each(|&at| {
            cancel.check()?;
            let bytes = vote_bytes(at.size, *classes);
            let votes = buffer(bytes, U::STORAGE | U::COPY_SRC | U::COPY_DST);
            self.classify(&|at| self.compute(volume, at, set, window), volume.dims(), at, mask, last, &votes)?;
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox votes") });
            encoder.copy_buffer_to_buffer(&votes, 0, &staging, from, bytes);
            queue.submit([encoder.finish()]);
            from += bytes;
            Ok::<_, Error>(())
        });
        let state = Arc::new(AtomicU8::new(WORKING));
        let note = state.clone();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| note.store(if r.is_ok() { READY } else { FAILED }, Ordering::Release));
        if let Some(e) = [validation.pop(), memory.pop()].map(pollster::block_on).into_iter().flatten().next() {
            return Err(Error::Gpu(format!("the votes of a part of the scan could not be made: {e}")));
        }
        made?;
        wait_for(device, &state)?;
        cancel.check()?;
        let data = staging.slice(..).get_mapped_range().map_err(|e| Error::Gpu(format!("could not map the votes: {e}")))?;
        let mut from = 0;
        Ok(boxes
            .iter()
            .map(|&at| {
                let bytes = vote_bytes(at.size, *classes) as usize;
                let votes = votes_of(at, *classes, &data[from..from + bytes]);
                from += bytes;
                votes
            })
            .collect())
    }

    /// The context features of the voxels of `core` with the votes of this one-pass classifier.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn context(&self, volume: &Volume, core: VoxelBox, set: &FeatureSet, window: IntensityWindow, context: &FeatureSet, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Vec<BlockF32>> {
        let at = votes_box(core, context, volume.dims());
        let (votes, smoothed) = self.votes_and(volume, at, set, window, mask, Some((core, context)), cancel)?;
        Ok(finish(&votes, core, context.channels(), smoothed, mask.is_some()))
    }

    /// The votes of one box, and the smoothed vote images of a box within it.
    #[allow(clippy::too_many_arguments)]
    fn votes_and(
        &self,
        volume: &Volume,
        at: VoxelBox,
        set: &FeatureSet,
        window: IntensityWindow,
        mask: Option<&BitMask>,
        context: Option<(VoxelBox, &FeatureSet)>,
        cancel: &CancelToken,
    ) -> Result<(Votes, Vec<BlockF32>)> {
        cancel.check()?;
        let CardForest { device, queue, classes, .. } = self;
        let last = self.voting()?;
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        use wgpu::BufferUsages as U;
        let bytes = vote_bytes(at.size, *classes);
        let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some("rvox votes"), size: bytes, usage, mapped_at_creation: false });
        let (votes, staging) = (buffer(U::STORAGE | U::COPY_SRC | U::COPY_DST), buffer(U::COPY_DST | U::MAP_READ));
        let made = self.classify(&|at| self.compute(volume, at, set, window), volume.dims(), at, mask, last, &votes);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox votes") });
        encoder.copy_buffer_to_buffer(&votes, 0, &staging, 0, bytes);
        queue.submit([encoder.finish()]);
        let state = Arc::new(AtomicU8::new(WORKING));
        let note = state.clone();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| note.store(if r.is_ok() { READY } else { FAILED }, Ordering::Release));
        if let Some(e) = [validation.pop(), memory.pop()].map(pollster::block_on).into_iter().flatten().next() {
            return Err(Error::Gpu(format!("the votes of a part of the scan could not be made: {e}")));
        }
        made?;
        let smoothed = match context {
            Some((core, context)) => {
                let bits = mask.map(|m| self.mask_buffer(m, at));
                let smoothed = self.features.compute_votes_to_buffer(&self.images(&votes, at, volume.dims(), bits.as_ref()), &self.image_bytes(), core, context)?;
                self.features.read_back(&smoothed)?
            }
            None => Vec::new(),
        };
        wait_for(device, &state)?;
        let data = staging.slice(..).get_mapped_range().map_err(|e| Error::Gpu(format!("could not map the votes: {e}")))?;
        Ok((votes_of(at, *classes, &data), smoothed))
    }

    /// The mask of the voxels of a box, for `VoteImages`.
    fn mask_buffer(&self, mask: &BitMask, at: VoxelBox) -> wgpu::Buffer {
        use wgpu::BufferUsages as U;
        let rows = mask_rows(mask, at);
        let size = rows.len() as u64 * 4;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("rvox mask rows"), size, usage: U::STORAGE | U::COPY_DST, mapped_at_creation: false });
        self.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&rows));
        buffer
    }

    /// The vote images in the votes of a voxel: byte 0 is its class, byte 1 + c the vote of class c.
    fn image_bytes(&self) -> Vec<u32> {
        (1..=SecondPass::images(self.classes as usize) as u32).collect()
    }

    fn images<'a>(&self, votes: &'a wgpu::Buffer, at: VoxelBox, dims: Dims, mask: Option<&'a wgpu::Buffer>) -> VoteImages<'a> {
        VoteImages { votes, words: vote_words(self.classes), at, dims, mask }
    }
}

/// The votes of the voxels of a box from the bytes that the card wrote: for each voxel its own
/// class, then the vote of each class.
fn votes_of(at: VoxelBox, classes: u32, data: &[u8]) -> Votes {
    let n = at.voxels();
    let words = vote_words(classes) as usize * 4;
    let classes = classes as usize;
    let own = data.chunks_exact(words).map(|v| v[0]).collect();
    let mut out = vec![0u8; classes * n];
    for (v, bytes) in data.chunks_exact(words).enumerate() {
        for c in 0..classes {
            out[c * n + v] = bytes[1 + c];
        }
    }
    Votes { at, classes, own, votes: out }
}

/// Wait until the work of the card set `state`.
fn wait_for(device: &wgpu::Device, state: &AtomicU8) -> Result<()> {
    let start = Instant::now();
    loop {
        match state.load(Ordering::Acquire) {
            READY => return Ok(()),
            FAILED => return Err(Error::Gpu("the labels of a tile could not be read back".into())),
            _ => {}
        }
        device.poll(wgpu::PollType::Poll).map_err(|e| Error::Gpu(format!("waiting for the GPU: {e}")))?;
        if start.elapsed() > TIMEOUT {
            return Err(Error::Gpu("the graphics card does not answer (is the driver hung?)".into()));
        }
        if state.load(Ordering::Acquire) == WORKING {
            std::thread::sleep(LOOK);
        }
    }
}

const WORKING: u8 = 0;
const READY: u8 = 1;
const FAILED: u8 = 2;

/// A tile that the card works on.
struct Flight {
    tile: VoxelBox,
    state: Arc<AtomicU8>,
    /// The copy of the labels for the processor.
    staging: Option<wgpu::Buffer>,
}

pub(super) struct Card<'a> {
    parts: &'a CardForest,
    shared: &'a Shared<'a>,
    /// The overlay is on this card, at full resolution and without a mask: the card copies the
    /// labels into it.
    shows: bool,
    /// The scan is on this card.
    texture: Option<TextureVolume>,
    to_file: Option<SyncSender<Done>>,
    flights: VecDeque<Flight>,
    /// Time that this thread spent on handing over tiles, and on waiting for them.
    spent: [Duration; 2],
}

impl<'a> Card<'a> {
    pub(super) fn new(parts: &'a CardForest, shared: &'a Shared<'a>, main: bool, to_file: Option<SyncSender<Done>>) -> Result<Self> {
        let show = shared.request.show.filter(|_| main);
        let texture = show
            .and_then(|s| s.volume.as_ref())
            .map(|(view, max)| parts.features.texture_volume(view, shared.request.volume.dims(), *max, shared.p.window()))
            .transpose()?;
        let shows = show.is_some() && shared.reduce.factor == 1 && shared.mask.is_none();
        Ok(Self { parts, shared, shows, texture, to_file, flights: VecDeque::new(), spent: [Duration::ZERO; 2] })
    }

    /// Do tiles until there are none left. After an error the tiles in work are given back.
    pub(super) fn run(&mut self) -> Result<()> {
        let mut any = false;
        let features = self.parts.features.clone();
        let _keep = features.keep_buffers();
        let end = self.work(&mut any);
        for f in self.flights.drain(..) {
            self.shared.give_back(f.tile);
        }
        log::debug!("card: {:.2} s handing over tiles, {:.2} s waiting for them", self.spent[0].as_secs_f32(), self.spent[1].as_secs_f32());
        if any && let Ok(mut s) = self.shared.sum.lock() {
            s.cards += 1;
        }
        end
    }

    fn work(&mut self, any: &mut bool) -> Result<()> {
        let most = if self.parts.second.is_some() { IN_FLIGHT_SECOND } else { IN_FLIGHT };
        loop {
            while self.flights.len() < most
                && let Some(tile) = self.shared.next()
            {
                match self.even_tile(tile) {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(e) => {
                        self.shared.give_back(tile);
                        return Err(e);
                    }
                }
                let start = Instant::now();
                let flight = self.submit(tile);
                self.spent[0] += start.elapsed();
                match flight {
                    Ok(flight) => self.flights.push_back(flight),
                    Err(e) => {
                        self.shared.give_back(tile);
                        return Err(e);
                    }
                }
            }
            // The oldest tile stays in the list until it is done, so that an error gives it back.
            let Some(first) = self.flights.front() else { return Ok(()) };
            let start = Instant::now();
            self.wait(first)?;
            self.spent[1] += start.elapsed();
            let Some(flight) = self.flights.pop_front() else { return Ok(()) };
            if let Err(e) = self.deliver(&flight) {
                self.shared.give_back(flight.tile);
                return Err(e);
            }
            *any = true;
            let from_texture = u32::from(self.texture.is_some());
            self.shared.done(flight.tile, |s| s.from_texture += from_texture);
        }
    }

    /// Record all work of a tile and hand it to the card.
    fn submit(&self, tile: VoxelBox) -> Result<Flight> {
        let CardForest { device, queue, features, forest, second, classes, smooth, .. } = self.parts;
        let (set, volume, window) = (self.shared.p.features(), self.shared.request.volume, self.shared.p.window());
        let reach = self.shared.p.reach();
        // With smoothing: the votes are made for the tile and its neighbours.
        let at = grow(tile, reach, volume.dims());
        self.shared.p.check_memory(at)?;
        let features_of = |at: VoxelBox| {
            if let Some(texture) = &self.texture {
                features.compute_texture_to_buffer(texture, at, set)
            } else {
                self.parts.compute(volume, at, set, window)
            }
        };

        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        use wgpu::BufferUsages as U;
        let bytes = label_bytes(tile.size);
        let buffer = |label, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: bytes, usage, mapped_at_creation: false });
        let labels = buffer("rvox scan labels", U::STORAGE | U::COPY_SRC | U::COPY_DST);
        let votes = smooth.as_ref().map(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rvox scan votes"),
                size: vote_bytes(at.size, *classes),
                usage: U::STORAGE | U::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let last = second.as_ref().map_or(forest, |s| &s.forest);
        let made = self.parts.classify(&features_of, volume.dims(), at, self.shared.mask, last, votes.as_ref().unwrap_or(&labels));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox scan labels") });
        if let (Some(smooth), Some(votes)) = (smooth, &votes) {
            smooth.record(&mut encoder, votes, &labels, at, tile, reach, *classes, self.shared.mask);
        }
        if self.shows
            && let Some(show) = self.shared.request.show
        {
            let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row_pitch(tile.size[0])), rows_per_image: Some(tile.size[1]) };
            let [x, y, z] = tile.origin;
            encoder.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo { buffer: &labels, layout },
                wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x, y, z }, ..show.labels.as_image_copy() },
                extent(tile.size),
            );
        }
        // Back to the processor only when somebody there needs them.
        let staging = (self.to_file.is_some() || !self.shows).then(|| buffer("rvox scan readback", U::COPY_DST | U::MAP_READ));
        if let Some(staging) = &staging {
            encoder.copy_buffer_to_buffer(&labels, 0, staging, 0, bytes);
        }
        queue.submit([encoder.finish()]);
        let state = Arc::new(AtomicU8::new(WORKING));
        let note = state.clone();
        match &staging {
            Some(s) => s.slice(..).map_async(wgpu::MapMode::Read, move |r| note.store(if r.is_ok() { READY } else { FAILED }, Ordering::Release)),
            None => queue.on_submitted_work_done(move || note.store(READY, Ordering::Release)),
        }
        let e = [validation.pop(), memory.pop()].map(pollster::block_on).into_iter().flatten().next();
        match e {
            Some(e) => Err(Error::Gpu(format!("a tile of the scan could not be classified: {e}"))),
            None => made.map(|()| Flight { tile, state, staging }),
        }
    }

    fn wait(&self, flight: &Flight) -> Result<()> {
        wait_for(&self.parts.device, &flight.state)
    }

    /// Take the labels of a finished tile to the overlay of another card and to the file.
    fn deliver(&self, flight: &Flight) -> Result<()> {
        let Some(staging) = &flight.staging else { return Ok(()) };
        let pitch = row_pitch(flight.tile.size[0]);
        if self.shared.mask.is_some() {
            return self.deliver_cut(flight, staging, pitch);
        }
        let labels = {
            let data = staging.slice(..).get_mapped_range().map_err(|e| Error::Gpu(format!("could not map the labels: {e}")))?;
            if !self.shows
                && let Some(show) = self.shared.request.show
                && let Some(queue) = self.shared.p.main_queue()
            {
                show_labels(queue, &show.labels, &self.shared.reduce, flight.tile, &data, pitch);
            }
            self.to_file.as_ref().map(|_| block_of(flight.tile.size, &data, pitch))
        };
        staging.unmap();
        if let (Some(file), Some(labels)) = (&self.to_file, labels) {
            let _ = file.send(Done { tile: flight.tile, labels });
        }
        Ok(())
    }

    /// [`deliver`](Self::deliver) with a mask: its voxels are cut out first.
    fn deliver_cut(&self, flight: &Flight, staging: &wgpu::Buffer, pitch: u32) -> Result<()> {
        let mut labels = {
            let data = staging.slice(..).get_mapped_range().map_err(|e| Error::Gpu(format!("could not map the labels: {e}")))?;
            block_of(flight.tile.size, &data, pitch)
        };
        staging.unmap();
        self.shared.cut(flight.tile, &mut labels)?;
        if let Some(show) = self.shared.request.show
            && let Some(queue) = self.shared.p.main_queue()
        {
            show_labels(queue, &show.labels, &self.shared.reduce, flight.tile, &labels.data, flight.tile.size[0]);
        }
        if let Some(file) = &self.to_file {
            let _ = file.send(Done { tile: flight.tile, labels });
        }
        Ok(())
    }

    /// A tile whose voxels, and all that the features see around them, have one grey value: all
    /// its voxels have the same features and so the same class. One small box is classified and
    /// the tile is filled. True when it was such a tile.
    ///
    /// Not for a set with a reduced copy: its enlargement weights the equal values with shares
    /// that depend on the place, which can change their last bit.
    fn even_tile(&self, tile: VoxelBox) -> Result<bool> {
        let (p, request) = (self.shared.p, &self.shared.request);
        if p.features().is_reduced() {
            return Ok(false);
        }
        // The voxels that vote for the tile count too, in both passes.
        let around = [0, 1, 2].map(|a| p.features().halo()[a].saturating_add(p.reach()[a]).saturating_add(p.context_margin()[a]));
        let Some(value) = even_value(request.volume, tile, around) else { return Ok(false) };
        let known = self.shared.even.lock().ok().and_then(|m| m.get(&value).copied());
        let label = match known {
            Some(l) => l,
            None => {
                let one = p.run(request.volume, VoxelBox::new(tile.origin, [1; 3]), self.shared.cancel, false)?;
                let l = one.labels.data[0];
                if let Ok(mut m) = self.shared.even.lock() {
                    m.insert(value, l);
                }
                l
            }
        };
        let mut labels = Block { size: tile.size, data: vec![label; tile.voxels()] };
        self.shared.cut(tile, &mut labels)?;
        if let Some(show) = request.show
            && let Some(queue) = p.main_queue()
        {
            show_labels(queue, &show.labels, &self.shared.reduce, tile, &labels.data, tile.size[0]);
        }
        if let Some(file) = &self.to_file {
            let _ = file.send(Done { tile, labels });
        }
        self.shared.done(tile, |s| s.even_tiles += 1);
        Ok(true)
    }
}

/// The one raw value of the tile and the voxels up to `halo` around it, when there is only one.
/// (Past the edge of the scan the features see the nearest voxel of the scan.)
fn even_value(volume: &Volume, tile: VoxelBox, halo: [u32; 3]) -> Option<u32> {
    let dims = volume.dims();
    let end = dims.as_array();
    let from = [0, 1, 2].map(|a| tile.origin[a].saturating_sub(halo[a]) as usize);
    let to = [0, 1, 2].map(|a| (tile.origin[a] + tile.size[a]).saturating_add(halo[a]).min(end[a]) as usize);
    fn same<T: Copy + PartialEq + Into<u32>>(data: &[T], nx: usize, ny: usize, from: [usize; 3], to: [usize; 3]) -> Option<u32> {
        let row = |y: usize, z: usize| {
            let start = nx * (y + ny * z);
            &data[start + from[0]..start + to[0]]
        };
        let first = *row(from[1], from[2]).first()?;
        // Real data differs in the first row, so this is a look at a few voxels only.
        let all = (from[2]..to[2]).all(|z| (from[1]..to[1]).all(|y| row(y, z).iter().all(|&v| v == first)));
        all.then(|| first.into())
    }
    let (nx, ny) = (dims.x as usize, dims.y as usize);
    if let Some(v) = volume.as_u8() { same(v, nx, ny, from, to) } else { same(volume.as_u16()?, nx, ny, from, to) }
}
