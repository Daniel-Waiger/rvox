//! GPU tests: the shader must give the numbers of `reference_predict_row`. Every test skips
//! (prints a note) when no GPU exists.

use rvox_core::{BlockF32, Error, Forest, ForestNode, LEAF};
use rvox_forest_gpu::{GpuForest, MAX_CLASSES, MAX_DEPTH, reference_predict_row};
use std::sync::OnceLock;

type Gpu = (wgpu::Device, wgpu::Queue);

/// A new device; `small` lowers the storage binding limit to this many bytes.
fn open(small: Option<u64>) -> Option<Gpu> {
    let backends = wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL;
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.enumerate_adapters(backends)).into_iter().next()?;
    let mut limits = wgpu::Limits::default().or_worse_values_from(&adapter.limits());
    if let Some(bytes) = small {
        limits.max_storage_buffer_binding_size = bytes;
    }
    let info = adapter.get_info();
    eprintln!("rvox-forest-gpu tests on: {} ({:?}, {:?})", info.name, info.backend, info.device_type);
    let request = wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() };
    pollster::block_on(adapter.request_device(&request)).ok()
}

fn gpu() -> Option<&'static Gpu> {
    static CTX: OnceLock<Option<Gpu>> = OnceLock::new();
    CTX.get_or_init(|| {
        let g = open(None);
        if g.is_none() {
            eprintln!("NOTE: no GPU adapter, skipping GPU tests");
        }
        g
    })
    .as_ref()
}

macro_rules! need_gpu {
    () => {
        match gpu() {
            Some(g) => g,
            None => return,
        }
    };
}

/// Small seeded random number generator (xorshift).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 32) % n as u64) as u32
    }
    /// A multiple of 1/8 in [0, 1], so that values often sit exactly on a threshold.
    fn eighth(&mut self) -> f32 {
        self.below(9) as f32 / 8.0
    }
}

fn split(feature: u32, threshold: f32, left: u32, right: u32) -> ForestNode {
    ForestNode { feature, threshold, left, right }
}

fn leaf(row: u32) -> ForestNode {
    ForestNode { feature: LEAF, threshold: 0.0, left: row, right: 0 }
}

/// Append a random tree and return the index of its root.
fn grow(rng: &mut Rng, f: &mut Forest, depth: u32, max_depth: u32) -> u32 {
    let me = f.nodes.len() as u32;
    if depth == max_depth || (depth > 1 && rng.below(4) == 0) {
        let row = (f.leaf_probs.len() / f.num_classes as usize) as u32;
        let votes: Vec<u32> = (0..f.num_classes).map(|_| 1 + rng.below(5)).collect();
        let total: u32 = votes.iter().sum();
        f.leaf_probs.extend(votes.iter().map(|&v| v as f32 / total as f32));
        f.nodes.push(leaf(row));
        return me;
    }
    f.nodes.push(split(rng.below(f.num_features), rng.eighth(), 0, 0));
    let left = grow(rng, f, depth + 1, max_depth);
    let right = grow(rng, f, depth + 1, max_depth);
    f.nodes[me as usize].left = left;
    f.nodes[me as usize].right = right;
    me
}

fn random_forest(seed: u64, classes: u32, features: u32, trees: u32, max_depth: u32) -> Forest {
    let mut rng = Rng(seed);
    let mut f = Forest { num_classes: classes, num_features: features, ..Default::default() };
    for _ in 0..trees {
        let root = grow(&mut rng, &mut f, 0, max_depth);
        f.tree_roots.push(root);
    }
    f
}

/// Random feature blocks; the values repeat every `period` voxels.
fn blocks(seed: u64, size: [u32; 3], channels: u32, period: usize) -> Vec<BlockF32> {
    let mut rng = Rng(seed);
    let voxels = size.iter().map(|&s| s as usize).product::<usize>();
    (0..channels)
        .map(|_| {
            let base: Vec<f32> = (0..period.min(voxels)).map(|_| rng.eighth()).collect();
            BlockF32 { size, data: base.into_iter().cycle().take(voxels).collect() }
        })
        .collect()
}

fn row(features: &[BlockF32], voxel: usize) -> Vec<f32> {
    features.iter().map(|b| b.data[voxel]).collect()
}

/// First class with the largest value.
fn argmax(p: &[f32]) -> usize {
    (1..p.len()).fold(0, |best, c| if p[c] > p[best] { c } else { best })
}

