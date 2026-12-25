//! Layout numbers of a dot plot: a "nice" value axis and a beeswarm of the specimens.

use crate::summary::Group;

/// Horizontal distance of two neighbouring dot columns, as a share of the group band.
/// Draw dots with a diameter of at most this share so that they do not overlap. The step
/// becomes smaller only when a group needs more than 10 columns.
pub const DOT_STEP: f64 = 0.1;

/// A value axis: its ends and the positions of its tick marks (ascending).
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    pub min: f64,
    pub max: f64,
    pub ticks: Vec<f64>,
}

/// The position of one specimen in the dot plot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    /// Index of the group in the input.
    pub group: usize,
    /// Index of the specimen in `Group::values`.
    pub index: usize,
    /// -0.5..0.5 of the group band; 0 is the centre.
    pub x_offset: f64,
    pub value: f64,
}

/// A "nice" axis that contains `[lo, hi]` (and 0 when `include_zero`) with about `target`
/// intervals between ticks, on steps of 1, 2 or 5 times a power of ten.
///
/// The rule: take the rough step `(hi - lo) / target`, write it as `f * 10^e` with `f`
/// between 1 and 10, and round `f` UP to 1, 2, 5 or 10. The axis then starts at the last
/// multiple of the step at or below `lo` and ends at the first one at or above `hi`.
/// Example: 0 to 243 with target 5: rough step 48.6 = 4.86 * 10, rounded up to 50, so the
/// ticks are 0, 50, 100, 150, 200, 250.
///
/// Swapped ends are put in order. Ends that are not finite are ignored. An empty range is
/// widened by half of its value on each side (0 to 1 when the value is 0).
pub fn nice_axis(lo: f64, hi: f64, target: usize, include_zero: bool) -> Axis {
    // Far beyond any measurement; keeps the arithmetic below from overflowing.
    const LIMIT: f64 = 1e300;
    let (lo, hi) = match (lo.is_finite(), hi.is_finite()) {
        (true, true) => (lo, hi),
        (true, false) => (lo, lo),
        (false, true) => (hi, hi),
        (false, false) => (0.0, 0.0),
    };
    let (lo, hi) = (lo.clamp(-LIMIT, LIMIT), hi.clamp(-LIMIT, LIMIT));
    let (mut lo, mut hi) = (lo.min(hi), lo.max(hi));
    if include_zero {
        lo = lo.min(0.0);
        hi = hi.max(0.0);
    }
    // A range that is zero, or too small to be told apart at this size of numbers.
    if hi - lo <= lo.abs().max(hi.abs()) * 1e-9 || hi - lo < 1e-300 {
        let v = lo / 2.0 + hi / 2.0;
        (lo, hi) = if v.abs() < 1e-300 { (0.0, 1.0) } else { (v - v.abs() / 2.0, v + v.abs() / 2.0) };
    }

    let intervals = target.clamp(1, 100) as f64;
    // rough step = f * 10^exponent with 1 <= f < 10.
    let rough = hi / intervals - lo / intervals;
    let exponent = rough.log10().floor() as i32;
    let f = rough / 10f64.powi(exponent);
    let mantissa = if f <= 1.0 + 1e-9 {
        1.0
    } else if f <= 2.0 + 1e-9 {
        2.0
    } else if f <= 5.0 + 1e-9 {
        5.0
    } else {
        10.0
    };
    // Tick number i is i * mantissa * 10^exponent. Dividing by a power of ten for negative
    // exponents gives 0.6, not 0.6000000000000001.
    let value = |i: i64| {
        let whole = i as f64 * mantissa;
        if exponent >= 0 { whole * 10f64.powi(exponent) } else { whole / 10f64.powi(-exponent) }
    };
    let step = value(1);
    // The small 1e-9 keeps an end that already is a multiple of the step (up to rounding)
    // from adding one more tick.
    let first = (lo / step + 1e-9).floor() as i64;
    let last = (hi / step - 1e-9).ceil() as i64;
    let ticks: Vec<f64> = (first..=last).map(value).collect();
    Axis { min: value(first).min(lo), max: value(last).max(hi), ticks }
}

