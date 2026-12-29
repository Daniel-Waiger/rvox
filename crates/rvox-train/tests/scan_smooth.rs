//! "Smooth the result" over a whole scan: every way gives, voxel for voxel, the classes of a
//! plain reference. The reference takes the probabilities of the reference shader for the whole
//! scan and sums them on the processor, one voxel after the other, without any tile. So a tile
//! seam of the run would show. The slice preview gives the same classes on its slice.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{
    BitMask, CancelToken, Dims, FEATURE_VERSION, IntensityWindow, LabelReduction, NeighbourUse, Neighbourhood, Neighbours,
    PixelClassifier, Volume, VoxelBox,
};
use rvox_features_gpu::GpuFeatures;
use rvox_forest_gpu::GpuForest;
use rvox_labels::DenseReader;
use rvox_render::{BackendPref, GpuContext, VolumeRenderer};
use rvox_train::{Compute, Inside, Predictor, ScanRequest, Show, classify_scan_inside};
use std::path::Path;

const DIMS: Dims = Dims { x: 147, y: 139, z: 133 };

fn gpu() -> Option<GpuContext> {
    GpuContext::new_headless(BackendPref::Auto).map_err(|e| eprintln!("NOTE: no graphics card, skipping: {e}")).ok()
}

fn read(path: &Path, dims: Dims) -> Vec<u8> {
    DenseReader::<u8>::open(path).unwrap().read_box(VoxelBox::of_dims(dims)).unwrap().data
}

fn read_texture(g: &GpuContext, t: &wgpu::Texture, dims: Dims) -> Vec<u8> {
    let pitch = dims.x.next_multiple_of(256);
    let buffer = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(pitch) * u64::from(dims.y) * u64::from(dims.z),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = g.device.create_command_encoder(&Default::default());
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: Some(dims.y) };
    encoder.copy_texture_to_buffer(t.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, t.size());
    g.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap();
    data.chunks_exact(pitch as usize).flat_map(|row| row[..dims.x as usize].to_vec()).collect()
}

fn overlay(g: &GpuContext, dims: Dims) -> wgpu::Texture {
    g.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: dims.x, height: dims.y, depth_or_array_layers: dims.z },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn assert_same(got: &[u8], want: &[u8], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    let differ = got.iter().zip(want).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{what}: {differ} of {} voxels have another class", want.len());
}

/// The probabilities of the reference shader for the whole scan, `[class][voxel]`.
fn probabilities(g: &GpuContext, c: &PixelClassifier, v: &Volume) -> Vec<Vec<f32>> {
    let features = GpuFeatures::new(&g.device, &g.queue).unwrap();
    let forest = GpuForest::new(&g.device, &g.queue, &c.forest).unwrap();
    let dims = v.dims();
    let mut out = vec![vec![0.0; dims.voxels()]; c.forest.num_classes as usize];
    let window = IntensityWindow::default();
    for tile in VoxelBox::tiles(dims, [64; 3]) {
        let f = if c.features.is_reduced() {
            features.compute_levels_to_buffer(&rvox_features::tile_levels(v, tile, &c.features, window).unwrap(), window, &c.features)
        } else {
            features.compute_raw_to_buffer(&rvox_features::tile_input_raw(v, tile, &c.features), window, &c.features)
        }
        .unwrap();
        let prediction = forest.predict(&f.buffer, f.voxels, f.channels).unwrap();
        let probs = forest.read_probs(&prediction).unwrap();
        for (class, out) in out.iter_mut().enumerate() {
            let mut i = class * tile.voxels();
            for z in tile.origin[2]..tile.origin[2] + tile.size[2] {
                for y in tile.origin[1]..tile.origin[1] + tile.size[1] {
                    for x in tile.origin[0]..tile.origin[0] + tile.size[0] {
                        out[dims.index(x, y, z)] = probs[i];
                        i += 1;
                    }
                }
            }
        }
    }
    out
}

