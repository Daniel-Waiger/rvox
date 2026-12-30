//! The run over a whole scan with a mask: every voxel inside gets the class of the run without a
//! mask, every voxel outside gets none, on every way to the file and to the picture.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{BitMask, CancelToken, Dims, IntensityWindow, LabelReduction, Progress, Volume, VoxelBox};
use rvox_labels::DenseReader;
use rvox_render::{BackendPref, GpuContext, VolumeRenderer};
use rvox_train::{Compute, Inside, Predictor, ScanRequest, Show, classify_scan, classify_scan_inside, classify_volume, classify_volume_inside};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

const DIMS: Dims = Dims { x: 203, y: 150, z: 131 };

fn gpu() -> Option<GpuContext> {
    GpuContext::new_headless(BackendPref::Auto).map_err(|e| eprintln!("NOTE: no graphics card, skipping: {e}")).ok()
}

fn read(path: &Path, dims: Dims) -> Vec<u8> {
    DenseReader::<u8>::open(path).unwrap().read_box(VoxelBox::of_dims(dims)).unwrap().data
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

/// A tilted slab and single voxels, all in x < 120: the tiles from x = 128 on hold none of them.
fn mask() -> BitMask {
    let mut m = BitMask::new(DIMS);
    for z in 0..DIMS.z {
        for y in 0..DIMS.y {
            for x in 0..120 {
                m.set(x, y, z, (20..50).contains(&((x + y / 2 + z / 3) % 100)) || (x * 7 + y * 13 + z * 31) % 97 == 0);
            }
        }
    }
    m
}

/// The labels of the run without a mask, with those outside the mask taken out by hand.
fn cut_by_hand(all: &[u8], m: &BitMask) -> Vec<u8> {
    let d = m.dims();
    let at = |i: usize| (i as u32 % d.x, i as u32 / d.x % d.y, i as u32 / (d.x * d.y));
    all.iter().enumerate().map(|(i, &l)| if m.get(at(i).0, at(i).1, at(i).2) { l } else { 0 }).collect()
}

fn assert_same(got: &[u8], want: &[u8], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    let differ = got.iter().zip(want).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{what}: {differ} voxels differ");
}

#[test]
fn inside_is_the_unmasked_run_and_outside_has_no_class() {
    let dir = tempfile::tempdir().unwrap();
    let (free, cut) = (dir.path().join("free.rvseg"), dir.path().join("cut.rvseg"));
    let (cancel, m) = (CancelToken::new(), mask());
    let g = gpu();
    let helper = g.as_ref().and_then(|_| gpu());
    for (heavy, sixteen) in [(false, false), (true, false), (true, true)] {
        let volume = synthetic::scan(DIMS, 50, sixteen);
        let classifier = synthetic::classifier(&synthetic::features(heavy, rvox_core::FEATURE_VERSION), 50, 3000, 10);
        let one = g.as_ref().map_or_else(Compute::cpu, |g| Compute::gpu(&g.device, &g.queue));
        let p = Predictor::new(&classifier, &one, IntensityWindow::default()).unwrap();
        classify_volume(&p, &volume, &free, &cancel, None).unwrap();
        let all = read(&free, DIMS);
        assert!(all.iter().all(|&l| l != 0));
        let want = cut_by_hand(&all, &m);
        assert_eq!(want.iter().filter(|&&l| l != 0).count() as u64, m.count());

        // To a file, as the count does it.
        let skipped = AtomicU32::new(0);
        let inside = Some(Inside { mask: &m, skipped: Some(&skipped) });
        let progress = Progress::default();
        let run = classify_volume_inside(&p, &volume, &cut, inside, &cancel, Some(&progress)).unwrap();
        let what = format!("heavy {heavy}, 16 bit {sixteen}: {run:?}");
        assert!(run.complete && run.skipped > 0 && run.tiles > 0, "{what}");
        assert_eq!(run.mask_voxels, Some(m.count()));
        assert!(run.voxels >= m.count() && run.voxels < DIMS.voxels() as u64);
        assert_eq!((skipped.load(Ordering::Relaxed), progress.total()), (run.skipped, u64::from(run.tiles)), "{what}");
        assert_same(&read(&cut, DIMS), &want, &what);

        // Into the picture, at full resolution and reduced, on one card and on two.
        let Some(g) = &g else { continue };
        let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
        r.set_volume(&g.device, &g.queue, &volume).unwrap();
        for (factor, two) in [(1, false), (3, false), (1, true)] {
            let compute = match &helper {
                Some(h) if two => one.clone().with_helpers(vec![(h.device.clone(), h.queue.clone())]),
                _ => one.clone(),
            };
            let mut p = Predictor::new(&classifier, &compute, IntensityWindow::default()).unwrap();
            if two {
                p.set_tile_limit(40);
            }
            let reduce = LabelReduction::new(factor);
            let size = DIMS.decimated(factor);
            let show = Show { labels: overlay(g, size), volume: r.volume_texture() };
            let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(DIMS), file: Some(&cut), show: Some(&show), focus: None };
            let run = classify_scan_inside(&p, request, reduce, inside, &cancel, None).unwrap();
            let what = format!("{what}, factor {factor}, two cards {two}: {run:?}");
            assert!(run.complete, "{what}");
            g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            assert_same(&read(&cut, DIMS), &want, &format!("{what}, file"));
            let picture = reduce.apply(VoxelBox::of_dims(DIMS), &want).1;
            assert_same(&read_texture(g, &show.labels, size), &picture, &format!("{what}, picture"));
        }
    }
}

