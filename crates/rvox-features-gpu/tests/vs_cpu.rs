//! GPU features against the CPU reference, and the raw upload against the float upload.
//! Every test skips (prints a note) when there is no GPU adapter.

use rvox_core::{
    Block, BlockF32, CancelToken, Dims, Error, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow, Neighbourhood,
    Volume, VoxelBox, phantom,
};
use rvox_features::{RawBlock, compute_features, normalise, tile_input, tile_input_raw};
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
    let required_features = adapter.features() & wgpu::Features::TEXTURE_FORMAT_16BIT_NORM;
    let request = wgpu::DeviceDescriptor { required_limits: adapter.limits(), required_features, ..Default::default() };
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
    FeatureSet { version: 0, neighbourhood: n, features: FeatureKind::ALL.map(|kind| FeatureSpec { kind, sigma_vox: sigma }).to_vec() }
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
                let set = FeatureSet { version: 0, neighbourhood: n, features: vec![FeatureSpec { kind, sigma_vox: sigma }] };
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

// ----- The raw upload: 8-bit or 16-bit tiles, normalised on the GPU -----

/// Largest accepted difference between the raw path and the float path on the GPU.
const RAW_TOLERANCE: f32 = 1e-5;

/// Seeded grey values over the whole range of the voxel type.
fn noise_volume(dims: Dims, sixteen_bit: bool) -> Volume {
    let mut state = 23u32;
    let mut next = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state >> 16
    };
    let n = dims.voxels();
    if sixteen_bit {
        Volume::from_u16(dims, [1.0; 3], (0..n).map(|_| next() as u16).collect()).expect("volume")
    } else {
        Volume::from_u8(dims, [1.0; 3], (0..n).map(|_| (next() >> 8) as u8).collect()).expect("volume")
    }
}

/// The default, a narrow one, and two without width (a step; 51/255 = 13107/65535 = 0.2
/// is also a grey value of both depths).
fn windows() -> [IntensityWindow; 4] {
    [(0.0, 1.0), (0.2, 0.7), (0.5, 0.5), (0.2, 0.2)].map(|(lo, hi)| IntensityWindow { lo, hi })
}

/// Largest difference between two sets of channels; the shapes must be equal.
fn largest_difference(a: &[BlockF32], b: &[BlockF32], what: &str) -> f32 {
    assert_eq!(a.len(), b.len(), "{what}");
    let mut worst = 0.0f32;
    for (x, y) in a.iter().zip(b) {
        assert_eq!((x.size, x.data.len()), (y.size, y.data.len()), "{what}");
        for (&v, &w) in x.data.iter().zip(&y.data) {
            assert!(v.is_finite() && w.is_finite(), "{what}: {v} and {w}");
            worst = worst.max((v - w).abs());
        }
    }
    worst
}

#[test]
fn raw_upload_gives_the_same_features_as_float_upload_and_cpu() {
    let g = need_gpu!();
    let gpu = features(g);
    let (mut worst_float, mut worst_cpu) = (0.0f32, 0.0f32);
    for sixteen_bit in [false, true] {
        let volume = noise_volume(Dims::new(19, 14, 9), sixteen_bit);
        // Sides that are not multiples of 4, at the border of the volume and away from it.
        for core in [VoxelBox::new([0; 3], [13, 9, 7]), VoxelBox::new([6, 5, 2], [13, 9, 7])] {
            for n in [Neighbourhood::Slice2D, Neighbourhood::Volume3D] {
                for kind in FeatureKind::ALL {
                    let set = FeatureSet { version: 0, neighbourhood: n, features: vec![FeatureSpec { kind, sigma_vox: 1.0 }] };
                    let raw = tile_input_raw(&volume, core, &set);
                    for window in windows() {
                        let what = format!("{kind:?} {n:?} 16 bit {sixteen_bit} {core:?} {window:?}");
                        let input = tile_input(&volume, core, &set, window);
                        let got = gpu.compute_raw(&raw, window, &set).expect("raw");
                        assert_eq!(got.len(), set.channels(), "{what}");
                        let float = gpu.compute(&input, &set).expect("float");
                        let d = largest_difference(&got, &float, &what);
                        assert!(d <= RAW_TOLERANCE, "{what}: raw and float differ by {d}");
                        worst_float = worst_float.max(d);
                        let cpu = compute_features(&input, &set, &CancelToken::new()).expect("cpu");
                        let d = largest_difference(&got, &cpu, &what);
                        assert!(d <= TOLERANCE, "{what}: raw GPU and CPU differ by {d}");
                        worst_cpu = worst_cpu.max(d);
                    }
                }
            }
        }
    }
    eprintln!("largest difference: raw against float upload {worst_float:e}, raw against CPU {worst_cpu:e}");
}

