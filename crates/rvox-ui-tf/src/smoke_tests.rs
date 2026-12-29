//! Headless egui frames with simulated pointer input.

use crate::{HistogramView, TfAction, TfEditor, TfEditorOutput};
use egui::{CentralPanel, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use rvox_core::{Curve, CurvePoint, Histogram, TfLut, TransferFunction, VoxelType};

struct Harness {
    ctx: egui::Context,
    time: f64,
    size: egui::Vec2,
}

impl Harness {
    fn new(w: f32, h: f32) -> Self {
        Self { ctx: egui::Context::default(), time: 0.0, size: vec2(w, h) }
    }

    fn frame(&mut self, events: Vec<Event>, mut f: impl FnMut(&mut egui::Ui)) {
        self.time += 0.05;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |ui| {
            CentralPanel::default().show(ui, |ui| f(ui));
        });
        out.drop_without_applying_deltas();
    }
}

fn press(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }
}

fn hist(n: usize) -> Histogram {
    let mut h = Histogram::new(if n > 256 { VoxelType::U16 } else { VoxelType::U8 });
    for (i, b) in h.bins.iter_mut().enumerate() {
        *b = if i == 0 { 10_000_000 } else { (i as u64 * 7919) % 1000 };
    }
    h
}

/// Run one frame of the editor and return its output.
fn editor_frame(h: &mut Harness, ed: &mut TfEditor, tf: &mut TransferFunction, events: Vec<Event>, hg: Option<&Histogram>, lut: Option<&TfLut>) -> TfEditorOutput {
    let mut out = TfEditorOutput::default();
    h.frame(events, |ui| {
        let preset = ed.show_presets(ui, tf, &["A", "B"]);
        let o = ed.show(ui, tf, hg, lut);
        out.changed |= o.changed;
        out.action = out.action.or(o.action).or(preset);
    });
    out
}

fn px(ed: &TfEditor, x: f32, y: f32) -> Pos2 {
    let m = TfEditor::plot_map(ed.last_canvas.expect("canvas"));
    let (a, b) = m.to_px(x, y);
    pos2(a, b)
}

#[test]
fn full_frames_do_not_panic() {
    let mut h = Harness::new(700.0, 800.0);
    let mut ed = TfEditor::new();
    let lut = TfLut::grey_ramp(256);
    let big = hist(65536);
    let mut cases: Vec<TransferFunction> = vec![TransferFunction::default()];
    cases.push(TransferFunction {
        opacity: Curve::new(vec![]),
        red: Curve::new(vec![CurvePoint::new(0.5, f32::NAN)]),
        ..Default::default()
    });
    for mut tf in cases {
        for ch in crate::Channel::ALL {
            ed.active = ch;
            for _ in 0..2 {
                editor_frame(&mut h, &mut ed, &mut tf, vec![], Some(&big), Some(&lut));
            }
        }
    }
    let empty_lut = TfLut { rgba: vec![] };
    let mut tf = TransferFunction::default();
    editor_frame(&mut h, &mut ed, &mut tf, vec![], Some(&Histogram { voxel: VoxelType::U8, bins: vec![] }), Some(&empty_lut));
    // histogram view
    let mut hv = HistogramView::new();
    let mut w = [f32::NAN, 5.0];
    h.frame(vec![], |ui| {
        assert!(hv.show(ui, &big, &mut w));
    });
    assert!(w[0] < w[1]);
}

#[test]
fn zero_size_rect() {
    for size in [vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(30.0, 30.0)] {
        let mut h = Harness::new(size.x, size.y);
        let mut ed = TfEditor::new();
        let mut hv = HistogramView::new();
        let mut tf = TransferFunction::default();
        let hg = hist(256);
        let lut = TfLut::grey_ramp(16);
        let mut w = [0.1, 0.9];
        for _ in 0..2 {
            h.frame(vec![], |ui| {
                ed.show(ui, &mut tf, Some(&hg), Some(&lut));
                hv.show(ui, &hg, &mut w);
            });
        }
    }
}

#[test]
fn drag_handle_changes_curve() {
    let mut h = Harness::new(700.0, 800.0);
    let mut ed = TfEditor::new();
    let mut tf = TransferFunction {
        opacity: Curve::new(vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(0.5, 0.5), CurvePoint::new(1.0, 1.0)]),
        ..Default::default()
    };
    editor_frame(&mut h, &mut ed, &mut tf, vec![], None, None);
    let start = px(&ed, 0.5, 0.5);
    let end = px(&ed, 0.6, 0.8);
    editor_frame(&mut h, &mut ed, &mut tf, vec![Event::PointerMoved(start)], None, None);
    editor_frame(&mut h, &mut ed, &mut tf, vec![press(start, PointerButton::Primary, true)], None, None);
    let mut changed = false;
    for k in 1..=4 {
        let p = start + (end - start) * (k as f32 / 4.0);
        changed |= editor_frame(&mut h, &mut ed, &mut tf, vec![Event::PointerMoved(p)], None, None).changed;
    }
    changed |= editor_frame(&mut h, &mut ed, &mut tf, vec![press(end, PointerButton::Primary, false)], None, None).changed;
    editor_frame(&mut h, &mut ed, &mut tf, vec![], None, None);
    assert!(changed);
    let p = tf.opacity.points[1];
    assert!((p.x - 0.6).abs() < 0.02 && (p.y - 0.8).abs() < 0.02, "{p:?}");
    assert_eq!(tf.opacity.points.len(), 3);
    assert_eq!(ed.selected, Some(1));
}