#[test]
fn boxes_even_tiles_empty_masks_and_wrong_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("labels.rvseg");
    let cancel = CancelToken::new();
    let compute = gpu().map_or_else(Compute::cpu, |g| Compute::gpu(&g.device, &g.queue));
    let classifier = synthetic::classifier(&synthetic::features(false, 1), 30, 2000, 5);
    let p = Predictor::new(&classifier, &compute, IntensityWindow::default()).unwrap();
    let full = LabelReduction::new(1);

    // A box and a mask together.
    let volume = synthetic::scan(DIMS, 30, false);
    let m = mask();
    let region = VoxelBox::new([70, 33, 21], [77, 101, 40]);
    let request = ScanRequest { volume: &volume, region, file: Some(&file), show: None, focus: None };
    classify_scan(&p, request, &cancel, None).unwrap();
    let want = cut_by_hand(&read(&file, DIMS), &m);
    let run = classify_scan_inside(&p, request, full, Some(Inside { mask: &m, skipped: None }), &cancel, None).unwrap();
    assert!(run.complete);
    assert_eq!(run.mask_voxels, Some(m.count_in(region)));
    assert_same(&read(&file, DIMS), &want, "box and mask");

    // A mask without a voxel: every tile is left out, and the run is complete.
    let empty = BitMask::new(DIMS);
    let run = classify_scan_inside(&p, request, full, Some(Inside { mask: &empty, skipped: None }), &cancel, None).unwrap();
    assert!(run.complete && run.voxels == 0 && run.tiles == 0 && run.skipped > 0, "{run:?}");
    assert!(read(&file, DIMS).iter().all(|&l| l == 0));

    // Tiles of one grey value are cut too.
    let flat = Volume::from_u8(DIMS, [1.0; 3], vec![7; DIMS.voxels()]).unwrap();
    let request = ScanRequest { volume: &flat, region: VoxelBox::of_dims(DIMS), file: Some(&file), show: None, focus: None };
    classify_scan_inside(&p, request, full, Some(Inside { mask: &m, skipped: None }), &cancel, None).unwrap();
    assert_eq!(read(&file, DIMS).iter().filter(|&&l| l != 0).count() as u64, m.count());

    let small = BitMask::new(Dims::new(5, 5, 5));
    assert!(classify_scan_inside(&p, request, full, Some(Inside { mask: &small, skipped: None }), &cancel, None).is_err());
}

