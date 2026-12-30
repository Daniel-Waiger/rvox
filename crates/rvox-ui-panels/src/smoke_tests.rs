//! Headless egui frames through every panel and overlay, plus simulated interactions.

use super::*;
use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Ui};
use rvox_core::dataset::{ScanInfo, SliceFormat, SliceInfo};
use rvox_core::glam::{Mat4, Quat, Vec3};
use rvox_core::*;
use rvox_system::limits::Limits;
use rvox_system::rules::{Speeds, recommend};
use rvox_system::{Card, CardKind, System};
use std::path::PathBuf;

const SCREEN: Rect = Rect { min: Pos2::new(0.0, 0.0), max: Pos2::new(420.0, 900.0) };

fn input(events: Vec<Event>) -> RawInput {
    RawInput { screen_rect: Some(SCREEN), events, ..Default::default() }
}

fn frame(ctx: &Context, events: Vec<Event>, f: &mut dyn FnMut(&mut Ui)) {
    let mut o = ctx.run_ui(input(events), |ui| f(ui));
    o.textures_delta.clear();
}

fn btn(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

fn click(ctx: &Context, pos: Pos2, f: &mut dyn FnMut(&mut Ui)) {
    frame(ctx, vec![Event::PointerMoved(pos)], f);
    frame(ctx, vec![btn(pos, true)], f);
    frame(ctx, vec![btn(pos, false)], f);
    frame(ctx, vec![], f);
}

/// Click on a grid of positions with fresh state each time until `done(state)`; returns the position.
fn scan_click<S: Clone>(init: &S, run: &dyn Fn(&mut Ui, &mut S), done: &dyn Fn(&S) -> bool) -> Option<(Pos2, S)> {
    let ctx = Context::default();
    // Also the controls of the folds.
    rvox_ui_help::force_folds(&ctx, Some(true));
    // warm up fonts
    frame(&ctx, vec![], &mut |ui| run(ui, &mut init.clone()));
    let mut y = 4.0;
    while y < 500.0 {
        let mut x = 4.0;
        while x < 400.0 {
            let mut st = init.clone();
            let p = Pos2::new(x, y);
            click(&ctx, p, &mut |ui| run(ui, &mut st));
            if done(&st) {
                return Some((p, st));
            }
            x += 7.0;
        }
        y += 5.0;
    }
    None
}

fn stack() -> SliceStack {
    SliceStack {
        dir: PathBuf::from("."),
        name: "scan".into(),
        files: (0..40).map(|i| PathBuf::from(format!("scan_rec{i:04}.bmp"))).collect(),
        info: SliceInfo { width: 3000, height: 3000, voxel: VoxelType::U16, format: SliceFormat::Bmp },
        scan: ScanInfo { pixel_size_um: Some(4.5), scanner: Some("SkyScan 1272".into()), source_voltage_kv: Some(60.0), source_current_ua: Some(166.0), filter: Some("Al 0.25 mm".into()), ..Default::default() },
    }
}

fn keyframe(t: f32) -> Keyframe {
    Keyframe { time: t, camera: CameraState::default(), clip_box: ClipBox::default(), clip_plane: ClipPlane::default(), easing: Easing::Smooth, lighting: None }
}

#[test]
fn every_panel_runs_with_none_and_some() {
    let ctx = Context::default();
    rvox_ui_help::force_folds(&ctx, Some(true));
    let st = stack();
    let vol = phantom_volume();
    for _ in 0..3 {
        frame(&ctx, vec![], &mut |ui| {
            for s in [None, Some(scan(&st))] {
                let l = &small_computer();
                load_options_panel(ui, &mut LoadOptions::default(), s, l);
                load_options_panel(ui, &mut LoadOptions { roi: Some(Roi { x0: 9, y0: 9, z0: 9, x1: 1, y1: 1, z1: 1 }), max_bytes: 0, max_dim: 0, ..Default::default() }, s, l);
                load_options_panel(ui, &mut LoadOptions { decimation: Decimation::Fixed(1), ..Default::default() }, s, l);
            }
            let mut rs = RenderSettings::default();
            render_panel(ui, &mut rs);
            render_panel_advanced(ui, &mut rs, Quat::IDENTITY);
            rs.mode = RenderMode::Isosurface;
            rs.quality = f32::NAN;
            rs.window = [f32::NAN, 7.0];
            rs.lighting.light_dir = Vec3::ZERO;
            rs.lighting.intensity = f32::NAN;
            rs.lighting.point_distance = Some(f32::INFINITY);
            render_panel(ui, &mut rs);
            render_panel_advanced(ui, &mut rs, Quat::IDENTITY);
            assert!(rs.quality.is_finite() && rs.window[0] < rs.window[1]);
            assert!(rs.lighting.intensity == 1.0 && rs.lighting.point_distance.is_some_and(f32::is_finite));
            rs.lighting.space = LightSpace::Specimen;
            render_panel_advanced(ui, &mut rs, Quat::from_rotation_y(1.0));
            render_panel_advanced(ui, &mut rs, Quat::NAN);
            assert!(rs.lighting.light_dir.is_finite());
            paint_light_marker(&ui.painter().clone(), SCREEN, Vec3::NAN, "Light");

            let mut cb = ClipBox { min: Vec3::splat(0.9), max: Vec3::splat(0.1) };
            let mut cp = ClipPlane { enabled: true, normal: Vec3::ZERO, offset: f32::INFINITY };
            clip_panel(ui, &mut cb, &mut cp);
            assert!(cb.min.cmplt(cb.max).all() && cp.normal.is_finite() && cp.offset.is_finite());
            clip_panel(ui, &mut ClipBox::default(), &mut ClipPlane::default());

            let mut cam = CameraState { fov_y_deg: f32::NAN, ..Default::default() };
            camera_panel(ui, &mut cam);
            assert!(cam.fov_y_deg.is_finite());

            let mut a = Animation::default();
            let mut ts = TimelineState::default();
            assert_eq!(timeline_panel(ui, &mut a, &mut ts), None);
            ts = TimelineState { time: f32::NAN, playing: true, selected: Some(5) };
            timeline_panel(ui, &mut a, &mut ts);
            assert_eq!((ts.selected, ts.playing), (None, false));
            a.keyframes = vec![keyframe(0.0), keyframe(2.0)];
            a.fps = f32::NAN;
            timeline_panel(ui, &mut a, &mut ts);
            assert!(a.fps.is_finite());

            let extra = [("GPU".to_string(), "test".to_string())];
            for (v, s) in [(None, None), (Some(&vol), Some(&st)), (None, Some(&st)), (Some(&vol), None)] {
                info_panel(ui, v, s);
                info_panel_advanced(ui, v, s, &extra);
            }

            let p = Progress::new(0);
            assert!(!progress_row(ui, "Loading", &p));
            p.set_total(10);
            p.add(50);
            progress_row(ui, "Loading", &p);

            let mut idx = 99;
            slice_view(ui, None, "XY", &mut idx, 0);
            assert_eq!(idx, 99);
            slice_view(ui, None, "XY", &mut idx, 10);
            assert_eq!(idx, 9);
            slice_view(ui, None, "XY", &mut idx, 1);
        });
    }
}

fn phantom_volume() -> Volume {
    Volume::from_u8(Dims::new(4, 3, 2), [2.0; 3], vec![0; 24]).unwrap()
}

#[test]
fn slice_view_with_texture() {
    let ctx = Context::default();
    let tex = ctx.load_texture("t", egui::ColorImage::filled([8, 4], egui::Color32::RED), Default::default());
    let mut idx = 3;
    frame(&ctx, vec![], &mut |ui| {
        slice_view(ui, Some(&tex), "XZ", &mut idx, 10);
    });
}

#[test]
fn overlays_survive_degenerate_input() {
    let ctx = Context::default();
    let rects = [
        Rect::from_min_size(Pos2::new(10.0, 10.0), egui::vec2(300.0, 200.0)),
        Rect::from_min_size(Pos2::ZERO, egui::vec2(0.0, 0.0)),
        Rect::from_min_size(Pos2::ZERO, egui::vec2(-5.0, 3.0)),
        Rect::from_min_size(Pos2::ZERO, egui::vec2(f32::NAN, 10.0)),
        Rect::NOTHING,
        Rect::EVERYTHING,
        Rect::from_min_size(Pos2::ZERO, egui::vec2(1.0, 1.0)),
    ];
    let cam = CameraState::default();
    let mats = [cam.view_proj(1.5), Mat4::ZERO, Mat4::NAN, Mat4::IDENTITY];
    frame(&ctx, vec![], &mut |ui| {
        let painter = ui.painter().clone();
        for r in rects {
            for vp in mats {
                for ws in [Vec3::ONE, Vec3::ZERO, Vec3::NAN] {
                    paint_bounding_box(&painter, r, vp, ws, &ClipBox { min: Vec3::splat(0.2), max: Vec3::splat(0.8) }, egui::Color32::WHITE);
                }
            }
            for q in [Quat::IDENTITY, Quat::NAN, Quat::from_xyzw(0.0, 0.0, 0.0, 0.0)] {
                paint_axes_gizmo(&painter, r, q);
            }
            for u in [1.0, 0.0, -1.0, f64::NAN, f64::INFINITY, 1e-12, 1e12] {
                paint_scale_bar(&painter, r, u);
            }
        }
    });
}

#[test]
fn overlays_emit_shapes() {
    let ctx = Context::default();
    let mut out = ctx.run_ui(input(vec![]), |ui| {
        let painter = ui.painter().clone();
        let r = Rect::from_min_size(Pos2::new(10.0, 10.0), egui::vec2(300.0, 200.0));
        let before = ctx_shape_count(ui);
        paint_scale_bar(&painter, r, 5.0);
        paint_axes_gizmo(&painter, r, Quat::IDENTITY);
        paint_bounding_box(&painter, r, CameraState::default().view_proj(1.5), Vec3::ONE, &ClipBox::default(), egui::Color32::WHITE);
        assert!(ctx_shape_count(ui) > before + 20);
    });
    out.textures_delta.clear();
}

fn ctx_shape_count(ui: &Ui) -> usize {
    // Count shapes painted so far on this layer via the painter's list length.
    ui.painter().add(egui::Shape::Noop).0
}

#[test]
fn progress_cancel_click() {
    let p = Progress::new(100);
    p.add(40);
    let run = |ui: &mut Ui, s: &mut bool| {
        if progress_row(ui, "Load", &p) {
            *s = true;
        }
    };
    assert!(scan_click(&false, &run, &|s| *s).is_some(), "Cancel button never reported a click");
}

#[test]
fn render_panel_click_toggles_something() {
    let run = |ui: &mut Ui, s: &mut RenderSettings| {
        render_panel(ui, s);
    };
    let (_, s) = scan_click(&RenderSettings::default(), &run, &|s| *s != RenderSettings::default()).expect("no control reacted");
    assert_ne!(s, RenderSettings::default());
}

/// Open the "Lighting" group with a click on its header, then click the middle of the control
/// with help topic `id` (for several controls with one topic: the last one).
fn click_light(s: &mut RenderSettings, rotation: Quat, id: &str) {
    let ctx = Context::default();
    // A tall screen, so that no control is outside the window.
    let mut time = 0.0;
    let mut step = |events: Vec<Event>, s: &mut RenderSettings| {
        time += 0.25;
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(420.0, 1600.0));
        let raw = RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() };
        let mut o = ctx.run_ui(raw, |ui| {
            render_panel_advanced(ui, s, rotation);
        });
        o.textures_delta.clear();
    };
    for target in ["render.lighting", id] {
        for _ in 0..4 {
            step(vec![], s);
        }
        let pos = rvox_ui_help::rect_of(&ctx, target).unwrap_or_else(|| panic!("{target} is not drawn")).center();
        step(vec![Event::PointerMoved(pos)], s);
        step(vec![btn(pos, true)], s);
        step(vec![btn(pos, false)], s);
        step(vec![], s);
    }
}