/// Beeswarm layout: every specimen gets one dot. Inside a group, dots whose values are
/// closer than `min_gap` (in value units) are moved sideways. Same input, same output (no
/// random jitter). Dots are returned group by group, in the order of the specimens. Values
/// that are not finite get no dot.
///
/// The offsets:
/// 1. Sort the values of a group. A "cluster" is a run of values in which each one is closer
///    than `min_gap` to the one before it.
/// 2. Going up through a cluster, each dot takes the first column in which the dot below is
///    at least `min_gap` away; a new column is opened if there is none.
/// 3. With `c` columns in the cluster, column number `k` (from 0) is placed at
///    `x_offset = (k - (c - 1) / 2) * step`, so the columns are symmetric around the centre.
///    Example: three equal values get -step, 0, +step; two get -step/2, +step/2.
///
/// `step` is [`DOT_STEP`], or `0.9 / (widest cluster - 1)` when that is smaller, so that all
/// offsets stay inside the band. Two dots of one group therefore differ by at least
/// `min_gap` in value or by at least `step` sideways. A `min_gap` that is NaN or not
/// positive moves nothing.
pub fn dot_layout(groups: &[Group], min_gap: f64) -> Vec<Dot> {
    let gap = if min_gap > 0.0 { min_gap } else { 0.0 };
    let mut dots: Vec<Dot> = Vec::new();
    // Offsets are first measured in columns from the centre; the step is applied at the end.
    let mut widest = 1usize;
    for (group, g) in groups.iter().enumerate() {
        let mut sorted: Vec<usize> = (0..g.values.len()).filter(|&i| g.values[i].is_finite()).collect();
        sorted.sort_by(|&i, &j| g.values[i].total_cmp(&g.values[j]).then(i.cmp(&j)));
        let first_of_group = dots.len();
        let mut start = 0;
        while start < sorted.len() {
            let mut end = start + 1;
            while end < sorted.len() && g.values[sorted[end]] - g.values[sorted[end - 1]] < gap {
                end += 1;
            }
            // Highest value placed so far in each column of this cluster.
            let mut tops: Vec<f64> = Vec::new();
            let mut columns = Vec::with_capacity(end - start);
            for &i in &sorted[start..end] {
                let v = g.values[i];
                let column = match tops.iter().position(|&top| v - top >= gap) {
                    Some(free) => {
                        tops[free] = v;
                        free
                    }
                    None => {
                        tops.push(v);
                        tops.len() - 1
                    }
                };
                columns.push(column);
            }
            widest = widest.max(tops.len());
            let centre = (tops.len() - 1) as f64 / 2.0;
            for (&index, &column) in sorted[start..end].iter().zip(&columns) {
                dots.push(Dot { group, index, x_offset: column as f64 - centre, value: g.values[index] });
            }
            start = end;
        }
        dots[first_of_group..].sort_by_key(|d| d.index);
    }
    let step = if widest > 1 { DOT_STEP.min(0.9 / (widest - 1) as f64) } else { DOT_STEP };
    for d in &mut dots {
        d.x_offset *= step;
    }
    dots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(values: &[f64]) -> Group {
        Group { name: "g".into(), values: values.to_vec() }
    }

    fn check_axis(a: &Axis, lo: f64, hi: f64) {
        assert!(a.min <= lo && a.max >= hi, "{a:?} does not hold {lo}..{hi}");
        assert!(a.ticks.len() >= 2, "{a:?}");
        assert!(a.ticks.windows(2).all(|w| w[1] > w[0]));
        assert!(a.ticks.iter().all(|t| t.is_finite()));
    }

    #[test]
    fn nice_axis_values() {
        let a = nice_axis(0.0, 243.0, 5, true);
        assert_eq!(a.ticks, [0.0, 50.0, 100.0, 150.0, 200.0, 250.0]);
        assert_eq!((a.min, a.max), (0.0, 250.0));
        // Zero is added.
        assert_eq!(nice_axis(188.0, 243.0, 5, true).ticks, a.ticks);
        // Zero is not added.
        assert_eq!(nice_axis(188.0, 243.0, 5, false).ticks, [180.0, 200.0, 220.0, 240.0, 260.0]);
        assert_eq!(nice_axis(-7.0, 3.0, 5, false).ticks, [-8.0, -6.0, -4.0, -2.0, 0.0, 2.0, 4.0]);
        assert_eq!(nice_axis(-243.0, -188.0, 5, true).ticks, [-250.0, -200.0, -150.0, -100.0, -50.0, 0.0]);
        assert_eq!(nice_axis(0.0, 1.0, 5, false).ticks, [0.0, 0.2, 0.4, 0.6, 0.8, 1.0]);
        assert_eq!(nice_axis(243.0, 0.0, 5, false), nice_axis(0.0, 243.0, 5, false));
    }

    #[test]
    fn nice_axis_edge_cases() {
        assert_eq!(nice_axis(0.0, 0.0, 5, false).ticks, [0.0, 0.2, 0.4, 0.6, 0.8, 1.0]);
        let a = nice_axis(100.0, 100.0, 5, false);
        check_axis(&a, 100.0, 100.0);
        assert_eq!((a.min, a.max), (40.0, 160.0));
        check_axis(&nice_axis(-4.0, -4.0, 5, false), -4.0, -4.0);
        assert_eq!(nice_axis(5.0, 5.0, 5, true).ticks, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        check_axis(&nice_axis(f64::NAN, f64::NAN, 5, false), 0.0, 0.0);
        check_axis(&nice_axis(f64::NAN, 7.0, 5, false), 7.0, 7.0);
        check_axis(&nice_axis(3.0, f64::INFINITY, 5, false), 3.0, 3.0);
        check_axis(&nice_axis(-1e308, 1e308, 5, false), -1e300, 1e300);
        check_axis(&nice_axis(1e18, 1e18 + 128.0, 5, false), 1e18, 1e18 + 128.0);
        check_axis(&nice_axis(0.0, 1e-320, 5, false), 0.0, 1e-320);
        check_axis(&nice_axis(1e-12, 3e-12, 4, false), 1e-12, 3e-12);
        check_axis(&nice_axis(0.0, 10.0, 0, false), 0.0, 10.0);
        assert!(nice_axis(0.0, 10.0, usize::MAX, false).ticks.len() <= 102);
    }

    /// No two dots of one group may be close both in value and sideways.
    fn check_separated(dots: &[Dot], gap: f64, step: f64) {
        for (i, a) in dots.iter().enumerate() {
            assert!((-0.5..=0.5).contains(&a.x_offset));
            for b in &dots[i + 1..] {
                if a.group == b.group {
                    assert!((a.value - b.value).abs() >= gap || (a.x_offset - b.x_offset).abs() >= step - 1e-12, "{a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn dots_rows_are_symmetric() {
        let d = dot_layout(&[group(&[5.0, 5.0, 5.0]), group(&[1.0, 1.0]), group(&[10.0, 20.0])], 1.0);
        let x: Vec<f64> = d.iter().map(|d| d.x_offset).collect();
        let s = DOT_STEP;
        assert_eq!(x, [-s, 0.0, s, -s / 2.0, s / 2.0, 0.0, 0.0]);
        assert_eq!(d.iter().map(|d| (d.group, d.index)).collect::<Vec<_>>(), [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (2, 0), (2, 1)]);
    }

    #[test]
    fn dots_never_overlap() {
        let values: Vec<f64> = (0..40).map(|i| f64::from((i * 17) % 23) * 0.4).collect();
        let g = [group(&values), group(&[3.0, 2.5, 9.0, 2.0, 1.4])];
        let d = dot_layout(&g, 1.0);
        assert_eq!(d.len(), 45);
        assert_eq!(d, dot_layout(&g, 1.0));
        check_separated(&d, 1.0, DOT_STEP);
        // A chain reuses columns instead of spreading ever wider.
        let chain: Vec<f64> = (0..30).map(|i| f64::from(i) * 0.6).collect();
        let d = dot_layout(&[group(&chain)], 1.0);
        check_separated(&d, 1.0, DOT_STEP);
        assert!(d.iter().all(|d| d.x_offset.abs() <= DOT_STEP / 2.0 + 1e-12));
    }

    #[test]
    fn dots_wide_rows_stay_in_the_band() {
        let d = dot_layout(&[group(&[1.0; 25])], 1.0);
        check_separated(&d, 1.0, 0.9 / 24.0);
        assert!((d[0].x_offset + 0.45).abs() < 1e-12 && (d[24].x_offset - 0.45).abs() < 1e-12);
    }

    #[test]
    fn dots_edge_cases() {
        assert!(dot_layout(&[], 1.0).is_empty());
        assert!(dot_layout(&[group(&[])], 1.0).is_empty());
        let d = dot_layout(&[group(&[f64::NAN, 2.0, f64::INFINITY])], 1.0);
        assert_eq!(d, [Dot { group: 0, index: 1, x_offset: 0.0, value: 2.0 }]);
        for gap in [0.0, -1.0, f64::NAN] {
            assert!(dot_layout(&[group(&[1.0, 1.0])], gap).iter().all(|d| d.x_offset == 0.0));
        }
        let d = dot_layout(&[group(&[1.0, 100.0])], f64::INFINITY);
        assert_eq!((d[0].x_offset, d[1].x_offset), (-DOT_STEP / 2.0, DOT_STEP / 2.0));
    }
}