/// Crop the boxes without cutting off the neighbourhood of the last retained voxel.
/// The public predictor must clear holes as well as the area outside each cropped box.
#[test]
fn masked_previews_match_all_three_planes() {
    let d = Dims::new(83, 69, 45);
    let volume = synthetic::scan(d, 35, false);
    let cancel = CancelToken::new();
    let mut mask = BitMask::new(d);
    for z in 11..28 {
        for y in 22..46 {
            mask.set_run(y, z, 16, 48);
            mask.set(31, y, z, false);
            mask.set(65, y, z, true);
        }
    }
    let classifier = synthetic::classifier(&synthetic::features(false, 1), 35, 2000, 5);
    let gpu = gpu();
    let card = gpu.as_ref().map(|g| Compute::gpu(&g.device, &g.queue));
    for compute in std::iter::once(Compute::cpu()).chain(card) {
        let mut p = Predictor::new(&classifier, &compute, IntensityWindow::default()).unwrap();
        p.set_tile_limit(24);
        for region in [
            VoxelBox::new([3, 2, 16], [74, 62, 1]),
            VoxelBox::new([0, 27, 1], [82, 1, 40]),
            VoxelBox::new([65, 1, 4], [1, 60, 39]),
            VoxelBox::new([31, 1, 4], [1, 60, 39]),
        ] {
            let mut expected = p.classify(&volume, region, &cancel).unwrap();
            mask.clear_outside(region, &mut expected.labels.data).unwrap();
            let actual = p.classify_inside(&volume, region, Some(&mask), &cancel).unwrap();
            assert_eq!(actual.labels.data, expected.labels.data);
            assert_eq!(actual.used_gpu, expected.used_gpu);
        }
        let wrong = BitMask::new(Dims::new(5, 5, 5));
        assert!(p.classify_inside(&volume, VoxelBox::of_dims(d), Some(&wrong), &cancel).is_err());
    }
}

#[test]
fn masked_scan_retries_smaller_gpu_tiles_with_the_same_output() {
    let Some(g) = gpu() else { return };
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("labels.rvseg");
    let dims = Dims::new(77, 35, 33);
    let region = VoxelBox::new([7, 4, 3], [67, 28, 27]);
    let volume = synthetic::scan(dims, 50, false);
    let mut mask = BitMask::new(dims);
    for z in 1..32 {
        for y in 2..34 {
            for x in 5..76 {
                mask.set(x, y, z, (x + 2 * y + z) % 7 < 4);
            }
        }
    }
    let mut classifier = synthetic::two_passes(&synthetic::features(false, 1), 50, 2000, 15);
    classifier.neighbours = rvox_core::Neighbours { mode: rvox_core::NeighbourUse::Both, radius: 2 };
    let mut p = Predictor::new(&classifier, &Compute::gpu(&g.device, &g.queue), IntensityWindow::default()).unwrap();
    p.set_tile_limit(48);
    let mut renderer = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
    renderer.set_volume(&g.device, &g.queue, &volume).unwrap();
    let cancel = CancelToken::new();
    let inside = Some(Inside { mask: &mask, skipped: None });

    for factor in [1, 3] {
        let reduction = LabelReduction::new(factor);
        let size = dims.decimated(factor);
        let reference = Show { labels: overlay(&g, size), volume: renderer.volume_texture() };
        let request = ScanRequest { volume: &volume, region, file: Some(&file), show: Some(&reference), focus: None };
        p.fail_above(usize::MAX);
        let whole = classify_scan_inside(&p, request, reduction, inside, &cancel, None).unwrap();
        assert!(whole.complete && whole.used_gpu && whole.from_texture == whole.tiles, "{whole:?}");
        let want = read(&file, dims);
        assert_eq!(whole.changes.as_ref().unwrap().voxels(), mask.count_in(region));

        // Both grid cores exceed the simulated capacity, even before the smoothing halo.
        let split = Show { labels: overlay(&g, size), volume: renderer.volume_texture() };
        let progress = Progress::default();
        let request = ScanRequest { show: Some(&split), ..request };
        p.fail_above(16_000);
        let run = classify_scan_inside(&p, request, reduction, inside, &cancel, Some(&progress)).unwrap();
        assert!(run.complete && run.used_gpu && run.from_texture == run.tiles, "{run:?}");
        assert_eq!((run.tiles, run.voxels), (whole.tiles, whole.voxels));
        assert_eq!(progress.total(), u64::from(whole.tiles));
        assert_eq!(run.changes, whole.changes);
        assert_same(&read(&file, dims), &want, "retried label file");
        assert_same(
            &read_texture(&g, &split.labels, size),
            &read_texture(&g, &reference.labels, size),
            "retried overlay",
        );
    }
}
