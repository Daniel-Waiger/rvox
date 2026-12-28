//! A run into a reduced overlay: the picture holds the reduced labels of the whole run, and the
//! label file stays at full resolution. Skips without a graphics card.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{CancelToken, Dims, FEATURE_VERSION, IntensityWindow, LabelReduction, VoxelBox};
use rvox_labels::DenseReader;
use rvox_render::{BackendPref, GpuContext, VolumeRenderer};
use rvox_train::{Compute, Predictor, ScanRequest, Show, classify_scan_reduced};

/// Sides that the factors do not divide.
const DIMS: Dims = Dims { x: 203, y: 150, z: 131 };

/// The bytes of an `R8Uint` texture.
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

#[test]
fn a_reduced_picture_holds_the_reduced_labels() {
    let Ok(g) = GpuContext::new_headless(BackendPref::Auto) else {
        eprintln!("NOTE: no graphics card, skipping");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("labels.rvseg");
    let classifier = synthetic::classifier(&synthetic::features(false, FEATURE_VERSION), 20, 2000, 10);
    let volume = synthetic::scan(DIMS, 50, false);
    let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
    r.set_volume(&g.device, &g.queue, &volume).unwrap();
    let p = Predictor::new(&classifier, &Compute::gpu(&g.device, &g.queue), IntensityWindow::default()).unwrap();
    // The whole scan, and a box that starts inside blocks, as "only inside the clip box" does.
    for region in [VoxelBox::of_dims(DIMS), VoxelBox::new([5, 7, 1], [150, 101, 97])] {
        for (factor, from_texture) in [(3, true), (4, false)] {
            let reduce = LabelReduction::new(factor);
            let small = DIMS.decimated(factor);
            let show = Show { labels: overlay(&g, small), volume: r.volume_texture().filter(|_| from_texture) };
            let request = ScanRequest { volume: &volume, region, file: Some(&file), show: Some(&show), focus: None };
            let run = classify_scan_reduced(&p, request, reduce, &CancelToken::new(), None).unwrap();
            assert!(run.complete && run.used_gpu, "{run:?}");
            let full = DenseReader::<u8>::open(&file).unwrap().read_box(VoxelBox::of_dims(DIMS)).unwrap().data;
            let want = reduce.apply(VoxelBox::of_dims(DIMS), &full).1;
            g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let got = read_texture(&g, &show.labels, small);
            let differ = got.iter().zip(&want).filter(|(a, b)| a != b).count();
            assert_eq!((got.len(), differ), (want.len(), 0), "factor {factor}, region {region:?}");
        }
    }
}
