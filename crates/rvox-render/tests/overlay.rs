//! Headless GPU tests of the label overlay. Every test skips (prints a note) when no GPU exists.

use rvox_core::glam::{Quat, Vec3};
use rvox_core::{
    Background, CameraState, ClipBox, ClipPlane, Dims, Error, Frame, RenderMode, RenderSettings, Volume, VoxelBox, phantom,
};
use rvox_render::{BackendPref, GpuContext, OverlayStyle, VolumeRenderer};
use std::sync::OnceLock;

fn gpu() -> Option<&'static GpuContext> {
    static CTX: OnceLock<Option<GpuContext>> = OnceLock::new();
    CTX.get_or_init(|| match GpuContext::new_headless(BackendPref::Auto) {
        Ok(c) => Some(c),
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

const SIZE: u32 = 128;
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

// Screen places of the phantom marks in the front view (camera distance 2.6, fov 30 degrees,
// 128 x 128 pixels): the dense ball (+X), the rod (at a height above the cube) and the cube.
const BALL: (u32, u32) = (86, 64);
const ROD: (u32, u32) = (48, 44);
const CUBE: (u32, u32) = (64, 64);

/// Settings in which only the three bright marks of the phantom are seen: the window starts
/// above the grey values of the sphere and its shell.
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

fn front() -> CameraState {
    CameraState { rotation: Quat::IDENTITY, ..Default::default() }
}

fn renderer(g: &GpuContext, v: &Volume) -> VolumeRenderer {
    let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).expect("renderer");
    r.set_volume(&g.device, &g.queue, v).expect("upload");
    r
}

fn render(g: &GpuContext, r: &mut VolumeRenderer, s: &RenderSettings) -> Frame {
    r.render_to_frame(&g.device, &g.queue, (SIZE, SIZE), &front(), s).expect("render")
}

/// The labels of the phantom: 1 = dense ball, 2 = rod, 3 = cube.
fn marks(v: &Volume) -> Vec<u8> {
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

fn only(labels: &[u8], keep: u8) -> Vec<u8> {
    labels.iter().map(|&l| if l == keep { l } else { 0 }).collect()
}

fn set(g: &GpuContext, r: &mut VolumeRenderer, v: &Volume, labels: &[u8], colors: &[[u8; 4]], opacity: f32) {
    r.set_overlay(&g.device, &g.queue, v.dims(), labels).expect("overlay");
    style(g, r, colors, opacity, true);
}

fn style(g: &GpuContext, r: &mut VolumeRenderer, colors: &[[u8; 4]], opacity: f32, enabled: bool) {
    r.set_overlay_style(&g.queue, &OverlayStyle { colors: colors.to_vec(), opacity, enabled, labelled_only: false });
}

/// Mean colour of the 7 x 7 pixels around `at`.
fn patch(f: &Frame, at: (u32, u32)) -> [f32; 3] {
    let mut sum = [0.0; 3];
    for y in at.1 - 3..=at.1 + 3 {
        for x in at.0 - 3..=at.0 + 3 {
            let p = f.pixel(x, y);
            for (s, v) in sum.iter_mut().zip(p) {
                *s += v as f32 / 49.0;
            }
        }
    }
    sum
}

/// How much channel `c` stands out over the two others, in the patch around `at`.
fn hue(f: &Frame, at: (u32, u32), c: usize) -> f32 {
    let p = patch(f, at);
    p[c] - p[(c + 1) % 3].max(p[(c + 2) % 3])
}

/// Largest difference of one channel between two pictures, over the columns `xs`.
fn max_diff(a: &Frame, b: &Frame, xs: std::ops::Range<u32>) -> i32 {
    let mut m = 0;
    for y in 0..a.height {
        for x in xs.clone() {
            let (p, q) = (a.pixel(x, y), b.pixel(x, y));
            m = m.max((0..4).map(|i| (p[i] as i32 - q[i] as i32).abs()).max().unwrap_or(0));
        }
    }
    m
}

/// The background of [`settings`].
fn is_background(p: [u8; 4]) -> bool {
    p.iter().zip([51, 26, 102, 255]).all(|(&a, b)| (a as i32 - b).abs() <= 2)
}

/// Number of pixels that are clearly red.
fn red_pixels(f: &Frame) -> usize {
    f.rgba.as_chunks::<4>().0.iter().filter(|p| p[0] as i32 > p[1].max(p[2]) as i32 + 60).count()
}

const ALL_MODES: [RenderMode; 5] =
    [RenderMode::Composite, RenderMode::Isosurface, RenderMode::Mip, RenderMode::MinIp, RenderMode::Average];

#[test]
fn a_labelled_ball_turns_red_and_nothing_else_changes() {
    let g = need_gpu!();
    let v = phantom::cube(48);
    let labels = only(&marks(&v), 1);
    let mut r = renderer(g, &v);
    for mode in ALL_MODES {
        let s = settings(mode);
        r.clear_overlay();
        let off = render(g, &mut r, &s);
        set(g, &mut r, &v, &labels, &[RED], 1.0);
        let on = render(g, &mut r, &s);
        let (before, after) = (hue(&off, BALL, 0), hue(&on, BALL, 0));
        assert!(after > before + 60.0 && after > 60.0, "{mode:?}: red {before} -> {after}");
        // The left half of the picture is far from the ball. It is drawn by another pipeline,
        // so a rounding difference of one grey level is allowed.
        let d = max_diff(&off, &on, 0..SIZE / 2);
        eprintln!("{mode:?}: ball red {before:.0} -> {after:.0}, largest difference far from it {d}");
        assert!(d <= 1, "{mode:?}: {d}");
    }
}

#[test]
fn lighting_stays_on_labelled_samples() {
    let g = need_gpu!();
    let v = phantom::cube(48);
    let mut r = renderer(g, &v);
    set(g, &mut r, &v, &only(&marks(&v), 1), &[RED], 1.0);
    for mode in [RenderMode::Composite, RenderMode::Isosurface] {
        let flat = render(g, &mut r, &settings(mode));
        let mut s = settings(mode);
        s.lighting.enabled = true;
        let lit = render(g, &mut r, &s);
        assert!(hue(&lit, BALL, 0) > 40.0, "{mode:?}: {:?}", patch(&lit, BALL));
        assert!(max_diff(&flat, &lit, 70..102) > 20, "{mode:?}: the light has no effect");
    }
}

#[test]
fn hidden_overlays_give_the_picture_without_overlay() {
    let g = need_gpu!();
    let v = phantom::cube(48);
    let labels = marks(&v);
    let mut r = renderer(g, &v);
    for mode in ALL_MODES {
        let s = settings(mode);
        r.clear_overlay();
        assert!(!r.has_overlay());
        let off = render(g, &mut r, &s);
        set(g, &mut r, &v, &labels, &[RED, GREEN, BLUE], 1.0);
        assert!(render(g, &mut r, &s).rgba != off.rgba, "{mode:?}: the overlay is not drawn");
        for (colors, opacity, enabled) in [
            (vec![RED, GREEN, BLUE], 1.0, false),
            (vec![RED, GREEN, BLUE], 0.0, true),
            (vec![RED, GREEN, BLUE], f32::NAN, true),
            (vec![], 1.0, true),
            (vec![[255, 0, 0, 0]], 1.0, true),
        ] {
            style(g, &mut r, &colors, opacity, enabled);
            assert!(r.has_overlay());
            assert_eq!(render(g, &mut r, &s).rgba, off.rgba, "{mode:?} {colors:?} {opacity} {enabled}");
        }
        style(g, &mut r, &[RED], 1.0, true);
        r.clear_overlay();
        assert!(!r.has_overlay());
        assert_eq!(render(g, &mut r, &s).rgba, off.rgba, "{mode:?}: after clear");
    }
}

#[test]
fn opacity_and_colour_alpha_set_the_strength() {
    let g = need_gpu!();
    let v = phantom::cube(48);
    let mut r = renderer(g, &v);
    let s = settings(RenderMode::Mip);
    set(g, &mut r, &v, &only(&marks(&v), 1), &[RED], 1.0);
    let full = hue(&render(g, &mut r, &s), BALL, 0);
    style(g, &mut r, &[RED], 0.5, true);
    let half = hue(&render(g, &mut r, &s), BALL, 0);
    style(g, &mut r, &[[255, 0, 0, 128]], 1.0, true);
    let alpha = hue(&render(g, &mut r, &s), BALL, 0);
    assert!(half > 20.0 && half + 20.0 < full, "half {half} full {full}");
    assert!((alpha - half).abs() < 3.0, "alpha 128 {alpha} opacity 0.5 {half}");
}

#[test]
fn a_labelled_object_shows_where_the_data_is_transparent() {
    let g = need_gpu!();
    let v = phantom::cube(48);
    let mut r = renderer(g, &v);
    let mut s = settings(RenderMode::Composite);
    s.opacity_scale = 0.0; // the transfer function shows nothing at all
    let off = render(g, &mut r, &s);
    set(g, &mut r, &v, &only(&marks(&v), 1), &[RED], 1.0);
    let on = render(g, &mut r, &s);
    assert!(hue(&on, BALL, 0) > 100.0, "{:?}", patch(&on, BALL));
    assert!(max_diff(&off, &on, 0..SIZE / 2) <= 1);
}

#[test]
fn labels_have_their_own_colours_and_labels_above_the_table_are_not_drawn() {
    let g = need_gpu!();
    let v = phantom::cube(48);
    let mut r = renderer(g, &v);
    let s = settings(RenderMode::Mip);
    let off = render(g, &mut r, &s);
    set(g, &mut r, &v, &marks(&v), &[RED, GREEN], 1.0);
    let on = render(g, &mut r, &s);
    assert!(hue(&on, BALL, 0) > 150.0, "label 1 {:?}", patch(&on, BALL));
    assert!(hue(&on, ROD, 1) > 150.0, "label 2 {:?}", patch(&on, ROD));
    // Label 3 (the cube) has no entry in a table of two colours.
    for (a, b) in patch(&on, CUBE).into_iter().zip(patch(&off, CUBE)) {
        assert!((a - b).abs() <= 1.0, "label 3 {:?} {:?}", patch(&on, CUBE), patch(&off, CUBE));
    }
    style(g, &mut r, &[RED, GREEN, BLUE], 1.0, true);
    let on = render(g, &mut r, &s);
    assert!(hue(&on, CUBE, 2) > 100.0, "label 3 {:?}", patch(&on, CUBE));
}

/// The bytes of the box `at` of a volume of `dims`.
fn cut(dims: Dims, data: &[u8], at: VoxelBox) -> Vec<u8> {
    let mut out = Vec::with_capacity(at.voxels());
    for z in at.origin[2]..at.end()[2] {
        for y in at.origin[1]..at.end()[1] {
            let from = dims.index(at.origin[0], y, z);
            out.extend_from_slice(&data[from..from + at.size[0] as usize]);
        }
    }
    out
}

#[test]
fn update_of_a_box_is_like_setting_the_whole_overlay() {
    let g = need_gpu!();
    // Three different sizes, so that a mixed-up axis order shows.
    let dims = Dims::new(48, 40, 32);
    let v = phantom::generate(dims, [10.0; 3]);
    let before = only(&marks(&v), 2);
    let at = VoxelBox::new([27, 13, 7], [17, 19, 21]); // holds a part of the ball
    let mut after = before.clone();
    for z in at.origin[2]..at.end()[2] {
        for y in at.origin[1]..at.end()[1] {
            for x in at.origin[0]..at.end()[0] {
                // An uneven pattern of label 1 and 3 inside the box.
                after[dims.index(x, y, z)] = if x + 2 * y < 70 && z > 12 { 1 } else if y > 27 { 3 } else { 0 };
            }
        }
    }
    let colors = [RED, GREEN, BLUE];
    let mut whole = renderer(g, &v);
    set(g, &mut whole, &v, &after, &colors, 0.9);
    let mut part = renderer(g, &v);
    set(g, &mut part, &v, &before, &colors, 0.9);
    let old = render(g, &mut part, &settings(RenderMode::Mip));
    part.update_overlay(&g.queue, at, &cut(dims, &after, at)).expect("update");
    part.update_overlay(&g.queue, VoxelBox::new([3, 3, 3], [0, 4, 4]), &[]).expect("an empty box changes nothing");
    assert!(render(g, &mut part, &settings(RenderMode::Mip)).rgba != old.rgba);
    for mode in ALL_MODES {
        let s = settings(mode);
        assert_eq!(render(g, &mut part, &s).rgba, render(g, &mut whole, &s).rgba, "{mode:?}");
    }
    // Setting the whole overlay again (the same texture is used) gives the first picture back.
    set(g, &mut part, &v, &before, &colors, 0.9);
    assert_eq!(render(g, &mut part, &settings(RenderMode::Mip)).rgba, old.rgba);
}

#[test]
fn the_overlay_lies_on_the_data() {
    let g = need_gpu!();
    let dims = Dims::new(48, 40, 32);
    let v = Volume::from_u8(dims, [10.0; 3], vec![0; dims.voxels()]).unwrap();
    // Label the voxels of the right (+X), upper (+Y) and front (+Z) eighth.
    let mut labels = vec![0u8; dims.voxels()];
    for z in 16..32 {
        for y in 20..40 {
            for x in 24..48 {
                labels[dims.index(x, y, z)] = 1;
            }
        }
    }
    let mut r = renderer(g, &v);
    set(g, &mut r, &v, &labels, &[RED], 1.0);
    let f = render(g, &mut r, &settings(RenderMode::Mip));
    let mut n = 0;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let p = f.pixel(x, y);
            if p[0] > 200 && p[1] < 50 && p[2] < 50 {
                assert!(x >= SIZE / 2 && y <= SIZE / 2, "labelled pixel at ({x},{y})");
                n += 1;
            }
        }
    }
    assert!(n > 500, "{n}");
    // The labels are in the front half: cutting the front half away removes them.
    let mut s = settings(RenderMode::Mip);
    s.clip_box = ClipBox { min: Vec3::ZERO, max: Vec3::new(1.0, 1.0, 0.5) };
    assert_eq!(red_pixels(&render(g, &mut r, &s)), 0);
}

