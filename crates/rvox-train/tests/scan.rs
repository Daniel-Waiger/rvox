//! The run over a whole scan: every way gives the classes of the old way (tile by tile with the
//! reference shader), voxel for voxel. Skips the parts that need a graphics card without one.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{CancelToken, Dims, FEATURE_VERSION, IntensityWindow, PixelClassifier, Progress, Volume, VoxelBox};
use rvox_labels::DenseReader;
use rvox_render::{BackendPref, GpuContext, VolumeRenderer};
use rvox_train::{Compute, Focus, Predictor, ScanRequest, Show, classify_scan, classify_volume};
use std::path::Path;

fn gpu() -> Option<GpuContext> {
    GpuContext::new_headless(BackendPref::Auto).map_err(|e| eprintln!("NOTE: no graphics card, skipping: {e}")).ok()
}

fn read(path: &Path, dims: Dims) -> Vec<u8> {
    DenseReader::<u8>::open(path).unwrap().read_box(VoxelBox::of_dims(dims)).unwrap().data
}

/// The bytes of an `R8Uint` texture.
fn read_texture(g: &GpuContext, t: &wgpu::Texture, dims: Dims) -> Vec<u8> {
    let pitch = dims.x.next_multiple_of(256);
    let bytes = u64::from(pitch) * u64::from(dims.y) * u64::from(dims.z);
    let buffer = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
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

/// An empty overlay like the one of the renderer, that a test can read back.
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

/// Sides that are not multiples of the tile (128) or of 4 or 256.
const DIMS: Dims = Dims { x: 203, y: 150, z: 131 };

struct Case {
    name: String,
    volume: Volume,
    classifier: PixelClassifier,
}

fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    for sixteen in [false, true] {
        for (heavy, version) in [(false, FEATURE_VERSION), (true, 0), (true, FEATURE_VERSION)] {
            // Many wrong labels: deep trees and close decisions.
            let classifier = synthetic::classifier(&synthetic::features(heavy, version), 50, 5000, 20);
            let name = format!("{} bit, heavy {heavy}, version {version}", if sixteen { 16 } else { 8 });
            out.push(Case { name, volume: synthetic::scan(DIMS, 50, sixteen), classifier });
        }
    }
    out
}

/// The old way: the reference shader, tile by tile.
fn reference(p: &Predictor, v: &Volume) -> Vec<u8> {
    let done = p.classify(v, VoxelBox::of_dims(v.dims()), &CancelToken::new()).unwrap();
    assert!(done.used_gpu);
    done.labels.data
}

fn assert_same(got: &[u8], want: &[u8], what: &str) {
    assert_eq!(got.len(), want.len());
    let differ = got.iter().zip(want).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{what}: {differ} of {} voxels have another class", want.len());
}

#[test]
fn every_way_gives_the_classes_of_the_old_way() {
    let Some(g) = gpu() else { return };
    // A second device on the same card stands for a second card.
    let helper = gpu().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cancel = CancelToken::new();
    for Case { name, volume, classifier } in cases() {
        let one = Compute::gpu(&g.device, &g.queue);
        let p = Predictor::new(&classifier, &one, IntensityWindow::default()).unwrap();
        let want = reference(&p, &volume);
        let mut seen = [0usize; 4];
        want.iter().for_each(|&l| seen[l as usize] += 1);
        assert!(seen[0] == 0 && seen[1..].iter().all(|&n| n > 1000), "{name}: {seen:?}");

        // To a file, as the count does it.
        let file = dir.path().join("labels.rvseg");
        let run = classify_volume(&p, &volume, &file, &cancel, None).unwrap();
        assert!(run.used_gpu && run.complete && run.cards == 1 && run.from_texture == 0, "{run:?}");
        assert_same(&read(&file, DIMS), &want, &format!("{name}, file"));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "no unfinished file is left");

        // Into the picture, from the texture of the renderer.
        let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
        r.set_volume(&g.device, &g.queue, &volume).unwrap();
        for (with_helper, from_texture) in [(false, true), (false, false), (true, true)] {
            let show = Show { labels: overlay(&g, DIMS), volume: r.volume_texture().filter(|_| from_texture) };
            let compute = if with_helper { one.clone().with_helpers(vec![(helper.device.clone(), helper.queue.clone())]) } else { one.clone() };
            let mut p = Predictor::new(&classifier, &compute, IntensityWindow::default()).unwrap();
            if with_helper {
                // Many small tiles, so that both cards get some.
                p.set_tile_limit(40);
            }
            let focus = Focus::new(VoxelBox::new([100, 0, 0], [20, 20, 20]), [100.0, 0.0, 0.0]);
            let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(DIMS), file: Some(&file), show: Some(&show), focus: Some(&focus) };
            let run = classify_scan(&p, request, &cancel, None).unwrap();
            let what = format!("{name}, helper {with_helper}, from texture {from_texture}: {run:?}");
            assert!(run.complete && run.used_gpu && run.even_tiles == 0, "{what}");
            assert_eq!(run.cards, 1 + u32::from(with_helper), "{what}");
            // An 8-bit texture of a 16-bit scan cannot be used (no 16-bit textures here).
            let expect = from_texture && show.volume.is_some();
            assert_eq!(run.from_texture > 0, expect, "{what}");
            g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            assert_same(&read_texture(&g, &show.labels, DIMS), &want, &format!("{what}, picture"));
            assert_same(&read(&file, DIMS), &want, &format!("{what}, file"));
        }
    }
}