#[test]
fn light_controls_react() {
    let start = RenderSettings::default();
    // Turned camera, so that view and specimen directions differ.
    let turn = Quat::from_rotation_y(1.0);
    let mut s = start;
    click_light(&mut s, turn, "render.light.space");
    assert_eq!(s.lighting.space, LightSpace::Specimen);
    // The light did not move on screen.
    let seen = light::dir_in_view(s.lighting.light_dir, s.lighting.space, turn);
    assert!((seen - start.lighting.light_dir.normalize()).length() < 1e-4, "{seen:?}");

    // The last preset button is "Side"; for a specimen light it is stored as a world direction.
    click_light(&mut s, turn, "render.light.presets");
    let side = turn * light::LightPreset::Side.view_dir();
    assert!((s.lighting.light_dir - side).length() < 1e-5, "{:?}", s.lighting.light_dir);

    click_light(&mut s, turn, "render.light.point");
    assert_eq!(s.lighting.point_distance, Some(light::DEFAULT_POINT_DISTANCE));
    click_light(&mut s, turn, "render.light.point");
    assert_eq!(s.lighting.point_distance, None);

    // The ball centre is a light from the viewer.
    click_light(&mut s, Quat::IDENTITY, "render.light.ball");
    assert!((s.lighting.light_dir - Vec3::Z).length() < 1e-5, "{:?}", s.lighting.light_dir);

    s.lighting.intensity = 2.0;
    click_light(&mut s, turn, "render.light.reset");
    assert_eq!(s.lighting, start.lighting);

    // A disabled Lighting group does not react.
    let mut off = start;
    off.lighting.enabled = false;
    click_light(&mut off, turn, "render.light.space");
    assert_eq!(off.lighting.space, LightSpace::Camera);
}