#[test]
fn clipping_cuts_the_overlay_like_the_data() {
    let g = need_gpu!();
    let v = phantom::cube(48);
    let labels = only(&marks(&v), 1);
    let mut r = renderer(g, &v);
    for mode in ALL_MODES {
        let s = settings(mode);
        set(g, &mut r, &v, &labels, &[RED], 1.0);
        let whole = red_pixels(&render(g, &mut r, &s));
        assert!(whole > 80, "{mode:?}: {whole}");
        // A clip box and a clip plane that remove the whole ball.
        let mut boxed = s;
        boxed.clip_box = ClipBox { min: Vec3::ZERO, max: Vec3::new(0.6, 1.0, 1.0) };
        let mut planed = s;
        planed.clip_plane = ClipPlane { enabled: true, normal: Vec3::X, offset: 0.1 };
        for cut in [boxed, planed] {
            style(g, &mut r, &[RED], 1.0, true);
            let on = render(g, &mut r, &cut);
            assert_eq!(red_pixels(&on), 0, "{mode:?}");
            style(g, &mut r, &[RED], 1.0, false);
            assert!(max_diff(&on, &render(g, &mut r, &cut), 0..SIZE) <= 1, "{mode:?}");
        }
        // A plane through the middle of the ball leaves a part of the red.
        style(g, &mut r, &[RED], 1.0, true);
        let mut half = s;
        half.clip_plane = ClipPlane { enabled: true, normal: Vec3::X, offset: 0.24 };
        let n = red_pixels(&render(g, &mut r, &half));
        assert!(n > 20 && n < whole, "{mode:?}: {n} of {whole}");
    }
}