/// Feature sets of version 1 with large scales: reduced copies, enlargement and the mix with
/// full-size features, against the CPU, on tiles whose borders cut the blocks of the copy.
#[test]
fn reduced_scales_match_the_cpu() {
    let g = need_gpu!();
    let gpu = features(g);
    let cancel = CancelToken::new();
    let window = IntensityWindow::default();
    let volume = noise_volume(Dims::new(61, 47, 35), true);
    let mut worst = 0.0f32;
    for n in [Neighbourhood::Volume3D, Neighbourhood::Slice2D] {
        for sigma in [5.0, 9.0] {
            let mut set = every_kind(n, sigma);
            set.version = rvox_core::FEATURE_VERSION;
            set.features.insert(2, FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.0 });
            assert!(set.is_reduced());
            assert!(gpu.compute_raw(&tile_input_raw(&volume, VoxelBox::new([0; 3], [8; 3]), &set), window, &set).is_err());
            for core in [VoxelBox::new([0, 0, 0], [61, 47, 35]), VoxelBox::new([13, 7, 5], [23, 19, 11]), VoxelBox::new([40, 30, 34], [21, 17, 1])] {
                let want = rvox_features::compute_region(&volume, core, &set, window, &cancel).expect("cpu");
                let tile = rvox_features::tile_levels(&volume, core, &set, window).expect("levels");
                let got = gpu.compute_levels(&tile, window, &set).expect("gpu");
                let what = format!("{n:?} sigma {sigma} core {core:?}");
                let d = largest_difference(&got, &want, &what);
                assert!(d <= TOLERANCE, "{what}: GPU and CPU differ by {d}");
                worst = worst.max(d);
            }
        }
    }
    eprintln!("largest difference of reduced features, GPU against CPU: {worst:e}");
}

/// A sigma far below one voxel gives the weights 0, 1, 0: "Smoothed" then returns the block
/// that the unpack pass made.
fn identity_2d() -> FeatureSet {
    FeatureSet {
        version: 0,
        neighbourhood: Neighbourhood::Slice2D,
        features: vec![FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 0.01 }],
    }
}

/// A raw tile with a core of `core` voxels (one halo voxel in x and y). The core holds the
/// values 0, 1, 2, ... so that every value is seen.
fn counting_tile(core: [u32; 3], sixteen_bit: bool) -> RawBlock {
    let size = [core[0] + 2, core[1] + 2, core[2]];
    let mut index = Vec::new();
    for z in 0..size[2] {
        for y in 0..size[1] {
            for x in 0..size[0] {
                let inside = |v: u32, n: u32| (v.max(1) - 1).min(n - 1);
                index.push(inside(x, core[0]) + core[0] * (inside(y, core[1]) + core[1] * z));
            }
        }
    }
    if sixteen_bit {
        RawBlock::U16(Block { size, data: index.iter().map(|&i| i as u16).collect() })
    } else {
        RawBlock::U8(Block { size, data: index.iter().map(|&i| i as u8).collect() })
    }
}

fn assert_unpacked(gpu: &GpuFeatures, raw: &RawBlock, core: [u32; 3], window: IntensityWindow) -> f32 {
    let set = identity_2d();
    let got = gpu.compute_raw(raw, window, &set).expect("raw");
    let whole = normalise(raw, window);
    let mut want = BlockF32::new(core);
    for z in 0..core[2] {
        for y in 0..core[1] {
            for x in 0..core[0] {
                want.set(x, y, z, whole.get(x + 1, y + 1, z));
            }
        }
    }
    let what = format!("unpack {core:?} {window:?}, {} bytes", raw.bytes());
    let d = largest_difference(&got, &[want], &what);
    assert!(d <= RAW_TOLERANCE, "{what}: {d}");
    d
}

