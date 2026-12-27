//! Do two scans have the same grey scale?
//!
//! The classifier sees the stored grey values (see the feature window of the program): a
//! classifier that was trained on one scan is right on another one only when one material has
//! about the same grey value in both. This module measures that, and changes nothing.
//!
//! Two sources:
//!
//! * the grey window of the reconstruction, when the log of the scanner gives it
//!   ("Minimum / Maximum for CS to Image Conversion"): two different windows give two grey
//!   scales, whatever the specimen is;
//! * two levels of the grey histogram of the whole volume: the histogram is cut in a darker
//!   and a brighter part (Otsu's threshold, the cut that makes the two parts differ most),
//!   and the MEDIAN grey value of each part is taken. In a scan with air around a specimen
//!   these are the typical values of the air and of the bulk of the material. A median does
//!   not move when the part gets larger or smaller, and a few very bright voxels do not move
//!   it either; a window fitted to percentiles of the whole volume does both.

use rvox_core::{Error, Histogram, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// A level that moved by more than this share of the contrast is a warning.
pub const GREY_LIMIT: f32 = 0.10;
/// The contrast is taken as at least this (on the 0..1 scale), so that a scan of one grey
/// value does not turn tiny differences into large shares.
pub const MIN_CONTRAST: f32 = 0.05;

/// The grey levels of one scan, on a scale from 0 to 1 of the data type.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GreyProfile {
    /// Median grey value of the darker part: the background, for example air.
    pub low: f32,
    /// Median grey value of the brighter part: the bulk of the material.
    pub high: f32,
    /// Grey window of the reconstruction, from the log of the scanner.
    pub window: Option<[f64; 2]>,
}

/// How far a scan is from the scans that it is compared with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GreyDifference {
    /// Levels of the scan and of the references (median of their values).
    pub low: [f32; 2],
    pub high: [f32; 2],
    /// Larger move of the two levels, as a share of the contrast of the references.
    pub shift: f32,
    /// The log gives a grey window that none of the references has: (scan, a reference).
    pub window: Option<[[f64; 2]; 2]>,
}

impl GreyDifference {
    /// The grey scales are not the same.
    pub fn differs(&self) -> bool {
        self.shift > GREY_LIMIT || self.window.is_some()
    }
}