#[test]
fn a_cut_isosurface_takes_no_colour_from_the_removed_voxels() {
    let g = need_gpu!();
    // Intensity rises along +X, so on a face cut across X the surface normal points into the
    // removed part. The removed voxels are labelled, the kept ones are not.
    let d = Dims::new(48, 48, 48);
    let data: Vec<u8> = (0..d.voxels()).map(|i| (i % 48) as u8 * 5).collect();
    let labels: Vec<u8> = (0..d.voxels()).map(|i| u8::from(i % 48 >= 24)).collect();
    let v = Volume::from_u8(d, [10.0; 3], data).unwrap();
    let mut r = renderer(g, &v);
    set(g, &mut r, &v, &labels, &[RED], 1.0);
    let mut s = settings(RenderMode::Isosurface);
    s.window = [0.0, 1.0];
    // A camera on the +X side looks at the cut face.
    let c = CameraState { rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), ..Default::default() };
    let mut boxed = s;
    boxed.clip_box = ClipBox { min: Vec3::ZERO, max: Vec3::new(0.5, 1.0, 1.0) };
    let mut planed = s;
    planed.clip_plane = ClipPlane { enabled: true, normal: Vec3::X, offset: 0.0 };
    for cut in [boxed, planed] {
        let f = r.render_to_frame(&g.device, &g.queue, (SIZE, SIZE), &c, &cut).unwrap();
        assert!(!is_background(f.pixel(64, 64)), "the cut face is seen");
        assert_eq!(red_pixels(&f), 0);
    }
    // Without the cut the labelled part is in front and red.
    let f = r.render_to_frame(&g.device, &g.queue, (SIZE, SIZE), &c, &s).unwrap();
    assert!(red_pixels(&f) > 1000);
}