#[test]
fn a_box_and_a_cancel_leave_zeros() {
    let dir = tempfile::tempdir().unwrap();
    let volume = synthetic::scan(DIMS, 30, false);
    let classifier = synthetic::classifier(&synthetic::features(false, 1), 30, 2000, 5);
    let compute = gpu().map_or_else(Compute::cpu, |g| Compute::gpu(&g.device, &g.queue));
    let p = Predictor::new(&classifier, &compute, IntensityWindow::default()).unwrap();
    let file = dir.path().join("labels.rvseg");
    let region = VoxelBox::new([70, 33, 21], [77, 101, 40]);
    let request = ScanRequest { volume: &volume, region, file: Some(&file), show: None, focus: None };
    let progress = Progress::default();
    let run = classify_scan(&p, request, &CancelToken::new(), Some(&progress)).unwrap();
    assert!(run.complete && run.voxels == region.voxels() as u64);
    assert_eq!((progress.done(), progress.total()), (u64::from(run.tiles), u64::from(run.tiles)));
    let want = p.classify(&volume, region, &CancelToken::new()).unwrap().labels.data;
    let mut reader = DenseReader::<u8>::open(&file).unwrap();
    assert_same(&reader.read_box(region).unwrap().data, &want, "the box");
    let all = read(&file, DIMS);
    assert_eq!(all.iter().filter(|&&l| l != 0).count(), region.voxels(), "nothing outside the box");

    // Cancelled before the start: a file of zeros, and the result says so.
    let cancel = CancelToken::new();
    cancel.cancel();
    let run = classify_scan(&p, request, &cancel, None).unwrap();
    assert!(!run.complete && run.voxels == 0);
    assert!(read(&file, DIMS).iter().all(|&l| l == 0));
    // The strict run gives an error, and the file before it stays.
    assert!(classify_volume(&p, &volume, &file, &cancel, None).is_err());
    assert!(file.is_file());
    // A box outside the scan.
    let bad = ScanRequest { region: VoxelBox::new([200, 0, 0], [10, 1, 1]), ..request };
    assert!(classify_scan(&p, bad, &CancelToken::new(), None).is_err());
}

#[test]
fn without_a_card_the_processor_gives_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let dims = Dims::new(101, 40, 33);
    let volume = synthetic::scan(dims, 30, false);
    for version in [0, FEATURE_VERSION] {
        let classifier = synthetic::classifier(&synthetic::features(true, version), 30, 1000, 5);
        let p = Predictor::new(&classifier, &Compute::cpu(), IntensityWindow::default()).unwrap();
        let file = dir.path().join("labels.rvseg");
        let run = classify_volume(&p, &volume, &file, &CancelToken::new(), None).unwrap();
        assert!(run.complete && !run.used_gpu && run.cards == 0);
        let want = p.classify(&volume, VoxelBox::of_dims(dims), &CancelToken::new()).unwrap().labels.data;
        assert_same(&read(&file, dims), &want, "processor");
    }
}

/// A scan with a large part of one grey value: those tiles are filled, with the same result.
#[test]
fn even_tiles_are_filled_with_the_right_class() {
    let Some(g) = gpu() else { return };
    let dir = tempfile::tempdir().unwrap();
    let dims = Dims::new(400, 150, 140);
    let noisy = synthetic::scan(dims, 30, false);
    let mut data = noisy.as_u8().unwrap().to_vec();
    // Everything from x = 120 on is 0: the tiles from x = 128 on see one value only when the
    // halo of 7 does not reach the data.
    for row in data.as_chunks_mut::<400>().0 {
        row[120..].fill(0);
    }
    let volume = Volume::from_u8(dims, [1.0; 3], data).unwrap();
    let classifier = synthetic::classifier(&synthetic::features(false, 1), 30, 2000, 5);
    let p = Predictor::new(&classifier, &Compute::gpu(&g.device, &g.queue), IntensityWindow::default()).unwrap();
    let file = dir.path().join("labels.rvseg");
    let run = classify_volume(&p, &volume, &file, &CancelToken::new(), None).unwrap();
    assert_eq!((run.tiles, run.even_tiles), (4 * 2 * 2, 3 * 2 * 2));
    assert_same(&read(&file, dims), &reference(&p, &volume), "even tiles");
}
