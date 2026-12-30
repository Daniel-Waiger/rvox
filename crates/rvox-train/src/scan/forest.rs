//! The classifier shader of a run over a whole scan. It gives labels only, the same ones as
//! `rvox-forest-gpu`; how it is faster is told in `forest.wgsl`. The forest of a second pass runs
//! in the same shader, with the votes of the first pass as more channels (`context.wgsl`).
//! The groups of "Propose classes" have their own small shader (`centres.wgsl`) in the same frame.

use crate::groups::Centres;
use bytemuck::{Pod, Zeroable};
use rvox_core::{Error, FeatureSet, Forest, ForestNode, LEAF, Result, SecondPass, VoxelBox};
use std::collections::VecDeque;

const SOURCE: &str = include_str!("forest.wgsl");
const CONTEXT: &str = concat!(
    include_str!("context.wgsl"),
    "
fn inside_mask(at: vec3<u32>, from_voxel: u32) -> bool {
    // The first pass already masked these voxels. Class 0 means no first-pass vote.
    return (first_votes[from_voxel * WORDS] & 255u) != 0u;
}
"
);
const CENTRES: &str = include_str!("centres.wgsl");
/// In place of `context.wgsl` for a forest that sees the image only.
const NO_CONTEXT: &str = "
@group(0) @binding(7) var<storage, read> mask: array<u32>;

fn inside_mask(at: vec3<u32>, from_voxel: u32) -> bool {
    let p = at + params.mask_off;
    let word = p.x / 32u + params.mask_row * (p.y + params.mask_size.y * p.z);
    return (mask[word] >> (p.x % 32u) & 1u) != 0u;
}

fn add_context(voxel: u32, voxels: u32, from_voxel: u32, v: ptr<function, array<f32, CHANNELS>>) {}
";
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
    masked: u32,
    mask_row: u32,
    from_size: [u32; 3],
    pad1: u32,
    off: [u32; 3],
    pad2: u32,
    mask_size: [u32; 3],
    pad3: u32,
    mask_off: [u32; 3],
    pad4: u32,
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

/// A forest, or the centres of groups, on one graphics card, for tiles of a whole scan.
pub(super) struct ScanForest {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    /// The nodes and the leaf rows of the forest; the centres and the group of each centre.
    nodes: wgpu::Buffer,
    leaf_probs: wgpu::Buffer,
    /// Channels that are image features.
    image_channels: u32,
    /// Smoothed channels of the context of a second pass, and of one of its vote images; 0 for a
    /// first pass.
    smoothed: [u32; 2],
    classes: u32,
    /// The shader gives the votes of each voxel, not its class.
    votes: bool,
    visits: u64,
}

/// The pipeline of a shader with the bindings of `forest.wgsl`, and the two buffers `data` that it
/// reads (bindings 1 and 2). `context`: with the two bindings of `context.wgsl`.
fn assemble(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source: String,
    data: [&[u8]; 2],
    context: bool,
) -> Result<(wgpu::BindGroupLayout, wgpu::ComputePipeline, [wgpu::Buffer; 2])> {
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
    let mut entries = vec![entry(0, wgpu::BufferBindingType::Uniform, true), storage(1, true), storage(2, true), storage(3, true), storage(4, false)];
    if context {
        entries.extend([storage(5, true), storage(6, true)]);
    } else {
        entries.push(storage(7, true));
    }
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("rvox scan forest"), entries: &entries });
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
    let buffers = [upload("rvox scan forest nodes", data[0]), upload("rvox scan forest leaves", data[1])];
    if let Some(e) = pollster::block_on(scope.pop()) {
        return Err(Error::Gpu(format!("could not build the classifier shader: {e}")));
    }
    Ok((layout, pipeline, buffers))
}

/// A row-packed mask uploaded once for all the passes of a tile.
#[derive(Clone, Copy)]
pub(super) struct TileMask<'a> {
    pub bits: &'a wgpu::Buffer,
    pub at: VoxelBox,
    /// Every voxel in the box is inside the mask.
    pub full: bool,
}

impl TileMask<'_> {
    pub(super) fn row_words(self) -> u32 {
        rvox_features_gpu::mask_row_words(self.at.size[0])
    }

    pub(super) fn offset(self, tile: VoxelBox) -> [u32; 3] {
        [0, 1, 2].map(|a| tile.origin[a] - self.at.origin[a])
    }
}

/// What a tile is classified from.
#[derive(Clone, Copy)]
pub(super) struct TileInput<'a> {
    /// The image features of the voxels of `at`: `features[channel * voxels + voxel]`.
    pub features: &'a wgpu::Buffer,
    pub at: VoxelBox,
    pub mask: Option<TileMask<'a>>,
    /// For the forest of a second pass: the smoothed vote images of the voxels of the tile, the
    /// votes of the first pass for the voxels of `at`, and whether the smoothed mask is there.
    pub context: Option<(&'a wgpu::Buffer, &'a wgpu::Buffer, bool)>,
}