#[test]
fn an_isosurface_just_outside_the_labelled_voxels_is_coloured() {
    let g = need_gpu!();
    // A bright ball in empty space, its voxels labelled. With a low iso level the surface lies
    // near the centres of the empty voxels around it, so most hits are in unlabelled voxels and
    // the colour comes from the voxel one step inwards.
    let d = Dims::new(48, 48, 48);
    let mut data = vec![0u8; d.voxels()];
    for (i, v) in data.iter_mut().enumerate() {
        let p = [i % 48, i / 48 % 48, i / 2304].map(|c| c as f32 - 23.5);
        if p.iter().map(|c| c * c).sum::<f32>() < 14.0 * 14.0 {
            *v = 250;
        }
    }
    let v = Volume::from_u8(d, [10.0; 3], data).unwrap();
    let mut r = renderer(g, &v);
    set(g, &mut r, &v, &marks(&v), &[RED], 1.0);
    let mut s = settings(RenderMode::Isosurface);
    s.window = [0.0, 1.0];
    s.iso_level = 0.1;
    let f = render(g, &mut r, &s);
    let red = red_pixels(&f);
    style(g, &mut r, &[RED], 1.0, false);
    let off = render(g, &mut r, &s);
    let surface = off.rgba.as_chunks::<4>().0.iter().filter(|p| !is_background(**p)).count();
    eprintln!("{red} red of {surface} surface pixels");
    assert!(surface > 1000 && red * 100 >= surface * 98, "{red} of {surface}");
}