/// Every grey value of both depths, converted on the GPU, against the CPU conversion.
#[test]
fn every_raw_value_is_unpacked_and_normalised() {
    let g = need_gpu!();
    let gpu = features(g);
    let mut worst = 0.0f32;
    for window in windows() {
        worst = worst.max(assert_unpacked(&gpu, &counting_tile([16, 16, 1], false), [16, 16, 1], window));
        worst = worst.max(assert_unpacked(&gpu, &counting_tile([256, 256, 1], true), [256, 256, 1], window));
    }
    // Block sizes with every number of values in the last 32-bit word.
    for width in 1..=8 {
        for sixteen_bit in [false, true] {
            let core = [width, 1, 1];
            worst = worst.max(assert_unpacked(&gpu, &counting_tile(core, sixteen_bit), core, IntensityWindow::default()));
        }
    }
    eprintln!("largest difference of the unpacked values against the CPU: {worst:e}");
}

#[test]
fn raw_buffer_holds_the_same_values_as_compute_raw() {
    let g = need_gpu!();
    let gpu = features(g);
    let window = IntensityWindow { lo: 0.2, hi: 0.7 };
    for sixteen_bit in [false, true] {
        let volume = noise_volume(Dims::new(16, 12, 10), sixteen_bit);
        for n in [Neighbourhood::Slice2D, Neighbourhood::Volume3D] {
            let set = every_kind(n, 1.0);
            let raw = tile_input_raw(&volume, VoxelBox::new([3, 2, 1], [7, 6, 5]), &set);
            let tile = gpu.compute_raw_to_buffer(&raw, window, &set).expect("tile");
            assert_eq!((tile.size, tile.voxels, tile.channels as usize), ([7, 6, 5], 210, set.channels()));
            assert!(tile.buffer.usage().contains(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC));
            let blocks = gpu.compute_raw(&raw, window, &set).expect("compute");
            let flat: Vec<f32> = blocks.iter().flat_map(|b| b.data.iter().copied()).collect();
            assert_eq!(read_tile(g, &tile), flat);
        }
    }
}

#[test]
fn bad_raw_input_and_too_large_raw_tiles_are_errors() {
    let g = need_gpu!();
    let limits = wgpu::Limits { max_storage_buffer_binding_size: 1 << 18, ..Default::default() };
    let request = wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() };
    let (device, queue) = pollster::block_on(g.adapter.request_device(&request)).expect("small device");
    let gpu = GpuFeatures::new(&device, &queue).expect("pipelines");
    let set = every_kind(Neighbourhood::Volume3D, 1.0);
    let w = IntensityWindow::default();
    let empty = FeatureSet::default();
    let u8_block = |size: [u32; 3], values: usize| RawBlock::U8(Block { size, data: vec![0; values] });
    let u16_block = |size: [u32; 3], values: usize| RawBlock::U16(Block { size, data: vec![0; values] });

    for bad in [
        u8_block([3, 3, 3], 27),        // smaller than the halo
        u8_block([20, 20, 20], 10),     // too few values
        u16_block([20, 20, 20], 8001),  // too many values
        u16_block([0, 0, 0], 0),        // nothing
        u8_block([u32::MAX; 3], 4),     // absurd size
    ] {
        assert!(matches!(gpu.compute_raw(&bad, w, &set), Err(Error::Invalid(_))), "{:?}", bad.size());
        assert!(gpu.compute_raw_to_buffer(&bad, w, &set).is_err(), "{:?}", bad.size());
    }
    assert!(gpu.compute_raw(&u8_block([2, 2, 2], 8), w, &empty).expect("no features").is_empty());
    assert!(gpu.compute_raw(&u8_block([2, 2, 2], 7), w, &empty).is_err());
    assert!(gpu.compute_raw_to_buffer(&u8_block([2, 2, 2], 8), w, &empty).is_err());
    for (lo, hi) in [(f32::NAN, 1.0), (0.0, f32::INFINITY)] {
        let window = IntensityWindow { lo, hi };
        assert!(gpu.compute_raw(&u8_block([20, 20, 20], 8000), window, &set).is_err(), "{lo} {hi}");
        assert!(gpu.compute_raw(&u8_block([2, 2, 2], 8), window, &empty).is_err(), "{lo} {hi}");
    }

    // The tile size limit of the float path holds for the raw path.
    let side = (gpu.max_core_voxels(set.channels() as u32, set.halo()) as f64).cbrt().round() as u32;
    let volume = noise_volume(Dims::new(side + 8, side + 8, side + 8), true);
    let fits = tile_input_raw(&volume, VoxelBox::new([0; 3], [side; 3]), &set);
    assert_eq!(gpu.compute_raw(&fits, w, &set).expect("largest tile").len(), set.channels());
    let too_large = tile_input_raw(&volume, VoxelBox::new([0; 3], [side + 8; 3]), &set);
    let result = gpu.compute_raw(&too_large, w, &set);
    assert!(matches!(result, Err(Error::Gpu(_))), "{result:?}");
}