/// The plain way: for each voxel, the sum of the votes of its neighbours.
fn reference(probs: &[Vec<f32>], dims: Dims, reach: [u32; 3], mask: Option<&BitMask>) -> Vec<u8> {
    let inside = |x, y, z| mask.is_none_or(|m| m.get(x, y, z));
    let vote = |p: f32| u32::from((p * 255.0 + 0.5) as u8);
    let around = |c: u32, reach: u32, len: u32| c.saturating_sub(reach)..(c + reach + 1).min(len);
    let mut out = vec![0; dims.voxels()];
    for z in 0..dims.z {
        for y in 0..dims.y {
            for x in 0..dims.x {
                if !inside(x, y, z) {
                    continue;
                }
                let here = dims.index(x, y, z);
                let own = (1..probs.len()).fold(0, |best, c| if probs[c][here] > probs[best][here] { c } else { best });
                let mut sums = [0u32; 8];
                for k in around(z, reach[2], dims.z) {
                    for j in around(y, reach[1], dims.y) {
                        for i in around(x, reach[0], dims.x) {
                            if inside(i, j, k) {
                                let at = dims.index(i, j, k);
                                for (sum, p) in sums.iter_mut().zip(probs) {
                                    *sum += vote(p[at]);
                                }
                            }
                        }
                    }
                }
                let most = *sums[..probs.len()].iter().max().unwrap();
                let class = if sums[own] == most { own } else { sums.iter().position(|&s| s == most).unwrap() };
                out[here] = class as u8 + 1;
            }
        }
    }
    out
}

/// A tilted slab and single voxels, with a part of the scan left out.
fn mask() -> BitMask {
    let mut m = BitMask::new(DIMS);
    for z in 0..DIMS.z {
        for y in 0..DIMS.y {
            for x in 0..120 {
                m.set(x, y, z, (20..60).contains(&((x + y / 2 + z / 3) % 100)) || (x * 7 + y * 13 + z * 31) % 11 == 0);
            }
        }
    }
    m
}

/// The preview of a slice of each plane, at the borders and at the seams of the tiles.
fn previews(p: &Predictor, v: &Volume, whole: &[u8], mask: Option<&BitMask>, what: &str) {
    let d = v.dims();
    let slices = [
        VoxelBox::new([0, 0, 0], [d.x, d.y, 1]),
        VoxelBox::new([0, 0, 63], [d.x, d.y, 1]),
        VoxelBox::new([0, 0, d.z - 1], [d.x, d.y, 1]),
        VoxelBox::new([0, 70, 0], [d.x, 1, d.z]),
        VoxelBox::new([40, 0, 0], [1, d.y, d.z]),
    ];
    for slice in slices {
        let mut got = p.classify_inside(v, slice, mask, &CancelToken::new()).unwrap();
        assert!(got.used_gpu && got.uncertainty.is_some());
        if let Some(m) = mask {
            m.clear_outside(slice, &mut got.labels.data).unwrap();
        }
        let [ox, oy, oz] = slice.origin;
        let [sx, sy, sz] = slice.size;
        let want: Vec<u8> = (oz..oz + sz)
            .flat_map(|z| (oy..oy + sy).flat_map(move |y| (ox..ox + sx).map(move |x| d.index(x, y, z))))
            .map(|i| whole[i])
            .collect();
        assert_same(&got.labels.data, &want, &format!("{what}, preview of {slice:?}"));
    }
}

#[test]
fn the_smoothed_run_gives_the_classes_of_the_reference() {
    let Some(g) = gpu() else { return };
    let helper = gpu().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cancel = CancelToken::new();
    let cases = [
        // 16 bit, radius, 2-D, heavy features
        (false, 1, false, false),
        (true, 1, false, true),
        (false, 3, false, false),
        (false, 2, true, false),
    ];
    for (sixteen, radius, flat, heavy) in cases {
        let mut set = synthetic::features(heavy, FEATURE_VERSION);
        if flat {
            set.neighbourhood = Neighbourhood::Slice2D;
        }
        let mut classifier = synthetic::classifier(&set, 50, 5000, 20);
        classifier.neighbours = Neighbours { mode: NeighbourUse::Smooth, radius };
        let volume = synthetic::scan(DIMS, 50, sixteen);
        let reach = classifier.neighbours.reach(set.neighbourhood);
        assert_eq!(reach[2], if flat { 0 } else { u32::from(radius) });
        let probs = probabilities(&g, &classifier, &volume);
        let one = Compute::gpu(&g.device, &g.queue);
        let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
        r.set_volume(&g.device, &g.queue, &volume).unwrap();
        for mask in [None, Some(mask())] {
            let mask = mask.as_ref();
            let want = reference(&probs, DIMS, reach, mask);
            let plain = reference(&probs, DIMS, [0; 3], mask);
            assert!(want.iter().zip(&plain).filter(|(a, b)| a != b).count() > 1000, "the smoothing changes classes");
            let name = format!("{sixteen} radius {radius} flat {flat} heavy {heavy} mask {}", mask.is_some());
            for (with_helper, show_it, from_texture) in [(false, false, false), (false, true, true), (true, true, false)] {
                let compute = if with_helper { one.clone().with_helpers(vec![(helper.device.clone(), helper.queue.clone())]) } else { one.clone() };
                let mut p = Predictor::new(&classifier, &compute, IntensityWindow::default()).unwrap();
                if with_helper {
                    // Many small tiles: many seams.
                    p.set_tile_limit(40);
                }
                let file = dir.path().join("labels.rvseg");
                let show = show_it.then(|| Show { labels: overlay(&g, DIMS), volume: r.volume_texture().filter(|_| from_texture) });
                let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(DIMS), file: Some(&file), show: show.as_ref(), focus: None };
                let inside = mask.map(|mask| Inside { mask, skipped: None });
                let run = classify_scan_inside(&p, request, LabelReduction::new(1), inside, &cancel, None).unwrap();
                let what = format!("{name}, helper {with_helper}, picture {show_it}: {run:?}");
                assert!(run.complete && run.used_gpu && run.cards >= 1, "{what}");
                assert_same(&read(&file, DIMS), &want, &what);
                if let Some(show) = &show {
                    g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                    assert_same(&read_texture(&g, &show.labels, DIMS), &want, &format!("{what}, picture"));
                }
                if !show_it {
                    previews(&p, &volume, &want, mask, &name);
                }
            }
        }
    }
}

