//! Headless GPU tests. Every test skips (prints a note) when no GPU exists.

use rvox_core::glam::{Quat, Vec3};
use rvox_core::{
    Background, CameraState, ClipBox, ClipPlane, Dims, Frame, LightSpace, Lighting, Projection, RenderMode, RenderSettings,
    Sampling, TfLut, Volume, phantom,
};
use rvox_render::{BackendPref, GpuContext, VolumeRenderer, device_descriptor, list_adapters};
use std::sync::OnceLock;

fn gpu() -> Option<&'static GpuContext> {
    static CTX: OnceLock<Option<GpuContext>> = OnceLock::new();
    CTX.get_or_init(|| match GpuContext::new_headless(BackendPref::Auto) {
        Ok(c) => {
            eprintln!("rvox-render tests on: {} ({:?}, {:?})", c.adapter_info.name, c.adapter_info.backend, c.adapter_info.device_type);
            Some(c)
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

const BG_TOP: [f32; 3] = [0.2, 0.1, 0.4];
const BG: [u8; 4] = [51, 26, 102, 255];

fn settings(mode: RenderMode) -> RenderSettings {
    RenderSettings {
        mode,
        jitter: false,
        background: Background { top: BG_TOP, bottom: BG_TOP },
        lighting: rvox_core::Lighting { enabled: false, ..Default::default() },
        ..Default::default()
    }
}

fn cam() -> CameraState {
    CameraState { rotation: Quat::IDENTITY, ..Default::default() }
}

fn renderer(g: &GpuContext, v: &Volume) -> VolumeRenderer {
    let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).expect("renderer");
    r.set_volume(&g.device, &g.queue, v).expect("upload");
    r
}

fn render(g: &GpuContext, r: &mut VolumeRenderer, size: (u32, u32), c: &CameraState, s: &RenderSettings) -> Frame {
    r.render_to_frame(&g.device, &g.queue, size, c, s).expect("render")
}

fn is_bg(p: [u8; 4]) -> bool {
    (0..3).all(|i| (p[i] as i32 - BG[i] as i32).abs() <= 2)
}

fn lum(p: [u8; 4]) -> f32 {
    (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0
}

/// Bounding box (x0, y0, x1, y1) and count of non-background pixels.
fn bbox(f: &Frame) -> (u32, u32, u32, u32, usize) {
    let (mut x0, mut y0, mut x1, mut y1, mut n) = (u32::MAX, u32::MAX, 0, 0, 0);
    for y in 0..f.height {
        for x in 0..f.width {
            if !is_bg(f.pixel(x, y)) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
                n += 1;
            }
        }
    }
    (x0, y0, x1, y1, n)
}

fn count_non_bg(f: &Frame, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) -> usize {
    let mut n = 0;
    for y in ys {
        for x in xs.clone() {
            if !is_bg(f.pixel(x, y)) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn adapters_listed_and_nvidia_preferred() {
    let list = list_adapters(BackendPref::Auto);
    for i in &list {
        eprintln!("adapter: {} {:?} {:?} vendor {:#x}", i.name, i.backend, i.device_type, i.vendor);
    }
    let g = need_gpu!();
    assert!(list.iter().any(|i| i.name == g.adapter_info.name));
    let best = list.first().unwrap();
    assert_eq!(best.name, g.adapter_info.name);
}

#[test]
fn no_volume_renders_background() {
    let g = need_gpu!();
    let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
    assert!(!r.has_volume());
    let f = render(g, &mut r, (64, 48), &CameraState::default(), &settings(RenderMode::Composite));
    assert!(f.rgba.as_chunks::<4>().0.iter().all(|p| is_bg([p[0], p[1], p[2], p[3]])), "first px {:?}", f.pixel(0, 0));
    // vertical gradient: top and bottom differ, monotone
    let mut s = settings(RenderMode::Composite);
    s.background = Background { top: [1.0, 1.0, 1.0], bottom: [0.0, 0.0, 0.0] };
    let f = render(g, &mut r, (33, 64), &CameraState::default(), &s);
    assert!(f.pixel(5, 0)[0] > 240 && f.pixel(5, 63)[0] < 15);
    for y in 1..64 {
        assert!(f.pixel(7, y)[0] <= f.pixel(7, y - 1)[0]);
        assert_eq!(f.pixel(0, y), f.pixel(32, y));
    }
}

#[test]
fn centre_is_content_corners_are_background() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(64));
    let mut s = settings(RenderMode::Composite);
    s.lighting.enabled = true;
    for c in [cam(), CameraState::default()] {
        let f = render(g, &mut r, (128, 96), &c, &s);
        assert!(!is_bg(f.pixel(64, 48)), "centre {:?}", f.pixel(64, 48));
        for (x, y) in [(0, 0), (127, 0), (0, 95), (127, 95)] {
            assert!(is_bg(f.pixel(x, y)), "corner ({x},{y}) = {:?}", f.pixel(x, y));
        }
    }
}

#[test]
fn axes_are_not_flipped() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(64));
    // MIP: the dense +X ball (250) is the brightest thing and must be on the right.
    let f = render(g, &mut r, (128, 128), &cam(), &settings(RenderMode::Mip));
    let (mut best, mut bx, mut by) = (0.0, 0, 0);
    for y in 0..128 {
        for x in 0..128 {
            let l = lum(f.pixel(x, y));
            if l > best {
                (best, bx, by) = (l, x, y);
            }
        }
    }
    assert!(bx > 64 + 15, "brightest MIP pixel at x={bx} (expected right half)");
    assert!((by as i32 - 64).abs() < 12, "ball should be vertically centred, y={by}");
    // Content with v >= 0.5 (world +Y) must be in the TOP half.
    let mut s = settings(RenderMode::Mip);
    s.clip_box = ClipBox { min: Vec3::new(0.0, 0.5, 0.0), max: Vec3::ONE };
    let f = render(g, &mut r, (128, 128), &cam(), &s);
    let top = count_non_bg(&f, 0..128, 0..60);
    let bottom = count_non_bg(&f, 0..128, 68..128);
    assert!(top > 1000 && bottom == 0, "top {top} bottom {bottom}");
}

#[test]
fn z_axis_and_clip_plane() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(64));
    // Iso above the outer shell: only ball, rod and the +Z cube are hit; the cube is at the image centre.
    let mut s = settings(RenderMode::Isosurface);
    s.iso_level = 0.6;
    let f = render(g, &mut r, (128, 128), &cam(), &s);
    assert!(!is_bg(f.pixel(64, 64)), "cube should be visible at the centre");
    // Plane removes dot(n,p) > offset: n=+Z, offset 0 removes the front half (the cube).
    s.clip_plane = ClipPlane { enabled: true, normal: Vec3::Z, offset: 0.0 };
    let f = render(g, &mut r, (128, 128), &cam(), &s);
    assert!(is_bg(f.pixel(64, 64)), "cube (z>0) must be clipped, got {:?}", f.pixel(64, 64));
    // The rod (w=0.36 -> z<0) must still be visible somewhere.
    assert!(bbox(&f).4 > 100);
    // n=+X offset 0 removes the right half: MIP content only on the left.
    let mut s = settings(RenderMode::Mip);
    s.clip_plane = ClipPlane { enabled: true, normal: Vec3::X, offset: 0.0 };
    let f = render(g, &mut r, (128, 128), &cam(), &s);
    assert_eq!(count_non_bg(&f, 66..128, 0..128), 0);
    assert!(count_non_bg(&f, 0..64, 0..128) > 1000);
    // Negative offset moves the plane.
    s.clip_plane.offset = -0.25;
    let f2 = render(g, &mut r, (128, 128), &cam(), &s);
    assert!(count_non_bg(&f2, 0..64, 0..128) < count_non_bg(&f, 0..64, 0..128));
}

