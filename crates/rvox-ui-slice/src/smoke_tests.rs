//! Headless egui frames with simulated input for both widgets.

use crate::*;
use egui::{Context, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect, TouchPhase, pos2, vec2};
use rvox_measure::{Kind, VoxelFrame};
use rvox_proc::Axis;

struct Harness {
    ctx: Context,
    time: f64,
    size: egui::Vec2,
}

impl Harness {
    fn new(w: f32, h: f32) -> Self {
        Self { ctx: Context::default(), time: 0.0, size: vec2(w, h) }
    }

    fn frame(&mut self, events: Vec<Event>, mut f: impl FnMut(&mut egui::Ui)) {
        self.time += 0.05;
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), events, ..Default::default() };
        let out = self.ctx.run_ui(raw, |ui| f(ui));
        out.drop_without_applying_deltas();
    }
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}
fn key(k: Key) -> Event {
    Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: Modifiers::NONE }
}
fn wheel(dy: f32, modifiers: Modifiers) -> Event {
    Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, dy), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers }
}

const IMG: [u32; 2] = [100, 100];

struct Fixture {
    h: Harness,
    viewer: SliceViewer,
    tex: Option<egui::TextureHandle>,
    list: MeasureList,
    tool: Tool,
    slice: SliceRef,
    count: u32,
    selected: Option<u32>,
    px: (f64, f64),
    finished: Vec<Draft>,
    last: SliceViewOutput,
    extras: SliceViewExtras,
    picks: Vec<SlicePoint>,
}

impl Fixture {
    fn new(w: f32, h: f32, with_tex: bool) -> Self {
        let h = Harness::new(w, h);
        let tex = with_tex.then(|| h.ctx.load_texture("t", egui::ColorImage::filled([IMG[0] as usize, IMG[1] as usize], egui::Color32::GRAY), SLICE_TEXTURE_OPTIONS));
        Self {
            h,
            viewer: SliceViewer::new(),
            tex,
            list: MeasureList::new(),
            tool: Tool::Pointer,
            slice: SliceRef { axis: Axis::Z, index: 5 },
            count: 10,
            selected: None,
            px: (1.0, 1.0),
            finished: vec![],
            last: SliceViewOutput::default(),
            extras: SliceViewExtras::default(),
            picks: vec![],
        }
    }

    fn run(&mut self, events: Vec<Event>) -> SliceViewOutput {
        let Self { h, viewer, tex, list, tool, slice, count, selected, px, extras, .. } = self;
        let mut out = SliceViewOutput::default();
        h.frame(events, |ui| {
            out = viewer.show_with(
                ui,
                SliceViewInput {
                    texture: tex.as_ref(),
                    slice: *slice,
                    image_size: IMG,
                    pixel_size_um: *px,
                    slice_count: *count,
                    tool: *tool,
                    measurements: list,
                    selected: *selected,
                    wand_preview: None,
                },
                extras.clone(),
            );
        });
        if let Some(p) = out.picked {
            self.picks.push(p);
        }
        if let Some(d) = out.finished.clone() {
            self.finished.push(d);
        }
        self.last = out.clone();
        out
    }

    /// Screen position of a slice point (after at least one frame).
    fn at(&self, u: f32, v: f32) -> Pos2 {
        self.viewer.to_screen(SlicePoint::new(u, v)).expect("shown")
    }

    fn click(&mut self, p: Pos2) {
        self.h.time += 1.0;
        self.run(vec![Event::PointerMoved(p)]);
        self.run(vec![press(p, true)]);
        self.run(vec![press(p, false)]);
        self.run(vec![]);
    }

    fn drag(&mut self, pts: &[Pos2]) {
        self.run(vec![Event::PointerMoved(pts[0])]);
        self.run(vec![press(pts[0], true)]);
        for p in &pts[1..] {
            self.run(vec![Event::PointerMoved(*p)]);
        }
        self.run(vec![press(*pts.last().unwrap(), false)]);
        self.run(vec![]);
    }
}

fn dummy(kind: Kind, closed: bool, slice: SliceRef, paths: Vec<Vec<SlicePoint>>) -> Measurement {
    let f = VoxelFrame { spacing_um: [2.0; 3], decimation: 1, roi_origin: [0; 3] };
    Measurement {
        id: 0,
        label: String::new(),
        kind,
        slice,
        paths,
        closed,
        length_um: Some(123.4),
        area_um2: closed.then_some(5000.0),
        pixels: Some(9),
        mean: Some(100.0),
        sd: Some(2.0),
        min: Some(1),
        max: Some(200),
        angle_deg: None,
        anchor: f.position(slice, SlicePoint::new(10.5, 10.5)),
        start: None,
        end: None,
    }
}

#[test]
fn empty_inputs_and_degenerate_rects_do_not_panic() {
    for (w, h) in [(0.0, 0.0), (1.0, 1.0), (500.0, 0.0), (500.0, 400.0)] {
        for with_tex in [false, true] {
            let mut f = Fixture::new(w, h, with_tex);
            for tool in Tool::ALL {
                f.tool = tool;
                for _ in 0..3 {
                    f.run(vec![]);
                }
                f.count = 0;
                f.run(vec![Event::PointerMoved(pos2(10.0, 10.0)), press(pos2(10.0, 10.0), true), press(pos2(10.0, 10.0), false)]);
                f.count = 10;
            }
        }
    }
    // Zero image size / NaN pixel size.
    let mut f = Fixture::new(300.0, 300.0, true);
    f.px = (f64::NAN, 0.0);
    f.run(vec![]);
    f.run(vec![wheel(1.0, Modifiers::NONE), Event::Zoom(f32::NAN)]);
}

#[test]
fn line_drag_gives_a_line_in_slice_coordinates() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.tool = Tool::Line;
    f.run(vec![]);
    let (a, b) = (f.at(20.0, 20.0), f.at(60.0, 50.0));
    f.drag(&[a, pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), b]);
    assert_eq!(f.finished.len(), 1);
    match &f.finished[0] {
        Draft::Line { a, b } => {
            assert!((a.u - 20.0).abs() < 0.5 && (a.v - 20.0).abs() < 0.5, "{a:?}");
            assert!((b.u - 60.0).abs() < 0.5 && (b.v - 50.0).abs() < 0.5, "{b:?}");
        }
        d => panic!("{d:?}"),
    }
    assert!(!f.viewer.has_draft());
}

#[test]
fn tiny_line_drags_are_ignored() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.tool = Tool::Line;
    f.run(vec![]);
    let a = f.at(20.0, 20.0);
    f.drag(&[a, a + vec2(1.0, 0.0)]);
    assert!(f.finished.is_empty());
}

#[test]
fn freehand_drag_gives_many_points() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.tool = Tool::Freehand;
    f.run(vec![]);
    let pts: Vec<Pos2> = (0..30).map(|i| f.at(10.0 + i as f32, 10.0 + (i as f32 * 0.3).sin() * 5.0 + 20.0)).collect();
    f.drag(&pts);
    assert_eq!(f.finished.len(), 1);
    match &f.finished[0] {
        Draft::Freehand { points } => assert!(points.len() >= 20, "{}", points.len()),
        d => panic!("{d:?}"),
    }
}

#[test]
fn polygon_by_three_clicks_and_a_double_click() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.tool = Tool::Polygon;
    f.run(vec![]);
    let (c1, c2, c3) = (f.at(20.0, 20.0), f.at(70.0, 20.0), f.at(70.0, 70.0));
    f.click(c1);
    f.click(c2);
    f.click(c3);
    assert!(f.viewer.has_draft() && f.finished.is_empty());
    // Double-click: two quick clicks at the same spot.
    f.h.time += 1.0;
    f.run(vec![Event::PointerMoved(c3)]);
    f.run(vec![press(c3, true)]);
    f.run(vec![press(c3, false)]);
    f.run(vec![press(c3, true)]);
    f.run(vec![press(c3, false)]);
    f.run(vec![]);
    assert_eq!(f.finished.len(), 1, "{:?}", f.finished);
    match &f.finished[0] {
        Draft::Polygon { points } => assert!(points.len() >= 3),
        d => panic!("{d:?}"),
    }
    assert!(!f.viewer.has_draft());
}

