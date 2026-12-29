//! One graphics card of a run: the thread that keeps it busy.

use super::forest::{ScanForest, label_bytes, row_pitch, vote_bytes, vote_words};
use super::smooth::Smoother;
use super::{Done, Shared, block_of, extent, show_labels};
use crate::smooth::{Votes, grow};
use rvox_core::{Block, CancelToken, Error, FeatureSet, Forest, IntensityWindow, Neighbours, Result, Volume, VoxelBox};
use rvox_features_gpu::{GpuFeatures, TextureVolume};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

/// Tiles that a card has at a time: one in work, the others waiting. More would only make the
/// window wait longer for its turn on the card.
const IN_FLIGHT: usize = 3;
/// Longest wait for one tile.
const TIMEOUT: Duration = Duration::from_secs(120);
/// Pause between two looks at the card. (Looking in place of a blocking wait: the wait of wgpu
/// holds a lock that the window needs when it frees a texture.)
const LOOK: Duration = Duration::from_micros(300);

/// A graphics card with the shaders and the forest of a predictor.
pub(crate) struct CardForest {
    device: wgpu::Device,
    queue: wgpu::Queue,
    features: Arc<GpuFeatures>,
    forest: ScanForest,
    classes: u32,
    /// The smoothing pipelines; with them the forest gives votes.
    smooth: Option<Smoother>,
}

impl CardForest {
    /// `None` when the forest does not fit the fast shader. `neighbours`: whether the result
    /// is smoothed.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue, features: Arc<GpuFeatures>, forest: &Forest, neighbours: Neighbours) -> Result<Option<Self>> {
        let classes = forest.num_classes;
        let smooth = (neighbours.smoothing() > 0).then(|| Smoother::new(device, queue)).transpose()?;
        let forest = ScanForest::new(device, queue, forest, smooth.is_some())?;
        Ok(forest.map(|forest| Self { device: device.clone(), queue: queue.clone(), features, forest, classes, smooth }))
    }

    /// The features of a box, queued.
    fn compute(&self, volume: &Volume, at: VoxelBox, set: &FeatureSet, window: IntensityWindow) -> Result<rvox_features_gpu::GpuFeatureTile> {
        if set.is_reduced() {
            self.features.compute_levels_to_buffer(&rvox_features::tile_levels(volume, at, set, window)?, window, set)
        } else {
            self.features.compute_raw_to_buffer(&rvox_features::tile_input_raw(volume, at, set), window, set)
        }
    }

    /// The votes of the voxels of `at`, read back: for the slices on screen, which are
    /// smoothed on the processor. The card must have been made for smoothing.
    pub(crate) fn votes(&self, volume: &Volume, at: VoxelBox, set: &FeatureSet, window: IntensityWindow, cancel: &CancelToken) -> Result<Votes> {
        cancel.check()?;
        let CardForest { device, queue, forest, classes, .. } = self;
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let values = self.compute(volume, at, set, window)?;
        use wgpu::BufferUsages as U;
        let bytes = vote_bytes(at.size, *classes);
        let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some("rvox votes"), size: bytes, usage, mapped_at_creation: false });
        let (votes, staging) = (buffer(U::STORAGE | U::COPY_SRC | U::COPY_DST), buffer(U::COPY_DST | U::MAP_READ));
        forest.run(&values.buffer, at.size, &votes);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox votes") });
        encoder.copy_buffer_to_buffer(&votes, 0, &staging, 0, bytes);
        queue.submit([encoder.finish()]);
        self.features.recycle(values);
        let state = Arc::new(AtomicU8::new(WORKING));
        let note = state.clone();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| note.store(if r.is_ok() { READY } else { FAILED }, Ordering::Release));
        if let Some(e) = [validation.pop(), memory.pop()].map(pollster::block_on).into_iter().flatten().next() {
            return Err(Error::Gpu(format!("the votes of a part of the scan could not be made: {e}")));
        }
        wait_for(device, &state)?;
        let data = staging.slice(..).get_mapped_range().map_err(|e| Error::Gpu(format!("could not map the votes: {e}")))?;
        let n = at.voxels();
        let words = vote_words(*classes) as usize * 4;
        let classes = *classes as usize;
        let own = data.chunks_exact(words).map(|v| v[0]).collect();
        let mut out = vec![0u8; classes * n];
        for (v, bytes) in data.chunks_exact(words).enumerate() {
            for c in 0..classes {
                out[c * n + v] = bytes[1 + c];
            }
        }
        Ok(Votes { at, classes, own, votes: out })
    }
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
        loop {
            while self.flights.len() < IN_FLIGHT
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
        let CardForest { device, queue, features, forest, classes, smooth } = self.parts;
        let (set, volume, window) = (self.shared.p.features(), self.shared.request.volume, self.shared.p.window());
        let reach = self.shared.p.reach();
        // With smoothing: the features and the votes are made for the tile and its neighbours.
        let at = grow(tile, reach, volume.dims());
        let values = if let Some(texture) = &self.texture {
            features.compute_texture_to_buffer(texture, at, set)?
        } else {
            self.parts.compute(volume, at, set, window)?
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
        forest.run(&values.buffer, at.size, votes.as_ref().unwrap_or(&labels));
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
        features.recycle(values);
        let state = Arc::new(AtomicU8::new(WORKING));
        let note = state.clone();
        match &staging {
            Some(s) => s.slice(..).map_async(wgpu::MapMode::Read, move |r| note.store(if r.is_ok() { READY } else { FAILED }, Ordering::Release)),
            None => queue.on_submitted_work_done(move || note.store(READY, Ordering::Release)),
        }
        let e = [validation.pop(), memory.pop()].map(pollster::block_on).into_iter().flatten().next();
        match e {
            Some(e) => Err(Error::Gpu(format!("a tile of the scan could not be classified: {e}"))),
            None => Ok(Flight { tile, state, staging }),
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
        // The voxels that vote for the tile count too.
        let around = [0, 1, 2].map(|a| p.features().halo()[a].saturating_add(p.reach()[a]));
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
