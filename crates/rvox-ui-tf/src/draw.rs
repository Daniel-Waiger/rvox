//! Shared egui drawing helpers.

use crate::logic::histogram_columns;
use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2, vec2};
use rvox_core::Histogram;

/// Horizontal padding (px) inside canvases so end handles are not clipped.
pub(crate) const PAD: f32 = 10.0;

/// Sum `bins` into `cols` columns (each bin goes to the column of its position).
pub(crate) fn rebin_range(bins: &[u64], cols: usize) -> Vec<u64> {
    let n = bins.len();
    let cols = cols.clamp(1, n.max(1));
    let mut out = vec![0u64; cols];
    for (i, &v) in bins.iter().enumerate() {
        out[(i * cols / n.max(1)).min(cols - 1)] += v;
    }
    out
}

/// Draw the part of the histogram inside the normalised intensity window
/// `[lo, hi]`, stretched over `plot`. The curve editor's x axis is the
/// windowed intensity, so its backdrop must use the same range.
pub(crate) fn draw_histogram_in(painter: &Painter, plot: Rect, hist: &Histogram, log: bool, color: Color32, window: [f32; 2]) {
    let n = hist.bins.len();
    let (lo, hi) = (window[0], window[1]);
    if n < 2 || !(lo.is_finite() && hi.is_finite()) || hi <= lo || (lo <= 0.0 && hi >= 1.0) {
        return draw_histogram(painter, plot, hist, log, color);
    }
    if plot.width() < 1.0 || plot.height() < 1.0 {
        return;
    }
    let a = ((lo.clamp(0.0, 1.0) * (n - 1) as f32).floor() as usize).min(n - 2);
    let b = ((hi.clamp(0.0, 1.0) * (n - 1) as f32).ceil() as usize).clamp(a + 1, n - 1);
    let sub = rebin_range(&hist.bins[a..=b], (plot.width().floor() as usize).clamp(1, 2048));
    let cols = histogram_columns(&sub, log);
    let w = plot.width() / cols.len().max(1) as f32;
    for (i, &h) in cols.iter().enumerate() {
        if h > 0.0 {
            let x0 = plot.left() + i as f32 * w;
            painter.rect_filled(Rect::from_min_max(pos2(x0, plot.bottom() - h * plot.height()), pos2(x0 + w.max(1.0), plot.bottom())), 0.0, color);
        }
    }
}

/// Draw the histogram as bars filling `plot`.
pub(crate) fn draw_histogram(painter: &Painter, plot: Rect, hist: &Histogram, log: bool, color: Color32) {
    if hist.bins.is_empty() || plot.width() < 1.0 || plot.height() < 1.0 {
        return;
    }
    let cols_wanted = (plot.width().floor() as usize).clamp(1, 2048);
    let rebinned = hist.rebinned(cols_wanted);
    let cols = histogram_columns(&rebinned, log);
    if cols.is_empty() {
        return;
    }
    let w = plot.width() / cols.len() as f32;
    for (i, &h) in cols.iter().enumerate() {
        if h <= 0.0 {
            continue;
        }
        let x0 = plot.left() + i as f32 * w;
        let r = Rect::from_min_max(pos2(x0, plot.bottom() - h * plot.height()), pos2(x0 + w.max(1.0), plot.bottom()));
        painter.rect_filled(r, 0.0, color);
    }
}

/// Faint grid: 4 x 4 cells.
pub(crate) fn draw_grid(painter: &Painter, plot: Rect, color: Color32) {
    let stroke = Stroke::new(1.0, color);
    for k in 0..=4 {
        let t = k as f32 / 4.0;
        let x = plot.left() + t * plot.width();
        let y = plot.top() + t * plot.height();
        painter.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], stroke);
        painter.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], stroke);
    }
}

/// Checkerboard background.
pub(crate) fn draw_checker(painter: &Painter, rect: Rect) {
    let cell = 8.0;
    let (a, b) = (Color32::from_gray(90), Color32::from_gray(140));
    painter.rect_filled(rect, 0.0, a);
    let mut y = rect.top();
    let mut row = 0;
    while y < rect.bottom() {
        let mut x = rect.left();
        let mut col = row % 2;
        while x < rect.right() {
            if col % 2 == 1 {
                let r = Rect::from_min_size(pos2(x, y), vec2(cell, cell)).intersect(rect);
                painter.rect_filled(r, 0.0, b);
            }
            x += cell;
            col += 1;
        }
        y += cell;
        row += 1;
    }
}

/// Linear value to display sRGB byte.
pub(crate) fn to_srgb_u8(v: f32) -> u8 {
    let v = if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
    (v.powf(1.0 / 2.2) * 255.0 + 0.5) as u8
}

/// Polyline helper.
pub(crate) fn polyline(painter: &Painter, pts: Vec<Pos2>, stroke: Stroke) {
    if pts.len() >= 2 {
        painter.line(pts, stroke);
    }
}
