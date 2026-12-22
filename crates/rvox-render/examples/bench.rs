//! Frame-time benchmark: 512^3 volume, composite mode.
//! Usage: `cargo run --release -p rvox-render --example bench`

use rvox_core::{CameraState, Dims, RenderSettings, Volume, phantom};
use rvox_render::{BackendPref, GpuContext, VolumeRenderer};
use std::time::Instant;

fn main() -> rvox_core::Result<()> {
    let pref = match std::env::args().nth(1).as_deref() {
        Some("dx12") => BackendPref::Dx12,
        Some("vulkan") => BackendPref::Vulkan,
        _ => BackendPref::Auto,
    };
    let gpu = GpuContext::new_headless(pref)?;
    println!("adapter: {} ({:?})", gpu.adapter_info.name, gpu.adapter_info.backend);
    let n = 512u32;
    let small = phantom::cube(128);
    // Tile the small phantom into a 512^3 volume (fast to build).
    let mut data = vec![0u8; (n as usize).pow(3)];
    let s = small.as_u8().unwrap();
    for z in 0..n as usize {
        for y in 0..n as usize {
            let row = &mut data[(z * n as usize + y) * n as usize..][..n as usize];
            let src = &s[((z / 4) * 128 + y / 4) * 128..][..128];
            for (x, o) in row.iter_mut().enumerate() {
                *o = src[x / 4];
            }
        }
    }
    let vol = Volume::from_u8(Dims::new(n, n, n), [10.0; 3], data)?;
    let mut r = VolumeRenderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8UnormSrgb)?;
    let t = Instant::now();
    r.set_volume(&gpu.device, &gpu.queue, &vol)?;
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).ok();
    println!("upload {} MB: {:.1} ms", vol.byte_len() >> 20, t.elapsed().as_secs_f32() * 1e3);
    let cam = CameraState::default();
    let s = RenderSettings::default();
    for size in [(1024u32, 768u32), (1920, 1080)] {
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        for _ in 0..3 {
            r.render(&gpu.device, &gpu.queue, &view, size, &cam, &s)?;
        }
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).ok();
        let iters = 20;
        let t = Instant::now();
        for _ in 0..iters {
            r.render(&gpu.device, &gpu.queue, &view, size, &cam, &s)?;
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).ok();
        }
        println!("{}x{} composite, 512^3: {:.2} ms/frame", size.0, size.1, t.elapsed().as_secs_f32() * 1e3 / iters as f32);
    }
    Ok(())
}
