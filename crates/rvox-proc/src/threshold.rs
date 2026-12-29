//! Thresholds found from a histogram. The methods are those of [`ThresholdMethod`].
//!
//! Words used below: the histogram gives the number of voxels `h(v)` of each raw value `v`;
//! `p(v)` is that number divided by all voxels. A threshold `t` cuts the values into the lower
//! class `v <= t` and the upper class `v > t`.
//!
//! Every method gives exactly [`ThresholdMethod::thresholds`] values in rising order (equal
//! values are possible). When several thresholds split the voxels in the same way (there are no
//! voxels between them), Otsu, Otsu with 3 classes, Li and Yen take the middle of that stretch.
//!
//! Special cases, the same for all methods: an empty histogram gives all 0. A histogram with no
//! more different values than the method has classes gives the values but the largest one,
//! filled up with the largest one; so one grey value `v` only gives `v`, and everything then
//! lies in the lowest class.

use rvox_core::{Histogram, KeptRange, ThresholdMethod, threshold::KMEANS_CLASSES};

/// The values that occur, in rising order, with sums from the start.
struct Levels {
    value: Vec<u32>,
    count: Vec<u64>,
    /// `n[i]` = voxels of the levels before `i`.
    n: Vec<f64>,
    /// `s[i]` = sum of their values.
    s: Vec<f64>,
}

impl Levels {
    fn new(h: &Histogram) -> Self {
        let mut l = Levels { value: Vec::new(), count: Vec::new(), n: vec![0.0], s: vec![0.0] };
        for (v, &c) in h.bins.iter().enumerate().filter(|&(_, &c)| c > 0) {
            l.value.push(v as u32);
            l.count.push(c);
            l.n.push(l.n[l.n.len() - 1] + c as f64);
            l.s.push(l.s[l.s.len() - 1] + v as f64 * c as f64);
        }
        l
    }

    fn len(&self) -> usize {
        self.value.len()
    }

    /// Voxels and sum of values of the levels `from..to`.
    fn part(&self, from: usize, to: usize) -> (f64, f64) {
        (self.n[to] - self.n[from], self.s[to] - self.s[from])
    }

    /// The threshold between level `i` and level `i + 1`: the middle of the gap.
    fn cut(&self, i: usize) -> u32 {
        (self.value[i] + self.value[i + 1] - 1) / 2
    }

    /// The cut with the largest `score(i)` (levels `..=i` are the lower class). Equal scores:
    /// the middle of the first and the last of them.
    fn best_cut(&self, score: impl Fn(usize) -> f64) -> u32 {
        let (mut best, mut first, mut last) = (f64::NEG_INFINITY, 0, 0);
        for i in 0..self.len() - 1 {
            let v = score(i);
            let slack = 1e-12 * best.abs();
            if best == f64::NEG_INFINITY || v > best + slack {
                (best, first, last) = (v, i, i);
            } else if v >= best - slack {
                last = i;
            }
        }
        (self.value[first] + self.value[last + 1] - 1) / 2
    }
}

/// The thresholds of `method` for the histogram `h`. See the module text for the form of the
/// result. A number of k-means classes outside 2 to 6 is moved into that range.
pub fn auto_thresholds(h: &Histogram, method: ThresholdMethod) -> Vec<u32> {
    let n = method.thresholds();
    let l = Levels::new(h);
    // As many classes as levels, or more: every level is a class of its own.
    if l.len() <= n + 1 {
        let top = l.value.last().copied().unwrap_or(0);
        let mut out = l.value[..l.len().saturating_sub(1)].to_vec();
        out.resize(n, top);
        return out;
    }
    match method {
        ThresholdMethod::Otsu => vec![crate::otsu_threshold(h)],
        ThresholdMethod::MultiOtsu => multi_otsu(&l),
        ThresholdMethod::Triangle => vec![triangle(h)],
        ThresholdMethod::Li => vec![li(&l)],
        ThresholdMethod::Yen => vec![yen(&l)],
        ThresholdMethod::KMeans { k } => kmeans(&l, usize::from(k.clamp(*KMEANS_CLASSES.start(), *KMEANS_CLASSES.end()))),
    }
}

