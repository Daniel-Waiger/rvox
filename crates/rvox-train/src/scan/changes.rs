//! The first pass against the result on the graphics card (`changes.wgsl`), in the submission that
//! makes the labels: no voxel is classified for it.

use super::forest::{label_bytes, row_pitch, vote_words};
use super::smooth::mask_bits;
use bytemuck::{Pod, Zeroable};
use rvox_core::{BitMask, Error, Result, VoxelBox};

const SOURCE: &str = include_str!("changes.wgsl");
/// Side of a workgroup.
const GROUP: u32 = 8;

/// The uniform block of the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Params {
    from_size: [u32; 3],
    words: u32,
    off: [u32; 3],
    pitch: u32,
    size: [u32; 3],
    masked: u32,
}

/// The votes of a first pass: byte 0 of a voxel is its class.
#[derive(Clone, Copy)]
pub(super) struct FirstPass<'a> {
    pub votes: &'a wgpu::Buffer,
    /// The box that they were made for.
    pub at: VoxelBox,
}

/// The pipelines of one graphics card.
pub(super) struct Counter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    classes: u32,
    count: wgpu::ComputePipeline,
    first: wgpu::ComputePipeline,
}

/// Bytes of the counts of a tile, for [`Changes::add_counts`](crate::Changes).
pub(super) fn count_bytes(classes: u32, size: [u32; 3]) -> u64 {
    (u64::from(classes) * u64::from(classes) + size.iter().map(|&s| u64::from(s)).sum::<u64>()) * 4
}

impl Counter {
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue, classes: u32) -> Result<Self> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let source = format!("const CLASSES: u32 = {classes}u;\n{SOURCE}");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rvox changes"), source: wgpu::ShaderSource::Wgsl(source.into()) });
        // Each has the layout of the bindings that it uses.
        let [count, first] = ["count", "first"].map(|entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("rvox changes"),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        match pollster::block_on(scope.pop()) {
            Some(e) => Err(Error::Gpu(format!("could not build the shader of the changes: {e}"))),
            None => Ok(Self { device: device.clone(), queue: queue.clone(), classes, count, first }),
        }
    }

    fn filled(&self, bytes: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        let size = bytes.len().max(16) as u64;
        let b = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("rvox changes"), size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        self.queue.write_buffer(&b, 0, bytes);
        b
    }

    fn record(&self, encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::ComputePipeline, first: FirstPass, tile: VoxelBox, masked: bool, more: &[(u32, &wgpu::Buffer)]) {
        let params = Params {
            from_size: first.at.size,
            words: vote_words(self.classes),
            off: [0, 1, 2].map(|a| tile.origin[a] - first.at.origin[a]),
            pitch: row_pitch(tile.size[0]),
            size: tile.size,
            masked: u32::from(masked),
        };
        let params = self.filled(bytemuck::bytes_of(&params), wgpu::BufferUsages::UNIFORM);
        let entries: Vec<_> = [(0, &params), (1, first.votes)].iter().chain(more).map(|&(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }).collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rvox changes"), layout: &pipeline.get_bind_group_layout(0), entries: &entries });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rvox changes"), timestamp_writes: None });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(tile.size[1].div_ceil(GROUP), tile.size[2].div_ceil(GROUP), 1);
    }

    /// Record the count for `tile`, whose `labels` are made before in the queue. The buffer of
    /// [`count_bytes`] can be copied from.
    pub(super) fn count(&self, encoder: &mut wgpu::CommandEncoder, first: FirstPass, labels: &wgpu::Buffer, tile: VoxelBox, mask: Option<&BitMask>) -> wgpu::Buffer {
        use wgpu::BufferUsages as U;
        let size = count_bytes(self.classes, tile.size);
        // A new buffer holds zeros.
        let counts = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("rvox changes"), size, usage: U::STORAGE | U::COPY_SRC, mapped_at_creation: false });
        let bits = mask.map_or_else(|| vec![0], |m| mask_bits(m, tile));
        let bits = self.filled(bytemuck::cast_slice(&bits), U::STORAGE);
        self.record(encoder, &self.count, first, tile, mask.is_some(), &[(2, labels), (3, &bits), (4, &counts)]);
        counts
    }

    /// Record the classes of the first pass for `tile` in the form of labels ([`label_bytes`]).
    pub(super) fn first(&self, encoder: &mut wgpu::CommandEncoder, first: FirstPass, tile: VoxelBox) -> wgpu::Buffer {
        use wgpu::BufferUsages as U;
        let size = label_bytes(tile.size);
        let out = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("rvox first classes"), size, usage: U::STORAGE | U::COPY_SRC, mapped_at_creation: false });
        self.record(encoder, &self.first, first, tile, false, &[(5, &out)]);
        out
    }
}