/// A scan with a large part of one grey value: those tiles are filled, with the same result.
#[test]
fn even_tiles_and_a_box_are_smoothed_right() {
    let Some(g) = gpu() else { return };
    let dir = tempfile::tempdir().unwrap();
    let dims = Dims::new(400, 80, 70);
    let noisy = synthetic::scan(dims, 30, false);
    let mut data = noisy.as_u8().unwrap().to_vec();
    for row in data.as_chunks_mut::<400>().0 {
        row[121..].fill(0);
    }
    let volume = Volume::from_u8(dims, [1.0; 3], data).unwrap();
    let mut classifier = synthetic::classifier(&synthetic::features(false, 1), 30, 2000, 5);
    classifier.neighbours = Neighbours { mode: NeighbourUse::Smooth, radius: 1 };
    let p = Predictor::new(&classifier, &Compute::gpu(&g.device, &g.queue), IntensityWindow::default()).unwrap();
    let probs = probabilities(&g, &classifier, &volume);
    let want = reference(&probs, dims, [1; 3], None);
    let file = dir.path().join("labels.rvseg");
    let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(dims), file: Some(&file), show: None, focus: None };
    let run = classify_scan_inside(&p, request, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
    assert!(run.even_tiles > 0, "{run:?}");
    assert_same(&read(&file, dims), &want, "even tiles");
    // Only a box of the scan: its voxels near its faces still see their neighbours outside it.
    let region = VoxelBox::new([33, 11, 7], [70, 50, 40]);
    classify_scan_inside(&p, ScanRequest { region, ..request }, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
    let got = DenseReader::<u8>::open(&file).unwrap().read_box(region).unwrap().data;
    let want: Vec<u8> = (7..47).flat_map(|z| (11..61).flat_map(move |y| (33..103).map(move |x| dims.index(x, y, z)))).map(|i| want[i]).collect();
    assert_same(&got, &want, "a box");
}

/// Without a card the processor does the run; it smooths too.
#[test]
fn without_a_card_the_processor_smooths() {
    let dir = tempfile::tempdir().unwrap();
    let dims = Dims::new(101, 40, 33);
    let volume = synthetic::scan(dims, 30, false);
    let set = synthetic::features(false, FEATURE_VERSION);
    let mut classifier = synthetic::classifier(&set, 30, 1000, 20);
    classifier.neighbours = Neighbours { mode: NeighbourUse::Smooth, radius: 1 };
    let features = rvox_features::compute_region(&volume, VoxelBox::of_dims(dims), &set, IntensityWindow::default(), &CancelToken::new()).unwrap();
    let blocks = rvox_forest::predict_blocks(&classifier.forest, &features, &CancelToken::new()).unwrap();
    let probs: Vec<Vec<f32>> = blocks.into_iter().map(|b| b.data).collect();
    let want = reference(&probs, dims, [1; 3], None);
    let mut p = Predictor::new(&classifier, &Compute::cpu(), IntensityWindow::default()).unwrap();
    p.set_tile_limit(32);
    let file = dir.path().join("labels.rvseg");
    let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(dims), file: Some(&file), show: None, focus: None };
    let run = classify_scan_inside(&p, request, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
    assert!(run.complete && !run.used_gpu);
    assert_same(&read(&file, dims), &want, "processor");
}
