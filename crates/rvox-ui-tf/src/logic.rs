//! Pure (egui-free) logic: coordinate mapping, hit testing, constrained point
//! edits, curve evaluation for drawing, histogram column preparation and
//! intensity-window handle rules.

use rvox_core::{CurveInterp, CurvePoint};

/// Minimum horizontal distance kept between neighbouring control points.
pub const MIN_X_GAP: f32 = 1e-4;

/// Clamp to `[0,1]`; NaN becomes 0.
pub fn clamp01(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

/// Mapping between curve space (`x`,`y` in `[0,1]`, y up) and a pixel
/// rectangle (y down). Pure numbers, no egui types.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotMap {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl PlotMap {
    pub fn new(left: f32, top: f32, width: f32, height: f32) -> Self {
        Self { left, top, width: width.max(1e-3), height: height.max(1e-3) }
    }
    /// Curve space to pixel position.
    pub fn to_px(&self, x: f32, y: f32) -> (f32, f32) {
        (self.left + x * self.width, self.top + (1.0 - y) * self.height)
    }
    /// Pixel position to curve space, clamped to `[0,1]^2`.
    pub fn to_curve(&self, px: f32, py: f32) -> (f32, f32) {
        (clamp01((px - self.left) / self.width), clamp01(1.0 - (py - self.top) / self.height))
    }
}

/// Index of the handle nearest to the pixel `(px,py)` within `radius`.
pub fn hit_test(points: &[CurvePoint], map: &PlotMap, px: f32, py: f32, radius: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, p) in points.iter().enumerate() {
        let (hx, hy) = map.to_px(p.x, p.y);
        let d2 = (hx - px).powi(2) + (hy - py).powi(2);
        if d2 <= radius * radius && best.is_none_or(|(_, b)| d2 < b) {
            best = Some((i, d2));
        }
    }
    best.map(|(i, _)| i)
}

/// True if `idx` is the first or last of `len` points.
pub fn is_endpoint(len: usize, idx: usize) -> bool {
    idx == 0 || idx + 1 >= len
}

/// Move point `idx` towards `(x,y)`. Endpoints move in y only; interior points
/// cannot cross (or touch) their neighbours; everything is clamped to `[0,1]`.
/// Returns true if the point changed.
pub fn move_point(points: &mut [CurvePoint], idx: usize, x: f32, y: f32) -> bool {
    let len = points.len();
    if idx >= len {
        return false;
    }
    let old = points[idx];
    let ny = clamp01(y);
    let nx = if is_endpoint(len, idx) {
        old.x
    } else {
        let lo = points[idx - 1].x + MIN_X_GAP;
        let hi = points[idx + 1].x - MIN_X_GAP;
        let x = clamp01(x);
        if lo <= hi { x.clamp(lo, hi) } else { old.x }
    };
    points[idx] = CurvePoint::new(nx, ny);
    points[idx] != old
}

/// Move a point by a delta (keyboard nudging), same rules as [`move_point`].
pub fn nudge_point(points: &mut [CurvePoint], idx: usize, dx: f32, dy: f32) -> bool {
    match points.get(idx) {
        Some(p) => {
            let (x, y) = (p.x + dx, p.y + dy);
            move_point(points, idx, x, y)
        }
        None => false,
    }
}

/// Insert a point at `(x,y)` keeping `x` order; returns its index.
pub fn insert_point(points: &mut Vec<CurvePoint>, x: f32, y: f32) -> usize {
    let mut x = clamp01(x);
    let pos = points.partition_point(|p| p.x <= x);
    let lo = if pos > 0 { points[pos - 1].x + MIN_X_GAP } else { 0.0 };
    let hi = if pos < points.len() { points[pos].x - MIN_X_GAP } else { 1.0 };
    if lo <= hi {
        x = x.clamp(lo, hi);
    }
    points.insert(pos, CurvePoint::new(x, clamp01(y)));
    pos
}

/// Delete point `idx` unless it is an endpoint. Returns true if deleted.
pub fn delete_point(points: &mut Vec<CurvePoint>, idx: usize) -> bool {
    if idx >= points.len() || is_endpoint(points.len(), idx) {
        return false;
    }
    points.remove(idx);
    true
}

/// Evaluate a curve (clamping outside the end points). Used only for drawing.
pub fn eval_curve(points: &[CurvePoint], interp: CurveInterp, x: f32) -> f32 {
    match points.len() {
        0 => return 0.0,
        1 => return points[0].y,
        _ => {}
    }
    let n = points.len();
    if x <= points[0].x {
        return points[0].y;
    }
    if x >= points[n - 1].x {
        return points[n - 1].y;
    }
    let i = points.partition_point(|p| p.x <= x).clamp(1, n - 1) - 1;
    let (a, b) = (points[i], points[i + 1]);
    let h = b.x - a.x;
    if h <= 0.0 {
        return a.y;
    }
    let t = (x - a.x) / h;
    match interp {
        CurveInterp::Linear => a.y + (b.y - a.y) * t,
        CurveInterp::Smooth => {
            let (ma, mb) = (tangent(points, i), tangent(points, i + 1));
            let (t2, t3) = (t * t, t * t * t);
            let v = (2.0 * t3 - 3.0 * t2 + 1.0) * a.y
                + (t3 - 2.0 * t2 + t) * h * ma
                + (-2.0 * t3 + 3.0 * t2) * b.y
                + (t3 - t2) * h * mb;
            clamp01(v)
        }
    }
}

