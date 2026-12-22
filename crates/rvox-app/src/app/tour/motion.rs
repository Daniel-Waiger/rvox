//! Easing and cursor paths. Pure maths, no application state.

use egui::{Pos2, pos2};

/// Smooth start and stop: `smootherstep`, 0 at 0, 1 at 1, zero slope at both ends.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// A smooth curve through the given points (Catmull-Rom), sampled as a polyline so that it can be
/// walked at a constant speed along its length.
#[derive(Clone, Debug)]
pub struct PathCurve {
    pts: Vec<Pos2>,
    cum: Vec<f32>,
}

fn catmull(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let t2 = t * t;
    let t3 = t2 * t;
    let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
    pos2(f(p0.x, p1.x, p2.x, p3.x), f(p0.y, p1.y, p2.y, p3.y))
}

impl PathCurve {
    /// `points` must hold at least one point. Two points give a straight line.
    pub fn new(points: &[Pos2]) -> Self {
        let mut pts = Vec::new();
        if points.len() <= 2 {
            pts.extend_from_slice(points);
        } else {
            for i in 0..points.len() - 1 {
                let p0 = points[i.saturating_sub(1)];
                let p1 = points[i];
                let p2 = points[i + 1];
                let p3 = points[(i + 2).min(points.len() - 1)];
                for k in 0..16 {
                    pts.push(catmull(p0, p1, p2, p3, k as f32 / 16.0));
                }
            }
            pts.push(*points.last().unwrap_or(&Pos2::ZERO));
        }
        if pts.is_empty() {
            pts.push(Pos2::ZERO);
        }
        let mut cum = vec![0.0];
        for w in pts.windows(2) {
            let last = *cum.last().unwrap_or(&0.0);
            cum.push(last + (w[1] - w[0]).length());
        }
        Self { pts, cum }
    }

    pub fn length(&self) -> f32 {
        *self.cum.last().unwrap_or(&0.0)
    }

    /// Point at fraction `s` (0..1) of the length.
    pub fn at(&self, s: f32) -> Pos2 {
        let total = self.length();
        if total <= f32::EPSILON || self.pts.len() == 1 {
            return self.pts[0];
        }
        let d = s.clamp(0.0, 1.0) * total;
        let i = self.cum.partition_point(|c| *c < d).clamp(1, self.pts.len() - 1);
        let (c0, c1) = (self.cum[i - 1], self.cum[i]);
        let k = if c1 > c0 { (d - c0) / (c1 - c0) } else { 0.0 };
        self.pts[i - 1] + (self.pts[i] - self.pts[i - 1]) * k
    }
}

/// Duration of a cursor move that has no explicit duration: longer for longer distances.
pub fn default_move_secs(distance: f32) -> f32 {
    (0.35 + distance / 1400.0).clamp(0.35, 1.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_is_monotonic_with_fixed_ends() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!((ease(0.5) - 0.5).abs() < 1e-6);
        let mut prev = -1.0;
        for i in 0..=100 {
            let v = ease(i as f32 / 100.0);
            assert!(v >= prev);
            prev = v;
        }
        assert_eq!(ease(-3.0), 0.0);
        assert_eq!(ease(4.0), 1.0);
        // slow at the ends
        assert!(ease(0.05) < 0.05);
    }

    #[test]
    fn straight_path_interpolates_by_length() {
        let p = PathCurve::new(&[pos2(0.0, 0.0), pos2(100.0, 0.0)]);
        assert_eq!(p.length(), 100.0);
        assert_eq!(p.at(0.0), pos2(0.0, 0.0));
        assert_eq!(p.at(0.25), pos2(25.0, 0.0));
        assert_eq!(p.at(1.0), pos2(100.0, 0.0));
        assert_eq!(p.at(7.0), pos2(100.0, 0.0), "clamped");
    }

    #[test]
    fn curve_passes_through_its_points() {
        let pts = [pos2(0.0, 0.0), pos2(50.0, 40.0), pos2(100.0, 0.0), pos2(150.0, 40.0)];
        let p = PathCurve::new(&pts);
        assert_eq!(p.at(0.0), pts[0]);
        assert!((p.at(1.0) - pts[3]).length() < 1e-3);
        // every control point is within a pixel of the sampled curve
        for q in &pts {
            let near = (0..=400).map(|i| (p.at(i as f32 / 400.0) - *q).length()).fold(f32::MAX, f32::min);
            assert!(near < 1.5, "{q:?} is {near} px from the curve");
        }
        assert!(p.length() > 150.0, "a wavy path is longer than its chord");
    }

    #[test]
    fn degenerate_paths_do_not_panic() {
        let p = PathCurve::new(&[pos2(5.0, 5.0)]);
        assert_eq!(p.at(0.5), pos2(5.0, 5.0));
        let p = PathCurve::new(&[pos2(5.0, 5.0), pos2(5.0, 5.0)]);
        assert_eq!(p.at(0.5), pos2(5.0, 5.0));
        assert_eq!(PathCurve::new(&[]).length(), 0.0);
    }

    #[test]
    fn move_duration_grows_with_distance() {
        assert_eq!(default_move_secs(0.0), 0.35);
        assert!(default_move_secs(800.0) > default_move_secs(100.0));
        assert_eq!(default_move_secs(1e6), 1.2);
    }
}
