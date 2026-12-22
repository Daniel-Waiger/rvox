//! Histogram with a draggable intensity window.

use crate::draw::{PAD, draw_grid, draw_histogram};
use crate::logic::{PlotMap, min_window_gap, move_window_handle, sanitize_window};
use rvox_ui_help::tip;
use egui::{Color32, Rect, Sense, Stroke, Ui, pos2, vec2};
use rvox_core::Histogram;

const HEIGHT: f32 = 110.0;
const GRAB_RADIUS: f32 = 16.0;

/// Histogram widget with two draggable vertical handles for the intensity
/// window (normalised `[lo, hi]`). Persist it across frames.
#[derive(Clone, Debug, Default)]
pub struct HistogramView {
    /// Logarithmic histogram heights.
    pub log_scale: bool,
    dragging: Option<usize>,
    /// Canvas rectangle of the last frame (for tests / overlays).
    pub last_canvas: Option<Rect>,
}

impl HistogramView {
    pub fn new() -> Self {
        Self::default()
    }

    /// Show the view. `window` is `[lo, hi]` in normalised intensity; returns
    /// true if it was changed (by dragging, typing, or sanitising).
    pub fn show(&mut self, ui: &mut Ui, histogram: &Histogram, window: &mut [f32; 2]) -> bool {
        let max_value = histogram.voxel.max_value();
        let gap = min_window_gap(max_value);
        let mut changed = sanitize_window(window, gap);
        let maxf = max_value as f64;

        ui.horizontal(|ui| {
            tip(ui.checkbox(&mut self.log_scale, "Log"), "tf.log");
            tip(ui.label("Window:"), "tf.window");
            for h in 0..2 {
                let mut raw = window[h] as f64 * maxf;
                let r = tip(ui.add(egui::DragValue::new(&mut raw).speed(maxf / 500.0).range(0.0..=maxf).max_decimals(0)), "tf.window");
                if r.changed() {
                    changed |= move_window_handle(window, h, (raw / maxf) as f32, gap);
                }
            }
            ui.weak(format!("of {max_value}"));
        });

        let w = ui.available_width();
        if !w.is_finite() || w < 2.0 * PAD + 8.0 {
            self.last_canvas = None;
            return changed;
        }
        let (rect, resp) = ui.allocate_exact_size(vec2(w.min(8192.0), HEIGHT), Sense::click_and_drag());
        let resp = tip(resp, "tf.histogram");
        self.last_canvas = Some(rect);
        let plot = rect.shrink2(vec2(PAD, 6.0));
        let map = PlotMap::new(plot.left(), plot.top(), plot.width(), plot.height());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, Color32::from_gray(24));
        draw_grid(&painter, plot, Color32::from_white_alpha(14));
        draw_histogram(&painter, plot, histogram, self.log_scale, Color32::from_rgb(110, 150, 200));

        // interaction
        let px_of = |v: f32| map.to_px(v, 0.0).0;
        if resp.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
            self.dragging = origin.and_then(|p| {
                let (d0, d1) = ((px_of(window[0]) - p.x).abs(), (px_of(window[1]) - p.x).abs());
                let (h, d) = if d0 <= d1 { (0, d0) } else { (1, d1) };
                (d <= GRAB_RADIUS).then_some(h)
            });
        }
        if resp.dragged()
            && let (Some(h), Some(p)) = (self.dragging, resp.interact_pointer_pos())
        {
            changed |= move_window_handle(window, h, map.to_curve(p.x, 0.0).0, gap);
        }
        if resp.drag_stopped() {
            self.dragging = None;
        }

        // overlay
        let (lo_x, hi_x) = (px_of(window[0]), px_of(window[1]));
        let shade = Color32::from_black_alpha(130);
        painter.rect_filled(Rect::from_min_max(plot.left_top(), pos2(lo_x, plot.bottom())), 0.0, shade);
        painter.rect_filled(Rect::from_min_max(pos2(hi_x, plot.top()), plot.right_bottom()), 0.0, shade);
        let hover = resp.hover_pos();
        for (h, x) in [(0usize, lo_x), (1, hi_x)] {
            let active = self.dragging == Some(h) || hover.is_some_and(|p| (p.x - x).abs() <= GRAB_RADIUS);
            let color = if active { Color32::from_rgb(255, 200, 60) } else { Color32::from_rgb(230, 230, 230) };
            painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(if active { 2.5 } else { 1.5 }, color));
            painter.circle_filled(pos2(x, rect.bottom() - 8.0), 6.0, color);
        }
        changed
    }
}
