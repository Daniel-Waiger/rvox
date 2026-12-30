//! How much memory of the card a volume really takes, against the numbers of
//! `rvox_system::limits`. Makes the same texture as the renderer, writes its first, middle and
//! last slices and reads them back.
//!
//! `cargo run --release -p rvox-render --example card_memory -- [vulkan|dx12] [second] <x>x<y>x<z>[x2] ...`
//! (`x2`: 16 bit, `second`: the other card of the same model). Nothing stays on the card.

use rvox_core::{Dims, VoxelType};
use rvox_render::{BackendPref, GpuContext, card_facts_of, free_memory};
use std::time::Instant;

fn main() {
    let mut pref = BackendPref::Auto;
    let mut sizes = Vec::new();
    let mut second = false;
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "vulkan" => pref = BackendPref::Vulkan,
            "dx12" => pref = BackendPref::Dx12,
            "second" => second = true,
            _ => sizes.push(a.split('x').map(|n| n.parse::<u32>().expect("a size like 512x512x512")).collect::<Vec<_>>()),
        }
    }
    let mut g = GpuContext::new_headless(pref).expect("a graphics card");
    if second {
        let other = rvox_render::enumerate(pref).into_iter().find(|a| {
            let i = a.get_info();
            i.name == g.adapter_info.name && i.backend == g.adapter_info.backend && i.device_pci_bus_id != g.adapter_info.device_pci_bus_id
        });
        g.adapter = other.expect("a second card");
        (g.device, g.queue) = pollster::block_on(g.adapter.request_device(&rvox_render::device_descriptor(&g.adapter))).expect("a device");
    }
    println!("{:#?}", card_facts_of(&g.adapter));
    let t = Instant::now();
    let _ = free_memory(&g.adapter);
    println!("asking for the free memory: {:.3} ms", t.elapsed().as_secs_f64() * 1e3);
    for s in sizes {
        let (dims, voxel) = (Dims::new(s[0], s[1], s[2]), if s.len() > 3 { VoxelType::U16 } else { VoxelType::U8 });
        let bytes = dims.voxels() as u64 * voxel.bytes() as u64;
        match one(&g, dims, voxel) {
            Ok((made, filled)) => {
                let need = rvox_system::limits::card_bytes(dims, voxel, true);
                println!(
                    "{s:?}: volume {:.3} GB; free memory fell by {:.3} GB when made, {:.3} GB when written ({:+.2} %); our number {:.3} GB",
                    g_b(bytes),
                    g_b(made),
                    g_b(filled),
                    (filled as f64 / bytes as f64 - 1.0) * 100.0,
                    g_b(need)
                );
                if filled > need {
                    println!("   MORE THAN OUR NUMBER");
                }
            }
            Err(e) => println!("{s:?}: volume {:.3} GB, refused: {e}", g_b(bytes)),
        }
    }
}

fn g_b(b: u64) -> f64 {
    b as f64 / (1u64 << 30) as f64
}

/// How much less memory is free after the texture was made, and after it was written.
fn one(g: &GpuContext, d: Dims, voxel: VoxelType) -> Result<(u64, u64), String> {
    let (device, queue) = (&g.device, &g.queue);
    let free = || free_memory(&g.adapter).unwrap_or(0);
    let before = free();
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let val = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let t = Instant::now();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: d.x, height: d.y, depth_or_array_layers: d.z },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: if voxel == VoxelType::U16 { wgpu::TextureFormat::R16Unorm } else { wgpu::TextureFormat::R8Unorm },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    if let Some(e) = pollster::block_on(val.pop()).or(pollster::block_on(oom.pop())) {
        return Err(e.to_string());
    }
    let made = before.saturating_sub(free());
    println!("  made in {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let val = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let row = d.x as usize * voxel.bytes();
    let padded = row.div_ceil(256) * 256;
    let slices = [0, d.z / 2, d.z - 1];
    let size = wgpu::Extent3d { width: d.x, height: d.y, depth_or_array_layers: 1 };
    let at = |z| wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d { x: 0, y: 0, z }, aspect: wgpu::TextureAspect::All };
    let layout = |bytes: usize| wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes as u32), rows_per_image: Some(d.y) };
    for (i, &z) in slices.iter().enumerate() {
        let data: Vec<u8> = (0..row * d.y as usize).map(|n| ((n / 7 + i * 31) % 251) as u8).collect();
        queue.write_texture(at(z), &data, layout(row), size);
    }
    let mut good = true;
    let mut filled = 0;
    for (i, &z) in slices.iter().enumerate() {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (padded * d.y as usize) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut e = device.create_command_encoder(&Default::default());
        e.copy_texture_to_buffer(at(z), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: layout(padded) }, size);
        queue.submit([e.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        filled = filled.max(before.saturating_sub(free()));
        let data = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        for y in 0..d.y as usize {
            good &= data[y * padded..y * padded + row].iter().enumerate().all(|(x, &v)| v == (((y * row + x) / 7 + i * 31) % 251) as u8);
        }
    }
    if let Some(e) = pollster::block_on(val.pop()).or(pollster::block_on(oom.pop())) {
        return Err(e.to_string());
    }
    if !good {
        return Err("the slices came back changed".into());
    }
    texture.destroy();
    drop(texture);
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    Ok((made, filled))
}