/// The value of an entry of the scanner log whose key ends with `name` (any section, upper
/// and lower case do not matter), as a number. A decimal comma is read as a point.
fn log_number(properties: &BTreeMap<String, String>, name: &str) -> Option<f64> {
    let (_, value) = properties.iter().find(|(k, _)| {
        let key = k.rsplit('/').next().unwrap_or(k);
        key.trim().eq_ignore_ascii_case(name)
    })?;
    value.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The grey window of the reconstruction that the log gives.
fn log_window(properties: &BTreeMap<String, String>) -> Option<[f64; 2]> {
    let lo = log_number(properties, "Minimum for CS to Image Conversion")?;
    let hi = log_number(properties, "Maximum for CS to Image Conversion")?;
    (hi > lo).then_some([lo, hi])
}

/// Otsu's threshold: the last bin of the darker part. The cut with the largest
/// `w0 * w1 * (mean0 - mean1)^2`, where `w` is the number of voxels and `mean` the mean bin
/// of each part. `None` when all voxels are in one bin.
fn otsu(bins: &[u64]) -> Option<usize> {
    let total: f64 = bins.iter().map(|&n| n as f64).sum();
    let sum: f64 = bins.iter().enumerate().map(|(i, &n)| i as f64 * n as f64).sum();
    let (mut w0, mut s0) = (0.0f64, 0.0f64);
    let mut best: Option<(usize, f64)> = None;
    for (i, &n) in bins.iter().enumerate() {
        w0 += n as f64;
        s0 += i as f64 * n as f64;
        let w1 = total - w0;
        if w0 == 0.0 || w1 <= 0.0 {
            continue;
        }
        let d = s0 / w0 - (sum - s0) / w1;
        let between = w0 * w1 * d * d;
        if best.is_none_or(|b| between > b.1) {
            best = Some((i, between));
        }
    }
    best.map(|b| b.0)
}

/// The bin that holds the middle voxel of the bins (counted from `first`).
fn median_bin(bins: &[u64], first: usize) -> Option<usize> {
    let total: u64 = bins.iter().sum();
    let mut seen = 0;
    for (i, &n) in bins.iter().enumerate() {
        seen += n;
        if n > 0 && seen * 2 >= total {
            return Some(first + i);
        }
    }
    None
}

/// The grey levels of a volume from its histogram and the properties of its log. `None` when
/// the histogram is empty.
pub fn grey_profile(histogram: &Histogram, properties: &BTreeMap<String, String>) -> Option<GreyProfile> {
    let bins = &histogram.bins;
    let top = bins.len().checked_sub(1).filter(|&t| t > 0)? as f32;
    let (low, high) = match otsu(bins) {
        Some(t) => (median_bin(&bins[..=t], 0)?, median_bin(&bins[t + 1..], t + 1)?),
        None => {
            let only = median_bin(bins, 0)?;
            (only, only)
        }
    };
    Some(GreyProfile { low: low as f32 / top, high: high as f32 / top, window: log_window(properties) })
}

/// Median of a few numbers (the mean of the two middle ones for an even count).
fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

/// Two windows of the log are the same when both ends agree to 0.5 % of the window.
fn same_window(a: [f64; 2], b: [f64; 2]) -> bool {
    let tolerance = 0.005 * (b[1] - b[0]).abs();
    (a[0] - b[0]).abs() <= tolerance && (a[1] - b[1]).abs() <= tolerance
}

/// Compare the grey levels of a scan with those of the scans a classifier learned from.
/// `None` without a reference.
///
/// Formula: `shift = max(|low - low_ref|, |high - high_ref|) / max(high_ref - low_ref, 0.05)`,
/// where `_ref` is the median over the references. Example: references with air 0.10 and
/// material 0.50 (contrast 0.40) and a scan with air 0.11 and material 0.60 give
/// `max(0.01, 0.10) / 0.40 = 0.25`, a quarter of the contrast: a warning.
pub fn grey_difference(scan: &GreyProfile, references: &[GreyProfile]) -> Option<GreyDifference> {
    if references.is_empty() {
        return None;
    }
    let low = median(references.iter().map(|r| r.low).collect());
    let high = median(references.iter().map(|r| r.high).collect());
    let contrast = (high - low).max(MIN_CONTRAST);
    let shift = (scan.low - low).abs().max((scan.high - high).abs()) / contrast;
    let windows: Vec<[f64; 2]> = references.iter().filter_map(|r| r.window).collect();
    let window = scan
        .window
        .filter(|&w| !windows.is_empty() && !windows.iter().any(|&r| same_window(w, r)))
        .map(|w| [w, windows[0]]);
    Some(GreyDifference { low: [scan.low, low], high: [scan.high, high], shift, window })
}

impl GreyProfile {
    pub fn save(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec(self).map_err(|e| Error::other(format!("cannot encode the grey levels: {e}")))?;
        crate::samples::write_then_rename(path, &bytes)
    }

    /// Read a file of [`save`](Self::save); `None` when it is not there or not usable.
    pub fn load(path: &Path) -> Option<Self> {
        let p: Self = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        (p.low.is_finite() && p.high.is_finite()).then_some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::VoxelType;

    /// A histogram with `n` voxels around each given bin (a narrow peak).
    fn peaks(levels: &[(usize, u64)]) -> Histogram {
        let mut h = Histogram::new(VoxelType::U8);
        for &(at, n) in levels {
            h.bins[at - 1] += n / 4;
            h.bins[at] += n / 2;
            h.bins[at + 1] += n / 4;
        }
        h
    }

    fn profile(h: &Histogram) -> GreyProfile {
        grey_profile(h, &BTreeMap::new()).unwrap()
    }

    #[test]
    fn levels_do_not_follow_the_amount_of_material() {
        // Air at 25, material at 128: with little and with much material, and with a few very
        // bright voxels.
        let little = profile(&peaks(&[(25, 1_000_000), (128, 20_000)]));
        let much = profile(&peaks(&[(25, 300_000), (128, 700_000)]));
        let bright = profile(&peaks(&[(25, 600_000), (128, 400_000), (250, 400)]));
        for p in [little, much, bright] {
            assert_eq!((p.low, p.high), (25.0 / 255.0, 128.0 / 255.0), "{p:?}");
        }
        let d = grey_difference(&much, &[little, bright]).unwrap();
        assert_eq!(d.shift, 0.0);
        assert!(!d.differs());
    }

    #[test]
    fn another_grey_scale_is_noticed() {
        let reference = profile(&peaks(&[(25, 800_000), (128, 200_000)]));
        // The same specimen reconstructed with a narrower window: every value 25 % higher.
        let other = profile(&peaks(&[(31, 800_000), (160, 200_000)]));
        let d = grey_difference(&other, &[reference]).unwrap();
        assert!((d.shift - 32.0 / 103.0).abs() < 1e-4, "{d:?}");
        assert!(d.differs());
        // A small move stays below the limit.
        let close = profile(&peaks(&[(26, 800_000), (132, 200_000)]));
        assert!(!grey_difference(&close, &[reference]).unwrap().differs());
        assert_eq!(grey_difference(&close, &[]), None);
    }

    #[test]
    fn the_window_of_the_log_counts() {
        let log = |lo: &str, hi: &str| {
            BTreeMap::from([
                ("Reconstruction/Minimum for CS to Image Conversion".to_string(), lo.to_string()),
                ("Reconstruction/Maximum for CS to Image Conversion".to_string(), hi.to_string()),
            ])
        };
        let h = peaks(&[(25, 800_000), (128, 200_000)]);
        let a = grey_profile(&h, &log("0.000000", "0.060000")).unwrap();
        let comma = grey_profile(&h, &log("0,0", "0,06")).unwrap();
        let b = grey_profile(&h, &log("0.000000", "0.050000")).unwrap();
        assert_eq!(a.window, Some([0.0, 0.06]));
        assert!(!grey_difference(&comma, &[a]).unwrap().differs());
        let d = grey_difference(&b, &[a]).unwrap();
        assert_eq!((d.shift, d.window), (0.0, Some([[0.0, 0.05], [0.0, 0.06]])));
        assert!(d.differs());
        // Without a window on one side only the levels count.
        assert!(!grey_difference(&profile(&h), &[a]).unwrap().differs());
        assert_eq!(grey_profile(&h, &log("0.06", "0.06")).unwrap().window, None);
    }

    #[test]
    fn one_grey_value_and_the_file() {
        let mut h = Histogram::new(VoxelType::U16);
        h.bins[1000] = 5;
        let p = profile(&h);
        assert_eq!(p.low, p.high);
        assert_eq!(grey_profile(&Histogram::new(VoxelType::U8), &BTreeMap::new()), None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.grey.json");
        p.save(&path).unwrap();
        assert_eq!(GreyProfile::load(&path), Some(p));
        assert_eq!(GreyProfile::load(&dir.path().join("none")), None);
    }
}
