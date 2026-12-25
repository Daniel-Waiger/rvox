//! Geometry of the dot plot: value to height, group to position, which dot is under the pointer.
//! Pure functions; the drawing is in [`crate::compare`].

use egui::{Pos2, Rect};

/// Largest and smallest radius of a dot, in points.
pub const DOT_RADIUS: (f32, f32) = (5.5, 3.0);

/// The plot area with its value axis and its groups.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotGeometry {
    pub rect: Rect,
    pub min: f64,
    pub max: f64,
    pub groups: usize,
}

impl PlotGeometry {
    /// An axis with no extent, or with ends that are not numbers, is repaired.
    pub fn new(rect: Rect, min: f64, max: f64, groups: usize) -> Self {
        let min = if min.is_finite() { min } else { 0.0 };
        let max = if max.is_finite() && max > min { max } else { min + 1.0 };
        Self { rect, min, max, groups: groups.max(1) }
    }

    /// Height of a value on the screen.
    ///
    /// `y = bottom - (v - min) / (max - min) * height`: the share of the way up the axis, turned
    /// into pixels (screen y grows downwards, hence the minus). Example: axis 0 to 250 on 250 px
    /// with its bottom at 260, the value 100 is at 160.
    pub fn y(&self, v: f64) -> f32 {
        let t = ((v - self.min) / (self.max - self.min)).clamp(0.0, 1.0);
        let t = if t.is_finite() { t as f32 } else { 0.0 };
        self.rect.bottom() - t * self.rect.height()
    }

    /// Width of the band of one group.
    pub fn band(&self) -> f32 {
        self.rect.width() / self.groups as f32
    }

    /// Horizontal position of a dot: the middle of band number `group`, moved by `offset` bands.
    /// `x = left + (group + 0.5 + offset) * band`. Example: 3 groups on 300 px, group 1 with
    /// offset 0 is at 150 px, with offset -0.1 at 140 px.
    pub fn x(&self, group: usize, offset: f64) -> f32 {
        let offset = if offset.is_finite() { offset.clamp(-0.5, 0.5) as f32 } else { 0.0 };
        self.rect.left() + (group.min(self.groups - 1) as f32 + 0.5 + offset) * self.band()
    }

    /// Radius of the dots. Neighbours of a row are `DOT_STEP` = 0.1 of a band apart, so half of
    /// that keeps them from overlapping.
    pub fn dot_radius(&self) -> f32 {
        (self.band() * rvox_stats::DOT_STEP as f32 / 2.0).clamp(DOT_RADIUS.1, DOT_RADIUS.0)
    }
}

/// The dot under the pointer: the nearest centre within `reach` points, or `None`.
pub fn hit_dot(centres: &[Pos2], pointer: Pos2, reach: f32) -> Option<usize> {
    centres
        .iter()
        .enumerate()
        .map(|(i, c)| (i, c.distance(pointer)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    #[test]
    fn positions_by_hand() {
        let rect = Rect::from_min_size(Pos2::new(50.0, 10.0), vec2(300.0, 250.0));
        let g = PlotGeometry::new(rect, 0.0, 250.0, 3);
        assert_eq!(g.y(0.0), 260.0);
        assert_eq!(g.y(100.0), 160.0);
        assert_eq!(g.y(250.0), 10.0);
        assert_eq!(g.y(9999.0), 10.0);
        assert_eq!(g.band(), 100.0);
        assert_eq!(g.x(0, 0.0), 100.0);
        assert_eq!(g.x(1, -0.1), 190.0);
        assert_eq!(g.x(9, 0.0), 300.0);
        assert_eq!(g.dot_radius(), 5.0);
        assert_eq!(PlotGeometry::new(rect, 0.0, 1.0, 30).dot_radius(), DOT_RADIUS.1);
    }

    #[test]
    fn bad_axis_and_hit_test() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0));
        let g = PlotGeometry::new(rect, f64::NAN, f64::NAN, 0);
        assert_eq!((g.min, g.max, g.groups), (0.0, 1.0, 1));
        assert!(g.y(f64::NAN).is_finite() && g.x(0, f64::NAN).is_finite());
        let c = [Pos2::new(10.0, 10.0), Pos2::new(20.0, 10.0)];
        assert_eq!(hit_dot(&c, Pos2::new(16.0, 10.0), 8.0), Some(1));
        assert_eq!(hit_dot(&c, Pos2::new(12.0, 10.0), 8.0), Some(0));
        assert_eq!(hit_dot(&c, Pos2::new(60.0, 60.0), 8.0), None);
        assert_eq!(hit_dot(&[], Pos2::ZERO, 8.0), None);
    }
}
