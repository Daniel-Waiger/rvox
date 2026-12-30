//! A reduced overlay shows the same objects at the same places. Skips without a graphics card.

use rvox_core::glam::Quat;
use rvox_core::{Background, CameraState, Dims, Frame, LabelReduction, RenderMode, RenderSettings, Volume, VoxelBox, phantom};
use rvox_render::{BackendPref, GpuContext, OverlayStyle, VolumeRenderer};

const SIZE: u32 = 128;

// Screen places of the phantom marks in the front view: the dense ball, the rod and the cube.
const MARKS: [(u32, u32); 3] = [(86, 64), (48, 44), (64, 64)];

fn settings(mode: RenderMode) -> RenderSettings {
    RenderSettings {
        mode,
        jitter: false,
        window: [0.6, 1.0],
        iso_level: 0.2,
        background: Background { top: [0.2, 0.1, 0.4], bottom: [0.2, 0.1, 0.4] },
        lighting: rvox_core::Lighting { enabled: false, ..Default::default() },
        ..Default::default()
    }
}

fn labels(v: &Volume) -> Vec<u8> {
    v.as_bytes()
        .iter()
        .map(|&v| match v {
            250 => 1,
            200 => 2,
            180 => 3,
            _ => 0,
        })
        .collect()
}

fn renderer(g: &GpuContext, v: &Volume, factor: u32) -> VolumeRenderer {
    let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).expect("renderer");
    r.set_volume(&g.device, &g.queue, v).expect("upload");
    r.set_overlay_min_factor(factor);
    r
}

fn colour(g: &GpuContext, r: &mut VolumeRenderer) {
    let colors = vec![[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]];
    r.set_overlay_style(&g.queue, &OverlayStyle { colors, opacity: 1.0, enabled: true, labelled_only: false });
}

fn render(g: &GpuContext, r: &mut VolumeRenderer, mode: RenderMode) -> Frame {
    let front = CameraState { rotation: Quat::IDENTITY, ..Default::default() };
    r.render_to_frame(&g.device, &g.queue, (SIZE, SIZE), &front, &settings(mode)).expect("render")
}

/// The channel that stands out around `at`; `None` for a grey or empty place.
fn colour_at(f: &Frame, at: (u32, u32)) -> Option<usize> {
    let mut sum = [0.0f32; 3];
    for y in at.1 - 1..=at.1 + 1 {
        for x in at.0 - 1..=at.0 + 1 {
            let p = f.pixel(x, y);
            (0..3).for_each(|c| sum[c] += f32::from(p[c]) / 9.0);
        }
    }
    (0..3).find(|&c| sum[c] - sum[(c + 1) % 3].max(sum[(c + 2) % 3]) > 80.0)
}

#[test]
fn a_reduced_overlay_shows_the_same_objects_at_the_same_places() {
    let Ok(g) = GpuContext::new_headless(BackendPref::Auto) else {
        eprintln!("NOTE: no graphics card, skipping");
        return;
    };
    // Sides that 3 does not divide.
    let dims = Dims::new(97, 98, 95);
    let v = phantom::generate(dims, [10.0; 3]);
    let data = labels(&v);
    let mut full = renderer(&g, &v, 1);
    full.set_overlay(&g.device, &g.queue, dims, &data).unwrap();
    colour(&g, &mut full);
    for factor in [2, 3] {
        let mut whole = renderer(&g, &v, factor);
        whole.set_overlay(&g.device, &g.queue, dims, &data).unwrap();
        colour(&g, &mut whole);
        assert_eq!(whole.overlay_factor(), factor);
        for mode in [RenderMode::Isosurface, RenderMode::Mip, RenderMode::Composite] {
            let (a, b) = (render(&g, &mut full, mode), render(&g, &mut whole, mode));
            for at in MARKS {
                assert_eq!(colour_at(&b, at), colour_at(&a, at), "factor {factor}, {mode:?} at {at:?}");
            }
            assert!(MARKS.iter().any(|&at| colour_at(&b, at).is_some()), "{mode:?}");
        }

        // Filled box by box, as the count does it, the picture is the same.
        let mut parts = renderer(&g, &v, factor);
        parts.begin_overlay(&g.device, dims).unwrap();
        colour(&g, &mut parts);
        for z in (0..dims.z).step_by(17) {
            let at = parts.overlay_box(VoxelBox::new([0, 0, z], [dims.x, dims.y, 17.min(dims.z - z)]));
            let mut cut = Vec::new();
            for k in at.origin[2]..at.end()[2] {
                cut.extend_from_slice(&data[k as usize * dims.slice_len()..][..dims.slice_len()]);
            }
            parts.update_overlay(&g.queue, at, &cut).unwrap();
        }
        assert_eq!(render(&g, &mut parts, RenderMode::Mip).rgba, render(&g, &mut whole, RenderMode::Mip).rgba);
        // A box that cuts a block is refused; the box of whole blocks is taken.
        let one = VoxelBox::new([1, 1, 1], [1; 3]);
        assert!(parts.update_overlay(&g.queue, one, &[1]).is_err());
        assert_eq!(parts.overlay_box(one), VoxelBox::new([0; 3], [factor; 3]));
        // Labels reduced by the caller go in as they are.
        let (at, small) = LabelReduction::new(factor).apply(VoxelBox::of_dims(dims), &data);
        parts.write_overlay_reduced(&g.queue, at, &small).unwrap();
        assert_eq!(render(&g, &mut parts, RenderMode::Mip).rgba, render(&g, &mut whole, RenderMode::Mip).rgba);
    }
}