#[test]
fn overlay_larger_than_one_upload_slab() {
    let g = need_gpu!();
    // 512 x 512 x 130 voxels are 34 MB: the upload has a slab of 128 slices and one of 2.
    let dims = Dims::new(512, 512, 130);
    if VolumeRenderer::max_volume_dim(&g.device) < 512 {
        return;
    }
    let v = Volume::from_u8(dims, [1.0; 3], vec![0; dims.voxels()]).unwrap();
    let mut labels = vec![0u8; dims.voxels()];
    for y in 0..512 {
        for x in 0..512 {
            // Left half: in the second slab. Right half: in the first slice.
            let (z, l) = if x < 256 { (129, 2) } else { (0, 1) };
            labels[dims.index(x, y, z)] = l;
        }
    }
    let mut r = renderer(g, &v);
    set(g, &mut r, &v, &labels, &[RED, GREEN], 1.0);
    let mut s = settings(RenderMode::Mip);
    s.quality = 1.0;
    let f = render(g, &mut r, &s);
    assert!(hue(&f, (44, 64), 1) > 200.0, "second slab {:?}", patch(&f, (44, 64)));
    assert!(hue(&f, (84, 64), 0) > 200.0, "first slab {:?}", patch(&f, (84, 64)));
    // The same through update_overlay, with the two colours swapped.
    let swapped: Vec<u8> = labels.iter().map(|&l| if l == 0 { 0 } else { 3 - l }).collect();
    r.update_overlay(&g.queue, VoxelBox::of_dims(dims), &swapped).unwrap();
    let f = render(g, &mut r, &s);
    assert!(hue(&f, (44, 64), 0) > 200.0 && hue(&f, (84, 64), 1) > 200.0);
}