/// Fritsch-Carlson monotone tangent at point `i`.
fn tangent(p: &[CurvePoint], i: usize) -> f32 {
    let slope = |a: usize, b: usize| {
        let h = p[b].x - p[a].x;
        if h > 0.0 { (p[b].y - p[a].y) / h } else { 0.0 }
    };
    let n = p.len();
    if i == 0 {
        return slope(0, 1);
    }
    if i + 1 >= n {
        return slope(n - 2, n - 1);
    }
    let (d0, d1) = (slope(i - 1, i), slope(i, i + 1));
    if d0 * d1 <= 0.0 { 0.0 } else { 2.0 * d0 * d1 / (d0 + d1) }
}

/// Convert bins to column heights in `[0,1]` for display. Optional log scale
/// (`ln(1+v)`). If the first bin (air) dominates the rest (more than 4x the
/// maximum of the others) it is excluded from the normalisation and clipped.
pub fn histogram_columns(bins: &[u64], log: bool) -> Vec<f32> {
    let f = |v: u64| if log { (1.0 + v as f64).ln() } else { v as f64 };
    let vals: Vec<f64> = bins.iter().map(|&v| f(v)).collect();
    let Some(first) = vals.first().copied() else { return Vec::new() };
    let rest_max = vals.iter().skip(1).fold(0.0_f64, |a, &b| a.max(b));
    let dominated = vals.len() > 1 && first > 4.0 * rest_max;
    let max = if dominated { rest_max } else { first.max(rest_max) };
    if max <= 0.0 {
        return vec![0.0; vals.len()];
    }
    vals.iter().map(|&v| (v / max).min(1.0) as f32).collect()
}

/// Smallest allowed window gap for a histogram with `max_value` as top raw value.
pub fn min_window_gap(max_value: u32) -> f32 {
    (1.0 / max_value.max(1) as f32).max(0.002)
}

/// Make a window valid: finite, inside `[0,1]`, `lo + gap <= hi`. Returns true if modified.
pub fn sanitize_window(window: &mut [f32; 2], gap: f32) -> bool {
    let old = *window;
    let mut lo = clamp01(window[0]);
    let mut hi = if window[1].is_nan() { 1.0 } else { window[1].clamp(0.0, 1.0) };
    if hi - lo < gap {
        if lo + gap <= 1.0 {
            hi = lo + gap;
        } else {
            hi = 1.0;
            lo = 1.0 - gap;
        }
    }
    *window = [lo, hi];
    *window != old
}

