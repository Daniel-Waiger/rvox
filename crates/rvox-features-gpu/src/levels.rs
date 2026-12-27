//! Feature sets with a reduced copy (version 1): the level on the full volume and the levels on
//! reduced copies are computed with the ordinary passes, then their channels are put together,
//! the reduced ones enlarged by `enlarge.wgsl`. The split and the reduced copies come from
//! `rvox-features` (`reduced`), so the graphics card and the processor use the same numbers.

use crate::gpu::{GpuFeatureTile, GpuFeatures};
use crate::plan::dispatch_counts;
use bytemuck::{Pod, Zeroable};
use rvox_core::{BlockF32, Error, FeatureSet, IntensityWindow, Result};
use rvox_features::{ReducedInput, TileLevels};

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
        let channels = set.channels();
        let voxels = tile.core.voxels();
        if channels == 0 || voxels == 0 {
            return Err(Error::invalid("no features or an empty tile"));
        }
        let bytes = voxels as u64 * channels as u64 * 4;
        let limits = self.device().limits();
        if bytes > limits.max_buffer_size.min(limits.max_storage_buffer_binding_size) {
            return Err(Error::Gpu(format!("the features of a tile need {bytes} bytes, more than the graphics card binds")));
        }
        use wgpu::BufferUsages as U;
        let output = self.buffer("rvox features levels", bytes, U::STORAGE | U::COPY_SRC | U::COPY_DST);
        let one = voxels as u64 * 4;

        if let Some((level, raw)) = &tile.full {
            let part = self.compute_raw_to_buffer(raw, window, &level.set)?;
            if part.voxels as usize != voxels {
                return Err(Error::Gpu(format!("the full-size part has {} voxels, the tile {voxels}", part.voxels)));
            }
            let mut encoder = self.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox levels copy") });
            for (from, &to) in level.channels.iter().enumerate() {
                encoder.copy_buffer_to_buffer(&part.buffer, from as u64 * one, &output, to as u64 * one, one);
            }
            self.queue().submit([encoder.finish()]);
        }
        for reduced in &tile.reduced {
            self.enlarge_level(tile, reduced, &output)?;
        }
        Ok(GpuFeatureTile { buffer: output, size: tile.core.size, voxels: voxels as u32, channels: channels as u32 })
    }

    /// Compute one reduced level and enlarge its channels into `output`.
    fn enlarge_level(&self, tile: &TileLevels, reduced: &ReducedInput, output: &wgpu::Buffer) -> Result<()> {
        let part = self.compute_to_buffer(&reduced.input, &reduced.level.set)?;
        if part.size != reduced.core.size {
            return Err(Error::Gpu(format!("the reduced part has the size {:?}, not {:?}", part.size, reduced.core.size)));
        }
        let scope = self.device().push_error_scope(wgpu::ErrorFilter::Validation);
        let enlarge = self.enlarge();
        let mut encoder = self.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox enlarge") });
        for (from, (&to, &gain)) in reduced.level.channels.iter().zip(&reduced.level.gain).enumerate() {
            let params = Params {
                size: tile.core.size,
                from: from as u32,
                origin: tile.core.origin,
                to: to as u32,
                inner: reduced.core.size,
                gain,
                first: reduced.core.origin,
                pad0: 0,
                factor: reduced.factor,
                pad1: 0,
                copy: reduced.copy,
                pad2: 0,
            };
            let uniform = self.filled_buffer("rvox enlarge params", bytemuck::bytes_of(&params), wgpu::BufferUsages::UNIFORM);
            let entries: Vec<wgpu::BindGroupEntry> = [&uniform, &part.buffer, output]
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
            let [x, y, z] = dispatch_counts(tile.core.size);
            pass.set_pipeline(&enlarge.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(x, y, z);
        }
        self.queue().submit([encoder.finish()]);
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(Error::Gpu(format!("the enlargement of reduced features failed: {e}")));
        }
        Ok(())
    }

    /// As [`compute_levels_to_buffer`](Self::compute_levels_to_buffer), read back as one block
    /// per channel (for tests and comparisons).
    pub fn compute_levels(&self, tile: &TileLevels, window: IntensityWindow, set: &FeatureSet) -> Result<Vec<BlockF32>> {
        let out = self.compute_levels_to_buffer(tile, window, set)?;
        self.read_back(&out)
    }
}