/// Voxels whose value is in `range`, as a fraction of all voxels (0 for an empty histogram).
/// It is the fraction of a mask without clean-up steps, found without the mask.
pub fn fraction_in_range(h: &Histogram, range: KeptRange) -> f64 {
    let total = h.total();
    if total == 0 {
        return 0.0;
    }
    let from = (range.min as usize).min(h.bins.len());
    let to = (range.max as usize).saturating_add(1).min(h.bins.len()).max(from);
    h.bins[from..to].iter().sum::<u64>() as f64 / total as f64
}

/// Otsu's method with two thresholds (N. Otsu 1979; the form with several thresholds after
/// P.-S. Liao, T.-S. Chen and P.-C. Chung 2001). The two thresholds make the variance between
/// the three class means as large as possible, that is, the sum over the classes of
/// `(sum of values)^2 / (number of voxels)` as large as possible.
///
/// The search is exact. For a lower class that ends at level `i`, the best end `j` of the middle
/// class never moves back when the end of the lower class moves up (the sum of squares in one
/// dimension), so halving the range of the lower class finds all of them in about n log n steps.
fn multi_otsu(l: &Levels) -> Vec<u32> {
    let n = l.len();
    let score = |from: usize, to: usize| {
        let (count, sum) = l.part(from, to);
        sum * sum / count
    };
    // best_low[j] = best (score, end of the lower class) for two classes over the levels ..=j.
    let mut best_low = vec![(f64::NEG_INFINITY, 0usize); n];
    // Levels ..=j in two classes, j in from..=to; the lower class ends at a level in lo..=hi.
    fn solve(
        best: &mut [(f64, usize)],
        (from, to): (usize, usize),
        (lo, hi): (usize, usize),
        value: &dyn Fn(usize, usize) -> f64,
    ) {
        if from > to {
            return;
        }
        let j = (from + to) / 2;
        let mut found = (f64::NEG_INFINITY, lo);
        for i in lo..=hi.min(j - 1) {
            let v = value(i, j);
            if v > found.0 {
                found = (v, i);
            }
        }
        best[j] = found;
        if j > from {
            solve(best, (from, j - 1), (lo, found.1), value);
        }
        solve(best, (j + 1, to), (found.1, hi), value);
    }
    solve(&mut best_low, (1, n - 2), (0, n - 3), &|i, j| score(0, i + 1) + score(i + 1, j + 1));
    let mut found = (f64::NEG_INFINITY, 0);
    for (j, low) in best_low.iter().enumerate().take(n - 1).skip(1) {
        let v = low.0 + score(j + 1, n);
        if v > found.0 {
            found = (v, j);
        }
    }
    let upper = found.1;
    vec![l.cut(best_low[upper].1), l.cut(upper)]
}

/// The triangle method (G. W. Zack, W. E. Rogers and S. A. Latt 1977). A straight line is drawn
/// from the top of the highest bin of the histogram to the top of the last bin with voxels, on
/// the side where that end is farther from the peak. The threshold is the value whose bin lies
/// farthest below the line (measured at a right angle to it). It suits one large peak with a
/// long tail.
fn triangle(h: &Histogram) -> u32 {
    let first = h.bins.iter().position(|&c| c > 0).unwrap_or(0);
    let last = h.bins.iter().rposition(|&c| c > 0).unwrap_or(0);
    let mut peak = first;
    for v in first..=last {
        if h.bins[v] > h.bins[peak] {
            peak = v;
        }
    }
    let end = if peak - first > last - peak { first } else { last };
    let (px, py) = (peak as f64, h.bins[peak] as f64);
    let (dx, dy) = (end as f64 - px, h.bins[end] as f64 - py);
    // The distance of (v, h(v)) from the line is |cross product| / length of the line; the
    // length is the same for all v. It is positive for points below the line.
    let below = |v: usize| {
        let cross = dx * (h.bins[v] as f64 - py) - dy * (v as f64 - px);
        -cross * dx.signum()
    };
    let (mut best, mut found) = (0.0, (peak + end) / 2);
    for v in peak.min(end)..=peak.max(end) {
        let d = below(v);
        if d > best {
            (best, found) = (d, v);
        }
    }
    found as u32
}