#[test]
fn packed_mask_renders_like_dense_labels_across_overlay_switches() {
    let Ok(g) = GpuContext::new_headless(BackendPref::Auto) else {
        eprintln!("NOTE: no graphics card, skipping");
        return;
    };
    let dims = Dims::new(73, 47, 35);
    let volume = phantom::generate(dims, [10.0; 3]);
    let labels: Vec<u8> = (0..dims.z)
        .flat_map(|z| (0..dims.y).flat_map(move |y| (0..dims.x).map(move |x| u8::from(x == dims.x - 1 || (x + 2 * y + 3 * z) % 17 < 4))))
        .collect();

    for factor in [1, 3] {
        let mut r = renderer(&g, &volume, factor);
        colour(&g, &mut r);
        let no_overlay = render(&g, &mut r, RenderMode::Mip);
        r.set_overlay(&g.device, &g.queue, dims, &labels).unwrap();
        let modes = [RenderMode::Mip, RenderMode::Isosurface, RenderMode::Composite];
        let dense = modes.map(|mode| render(&g, &mut r, mode));
        assert_ne!(dense[0].rgba, no_overlay.rgba);

        let reduction = LabelReduction::new(factor);
        let (at, reduced) = reduction.apply(VoxelBox::of_dims(dims), &labels);
        let [x, y, z] = at.size;
        let packed_size = u64::from(x.div_ceil(8)) * u64::from(y) * u64::from(z);
        r.clear_overlay();
        r.set_overlay_min_factor(1);
        r.begin_mask_preview(&g.device, dims, Some(4 * packed_size)).unwrap();
        let packed = r.overlay_texture().unwrap();
        assert_eq!(packed.factor(), factor);
        assert_eq!(packed.budget_limited(), factor > 1);
        let mut bytes = Vec::new();
        for row in reduced.chunks_exact(at.size[0] as usize) {
            bytes.extend(row.chunks(8).map(|eight| eight.iter().enumerate().map(|(bit, &label)| label << bit).sum::<u8>()));
        }
        r.write_overlay_reduced(&g.queue, VoxelBox::of_dims(packed.storage_dims()), &bytes).unwrap();
        for (mode, frame) in modes.into_iter().zip(&dense) {
            assert_eq!(render(&g, &mut r, mode).rgba, frame.rgba, "factor {factor}, {mode:?}");
        }

        r.clear_overlay();
        r.begin_class_preview(&g.device, dims, Some(4 * reduced.len() as u64)).unwrap();
        assert_eq!(r.overlay_budget_limited(), factor > 1);
        r.write_overlay_reduced(&g.queue, at, &reduced).unwrap();
        assert_eq!(render(&g, &mut r, RenderMode::Mip).rgba, dense[0].rgba);
        r.use_overlay(&g.device, packed).unwrap();
        assert_eq!(render(&g, &mut r, RenderMode::Mip).rgba, dense[0].rgba);
    }
}
