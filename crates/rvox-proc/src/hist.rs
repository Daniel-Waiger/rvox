use rayon::prelude::*;
use rvox_core::{Histogram, Volume};

/// Raw-value statistics derived from a histogram.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub min: u32,
    pub max: u32,
    pub mean: f64,
    pub std_dev: f64,
    pub total: u64,
}

const BLOCK: usize = 1 << 30;
/// Elements per parallel task.
const TASK: usize = 1 << 22;

/// Add the values of `data` to `bins` (256 bins expected; extra values are
/// clamped into the last bin if `bins` is shorter). 4-way unrolled with
/// separate tables to avoid store-to-load dependencies on runs of equal values.
pub fn accumulate_u8(data: &[u8], bins: &mut [u64]) {
    if bins.is_empty() {
        return;
    }
    if bins.len() < 256 {
        let last = bins.len() - 1;
        for &v in data {
            bins[(v as usize).min(last)] += 1;
        }
        return;
    }
    for block in data.chunks(BLOCK) {
        let mut t = [[0u32; 256]; 4];
        let (body, rem) = block.as_chunks::<4>();
        for c in body {
            t[0][c[0] as usize] += 1;
            t[1][c[1] as usize] += 1;
            t[2][c[2] as usize] += 1;
            t[3][c[3] as usize] += 1;
        }
        for &v in rem {
            t[0][v as usize] += 1;
        }
        for (i, b) in bins.iter_mut().take(256).enumerate() {
            *b += t[0][i] as u64 + t[1][i] as u64 + t[2][i] as u64 + t[3][i] as u64;
        }
    }
}

/// Add the values of `data` to `bins` (65536 bins expected; clamped into the
/// last bin if `bins` is shorter).
pub fn accumulate_u16(data: &[u16], bins: &mut [u64]) {
    if bins.is_empty() {
        return;
    }
    if bins.len() < 65536 || data.len() < 1 << 17 {
        let last = bins.len() - 1;
        for &v in data {
            bins[(v as usize).min(last)] += 1;
        }
        return;
    }
    for block in data.chunks(BLOCK) {
        let mut a = vec![0u32; 65536];
        let mut b = vec![0u32; 65536];
        let (body, rem) = block.as_chunks::<2>();
        for c in body {
            a[c[0] as usize] += 1;
            b[c[1] as usize] += 1;
        }
        for &v in rem {
            a[v as usize] += 1;
        }
        for (i, out) in bins.iter_mut().take(65536).enumerate() {
            *out += a[i] as u64 + b[i] as u64;
        }
    }
}

/// Histogram of a whole volume, parallel over chunks with thread-local bins.
pub fn histogram(volume: &Volume) -> Histogram {
    let vt = volume.voxel_type();
    let nbins = vt.max_value() as usize + 1;
    let bins = if let Some(d) = volume.as_u8() {
        d.par_chunks(TASK)
            .fold(
                || vec![0u64; nbins],
                |mut acc, c| {
                    accumulate_u8(c, &mut acc);
                    acc
                },
            )
            .reduce_with(merge)
            .unwrap_or_else(|| vec![0u64; nbins])
    } else if let Some(d) = volume.as_u16() {
        d.par_chunks(TASK)
            .fold(
                || vec![0u64; nbins],
                |mut acc, c| {
                    accumulate_u16(c, &mut acc);
                    acc
                },
            )
            .reduce_with(merge)
            .unwrap_or_else(|| vec![0u64; nbins])
    } else {
        vec![0u64; nbins]
    };
    Histogram { voxel: vt, bins }
}

fn merge(mut a: Vec<u64>, b: Vec<u64>) -> Vec<u64> {
    for (x, y) in a.iter_mut().zip(&b) {
        *x += *y;
    }
    a
}