#[test]
fn light_ball_press_and_drag_pick_a_direction() {
    let ctx = Context::default();
    let rect = std::cell::Cell::new(Rect::NOTHING);
    let picked = std::cell::Cell::new(None);
    let mut f = |ui: &mut Ui| {
        let (resp, p) = light::light_ball(ui, Vec3::Z);
        rect.set(resp.rect);
        picked.set(p.or(picked.get()));
    };
    frame(&ctx, vec![], &mut f);
    let centre = rect.get().center();
    let right = centre + egui::vec2(100.0, 0.0);
    frame(&ctx, vec![Event::PointerMoved(centre)], &mut f);
    frame(&ctx, vec![btn(centre, true)], &mut f);
    assert!((picked.get().expect("press") - Vec3::Z).length() < 1e-5);
    frame(&ctx, vec![Event::PointerMoved(right)], &mut f);
    frame(&ctx, vec![btn(right, false)], &mut f);
    let p = picked.get().expect("no direction picked");
    assert!((p - Vec3::X).length() < 1e-5, "dragged off the right side: {p:?}");
}

#[test]
fn camera_panel_view_request() {
    let run = |ui: &mut Ui, s: &mut Option<ViewRequest>| {
        let mut cam = CameraState::default();
        if let Some(r) = camera_panel(ui, &mut cam).request {
            *s = Some(r);
        }
    };
    let (_, s) = scan_click(&None, &run, &|s| s.is_some()).expect("no view button");
    assert!(s.is_some());
}

