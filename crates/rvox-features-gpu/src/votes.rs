//! Features of the vote images of a classifier (its second pass, `rvox_core::SecondPass`). The
//! votes are in a buffer on the graphics card and stay there; the features are computed with the
//! ordinary passes, on the full images and on reduced copies of them.

use crate::gpu::{GpuFeatureTile, GpuFeatures, Source};
use crate::plan::{dispatch_counts, plan_for_block};
use crate::raw::conversion_table;
use bytemuck::{Pod, Zeroable};
use rvox_core::{BitMask, Dims, FeatureSet, IntensityWindow, Result, VoxelBox};
use rvox_features::reduced::{factors, levels, reduced_core_of, reduced_dims_of};

pub(crate) const VOTES_WGSL: &str = include_str!("votes.wgsl");

/// The byte number that stands for the image of the mask.
const NO_BYTE: u32 = u32::MAX;

/// The uniform block of `votes.wgsl` (112 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Params {
    size: [u32; 3],
    words: u32,
    origin: [i32; 3],
    share: f32,
    factor: [u32; 3],
    byte: u32,
    dims: [u32; 3],
    row: u32,
    copy: [u32; 3],
    pad0: u32,
    first: [u32; 3],
    pad1: u32,
    box_size: [u32; 3],
    pad2: u32,
}

/// The pipeline that reads the votes, and the values of the bytes.
pub(crate) struct VotesRead {
    pipeline: wgpu::ComputePipeline,
    table: wgpu::Buffer,
}

impl VotesRead {
    pub(crate) fn new(features: &GpuFeatures) -> Self {
        let device = features.device();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rvox features votes"),
            source: wgpu::ShaderSource::Wgsl(VOTES_WGSL.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("rvox features votes"),
            layout: None,
            module: &module,
            entry_point: Some("votes_input"),
            compilation_options: Default::default(),
            cache: None,
        });
        let table = conversion_table(255, IntensityWindow::default());
        let table = features.filled_buffer("rvox votes table", bytemuck::cast_slice(&table), wgpu::BufferUsages::STORAGE);
        Self { pipeline, table }
    }
}

/// The votes of a box of a scan, on the graphics card.
#[derive(Clone, Copy, Debug)]
pub struct VoteImages<'a> {
    /// `words` words of 4 bytes for each voxel of the box, x fastest; an image is one byte of
    /// these, the lowest byte of a word first.
    pub votes: &'a wgpu::Buffer,
    pub words: u32,
    /// The box: at least `rvox_features::reduced::input_box` of the tile.
    pub at: VoxelBox,
    /// Voxels of the scan.
    pub dims: Dims,
    /// Only the voxels of the mask vote: its bits for the box ([`mask_rows`]).
    pub mask: Option<&'a wgpu::Buffer>,
}

/// The block that the shader fills.
#[derive(Clone, Copy)]
pub(crate) struct VoteBlock<'a> {
    images: &'a VoteImages<'a>,
    params: Params,
}

/// Words of 32 bits of one row of [`mask_rows`].
pub fn mask_row_words(x: u32) -> u32 {
    x.div_ceil(32)
}

/// The bits of the voxels of `at`, [`mask_row_words`] words for each row along x.
pub fn mask_rows(mask: &BitMask, at: VoxelBox) -> Vec<u32> {
    use rayon::prelude::*;
    let per_row = mask_row_words(at.size[0]) as usize;
    let mut out = vec![0u32; per_row * at.size[1] as usize * at.size[2] as usize];
    let first = at.origin[0] as usize;
    out.par_chunks_mut(per_row.max(1)).enumerate().for_each(|(i, words)| {
        let (y, z) = (i as u32 % at.size[1], i as u32 / at.size[1]);
        let row = mask.row(at.origin[1] + y, at.origin[2] + z);
        for (k, word) in words.iter_mut().enumerate() {
            // 32 bits from bit `first + 32 k` of the row on, which may lie in two of its words.
            let bit = first + 32 * k;
            let low = row.get(bit / 64).copied().unwrap_or(0) >> (bit % 64);
            let high = if bit % 64 > 32 { row.get(bit / 64 + 1).copied().unwrap_or(0) << (64 - bit % 64) } else { 0 };
            *word = (low | high) as u32;
        }
        // Voxels past the box are 0.
        let rest = at.size[0] % 32;
        if rest > 0 && let Some(last) = words.last_mut() {
            *last &= (1 << rest) - 1;
        }
    });
    out
}

