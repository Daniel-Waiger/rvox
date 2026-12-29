//! The section Movie: scrub bar with keyframe markers, playback controls, action buttons.

use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use rvox_core::Animation;
use rvox_ui_help::tip;

/// UI-side timeline state, owned by the application.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TimelineState {
    /// Playhead in seconds.
    pub time: f32,
    pub playing: bool,
    /// Selected keyframe index.
    pub selected: Option<usize>,
}

/// Something the user asked for; the application performs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineAction {
    /// Append a keyframe capturing the current camera/clip state at the playhead.
    AddKeyframe,
    /// Overwrite keyframe `i` with the current camera/clip state.
    UpdateKeyframe(usize),
    RemoveKeyframe(usize),
    /// Apply keyframe `i` to the camera (also returned when a marker is clicked).
    GotoKeyframe(usize),
    MakeTurntable,
    ExportMovie,
    ExportFrames,
    Clear,
}

const BAR_HEIGHT: f32 = 34.0;
const MARKER_HIT: f32 = 6.0;

/// Visible time span of the bar for an animation of `duration` seconds.
pub fn view_end(duration: f32) -> f32 {
    let d = if duration.is_finite() { duration.max(0.0) } else { 0.0 };
    d.max(1.0) * 1.25
}

/// Time to x coordinate.
pub fn time_to_x(t: f32, view_end: f32, left: f32, width: f32) -> f32 {
    if view_end <= 0.0 { left } else { left + (t / view_end) * width }
}

/// X coordinate to time, clamped to `[0, view_end]`.
pub fn x_to_time(x: f32, view_end: f32, left: f32, width: f32) -> f32 {
    if width <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    (((x - left) / width) * view_end).clamp(0.0, view_end)
}

/// Move keyframe `i` to `new_time`, clamped between its neighbours so the order is kept.
/// Returns the applied time (or `None` when `i` is out of range).
pub fn retime_keyframe(anim: &mut Animation, i: usize, new_time: f32) -> Option<f32> {
    let n = anim.keyframes.len();
    if i >= n {
        return None;
    }
    let lo = if i == 0 { 0.0 } else { anim.keyframes[i - 1].time };
    let hi = if i + 1 < n { anim.keyframes[i + 1].time } else { f32::INFINITY };
    let t = if new_time.is_finite() { new_time } else { anim.keyframes[i].time };
    let t = t.min(hi).max(lo);
    anim.keyframes[i].time = t;
    Some(t)
}

/// Advance a playhead. Returns `(time, still_playing)`.
pub fn advance_time(time: f32, dt: f32, duration: f32, looped: bool) -> (f32, bool) {
    if duration.is_nan() || duration <= 0.0 || !duration.is_finite() {
        return (0.0, false);
    }
    let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
    let t = time + dt;
    if t < duration {
        (t.max(0.0), true)
    } else if looped {
        (t % duration, true)
    } else {
        (duration, false)
    }
}

