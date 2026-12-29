//! The classifier shader of a run over a whole scan. It gives labels only, the same ones as
//! `rvox-forest-gpu`; how it is faster is told in `forest.wgsl`.

use bytemuck::{Pod, Zeroable};
use rvox_core::{Error, Forest, ForestNode, LEAF, Result};
use std::collections::VecDeque;

const SOURCE: &str = include_str!("forest.wgsl");
/// Highest channel number that a node can name (255 stands for a leaf).
const MAX_CHANNELS: u32 = 255;
/// Highest node or leaf-row number that a node can name (24 bits).
const MAX_INDEX: usize = 1 << 24;
/// Side of a workgroup in voxels.
const GROUP: u32 = 4;
/// Node visits of one submission at most: see `rvox-forest-gpu`. A driver may stop a card
/// that works for more than about 2 seconds on one submission.
const VISITS_PER_SUBMIT: u64 = 1 << 29;

/// A forest in the form of the shader.
#[derive(Debug, PartialEq)]
struct Packed {
    nodes: Vec<[u32; 2]>,
    leaf_probs: Vec<f32>,
    /// Longest path of a tree, in nodes.
    depth: u32,
}

/// Lay out the nodes for the shader. The forest must be valid (`rvox_forest::validate`).
///
/// The roots come first: tree `t` starts at node `t`. The two children of a node lie side by
/// side, so a node names only the left one. A node is followed by its next three levels
/// (at most 14 nodes, 112 bytes), so that one read of the memory of the card (128 bytes)
/// mostly brings the next three steps too.
fn pack(forest: &Forest) -> Option<Packed> {
    let classes = forest.num_classes as usize;
    if forest.num_features > MAX_CHANNELS || forest.nodes.len() >= MAX_INDEX || forest.leaf_probs.len() / classes.max(1) >= MAX_INDEX {
        return None;
    }
    let mut nodes: Vec<[u32; 2]> = vec![[0; 2]; forest.tree_roots.len()];
    let mut depth = 1;
    // Nodes whose children have no place yet: (index in the forest, index here, level).
    let mut heads: VecDeque<(u32, usize, u32)> = VecDeque::new();
    for (t, &root) in forest.tree_roots.iter().enumerate() {
        heads.push_back((root, t, 1));
        while let Some(head) = heads.pop_front() {
            let mut level = vec![head];
            for step in 0..4 {
                let mut next = Vec::new();
                for (old, here, at) in level {
                    depth = depth.max(at);
                    let n: ForestNode = forest.nodes[old as usize];
                    if n.feature == LEAF {
                        let row = n.left as usize * classes;
                        let probs = &forest.leaf_probs[row..row + classes];
                        // All of the weight on one class: the shader need not read the row.
                        let pure = probs.iter().position(|&p| p == 1.0).filter(|&k| probs.iter().enumerate().all(|(i, &p)| i == k || p == 0.0));
                        nodes[here] = match pure {
                            Some(k) => [255 << 24 | k as u32, 1],
                            None => [255 << 24 | n.left, 0],
                        };
                    } else if step == 3 {
                        // Deep enough: it starts a new group with its children.
                        heads.push_back((old, here, at));
                    } else {
                        let child = nodes.len();
                        nodes.extend([[0; 2]; 2]);
                        nodes[here] = [n.feature << 24 | child as u32, n.threshold.to_bits()];
                        next.extend([(n.left, child, at + 1), (n.right, child + 1, at + 1)]);
                    }
                }
                level = next;
            }
        }
    }
    (nodes.len() < MAX_INDEX).then(|| Packed { nodes, leaf_probs: forest.leaf_probs.clone(), depth })
}

/// The uniform block of the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Params {
    size: [u32; 3],
    first_z: u32,
    pitch: u32,
    slices: u32,
    pad: [u32; 2],
}