/// The 3-D texture of a volume, as the renderer makes it.
fn texture_of(g: &Gpu, volume: &Volume) -> wgpu::TextureView {
    let d = volume.dims();
    let (format, bytes) = match volume.voxel_type() {
        rvox_core::VoxelType::U8 => (wgpu::TextureFormat::R8Unorm, 1),
        rvox_core::VoxelType::U16 => (wgpu::TextureFormat::R16Unorm, 2),
    };
    let size = wgpu::Extent3d { width: d.x, height: d.y, depth_or_array_layers: d.z };
    let texture = g.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(d.x * bytes), rows_per_image: Some(d.y) };
    g.queue.write_texture(texture.as_image_copy(), volume.as_bytes(), layout, size);
    texture.create_view(&Default::default())
}

/// A tile that is read from the texture of the renderer has the features of a tile that the
/// processor cuts and sends, bit for bit: 8 and 16 bit (every raw value occurs), with and
/// without reduced copies, inside the volume and at its edges.
#[test]
fn a_volume_texture_gives_the_same_bits() {
    let g = need_gpu!();
    let gpu = features(g);
    let dims = Dims::new(67, 61, 53);
    // Every raw value occurs, in an order without a pattern: 40503 is odd.
    let raw16: Vec<u16> = (0..dims.voxels()).map(|i| (i as u32).wrapping_mul(40503) as u16).collect();
    let raw8: Vec<u8> = raw16.iter().map(|&v| (v >> 8) as u8 ^ v as u8).collect();
    let mut volumes = vec![Volume::from_u8(dims, [1.0; 3], raw8).unwrap()];
    if g.device.features().contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM) {
        volumes.push(Volume::from_u16(dims, [1.0; 3], raw16).unwrap());
    }
    let f = |kind, sigma_vox| FeatureSpec { kind, sigma_vox };
    let small = vec![f(FeatureKind::Smoothed, 0.3), f(FeatureKind::HessianEigenvalues, 1.0)];
    let large = vec![f(FeatureKind::Smoothed, 9.0), f(FeatureKind::StructureTensorEigenvalues, 1.0), f(FeatureKind::GradientMagnitude, 5.0)];
    let window = IntensityWindow { lo: 0.1, hi: 0.95 };
    for volume in &volumes {
        let max = volume.voxel_type().max_value();
        let source = gpu.texture_volume(&texture_of(g, volume), dims, max, window).unwrap();
        for neighbourhood in [Neighbourhood::Volume3D, Neighbourhood::Slice2D] {
            for (version, list) in [(0, &small), (0, &large), (1, &large)] {
                let set = FeatureSet { version, neighbourhood, features: list.clone() };
                for core in [VoxelBox::new([0, 0, 0], [20, 17, 9]), VoxelBox::new([30, 25, 20], [16, 16, 16]), VoxelBox::new([51, 45, 40], [16, 16, 13])] {
                    let levels = rvox_features::tile_levels(volume, core, &set, window).unwrap();
                    let want = gpu.compute_levels(&levels, window, &set).unwrap();
                    let got = gpu.compute_texture(&source, core, &set).unwrap();
                    assert_eq!(got.len(), want.len());
                    for (c, (a, b)) in got.iter().zip(&want).enumerate() {
                        assert_eq!(a.size, b.size);
                        let differ = a.data.iter().zip(&b.data).filter(|(a, b)| a.to_bits() != b.to_bits()).count();
                        assert_eq!(differ, 0, "max {max} {neighbourhood:?} version {version} {core:?} channel {c}");
                    }
                }
            }
        }
    }
    assert!(gpu.texture_volume(&texture_of(g, &volumes[0]), dims, 1000, window).is_err());
}