/// Predict on the GPU and compare every voxel with the CPU reference.
fn compare(g: &GpuForest, forest: &Forest, features: &[BlockF32], period: usize) {
    let probs = g.predict_blocks(features).expect("predict");
    let labels = g.classify_blocks(features).expect("classify");
    assert_eq!(probs.len(), forest.num_classes as usize);
    assert_eq!(labels.size, features[0].size);
    let expected: Vec<_> =
        (0..period.min(features[0].data.len())).map(|v| reference_predict_row(forest, &row(features, v))).collect();
    for v in 0..features[0].data.len() {
        let want = &expected[v % expected.len()];
        let got: Vec<f32> = probs.iter().map(|b| b.data[v]).collect();
        for (c, (a, b)) in got.iter().zip(want).enumerate() {
            assert!((a - b).abs() <= 1e-5, "voxel {v} class {c}: {a} != {b}");
        }
        let label = labels.data[v] as usize;
        assert_eq!(label, argmax(&got) + 1, "voxel {v}");
        // Where the CPU has a clear winner or an exact tie, the GPU must pick the same.
        let best = want[argmax(want)];
        if want.iter().all(|&p| p == best || best - p > 1e-5) {
            assert_eq!(label, argmax(want) + 1, "voxel {v}: {want:?}");
        }
    }
}

fn two_trees() -> Forest {
    Forest {
        num_classes: 3,
        num_features: 2,
        tree_roots: vec![0, 5],
        nodes: vec![
            split(0, 0.5, 1, 2),
            leaf(0),
            split(1, 0.25, 3, 4),
            leaf(1),
            leaf(2),
            split(1, 0.75, 6, 7),
            leaf(3),
            leaf(2),
        ],
        leaf_probs: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.5, 0.5, 0.0],
    }
}

#[test]
fn hand_built_forest() {
    let (device, queue) = need_gpu!();
    let f = two_trees();
    let g = GpuForest::new(device, queue, &f).unwrap();
    compare(&g, &f, &blocks(1, [13, 7, 5], 2, usize::MAX), usize::MAX);
    compare(&g, &f, &blocks(2, [1, 1, 1], 2, usize::MAX), usize::MAX);
}

#[test]
fn random_forests() {
    let (device, queue) = need_gpu!();
    for (seed, classes, channels, trees, depth) in
        [(3, 2, 1, 1, 3), (4, 4, 7, 20, 8), (5, MAX_CLASSES, 3, 9, 6), (6, 1, 4, 5, 5)]
    {
        let f = random_forest(seed, classes, channels, trees, depth);
        let g = GpuForest::new(device, queue, &f).unwrap();
        compare(&g, &f, &blocks(seed + 100, [17, 9, 7], channels, usize::MAX), usize::MAX);
    }
}

#[test]
fn deepest_tree() {
    let (device, queue) = need_gpu!();
    // A chain of MAX_DEPTH splits; only the last right child gives class 2.
    let d = MAX_DEPTH;
    let mut nodes: Vec<_> = (0..d).map(|i| split(0, 0.5, d, if i + 1 == d { d + 1 } else { i + 1 })).collect();
    nodes.extend([leaf(0), leaf(1)]);
    let f = Forest { num_classes: 2, num_features: 1, tree_roots: vec![0], nodes, leaf_probs: vec![1.0, 0.0, 0.0, 1.0] };
    let g = GpuForest::new(device, queue, &f).unwrap();
    let x = [BlockF32 { size: [2, 1, 1], data: vec![0.0, 1.0] }];
    assert_eq!(g.classify_blocks(&x).unwrap().data, [1, 2]);
}