/// Bytes from one row of labels to the next for a tile of `x` voxels: a texture copy needs a
/// multiple of 256.
pub(super) fn row_pitch(x: u32) -> u32 {
    x.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

/// Bytes of the labels of a tile (with the unused end of each row).
pub(super) fn label_bytes(size: [u32; 3]) -> u64 {
    u64::from(row_pitch(size[0])) * u64::from(size[1]) * u64::from(size[2])
}

/// Words of 4 bytes of the votes of one voxel: one byte for its class and one for each class
/// of the classifier.
pub(crate) fn vote_words(classes: u32) -> u32 {
    (classes + 1).div_ceil(4)
}

/// Bytes of the votes of a box.
pub(super) fn vote_bytes(size: [u32; 3], classes: u32) -> u64 {
    size.iter().map(|&s| u64::from(s)).product::<u64>() * u64::from(vote_words(classes)) * 4
}

/// A forest on one graphics card, for tiles of a whole scan.
pub(super) struct ScanForest {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    nodes: wgpu::Buffer,
    leaf_probs: wgpu::Buffer,
    channels: u32,
    classes: u32,
    /// The shader gives the votes of each voxel, not its class.
    votes: bool,
    visits: u64,
}

impl ScanForest {
    /// `None` when the forest is too large for the short nodes; the reference shader does it.
    /// `votes`: give the votes of each voxel ([`vote_words`]) in place of its class.
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue, forest: &Forest, votes: bool) -> Result<Option<Self>> {
        rvox_forest::validate(forest)?;
        let Some(packed) = pack(forest) else { return Ok(None) };
        let limit = device.limits().max_buffer_size.min(device.limits().max_storage_buffer_binding_size);
        if packed.nodes.len() as u64 * 8 > limit || packed.leaf_probs.len() as u64 * 4 > limit {
            return Ok(None);
        }
        let source = format!(
            "const CHANNELS: u32 = {}u;\nconst CLASSES: u32 = {}u;\nconst TREES: u32 = {}u;\nconst VOTES: bool = {votes};\nconst WORDS: u32 = {}u;\n{SOURCE}",
            forest.num_features,
            forest.num_classes,
            forest.tree_roots.len(),
            vote_words(forest.num_classes)
        );
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rvox scan forest"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let entry = |binding, ty, has_dynamic_offset| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset, min_binding_size: None },
            count: None,
        };
        let storage = |binding, read_only| entry(binding, wgpu::BufferBindingType::Storage { read_only }, false);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rvox scan forest"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform, true),
                storage(1, true),
                storage(2, true),
                storage(3, true),
                storage(4, false),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rvox scan forest"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("rvox scan forest"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let upload = |label, bytes: &[u8]| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len().max(8) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let nodes = upload("rvox scan forest nodes", bytemuck::cast_slice(&packed.nodes));
        let leaf_probs = upload("rvox scan forest leaves", bytemuck::cast_slice(&packed.leaf_probs));
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(Error::Gpu(format!("could not build the classifier shader: {e}")));
        }
        Ok(Some(Self {
            device: device.clone(),
            queue: queue.clone(),
            layout,
            pipeline,
            nodes,
            leaf_probs,
            channels: forest.num_features,
            classes: forest.num_classes,
            votes,
            visits: forest.tree_roots.len() as u64 * u64::from(packed.depth),
        }))
    }

    /// Classify a tile: `features[channel * voxels + voxel]` in, one byte for each voxel out
    /// into `labels` ([`label_bytes`] long, rows [`row_pitch`] apart). With votes, `labels` is
    /// [`vote_bytes`] long. The work is queued.
    pub(super) fn run(&self, features: &wgpu::Buffer, size: [u32; 3], labels: &wgpu::Buffer) {
        // Formula: slices of one submission = visits per submission / (visits per voxel *
        // voxels of a slice), a multiple of 4 (the depth of a workgroup). Example: 100 trees of
        // 20 nodes and slices of 128 x 128: 2^29 / (2000 * 16384) = 16 slices.
        let slice = u64::from(size[0]) * u64::from(size[1]);
        let most = (VISITS_PER_SUBMIT / (self.visits * slice).max(1)).max(1);
        let most = (most.min(u64::from(size[2])) as u32).next_multiple_of(GROUP);
        let stride = size_of::<Params>().next_multiple_of(self.device.limits().min_uniform_buffer_offset_alignment as usize);
        let parts: Vec<u32> = (0..size[2]).step_by(most as usize).collect();
        let mut uniforms = vec![0u8; stride * parts.len()];
        for (&first_z, out) in parts.iter().zip(uniforms.chunks_exact_mut(stride)) {
            let params = Params { size, first_z, pitch: row_pitch(size[0]), slices: most.min(size[2] - first_z), pad: [0; 2] };
            out[..size_of::<Params>()].copy_from_slice(bytemuck::bytes_of(&params));
        }
        let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rvox scan forest params"),
            size: uniforms.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform, 0, &uniforms);
        let part = |buffer, bytes| wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer, offset: 0, size: std::num::NonZeroU64::new(bytes) });
        let voxels = slice * u64::from(size[2]);
        let resources = [
            part(&uniform, size_of::<Params>() as u64),
            self.nodes.as_entire_binding(),
            self.leaf_probs.as_entire_binding(),
            part(features, voxels * u64::from(self.channels) * 4),
            part(labels, if self.votes { vote_bytes(size, self.classes) } else { label_bytes(size) }),
        ];
        let entries: Vec<_> = (0..).zip(resources).map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rvox scan forest"), layout: &self.layout, entries: &entries });
        for (i, &first_z) in parts.iter().enumerate() {
            let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox scan forest") });
            if i == 0 {
                // The shader ORs the labels into words of zeros.
                encoder.clear_buffer(labels, 0, None);
            }
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rvox scan forest"), timestamp_writes: None });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &group, &[(i * stride) as u32]);
                pass.dispatch_workgroups(size[0].div_ceil(GROUP), size[1].div_ceil(GROUP), most.min(size[2] - first_z).div_ceil(GROUP));
            }
            self.queue.submit([encoder.finish()]);
        }
    }
}