/// Min, max, mean and standard deviation (raw values). Empty histogram: all zero.
pub fn stats(h: &Histogram) -> Stats {
    let total: u64 = h.bins.iter().sum();
    if total == 0 {
        return Stats { min: 0, max: 0, mean: 0.0, std_dev: 0.0, total: 0 };
    }
    let min = h.bins.iter().position(|&c| c > 0).unwrap_or(0) as u32;
    let max = h.bins.iter().rposition(|&c| c > 0).unwrap_or(0) as u32;
    let n = total as f64;
    let mean = h.bins.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum::<f64>() / n;
    let var = h
        .bins
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let d = i as f64 - mean;
            d * d * c as f64
        })
        .sum::<f64>()
        / n;
    Stats { min, max, mean, std_dev: var.sqrt(), total }
}

fn percentile_in(bins: &[u64], start: usize, p: f64) -> u32 {
    let total: u64 = bins[start..].iter().sum();
    if total == 0 {
        return start as u32;
    }
    let p = if p.is_nan() { 0.0 } else { p.clamp(0.0, 100.0) };
    let target = ((total as f64 * p / 100.0).ceil() as u64).max(1);
    let mut cum = 0u64;
    for (i, &c) in bins.iter().enumerate().skip(start) {
        cum += c;
        if cum >= target {
            return i as u32;
        }
    }
    (bins.len() - 1) as u32
}

/// Smallest raw value `v` such that at least `p` percent (0..=100) of the
/// voxels are `<= v`. `p <= 0` gives the minimum value present. Empty histogram: 0.
pub fn percentile(h: &Histogram, p: f64) -> u32 {
    percentile_in(&h.bins, 0, p)
}

/// Display window `[lo, hi]` in normalised intensity from percentiles
/// `lo_pct`/`hi_pct` (0..=100). When the zero bin holds more than 20 % of all
/// voxels (air) and other values exist, it is excluded from the percentiles.
/// Always returns `0 <= lo < hi <= 1`.
pub fn auto_window(h: &Histogram, lo_pct: f64, hi_pct: f64) -> [f32; 2] {
    let max_v = h.voxel.max_value() as f32;
    let total: u64 = h.bins.iter().sum();
    if total == 0 || h.bins.len() < 2 {
        return [0.0, 1.0];
    }
    let zeros = h.bins[0];
    let start = if zeros as f64 > 0.2 * total as f64 && zeros < total { 1 } else { 0 };
    let (lo_p, hi_p) = if lo_pct <= hi_pct { (lo_pct, hi_pct) } else { (hi_pct, lo_pct) };
    let mut lo = percentile_in(&h.bins, start, lo_p);
    let mut hi = percentile_in(&h.bins, start, hi_p);
    if hi <= lo {
        if (hi as f32) < max_v {
            hi = lo + 1;
        } else {
            lo = hi - 1;
        }
    }
    [lo as f32 / max_v, hi as f32 / max_v]
}

/// Otsu's threshold (maximises between-class variance); class 0 is
/// `value <= threshold`. On a plateau of equal optima the midpoint is
/// returned. Empty or constant histogram: the minimum value present (or 0).
pub fn otsu_threshold(h: &Histogram) -> u32 {
    let total: u64 = h.bins.iter().sum();
    if total == 0 {
        return 0;
    }
    let st = stats(h);
    if st.min == st.max {
        return st.min;
    }
    let sum_all: f64 = h.bins.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let (mut w0, mut sum0) = (0f64, 0f64);
    let n = total as f64;
    let mut best = -1.0f64;
    let (mut first, mut last) = (st.min, st.min);
    for t in st.min..st.max {
        let c = h.bins[t as usize] as f64;
        w0 += c;
        sum0 += t as f64 * c;
        let w1 = n - w0;
        if w0 == 0.0 || w1 == 0.0 {
            continue;
        }
        let m0 = sum0 / w0;
        let m1 = (sum_all - sum0) / w1;
        let var = w0 * w1 * (m0 - m1) * (m0 - m1);
        if var > best * (1.0 + 1e-12) {
            best = var;
            first = t;
            last = t;
        } else if var >= best * (1.0 - 1e-12) {
            last = t;
        }
    }
    (first + last) / 2
}