#[test]
fn ties_go_to_the_lower_class() {
    let (device, queue) = need_gpu!();
    // Two trees that always disagree: feature <= 0.5 gives a tie of classes 0 and 1,
    // otherwise a tie of classes 1 and 2.
    let f = Forest {
        num_classes: 3,
        num_features: 1,
        tree_roots: vec![0, 3],
        nodes: vec![split(0, 0.5, 1, 2), leaf(0), leaf(1), split(0, 0.5, 4, 5), leaf(1), leaf(2)],
        leaf_probs: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
    let g = GpuForest::new(device, queue, &f).unwrap();
    let x = [BlockF32 { size: [2, 1, 1], data: vec![0.0, 1.0] }];
    assert_eq!(g.classify_blocks(&x).unwrap().data, [1, 2]);
    compare(&g, &f, &x, usize::MAX);
}

#[test]
fn non_finite_features() {
    let (device, queue) = need_gpu!();
    let f = random_forest(7, 3, 2, 12, 6);
    let g = GpuForest::new(device, queue, &f).unwrap();
    let special = [
        f32::NAN,
        -f32::NAN,
        f32::from_bits(0x7f80_0001),
        f32::from_bits(u32::MAX),
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
        0.5,
    ];
    // Every pair of special values.
    let n = special.len();
    let size = [n as u32, n as u32, 1];
    let x = [
        BlockF32 { size, data: (0..n * n).map(|i| special[i % n]).collect() },
        BlockF32 { size, data: (0..n * n).map(|i| special[i / n]).collect() },
    ];
    compare(&g, &f, &x, usize::MAX);
}

#[test]
fn several_dispatches() {
    let (device, queue) = need_gpu!();
    // 2048 trees of depth 6 are more work than one submission takes for 20000 voxels.
    let mut f = random_forest(8, 3, 4, 16, 6);
    f.tree_roots = f.tree_roots.iter().copied().cycle().take(2048).collect();
    let g = GpuForest::new(device, queue, &f).unwrap();
    compare(&g, &f, &blocks(9, [50, 20, 20], 4, 101), 101);
}

#[test]
fn small_device_limits() {
    let _ = need_gpu!();
    let Some((device, queue)) = open(Some(1 << 14)) else { return };
    let f = random_forest(10, 3, 3, 4, 4);
    let g = GpuForest::new(&device, &queue, &f).unwrap();
    assert_eq!(g.max_voxels(), (1 << 14) / 12);
    // Larger than one call: predict_blocks cuts it into pieces.
    compare(&g, &f, &blocks(11, [20, 20, 13], 3, usize::MAX), usize::MAX);
    let buffer = storage(&device, 3 * 4 * 2000);
    assert!(matches!(g.predict(&buffer, 2000, 3), Err(Error::Gpu(_))));
    // A forest that does not fit the device is refused.
    let big = random_forest(12, 2, 2, 300, 4);
    assert!(matches!(GpuForest::new(&device, &queue, &big), Err(Error::Gpu(_))));
}

#[test]
fn labels_of_sizes_that_are_no_multiple_of_four() {
    let (device, queue) = need_gpu!();
    let f = random_forest(13, 5, 3, 8, 5);
    let g = GpuForest::new(device, queue, &f).unwrap();
    for n in [1, 2, 3, 4, 5, 63, 65, 1001] {
        // `compare` also checks that there is exactly one label per voxel, in its place.
        let x = blocks(14, [n, 1, 1], 3, usize::MAX);
        compare(&g, &f, &x, usize::MAX);
        assert_eq!(g.classify_blocks(&x).unwrap().data.len(), n as usize);
    }
}

fn storage(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn read(g: &Gpu, source: &wgpu::Buffer) -> Vec<u32> {
    let (device, queue) = g;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: source.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(source, 0, &staging, 0, source.size());
    queue.submit([encoder.finish()]);
    staging.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let data = staging.slice(..).get_mapped_range().expect("range");
    data.as_chunks::<4>().0.iter().map(|b| u32::from_ne_bytes(*b)).collect()
}

#[test]
fn predict_with_a_callers_buffer() {
    let gpu = need_gpu!();
    let (device, queue) = gpu;
    let f = two_trees();
    let g = GpuForest::new(device, queue, &f).unwrap();
    // Two voxels, layout channel * voxels + voxel, in a buffer that is longer than needed.
    let buffer = storage(device, 64);
    queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&[0.2f32, 0.9, 0.1, 0.8]));
    let out = g.predict(&buffer, 2, 2).unwrap();
    assert_eq!((out.voxels, out.classes), (2, 3));
    let probs: Vec<f32> = read(gpu, &out.probs).into_iter().map(f32::from_bits).collect();
    // Voxel 0 = (0.2, 0.1), voxel 1 = (0.9, 0.8); index = class * 2 + voxel.
    assert_eq!(probs, [0.75, 0.0, 0.25, 0.0, 0.0, 1.0]);
    // Labels 1 and 3 are the two lowest bytes of the one word.
    assert_eq!(read(gpu, &out.labels), [0x0301]);
}

#[test]
fn errors_and_empty_input() {
    let (device, queue) = need_gpu!();
    let g = GpuForest::new(device, queue, &two_trees()).unwrap();
    let buffer = storage(device, 64);
    assert!(matches!(g.predict(&buffer, 2, 3), Err(Error::Invalid(_))));
    assert!(matches!(g.predict(&buffer, 9, 2), Err(Error::Invalid(_))));
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 64,
        usage: wgpu::BufferUsages::UNIFORM,
        mapped_at_creation: false,
    });
    assert!(matches!(g.predict(&uniform, 2, 2), Err(Error::Gpu(_))));
    assert_eq!(g.predict(&buffer, 0, 2).unwrap().voxels, 0);
    let empty = vec![BlockF32::new([0, 4, 4]); 2];
    let probs = g.predict_blocks(&empty).unwrap();
    assert!(probs.len() == 3 && probs.iter().all(|b| b.size == [0, 4, 4] && b.data.is_empty()));
    assert!(g.classify_blocks(&empty).unwrap().data.is_empty());
    assert!(g.predict_blocks(&empty[..1]).is_err());
}