#[test]
fn clip_panel_buttons() {
    let run = |ui: &mut Ui, s: &mut (ClipBox, ClipPlane, Option<ClipRequest>)| {
        let o = clip_panel(ui, &mut s.0, &mut s.1);
        if o.request.is_some() {
            s.2 = o.request;
        }
    };
    let init = (ClipBox::default(), ClipPlane { enabled: true, ..Default::default() }, None);
    let (_, s) = scan_click(&init, &run, &|s| s.2.is_some()).expect("From view button");
    assert_eq!(s.2, Some(ClipRequest::PlaneFromView));
    let (_, s) = scan_click(&init, &run, &|s| s.1.normal == Vec3::NEG_X).expect("-X preset");
    assert_eq!(s.1.normal, Vec3::NEG_X);
    // Flip is the only control that negates offset together with the normal.
    let init2 = (ClipBox::default(), ClipPlane { enabled: true, normal: Vec3::Z, offset: 0.25 }, None);
    let (_, s) = scan_click(&init2, &run, &|s| s.1.offset == -0.25 && s.1.normal == Vec3::NEG_Z).expect("flip");
    assert_eq!(s.1.normal, Vec3::NEG_Z);
    // Reset restores a cut box.
    let init3 = (ClipBox { min: Vec3::splat(0.2), max: Vec3::splat(0.7) }, ClipPlane::default(), None);
    let (_, s) = scan_click(&init3, &run, &|s| s.0.is_full()).expect("reset");
    assert!(s.0.is_full());
}