#[test]
fn polygon_closes_with_enter_or_the_first_corner_and_backspace_removes() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.tool = Tool::Polygon;
    f.run(vec![]);
    let (c1, c2, c3, c4) = (f.at(20.0, 20.0), f.at(70.0, 20.0), f.at(70.0, 70.0), f.at(20.0, 70.0));
    for c in [c1, c2, c3, c4] {
        f.click(c);
    }
    f.run(vec![key(Key::Backspace)]);
    f.run(vec![key(Key::Enter)]);
    match f.finished.as_slice() {
        [Draft::Polygon { points }] => assert_eq!(points.len(), 3),
        d => panic!("{d:?}"),
    }
    f.finished.clear();
    for c in [c1, c2, c3] {
        f.click(c);
    }
    f.click(c1 + vec2(2.0, 2.0)); // near the first corner
    assert_eq!(f.finished.len(), 1);
}

#[test]
fn escape_and_tool_or_slice_change_cancel_a_polygon() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.tool = Tool::Polygon;
    f.run(vec![]);
    let (c1, c2) = (f.at(20.0, 20.0), f.at(70.0, 20.0));
    f.click(c1);
    f.click(c2);
    assert!(f.viewer.has_draft());
    f.run(vec![key(Key::Escape)]);
    assert!(!f.viewer.has_draft());
    f.click(c1);
    assert!(f.viewer.has_draft());
    f.slice.index = 6;
    f.run(vec![]);
    assert!(!f.viewer.has_draft());
    f.click(c1);
    f.tool = Tool::Line;
    f.run(vec![]);
    assert!(!f.viewer.has_draft());
    f.click(c1);
    f.tool = Tool::Polygon;
    f.click(c1);
    f.viewer.cancel_draft();
    assert!(!f.viewer.has_draft());
    assert!(f.finished.is_empty());
}

#[test]
fn wand_click_gives_a_seed_and_outside_clicks_are_ignored() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.tool = Tool::Wand;
    f.run(vec![]);
    f.click(f.at(33.0, 44.0));
    match f.finished.as_slice() {
        [Draft::Wand { seed }] => assert!((seed.u - 33.0).abs() < 0.5 && (seed.v - 44.0).abs() < 0.5, "{seed:?}"),
        d => panic!("{d:?}"),
    }
    f.finished.clear();
    f.click(pos2(2.0, 2.0)); // outside the image
    assert!(f.finished.is_empty());
}

#[test]
fn pointer_click_selects_a_measurement_or_reports_blank() {
    let mut f = Fixture::new(500.0, 400.0, true);
    let s = f.slice;
    let id = f.list.push(dummy(Kind::Line, false, s, vec![vec![SlicePoint::new(10.0, 50.0), SlicePoint::new(90.0, 50.0)]]));
    f.run(vec![]);
    let p = f.at(50.0, 50.0);
    f.click(p);
    let mut got = None;
    let mut blank = false;
    // The output of the click frame is not the last one: re-click and watch every frame.
    f.h.time += 1.0;
    for ev in [vec![Event::PointerMoved(p)], vec![press(p, true)], vec![press(p, false)], vec![]] {
        let o = f.run(ev);
        got = got.or(o.clicked_measurement);
    }
    assert_eq!(got, Some(id));
    let q = f.at(50.0, 90.0);
    f.h.time += 1.0;
    for ev in [vec![Event::PointerMoved(q)], vec![press(q, true)], vec![press(q, false)], vec![]] {
        blank |= f.run(ev).clicked_blank;
    }
    assert!(blank);
    // Measurements on another slice are neither drawn nor hit.
    f.list.items[0].slice.index = 1;
    f.h.time += 1.0;
    let mut got = None;
    for ev in [vec![Event::PointerMoved(p)], vec![press(p, true)], vec![press(p, false)], vec![]] {
        got = got.or(f.run(ev).clicked_measurement);
    }
    assert_eq!(got, None);
}

#[test]
fn all_kinds_and_selection_render() {
    let mut f = Fixture::new(500.0, 400.0, true);
    let s = f.slice;
    let p = |u, v| SlicePoint::new(u, v);
    f.list.push(dummy(Kind::Line, false, s, vec![vec![p(1.0, 1.0), p(30.0, 30.0)]]));
    f.list.push(dummy(Kind::Freehand, false, s, vec![vec![p(1.0, 1.0), p(3.0, 9.0), p(30.0, 12.0)]]));
    f.list.push(dummy(Kind::Polygon, true, s, vec![vec![p(40.0, 40.0), p(80.0, 40.0), p(80.0, 80.0)]]));
    f.list.push(dummy(Kind::Wand, true, s, vec![vec![p(5.0, 5.0), p(9.0, 5.0), p(9.0, 9.0)], vec![]]));
    f.list.push(dummy(Kind::Line, false, s, vec![vec![], vec![p(f32::NAN, 1.0), p(2.0, 2.0)]]));
    f.selected = Some(3);
    f.px = (1.0, 2.5);
    f.run(vec![]);
    f.run(vec![]);
}

#[test]
fn wheel_reports_slice_delta_and_ctrl_wheel_zooms() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.run(vec![]);
    let c = f.at(50.0, 50.0);
    f.run(vec![Event::PointerMoved(c)]);
    assert_eq!(f.run(vec![wheel(-1.0, Modifiers::NONE)]).slice_delta, 1);
    assert_eq!(f.run(vec![wheel(2.0, Modifiers::NONE)]).slice_delta, -2);
    assert_eq!(f.run(vec![key(Key::PageDown)]).slice_delta, 1);
    assert_eq!(f.run(vec![key(Key::ArrowUp)]).slice_delta, -1);
    // Clamped at the ends.
    f.slice.index = 0;
    assert_eq!(f.run(vec![wheel(1.0, Modifiers::NONE)]).slice_delta, 0);
    f.slice.index = 9;
    assert_eq!(f.run(vec![wheel(-1.0, Modifiers::NONE)]).slice_delta, 0);
    // Ctrl + wheel zooms and does not step slices.
    let z0 = f.viewer.zoom().unwrap();
    let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
    let o = f.run(vec![wheel(1.0, ctrl)]);
    assert_eq!(o.slice_delta, 0);
    f.run(vec![]);
    assert!(f.viewer.zoom().unwrap() > z0, "{} vs {z0}", f.viewer.zoom().unwrap());
}

#[test]
fn zoom_keeps_the_point_under_the_cursor_and_double_click_fits() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.run(vec![]);
    let c = f.at(30.0, 40.0);
    f.run(vec![Event::PointerMoved(c)]);
    let z0 = f.viewer.zoom().unwrap();
    let o = f.run(vec![Event::Zoom(2.0)]);
    assert!(o.view_changed);
    assert!((f.viewer.zoom().unwrap() / z0 - 2.0).abs() < 1e-3);
    let c2 = f.at(30.0, 40.0);
    assert!((c2.x - c.x).abs() < 0.5 && (c2.y - c.y).abs() < 0.5);
    // Double-click with the Pointer tool fits again.
    f.h.time += 1.0;
    f.run(vec![press(c, true)]);
    f.run(vec![press(c, false)]);
    f.run(vec![press(c, true)]);
    f.run(vec![press(c, false)]);
    f.run(vec![]);
    assert!((f.viewer.zoom().unwrap() - z0).abs() < 1e-3);
    // fit() also works.
    f.run(vec![Event::Zoom(3.0)]);
    f.viewer.fit();
    f.run(vec![]);
    assert!((f.viewer.zoom().unwrap() - z0).abs() < 1e-3);
}

#[test]
fn hover_reports_slice_coordinates_only_over_the_image() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.run(vec![]);
    let p = f.at(25.0, 75.0);
    let o = f.run(vec![Event::PointerMoved(p)]);
    let h = o.hover.expect("hover");
    assert!((h.u - 25.0).abs() < 0.5 && (h.v - 75.0).abs() < 0.5);
    assert_eq!(f.run(vec![Event::PointerMoved(pos2(1.0, 1.0))]).hover, None);
}

// ---- panel ---------------------------------------------------------------

struct PanelFx {
    h: Harness,
    state: MeasurePanelState,
    tool: Tool,
    opts: MeasureOptions,
    list: MeasureList,
    selected: Option<u32>,
    groups: Vec<LabelSummary>,
}

