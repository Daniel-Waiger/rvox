//! The wgpu side: pipelines, buffers, running the passes and reading results back.

use crate::levels::Enlarge;
use crate::texture::{TextureBlock, TextureRead};
use crate::votes::{VoteBlock, VotesRead};
use crate::plan::{Entry, Pass, Plan, Slot, dispatch_counts, gaussian_kernel, max_core_voxels_for_limits, plan_for_block};
use crate::raw::{UnpackParams, raw_bytes, split_words, upload_bytes};
use bytemuck::{Pod, Zeroable};
use rvox_core::{BlockF32, Error, FeatureSet, IntensityWindow, Result, gaussian_radius};
use rvox_features::RawBlock;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub(crate) const BLUR_WGSL: &str = include_str!("blur.wgsl");
pub(crate) const DERIVE_WGSL: &str = include_str!("derive.wgsl");
pub(crate) const UNPACK_WGSL: &str = include_str!("unpack.wgsl");

/// Passes recorded into one command buffer. Several small submissions instead of one long
/// one keep the driver's watchdog from stopping a big tile.
const PASSES_PER_SUBMIT: usize = 8;

/// Longest wait for the GPU when results are read back.
const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// The uniform block of the blur and derive shaders (`struct Params` in WGSL, 64 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Params {
    pub size: [u32; 3],
    pub dims: u32,
    pub core: [u32; 3],
    pub out_offset: u32,
    pub halo: [u32; 3],
    pub scale: f32,
    pub pair: [u32; 2],
    pub axis: u32,
    pub radius: u32,
}

impl Params {
    pub(crate) fn new(plan: &Plan, pass: &Pass) -> Self {
        Self {
            size: plan.input,
            dims: plan.dims,
            core: plan.core,
            out_offset: pass.out_offset,
            halo: plan.halo,
            scale: pass.scale,
            pair: pass.pair,
            axis: pass.axis,
            radius: if pass.entry == Entry::Blur { gaussian_radius(pass.sigma) } else { 0 },
        }
    }
}

/// Fail early, with a readable message, on a device that cannot run the shaders.
pub(crate) fn check_device_limits(l: &wgpu::Limits) -> Result<()> {
    let ok = l.max_storage_buffers_per_shader_stage >= 3
        && l.max_storage_buffer_binding_size > 0
        && l.max_compute_workgroup_size_x >= crate::plan::WORKGROUP_XY
        && l.max_compute_workgroup_size_y >= crate::plan::WORKGROUP_XY
        && l.max_compute_invocations_per_workgroup >= crate::plan::WORKGROUP_XY * crate::plan::WORKGROUP_XY
        && l.max_compute_workgroups_per_dimension > 0;
    if ok {
        Ok(())
    } else {
        Err(Error::Gpu("this GPU device has no usable compute shaders (needed for GPU features)".into()))
    }
}

/// Large buffers of finished tiles, for the next tile. Making a buffer of 100 MB takes
/// milliseconds: the driver finds the memory and wgpu fills it with zeros. The shaders write
/// every value that they read later, so old contents do not matter; and a buffer can serve the
/// next tile while the card still works on this one, because the card does its work in order.
#[derive(Default)]
struct Scratch {
    /// Number of [`KeepBuffers`] that live.
    users: AtomicUsize,
    free: Mutex<Vec<wgpu::Buffer>>,
}

impl Scratch {
    fn take(&self, size: u64, usage: wgpu::BufferUsages) -> Option<wgpu::Buffer> {
        let mut free = self.free.lock().ok()?;
        // The smallest one that is large enough, but not one much too large: the boxes of a second
        // pass are cut at the edges of the scan and have many sizes. (The shaders take the sizes
        // from their parameters, never from the buffer.)
        let fits = |b: &wgpu::Buffer| b.usage() == usage && b.size() >= size && b.size() <= size.saturating_mul(2);
        let i = (0..free.len()).filter(|&i| fits(&free[i])).min_by_key(|&i| free[i].size())?;
        Some(free.swap_remove(i))
    }

