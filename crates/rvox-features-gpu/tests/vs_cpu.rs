//! GPU features against the CPU reference. Every test skips (prints a note) when there is no
//! GPU adapter.

use rvox_core::{
    BlockF32, CancelToken, Error, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow, Neighbourhood, Volume, VoxelBox,
    phantom,
};
use rvox_features::{compute_features, tile_input};
use rvox_features_gpu::{GpuFeatureTile, GpuFeatures};
use std::sync::OnceLock;

/// Largest accepted difference between a GPU and a CPU value (the contract).
const TOLERANCE: f32 = 1e-3;

struct Gpu {
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn open() -> Result<Gpu, String> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::PRIMARY;
    let instance = wgpu::Instance::new(desc);
    let mut adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
    // Real graphics cards first, software renderers last.
    adapters.sort_by_key(|a| match a.get_info().device_type {
        wgpu::DeviceType::DiscreteGpu => 0,
        wgpu::DeviceType::IntegratedGpu => 1,
        wgpu::DeviceType::Cpu => 3,
        _ => 2,
    });
    let adapter = adapters.into_iter().next().ok_or("no adapter found")?;
    let request = wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() };
    let (device, queue) = pollster::block_on(adapter.request_device(&request)).map_err(|e| e.to_string())?;
    Ok(Gpu { adapter, device, queue })
}

