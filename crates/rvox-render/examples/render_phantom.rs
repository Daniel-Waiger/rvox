//! Renders a 256^3 phantom in every mode to PNG files and prints frame times.
//! Usage: `cargo run --release -p rvox-render --example render_phantom -- <out_dir>`

use rvox_core::glam::{Quat, Vec3};
use rvox_core::{Background, ClipBox, ClipPlane, Lighting, Projection, RenderMode, RenderSettings, TfLut, phantom, CameraState};
use rvox_render::{BackendPref, GpuContext, VolumeRenderer};
use std::time::Instant;

/// Colourful demo transfer function on the phantom's intensities (linear RGBA).
fn demo_lut() -> TfLut {
    let n = 256;
    let rgba = (0..n)
        .map(|i| {
            let t = i as f32 / (n - 1) as f32;
            let v = t * 255.0;
            if v < 20.0 {
                [0.0, 0.0, 0.0, 0.0]
            } else if v < 100.0 {
                [0.15, 0.35, 0.9, 0.05] // sphere: faint blue haze
            } else if v < 160.0 {
                [0.9, 0.5, 0.2, 0.35] // outer shell: orange
            } else if v < 225.0 {
                [0.3, 0.9, 0.35, 0.8] // rod / cube: green
            } else {
                [1.0, 0.95, 0.85, 1.0] // dense ball: ivory
            }
        })
        .collect();
    TfLut { rgba }
}

fn main() -> rvox_core::Result<()> {
    let out_dir = std::env::args().nth(1).unwrap_or_else(|| "render_out".into());
    std::fs::create_dir_all(&out_dir).map_err(|e| rvox_core::Error::io(&out_dir, e))?;
    let gpu = GpuContext::new_headless(BackendPref::Auto)?;
    println!("adapter: {} ({:?})", gpu.adapter_info.name, gpu.adapter_info.backend);
    let t = Instant::now();
    let vol = phantom::cube(256);
    println!("phantom generated in {:.2}s", t.elapsed().as_secs_f32());
    let mut r = VolumeRenderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8UnormSrgb)?;
    let t = Instant::now();
    r.set_volume(&gpu.device, &gpu.queue, &vol)?;
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).ok();
    println!("uploaded {} MB in {:.1} ms", vol.byte_len() >> 20, t.elapsed().as_secs_f32() * 1e3);
    r.set_lut(&gpu.device, &gpu.queue, &demo_lut());

    let base = RenderSettings {
        background: Background { top: [0.22, 0.25, 0.32], bottom: [0.04, 0.04, 0.06] },
        ..Default::default()
    };
    let cam = CameraState::default();
    let mut cases: Vec<(&str, CameraState, RenderSettings)> = vec![];
    for (name, mode) in [
        ("composite", RenderMode::Composite),
        ("mip", RenderMode::Mip),
        ("minip", RenderMode::MinIp),
        ("average", RenderMode::Average),
        ("isosurface", RenderMode::Isosurface),
    ] {
        let mut s = base;
        s.mode = mode;
        if mode == RenderMode::Isosurface {
            s.iso_level = 0.2;
        }
        cases.push((name, cam, s));
    }
    cases.push(("composite_nolight", cam, RenderSettings { lighting: Lighting { enabled: false, ..Default::default() }, ..base }));
    cases.push(("composite_ortho", CameraState { projection: Projection::Orthographic, ..cam }, base));
    cases.push((
        "composite_clipped",
        cam,
        RenderSettings {
            clip_box: ClipBox { min: Vec3::new(0.0, 0.0, 0.0), max: Vec3::new(1.0, 0.6, 1.0) },
            clip_plane: ClipPlane { enabled: true, normal: Vec3::X, offset: 0.1 },
            ..base
        },
    ));
    cases.push(("front_view_mip", CameraState { rotation: Quat::IDENTITY, ..cam }, RenderSettings { mode: RenderMode::Mip, ..base }));
    cases.push(("composite_nearest", cam, RenderSettings { sampling: rvox_core::Sampling::Nearest, ..base }));

    for (name, c, s) in cases {
        r.render_to_frame(&gpu.device, &gpu.queue, (1024, 768), &c, &s)?; // warm up
        let t = Instant::now();
        let f = r.render_to_frame(&gpu.device, &gpu.queue, (1024, 768), &c, &s)?;
        let ms = t.elapsed().as_secs_f32() * 1e3;
        let path = std::path::Path::new(&out_dir).join(format!("{name}.png"));
        image::save_buffer(&path, &f.rgba, f.width, f.height, image::ColorType::Rgba8)
            .map_err(|e| rvox_core::Error::other(format!("{}: {e}", path.display())))?;
        println!("{name:20} {ms:7.2} ms  -> {}", path.display());
    }
    Ok(())
}