#[test]
fn load_options_checkbox_and_roi() {
    let st = stack();
    let run = |ui: &mut Ui, s: &mut LoadOptions| {
        load_options_panel(ui, s, Some(scan(&st)), &small_computer());
    };
    let (_, s) = scan_click(&LoadOptions::default(), &run, &|s| !s.preview).expect("preview checkbox");
    assert!(!s.preview);
    let (_, s) = scan_click(&LoadOptions::default(), &run, &|s| s.roi.is_some()).expect("roi checkbox");
    assert_eq!(s.roi, Some(Roi::full(st.dims())));
}

/// A card with 6 GB that holds sides of 2048 voxels, and 16 GB of memory.
fn small_computer() -> Limits {
    let gb = 1u64 << 30;
    let s = System {
        threads: 8,
        memory: Some(16 * gb),
        memory_free: Some(10 * gb),
        cards: vec![Card { kind: CardKind::Discrete, dedicated: Some(6 * gb), free: Some(5 * gb), side: 2048, sixteen_bit: true, ..Default::default() }],
        ..Default::default()
    };
    Limits::new(&s, recommend(&s, &Speeds::default(), 0).choices.load)
}

fn scan(st: &SliceStack) -> LoadScan {
    LoadScan { full: st.dims(), voxel: st.info.voxel, one_file: false }
}

#[test]
fn load_options_stop_at_the_hard_limits() {
    let mut st = stack();
    // 3000 x 3000 x 3000 voxels of 16 bit: only 1/3 and less go on this computer.
    st.files = (0..3000).map(|i| PathBuf::from(format!("scan_rec{i:04}.bmp"))).collect();
    let limits = small_computer();
    let run = |ui: &mut Ui, s: &mut LoadOptions| {
        load_options_panel(ui, s, Some(scan(&st)), &limits);
    };
    // The rows of the table choose their step, but not the row that does not fit.
    let small = LoadOptions { max_bytes: 1 << 30, ..limits.recommended.clone() };
    assert!(scan_click(&small, &run, &|s| s.decimation == Decimation::Fixed(3)).is_some(), "1/3 can be chosen");
    assert!(scan_click(&small, &run, &|s| s.decimation == Decimation::Fixed(1)).is_none(), "full resolution cannot be chosen");
    // Saved values above a limit are shown, and not changed without a click.
    let big = LoadOptions { max_dim: 16384, max_bytes: 500 << 30, threads: 200, preview_max_dim: 900, ..Default::default() };
    let mut s = big.clone();
    let ctx = Context::default();
    for _ in 0..3 {
        frame(&ctx, vec![], &mut |ui| run(ui, &mut s));
    }
    assert_eq!(s, big);
    let (_, s) = scan_click(&big, &run, &|s| *s == limits.recommended).expect("the button of the recommended values");
    assert_eq!(s.max_dim, 2048);
}