impl PanelFx {
    fn new(w: f32, n: usize) -> Self {
        let mut list = MeasureList::new();
        let s = SliceRef { axis: Axis::Z, index: 3 };
        for _ in 0..n {
            list.push(dummy(Kind::Polygon, true, s, vec![vec![SlicePoint::new(1.0, 1.0)]]));
        }
        crate::panel::RECTS.with(|r| r.borrow_mut().clear());
        Self { h: Harness::new(w, 700.0), state: MeasurePanelState::default(), tool: Tool::Pointer, opts: MeasureOptions::default(), list, selected: None, groups: vec![] }
    }

    fn run(&mut self, events: Vec<Event>, hover: Option<&str>) -> Option<MeasureAction> {
        let Self { h, state, tool, opts, list, selected, groups } = self;
        let mut a = None;
        h.frame(events, |ui| {
            if let Some(x) = measure_panel_with(ui, state, tool, opts, list, *selected, hover, MeasurePanelExtras { groups }) {
                a = Some(x);
            }
        });
        a
    }

    fn click(&mut self, p: Pos2) -> Option<MeasureAction> {
        self.h.time += 1.0;
        self.run(vec![Event::PointerMoved(p)], None);
        let mut a = self.run(vec![press(p, true)], None);
        a = a.or(self.run(vec![press(p, false)], None));
        a.or(self.run(vec![], None))
    }

    /// Scan the panel with single clicks until `want` is returned; gives the position.
    fn find(&mut self, want: impl Fn(&Option<MeasureAction>) -> bool) -> Option<Pos2> {
        self.run(vec![], None);
        let mut y = 4.0;
        while y < 600.0 {
            let mut x = 4.0;
            while x < self.h.size.x - 2.0 {
                let p = pos2(x, y);
                let backup = (self.state.clone(), self.tool);
                let a = self.click(p);
                if want(&a) {
                    return Some(p);
                }
                self.state = backup.0;
                self.tool = backup.1;
                x += 9.0;
            }
            y += 9.0;
        }
        None
    }
}

#[test]
fn panel_runs_empty_populated_and_narrow() {
    for (w, n) in [(300.0, 0), (300.0, 4), (120.0, 3), (0.0, 2), (600.0, 12)] {
        let mut p = PanelFx::new(w, n);
        for t in Tool::ALL {
            p.tool = t;
            p.run(vec![], Some("value 123 at x 1.0 y 2.0 z 3.0"));
            p.run(vec![], None);
        }
    }
}

#[test]
fn panel_row_click_returns_select_and_double_click_goes_to() {
    let mut p = PanelFx::new(420.0, 3);
    let pos = p.find(|a| matches!(a, Some(MeasureAction::Select(Some(2))))).expect("row 2 clickable");
    assert_eq!(p.click(pos), Some(MeasureAction::Select(Some(2))));
    // Double click on the same cell.
    p.h.time += 1.0;
    p.run(vec![Event::PointerMoved(pos)], None);
    let mut got = None;
    for ev in [vec![press(pos, true)], vec![press(pos, false)], vec![press(pos, true)], vec![press(pos, false)], vec![]] {
        got = p.run(ev, None).or(got);
    }
    assert_eq!(got, Some(MeasureAction::GoTo(2)));
}

#[test]
fn panel_delete_returns_delete_and_clear_asks_first() {
    let mut p = PanelFx::new(420.0, 2);
    p.find(|a| matches!(a, Some(MeasureAction::Delete(1)))).expect("delete button");
    // Clear: the first click only asks, the second confirms.
    // Find the "Clear" button by scanning until the confirmation flag turns on.
    let mut p = PanelFx::new(420.0, 2);
    p.run(vec![], None);
    let mut clear_pos = None;
    'outer: for yi in 0..70 {
        for xi in 0..45 {
            let pos = pos2(4.0 + xi as f32 * 9.0, 4.0 + yi as f32 * 9.0);
            let saved = p.state.clone();
            p.click(pos);
            if p.state.confirm_clear {
                clear_pos = Some(pos);
                break 'outer;
            }
            p.state = saved;
        }
    }
    assert!(clear_pos.is_some(), "no Clear button found");
    // Now confirm: scan until Clear is returned.
    let confirmed = p.find(|a| matches!(a, Some(MeasureAction::Clear)));
    assert!(confirmed.is_some());
}

#[test]
fn panel_buttons_copy_and_export() {
    let mut p = PanelFx::new(420.0, 1);
    assert!(p.find(|a| matches!(a, Some(MeasureAction::CopyTable))).is_some());
    let mut p = PanelFx::new(420.0, 1);
    assert!(p.find(|a| matches!(a, Some(MeasureAction::ExportCsv))).is_some());
}

#[test]
fn panel_tool_buttons_change_the_tool() {
    let mut p = PanelFx::new(420.0, 0);
    p.run(vec![], None);
    let mut seen = std::collections::HashSet::new();
    let mut y = 4.0;
    while y < 80.0 {
        let mut x = 4.0;
        while x < 400.0 {
            p.click(pos2(x, y));
            seen.insert(p.tool);
            x += 9.0;
        }
        y += 9.0;
    }
    assert_eq!(seen.len(), 5, "{seen:?}");
}

fn cross(u: f32, v: f32) -> Option<Crosshair> {
    Some(Crosshair { u, v, vertical: egui::Color32::GREEN, horizontal: egui::Color32::RED })
}

#[test]
fn pointer_click_and_drag_report_the_slice_point() {
    let mut f = Fixture::new(500.0, 400.0, true);
    f.extras = SliceViewExtras { crosshair: cross(50.5, 50.5), accent: Some(egui::Color32::LIGHT_BLUE), ..Default::default() };
    f.run(vec![]);
    f.click(f.at(33.0, 44.0));
    assert!(!f.picks.is_empty());
    let p = f.picks[0];
    assert!((p.u - 33.0).abs() < 0.5 && (p.v - 44.0).abs() < 0.5, "{p:?}");
    f.picks.clear();
    let (a, b) = (f.at(20.0, 20.0), f.at(60.0, 50.0));
    f.drag(&[a, pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), b]);
    assert!(f.picks.len() >= 3, "{:?}", f.picks);
    let last = *f.picks.last().unwrap();
    assert!((last.u - 60.0).abs() < 0.5 && (last.v - 50.0).abs() < 0.5, "{last:?}");
    // Dragging outside the image clamps to its edge.
    f.picks.clear();
    f.drag(&[a, pos2(5000.0, 5000.0)]);
    let last = *f.picks.last().unwrap();
    assert_eq!((last.u, last.v), (100.0, 100.0));
    // After the release nothing more is reported.
    f.picks.clear();
    f.run(vec![Event::PointerMoved(a)]);
    assert!(f.picks.is_empty());
    assert!(f.finished.is_empty());
}

#[test]
fn pointer_press_on_a_measurement_selects_instead_of_picking() {
    let mut f = Fixture::new(500.0, 400.0, true);
    let s = f.slice;
    f.list.push(dummy(Kind::Line, false, s, vec![vec![SlicePoint::new(10.0, 50.0), SlicePoint::new(90.0, 50.0)]]));
    f.run(vec![]);
    f.click(f.at(50.0, 50.0));
    assert!(f.picks.is_empty());
    // A press outside the image does not start a pick either.
    f.click(pos2(3.0, 3.0));
    assert!(f.picks.is_empty());
}

#[test]
fn drawing_tools_never_report_a_picked_point() {
    for tool in [Tool::Line, Tool::Freehand, Tool::Polygon, Tool::Wand] {
        let mut f = Fixture::new(500.0, 400.0, true);
        f.tool = tool;
        f.run(vec![]);
        let (a, b) = (f.at(20.0, 20.0), f.at(60.0, 50.0));
        f.click(a);
        f.drag(&[a, pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), b]);
        assert!(f.picks.is_empty(), "{tool:?}: {:?}", f.picks);
    }
}

#[test]
fn bad_crosshair_positions_do_not_panic() {
    let mut f = Fixture::new(500.0, 400.0, true);
    for (u, v) in [(f32::NAN, f32::NAN), (-10.0, 1e9), (f32::INFINITY, 5.0), (0.0, 100.0), (50.0, f32::NEG_INFINITY)] {
        f.extras = SliceViewExtras { crosshair: cross(u, v), accent: None, ..Default::default() };
        f.run(vec![]);
        f.run(vec![wheel(1.0, Modifiers::NONE)]);
    }
    let mut g = Fixture::new(0.0, 0.0, true);
    g.extras = SliceViewExtras { crosshair: cross(1.0, 1.0), accent: None, ..Default::default() };
    g.run(vec![]);
}