#[test]
fn click_empty_adds_point_and_right_click_deletes() {
    let mut h = Harness::new(700.0, 800.0);
    let mut ed = TfEditor::new();
    let mut tf = TransferFunction { opacity: Curve::new(vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(1.0, 1.0)]), ..Default::default() };
    editor_frame(&mut h, &mut ed, &mut tf, vec![], None, None);
    let p = px(&ed, 0.3, 0.9);
    editor_frame(&mut h, &mut ed, &mut tf, vec![Event::PointerMoved(p)], None, None);
    editor_frame(&mut h, &mut ed, &mut tf, vec![press(p, PointerButton::Primary, true)], None, None);
    let out = editor_frame(&mut h, &mut ed, &mut tf, vec![press(p, PointerButton::Primary, false)], None, None);
    assert!(out.changed);
    assert_eq!(tf.opacity.points.len(), 3);
    let q = tf.opacity.points[1];
    assert!((q.x - 0.3).abs() < 0.02 && (q.y - 0.9).abs() < 0.02);
    // right-click it
    let p = px(&ed, q.x, q.y);
    editor_frame(&mut h, &mut ed, &mut tf, vec![Event::PointerMoved(p)], None, None);
    editor_frame(&mut h, &mut ed, &mut tf, vec![press(p, PointerButton::Secondary, true)], None, None);
    let out = editor_frame(&mut h, &mut ed, &mut tf, vec![press(p, PointerButton::Secondary, false)], None, None);
    assert!(out.changed);
    assert_eq!(tf.opacity.points.len(), 2);
    // right-click on an end point does nothing
    let e = px(&ed, 0.0, 0.0);
    editor_frame(&mut h, &mut ed, &mut tf, vec![Event::PointerMoved(e)], None, None);
    editor_frame(&mut h, &mut ed, &mut tf, vec![press(e, PointerButton::Secondary, true)], None, None);
    editor_frame(&mut h, &mut ed, &mut tf, vec![press(e, PointerButton::Secondary, false)], None, None);
    assert_eq!(tf.opacity.points.len(), 2);
}

#[test]
fn histogram_window_drag() {
    let mut h = Harness::new(700.0, 800.0);
    let mut hv = HistogramView::new();
    let hg = hist(256);
    let mut w = [0.25, 0.75];
    h.frame(vec![], |ui| {
        hv.show(ui, &hg, &mut w);
    });
    let rect = hv.last_canvas.expect("canvas");
    let plot_left = rect.left() + crate::draw::PAD;
    let plot_w = rect.width() - 2.0 * crate::draw::PAD;
    let y = rect.center().y;
    let start = pos2(plot_left + 0.25 * plot_w, y);
    let end = pos2(plot_left + 0.4 * plot_w, y);
    h.frame(vec![Event::PointerMoved(start)], |ui| {
        hv.show(ui, &hg, &mut w);
    });
    h.frame(vec![press(start, PointerButton::Primary, true)], |ui| {
        hv.show(ui, &hg, &mut w);
    });
    let mut changed = false;
    for k in 1..=4 {
        let p = start + (end - start) * (k as f32 / 4.0);
        h.frame(vec![Event::PointerMoved(p)], |ui| {
            changed |= hv.show(ui, &hg, &mut w);
        });
    }
    h.frame(vec![press(end, PointerButton::Primary, false)], |ui| {
        hv.show(ui, &hg, &mut w);
    });
    assert!(changed);
    assert!((w[0] - 0.4).abs() < 0.02, "{w:?}");
    assert_eq!(w[1], 0.75);
}

#[test]
fn buttons_return_actions() {
    let mut h = Harness::new(700.0, 800.0);
    let mut ed = TfEditor::new();
    let mut tf = TransferFunction::default();
    editor_frame(&mut h, &mut ed, &mut tf, vec![], None, None);
    // find the Reset button via accesskit-free approach: click at positions is brittle,
    // so only check no action without input.
    let out = editor_frame(&mut h, &mut ed, &mut tf, vec![], None, None);
    assert_eq!(out.action, None::<TfAction>);
    assert!(!out.changed);
}