#[cfg(test)]
#[path = "../../examples/common/mod.rs"]
mod synthetic;

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{Dims, IntensityWindow, VoxelBox};
    use rvox_features_gpu::GpuFeatures;
    use rvox_forest_gpu::GpuForest;
    use rvox_render::{BackendPref, GpuContext};
    use std::time::{Duration, Instant};

    /// The packed forest walked on the processor, to test the layout without a card.
    fn walk(p: &Packed, tree: usize, x: &[f32]) -> (u32, bool, u32) {
        let mut node = p.nodes[tree];
        let mut steps = 1;
        while node[0] >> 24 != 255 {
            let left = x[(node[0] >> 24) as usize] <= f32::from_bits(node[1]);
            node = p.nodes[(node[0] & 0xff_ffff) as usize + usize::from(!left)];
            steps += 1;
        }
        (node[0] & 0xff_ffff, node[1] == 1, steps)
    }

    #[test]
    fn the_packed_forest_gives_the_leaves_of_the_forest() {
        let set = synthetic::features(false, 1);
        let c = synthetic::classifier(&set, 60, 3000, 10);
        let p = pack(&c.forest).unwrap();
        assert_eq!(p.nodes.len(), c.forest.nodes.len());
        let classes = c.forest.num_classes as usize;
        let mut deepest = 0;
        for i in 0..200u32 {
            let x: Vec<f32> = (0..4).map(|k| ((i * 37 + k * 91) % 101) as f32 / 101.0 - if k == 3 { 0.5 } else { 0.0 }).collect();
            for (t, &root) in c.forest.tree_roots.iter().enumerate() {
                let mut n = c.forest.nodes[root as usize];
                while n.feature != LEAF {
                    n = c.forest.nodes[if x[n.feature as usize] <= n.threshold { n.left } else { n.right } as usize];
                }
                let want = &c.forest.leaf_probs[n.left as usize * classes..][..classes];
                let (row, pure, steps) = walk(&p, t, &x);
                deepest = deepest.max(steps);
                if pure {
                    assert_eq!(want[row as usize], 1.0);
                } else {
                    assert_eq!(row, n.left);
                }
            }
        }
        assert!(deepest <= p.depth && p.depth > 5);
        // Too many channels for the short nodes.
        let mut wide = c.forest.clone();
        wide.num_features = 300;
        assert!(pack(&wide).is_none());
    }

    #[test]
    #[ignore = "a measurement: run it by hand in a release build"]
    fn speed_against_the_reference() {
        let g = GpuContext::new_headless(BackendPref::Auto).unwrap();
        let wait = || {
            g.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(60)) }).unwrap();
        };
        for (heavy, wrong) in [(false, 0), (false, 5), (false, 15), (true, 5)] {
            let set = synthetic::features(heavy, 1);
            let c = synthetic::classifier(&set, 60, 20000, wrong);
            let side = 128;
            let d = Dims::new(256, 256, 192);
            let volume = synthetic::scan(d, 60, false);
            let features = GpuFeatures::new(&g.device, &g.queue).unwrap();
            let old = GpuForest::new(&g.device, &g.queue, &c.forest).unwrap();
            let start = Instant::now();
            let new = ScanForest::new(&g.device, &g.queue, &c.forest, false).unwrap().unwrap();
            let built = start.elapsed();
            let labels = g.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: label_bytes([side; 3]),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            for origin in [[0, 0, 0], [64, 64, 32]] {
                let input = rvox_features::tile_levels(&volume, VoxelBox::new(origin, [side; 3]), &set, IntensityWindow::default()).unwrap();
                let f = features.compute_levels_to_buffer(&input, IntensityWindow::default(), &set).unwrap();
                wait();
                let (mut a, mut b) = (Duration::MAX, Duration::MAX);
                for _ in 0..5 {
                    let start = Instant::now();
                    old.predict(&f.buffer, f.voxels, f.channels).unwrap();
                    wait();
                    a = a.min(start.elapsed());
                    let start = Instant::now();
                    new.run(&f.buffer, [side; 3], &labels);
                    wait();
                    b = b.min(start.elapsed());
                }
                println!("heavy {heavy} wrong {wrong} at {origin:?}: {} nodes, build {built:?}, reference {a:?}, new {b:?}", c.forest.nodes.len());
            }
        }
    }
}