    fn give(&self, buffer: wgpu::Buffer) {
        if self.users.load(Ordering::Relaxed) > 0
            && let Ok(mut free) = self.free.lock()
        {
            // More than one tile needs at once are left-overs of tiles of another size.
            if free.len() >= MAX_FREE {
                free.remove(0);
            }
            free.push(buffer);
        }
    }
}

/// Most buffers that wait for the next tile. A tile with three levels needs 5 for each level.
const MAX_FREE: usize = 24;

/// While this value lives, [`GpuFeatures`] keeps the buffers of a tile for the next one. The
/// memory is given back when it is dropped.
pub struct KeepBuffers<'a>(&'a Scratch);

impl Drop for KeepBuffers<'_> {
    fn drop(&mut self) {
        if self.0.users.fetch_sub(1, Ordering::Relaxed) == 1
            && let Ok(mut free) = self.0.free.lock()
        {
            free.clear();
        }
    }
}

/// Computes image features with compute shaders. Build it once and reuse it for all tiles.
pub struct GpuFeatures {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    /// One pipeline per entry point, in the order of `Entry::ALL`.
    pipelines: Vec<wgpu::ComputePipeline>,
    /// The enlargement of features of a reduced copy.
    enlarge: Enlarge,
    /// Reads tiles from a volume texture.
    texture_read: TextureRead,
    /// Reads tiles from the votes of a classifier; made when first needed.
    votes_read: OnceLock<VotesRead>,
    scratch: Scratch,
}

/// Feature channels of one tile that stay on the GPU.
#[derive(Debug)]
pub struct GpuFeatureTile {
    /// f32 values, usage STORAGE | COPY_SRC. Layout: `index = channel * voxels + voxel`,
    /// `voxel = x + size[0] * (y + size[1] * z)` over the CORE of the tile.
    pub buffer: wgpu::Buffer,
    /// Core size.
    pub size: [u32; 3],
    /// Core voxels.
    pub voxels: u32,
    /// Number of feature channels.
    pub channels: u32,
}