// ---- shared labels in the panel -----------------------------------------------

fn text(t: &str) -> Event {
    Event::Text(t.to_string())
}

fn summaries(list: &MeasureList) -> Vec<LabelSummary> {
    let mut v: Vec<LabelSummary> = list
        .labels()
        .into_iter()
        .map(|l| LabelSummary {
            color: list.label_color(&l),
            ids: list.ids_with_label(&l),
            total_length_um: Some(1500.0),
            total_area_um2: Some(2.5e6),
            pixels: 10,
            mean: Some(100.0),
            volume_um3: Some(3.0e9),
            volume_axis: Some(rvox_proc::Axis::Z),
            volume_slices: 4,
            label: l,
        })
        .collect();
    let none: Vec<u32> = list.items.iter().filter(|m| m.label.is_empty()).map(|m| m.id).collect();
    if !none.is_empty() {
        v.push(LabelSummary {
            label: String::new(),
            color: None,
            ids: none,
            total_length_um: None,
            total_area_um2: None,
            pixels: 0,
            mean: None,
            volume_um3: None,
            volume_axis: None,
            volume_slices: 0,
        });
    }
    v
}

impl PanelFx {
    fn rect(&self, name: &str) -> Rect {
        crate::panel::RECTS.with(|r| r.borrow().get(name).copied()).unwrap_or_else(|| panic!("widget {name} was not drawn"))
    }
    fn has(&self, name: &str) -> bool {
        crate::panel::RECTS.with(|r| r.borrow().contains_key(name))
    }
    /// Run a frame and collect its action.
    fn frame_actions(&mut self, events: Vec<Event>, out: &mut Vec<MeasureAction>) {
        if let Some(a) = self.run(events, None) {
            out.push(a);
        }
    }
    /// Click the centre of widget `name`, returning every action of the click frames.
    fn click_on(&mut self, name: &str) -> Vec<MeasureAction> {
        let p = self.rect(name).center();
        let mut out = vec![];
        self.h.time += 1.0;
        for ev in [vec![Event::PointerMoved(p)], vec![press(p, true)], vec![press(p, false)], vec![], vec![]] {
            self.frame_actions(ev, &mut out);
        }
        out
    }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.run(vec![], None);
        }
    }
    fn send(&mut self, events: Vec<Event>) -> Vec<MeasureAction> {
        let mut out = vec![];
        self.frame_actions(events, &mut out);
        self.frame_actions(vec![], &mut out);
        out
    }
    fn label(&mut self, id: u32, label: &str) {
        self.list.set_label(id, label);
    }
}

fn renames(a: &[MeasureAction]) -> Vec<&MeasureAction> {
    a.iter().filter(|a| matches!(a, MeasureAction::Rename(..))).collect()
}

/// Focus the label field of measurement `id`; the panel then shows its popup.
fn focus_field(p: &mut PanelFx, id: u32) {
    p.run(vec![], None);
    let acts = p.click_on(&format!("label_field:{id}"));
    assert!(acts.contains(&MeasureAction::Select(Some(id))), "{acts:?} {:?} {:?}", p.rect(&format!("label_field:{id}")), p.state.edits);
}

#[test]
fn typing_in_a_label_reports_only_on_enter() {
    let mut p = PanelFx::new(500.0, 2);
    focus_field(&mut p, 1);
    assert!(p.send(vec![text("Fib")]).is_empty());
    assert!(p.send(vec![text("re")]).is_empty());
    let a = p.send(vec![key(Key::Enter)]);
    assert_eq!(renames(&a), [&MeasureAction::Rename(1, "Fibre".into())], "{a:?}");
    // The edit is over: nothing more is reported.
    assert!(p.send(vec![]).is_empty());
    assert!(p.state.edits.is_empty());
}

#[test]
fn escape_restores_the_label_and_reports_nothing() {
    let mut p = PanelFx::new(500.0, 2);
    p.label(1, "Pore");
    focus_field(&mut p, 1);
    assert!(p.send(vec![text("xx")]).is_empty());
    let a = p.send(vec![key(Key::Escape)]);
    assert!(a.is_empty(), "{a:?}");
    assert!(p.send(vec![]).is_empty());
    assert!(p.state.edits.is_empty());
    // Clicking elsewhere afterwards reports nothing either.
    assert!(p.send(vec![Event::PointerMoved(pos2(5.0, 690.0)), press(pos2(5.0, 690.0), true), press(pos2(5.0, 690.0), false)]).is_empty());
}

#[test]
fn losing_focus_commits_and_unchanged_text_does_not() {
    let mut p = PanelFx::new(500.0, 2);
    focus_field(&mut p, 1);
    p.send(vec![text("Rim")]);
    let click = |p: &mut PanelFx| {
        let mut out = vec![];
        let q = pos2(5.0, 690.0);
        for ev in [vec![Event::PointerMoved(q)], vec![press(q, true)], vec![press(q, false)], vec![], vec![]] {
            p.frame_actions(ev, &mut out);
        }
        out
    };
    let a = click(&mut p);
    assert_eq!(renames(&a), [&MeasureAction::Rename(1, "Rim".into())], "{a:?}");
    // Focus and leave again without typing.
    p.label(1, "Rim");
    focus_field(&mut p, 1);
    let a = click(&mut p);
    assert!(renames(&a).is_empty(), "{a:?}");
}

#[test]
fn suggestions_list_existing_labels_and_a_click_commits() {
    let mut p = PanelFx::new(500.0, 3);
    p.label(1, "Fibre");
    p.label(2, "Pore");
    focus_field(&mut p, 3);
    p.frames(2);
    assert!(p.has("suggest:0") && p.has("suggest:1"));
    // Typing filters the list.
    p.send(vec![text("po")]);
    p.frames(1);
    assert!(p.has("suggest:0"));
    let first = p.rect("suggest:0");
    assert!(first.height() > 0.0);
    let a = p.click_on("suggest:0");
    assert_eq!(renames(&a), [&MeasureAction::Rename(3, "Pore".into())], "{a:?}");
    assert!(p.state.edits.is_empty());
}

#[test]
fn arrow_keys_and_enter_pick_a_suggestion() {
    let mut p = PanelFx::new(500.0, 3);
    p.label(1, "Fibre");
    p.label(2, "Pore");
    focus_field(&mut p, 3);
    p.frames(2);
    assert!(p.send(vec![key(Key::ArrowDown)]).is_empty());
    assert!(p.send(vec![key(Key::ArrowDown)]).is_empty());
    assert!(p.send(vec![key(Key::ArrowUp)]).is_empty());
    let a = p.send(vec![key(Key::ArrowDown)]);
    assert!(a.is_empty());
    let a = p.send(vec![key(Key::Enter)]);
    assert_eq!(renames(&a), [&MeasureAction::Rename(3, "Pore".into())], "{a:?}");
}

#[test]
fn by_label_view_renders_everywhere_without_panicking() {
    for width in [0.0, 1.0, 60.0, 150.0, 300.0, 700.0] {
        for n in [0usize, 1, 6] {
            for with_sum in [false, true] {
                let mut p = PanelFx::new(width, n);
                for id in 1..=n as u32 {
                    if id % 3 != 0 {
                        p.label(id, &format!("part {}", id % 3));
                    }
                }
                if n == 6 {
                    p.label(5, "tr\u{e9}s long \u{65e5}\u{672c}\u{8a9e} ".repeat(3).trim());
                }
                p.state.view = ListView::ByLabel;
                for _ in 0..3 {
                    if with_sum {
                        p.groups = summaries(&p.list);
                    }
                    p.run(vec![], Some("hover"));
                }
            }
        }
    }
}

fn two_groups() -> PanelFx {
    let mut p = PanelFx::new(700.0, 4);
    p.label(1, "alpha");
    p.label(2, "beta");
    p.label(3, "alpha");
    p.state.view = ListView::ByLabel;
    p.groups = summaries(&p.list);
    p.frames(2);
    p
}

