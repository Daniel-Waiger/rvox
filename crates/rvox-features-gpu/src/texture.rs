//! Features of tiles of a volume that is on the graphics card already, as the 3-D texture that
//! the renderer draws. Nothing of the volume goes through the processor or over the bus; the
//! input blocks are bit for bit those of the other ways (see `texture.wgsl`).

use crate::gpu::{GpuFeatureTile, GpuFeatures, Source};
use crate::plan::{dispatch_counts, plan_for_block};
use crate::raw::conversion_table;
use bytemuck::{Pod, Zeroable};
use rvox_core::{BlockF32, Dims, Error, FeatureSet, IntensityWindow, Result, VoxelBox};
use rvox_features::reduced::{factors, levels, reduced_core_of, reduced_dims_of};

pub(crate) const TEXTURE_WGSL: &str = include_str!("texture.wgsl");

/// The uniform block of `texture.wgsl` (80 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Params {
    size: [u32; 3],
    max: f32,
    origin: [i32; 3],
    share: f32,
    factor: [u32; 3],
    pad0: u32,
    dims: [u32; 3],
    pad1: u32,
    copy: [u32; 3],
    pad2: u32,
}

/// The pipeline that reads the texture.
pub(crate) struct TextureRead {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl TextureRead {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rvox features texture"),
            source: wgpu::ShaderSource::Wgsl(TEXTURE_WGSL.into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
        let buffer = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rvox features texture"),
            entries: &[
                entry(0, buffer(wgpu::BufferBindingType::Uniform)),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                ),
                entry(2, buffer(wgpu::BufferBindingType::Storage { read_only: false })),
                entry(3, buffer(wgpu::BufferBindingType::Storage { read_only: true })),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rvox features texture"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("rvox features texture"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("texture_input"),
            compilation_options: Default::default(),
            cache: None,
        });
        Self { layout, pipeline }
    }
}

/// A volume on the graphics card. Make it with [`GpuFeatures::texture_volume`].
#[derive(Debug)]
pub struct TextureVolume {
    view: wgpu::TextureView,
    dims: Dims,
    max: u32,
    table: wgpu::Buffer,
}

/// The block that the texture shader fills: a box of the volume or of a reduced copy.
#[derive(Clone, Copy)]
pub(crate) struct TextureBlock<'a> {
    volume: &'a TextureVolume,
    params: Params,
}

impl<'a> TextureBlock<'a> {
    fn new(volume: &'a TextureVolume, origin: [i64; 3], size: [u32; 3], factor: [u32; 3]) -> Self {
        let params = Params {
            size,
            max: volume.max as f32,
            origin: origin.map(|o| o as i32),
            share: 1.0 / (factor[0] * factor[1] * factor[2]) as f32,
            factor,
            pad0: 0,
            dims: volume.dims.as_array(),
            pad1: 0,
            copy: reduced_dims_of(volume.dims, factor),
            pad2: 0,
        };
        Self { volume, params }
    }
}

impl GpuFeatures {
    /// Use a volume that is on this device: `view` of a 3-D texture with the format
    /// `R8Unorm` (`max` 255) or `R16Unorm` (`max` 65535) that holds the raw values of a scan
    /// of that bit depth.
    pub fn texture_volume(&self, view: &wgpu::TextureView, dims: Dims, max: u32, window: IntensityWindow) -> Result<TextureVolume> {
        if max != 255 && max != 65535 {
            return Err(Error::invalid(format!("a volume texture has 8 or 16 bits, not a largest value of {max}")));
        }
        if !(window.lo.is_finite() && window.hi.is_finite() && (window.hi - window.lo).is_finite()) {
            return Err(Error::invalid("the intensity window must have finite bounds"));
        }
        let table = self.filled_buffer("rvox texture table", bytemuck::cast_slice(&conversion_table(max, window)), wgpu::BufferUsages::STORAGE);
        Ok(TextureVolume { view: view.clone(), dims, max, table })
    }

    /// The features of the tile `core` of a volume on the card: the same numbers as
    /// [`compute_raw_to_buffer`](Self::compute_raw_to_buffer) and
    /// [`compute_levels_to_buffer`](Self::compute_levels_to_buffer) give for that tile.
    pub fn compute_texture_to_buffer(&self, volume: &TextureVolume, core: VoxelBox, set: &FeatureSet) -> Result<GpuFeatureTile> {
        let input = |at: VoxelBox, halo: [u32; 3], factor: [u32; 3], set: &FeatureSet| {
            let origin = [0, 1, 2].map(|a| i64::from(at.origin[a]) - i64::from(halo[a]));
            let size = [0, 1, 2].map(|a| at.size[a].saturating_add(halo[a].saturating_mul(2)));
            let values = size.iter().try_fold(1usize, |n, &s| n.checked_mul(s as usize)).unwrap_or(0);
            let plan = plan_for_block(size, values, set)?;
            self.run(Source::Texture(TextureBlock::new(volume, origin, size, factor)), &plan)
        };
        if !set.is_reduced() {
            return input(core, set.halo(), [1; 3], set);
        }
        let output = self.levels_output(core, set)?;
        for level in levels(set) {
            if level.factor == 1 {
                self.copy_level(&input(core, level.set.halo(), [1; 3], &level.set)?, &level, &output)?;
            } else {
                let factor = factors(&level.set, level.factor);
                let inner = reduced_core_of(volume.dims, core, factor);
                let part = input(inner, level.set.halo(), factor, &level.set)?;
                self.enlarge_level(core, &level, factor, inner, reduced_dims_of(volume.dims, factor), &part, &output)?;
            }
        }
        Ok(output)
    }

    /// As [`compute_texture_to_buffer`](Self::compute_texture_to_buffer), read back as one block
    /// per channel (for tests and comparisons).
    pub fn compute_texture(&self, volume: &TextureVolume, core: VoxelBox, set: &FeatureSet) -> Result<Vec<BlockF32>> {
        self.read_back(&self.compute_texture_to_buffer(volume, core, set)?)
    }

    /// Submit the pass that writes the input block. Submissions run in order.
    pub(crate) fn read_texture(&self, block: &TextureBlock, input: &wgpu::Buffer) {
        let uniform = self.filled_buffer("rvox texture params", bytemuck::bytes_of(&block.params), wgpu::BufferUsages::UNIFORM);
        let read = self.texture_read();
        let group = self.device().create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rvox features texture"),
            layout: &read.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&block.volume.view) },
                wgpu::BindGroupEntry { binding: 2, resource: input.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: block.volume.table.as_entire_binding() },
            ],
        });
        let mut encoder = self.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox texture read") });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rvox texture read"), timestamp_writes: None });
            let [x, y, z] = dispatch_counts(block.params.size);
            pass.set_pipeline(&read.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(x, y, z);
        }
        self.queue().submit([encoder.finish()]);
    }
}