#[test]
fn clip_box_hides_half() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(64));
    let mut s = settings(RenderMode::Composite);
    s.clip_box = ClipBox { min: Vec3::new(0.5, 0.0, 0.0), max: Vec3::ONE };
    let f = render(g, &mut r, (128, 128), &cam(), &s);
    assert_eq!(count_non_bg(&f, 0..62, 0..128), 0, "left half must be clipped");
    assert!(count_non_bg(&f, 66..128, 0..128) > 500);
    // Empty box: background only.
    s.clip_box = ClipBox { min: Vec3::splat(0.5), max: Vec3::splat(0.5) };
    let f = render(g, &mut r, (64, 64), &cam(), &s);
    assert_eq!(bbox(&f).4, 0);
}

#[test]
fn mip_is_brighter_than_average() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(64));
    let m = render(g, &mut r, (96, 96), &cam(), &settings(RenderMode::Mip));
    let a = render(g, &mut r, (96, 96), &cam(), &settings(RenderMode::Average));
    let mn = render(g, &mut r, (96, 96), &cam(), &settings(RenderMode::MinIp));
    let mean = |f: &Frame| (36..60).flat_map(|y| (36..60).map(move |x| (x, y))).map(|(x, y)| lum(f.pixel(x, y))).sum::<f32>() / 576.0;
    let (mm, ma, mi) = (mean(&m), mean(&a), mean(&mn));
    eprintln!("mip {mm} avg {ma} minip {mi}");
    assert!(mm > ma + 20.0 && ma > mi, "mip {mm} avg {ma} minip {mi}");
}