#[test]
fn group_header_shows_counts_totals_and_unlabelled_last() {
    let mut p = two_groups();
    assert!(p.has("group_title:alpha") && p.has("group_title:beta") && p.has("group_title:"));
    assert!(p.rect("group_title:alpha").min.y < p.rect("group_title:beta").min.y);
    assert!(p.rect("group_title:beta").min.y < p.rect("group_title:").min.y);
    assert!(!p.has("group_rename:"), "no actions for the unlabelled group");
    let a = p.click_on("group_title:alpha");
    assert_eq!(a, [MeasureAction::SelectLabel("alpha".into())]);
    assert!(p.click_on("group_title:").is_empty());
    p.click_on("copy_groups");
}

#[test]
fn group_summary_buttons_report() {
    let mut p = two_groups();
    assert_eq!(p.click_on("copy_groups"), [MeasureAction::CopyGroups]);
    assert_eq!(p.click_on("export_groups"), [MeasureAction::ExportGroupsCsv]);
    // Not offered in the flat view.
    p.state.view = ListView::All;
    p.frames(2);
    crate::panel::RECTS.with(|r| r.borrow_mut().remove("copy_groups"));
    p.frames(2);
    assert!(!p.has("copy_groups"));
}

#[test]
fn merge_into_menu_reports_merge_labels() {
    let mut p = two_groups();
    p.click_on("group_merge_into:alpha");
    p.frames(2);
    assert!(p.has("merge_item:beta") && !p.has("merge_item:alpha"));
    let a = p.click_on("merge_item:beta");
    assert_eq!(a, [MeasureAction::MergeLabels { from: vec!["alpha".into()], into: "beta".into() }]);
}

#[test]
fn ticking_two_groups_offers_one_multi_merge() {
    let mut p = two_groups();
    assert!(!p.has("multi_merge"));
    p.click_on("group_tick:alpha");
    p.frames(2);
    assert!(!p.has("multi_merge"), "one tick is not enough");
    p.click_on("group_tick:beta");
    p.frames(2);
    assert_eq!(p.state.ticked.len(), 2);
    let a = p.click_on("multi_merge");
    assert_eq!(a, [MeasureAction::MergeLabels { from: vec!["alpha".into(), "beta".into()], into: "alpha".into() }]);
    assert!(p.state.ticked.is_empty());
}

#[test]
fn ticks_disappear_with_their_labels() {
    let mut p = two_groups();
    p.click_on("group_tick:alpha");
    p.click_on("group_tick:beta");
    assert_eq!(p.state.ticked.len(), 2);
    p.list.set_label(2, "");
    p.groups = summaries(&p.list);
    p.frames(2);
    assert_eq!(p.state.ticked, ["alpha"]);
}

#[test]
fn group_rename_reports_rename_label_and_confirms_merges() {
    let mut p = two_groups();
    p.click_on("group_rename:alpha");
    p.frames(2);
    assert!(p.has("group_rename_field"));
    assert!(p.send(vec![text("2")]).is_empty());
    let a = p.send(vec![key(Key::Enter)]);
    // The old name is selected when the field opens, so typing replaces it.
    assert_eq!(a, [MeasureAction::RenameLabel { from: "alpha".into(), to: "2".into() }]);
    assert!(p.state.group_rename.is_none());

    // Esc cancels.
    let mut p = two_groups();
    p.click_on("group_rename:alpha");
    p.frames(2);
    p.send(vec![text("zz")]);
    let a = p.send(vec![key(Key::Escape)]);
    assert!(a.is_empty(), "{a:?}");
    assert!(p.state.group_rename.is_none());

    // Renaming onto an existing label asks first.
    let mut p = two_groups();
    p.click_on("group_rename:alpha");
    p.frames(2);
    p.send(vec![key(Key::Backspace), key(Key::Backspace), key(Key::Backspace), key(Key::Backspace), key(Key::Backspace)]);
    let a = p.send(vec![text("beta"), key(Key::Enter)]);
    assert!(a.is_empty(), "{a:?}");
    assert_eq!(p.state.merge_confirm, Some(("alpha".into(), "beta".into())));
    let a = p.click_on("merge_confirm_ok");
    assert_eq!(a, [MeasureAction::RenameLabel { from: "alpha".into(), to: "beta".into() }]);
}

#[test]
fn viewer_draws_labelled_and_unlabelled_measurements_in_label_colours() {
    let mut f = Fixture::new(500.0, 400.0, true);
    let s = f.slice;
    let p = |u, v| SlicePoint::new(u, v);
    let a = f.list.push(dummy(Kind::Line, false, s, vec![vec![p(1.0, 1.0), p(30.0, 30.0)]]));
    let b = f.list.push(dummy(Kind::Polygon, true, s, vec![vec![p(40.0, 40.0), p(80.0, 40.0), p(80.0, 80.0)]]));
    let c = f.list.push(dummy(Kind::Wand, true, s, vec![vec![p(5.0, 5.0), p(9.0, 5.0), p(9.0, 9.0)]]));
    f.list.set_label(b, "fibre");
    f.list.set_label(c, "fibre");
    f.selected = Some(b);
    f.run(vec![]);
    f.run(vec![]);
    let fallback = kind_color(Kind::Line);
    assert_eq!(measurement_color(&f.list, f.list.get(a).unwrap(), fallback), fallback);
    assert_eq!(measurement_color(&f.list, f.list.get(b).unwrap(), fallback), label_color32(0));
    assert_eq!(measurement_color(&f.list, f.list.get(c).unwrap(), fallback), label_color32(0));
}

// ---- overlay and brush ----------------------------------------------------------

/// What one frame of a brush test gives the viewer besides the fixture.
struct Painting {
    brush: Option<Brush>,
    below: Option<(egui::TextureHandle, f32)>,
    above: Option<(egui::TextureHandle, f32)>,
    events: Vec<BrushEvent>,
    radius_delta: i32,
    wipe: Option<f32>,
}

impl Painting {
    fn with_brush(radius: f32) -> Self {
        Self { brush: Some(Brush { radius, erase: false }), below: None, above: None, events: vec![], radius_delta: 0, wipe: None }
    }

    fn run(&mut self, f: &mut Fixture, events: Vec<Event>) -> SliceViewOutput {
        let Fixture { h, viewer, tex, list, tool, slice, count, selected, px, extras, finished, picks, .. } = f;
        let layer = |l: &Option<(egui::TextureHandle, f32)>| l.clone();
        let wipe = self.wipe;
        let (below, above) = (layer(&self.below), layer(&self.above));
        let brush = self.brush;
        let mut out = SliceViewOutput::default();
        h.frame(events, |ui| {
            let input = SliceViewInput {
                texture: tex.as_ref(),
                slice: *slice,
                image_size: IMG,
                pixel_size_um: *px,
                slice_count: *count,
                tool: *tool,
                measurements: list,
                selected: *selected,
                wand_preview: None,
            };
            let paint = SlicePaint {
                below: below.as_ref().map(|(t, o)| OverlayLayer { texture: t, opacity: *o }),
                marks: None,
                above: above.as_ref().map(|(t, o)| OverlayLayer { texture: t, opacity: *o }),
                brush,
                wipe,
                note: None,
            };
            out = viewer.show_painted(ui, input, extras.clone(), paint);
        });
        self.events.extend(out.brush_events.clone());
        self.radius_delta += out.brush_radius_delta;
        finished.extend(out.finished.clone());
        picks.extend(out.picked);
        assert!(out.clicked_measurement.is_none() || brush.is_none());
        assert!(!out.clicked_blank || brush.is_none());
        out
    }

    /// Press at the first point, move through the others, release at the last one.
    fn drag(&mut self, f: &mut Fixture, pts: &[Pos2]) {
        self.run(f, vec![Event::PointerMoved(pts[0])]);
        self.run(f, vec![press(pts[0], true)]);
        for p in &pts[1..] {
            self.run(f, vec![Event::PointerMoved(*p)]);
        }
        self.run(f, vec![press(*pts.last().unwrap(), false)]);
        self.run(f, vec![]);
    }
}

fn brush_fixture(radius: f32) -> (Fixture, Painting) {
    let mut f = Fixture::new(500.0, 400.0, true);
    let mut p = Painting::with_brush(radius);
    p.run(&mut f, vec![]);
    (f, p)
}

fn near(a: SlicePoint, u: f32, v: f32) -> bool {
    (a.u - u).abs() < 0.01 && (a.v - v).abs() < 0.01
}