/// The tile as it is uploaded.
pub(crate) enum Source<'a> {
    /// A normalised float block, written straight into the input buffer.
    Float(&'a [f32]),
    /// The raw bytes of a tile; the unpack pass fills the input buffer from them.
    Raw(&'a [u8], UnpackParams),
    /// A volume on the card; the texture pass fills the input buffer from it.
    Texture(TextureBlock<'a>),
    /// Votes of a classifier on the card; the votes pass fills the input buffer from them.
    Votes(VoteBlock<'a>),
}

/// Does a block of this size hold exactly `values` values, at least one?
fn check_block(size: [u32; 3], values: usize) -> Result<()> {
    if size.contains(&0) || size.iter().map(|&v| v as u128).product::<u128>() != values as u128 {
        return Err(Error::invalid(format!("input block {size:?} has {values} values")));
    }
    Ok(())
}

/// The buffers that live while the passes of one tile are recorded.
struct Buffers {
    input: wgpu::Buffer,
    a: wgpu::Buffer,
    b: wgpu::Buffer,
    c: Option<wgpu::Buffer>,
    tensor: Option<wgpu::Buffer>,
    output: wgpu::Buffer,
    /// Filter weights, one buffer per distinct sigma.
    weights: Vec<(u32, wgpu::Buffer)>,
    /// Bound at the weights slot of passes that have no weights.
    no_weights: wgpu::Buffer,
}

impl Buffers {
    fn slot(&self, slot: Slot) -> Result<&wgpu::Buffer> {
        let missing = || Error::other(format!("internal error: no buffer for {slot:?}"));
        Ok(match slot {
            Slot::Input => &self.input,
            Slot::A => &self.a,
            Slot::B => &self.b,
            Slot::C => self.c.as_ref().ok_or_else(missing)?,
            Slot::Tensor => self.tensor.as_ref().ok_or_else(missing)?,
            Slot::Output => &self.output,
        })
    }
}

impl GpuFeatures {
    /// Build the pipelines. `device` and `queue` are cloned (they are cheap handles).
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Self> {
        check_device_limits(&device.limits())?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = |label: &str, source: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let blur = module("rvox features blur", BLUR_WGSL);
        let derive = module("rvox features derive", DERIVE_WGSL);
        let unpack = module("rvox features unpack", UNPACK_WGSL);

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let read = wgpu::BufferBindingType::Storage { read_only: true };
        let write = wgpu::BufferBindingType::Storage { read_only: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rvox features"),
            entries: &[entry(0, wgpu::BufferBindingType::Uniform), entry(1, read), entry(2, write), entry(3, read)],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rvox features"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipelines = Entry::ALL
            .iter()
            .map(|e| {
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(e.name()),
                    layout: Some(&pipeline_layout),
                    module: match e {
                        Entry::Blur => &blur,
                        Entry::Unpack => &unpack,
                        _ => &derive,
                    },
                    entry_point: Some(e.name()),
                    compilation_options: Default::default(),
                    cache: None,
                })
            })
            .collect();
        let enlarge = Enlarge::new(device);
        let texture_read = TextureRead::new(device);
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(Error::Gpu(format!("could not build the feature shaders: {e}")));
        }
        Ok(Self { device: device.clone(), queue: queue.clone(), layout, pipelines, enlarge, texture_read, votes_read: OnceLock::new(), scratch: Scratch::default() })
    }

    /// Keep the buffers of a tile for the next one, for a run over many tiles of one size. Give
    /// the features of each tile back with [`recycle`](Self::recycle).
    pub fn keep_buffers(&self) -> KeepBuffers<'_> {
        self.scratch.users.fetch_add(1, Ordering::Relaxed);
        KeepBuffers(&self.scratch)
    }

    /// The features of a tile are not needed any more: all work that reads them is submitted.
    pub fn recycle(&self, tile: GpuFeatureTile) {
        self.scratch.give(tile.buffer);
    }

    pub(crate) fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub(crate) fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub(crate) fn texture_read(&self) -> &TextureRead {
        &self.texture_read
    }

    pub(crate) fn votes_read(&self) -> &VotesRead {
        self.votes_read.get_or_init(|| VotesRead::new(self))
    }

    pub(crate) fn enlarge(&self) -> &Enlarge {
        &self.enlarge
    }

    /// Same contract as `rvox_features::compute_features`: `input` = core + `set.halo()` on
    /// each side; result = one block per channel of size `input.size - 2*halo`. Reads the
    /// result back and waits for the GPU.
    pub fn compute(&self, input: &BlockF32, set: &FeatureSet) -> Result<Vec<BlockF32>> {
        if set.features.is_empty() {
            // Like the CPU: no features, no blocks (but the block itself must be sound).
            check_block(input.size, input.data.len())?;
            return Ok(Vec::new());
        }
        let tile = self.compute_to_buffer(input, set)?;
        self.read_back(&tile)
    }

    /// As [`compute`](Self::compute), but the channels stay on the GPU for the classifier.
    /// Returns as soon as the work is queued. An empty feature set is an error here.
    pub fn compute_to_buffer(&self, input: &BlockF32, set: &FeatureSet) -> Result<GpuFeatureTile> {
        let plan = plan_for_block(input.size, input.data.len(), set)?;
        self.run(Source::Float(&input.data), &plan)
    }

    /// As [`compute`](Self::compute), but the tile is uploaded raw, 1 or 2 bytes per voxel
    /// (see [`upload_bytes`](crate::upload_bytes)), and turned into floats on the GPU with a
    /// table that the CPU fills (value / max value of the voxel type, then the window), so
    /// that the floats are bit for bit those of the CPU path on every graphics card. `input` is core + `set.halo()` on each side
    /// (see `rvox_features::tile_input_raw`). The answer is that of `compute` on
    /// `rvox_features::normalise(input, window)`.
    ///
    /// A window bound that is not a finite number is an error.
    pub fn compute_raw(&self, input: &RawBlock, window: IntensityWindow, set: &FeatureSet) -> Result<Vec<BlockF32>> {
        if set.features.is_empty() {
            check_block(input.size(), input.voxels())?;
            UnpackParams::new(input, window)?;
            return Ok(Vec::new());
        }
        let tile = self.compute_raw_to_buffer(input, window, set)?;
        self.read_back(&tile)
    }

    /// As [`compute_to_buffer`](Self::compute_to_buffer), with a raw upload (see
    /// [`compute_raw`](Self::compute_raw)).
    pub fn compute_raw_to_buffer(&self, input: &RawBlock, window: IntensityWindow, set: &FeatureSet) -> Result<GpuFeatureTile> {
        let plan = plan_for_block(input.size(), input.voxels(), set)?;
        let params = UnpackParams::new(input, window)?;
        self.run(Source::Raw(raw_bytes(input), params), &plan)
    }

    /// Check the limits, run all passes of `plan` on the uploaded tile and catch GPU errors.
    pub(crate) fn run(&self, source: Source, plan: &Plan) -> Result<GpuFeatureTile> {
        let limits = self.device.limits();
        plan.check_limits(limits.max_buffer_size, limits.max_storage_buffer_binding_size, limits.max_compute_workgroups_per_dimension)?;

        // Catch errors (mainly "out of GPU memory") so that they do not become panics.
        let out_of_memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result = self.record(source, plan);
        let e_validation = pollster::block_on(validation.pop());
        let e_memory = pollster::block_on(out_of_memory.pop());
        if let Some(e) = e_memory {
            return Err(Error::Gpu(format!("not enough GPU memory for a tile of {:?} voxels: {e}", plan.core)));
        }
        if let Some(e) = e_validation {
            return Err(Error::Gpu(format!("feature computation failed: {e}")));
        }
        Ok(GpuFeatureTile {
            buffer: result?,
            size: plan.core,
            voxels: plan.core_voxels() as u32,
            channels: plan.channels,
        })
    }

    /// Largest number of core voxels of one tile for `channels` channels with this device's
    /// limits (buffer size, storage binding size) and a given halo. See
    /// [`max_core_voxels_for_limits`]. It holds for the float and the raw upload: the raw
    /// buffer (1 or 2 bytes per voxel) is never larger than the float block (4 bytes).
    pub fn max_core_voxels(&self, channels: u32, halo: [u32; 3]) -> u64 {
        let l = self.device.limits();
        max_core_voxels_for_limits(l.max_buffer_size, l.max_storage_buffer_binding_size, channels, halo)
    }

    /// A buffer of [`work_buffer`](Self::work_buffer) is not needed any more: all work that uses it
    /// is submitted.
    pub fn recycle_buffer(&self, buffer: wgpu::Buffer) {
        self.scratch.give(buffer);
    }

    /// Release idle buffers after an allocation failure, even while a run is keeping buffers.
    pub fn clear_cached_buffers(&self) {
        if let Ok(mut free) = self.scratch.free.lock() {
            free.clear();
        }
    }

    /// A large buffer whose first contents do not matter, a used one when there is one.
    pub fn work_buffer(&self, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.scratch.take(size, usage).unwrap_or_else(|| self.buffer(label, size, usage))
    }

    pub(crate) fn buffer(&self, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
    }

    pub(crate) fn filled_buffer(&self, label: &str, bytes: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        let b = self.buffer(label, bytes.len() as u64, usage | wgpu::BufferUsages::COPY_DST);
        self.queue.write_buffer(&b, 0, bytes);
        b
    }

    fn bind_group(&self, label: &str, resources: [&wgpu::Buffer; 4]) -> wgpu::BindGroup {
        let entries: Vec<wgpu::BindGroupEntry> = resources
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() })
            .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout: &self.layout, entries: &entries })
    }

    /// Upload the raw bytes of a tile and submit the pass that writes the normalised float
    /// block into `buffers.input`. Submissions run in order, so the later passes see it.
    fn unpack(&self, bytes: &[u8], params: &UnpackParams, buffers: &Buffers) -> Result<()> {
        use wgpu::BufferUsages as U;
        let packed = self.buffer("rvox raw tile", upload_bytes(bytes.len() as u64, 1), U::STORAGE | U::COPY_DST);
        // Whole words go up as they are (no copy on the CPU), then the padded last word.
        let (whole, last) = split_words(bytes);
        if !whole.is_empty() {
            self.queue.write_buffer(&packed, 0, whole);
        }
        if let Some(word) = last {
            self.queue.write_buffer(&packed, whole.len() as u64, &word);
        }
        let uniform = self.filled_buffer("rvox unpack params", bytemuck::bytes_of(&params.uniform), U::UNIFORM);
        // The conversion table of the CPU (1 KiB for 8 bit, 256 KiB for 16 bit).
        let table = self.filled_buffer("rvox unpack table", bytemuck::cast_slice(&params.table), U::STORAGE);
        let group = self.bind_group(Entry::Unpack.name(), [&uniform, &packed, buffers.slot(Slot::Input)?, &table]);
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox unpack") });
        {
            let mut cpass = encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rvox unpack"), timestamp_writes: None });
            let [x, y, z] = dispatch_counts(params.size);
            cpass.set_pipeline(&self.pipelines[Entry::Unpack as usize]);
            cpass.set_bind_group(0, &group, &[]);
            cpass.dispatch_workgroups(x, y, z);
        }
        self.queue.submit([encoder.finish()]);
        Ok(())
    }

    /// Create the buffers, record all passes and submit them. Returns the output buffer.
    fn record(&self, source: Source, plan: &Plan) -> Result<wgpu::Buffer> {
        use wgpu::BufferUsages as U;
        let work = |label, slot| self.work_buffer(label, plan.slot_bytes(slot), U::STORAGE);
        let mut weights: Vec<(u32, wgpu::Buffer)> = Vec::new();
        for pass in plan.passes.iter().filter(|p| p.entry == Entry::Blur) {
            let key = pass.sigma.to_bits();
            if !weights.iter().any(|(k, _)| *k == key) {
                let w = gaussian_kernel(pass.sigma);
                weights.push((key, self.filled_buffer("rvox weights", bytemuck::cast_slice(&w), U::STORAGE)));
            }
        }
        let input = match &source {
            Source::Float(values) => self.filled_buffer("rvox feature input", bytemuck::cast_slice(values), U::STORAGE),
            // Filled on the card by the first pass below.
            Source::Raw(..) | Source::Texture(..) | Source::Votes(..) => self.work_buffer("rvox feature input", plan.slot_bytes(Slot::Input), U::STORAGE),
        };
        let buffers = Buffers {
            input,
            a: work("rvox work a", Slot::A),
            b: work("rvox work b", Slot::B),
            c: plan.uses(Slot::C).then(|| work("rvox work c", Slot::C)),
            tensor: plan.uses(Slot::Tensor).then(|| work("rvox tensor", Slot::Tensor)),
            output: self.work_buffer("rvox features", plan.slot_bytes(Slot::Output), U::STORAGE | U::COPY_SRC),
            weights,
            no_weights: self.buffer("rvox no weights", 4, U::STORAGE),
        };

        match &source {
            Source::Float(_) => {}
            Source::Raw(bytes, params) => self.unpack(bytes, params, &buffers)?,
            Source::Texture(block) => self.read_texture(block, &buffers.input),
            Source::Votes(block) => self.read_votes(block, &buffers.input),
        }

        for chunk in plan.passes.chunks(PASSES_PER_SUBMIT) {
            let mut groups = Vec::with_capacity(chunk.len());
            for pass in chunk {
                let params = Params::new(plan, pass);
                let uniform = self.filled_buffer("rvox feature params", bytemuck::bytes_of(&params), U::UNIFORM);
                let weights = buffers
                    .weights
                    .iter()
                    .find(|(k, _)| pass.entry == Entry::Blur && *k == pass.sigma.to_bits())
                    .map_or(&buffers.no_weights, |(_, b)| b);
                let resources = [&uniform, buffers.slot(pass.src)?, buffers.slot(pass.dst)?, weights];
                groups.push(self.bind_group(pass.entry.name(), resources));
            }

            let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox features") });
            {
                let mut cpass = encoder
                    .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rvox features"), timestamp_writes: None });
                for (pass, group) in chunk.iter().zip(&groups) {
                    let domain = if pass.entry.whole_block() { plan.input } else { plan.core };
                    let [x, y, z] = dispatch_counts(domain);
                    cpass.set_pipeline(&self.pipelines[pass.entry as usize]);
                    cpass.set_bind_group(0, group, &[]);
                    cpass.dispatch_workgroups(x, y, z);
                }
            }
            self.queue.submit([encoder.finish()]);
        }
        let Buffers { input, a, b, c, tensor, output, .. } = buffers;
        for used in [Some(input), Some(a), Some(b), c, tensor].into_iter().flatten() {
            self.scratch.give(used);
        }
        Ok(output)
    }

    /// Copy the feature buffer of a tile to the CPU, one block per channel. It waits for the GPU.
    pub fn read_back(&self, tile: &GpuFeatureTile) -> Result<Vec<BlockF32>> {
        let voxels = tile.voxels as usize;
        let bytes = voxels as u64 * tile.channels as u64 * 4;

        let out_of_memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let staging = self.buffer("rvox feature readback", bytes, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox readback") });
        encoder.copy_buffer_to_buffer(&tile.buffer, 0, &staging, 0, bytes);
        self.queue.submit([encoder.finish()]);
        let e_validation = pollster::block_on(validation.pop());
        let e_memory = pollster::block_on(out_of_memory.pop());
        if let Some(e) = e_memory.or(e_validation) {
            return Err(Error::Gpu(format!("could not read back the features: {e}")));
        }

        let (tx, rx) = std::sync::mpsc::channel();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(READ_TIMEOUT) })
            .map_err(|e| Error::Gpu(format!("waiting for the GPU (is the driver hung?): {e}")))?;
        match rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(Error::Gpu(format!("could not read back the features: {e}"))),
            Err(_) => return Err(Error::Gpu("GPU readback callback never ran".into())),
        }
        let blocks = {
            let data = staging
                .slice(..)
                .get_mapped_range()
                .map_err(|e| Error::Gpu(format!("could not map the readback buffer: {e}")))?;
            data.chunks_exact(voxels * 4)
                .map(|channel| BlockF32 { size: tile.size, data: bytemuck::pod_collect_to_vec(channel) })
                .collect()
        };
        staging.unmap();
        Ok(blocks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::plan;
    use rvox_core::{FeatureKind, FeatureSpec, Neighbourhood};

    #[test]
    fn params_layout_is_64_bytes() {
        assert_eq!(std::mem::size_of::<Params>(), 64);
    }

    #[test]
    fn params_of_the_passes() {
        let set = FeatureSet {
            version: 0,
            neighbourhood: Neighbourhood::Volume3D,
            features: vec![FeatureSpec { kind: FeatureKind::LaplacianOfGaussian, sigma_vox: 2.0 }],
        };
        let p = plan([20, 19, 18], &set).unwrap();
        let blur = Params::new(&p, &p.passes[1]);
        assert_eq!((blur.size, blur.core, blur.halo), ([20, 19, 18], [6, 5, 4], [7, 7, 7]));
        assert_eq!((blur.dims, blur.axis, blur.radius), (3, 1, 6));
        let log = Params::new(&p, p.passes.last().unwrap());
        assert_eq!((log.scale, log.radius, log.out_offset), (4.0, 0, 0));
    }

    #[test]
    fn device_limits_are_checked() {
        assert!(check_device_limits(&wgpu::Limits::default()).is_ok());
        assert!(check_device_limits(&wgpu::Limits::downlevel_defaults()).is_ok());
        assert!(check_device_limits(&wgpu::Limits::downlevel_webgl2_defaults()).is_err());
    }
}