/// Minimum cross-entropy (C. H. Li and C. K. Lee 1993; C. H. Li and P. K. S. Tam 1998 give a
/// fast iteration, here the minimum is searched directly). Every voxel is replaced by the mean
/// of its class; the threshold makes the cross-entropy between the scan and that two-value
/// picture smallest. Up to a constant this is: make
/// `S_low * ln(mean_low) + S_high * ln(mean_high)` largest, `S` being the sum of the grey
/// levels of a class. As in the paper the grey levels start at 1: level = raw value + 1.
fn li(l: &Levels) -> u32 {
    let term = |from: usize, to: usize| {
        let (count, sum) = l.part(from, to);
        let levels = sum + count;
        levels * (levels / count).ln()
    };
    l.best_cut(|i| term(0, i + 1) + term(i + 1, l.len()))
}

/// The maximum correlation method (J.-C. Yen, F.-J. Chang and S. Chang 1995). With `P` the
/// fraction of voxels in the lower class, `A` the sum of `p(v)^2` over the lower class and `B`
/// the same over the upper class, the threshold makes
/// `-ln(A * B) + 2 * ln(P * (1 - P))` largest.
fn yen(l: &Levels) -> u32 {
    let total = l.n[l.len()];
    let square = |c: u64| (c as f64 / total).powi(2);
    // upper[i] = sum of p^2 of the levels i.. (summed from the top, so that no difference of
    // two nearly equal numbers is taken).
    let mut upper = vec![0.0; l.len() + 1];
    for i in (0..l.len()).rev() {
        upper[i] = upper[i + 1] + square(l.count[i]);
    }
    let lower: Vec<f64> = l
        .count
        .iter()
        .scan(0.0, |sum, &c| {
            *sum += square(c);
            Some(*sum)
        })
        .collect();
    l.best_cut(|i| {
        let (below, _) = l.part(0, i + 1);
        let (above, _) = l.part(i + 1, l.len());
        -(lower[i] * upper[i + 1]).ln() + 2.0 * ((below / total) * (above / total)).ln()
    })
}