#[test]
fn a_stroke_gives_begin_moves_and_end() {
    let (mut f, mut p) = brush_fixture(20.0);
    let pts = [f.at(20.0, 20.0), f.at(25.0, 20.0), f.at(30.0, 24.0), f.at(30.0, 30.0)];
    p.run(&mut f, vec![Event::PointerMoved(pts[0])]);
    assert!(p.events.is_empty(), "moving without the button paints nothing");
    assert_eq!(p.run(&mut f, vec![press(pts[0], true)]).brush_events.len(), 1);
    assert!(f.viewer.is_painting());
    let targets = [(25.0, 20.0), (30.0, 24.0), (30.0, 30.0)];
    for (q, (u, v)) in pts[1..].iter().zip(targets) {
        let o = p.run(&mut f, vec![Event::PointerMoved(*q)]);
        match o.brush_events.as_slice() {
            // Radius 20: these short moves need no points in between.
            [BrushEvent::Move(m)] => assert!(m.len() == 1 && near(m[0], u, v), "{m:?}"),
            e => panic!("{e:?}"),
        }
    }
    assert_eq!(p.run(&mut f, vec![press(pts[3], false)]).brush_events, [BrushEvent::End]);
    assert!(!f.viewer.is_painting());
    assert!(matches!(&p.events[0], BrushEvent::Begin(s) if near(*s, 20.0, 20.0)), "{:?}", p.events);
    assert_eq!(p.events.len(), 5);
    // Nothing after the release.
    p.events.clear();
    p.run(&mut f, vec![Event::PointerMoved(pts[0])]);
    p.run(&mut f, vec![]);
    assert!(p.events.is_empty(), "{:?}", p.events);
}

#[test]
fn resetting_a_brush_gesture_requires_a_new_press() {
    let (mut f, mut p) = brush_fixture(20.0);
    let from = f.at(20.0, 20.0);
    let to = f.at(24.0, 20.0);
    p.run(&mut f, vec![Event::PointerMoved(from)]);
    assert!(matches!(p.run(&mut f, vec![press(from, true)]).brush_events.as_slice(), [BrushEvent::Begin(_)]));

    f.viewer.reset_brush_gesture();
    assert!(p.run(&mut f, vec![Event::PointerMoved(to)]).brush_events.is_empty());
    assert!(p.run(&mut f, vec![press(to, false)]).brush_events.is_empty());
    assert!(matches!(p.run(&mut f, vec![press(to, true)]).brush_events.as_slice(), [BrushEvent::Begin(_)]));
}

#[test]
fn a_fast_move_is_split_and_a_whole_click_fits_in_one_frame() {
    let (mut f, mut p) = brush_fixture(4.0);
    let (a, b) = (f.at(10.0, 10.0), f.at(50.0, 40.0));
    p.run(&mut f, vec![Event::PointerMoved(a)]);
    let o = p.run(&mut f, vec![press(a, true), Event::PointerMoved(b), press(b, false)]);
    let [BrushEvent::Begin(first), BrushEvent::Move(moves), BrushEvent::End] = o.brush_events.as_slice() else {
        panic!("{:?}", o.brush_events)
    };
    let mut last = *first;
    for q in moves {
        let gap = (q.u - last.u).hypot(q.v - last.v);
        assert!(gap <= 2.01, "{gap}");
        last = *q;
    }
    assert!(near(last, 50.0, 40.0), "{last:?}");
    // Several movements between two frames are all kept, in one Move.
    p.events.clear();
    p.run(&mut f, vec![press(a, true)]);
    let (c, d) = (f.at(11.0, 10.0), f.at(11.0, 11.0));
    let o = p.run(&mut f, vec![Event::PointerMoved(c), Event::PointerMoved(d)]);
    let [BrushEvent::Move(m)] = o.brush_events.as_slice() else { panic!("{:?}", o.brush_events) };
    assert!(m.len() == 2 && near(m[0], 11.0, 10.0) && near(m[1], 11.0, 11.0), "{m:?}");
}

#[test]
fn a_stroke_leaving_the_image_is_clamped_and_ends_outside() {
    let (mut f, mut p) = brush_fixture(6.0);
    let a = f.at(90.0, 50.0);
    p.drag(&mut f, &[a, pos2(5000.0, a.y), pos2(-300.0, -300.0), pos2(-300.0, 5000.0)]);
    assert!(matches!(p.events.first(), Some(BrushEvent::Begin(_))));
    assert_eq!(p.events.last(), Some(&BrushEvent::End));
    let all: Vec<SlicePoint> = p.events.iter().flat_map(|e| if let BrushEvent::Move(m) = e { m.clone() } else { vec![] }).collect();
    assert!(all.iter().all(|q| q.u >= 0.0 && q.v >= 0.0 && q.u < 100.0 && q.v < 100.0), "{all:?}");
    assert!(all.iter().any(|q| q.u > 99.9), "right border");
    let last = all.last().unwrap();
    assert!(last.u == 0.0 && last.v > 99.9, "{last:?}");
    assert_eq!(p.events.iter().filter(|e| **e == BrushEvent::End).count(), 1);
    // A press beside the image starts nothing.
    p.events.clear();
    p.drag(&mut f, &[pos2(3.0, 200.0), a]);
    assert!(p.events.is_empty(), "{:?}", p.events);
}

#[test]
fn a_brush_rests_the_measuring_tools() {
    for tool in Tool::ALL {
        let (mut f, mut p) = brush_fixture(3.0);
        let s = f.slice;
        f.list.push(dummy(Kind::Line, false, s, vec![vec![SlicePoint::new(10.0, 20.0), SlicePoint::new(90.0, 20.0)]]));
        f.tool = tool;
        p.run(&mut f, vec![]);
        let (a, b) = (f.at(20.0, 20.0), f.at(60.0, 50.0));
        p.drag(&mut f, &[a, b]); // press on a measurement: still paints
        for _ in 0..2 {
            f.h.time += 1.0;
            p.drag(&mut f, &[b]); // clicks, for the polygon and the wand
        }
        p.run(&mut f, vec![key(Key::Enter)]);
        assert!(!f.viewer.has_draft() && f.finished.is_empty() && f.picks.is_empty(), "{tool:?}");
        assert_eq!(p.events.iter().filter(|e| matches!(e, BrushEvent::Begin(_))).count(), 3, "{tool:?}");
        assert_eq!(p.events.iter().filter(|e| **e == BrushEvent::End).count(), 3, "{tool:?}");
    }
    // A shape half drawn is dropped when the brush comes.
    let mut f = Fixture::new(500.0, 400.0, true);
    f.tool = Tool::Polygon;
    f.run(vec![]);
    f.click(f.at(20.0, 20.0));
    assert!(f.viewer.has_draft());
    let mut p = Painting::with_brush(3.0);
    p.run(&mut f, vec![]);
    assert!(!f.viewer.has_draft());
}

#[test]
fn without_a_brush_there_are_no_events_and_a_line_can_be_drawn() {
    let mut f = Fixture::new(500.0, 400.0, true);
    let mut p = Painting::with_brush(3.0);
    p.brush = None;
    f.tool = Tool::Line;
    p.run(&mut f, vec![]);
    let (a, b) = (f.at(20.0, 20.0), f.at(60.0, 50.0));
    p.drag(&mut f, &[a, b]);
    let o = p.run(&mut f, vec![Event::PointerMoved(a), key(Key::Num3), wheel(-1.0, Modifiers::SHIFT)]);
    assert!(p.events.is_empty() && p.radius_delta == 0 && o.class_key.is_none());
    assert_eq!(o.slice_delta, 1, "Shift + wheel steps slices as before");
    assert_eq!(f.finished.len(), 1);
    assert!(matches!(f.finished[0], Draft::Line { .. }));
}

