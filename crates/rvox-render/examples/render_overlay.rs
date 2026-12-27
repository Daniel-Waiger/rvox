//! Renders the phantom with a label overlay in every mode to PNG files, without a window.
//! Usage: `cargo run -p rvox-render --example render_overlay -- <out_dir>`
//!
//! Labels: 1 (red) the dense ball on +X, 2 (green) the rod along Y, 3 (blue) the cube on +Z.
//! `sheet.png` has one row per mode (composite, isosurface, MIP, minimum, average) and the
//! columns: without overlay, with overlay, with overlay and the volume clipped. The other
//! pictures: `front.png` (axis check) and `lit_*.png` (lighting on, one larger view per mode).

use rvox_core::glam::{Quat, Vec3};
use rvox_core::{Background, CameraState, ClipBox, ClipPlane, Frame, RenderMode, RenderSettings, TfLut, phantom};
use rvox_render::{BackendPref, GpuContext, OverlayStyle, VolumeRenderer};

const SIDE: u32 = 96;
const TILE: u32 = 320;

/// Air is clear, the sphere and its shell are a faint haze, the three marks are solid grey.
fn lut() -> TfLut {
    let rgba = (0..256)
        .map(|v| {
            let g = v as f32 / 255.0;
            let alpha = match v {
                0..20 => 0.0,
                20..100 => 0.004,
                100..160 => 0.03,
                _ => 0.6,
            };
            [g, g, g, alpha]
        })
        .collect();
    TfLut { rgba }
}

fn main() -> rvox_core::Result<()> {
    let out_dir = std::env::args().nth(1).unwrap_or_else(|| "render_out".into());
    std::fs::create_dir_all(&out_dir).map_err(|e| rvox_core::Error::io(&out_dir, e))?;
    let gpu = GpuContext::new_headless(BackendPref::Auto)?;
    println!("adapter: {} ({:?})", gpu.adapter_info.name, gpu.adapter_info.backend);
    let vol = phantom::cube(SIDE);
    let labels: Vec<u8> = vol
        .as_bytes()
        .iter()
        .map(|&v| match v {
            250 => 1,
            200 => 2,
            180 => 3,
            _ => 0,
        })
        .collect();
    let mut r = VolumeRenderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8UnormSrgb)?;
    r.set_volume(&gpu.device, &gpu.queue, &vol)?;
    r.set_lut(&gpu.device, &gpu.queue, &lut());
    r.set_overlay(&gpu.device, &gpu.queue, vol.dims(), &labels)?;
    let mut style =
        OverlayStyle { colors: vec![[255, 40, 40, 255], [40, 220, 60, 255], [60, 120, 255, 255]], opacity: 0.8, enabled: true, labelled_only: false };

    let base = RenderSettings {
        background: Background { top: [0.22, 0.25, 0.32], bottom: [0.04, 0.04, 0.06] },
        iso_level: 0.6,
        jitter: false,
        ..Default::default()
    };
    // Cut at y = 0.5 (the upper half goes away) and cut x > 0.75 (world 0.25) with the plane,
    // which goes through the middle of the dense ball.
    let clipped = RenderSettings {
        clip_box: ClipBox { min: Vec3::ZERO, max: Vec3::new(1.0, 0.5, 1.0) },
        clip_plane: ClipPlane { enabled: true, normal: Vec3::X, offset: 0.24 },
        ..base
    };
    let modes = [
        ("composite", RenderMode::Composite),
        ("isosurface", RenderMode::Isosurface),
        ("mip", RenderMode::Mip),
        ("minip", RenderMode::MinIp),
        ("average", RenderMode::Average),
    ];
    let cam = CameraState::default();
    let mut sheet = vec![0u8; (3 * TILE * modes.len() as u32 * TILE * 4) as usize];
    for (row, (_, mode)) in modes.iter().enumerate() {
        for (col, (on, s)) in [(false, base), (true, base), (true, clipped)].into_iter().enumerate() {
            style.enabled = on;
            r.set_overlay_style(&gpu.queue, &style);
            let f = r.render_to_frame(&gpu.device, &gpu.queue, (TILE, TILE), &cam, &RenderSettings { mode: *mode, ..s })?;
            let width = 3 * TILE as usize * 4;
            for (y, line) in f.rgba.as_chunks::<{ TILE as usize * 4 }>().0.iter().enumerate() {
                let at = (row * TILE as usize + y) * width + col * TILE as usize * 4;
                sheet[at..at + line.len()].copy_from_slice(line);
            }
        }
    }
    let size = (3 * TILE, modes.len() as u32 * TILE);
    save(&out_dir, "sheet", &Frame::new(size.0, size.1, sheet)?)?;

    // Front view (x to the right, y up): the red ball must be on the right, the green rod on the
    // left and vertical, the blue cube in the middle.
    style.enabled = true;
    r.set_overlay_style(&gpu.queue, &style);
    let front = CameraState { rotation: Quat::IDENTITY, ..cam };
    let f = r.render_to_frame(&gpu.device, &gpu.queue, (640, 640), &front, &RenderSettings { mode: RenderMode::Mip, ..base })?;
    save(&out_dir, "front", &f)?;
    for (name, mode) in &modes[..3] {
        let f = r.render_to_frame(&gpu.device, &gpu.queue, (640, 640), &cam, &RenderSettings { mode: *mode, ..base })?;
        save(&out_dir, &format!("lit_{name}"), &f)?;
    }
    Ok(())
}

fn save(out_dir: &str, name: &str, f: &Frame) -> rvox_core::Result<()> {
    let path = std::path::Path::new(out_dir).join(format!("{name}.png"));
    image::save_buffer(&path, &f.rgba, f.width, f.height, image::ColorType::Rgba8)
        .map_err(|e| rvox_core::Error::other(format!("{}: {e}", path.display())))?;
    println!("{}", path.display());
    Ok(())
}