impl ScanForest {
    /// `None` when the forest is too large for the short nodes; the reference shader does it.
    /// `votes`: give the votes of each voxel ([`vote_words`]) in place of its class.
    /// `context`: the features of the vote images when it is the forest of a second pass.
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue, forest: &Forest, votes: bool, context: Option<&FeatureSet>) -> Result<Option<Self>> {
        rvox_forest::validate(forest)?;
        let Some(packed) = pack(forest) else { return Ok(None) };
        let limit = device.limits().max_buffer_size.min(device.limits().max_storage_buffer_binding_size);
        if packed.nodes.len() as u64 * 8 > limit || packed.leaf_probs.len() as u64 * 4 > limit {
            return Ok(None);
        }
        let classes = forest.num_classes as usize;
        let of_context = context.map_or(0, |c| SecondPass::context_channels(c, classes)) as u32;
        let Some(image_channels) = forest.num_features.checked_sub(of_context) else {
            return Err(Error::invalid("the second pass has too few channels"));
        };
        let (images, scales) = (SecondPass::images(classes), context.map_or(0, FeatureSet::channels));
        let source = format!(
            "const CHANNELS: u32 = {}u;\nconst IMAGE_CHANNELS: u32 = {image_channels}u;\nconst CLASSES: u32 = {classes}u;\nconst TREES: u32 = {}u;\n\
             const VOTES: bool = {votes};\nconst WORDS: u32 = {}u;\nconst IMAGES: u32 = {images}u;\nconst SCALES: u32 = {scales}u;\n{SOURCE}\n{}",
            forest.num_features,
            forest.tree_roots.len(),
            vote_words(forest.num_classes),
            if context.is_some() { CONTEXT } else { NO_CONTEXT },
        );
        let data = [bytemuck::cast_slice(&packed.nodes), bytemuck::cast_slice(&packed.leaf_probs)];
        let (layout, pipeline, [nodes, leaf_probs]) = assemble(device, queue, source, data, context.is_some())?;
        Ok(Some(Self {
            device: device.clone(),
            queue: queue.clone(),
            layout,
            pipeline,
            nodes,
            leaf_probs,
            image_channels,
            smoothed: [(images * scales) as u32, scales as u32],
            classes: forest.num_classes,
            votes,
            visits: forest.tree_roots.len() as u64 * u64::from(packed.depth),
        }))
    }

    /// The shader that gives each voxel the number of its nearest group.
    pub(super) fn of_centres(device: &wgpu::Device, queue: &wgpu::Queue, centres: &Centres) -> Result<Self> {
        let (channels, groups) = (centres.channels() as u32, centres.group.iter().copied().max().map_or(0, u32::from));
        let source = format!("const CHANNELS: u32 = {channels}u;\nconst CENTRES: u32 = {}u;\n{CENTRES}", centres.group.len());
        let labels: Vec<u32> = centres.group.iter().map(|&g| g.into()).collect();
        let values: Vec<f32> = centres.weights.iter().chain(&centres.centres).copied().collect();
        let (layout, pipeline, [nodes, leaf_probs]) = assemble(device, queue, source, [bytemuck::cast_slice(&values), bytemuck::cast_slice(&labels)], false)?;
        Ok(Self {
            device: device.clone(),
            queue: queue.clone(),
            layout,
            pipeline,
            nodes,
            leaf_probs,
            image_channels: channels,
            smoothed: [0; 2],
            classes: groups,
            votes: false,
            visits: centres.group.len() as u64,
        })
    }

    /// It was made with `votes`.
    pub(super) fn gives_votes(&self) -> bool {
        self.votes
    }

    /// Classify the voxels of `tile`: one byte for each voxel out into `labels` ([`label_bytes`]
    /// long, rows [`row_pitch`] apart). With votes, `labels` is [`vote_bytes`] long. The work is
    /// queued.
    pub(super) fn run(&self, input: TileInput, tile: VoxelBox, labels: &wgpu::Buffer) {
        let size = tile.size;
        let mask = input.mask.filter(|m| !m.full);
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
            let params = Params {
                size,
                first_z,
                pitch: row_pitch(size[0]),
                slices: most.min(size[2] - first_z),
                masked: u32::from(input.context.is_some_and(|c| c.2)),
                mask_row: mask.map_or(0, TileMask::row_words),
                from_size: input.at.size,
                pad1: 0,
                off: [0, 1, 2].map(|a| tile.origin[a] - input.at.origin[a]),
                pad2: 0,
                mask_size: mask.map_or([0; 3], |m| m.at.size),
                pad3: 0,
                mask_off: mask.map_or([0; 3], |m| m.offset(tile)),
                pad4: 0,
            };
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
        let from_voxels = input.at.voxels() as u64;
        let mut resources = vec![
            part(&uniform, size_of::<Params>() as u64),
            self.nodes.as_entire_binding(),
            self.leaf_probs.as_entire_binding(),
            part(input.features, from_voxels * u64::from(self.image_channels) * 4),
            part(labels, if self.votes { vote_bytes(size, self.classes) } else { label_bytes(size) }),
        ];
        if let Some((smoothed, votes, masked)) = input.context {
            let [all, of_mask] = self.smoothed;
            resources.push(part(smoothed, voxels * u64::from(all + if masked { of_mask } else { 0 }) * 4));
            resources.push(part(votes, vote_bytes(input.at.size, self.classes)));
        }
        let mut entries: Vec<_> = (0..).zip(resources).map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
        if input.context.is_none() {
            let bits = mask.map_or(&self.nodes, |m| m.bits);
            entries.push(wgpu::BindGroupEntry { binding: 7, resource: bits.as_entire_binding() });
        }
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
    use rvox_core::{Dims, IntensityWindow};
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
            let new = ScanForest::new(&g.device, &g.queue, &c.forest, false, None).unwrap().unwrap();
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
                    let at = VoxelBox::new([0; 3], [side; 3]);
                    new.run(TileInput { features: &f.buffer, at, mask: None, context: None }, at, &labels);
                    wait();
                    b = b.min(start.elapsed());
                }
                println!("heavy {heavy} wrong {wrong} at {origin:?}: {} nodes, build {built:?}, reference {a:?}, new {b:?}", c.forest.nodes.len());
            }
        }
    }
}