#[test]
fn slice_change_or_taking_the_brush_away_ends_the_stroke() {
    let (mut f, mut p) = brush_fixture(3.0);
    let (a, b) = (f.at(20.0, 20.0), f.at(60.0, 50.0));
    p.run(&mut f, vec![Event::PointerMoved(a)]);
    p.run(&mut f, vec![press(a, true)]);
    f.slice.index = 6;
    let o = p.run(&mut f, vec![Event::PointerMoved(b)]);
    assert_eq!(o.brush_events, [BrushEvent::End]);
    assert!(p.run(&mut f, vec![Event::PointerMoved(a)]).brush_events.is_empty(), "the button is still down: no new stroke");
    p.run(&mut f, vec![press(a, false)]);
    p.run(&mut f, vec![press(a, true)]);
    assert!(f.viewer.is_painting());
    p.brush = None;
    assert_eq!(p.run(&mut f, vec![]).brush_events, [BrushEvent::End]);
    // No texture any more: the stroke ends too.
    p.run(&mut f, vec![press(a, false)]);
    p.brush = Some(Brush { radius: 3.0, erase: true });
    p.run(&mut f, vec![press(a, true)]);
    f.tex = None;
    assert_eq!(p.run(&mut f, vec![]).brush_events, [BrushEvent::End]);
    assert_eq!(p.events.iter().filter(|e| matches!(e, BrushEvent::Begin(_))).count(), p.events.iter().filter(|e| **e == BrushEvent::End).count());
}

#[test]
fn navigation_works_with_a_brush_and_shift_wheel_asks_for_a_radius() {
    let (mut f, mut p) = brush_fixture(5.0);
    let c = f.at(50.0, 50.0);
    p.run(&mut f, vec![Event::PointerMoved(c)]);
    assert_eq!(p.run(&mut f, vec![wheel(-1.0, Modifiers::NONE)]).slice_delta, 1);
    assert_eq!(p.run(&mut f, vec![key(Key::ArrowUp)]).slice_delta, -1);
    let o = p.run(&mut f, vec![wheel(2.0, Modifiers::SHIFT)]);
    assert_eq!((o.brush_radius_delta, o.slice_delta), (2, 0));
    let sideways = Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(-1.0, 0.0), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers: Modifiers::SHIFT };
    assert_eq!(p.run(&mut f, vec![sideways]).brush_radius_delta, -1);
    // Ctrl + wheel zooms; a double-click paints twice and does not fit the image again.
    let z0 = f.viewer.zoom().unwrap();
    p.run(&mut f, vec![Event::Zoom(2.0)]);
    p.drag(&mut f, &[c]);
    p.drag(&mut f, &[c]);
    assert!((f.viewer.zoom().unwrap() / z0 - 2.0).abs() < 1e-3);
    // Middle drag pans, also without painting.
    p.events.clear();
    let before = f.at(50.0, 50.0);
    let middle = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Middle, pressed, modifiers: Modifiers::NONE };
    p.run(&mut f, vec![middle(c, true)]);
    for k in 1..4 {
        p.run(&mut f, vec![Event::PointerMoved(c + vec2(15.0 * k as f32, 0.0))]);
    }
    p.run(&mut f, vec![middle(c + vec2(45.0, 0.0), false)]);
    assert!(f.at(50.0, 50.0).x > before.x + 20.0);
    assert!(p.events.is_empty(), "{:?}", p.events);
    // The zoomed and panned view still maps to the right slice pixels.
    f.h.time += 1.0;
    let q = f.at(48.0, 52.0);
    p.drag(&mut f, &[q]);
    assert!(matches!(&p.events[0], BrushEvent::Begin(s) if near(*s, 48.0, 52.0)), "{:?}", p.events);
}

#[test]
fn number_keys_over_the_image_give_the_class() {
    let (mut f, mut p) = brush_fixture(5.0);
    let c = f.at(50.0, 50.0);
    p.run(&mut f, vec![Event::PointerMoved(c)]);
    assert_eq!(p.run(&mut f, vec![key(Key::Num1)]).class_key, Some(1));
    assert_eq!(p.run(&mut f, vec![key(Key::Num9)]).class_key, Some(9));
    assert_eq!(p.run(&mut f, vec![key(Key::Num0)]).class_key, None);
    let ctrl = Event::Key { key: Key::Num2, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers { ctrl: true, command: true, ..Default::default() } };
    assert_eq!(p.run(&mut f, vec![ctrl]).class_key, None);
    p.run(&mut f, vec![Event::PointerMoved(pos2(2.0, 2.0))]);
    assert_eq!(p.run(&mut f, vec![key(Key::Num4)]).class_key, None);
}

#[test]
fn three_panes_report_only_their_own_strokes() {
    let mut h = Harness::new(900.0, 300.0);
    let tex = h.ctx.load_texture("t", egui::ColorImage::filled([100, 100], egui::Color32::GRAY), SLICE_TEXTURE_OPTIONS);
    let top = h.ctx.load_texture("o", overlay_image(&[1; 10_000], [100, 100], &[[255, 0, 0, 255]]), SLICE_TEXTURE_OPTIONS);
    let mut viewers: [SliceViewer; 3] = std::array::from_fn(|_| SliceViewer::new());
    let list = MeasureList::new();
    let run = |h: &mut Harness, viewers: &mut [SliceViewer; 3], events: Vec<Event>| {
        let mut got: [Vec<BrushEvent>; 3] = Default::default();
        h.frame(events, |ui| {
            for (i, axis) in [Axis::Z, Axis::Y, Axis::X].into_iter().enumerate() {
                let r = Rect::from_min_size(pos2(300.0 * i as f32, 0.0), vec2(300.0, 300.0));
                let input = SliceViewInput {
                    texture: Some(&tex),
                    slice: SliceRef { axis, index: 1 },
                    image_size: IMG,
                    pixel_size_um: (1.0, 1.0),
                    slice_count: 4,
                    tool: Tool::Pointer,
                    measurements: &list,
                    selected: None,
                    wand_preview: None,
                };
                let paint = SlicePaint { above: Some(OverlayLayer { texture: &top, opacity: 0.5 }), brush: Some(Brush { radius: 4.0, erase: false }), ..Default::default() };
                got[i] = ui.scope_builder(egui::UiBuilder::new().id_salt(i).max_rect(r), |ui| viewers[i].show_painted(ui, input, SliceViewExtras::default(), paint).brush_events).inner;
            }
        });
        got
    };
    run(&mut h, &mut viewers, vec![]);
    let a = viewers[1].to_screen(SlicePoint::new(40.0, 40.0)).unwrap();
    run(&mut h, &mut viewers, vec![Event::PointerMoved(a)]);
    let got = run(&mut h, &mut viewers, vec![press(a, true)]);
    assert!(got[0].is_empty() && got[2].is_empty() && matches!(got[1].as_slice(), [BrushEvent::Begin(_)]), "{got:?}");
    // Dragged into the next pane: the stroke stays with its pane, clamped to its image.
    let b = viewers[2].to_screen(SlicePoint::new(40.0, 40.0)).unwrap();
    let got = run(&mut h, &mut viewers, vec![Event::PointerMoved(b)]);
    assert!(got[0].is_empty() && got[2].is_empty(), "{got:?}");
    let [BrushEvent::Move(m)] = got[1].as_slice() else { panic!("{got:?}") };
    assert!(m.last().unwrap().u > 99.9);
    let got = run(&mut h, &mut viewers, vec![press(b, false)]);
    assert!(got[0].is_empty() && got[2].is_empty() && got[1] == [BrushEvent::End], "{got:?}");
}