#[test]
fn errors_and_the_life_of_the_overlay() {
    let g = need_gpu!();
    let v = phantom::cube(32);
    let d = v.dims();
    let labels = marks(&v);
    let invalid = |e: rvox_core::Result<()>| {
        let e = e.expect_err("an error");
        assert!(matches!(e, Error::Invalid(_)), "{e}");
        e.to_string()
    };
    let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
    // Before any volume.
    let e = invalid(r.set_overlay(&g.device, &g.queue, d, &labels));
    assert!(e.contains("volume"), "{e}");
    invalid(r.update_overlay(&g.queue, VoxelBox::new([0; 3], [1; 3]), &[1]));
    assert!(!r.has_overlay());
    r.set_volume(&g.device, &g.queue, &v).unwrap();
    invalid(r.update_overlay(&g.queue, VoxelBox::new([0; 3], [1; 3]), &[1])); // no overlay yet
    // Wrong size and wrong length.
    let e = invalid(r.set_overlay(&g.device, &g.queue, Dims::new(32, 32, 16), &labels));
    assert!(e.contains("32x32x16") && e.contains("32x32x32"), "{e}");
    invalid(r.set_overlay(&g.device, &g.queue, d, &labels[1..]));
    assert!(!r.has_overlay());
    r.set_overlay(&g.device, &g.queue, d, &labels).unwrap();
    assert!(r.has_overlay());
    // A failed call keeps the overlay.
    invalid(r.set_overlay(&g.device, &g.queue, d, &labels[1..]));
    invalid(r.update_overlay(&g.queue, VoxelBox::new([30, 0, 0], [3, 1, 1]), &[1; 3]));
    invalid(r.update_overlay(&g.queue, VoxelBox::new([0; 3], [2; 3]), &[1; 7]));
    assert!(r.has_overlay());
    // A new volume of the same size keeps it, another size drops it, as does clear_volume.
    r.set_volume(&g.device, &g.queue, &phantom::cube_u16(32)).unwrap();
    assert!(r.has_overlay());
    r.set_volume(&g.device, &g.queue, &phantom::cube(16)).unwrap();
    assert!(!r.has_overlay());
    invalid(r.set_overlay(&g.device, &g.queue, d, &labels));
    r.set_volume(&g.device, &g.queue, &v).unwrap();
    r.set_overlay(&g.device, &g.queue, d, &labels).unwrap();
    r.clear_volume();
    assert!(!r.has_overlay());
    // Rendering after all of this works.
    style(g, &mut r, &[RED], 1.0, true);
    render(g, &mut r, &settings(RenderMode::Composite));
}

#[test]
fn an_empty_overlay_filled_in_slabs_is_like_setting_the_whole_overlay() {
    let g = need_gpu!();
    let dims = Dims::new(48, 40, 32);
    let v = phantom::generate(dims, [10.0; 3]);
    let labels = only(&marks(&v), 2);
    let colors = [RED, GREEN, BLUE];
    let mut whole = renderer(g, &v);
    set(g, &mut whole, &v, &labels, &colors, 0.9);
    let mut parts = renderer(g, &v);
    parts.begin_overlay(&g.device, dims).expect("empty overlay");
    style(g, &mut parts, &colors, 0.9, true);
    // Before anything is sent, the picture is the one without labels.
    let empty = render(g, &mut parts, &settings(RenderMode::Mip));
    parts.clear_overlay();
    assert_eq!(render(g, &mut parts, &settings(RenderMode::Mip)).rgba, empty.rgba);
    parts.begin_overlay(&g.device, dims).expect("empty overlay");
    for z in (0..dims.z).step_by(5) {
        let at = VoxelBox::new([0, 0, z], [dims.x, dims.y, 5.min(dims.z - z)]);
        parts.update_overlay(&g.queue, at, &cut(dims, &labels, at)).expect("update");
    }
    for mode in ALL_MODES {
        let s = settings(mode);
        assert_eq!(render(g, &mut parts, &s).rgba, render(g, &mut whole, &s).rgba, "{mode:?}");
    }
    assert!(parts.begin_overlay(&g.device, Dims::new(48, 40, 31)).is_err(), "another size than the volume");
}

#[test]
fn labelled_only_leaves_out_every_other_voxel() {
    let g = need_gpu!();
    let v = phantom::cube(48);
    let labels = only(&marks(&v), 2);
    let colors = [RED, GREEN, BLUE];
    let mut r = renderer(g, &v);
    set(g, &mut r, &v, &labels, &colors, 0.9);
    let only_labelled = |r: &mut VolumeRenderer, colors: &[[u8; 4]]| {
        r.set_overlay_style(&g.queue, &OverlayStyle { colors: colors.to_vec(), opacity: 0.9, enabled: true, labelled_only: true });
    };
    for mode in ALL_MODES {
        let s = settings(mode);
        style(g, &mut r, &colors, 0.9, true);
        let all = render(g, &mut r, &s);
        only_labelled(&mut r, &colors);
        let few = render(g, &mut r, &s);
        let count = |f: &Frame| f.rgba.as_chunks::<4>().0.iter().filter(|p| !is_background(**p)).count();
        // The average of a line is that of its labelled voxels alone, so it can cover the
        // same pixels as before.
        assert!(count(&few) < count(&all) || (mode == RenderMode::Average && count(&few) == count(&all)), "{mode:?}: {} of {}", count(&few), count(&all));
        assert!(count(&few) > 0, "{mode:?}: the labelled object stays");
        // No label has a colour: nothing is left of the data.
        only_labelled(&mut r, &[]);
        assert_eq!(count(&render(g, &mut r, &s)), 0, "{mode:?}");
    }
}