/// k-means of the grey values (S. P. Lloyd 1957, published 1982), in one dimension on the bins
/// of the histogram. Start: centre `j` (from 0) is the value at the quantile `(j + 0.5) / k`,
/// moved where needed so that all centres differ. Then each value goes to its nearest centre
/// (the lower one when both are as near) and each centre becomes the mean of its voxels, until
/// nothing changes. The thresholds lie half way between neighbouring centres, rounded down.
/// The result is a local optimum that depends on the start; it is the same on every run.
fn kmeans(l: &Levels, k: usize) -> Vec<u32> {
    let n = l.len();
    let total = l.n[n];
    let mut index = Vec::with_capacity(k);
    for j in 0..k {
        let target = total * (j as f64 + 0.5) / k as f64;
        // The level that holds the voxel of this quantile.
        let at = l.n[1..].partition_point(|&sum| sum < target).min(n - 1);
        let above_previous = index.last().map_or(0, |&i: &usize| i + 1);
        index.push(at.clamp(above_previous, n - k + j));
    }
    let mut centre: Vec<f64> = index.iter().map(|&i| f64::from(l.value[i])).collect();
    let mut bounds = vec![0usize; k + 1];
    bounds[k] = n;
    // The split cannot repeat without end; the limit only guards against rounding.
    for _ in 0..10_000 {
        let mut changed = false;
        for j in 1..k {
            let mid = (centre[j - 1] + centre[j]) / 2.0;
            let to = l.value.partition_point(|&v| f64::from(v) <= mid);
            changed |= bounds[j] != to;
            bounds[j] = to;
        }
        if !changed {
            break;
        }
        for (j, c) in centre.iter_mut().enumerate() {
            let (count, sum) = l.part(bounds[j], bounds[j + 1].max(bounds[j]));
            // A class without voxels keeps its centre.
            if count > 0.0 {
                *c = sum / count;
            }
        }
    }
    centre.windows(2).map(|w| ((w[0] + w[1]) / 2.0).floor() as u32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::VoxelType;

    fn hist(pairs: &[(u32, u64)]) -> Histogram {
        let mut h = Histogram::new(VoxelType::U8);
        for &(v, c) in pairs {
            h.bins[v as usize] += c;
        }
        h
    }

    /// Bell curves (mean, width, height) on an 8-bit or 16-bit axis.
    fn bells(voxel: VoxelType, peaks: &[(f64, f64, f64)]) -> Histogram {
        let mut h = Histogram::new(voxel);
        for (v, b) in h.bins.iter_mut().enumerate() {
            let sum: f64 = peaks.iter().map(|&(m, s, a)| a * (-((v as f64 - m) / s).powi(2) / 2.0).exp()).sum();
            *b = sum.round() as u64;
        }
        h
    }

    /// Small pseudo-random histograms with gaps.
    fn random_histograms() -> impl Iterator<Item = Histogram> {
        let mut state = 99u64;
        (0..300).map(move |_| {
            let mut next = |n: u64| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (state >> 33) % n
            };
            let mut h = Histogram::new(VoxelType::U8);
            for _ in 0..3 + next(20) {
                h.bins[next(256) as usize] += 1 + next(500);
            }
            h
        })
    }

    #[test]
    fn two_equal_bells_split_in_the_middle() {
        for (voxel, scale) in [(VoxelType::U8, 1.0), (VoxelType::U16, 200.0)] {
            let h = bells(voxel, &[(60.0 * scale, 8.0 * scale, 1e5), (180.0 * scale, 8.0 * scale, 1e5)]);
            let mid = 120.0 * scale;
            for m in [ThresholdMethod::Otsu, ThresholdMethod::KMeans { k: 2 }, ThresholdMethod::Yen] {
                let t = auto_thresholds(&h, m);
                assert!((f64::from(t[0]) - mid).abs() <= scale.max(1.0), "{voxel:?} {m:?}: {t:?}");
            }
            let otsu = auto_thresholds(&h, ThresholdMethod::Otsu)[0];
            let two = auto_thresholds(&h, ThresholdMethod::KMeans { k: 2 })[0];
            assert!(otsu.abs_diff(two) <= 1, "{otsu} {two}");
        }
    }

    #[test]
    fn three_and_more_classes_split_between_the_bells() {
        for (voxel, s) in [(VoxelType::U8, 1.0), (VoxelType::U16, 250.0)] {
            let h = bells(voxel, &[(40.0 * s, 6.0 * s, 1e5), (120.0 * s, 6.0 * s, 1e5), (200.0 * s, 6.0 * s, 1e5)]);
            for m in [ThresholdMethod::MultiOtsu, ThresholdMethod::KMeans { k: 3 }] {
                let t = auto_thresholds(&h, m);
                let near = |v: u32, want: f64| (f64::from(v) - want * s).abs() <= s.max(1.0);
                assert!(near(t[0], 80.0) && near(t[1], 160.0), "{voxel:?} {m:?}: {t:?}");
            }
        }
        let spikes = hist(&[(10, 5), (50, 5), (90, 5), (130, 5), (170, 5), (210, 5), (250, 5)]);
        for k in 2..=6 {
            let t = auto_thresholds(&spikes, ThresholdMethod::KMeans { k });
            assert_eq!(t.len(), usize::from(k) - 1);
            assert!(t.windows(2).all(|w| w[0] < w[1]), "{k}: {t:?}");
        }
    }

    #[test]
    fn multi_otsu_is_the_best_of_all_pairs() {
        for h in random_histograms() {
            let l = Levels::new(&h);
            if l.len() <= 3 {
                continue;
            }
            let score = |t: &[u32]| {
                let mut classes = [(0.0, 0.0); 3];
                for (v, &c) in h.bins.iter().enumerate() {
                    let k = t.iter().filter(|&&t| v as u32 > t).count();
                    classes[k].0 += c as f64;
                    classes[k].1 += c as f64 * v as f64;
                }
                classes.iter().filter(|c| c.0 > 0.0).map(|c| c.1 * c.1 / c.0).sum::<f64>()
            };
            let mut best: f64 = 0.0;
            for (i, &a) in l.value.iter().enumerate() {
                for &b in &l.value[i + 1..] {
                    best = best.max(score(&[a, b]));
                }
            }
            let got = score(&auto_thresholds(&h, ThresholdMethod::MultiOtsu));
            assert!(got >= best * (1.0 - 1e-12), "{got} < {best}: {:?} {:?}", l.value, l.count);
        }
    }

    #[test]
    fn li_and_yen_are_the_best_of_all_cuts() {
        for h in random_histograms() {
            if Levels::new(&h).len() <= 2 {
                continue;
            }
            let total = h.total() as f64;
            // The formulas as written in the papers, summed over the bins.
            let li_cost = |t: u32| {
                let mut cost = 0.0;
                for side in [0..=t as usize, t as usize + 1..=255] {
                    let n: f64 = side.clone().map(|v| h.bins[v] as f64).sum();
                    let mean = side.clone().map(|v| h.bins[v] as f64 * (v + 1) as f64).sum::<f64>() / n;
                    for v in side {
                        let level = (v + 1) as f64;
                        cost += h.bins[v] as f64 * level * (level / mean).ln();
                    }
                }
                cost
            };
            let yen_gain = |t: u32| {
                let (low, high) = h.bins.split_at(t as usize + 1);
                let p: f64 = low.iter().sum::<u64>() as f64 / total;
                let square = |part: &[u64]| part.iter().map(|&c| (c as f64 / total).powi(2)).sum::<f64>();
                -(square(low) * square(high)).ln() + 2.0 * (p * (1.0 - p)).ln()
            };
            let cuts: Vec<u32> = {
                let s = crate::stats(&h);
                (s.min..s.max).collect()
            };
            let low = cuts.iter().map(|&t| li_cost(t)).fold(f64::INFINITY, f64::min);
            let high = cuts.iter().map(|&t| yen_gain(t)).fold(f64::NEG_INFINITY, f64::max);
            let li_t = auto_thresholds(&h, ThresholdMethod::Li)[0];
            let yen_t = auto_thresholds(&h, ThresholdMethod::Yen)[0];
            assert!(li_cost(li_t) <= low + 1e-6 * low.abs().max(1.0), "Li {li_t}: {} {low}", li_cost(li_t));
            assert!(yen_gain(yen_t) >= high - 1e-9 * high.abs().max(1.0), "Yen {yen_t}: {} {high}", yen_gain(yen_t));
        }
    }

    #[test]
    fn triangle_finds_the_foot_of_the_peak() {
        // A peak at 20 and a low, flat tail to 200: the point farthest below the line is where
        // the peak has fallen to the tail.
        let mut pairs = vec![(19, 500), (20, 1000), (21, 500)];
        pairs.extend((22..=200).map(|v| (v, 10)));
        assert_eq!(auto_thresholds(&hist(&pairs), ThresholdMethod::Triangle), [22]);
        // The mirror image: the tail is on the low side.
        let mirrored: Vec<(u32, u64)> = pairs.iter().map(|&(v, c)| (255 - v, c)).collect();
        assert_eq!(auto_thresholds(&hist(&mirrored), ThresholdMethod::Triangle), [233]);
    }

    #[test]
    fn small_histograms_have_defined_results() {
        for voxel in [VoxelType::U8, VoxelType::U16] {
            for m in ThresholdMethod::ALL {
                let n = m.thresholds();
                assert_eq!(auto_thresholds(&Histogram::new(voxel), m), vec![0; n], "{m:?}");
                let mut one = Histogram::new(voxel);
                one.bins[77] = 1000;
                assert_eq!(auto_thresholds(&one, m), vec![77; n], "{m:?}");
                let mut top = Histogram::new(voxel);
                *top.bins.last_mut().unwrap() = 5;
                assert_eq!(auto_thresholds(&top, m), vec![voxel.max_value(); n], "{m:?}");
            }
        }
        let two = hist(&[(10, 3), (20, 9)]);
        for m in ThresholdMethod::ALL {
            let t = auto_thresholds(&two, m);
            assert_eq!(t.len(), m.thresholds());
            assert!(t.windows(2).all(|w| w[0] <= w[1]));
        }
        assert_eq!(auto_thresholds(&two, ThresholdMethod::MultiOtsu), [10, 20]);
        // Three values, and one value that holds nearly everything.
        for h in [hist(&[(1, 1), (2, 1), (3, 1)]), hist(&[(0, 1 << 40), (1, 1), (254, 1), (255, 1)])] {
            for m in ThresholdMethod::ALL {
                let t = auto_thresholds(&h, m);
                assert!(t.len() == m.thresholds() && t.windows(2).all(|w| w[0] <= w[1]), "{m:?}: {t:?}");
            }
        }
    }

    #[test]
    fn fraction_of_a_range() {
        let h = hist(&[(0, 6), (10, 3), (255, 1)]);
        assert_eq!(fraction_in_range(&h, KeptRange { min: 1, max: 255 }), 0.4);
        assert_eq!(fraction_in_range(&h, KeptRange { min: 0, max: 0 }), 0.6);
        assert_eq!(fraction_in_range(&h, KeptRange::NOTHING), 0.0);
    }
}