#[test]
fn overlays_are_drawn_in_fitted_and_zoomed_views() {
    let mut f = Fixture::new(500.0, 400.0, true);
    let load = |f: &Fixture, name: &str, w: usize, h: usize| {
        let labels: Vec<u8> = (0..w * h).map(|i| (i % 3) as u8).collect();
        f.h.ctx.load_texture(name, overlay_image(&labels, [w, h], &[[255, 0, 0, 255], [0, 0, 255, 90]]), SLICE_TEXTURE_OPTIONS)
    };
    let mut p = Painting::with_brush(2.0);
    p.brush = None;
    p.below = Some((load(&f, "below", 100, 100), 0.4));
    p.above = Some((load(&f, "above", 100, 100), f32::NAN));
    // The number of textured meshes of a frame: the slice plus the overlays that are drawn.
    let drawn = |f: &mut Fixture, p: &mut Painting, id: egui::TextureId| {
        f.h.time += 0.05;
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, f.h.size)), time: Some(f.h.time), ..Default::default() };
        let input = SliceViewInput {
            texture: f.tex.as_ref(),
            slice: f.slice,
            image_size: IMG,
            pixel_size_um: f.px,
            slice_count: f.count,
            tool: f.tool,
            measurements: &f.list,
            selected: None,
            wand_preview: None,
        };
        let mut input = Some(input);
        let viewer = &mut f.viewer;
        let out = f.h.ctx.run_ui(raw, |ui| {
            if let Some(input) = input.take() {
                let paint = SlicePaint {
                    below: p.below.as_ref().map(|(t, o)| OverlayLayer { texture: t, opacity: *o }),
                    marks: None,
                    above: p.above.as_ref().map(|(t, o)| OverlayLayer { texture: t, opacity: *o }),
                    brush: p.brush,
                    wipe: p.wipe,
                    note: Some("a note"),
                };
                viewer.show_painted(ui, input, SliceViewExtras::default(), paint);
            }
        });
        // Where the texture `id` is drawn: the bounds of each rectangle using it.
        let found: Vec<Rect> = out
            .shapes
            .iter()
            .filter(|s| s.shape.texture_id() == id)
            .map(|s| s.shape.visual_bounding_rect())
            .collect();
        out.drop_without_applying_deltas();
        found
    };
    let slice_id = f.tex.as_ref().unwrap().id();
    let below_id = p.below.as_ref().unwrap().0.id();
    let above_id = p.above.as_ref().unwrap().0.id();
    for zoom in [1.0, 6.0] {
        f.run(vec![Event::PointerMoved(pos2(250.0, 200.0)), Event::Zoom(zoom)]);
        let slice = drawn(&mut f, &mut p, slice_id);
        assert_eq!(slice.len(), 1);
        assert_eq!(drawn(&mut f, &mut p, below_id), slice, "overlay exactly on the slice, zoom {zoom}");
        assert!(drawn(&mut f, &mut p, above_id).is_empty(), "NaN opacity: not drawn");
    }
    // An overlay of another size belongs to another slice plane: not drawn.
    p.below = Some((load(&f, "other", 100, 60), 1.0));
    let other = p.below.as_ref().unwrap().0.id();
    assert!(drawn(&mut f, &mut p, other).is_empty());
}

// ---- wipe line -------------------------------------------------------------------

/// The centre of the handle of the wipe line. The view of the fixtures is the whole window.
fn handle_at(f: &Fixture, wipe: f32) -> Pos2 {
    let rect = f.viewer.last_rect_for_tests().expect("shown");
    crate::wipe_geometry(rect, wipe).1
}

#[test]
fn the_wipe_handle_moves_the_line_and_never_paints() {
    let (mut f, mut p) = brush_fixture(10.0);
    p.wipe = Some(0.5);
    p.run(&mut f, vec![]);
    let handle = handle_at(&f, 0.5);
    let to = pos2(handle.x + 100.0, handle.y - 30.0);
    p.run(&mut f, vec![Event::PointerMoved(handle)]);
    let o = p.run(&mut f, vec![press(handle, true)]);
    assert!(o.brush_events.is_empty(), "a press on the handle is no stroke");
    let o = p.run(&mut f, vec![Event::PointerMoved(to)]);
    let rect = f.viewer.last_rect_for_tests().unwrap();
    let want = (to.x - rect.left()) / rect.width();
    assert!(o.wipe.is_some_and(|w| (w - want).abs() < 1e-3), "{:?} {want}", o.wipe);
    p.wipe = o.wipe;
    p.run(&mut f, vec![press(to, false)]);
    assert!(p.events.is_empty());
    // After the release the line does not follow the pointer.
    assert_eq!(p.run(&mut f, vec![Event::PointerMoved(handle)]).wipe, None);
}

#[test]
fn painting_works_beside_the_handle_and_a_stroke_crosses_it() {
    let (mut f, mut p) = brush_fixture(5.0);
    p.wipe = Some(0.5);
    p.run(&mut f, vec![]);
    let handle = handle_at(&f, 0.5);
    // On the line, away from the handle: a stroke, and the line stays.
    let start = pos2(handle.x, handle.y - 100.0);
    p.drag(&mut f, &[start, pos2(handle.x + 20.0, start.y)]);
    assert!(matches!(p.events.first(), Some(BrushEvent::Begin(_))), "{:?}", p.events);
    p.events.clear();
    // A stroke that starts elsewhere goes on across the handle.
    let beside = pos2(handle.x - 60.0, handle.y);
    p.drag(&mut f, &[beside, handle, pos2(handle.x + 60.0, handle.y)]);
    assert_eq!(p.events.iter().filter(|e| matches!(e, BrushEvent::Begin(_))).count(), 1);
    assert!(p.events.iter().any(|e| matches!(e, BrushEvent::Move(_))));
}

#[test]
fn without_a_brush_the_handle_still_wins_over_the_tools() {
    let (mut f, mut p) = brush_fixture(5.0);
    p.brush = None;
    p.wipe = Some(0.5);
    f.tool = Tool::Line;
    p.run(&mut f, vec![]);
    let handle = handle_at(&f, 0.5);
    p.drag(&mut f, &[handle, pos2(handle.x + 80.0, handle.y - 50.0)]);
    assert!(f.finished.is_empty(), "no line was drawn: {:?}", f.finished);
    f.tool = Tool::Pointer;
    p.run(&mut f, vec![]);
    let again = handle_at(&f, 0.5);
    p.drag(&mut f, &[again, pos2(handle.x + 40.0, handle.y)]);
    assert!(f.picks.is_empty(), "the crosshair did not move");
}

// ---- moving the view while a tool is on -------------------------------------------

/// With `hand` a left drag pans, and no tool, brush or wipe line sees it. A polygon in progress
/// is still there afterwards.
#[test]
fn the_hand_moves_the_view_and_no_tool_works() {
    for tool in Tool::ALL {
        let mut f = Fixture::new(500.0, 400.0, true);
        f.tool = tool;
        f.run(vec![]);
        f.extras.hand = true;
        let from = f.at(40.0, 40.0);
        f.drag(&[from, from + vec2(20.0, 0.0), from + vec2(60.0, 10.0)]);
        let moved = f.at(40.0, 40.0) - from;
        assert!(moved.x > 30.0 && moved.y > 3.0, "{tool:?}: {moved:?}");
        assert!(f.finished.is_empty() && f.picks.is_empty() && !f.viewer.has_draft(), "{tool:?}");
    }
    let mut f = Fixture::new(500.0, 400.0, true);
    f.tool = Tool::Polygon;
    f.run(vec![]);
    for (u, v) in [(20.0, 20.0), (60.0, 20.0)] {
        let p = f.at(u, v);
        f.click(p);
    }
    f.extras.hand = true;
    let p = f.at(50.0, 50.0);
    f.drag(&[p, p + vec2(40.0, 0.0)]);
    f.extras.hand = false;
    assert!(f.viewer.has_draft(), "the shape in progress stays");
    let p = f.at(40.0, 60.0);
    f.click(p);
    f.run(vec![key(Key::Enter)]);
    let [Draft::Polygon { points }] = f.finished.as_slice() else { panic!("{:?}", f.finished) };
    assert_eq!(points.len(), 3);
}

#[test]
fn the_hand_keeps_the_brush_and_the_wipe_line_still() {
    let (mut f, mut p) = brush_fixture(5.0);
    p.wipe = Some(0.5);
    f.extras.hand = true;
    p.run(&mut f, vec![]);
    let middle = pos2(250.0, 200.0);
    let before = f.at(50.0, 50.0);
    p.drag(&mut f, &[middle, middle + vec2(20.0, 0.0), middle + vec2(50.0, 0.0)]);
    assert!(p.events.is_empty() && f.last.wipe.is_none(), "{:?}", p.events);
    assert!(f.at(50.0, 50.0).x > before.x + 20.0);
    // Let go of the key: the same drag paints again.
    f.extras.hand = false;
    p.wipe = None;
    let q = f.at(50.0, 50.0);
    p.drag(&mut f, &[q, q + vec2(20.0, 0.0)]);
    assert!(matches!(p.events.first(), Some(BrushEvent::Begin(_))));
}

/// Without a tool a left drag moves a single slice; in the linked views it picks a place.
#[test]
fn without_a_tool_a_left_drag_moves_the_slice() {
    for left_pans in [true, false] {
        let mut f = Fixture::new(500.0, 400.0, true);
        f.extras.left_pans = left_pans;
        f.run(vec![]);
        let from = f.at(40.0, 40.0);
        f.drag(&[from, from + vec2(20.0, 0.0), from + vec2(60.0, 0.0)]);
        assert_eq!(f.at(40.0, 40.0).x > from.x + 30.0, left_pans);
        assert_eq!(f.picks.is_empty(), left_pans);
    }
}