#[test]
fn window_and_opacity_scale() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(64));
    let mut s = settings(RenderMode::Mip);
    s.window = [0.0, 0.5];
    let narrow = render(g, &mut r, (64, 64), &cam(), &s);
    s.window = [0.0, 1.0];
    let wide = render(g, &mut r, (64, 64), &cam(), &s);
    assert!(lum(narrow.pixel(32, 32)) > lum(wide.pixel(32, 32)) + 10.0);
    let mut s = settings(RenderMode::Composite);
    s.opacity_scale = 0.0;
    let f = render(g, &mut r, (64, 64), &cam(), &s);
    assert!(is_bg(f.pixel(32, 32)));
}

#[test]
fn ortho_and_perspective_frame_the_same_extent() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(64));
    // MinIp stays opaque over the whole clip box (Mip/Average let air show the background).
    let mut s = settings(RenderMode::MinIp);
    // A thin slab through the target plane has identical size in both projections.
    s.clip_box = ClipBox { min: Vec3::new(0.0, 0.0, 0.49), max: Vec3::new(1.0, 1.0, 0.51) };
    let p = render(g, &mut r, (160, 120), &cam(), &s);
    let o = render(g, &mut r, (160, 120), &CameraState { projection: Projection::Orthographic, ..cam() }, &s);
    let (bp, bo) = (bbox(&p), bbox(&o));
    eprintln!("persp {bp:?} ortho {bo:?}");
    assert!(bp.4 > 1000 && bo.4 > 1000);
    for (a, b) in [(bp.0, bo.0), (bp.1, bo.1), (bp.2, bo.2), (bp.3, bo.3)] {
        assert!((a as i32 - b as i32).abs() <= 2, "{bp:?} vs {bo:?}");
    }
    // Slab is 1x1 world units at distance 2.6, fov 30: height 120px <-> 1.394 units.
    let expect = 120.0 / (2.0 * 2.6 * 15f32.to_radians().tan());
    assert!(((bo.3 - bo.1 + 1) as f32 - expect).abs() < 2.5, "{} vs {expect}", bo.3 - bo.1 + 1);
}

