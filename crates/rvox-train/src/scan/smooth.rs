//! The smoothing of `smooth.rs` on the graphics card, for the tiles of a run over a whole scan.

use super::forest::{label_bytes, row_pitch};
use bytemuck::{Pod, Zeroable};
use rvox_core::{BitMask, Error, Result, VoxelBox};

const SOURCE: &str = include_str!("smooth.wgsl");
/// Side of a workgroup in x and y.
const GROUP: u32 = 8;
const PASSES: [&str; 4] = ["along_x", "along_y", "along_z", "write_labels"];

/// The uniform block of the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Params {
    size: [u32; 3],
    words: u32,
    off: [u32; 3],
    pitch: u32,
    core: [u32; 3],
    masked: u32,
    reach: [u32; 3],
    pad: u32,
}

/// The bits of the voxels of `at`, x fastest, 32 in a word.
pub(super) fn mask_bits(mask: &BitMask, at: VoxelBox) -> Vec<u32> {
    let [ox, oy, oz] = at.origin;
    let [sx, sy, sz] = at.size;
    let mut words = vec![0u32; at.voxels().div_ceil(32)];
    let mut v = 0usize;
    for z in oz..oz + sz {
        for y in oy..oy + sy {
            let row = mask.row(y, z);
            for x in ox..ox + sx {
                let bit = (row[x as usize / 64] >> (x % 64)) & 1;
                words[v / 32] |= (bit as u32) << (v % 32);
                v += 1;
            }
        }
    }
    words
}

/// The smoothing pipelines of one graphics card.
pub(super) struct Smoother {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: [wgpu::ComputePipeline; 4],
}

impl Smoother {
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Self> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rvox smooth"), source: wgpu::ShaderSource::Wgsl(SOURCE.into()) });
        // Each pass has the layout of the bindings that it uses.
        let pipelines = PASSES.map(|entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("rvox smooth"),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        match pollster::block_on(scope.pop()) {
            Some(e) => Err(Error::Gpu(format!("could not build the smoothing shader: {e}"))),
            None => Ok(Self { device: device.clone(), queue: queue.clone(), pipelines }),
        }
    }

    /// Record the smoothing of the tile `tile` into `encoder`: `votes` of the box `at` in,
    /// `labels` ([`label_bytes`] of the tile, cleared here) out.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        votes: &wgpu::Buffer,
        labels: &wgpu::Buffer,
        at: VoxelBox,
        tile: VoxelBox,
        reach: [u32; 3],
        classes: u32,
        mask: Option<&BitMask>,
    ) {
        use wgpu::BufferUsages as U;
        let buffer = |size: u64, usage| self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("rvox smooth"), size: size.max(16), usage, mapped_at_creation: false });
        let filled = |bytes: &[u8], usage| {
            let b = buffer(bytes.len() as u64, usage | U::COPY_DST);
            self.queue.write_buffer(&b, 0, bytes);
            b
        };
        let core = tile.size;
        let off = [0, 1, 2].map(|a| tile.origin[a] - at.origin[a]);
        let params = Params {
            size: at.size,
            words: super::forest::vote_words(classes),
            off,
            pitch: row_pitch(core[0]),
            core,
            masked: u32::from(mask.is_some()),
            reach,
            pad: 0,
        };
        let params = filled(bytemuck::bytes_of(&params), U::UNIFORM);
        let bits = mask.map_or_else(|| vec![0], |m| mask_bits(m, at));
        let mask = filled(bytemuck::cast_slice(&bits), U::STORAGE);
        let voxels = |s: [u32; 3]| s.iter().map(|&v| u64::from(v)).product::<u64>();
        // The largest of the three kinds of sums is the first one.
        let sums = voxels([core[0], at.size[1], at.size[2]]) * 4;
        let (a, b) = (buffer(sums, U::STORAGE), buffer(sums, U::STORAGE));
        let best = buffer(voxels(core) * 8, U::STORAGE);
        let numbers: Vec<wgpu::Buffer> = (0..classes).map(|c| filled(bytemuck::bytes_of(&[c, 0, 0, 0]), U::UNIFORM)).collect();
        encoder.clear_buffer(labels, 0, Some(label_bytes(core)));

        let group = |pass: usize, entries: &[(u32, &wgpu::Buffer)]| {
            let entries: Vec<_> = entries.iter().map(|&(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }).collect();
            self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rvox smooth"), layout: &self.pipelines[pass].get_bind_group_layout(0), entries: &entries })
        };
        // For each pass: the workgroups in x, y and z.
        let groups = [
            [core[0], at.size[1], at.size[2]],
            [core[0], core[1], at.size[2]],
            core,
            core,
        ]
        .map(|[x, y, z]| [x.div_ceil(GROUP), y.div_ceil(GROUP), z]);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rvox smooth"), timestamp_writes: None });
        let mut run = |i: usize, group: &wgpu::BindGroup| {
            pass.set_pipeline(&self.pipelines[i]);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(groups[i][0], groups[i][1], groups[i][2]);
        };
        for number in &numbers {
            run(0, &group(0, &[(0, &params), (1, number), (2, votes), (3, &mask), (5, &a)]));
            run(1, &group(1, &[(0, &params), (4, &a), (5, &b)]));
            run(2, &group(2, &[(0, &params), (1, number), (2, votes), (4, &b), (6, &best)]));
        }
        run(3, &group(3, &[(0, &params), (3, &mask), (6, &best), (7, labels)]));
    }
}