/// Move window handle `handle` (0 = lo, 1 = hi) to `v`, enforcing `lo + gap <= hi`.
pub fn move_window_handle(window: &mut [f32; 2], handle: usize, v: f32, gap: f32) -> bool {
    let old = *window;
    let v = clamp01(v);
    if handle == 0 {
        window[0] = v.min(window[1] - gap).max(0.0);
    } else {
        window[1] = v.max(window[0] + gap).min(1.0);
    }
    *window != old
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(v: &[(f32, f32)]) -> Vec<CurvePoint> {
        v.iter().map(|&(x, y)| CurvePoint::new(x, y)).collect()
    }

    #[test]
    fn mapping_round_trip() {
        let m = PlotMap::new(10.0, 20.0, 200.0, 100.0);
        for &(x, y) in &[(0.0, 0.0), (1.0, 1.0), (0.3, 0.7), (0.5, 0.25)] {
            let (px, py) = m.to_px(x, y);
            let (rx, ry) = m.to_curve(px, py);
            assert!((rx - x).abs() < 1e-5 && (ry - y).abs() < 1e-5);
        }
        assert_eq!(m.to_px(0.0, 0.0), (10.0, 120.0));
        assert_eq!(m.to_curve(-50.0, 500.0), (0.0, 0.0));
        assert_eq!(m.to_curve(f32::NAN, 0.0).0, 0.0);
    }

    #[test]
    fn hit_picks_nearest() {
        let m = PlotMap::new(0.0, 0.0, 100.0, 100.0);
        let p = pts(&[(0.0, 0.0), (0.5, 0.5), (0.52, 0.5), (1.0, 1.0)]);
        // handle 1 at px 50, handle 2 at px 52; click at 51.5 -> nearest is 2
        assert_eq!(hit_test(&p, &m, 51.5, 50.0, 10.0), Some(2));
        assert_eq!(hit_test(&p, &m, 50.2, 50.0, 10.0), Some(1));
        assert_eq!(hit_test(&p, &m, 30.0, 50.0, 5.0), None);
        assert_eq!(hit_test(&[], &m, 0.0, 0.0, 5.0), None);
    }

    #[test]
    fn move_constraints() {
        let mut p = pts(&[(0.0, 0.0), (0.4, 0.5), (0.6, 0.5), (1.0, 1.0)]);
        // cannot cross neighbour
        move_point(&mut p, 1, 0.9, 2.0);
        assert!(p[1].x < p[2].x && p[1].x > 0.5);
        assert_eq!(p[1].y, 1.0);
        move_point(&mut p, 1, -1.0, -1.0);
        assert!(p[1].x > p[0].x);
        assert_eq!(p[1].y, 0.0);
        // endpoints y only
        assert!(move_point(&mut p, 0, 0.5, 0.7));
        assert_eq!(p[0], CurvePoint::new(0.0, 0.7));
        move_point(&mut p, 3, 0.2, 0.1);
        assert_eq!(p[3], CurvePoint::new(1.0, 0.1));
        // out of range / no change
        assert!(!move_point(&mut p, 9, 0.0, 0.0));
        assert!(!move_point(&mut p, 3, 1.0, 0.1));
        assert!(!nudge_point(&mut p, 9, 0.1, 0.1));
        assert!(nudge_point(&mut p, 2, 0.01, 0.0));
    }

    #[test]
    fn insert_keeps_order_and_delete_rules() {
        let mut p = pts(&[(0.0, 0.0), (1.0, 1.0)]);
        let i = insert_point(&mut p, 0.7, 0.2);
        assert_eq!(i, 1);
        let i = insert_point(&mut p, 0.3, 5.0);
        assert_eq!(i, 1);
        assert_eq!(p[1].y, 1.0);
        assert!(p.windows(2).all(|w| w[0].x < w[1].x));
        // duplicate x stays strictly ordered
        insert_point(&mut p, 0.3, 0.5);
        assert!(p.windows(2).all(|w| w[0].x < w[1].x));
        assert!(!delete_point(&mut p, 0));
        let last = p.len() - 1;
        assert!(!delete_point(&mut p, last));
        assert!(delete_point(&mut p, 1));
        assert_eq!(p.len(), 4);
        // empty curve insert works
        let mut e: Vec<CurvePoint> = vec![];
        assert_eq!(insert_point(&mut e, f32::NAN, 0.5), 0);
        assert!(!delete_point(&mut e, 0));
    }

    #[test]
    fn eval_linear_and_smooth() {
        let p = pts(&[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]);
        assert!((eval_curve(&p, CurveInterp::Linear, 0.25) - 0.5).abs() < 1e-6);
        assert_eq!(eval_curve(&p, CurveInterp::Linear, 2.0), 0.0);
        let s = eval_curve(&p, CurveInterp::Smooth, 0.25);
        assert!((0.0..=1.0).contains(&s));
        assert!((eval_curve(&p, CurveInterp::Smooth, 0.5) - 1.0).abs() < 1e-6);
        assert_eq!(eval_curve(&[], CurveInterp::Linear, 0.3), 0.0);
        assert_eq!(eval_curve(&p[..1], CurveInterp::Smooth, 0.3), 0.0);
    }

    #[test]
    fn histogram_air_bin_ignored() {
        let c = histogram_columns(&[1_000_000, 10, 20, 5], false);
        assert_eq!(c[0], 1.0);
        assert_eq!(c[2], 1.0);
        assert!((c[1] - 0.5).abs() < 1e-6);
        let c = histogram_columns(&[10, 10, 20], false);
        assert_eq!(c[2], 1.0);
        assert_eq!(c[0], 0.5);
        assert!(histogram_columns(&[], true).is_empty());
        assert_eq!(histogram_columns(&[0, 0], true), vec![0.0, 0.0]);
        let l = histogram_columns(&[1, 100, 10_000], true);
        assert!(l[1] > 0.4 && l[1] < 0.6);
    }

    #[test]
    fn window_rules() {
        let gap = min_window_gap(255);
        let mut w = [0.2, 0.8];
        assert!(move_window_handle(&mut w, 0, 0.9, gap));
        assert!((w[1] - w[0] - gap).abs() < 1e-6);
        let mut w = [0.2, 0.8];
        move_window_handle(&mut w, 1, 0.0, gap);
        assert!(w[1] - w[0] >= gap - 1e-6);
        move_window_handle(&mut w, 1, 5.0, gap);
        assert_eq!(w[1], 1.0);
        let mut bad = [f32::NAN, 0.5];
        assert!(sanitize_window(&mut bad, gap));
        assert_eq!(bad[0], 0.0);
        let mut bad = [0.7, 0.3];
        sanitize_window(&mut bad, gap);
        assert!(bad[1] - bad[0] >= gap - 1e-6);
        let mut ok = [0.1, 0.9];
        assert!(!sanitize_window(&mut ok, gap));
        let mut top = [1.0, 1.0];
        sanitize_window(&mut top, gap);
        assert!(top[0] < top[1]);
    }
}
