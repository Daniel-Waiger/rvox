//! Groups of specimens and their descriptive numbers.

use rvox_core::{Error, Result};

/// One group of specimens: a name and one number per specimen.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Group {
    pub name: String,
    pub values: Vec<f64>,
}

/// Descriptive numbers of one group. An empty group has `n = 0` and NaN everywhere else.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupSummary {
    pub name: String,
    pub n: usize,
    pub mean: f64,
    /// Sample standard deviation (divides by `n - 1`); NaN for `n < 2`.
    pub sd: f64,
    pub median: f64,
    pub q1: f64,
    pub q3: f64,
    pub min: f64,
    pub max: f64,
}

/// An error when any value of any group is NaN or infinite.
pub(crate) fn check_finite(groups: &[Group]) -> Result<()> {
    for g in groups {
        if let Some(i) = g.values.iter().position(|v| !v.is_finite()) {
            return Err(Error::invalid(format!("group \"{}\": the value of specimen {} is not a number or is infinite", g.name, i + 1)));
        }
    }
    Ok(())
}

/// Quartiles by linear interpolation between order statistics at position `(n - 1) * p`.
/// Non-finite values are an error. Empty groups are allowed.
pub fn summarize(groups: &[Group]) -> Result<Vec<GroupSummary>> {
    check_finite(groups)?;
    Ok(groups.iter().map(summarize_one).collect())
}

/// Summary of one group whose values are all finite.
fn summarize_one(g: &Group) -> GroupSummary {
    let mut sorted = g.values.clone();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    // Mean: the sum of all values divided by their number n.
    let mean = if n == 0 { f64::NAN } else { sorted.iter().sum::<f64>() / n as f64 };
    // Sample standard deviation: how far the values typically lie from their mean.
    // sd = sqrt( sum of (value - mean)^2 / (n - 1) ). It divides by n - 1, not n, because the
    // mean was estimated from the same values. Example: 2, 4, 6 -> mean 4, squares 4, 0, 4,
    // sum 8, divided by 2 = 4, square root 2.
    let sd = if n < 2 {
        f64::NAN
    } else {
        (sorted.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / (n - 1) as f64).sqrt()
    };
    let q = |p| quantile(&sorted, p).unwrap_or(f64::NAN);
    GroupSummary {
        name: g.name.clone(),
        n,
        mean,
        sd,
        median: q(0.5),
        q1: q(0.25),
        q3: q(0.75),
        min: sorted.first().copied().unwrap_or(f64::NAN),
        max: sorted.last().copied().unwrap_or(f64::NAN),
    }
}

/// The middle value (the mean of the two middle values when the count is even).
/// `None` for an empty list or when a value is NaN or infinite.
pub fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    quantile(&sorted, 0.5)
}

/// The value below which the share `p` (0 to 1) of an ascending list lies.
///
/// Formula: with `n` sorted values `x[0] ... x[n-1]`, take the position `h = (n - 1) * p`. If
/// `h` is a whole number the answer is `x[h]`; otherwise go the fraction `f` of the way from
/// the value below to the value above: `(1 - f) * x[lower] + f * x[lower + 1]`.
/// `p = 0.5` is the median, 0.25 and 0.75 are the quartiles.
/// Example: 1, 2, 3, 4 and `p = 0.25`: `h = 0.75`, so 1 + 0.75 of the step to 2 = 1.75.
///
/// `sorted` must be in ascending order. `None` when it is empty, holds a NaN or an infinite
/// value, or `p` is not between 0 and 1.
pub fn quantile(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() || !(0.0..=1.0).contains(&p) || sorted.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let h = (sorted.len() - 1) as f64 * p;
    let lower = h.floor() as usize;
    let upper = (lower + 1).min(sorted.len() - 1);
    let f = h - lower as f64;
    Some((1.0 - f) * sorted[lower] + f * sorted[upper])
}

/// Count per square millimetre of surface: `count / area_mm2`.
///
/// Why: a large specimen has more surface and may carry more particles for that reason
/// alone. Dividing by the measured area compares specimens of different size. Example: 120
/// particles on 40 mm² give 3 per mm². `None` when the area is not a positive finite number
/// or the result is not finite.
pub fn per_area(count: f64, area_mm2: f64) -> Option<f64> {
    if !area_mm2.is_finite() || area_mm2 <= 0.0 {
        return None;
    }
    Some(count / area_mm2).filter(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(name: &str, values: &[f64]) -> Group {
        Group { name: name.into(), values: values.to_vec() }
    }

    #[test]
    fn quartiles_of_four_values() {
        let s = summarize(&[group("A", &[4.0, 2.0, 1.0, 3.0])]).unwrap();
        let s = &s[0];
        assert_eq!((s.name.as_str(), s.n), ("A", 4));
        assert_eq!((s.q1, s.median, s.q3), (1.75, 2.5, 3.25));
        assert_eq!((s.min, s.max, s.mean), (1.0, 4.0, 2.5));
        assert!((s.sd - (5.0f64 / 3.0).sqrt()).abs() < 1e-12);
    }

    #[test]
    fn one_value_and_empty_group() {
        let s = summarize(&[group("one", &[7.0]), group("none", &[])]).unwrap();
        assert_eq!((s[0].n, s[0].median, s[0].q1, s[0].q3, s[0].min, s[0].max, s[0].mean), (1, 7.0, 7.0, 7.0, 7.0, 7.0, 7.0));
        assert!(s[0].sd.is_nan());
        assert_eq!(s[1].n, 0);
        for v in [s[1].mean, s[1].sd, s[1].median, s[1].q1, s[1].q3, s[1].min, s[1].max] {
            assert!(v.is_nan());
        }
        assert!(summarize(&[]).unwrap().is_empty());
    }

    #[test]
    fn non_finite_values_are_refused() {
        assert!(summarize(&[group("A", &[1.0, f64::NAN])]).is_err());
        assert!(summarize(&[group("A", &[f64::INFINITY])]).is_err());
    }

    #[test]
    fn median_and_quantile() {
        assert_eq!(median(&[5.0, 1.0, 3.0]), Some(3.0));
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(2.5));
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[1.0, f64::NAN]), None);
        let v = [10.0, 20.0, 30.0];
        assert_eq!(quantile(&v, 0.0), Some(10.0));
        assert_eq!(quantile(&v, 1.0), Some(30.0));
        assert_eq!(quantile(&v, 0.75), Some(25.0));
        assert_eq!(quantile(&v, 1.5), None);
        assert_eq!(quantile(&v, f64::NAN), None);
        assert_eq!(quantile(&[], 0.5), None);
        assert_eq!(quantile(&[f64::NEG_INFINITY, 1.0], 0.5), None);
    }

    #[test]
    fn counts_per_area() {
        assert_eq!(per_area(120.0, 40.0), Some(3.0));
        assert_eq!(per_area(0.0, 2.0), Some(0.0));
        assert_eq!(per_area(1.0, 0.0), None);
        assert_eq!(per_area(1.0, -2.0), None);
        assert_eq!(per_area(1.0, f64::NAN), None);
        assert_eq!(per_area(1.0, f64::INFINITY), None);
        assert_eq!(per_area(f64::NAN, 1.0), None);
        assert_eq!(per_area(1e308, 1e-308), None);
    }
}