#[test]
fn u16_matches_u8_and_fallback_path() {
    let g = need_gpu!();
    let v8 = phantom::cube(48);
    let v16 = phantom::cube_u16(48);
    let s = settings(RenderMode::Composite);
    let c = CameraState::default();
    let mut r8 = renderer(g, &v8);
    let f8 = render(g, &mut r8, (96, 96), &c, &s);
    let mut r16 = renderer(g, &v16);
    let f16 = render(g, &mut r16, (96, 96), &c, &s);
    let diff = |a: &Frame, b: &Frame| a.rgba.iter().zip(&b.rgba).map(|(x, y)| (*x as i32 - *y as i32).abs() as f64).sum::<f64>() / a.rgba.len() as f64;
    eprintln!("u16 native vs u8: mean abs diff {}", diff(&f8, &f16));
    assert!(diff(&f8, &f16) < 1.0);
    // Device without the 16-bit-norm feature: 16-bit data is reduced to 8 bit.
    let mut desc = device_descriptor(&g.adapter);
    desc.required_features = wgpu::Features::empty();
    let Ok((dev, q)) = pollster::block_on(g.adapter.request_device(&desc)) else {
        eprintln!("NOTE: could not create a second device, skipping fallback check");
        return;
    };
    let mut rr = VolumeRenderer::new(&dev, &q, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
    rr.set_volume(&dev, &q, &v16).unwrap();
    let ff = rr.render_to_frame(&dev, &q, (96, 96), &c, &s).unwrap();
    eprintln!("u16 fallback vs u8: mean abs diff {}", diff(&f8, &ff));
    assert!(diff(&f8, &ff) < 1.5);
}

#[test]
fn anisotropic_spacing_has_right_aspect() {
    let g = need_gpu!();
    // 20 x 10 x 10 um voxels on a cubic grid: the box is twice as wide as tall.
    let v = phantom::generate(Dims::new(48, 48, 48), [20.0, 10.0, 10.0]);
    let mut r = renderer(g, &v);
    let c = CameraState { projection: Projection::Orthographic, distance: 2.0, ..cam() };
    let f = render(g, &mut r, (200, 200), &c, &settings(RenderMode::Mip));
    let (x0, y0, x1, y1, _) = bbox(&f);
    let (w, h) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
    eprintln!("aniso box {w} x {h}");
    assert!((w / h - 2.0).abs() < 0.08, "aspect {}", w / h);
    // Y-stretched variant: taller than wide.
    let v = phantom::generate(Dims::new(48, 48, 48), [10.0, 30.0, 10.0]);
    let mut r = renderer(g, &v);
    let f = render(g, &mut r, (200, 200), &c, &settings(RenderMode::Mip));
    let (x0, y0, x1, y1, _) = bbox(&f);
    assert!(((y1 - y0 + 1) as f32 / (x1 - x0 + 1) as f32 - 3.0).abs() < 0.15);
}

#[test]
fn odd_sizes_and_row_padding() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(32));
    let s = settings(RenderMode::Mip);
    let c = CameraState { projection: Projection::Orthographic, ..cam() };
    // Reference at 128x128, then odd widths must show the same vertical profile at the centre column.
    for (w, h) in [(1, 1), (3, 5), (101, 37), (255, 3), (67, 131), (640, 7)] {
        let f = render(g, &mut r, (w, h), &c, &s);
        assert_eq!(f.rgba.len(), (w * h * 4) as usize);
        assert!(f.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        if w >= 67 && h >= 37 {
            // symmetric sphere-ish phantom: no diagonal shear from wrong row pitch
            let mid = h / 2;
            let l = (0..w).find(|&x| !is_bg(f.pixel(x, mid)));
            let rr = (0..w).rev().find(|&x| !is_bg(f.pixel(x, mid)));
            if let (Some(l), Some(rr)) = (l, rr) {
                let centre = (l + rr) as f32 / 2.0;
                assert!((centre - (w as f32 - 1.0) / 2.0).abs() < 2.0, "{w}x{h}: span {l}..{rr}");
            }
            // rows above/below the volume are pure background
            assert!(is_bg(f.pixel(w / 2, 0)) || h < 60);
        }
    }
    assert!(render(g, &mut r, (101, 37), &c, &s).rgba != render(g, &mut r, (101, 36), &c, &s).rgba);
}