/// Timeline editor. Returns the action requested this frame, if any.
pub fn timeline_panel(ui: &mut Ui, anim: &mut Animation, state: &mut TimelineState) -> Option<TimelineAction> {
    let mut action = None;
    if !anim.fps.is_finite() {
        anim.fps = 30.0;
    }
    anim.fps = anim.fps.clamp(1.0, 240.0);
    if state.selected.is_some_and(|i| i >= anim.keyframes.len()) {
        state.selected = None;
    }
    let duration = anim.duration();
    if !state.time.is_finite() {
        state.time = 0.0;
    }
    state.time = state.time.clamp(0.0, duration);

    // Playback clock.
    if state.playing {
        let dt = ui.input(|i| i.stable_dt);
        let (t, playing) = advance_time(state.time, dt, duration, anim.looped);
        state.time = t;
        state.playing = playing;
        if playing {
            ui.ctx().request_repaint();
        }
    }

    // Transport row.
    ui.horizontal(|ui| {
        let label = if state.playing { "Stop" } else { "Play" };
        if tip(ui.add_enabled(duration > 0.0 || state.playing, egui::Button::new(label)), "flight.play").clicked() {
            state.playing = !state.playing;
            if state.playing && state.time >= duration {
                state.time = 0.0;
            }
        }
        if tip(ui.button("|<"), "flight.rewind").clicked() {
            state.time = 0.0;
        }
        if tip(ui.button("Add key"), "flight.add-key").clicked() {
            action = Some(TimelineAction::AddKeyframe);
        }
        if tip(ui.button("Turntable"), "flight.turntable").clicked() {
            action = Some(TimelineAction::MakeTurntable);
        }
    });

    // Scrub bar.
    let width = ui.available_width().max(60.0);
    let (rect, bar) = ui.allocate_exact_size(Vec2::new(width, BAR_HEIGHT), Sense::click_and_drag());
    let bar = tip(bar, "flight.scrub");
    let drag_id = ui.scope_id().with("rvox_timeline_view_end");
    let mut vend = view_end(duration);
    let dragging_marker_end: Option<f32> = ui.data(|d| d.get_temp(drag_id));
    if let Some(v) = dragging_marker_end {
        vend = v;
    }
    let (left, w) = (rect.left() + 6.0, (rect.width() - 12.0).max(1.0));
    let mut marker_dragging = false;
    let mut hits = Vec::new();
    for (i, k) in anim.keyframes.iter().enumerate() {
        let x = time_to_x(k.time, vend, left, w);
        let mrect = Rect::from_center_size(Pos2::new(x, rect.center().y), Vec2::new(MARKER_HIT * 2.0, BAR_HEIGHT));
        hits.push((i, tip(ui.interact(mrect, ui.scope_id().with(("rvox_kf", i)), Sense::click_and_drag()), "flight.marker")));
    }
    let mut marker_interacted = false;
    for (i, r) in &hits {
        if r.drag_started() {
            ui.data_mut(|d| d.insert_temp(drag_id, view_end(duration)));
        }
        if r.dragged() {
            marker_dragging = true;
            marker_interacted = true;
            if let Some(p) = r.interact_pointer_pos() {
                let t = x_to_time(p.x, vend, left, w);
                retime_keyframe(anim, *i, t);
                state.selected = Some(*i);
            }
        }
        if r.clicked() {
            marker_interacted = true;
            state.selected = Some(*i);
            state.time = anim.keyframes[*i].time;
            action = Some(TimelineAction::GotoKeyframe(*i));
        }
        if r.drag_stopped() {
            ui.data_mut(|d| d.remove_temp::<f32>(drag_id));
        }
    }
    if !marker_interacted
        && !marker_dragging
        && (bar.dragged() || bar.clicked())
        && let Some(p) = bar.interact_pointer_pos()
    {
        state.time = x_to_time(p.x, vend, left, w).min(duration);
        state.playing = false;
    }

    // Paint.
    let painter = ui.painter_at(rect);
    let vis = ui.visuals();
    painter.rect_filled(rect, 3.0, vis.extreme_bg_color);
    let y = rect.center().y;
    painter.line_segment([Pos2::new(left, y), Pos2::new(left + w, y)], Stroke::new(1.0, vis.weak_text_color()));
    let mut s = 0.0;
    while s <= vend && vend / 1.0 < 600.0 {
        let x = time_to_x(s, vend, left, w);
        painter.line_segment([Pos2::new(x, rect.bottom() - 6.0), Pos2::new(x, rect.bottom() - 2.0)], Stroke::new(1.0, vis.weak_text_color()));
        s += 1.0;
    }
    for (i, k) in anim.keyframes.iter().enumerate() {
        let x = time_to_x(k.time, vend, left, w);
        let sel = state.selected == Some(i);
        let c = if sel { vis.selection.bg_fill } else { Color32::from_rgb(150, 190, 235) };
        let d = if sel { 6.0 } else { 5.0 };
        let pts = vec![Pos2::new(x, y - d), Pos2::new(x + d, y), Pos2::new(x, y + d), Pos2::new(x - d, y)];
        painter.add(egui::Shape::convex_polygon(pts, c, Stroke::new(1.0, Color32::BLACK)));
    }
    let px = time_to_x(state.time, vend, left, w);
    painter.line_segment([Pos2::new(px, rect.top() + 2.0), Pos2::new(px, rect.bottom() - 2.0)], Stroke::new(2.0, Color32::from_rgb(230, 60, 60)));

    // Same rule as the exporter: a frame at each end, and a looped path leaves out the repeated last frame.
    let steps = (duration * anim.fps + 1e-3).floor().max(0.0) as u64;
    let frames = if anim.keyframes.is_empty() { 0 } else if anim.looped { steps.max(1) } else { steps + 1 };
    ui.label(format!("{:.2} s / {:.2} s  ({} keyframes, {} frames)", state.time, duration, anim.keyframes.len(), frames));

    // Actions.
    let sel = state.selected;
    let has = !anim.keyframes.is_empty();
    if tip(ui.add_enabled(has, egui::Button::new("Export movie")), "flight.export-movie").clicked() {
        action = Some(TimelineAction::ExportMovie);
    }
    rvox_ui_help::advanced(ui, "movie", |ui| {
    ui.horizontal_wrapped(|ui| {
        ui.label("Key");
        if tip(ui.add_enabled(sel.is_some(), egui::Button::new("Update")), "flight.update").clicked() {
            action = sel.map(TimelineAction::UpdateKeyframe).or(action);
        }
        if tip(ui.add_enabled(sel.is_some(), egui::Button::new("Go")), "flight.go").clicked() {
            action = sel.map(TimelineAction::GotoKeyframe).or(action);
        }
        if tip(ui.add_enabled(sel.is_some(), egui::Button::new("Remove")), "flight.remove").clicked() {
            action = sel.map(TimelineAction::RemoveKeyframe).or(action);
        }
    });
    ui.horizontal(|ui| {
        tip(ui.label("fps"), "flight.fps");
        tip(ui.add(egui::DragValue::new(&mut anim.fps).range(1.0..=120.0).speed(0.5).max_decimals(1)), "flight.fps");
        tip(ui.checkbox(&mut anim.looped, "Loop"), "flight.loop");
    });
    ui.horizontal_wrapped(|ui| {
        if tip(ui.add_enabled(has, egui::Button::new("Export frames")), "flight.export-frames").clicked() {
            action = Some(TimelineAction::ExportFrames);
        }
        if tip(ui.add_enabled(has, egui::Button::new("Clear")), "flight.clear").clicked() {
            action = Some(TimelineAction::Clear);
        }
    });
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{CameraState, ClipBox, ClipPlane, Easing, Keyframe};

    fn kf(t: f32) -> Keyframe {
        Keyframe { time: t, camera: CameraState::default(), clip_box: ClipBox::default(), clip_plane: ClipPlane::default(), easing: Easing::Smooth, lighting: None }
    }
    fn anim(times: &[f32]) -> Animation {
        Animation { keyframes: times.iter().map(|t| kf(*t)).collect(), ..Default::default() }
    }

    #[test]
    fn retime_keeps_order() {
        let mut a = anim(&[0.0, 1.0, 2.0]);
        assert_eq!(retime_keyframe(&mut a, 1, 5.0), Some(2.0));
        assert_eq!(retime_keyframe(&mut a, 1, -5.0), Some(0.0));
        assert_eq!(retime_keyframe(&mut a, 2, 9.0), Some(9.0));
        assert_eq!(retime_keyframe(&mut a, 0, -1.0), Some(0.0));
        assert_eq!(retime_keyframe(&mut a, 7, 1.0), None);
        assert_eq!(retime_keyframe(&mut a, 1, f32::NAN), Some(0.0));
        let t: Vec<f32> = a.keyframes.iter().map(|k| k.time).collect();
        assert!(t.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn time_mapping() {
        assert_eq!(time_to_x(1.0, 2.0, 10.0, 100.0), 60.0);
        assert_eq!(x_to_time(60.0, 2.0, 10.0, 100.0), 1.0);
        assert_eq!(x_to_time(-50.0, 2.0, 10.0, 100.0), 0.0);
        assert_eq!(x_to_time(1e9, 2.0, 10.0, 100.0), 2.0);
        assert_eq!(x_to_time(5.0, 2.0, 10.0, 0.0), 0.0);
        assert_eq!(view_end(0.0), 1.25);
        assert_eq!(view_end(f32::NAN), 1.25);
    }

    #[test]
    fn playback() {
        assert_eq!(advance_time(0.5, 0.25, 2.0, false), (0.75, true));
        assert_eq!(advance_time(1.9, 0.25, 2.0, false), (2.0, false));
        let (t, p) = advance_time(1.9, 0.25, 2.0, true);
        assert!(p && (t - 0.15).abs() < 1e-5);
        assert_eq!(advance_time(0.0, 0.1, 0.0, true), (0.0, false));
    }
}