impl GpuFeatures {
    /// The features `set` of the vote images `bytes` (byte numbers within the votes of a voxel)
    /// for the voxels of `core`, as one buffer: the channels of the first image, then those of the
    /// second one, and so on. With a mask the channels of one more image follow, that of the mask
    /// (1 inside, 0 outside).
    pub fn compute_votes_to_buffer(&self, images: &VoteImages, bytes: &[u32], core: VoxelBox, set: &FeatureSet) -> Result<GpuFeatureTile> {
        let one = set.channels();
        let mut bytes = bytes.to_vec();
        bytes.extend(images.mask.map(|_| NO_BYTE));
        let output = self.output_of(core, one * bytes.len())?;
        let input = |byte: u32, at: VoxelBox, halo: [u32; 3], factor: [u32; 3], set: &FeatureSet| {
            let size = [0, 1, 2].map(|a| at.size[a].saturating_add(halo[a].saturating_mul(2)));
            let values = size.iter().try_fold(1usize, |n, &s| n.checked_mul(s as usize)).unwrap_or(0);
            let plan = plan_for_block(size, values, set)?;
            let params = Params {
                size,
                words: images.words,
                origin: [0, 1, 2].map(|a| at.origin[a] as i32 - halo[a] as i32),
                share: 1.0 / (factor[0] * factor[1] * factor[2]) as f32,
                factor,
                byte,
                dims: images.dims.as_array(),
                row: images.mask.map_or(0, |_| mask_row_words(images.at.size[0])),
                copy: reduced_dims_of(images.dims, factor),
                pad0: 0,
                first: images.at.origin,
                pad1: 0,
                box_size: images.at.size,
                pad2: 0,
            };
            self.run(Source::Votes(VoteBlock { images, params }), &plan)
        };
        for (i, &byte) in bytes.iter().enumerate() {
            for mut level in levels(set) {
                level.channels.iter_mut().for_each(|c| *c += i * one);
                if level.factor == 1 {
                    self.copy_level(input(byte, core, level.set.halo(), [1; 3], &level.set)?, &level, &output)?;
                } else {
                    let factor = factors(&level.set, level.factor);
                    let inner = reduced_core_of(images.dims, core, factor);
                    let part = input(byte, inner, level.set.halo(), factor, &level.set)?;
                    self.enlarge_level(core, &level, factor, inner, reduced_dims_of(images.dims, factor), part, &output)?;
                }
            }
        }
        Ok(output)
    }

    /// Submit the pass that writes the input block.
    pub(crate) fn read_votes(&self, block: &VoteBlock, input: &wgpu::Buffer) {
        let uniform = self.filled_buffer("rvox votes params", bytemuck::bytes_of(&block.params), wgpu::BufferUsages::UNIFORM);
        let read = self.votes_read();
        let mask = block.images.mask.unwrap_or(&read.table);
        let entries: Vec<_> = [&uniform, block.images.votes, input, &read.table, mask]
            .into_iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() })
            .collect();
        let layout = read.pipeline.get_bind_group_layout(0);
        let group = self.device().create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rvox features votes"), layout: &layout, entries: &entries });
        let mut encoder = self.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox votes read") });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rvox votes read"), timestamp_writes: None });
            let [x, y, z] = dispatch_counts(block.params.size);
            pass.set_pipeline(&read.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(x, y, z);
        }
        self.queue().submit([encoder.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_rows_hold_the_bits_of_the_box() {
        let dims = Dims::new(150, 7, 5);
        let mut mask = BitMask::new(dims);
        for z in 0..5 {
            for y in 0..7 {
                for x in 0..150 {
                    mask.set(x, y, z, (x * 7 + y * 13 + z * 31) % 5 < 2);
                }
            }
        }
        for at in [VoxelBox::of_dims(dims), VoxelBox::new([37, 2, 1], [70, 3, 4]), VoxelBox::new([64, 0, 0], [32, 1, 1]), VoxelBox::new([1, 6, 4], [149, 1, 1])] {
            let words = mask_rows(&mask, at);
            let row = mask_row_words(at.size[0]);
            for z in 0..at.size[2] {
                for y in 0..at.size[1] {
                    for x in 0..row * 32 {
                        let bit = words[(x / 32 + row * (y + at.size[1] * z)) as usize] >> (x % 32) & 1 == 1;
                        let want = x < at.size[0] && mask.get(at.origin[0] + x, at.origin[1] + y, at.origin[2] + z);
                        assert_eq!(bit, want, "{at:?} {x} {y} {z}");
                    }
                }
            }
        }
        assert_eq!(std::mem::size_of::<Params>(), 112);
    }
}