#[test]
fn srgb_and_linear_targets_agree() {
    let g = need_gpu!();
    let v = phantom::cube(32);
    let (w, h) = (70u32, 40u32);
    let mut s = settings(RenderMode::Composite);
    s.lighting.enabled = true;
    let mut out = Vec::new();
    for format in [wgpu::TextureFormat::Rgba8UnormSrgb, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Bgra8Unorm] {
        let mut r = VolumeRenderer::new(&g.device, &g.queue, format).unwrap();
        r.set_volume(&g.device, &g.queue, &v).unwrap();
        let tex = g.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        r.render(&g.device, &g.queue, &view, (w, h), &CameraState::default(), &s).unwrap();
        let padded = (w * 4).div_ceil(256) * 256;
        let buf = g.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (padded * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = g.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        g.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buf.slice(..).get_mapped_range().unwrap();
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let i = (y * padded + x * 4) as usize;
                let mut p = [data[i], data[i + 1], data[i + 2], data[i + 3]];
                if format == wgpu::TextureFormat::Bgra8Unorm {
                    p.swap(0, 2);
                }
                px.push(p);
            }
        }
        out.push(px);
    }
    for k in 1..out.len() {
        let md = out[0].iter().zip(&out[k]).map(|(a, b)| (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).max().unwrap()).max().unwrap();
        assert!(md <= 2, "target {k} differs from sRGB by {md}");
    }
    assert!(is_bg(out[1][0]), "linear target corner {:?}", out[1][0]);
}

#[test]
fn lut_colours_and_lighting_and_sampling() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(48));
    // A pure red LUT in MIP mode gives red pixels.
    let mut lut = TfLut::grey_ramp(64);
    for e in lut.rgba.iter_mut() {
        *e = [e[3], 0.0, 0.0, e[3]];
    }
    r.set_lut(&g.device, &g.queue, &lut);
    let f = render(g, &mut r, (64, 64), &cam(), &settings(RenderMode::Mip));
    let p = f.pixel(32, 32);
    assert!(p[0] > 100 && p[1] < 5 && p[2] < 5, "{p:?}");
    r.set_lut(&g.device, &g.queue, &TfLut::grey_ramp(256));
    // Lighting changes the composite image, isosurface renders content.
    let mut s = settings(RenderMode::Composite);
    let off = render(g, &mut r, (64, 64), &CameraState::default(), &s);
    s.lighting.enabled = true;
    let on = render(g, &mut r, (64, 64), &CameraState::default(), &s);
    assert_ne!(off.rgba, on.rgba);
    let mut s = settings(RenderMode::Isosurface);
    s.iso_level = 0.4;
    s.lighting.enabled = true;
    let f = render(g, &mut r, (64, 64), &CameraState::default(), &s);
    assert!(!is_bg(f.pixel(32, 32)));
    // Nearest sampling works and differs from (or equals) linear without errors.
    s.sampling = Sampling::Nearest;
    let n = render(g, &mut r, (64, 64), &CameraState::default(), &s);
    assert!(!is_bg(n.pixel(32, 32)));
    // Degenerate window / settings never fail.
    s.window = [0.5, 0.5];
    s.quality = 0.0;
    s.opacity_scale = f32::NAN;
    s.clip_plane = ClipPlane { enabled: true, normal: Vec3::ZERO, offset: f32::NAN };
    render(g, &mut r, (16, 16), &CameraState { distance: 0.0, ..Default::default() }, &s);
}

#[test]
fn light_intensity_direction_space_and_point_light() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(48));
    let mut s = settings(RenderMode::Isosurface);
    s.iso_level = 0.4;
    s.lighting = Lighting { light_dir: Vec3::new(-1.0, 1.0, 0.5), ..Lighting::default() };
    let mean = |f: &Frame| (0..64).flat_map(|y| (0..64).map(move |x| (x, y))).map(|(x, y)| lum(f.pixel(x, y))).sum::<f32>() / 4096.0;
    let one = render(g, &mut r, (64, 64), &cam(), &s);
    // Intensity 0 leaves only the ambient light.
    s.lighting.intensity = 0.0;
    let off = render(g, &mut r, (64, 64), &cam(), &s);
    assert!(mean(&off) + 1.0 < mean(&one), "intensity 0: {} intensity 1: {}", mean(&off), mean(&one));
    s.lighting.intensity = 1.0;
    // Moving the light changes the image.
    let mut moved = s;
    moved.lighting.light_dir = Vec3::new(1.0, -1.0, 0.5);
    assert_ne!(render(g, &mut r, (64, 64), &cam(), &moved).rgba, one.rgba);
    // With an unturned camera, world and view directions are the same.
    let mut specimen = s;
    specimen.lighting.space = LightSpace::Specimen;
    assert_eq!(render(g, &mut r, (64, 64), &cam(), &specimen).rgba, one.rgba);
    // With a turned camera they are not.
    let turned = CameraState { rotation: Quat::from_rotation_y(1.2), ..cam() };
    assert_ne!(render(g, &mut r, (64, 64), &turned, &specimen).rgba, render(g, &mut r, (64, 64), &turned, &s).rgba);
    // A near point light differs from a far light in the same direction.
    let mut point = s;
    point.lighting.point_distance = Some(Lighting::POINT_DISTANCE_RANGE.0);
    assert_ne!(render(g, &mut r, (64, 64), &cam(), &point).rgba, one.rgba);
}