fn gpu() -> Option<&'static Gpu> {
    static CTX: OnceLock<Option<Gpu>> = OnceLock::new();
    CTX.get_or_init(|| match open() {
        Ok(g) => {
            let info = g.adapter.get_info();
            eprintln!("rvox-features-gpu tests on: {} ({:?}, {:?})", info.name, info.backend, info.device_type);
            Some(g)
        }
        Err(e) => {
            eprintln!("NOTE: no GPU adapter, skipping GPU tests: {e}");
            None
        }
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

fn features(g: &Gpu) -> GpuFeatures {
    GpuFeatures::new(&g.device, &g.queue).expect("feature pipelines")
}

fn every_kind(n: Neighbourhood, sigma: f32) -> FeatureSet {
    FeatureSet { neighbourhood: n, features: FeatureKind::ALL.map(|kind| FeatureSpec { kind, sigma_vox: sigma }).to_vec() }
}

/// The input block of the region `core` of `volume`.
fn block(volume: &Volume, core: VoxelBox, set: &FeatureSet) -> BlockF32 {
    tile_input(volume, core, set, IntensityWindow::default())
}

/// Seeded noise: strong derivatives in every direction, the hardest case for the tolerance.
fn noise(set: &FeatureSet, core: [u32; 3]) -> BlockF32 {
    let h = set.halo();
    let mut b = BlockF32::new([core[0] + 2 * h[0], core[1] + 2 * h[1], core[2] + 2 * h[2]]);
    let mut state = 7u32;
    for v in &mut b.data {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *v = (state >> 8) as f32 / (1u32 << 24) as f32;
    }
    b
}

fn assert_same_as_cpu(gpu: &GpuFeatures, input: &BlockF32, set: &FeatureSet, what: &str) {
    let want = compute_features(input, set, &CancelToken::new()).expect("cpu");
    let got = gpu.compute(input, set).expect("gpu");
    assert_eq!(got.len(), set.channels(), "{what}");
    assert_eq!(want.len(), got.len(), "{what}");
    for (channel, (g, w)) in got.iter().zip(&want).enumerate() {
        assert_eq!(g.size, w.size, "{what}, channel {channel}");
        for (i, (a, b)) in g.data.iter().zip(&w.data).enumerate() {
            assert!((a - b).abs() <= TOLERANCE, "{what}, channel {channel}, voxel {i}: GPU {a}, CPU {b}");
        }
    }
}

#[test]
fn every_kind_alone_matches_the_cpu() {
    let g = need_gpu!();
    let gpu = features(g);
    let volume = phantom::cube(24);
    for n in [Neighbourhood::Slice2D, Neighbourhood::Volume3D] {
        for kind in FeatureKind::ALL {
            for sigma in [0.7, 1.6] {
                let set = FeatureSet { neighbourhood: n, features: vec![FeatureSpec { kind, sigma_vox: sigma }] };
                let input = block(&volume, VoxelBox::new([0; 3], [24; 3]), &set);
                assert_same_as_cpu(&gpu, &input, &set, &format!("{kind:?} {n:?} sigma {sigma}"));
            }
        }
    }
}

/// Several sigmas in one set, shared smoothing, and a core with three different sides (a
/// mixed-up axis or stride would show here).
#[test]
fn mixed_set_on_noise_matches_the_cpu() {
    let g = need_gpu!();
    let gpu = features(g);
    for n in [Neighbourhood::Slice2D, Neighbourhood::Volume3D] {
        let mut set = every_kind(n, 1.0);
        set.features.extend(every_kind(n, 2.0).features.into_iter().rev());
        set.features.push(FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 0.3 });
        assert_same_as_cpu(&gpu, &noise(&set, [21, 9, 6]), &set, &format!("noise {n:?}"));
        // A core of one voxel.
        assert_same_as_cpu(&gpu, &noise(&set, [1, 1, 1]), &set, &format!("one voxel {n:?}"));
    }
}

/// Flat input gives zero matrices and repeated eigenvalues.
#[test]
fn constant_input_gives_zero_derivatives() {
    let g = need_gpu!();
    let gpu = features(g);
    let set = every_kind(Neighbourhood::Volume3D, 1.0);
    let mut input = noise(&set, [5, 5, 5]);
    input.data.fill(0.5);
    let got = gpu.compute(&input, &set).expect("gpu");
    assert!(got[0].data.iter().all(|v| (v - 0.5).abs() < 1e-6));
    assert!(got[1..].iter().all(|c| c.data.iter().all(|v| v.abs() < 1e-4)));
}

fn read_tile(g: &Gpu, tile: &GpuFeatureTile) -> Vec<f32> {
    let bytes = tile.voxels as u64 * tile.channels as u64 * 4;
    let staging = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = g.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(&tile.buffer, 0, &staging, 0, bytes);
    g.queue.submit([encoder.finish()]);
    staging.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    g.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("poll");
    let values = bytemuck::pod_collect_to_vec(&staging.slice(..).get_mapped_range().expect("range"));
    staging.unmap();
    values
}

#[test]
fn buffer_holds_the_same_values_as_compute() {
    let g = need_gpu!();
    let gpu = features(g);
    for n in [Neighbourhood::Slice2D, Neighbourhood::Volume3D] {
        let set = every_kind(n, 1.0);
        let input = noise(&set, [7, 6, 5]);
        let tile = gpu.compute_to_buffer(&input, &set).expect("tile");
        assert_eq!(tile.size, [7, 6, 5]);
        assert_eq!(tile.voxels, 210);
        assert_eq!(tile.channels as usize, set.channels());
        assert!(tile.buffer.usage().contains(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC));
        let blocks = gpu.compute(&input, &set).expect("compute");
        let flat: Vec<f32> = blocks.iter().flat_map(|b| b.data.iter().copied()).collect();
        assert_eq!(read_tile(g, &tile), flat);
    }
}

#[test]
fn bad_input_and_too_large_tiles_are_errors() {
    let g = need_gpu!();
    // A device with a very small binding limit.
    let limits = wgpu::Limits { max_storage_buffer_binding_size: 1 << 18, ..Default::default() };
    let request = wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() };
    let (device, queue) = pollster::block_on(g.adapter.request_device(&request)).expect("small device");
    let gpu = GpuFeatures::new(&device, &queue).expect("pipelines");
    let set = every_kind(Neighbourhood::Volume3D, 1.0);

    assert!(gpu.compute(&BlockF32::new([3, 3, 3]), &set).is_err(), "smaller than the halo");
    let short = BlockF32 { size: [20, 20, 20], data: vec![0.0; 10] };
    assert!(gpu.compute(&short, &set).is_err());
    let empty = FeatureSet::default();
    assert!(gpu.compute(&BlockF32::new([2, 2, 2]), &empty).expect("no features").is_empty());
    assert!(gpu.compute_to_buffer(&BlockF32::new([2, 2, 2]), &empty).is_err());

    let side = (gpu.max_core_voxels(set.channels() as u32, set.halo()) as f64).cbrt().round() as u32;
    assert!(side > 0);
    assert_same_as_cpu(&gpu, &noise(&set, [side; 3]), &set, "largest tile");
    let too_large = gpu.compute(&noise(&set, [side + 8; 3]), &set);
    assert!(matches!(too_large, Err(Error::Gpu(_))), "{too_large:?}");
}