/// Features of vote images that are in a buffer of the card, for a box of the scan only: bit for
/// bit those of each image as a whole volume, in the scan and at its edges, with a mask too.
#[test]
fn votes_on_the_card_give_the_same_bits() {
    let g = need_gpu!();
    let gpu = features(g);
    let dims = Dims::new(90, 61, 58);
    // Four bytes for each voxel, in two words (as for four to six classes).
    let byte = |image: usize, v: usize| ((v as u32).wrapping_mul(40503).wrapping_add(image as u32 * 7919) >> 5) as u8;
    let mut mask = rvox_core::BitMask::new(dims);
    for z in 0..dims.z {
        for y in 0..dims.y {
            for x in 0..dims.x {
                mask.set(x, y, z, (x + 2 * y + 3 * z) % 7 < 4);
            }
        }
    }
    let image_of = |image: Option<usize>, masked: bool| {
        let data = (0..dims.voxels())
            .map(|v| {
                let [x, y, z] = [v as u32 % dims.x, v as u32 / dims.x % dims.y, v as u32 / (dims.x * dims.y)];
                if masked && !mask.get(x, y, z) { 0 } else { image.map_or(255, |i| byte(i, v)) }
            })
            .collect();
        Volume::from_u8(dims, [1.0; 3], data).unwrap()
    };
    let window = IntensityWindow::default();
    let one = |sigma_vox| FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox };
    for neighbourhood in [Neighbourhood::Volume3D, Neighbourhood::Slice2D] {
        for scales in [vec![2.0, 4.0, 8.0], vec![5.0, 1.0]] {
            let set = FeatureSet { version: 1, neighbourhood, features: scales.iter().map(|&s| one(s)).collect() };
            for core in [VoxelBox::new([0, 0, 0], [20, 17, 9]), VoxelBox::new([41, 25, 26], [13, 12, 7]), VoxelBox::new([80, 45, 57], [10, 16, 1])] {
                let at = rvox_features::reduced::input_box(dims, core, &set);
                let mut bytes = Vec::with_capacity(at.voxels() * 8);
                for z in at.origin[2]..at.end()[2] {
                    for y in at.origin[1]..at.end()[1] {
                        for x in at.origin[0]..at.end()[0] {
                            bytes.extend((0..8).map(|image| byte(image, dims.index(x, y, z))));
                        }
                    }
                }
                let filled = |bytes: &[u8]| {
                    let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
                    let b = g.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes.len() as u64, usage, mapped_at_creation: false });
                    g.queue.write_buffer(&b, 0, bytes);
                    b
                };
                let votes = filled(&bytes);
                let bits = filled(bytemuck::cast_slice(&rvox_features_gpu::mask_rows(&mask, at)));
                for masked in [false, true] {
                    let images = rvox_features_gpu::VoteImages { votes: &votes, words: 2, at, dims, mask: masked.then_some(&bits) };
                    let got = read_tile(g, &gpu.compute_votes_to_buffer(&images, &[1, 6], core, &set).unwrap());
                    let mut wanted = vec![Some(1), Some(6)];
                    wanted.extend(masked.then_some(None));
                    let want: Vec<f32> = wanted
                        .into_iter()
                        .flat_map(|image| {
                            let levels = rvox_features::tile_levels(&image_of(image, masked), core, &set, window).unwrap();
                            gpu.compute_levels(&levels, window, &set).unwrap()
                        })
                        .flat_map(|b| b.data)
                        .collect();
                    assert_eq!(got.len(), want.len());
                    let differ = got.iter().zip(&want).filter(|(a, b)| a.to_bits() != b.to_bits()).count();
                    assert_eq!(differ, 0, "{neighbourhood:?} {scales:?} {core:?} masked {masked}");
                }
            }
        }
    }
}
