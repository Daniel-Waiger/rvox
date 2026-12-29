//! Feature sets with a reduced copy (version 1): the level on the full volume and the levels on
//! reduced copies are computed with the ordinary passes, then their channels are put together,
//! the reduced ones enlarged by `enlarge.wgsl`. The split and the reduced copies come from
//! `rvox-features` (`reduced`), so the graphics card and the processor use the same numbers.

use crate::gpu::{GpuFeatureTile, GpuFeatures};
use crate::plan::dispatch_counts;
use bytemuck::{Pod, Zeroable};
use rvox_core::{BlockF32, Error, FeatureSet, IntensityWindow, Result, VoxelBox};
use rvox_features::{Level, TileLevels};

pub(crate) const ENLARGE_WGSL: &str = include_str!("enlarge.wgsl");

/// The uniform block of `enlarge.wgsl` (96 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Params {
    size: [u32; 3],
    from: u32,
    origin: [u32; 3],
    to: u32,
    inner: [u32; 3],
    gain: f32,
    first: [u32; 3],
    pad0: u32,
    factor: [u32; 3],
    pad1: u32,
    copy: [u32; 3],
    pad2: u32,
}

/// The pipeline of the enlargement.
pub(crate) struct Enlarge {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl Enlarge {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rvox features enlarge"),
            source: wgpu::ShaderSource::Wgsl(ENLARGE_WGSL.into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rvox features enlarge"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(2, wgpu::BufferBindingType::Storage { read_only: false }),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rvox features enlarge"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("rvox features enlarge"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("enlarge"),
            compilation_options: Default::default(),
            cache: None,
        });
        Self { layout, pipeline }
    }
}

impl GpuFeatures {
    /// The features of a tile of a set with a reduced copy, as one buffer in the channel order
    /// of the set. `tile` comes from `rvox_features::tile_levels`.
    pub fn compute_levels_to_buffer(&self, tile: &TileLevels, window: IntensityWindow, set: &FeatureSet) -> Result<GpuFeatureTile> {
        let output = self.levels_output(tile.core, set)?;
        if let Some((level, raw)) = &tile.full {
            self.copy_level(self.compute_raw_to_buffer(raw, window, &level.set)?, level, &output)?;
        }
        for r in &tile.reduced {
            let part = self.compute_to_buffer(&r.input, &r.level.set)?;
            self.enlarge_level(tile.core, &r.level, r.factor, r.core, r.copy, part, &output)?;
        }
        Ok(output)
    }

    /// The buffer that the channels of all levels of the tile `core` go into.
    pub(crate) fn levels_output(&self, core: VoxelBox, set: &FeatureSet) -> Result<GpuFeatureTile> {
        self.output_of(core, set.channels())
    }

    /// A buffer for `channels` channels of the voxels of `core`.
    pub(crate) fn output_of(&self, core: VoxelBox, channels: usize) -> Result<GpuFeatureTile> {
        let voxels = core.voxels();
        if channels == 0 || voxels == 0 {
            return Err(Error::invalid("no features or an empty tile"));
        }
        let bytes = voxels as u64 * channels as u64 * 4;
        let limits = self.device().limits();
        if bytes > limits.max_buffer_size.min(limits.max_storage_buffer_binding_size) {
            return Err(Error::Gpu(format!("the features of a tile need {bytes} bytes, more than the graphics card binds")));
        }
        use wgpu::BufferUsages as U;
        let buffer = self.work_buffer("rvox features levels", bytes, U::STORAGE | U::COPY_SRC | U::COPY_DST);
        Ok(GpuFeatureTile { buffer, size: core.size, voxels: voxels as u32, channels: channels as u32 })
    }

    /// Copy the channels of the level on the full volume to their places in `output`.
    pub(crate) fn copy_level(&self, part: GpuFeatureTile, level: &Level, output: &GpuFeatureTile) -> Result<()> {
        if part.voxels != output.voxels {
            return Err(Error::Gpu(format!("the full-size part has {} voxels, the tile {}", part.voxels, output.voxels)));
        }
        let one = u64::from(output.voxels) * 4;
        let mut encoder = self.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox levels copy") });
        for (from, &to) in level.channels.iter().enumerate() {
            encoder.copy_buffer_to_buffer(&part.buffer, from as u64 * one, &output.buffer, to as u64 * one, one);
        }
        self.queue().submit([encoder.finish()]);
        self.recycle(part);
        Ok(())
    }

    /// Enlarge the channels `part` of a reduced level into `output`. `inner` is the box of the
    /// copy that `part` holds, `copy` the size of the whole copy.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn enlarge_level(
        &self,
        core: VoxelBox,
        level: &Level,
        factor: [u32; 3],
        inner: VoxelBox,
        copy: [u32; 3],
        part: GpuFeatureTile,
        output: &GpuFeatureTile,
    ) -> Result<()> {
        if part.size != inner.size {
            return Err(Error::Gpu(format!("the reduced part has the size {:?}, not {:?}", part.size, inner.size)));
        }
        let scope = self.device().push_error_scope(wgpu::ErrorFilter::Validation);
        let enlarge = self.enlarge();
        let mut encoder = self.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox enlarge") });
        for (from, (&to, &gain)) in level.channels.iter().zip(&level.gain).enumerate() {
            let params = Params {
                size: core.size,
                from: from as u32,
                origin: core.origin,
                to: to as u32,
                inner: inner.size,
                gain,
                first: inner.origin,
                pad0: 0,
                factor,
                pad1: 0,
                copy,
                pad2: 0,
            };
            let uniform = self.filled_buffer("rvox enlarge params", bytemuck::bytes_of(&params), wgpu::BufferUsages::UNIFORM);
            let entries: Vec<wgpu::BindGroupEntry> = [&uniform, &part.buffer, &output.buffer]
                .iter()
                .enumerate()
                .map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() })
                .collect();
            let group = self.device().create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rvox enlarge"),
                layout: &enlarge.layout,
                entries: &entries,
            });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rvox enlarge"), timestamp_writes: None });
            let [x, y, z] = dispatch_counts(core.size);
            pass.set_pipeline(&enlarge.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(x, y, z);
        }
        self.queue().submit([encoder.finish()]);
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(Error::Gpu(format!("the enlargement of reduced features failed: {e}")));
        }
        self.recycle(part);
        Ok(())
    }

    /// As [`compute_levels_to_buffer`](Self::compute_levels_to_buffer), read back as one block
    /// per channel (for tests and comparisons).
    pub fn compute_levels(&self, tile: &TileLevels, window: IntensityWindow, set: &FeatureSet) -> Result<Vec<BlockF32>> {
        let out = self.compute_levels_to_buffer(tile, window, set)?;
        self.read_back(&out)
    }
}