#[test]
fn volume_replace_clear_and_limits() {
    let g = need_gpu!();
    let mut r = renderer(g, &phantom::cube(32));
    assert!(r.has_volume());
    r.set_volume(&g.device, &g.queue, &phantom::cube(16)).unwrap();
    assert!(r.has_volume());
    r.clear_volume();
    assert!(!r.has_volume());
    let f = render(g, &mut r, (32, 32), &CameraState::default(), &settings(RenderMode::Composite));
    assert!(is_bg(f.pixel(16, 16)));
    // Over the 3-D texture limit: clear error naming both numbers; old volume kept.
    r.set_volume(&g.device, &g.queue, &phantom::cube(16)).unwrap();
    let limit = VolumeRenderer::max_volume_dim(&g.device);
    let big = Volume::from_u8(Dims::new(limit + 1, 1, 1), [1.0; 3], vec![0u8; limit as usize + 1]).unwrap();
    let e = r.set_volume(&g.device, &g.queue, &big).unwrap_err().to_string();
    assert!(e.contains(&(limit + 1).to_string()) && e.contains(&limit.to_string()), "{e}");
    assert!(r.has_volume());
    // Bad sizes are errors, not panics.
    assert!(r.render_to_frame(&g.device, &g.queue, (0, 10), &cam(), &RenderSettings::default()).is_err());
    assert!(r.render_to_frame(&g.device, &g.queue, (g.device.limits().max_texture_dimension_2d + 1, 10), &cam(), &RenderSettings::default()).is_err());
}

#[test]
fn multi_slab_upload_is_exact() {
    // 130 MB u8 volume -> three upload slabs. Check a z-gradient arrives in order.
    let g = need_gpu!();
    let (nx, ny, nz) = (512u32, 512u32, 520u32);
    if VolumeRenderer::max_volume_dim(&g.device) < nz {
        return;
    }
    let mut data = vec![0u8; (nx * ny * nz) as usize];
    for z in 0..nz as usize {
        data[z * (nx * ny) as usize..(z + 1) * (nx * ny) as usize].fill((z * 255 / (nz as usize - 1)) as u8);
    }
    let v = Volume::from_u8(Dims::new(nx, ny, nz), [1.0; 3], data).unwrap();
    let mut r = renderer(g, &v);
    // Look along +Y from above-ish: orthographic camera rotated so z runs left to right.
    let mut s = settings(RenderMode::Mip);
    s.sampling = Sampling::Nearest;
    s.quality = 0.5;
    let c = CameraState { rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), projection: Projection::Orthographic, distance: 2.0, ..Default::default() };
    // Camera at +X looking -X: +Z world is to the camera's left... just require a monotone ramp along one axis.
    let f = render(g, &mut r, (128, 64), &c, &s);
    let inside: Vec<f32> = (0..128).filter(|&x| !is_bg(f.pixel(x, 32))).map(|x| lum(f.pixel(x, 32))).collect();
    let rising = inside.windows(2).filter(|w| w[1] > w[0] + 0.01).count();
    let falling = inside.windows(2).filter(|w| w[1] + 0.01 < w[0]).count();
    assert!(rising == 0 || falling == 0, "ramp not monotone: rising {rising} falling {falling}");
    assert!(rising + falling > 20);
}
