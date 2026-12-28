//! The crop view against pictures of a volume that was cut on the processor. Every test skips
//! (prints a note) when no GPU exists.

use rvox_core::glam::{DVec3, Quat};
use rvox_core::{Background, CameraState, CropRegion, CropShape, Dims, Frame, Outline, RenderMode, RenderSettings, Sampling, Volume};
use rvox_render::{BackendPref, CropView, GpuContext, VolumeRenderer, crop_mask};

const N: u32 = 64;
const SIZE: (u32, u32) = (160, 160);

fn volume(keep: impl Fn(DVec3) -> bool) -> Volume {
    let d = Dims::new(N, N, N);
    let data = (0..d.voxels())
        .map(|i| {
            let i = i as u32;
            let (x, y, z) = (i % N, i / N % N, i / N / N);
            let p = (DVec3::new(f64::from(x), f64::from(y), f64::from(z)) + 0.5) * 2.0;
            if keep(p) { 80 + (x * 2) as u8 } else { 0 }
        })
        .collect();
    Volume::from_u8(d, [2.0; 3], data).unwrap()
}

fn regions() -> Vec<CropRegion> {
    let ell = vec![[-1.0, -1.0], [0.0, -1.0], [0.0, 0.2], [1.0, 0.2], [1.0, 1.0], [-1.0, 1.0]];
    let of = |shape, angles_deg| CropRegion { name: "r".into(), shape, centre_um: [70.0, 60.0, 66.0], size_um: [70.0, 50.0, 60.0], angles_deg };
    vec![
        of(CropShape::Box, [0.0; 3]),
        of(CropShape::Box, [20.0, 30.0, -40.0]),
        of(CropShape::Cylinder, [70.0, 10.0, 0.0]),
        of(CropShape::Freeform(Outline { points: ell.clone(), eye: None }), [0.0, 25.0, 30.0]),
        of(CropShape::Freeform(Outline { points: ell, eye: Some([20.0, -10.0, -90.0]) }), [10.0, -160.0, 15.0]),
    ]
}

fn differ(a: &Frame, b: &Frame) -> usize {
    (0..SIZE.0 * SIZE.1).filter(|i| (0..3).any(|c| a.pixel(i % SIZE.0, i / SIZE.0)[c].abs_diff(b.pixel(i % SIZE.0, i / SIZE.0)[c]) > 24)).count()
}

#[test]
fn the_inside_only_view_shows_what_the_cut_keeps() {
    let Ok(g) = GpuContext::new_headless(BackendPref::Auto) else {
        eprintln!("NOTE: no GPU adapter, skipping GPU tests");
        return;
    };
    let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
    let all = volume(|_| true);
    let mut settings = RenderSettings { jitter: false, sampling: Sampling::Nearest, quality: 2.0, background: Background { top: [0.0, 0.0, 0.3], bottom: [0.0, 0.0, 0.3] }, ..Default::default() };
    settings.lighting.enabled = false;
    settings.window = [0.0, 1.0];
    settings.iso_level = 0.25;
    for region in regions() {
        let solid = region.solid();
        let kept = volume(|p| solid.contains(p));
        for mode in [RenderMode::Mip, RenderMode::Isosurface, RenderMode::Composite] {
            settings.mode = mode;
            for camera in [Quat::IDENTITY, Quat::from_euler(rvox_core::glam::EulerRot::YXZ, 0.8, -0.5, 0.0)] {
                let c = CameraState { rotation: camera, ..Default::default() };
                let render = |r: &mut VolumeRenderer| r.render_to_frame(&g.device, &g.queue, SIZE, &c, &settings).unwrap();
                r.set_crop(None);
                r.set_volume(&g.device, &g.queue, &kept).unwrap();
                let wanted = render(&mut r);
                r.set_volume(&g.device, &g.queue, &all).unwrap();
                let whole = render(&mut r);
                if let Some(mask) = crop_mask(&region) {
                    r.set_crop_mask(&g.device, &g.queue, &mask).unwrap();
                }
                r.set_crop(Some(CropView::new(&region, all.physical_size_um(), 0.0)));
                let seen = render(&mut r);
                let (same, change) = (differ(&seen, &wanted), differ(&seen, &whole));
                // The cut has steps of one voxel at its surface; the view is smooth.
                let part = if mode == RenderMode::Composite { 20 } else { 40 };
                assert!(change > 3000 && same * part < 160 * 160 * 2, "{} {mode:?}: {same} pixels differ, {change} changed", region.shape.name());
            }
        }
    }
}

#[test]
fn a_dimmed_outside_is_between_hidden_and_full() {
    let Ok(g) = GpuContext::new_headless(BackendPref::Auto) else { return };
    let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
    let v = volume(|_| true);
    r.set_volume(&g.device, &g.queue, &v).unwrap();
    let mut s = RenderSettings { jitter: false, opacity_scale: 0.05, ..Default::default() };
    s.lighting.enabled = false;
    let region = CropRegion { name: "r".into(), shape: CropShape::Cylinder, centre_um: [64.0; 3], size_um: [40.0; 3], angles_deg: [0.0; 3] };
    let c = CameraState { rotation: Quat::IDENTITY, ..Default::default() };
    let mut look = |crop: Option<f32>, s: &RenderSettings| {
        r.set_crop(crop.map(|o| CropView::new(&region, v.physical_size_um(), o)));
        r.render_to_frame(&g.device, &g.queue, SIZE, &c, s).unwrap()
    };
    let (hidden, dim, full) = (look(Some(0.0), &s), look(Some(0.2), &s), look(None, &s));
    // A place beside the region but in the volume.
    let at = |f: &Frame| f.pixel(48, 80)[0];
    assert!(at(&hidden) < at(&dim) && at(&dim) < at(&full), "{} {} {}", at(&hidden), at(&dim), at(&full));
    s.mode = RenderMode::Mip;
    assert_eq!(look(Some(0.2), &s).rgba, look(Some(0.0), &s).rgba, "other modes hide the outside");
}