#[test]
fn timeline_actions_select_and_drag() {
    let anim0 = Animation { keyframes: vec![keyframe(0.0), keyframe(1.0), keyframe(2.0)], ..Default::default() };
    type S = (Animation, TimelineState, Option<TimelineAction>);
    let init: S = (anim0.clone(), TimelineState::default(), None);
    let run = |ui: &mut Ui, s: &mut S| {
        if let Some(a) = timeline_panel(ui, &mut s.0, &mut s.1) {
            s.2 = Some(a);
        }
    };
    let (_, s) = scan_click(&init, &run, &|s| s.2 == Some(TimelineAction::MakeTurntable)).expect("turntable button");
    assert_eq!(s.2, Some(TimelineAction::MakeTurntable));
    let (_, s) = scan_click(&init, &run, &|s| s.2 == Some(TimelineAction::AddKeyframe)).expect("add button");
    assert_eq!(s.2, Some(TimelineAction::AddKeyframe));
    let (_, s) = scan_click(&init, &run, &|s| s.2 == Some(TimelineAction::Clear)).expect("clear button");
    assert_eq!(s.2, Some(TimelineAction::Clear));

    // Click a marker: selects it and reports Goto.
    let (pos, s) = scan_click(&init, &run, &|s| s.2 == Some(TimelineAction::GotoKeyframe(1)) && s.1.selected == Some(1)).expect("marker click");
    assert!((s.1.time - 1.0).abs() < 1e-6);

    // Drag that marker far to the right: clamped to the next keyframe, order preserved.
    let ctx = Context::default();
    rvox_ui_help::force_folds(&ctx, Some(true));
    let mut st: S = init.clone();
    let mut f = |ui: &mut Ui| run(ui, &mut st);
    frame(&ctx, vec![], &mut f);
    frame(&ctx, vec![Event::PointerMoved(pos)], &mut f);
    frame(&ctx, vec![btn(pos, true)], &mut f);
    for dx in [20.0, 80.0, 200.0, 300.0] {
        frame(&ctx, vec![Event::PointerMoved(pos + egui::vec2(dx, 0.0))], &mut f);
    }
    frame(&ctx, vec![btn(pos + egui::vec2(300.0, 0.0), false)], &mut f);
    let t: Vec<f32> = st.0.keyframes.iter().map(|k| k.time).collect();
    assert_eq!(t, vec![0.0, 2.0, 2.0], "dragged marker should be clamped to its neighbour");
}

#[test]
fn timeline_scrub_moves_playhead() {
    type S = (Animation, TimelineState);
    let init: S = (Animation { keyframes: vec![keyframe(0.0), keyframe(4.0)], ..Default::default() }, TimelineState::default());
    let run = |ui: &mut Ui, s: &mut S| {
        timeline_panel(ui, &mut s.0, &mut s.1);
    };
    let (_, s) = scan_click(&init, &run, &|s| s.1.time > 1.0 && s.1.selected.is_none()).expect("scrub");
    assert!(s.1.time <= 4.0);
}

#[test]
fn timeline_playback_advances_and_stops() {
    let ctx = Context::default();
    let mut a = Animation { keyframes: vec![keyframe(0.0), keyframe(0.05)], ..Default::default() };
    let mut ts = TimelineState { playing: true, ..Default::default() };
    for i in 0..20 {
        let raw = RawInput { screen_rect: Some(SCREEN), time: Some(i as f64 * 0.02), ..Default::default() };
        let mut o = ctx.run_ui(raw, |ui| {
            timeline_panel(ui, &mut a, &mut ts);
        });
        o.textures_delta.clear();
    }
    assert!(!ts.playing);
    assert_eq!(ts.time, 0.05);
}

#[test]
fn slice_view_wheel_changes_index() {
    let ctx = Context::default();
    let mut idx = 5u32;
    let mut changed_any = false;
    let mut f = |ui: &mut Ui| {
        changed_any |= slice_view(ui, None, "XY", &mut idx, 20);
    };
    let pos = Pos2::new(100.0, 80.0);
    frame(&ctx, vec![], &mut f);
    frame(&ctx, vec![Event::PointerMoved(pos)], &mut f);
    for _ in 0..3 {
        frame(&ctx, vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, -1.0), modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel }], &mut f);
    }
    for _ in 0..5 {
        frame(&ctx, vec![], &mut f);
    }
    assert!(changed_any && idx > 5, "index {idx}");
}
