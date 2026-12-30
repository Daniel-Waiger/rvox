//! e-means: k-means with small batches and exponential moving averages.
//!
//! The algorithm is that of Bessa, Mazaré, Szilvasy, Cabannes, Touvron, Picard, Douze and Jégou,
//! "e-means: outperforming k-means (in one-tenth the epochs)", arXiv:2611.09501 (2026), in the form
//! of the authors' code in faiss (<https://github.com/facebookresearch/faiss>, folder
//! `contrib/e_means`, files `README.md`, `base.py` and `e_means.py`, MIT licence; the notice is in
//! `THIRD-PARTY-LICENSES`). This is a new implementation in Rust of the plain algorithm: exact
//! distances, one thread, rows in memory. Not here: the balanced, the spherical, the quantized and
//! the distributed variant, and the older revival by mass.
//!
//! How it works:
//!
//! 1. The start centres are `k` random rows.
//! 2. In each pass the rows come in a new random order, in batches of `B`. Each row of a batch goes
//!    to its nearest centre. With `n_j` rows of sum `s_j` for centre `j` and the step `a`:
//!    `N_j <- (1 - a) N_j + a n_j`, `S_j <- (1 - a) S_j + a s_j`, and the centre is `S_j / N_j`.
//! 3. The step falls along a cosine from `a0` to a tenth of it.
//! 4. `B` and `a0` come from scaling laws ([`recipe`]), so there is nothing to tune.
//! 5. **Revival.** After every fifth batch a centre that is of little use moves to where it is
//!    needed. Of little use: its removal cost `R` (running mean of the sum of `d2 - d1` over its
//!    rows, the squared distances to the second and to the nearest centre) is 0, or below 0.3 of the
//!    median. Needed: the centre with the longest axis `U` (running mean, by Oja's rule), when the
//!    split gains more than the removal costs, `2/pi |U| > R`. The two centres are then put at
//!    `c -/+ u sqrt(2 |U| / (pi N))`, the means of the halves of a normal distribution. With one
//!    centre there is no revival. (The paper's first rule, by mass, was off for 1 and 2 dimensions;
//!    this one is on for all, as it is in the code of the authors.)
//! 6. **Last pass.** Each centre becomes the mean of the rows that the last pass gave it. The labels
//!    are those of the last pass too. Rows whose centre moved away later in that pass go to their
//!    second centre, or are looked up again; rows of a centre that was split go to the nearer half.
//!
//! `tests/reference.rs` holds results of the original Python code on fixed data.

use crate::Rng;
use rvox_core::{CancelToken, Error, Result};

/// Lowest step as a share of the first one.
const ALPHA_FLOOR: f64 = 0.1;
/// Batches between two looks for centres of little use.
const REVIVE_EVERY: usize = 5;
/// Start value of `N`: next to nothing, so the first rows decide.
const START_MASS: f32 = 1.0 / 65536.0;
/// A removal cost below this share of the median makes a centre a candidate.
const CHEAP: f64 = 0.3;
/// Gain of a split = this * |U|.
const SPLIT_GAIN: f64 = 2.0 / std::f64::consts::PI;
/// Up to this number of columns the smaller batches are used.
const QUALITY_MAX_D: usize = 16;
/// Factor and exponents of k, n and T of the batch law, for the large batches.
const BATCH: [f64; 4] = [0.014486, -0.023788, 1.028066, 0.900220];
/// Factor and exponents of k, B, n and T of the step law.
const STEP: [f64; 5] = [1.1171, -0.5596, 0.9644, -0.4310, -0.1379];

/// How the size of a batch is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BatchLaw {
    /// `Quality` up to 16 columns, else `Throughput`.
    #[default]
    Auto,
    /// Large batches.
    Throughput,
    /// Batches of an eighth of that.
    Quality,
}

/// The settings of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct EMeans {
    /// Number of centres.
    pub k: usize,
    /// Passes over the rows; parts of a pass are possible.
    pub passes: f64,
    pub law: BatchLaw,
    pub seed: u64,
}

impl Default for EMeans {
    fn default() -> Self {
        Self { k: 4, passes: 5.0, law: BatchLaw::Auto, seed: 1 }
    }
}

/// What the scaling laws give for a run.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    /// Rows of a batch.
    pub batch: usize,
    /// The first step.
    pub alpha0: f64,
    /// Rows of each pass. The last one is a whole pass when there is more than one.
    pub pass_rows: Vec<usize>,
    /// Batches of all passes.
    pub steps: usize,
}

/// The result of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// `k * d` values, centre after centre.
    pub centres: Vec<f32>,
    /// The centre of each row in the last pass (`u32::MAX` for a row that it did not see, with less
    /// than one pass). Not always the nearest of `centres`: the centres moved during that pass.
    pub labels: Vec<u32>,
    /// Sum of the squared distances of each pass, measured while the centres moved.
    pub objective: Vec<f64>,
    pub recipe: Recipe,
    /// Centres that were moved to split another one.
    pub revived: usize,
    /// Rows that were given to their second centre, and rows that were looked up again, after
    /// the last pass.
    pub relabelled: [usize; 2],
}

/// The nearest power of two, measured on a ratio scale.
fn power_of_two(v: f64) -> usize {
    if v <= 1.0 {
        return 1;
    }
    let low = v.log2().floor().exp2();
    (if v / low < 2.0 * low / v { low } else { 2.0 * low }) as usize
}

/// Batch size and first step for `n` rows of `d` columns.
///
/// Formula: `B = c k^-0.0238 n^1.0281 T^0.9002`, with `c` 0.014486, or an eighth of it for
/// [`BatchLaw::Quality`]; the nearest power of two, at most about `n / 2`. Then
/// `a0 = 1.1171 k^-0.5596 B^0.9644 n^-0.4310 T^-0.1379`, between 0.0001 and 1. `T`: passes.
/// Example: 262 144 rows, k = 4, 5 passes, few columns: `B` = 2775, so 2048, and `a0` = 1.
pub fn recipe(n: usize, d: usize, o: &EMeans) -> Recipe {
    let (nf, k, t) = (n as f64, o.k as f64, o.passes);
    let small = o.law == BatchLaw::Quality || o.law == BatchLaw::Auto && d <= QUALITY_MAX_D;
    let factor = if small { BATCH[0] / 8.0 } else { BATCH[0] };
    let batch = power_of_two(factor * k.powf(BATCH[1]) * nf.powf(BATCH[2]) * t.powf(BATCH[3]));
    let batch = batch.min(if small { n / 2 } else { power_of_two(nf / 2.0) }).clamp(1, n.max(1));
    let alpha0 = STEP[0] * k.powf(STEP[1]) * (batch as f64).powf(STEP[2]) * nf.powf(STEP[3]) * t.powf(STEP[4]);
    let whole = t.floor();
    let rest = ((t - whole) * nf).round_ties_even() as usize;
    let mut pass_rows = vec![n; (whole as usize).saturating_sub(1)];
    if rest > 0 || whole < 1.0 {
        pass_rows.push(rest);
    }
    if whole >= 1.0 {
        pass_rows.push(n);
    }
    let steps = pass_rows.iter().map(|r| r.div_ceil(batch)).sum();
    Recipe { batch, alpha0: alpha0.clamp(1e-4, 1.0), pass_rows, steps }
}

/// Seed of the order of the rows in a pass; never that of the start centres.
fn pass_seed(seed: u64, pass: usize) -> u64 {
    let s = seed.wrapping_mul(1_000_003).wrapping_add(pass as u64) & 0xFFFF_FFFF;
    if s == seed & 0xFFFF_FFFF { (s + 0x9E37_79B9) & 0xFFFF_FFFF } else { s }
}

/// The two nearest centres of a row: their numbers and squared distances. At a tie the lower
/// number comes first. With one centre the second is the first.
#[inline]
fn two_nearest(row: &[f32], centres: &[f32]) -> ([usize; 2], [f32; 2]) {
    let (mut at, mut dist) = ([0; 2], [f32::INFINITY; 2]);
    for (j, c) in centres.chunks_exact(row.len()).enumerate() {
        let d = crate::distance(row, c);
        if d < dist[0] {
            (at, dist) = ([j, at[0]], [d, dist[0]]);
        } else if d < dist[1] {
            (at[1], dist[1]) = (j, d);
        }
    }
    if centres.len() == row.len() {
        (at[1], dist[1]) = (at[0], dist[0]);
    }
    (at, dist)
}

fn norm(v: &[f32]) -> f64 {
    v.iter().map(|&a| f64::from(a) * f64::from(a)).sum::<f64>().sqrt()
}

/// A centre moved to split another one, while the last pass had done `rows` rows.
#[derive(Clone, Copy)]
struct Split {
    donor: usize,
    rows: usize,
    child: usize,
}

/// The running state of the centres.
struct State {
    k: usize,
    d: usize,
    centres: Vec<f32>,
    /// `N` of each centre.
    mass: Vec<f32>,
    /// `U` of each centre, its direction, and `R`.
    long: Vec<f32>,
    axis: Vec<f32>,
    cost: Vec<f32>,
    revived: usize,
}

/// The sums of one batch.
struct Batch {
    sums: Vec<f32>,
    counts: Vec<f32>,
    long: Vec<f32>,
    cost: Vec<f32>,
    objective: f64,
}

impl State {
    fn new(d: usize, centres: Vec<f32>, rng: &mut Rng) -> Self {
        let k = centres.len() / d;
        let mut axis = Vec::with_capacity(k * d);
        for _ in 0..k {
            let v: Vec<f64> = (0..d).map(|_| rng.bell()).collect();
            let length = v.iter().map(|a| a * a).sum::<f64>().sqrt();
            axis.extend(v.iter().map(|a| (a / length) as f32));
        }
        Self { k, d, centres, mass: vec![START_MASS; k], long: vec![0.0; k * d], axis, cost: vec![0.0; k], revived: 0 }
    }

    /// Take a batch into the running means with the step `alpha`.
    fn update(&mut self, b: &Batch, alpha: f64) {
        let d = self.d;
        let (a, keep) = (alpha as f32, (1.0 - alpha) as f32);
        for j in 0..self.k {
            let at = j * d..(j + 1) * d;
            self.cost[j] = keep * self.cost[j] + a * b.cost[j];
            let n = b.counts[j];
            let long = &mut self.long[at.clone()];
            for (u, add) in long.iter_mut().zip(&b.long[at.clone()]) {
                *u = *u * keep + a * add;
            }
            if n <= 0.0 {
                // Without rows the centre stays. (With a step of 1 its mass stays too.)
                if alpha != 1.0 {
                    self.mass[j] *= keep;
                }
                continue;
            }
            let length = norm(long);
            if length > 0.0 {
                for (v, u) in self.axis[at.clone()].iter_mut().zip(long.iter()) {
                    *v = (f64::from(*u) / length) as f32;
                }
            }
            // Formula: c <- c + w (mean - c) with w = a n / N, the same as S / N.
            let mass = self.mass[j] * keep + a * n;
            let w = a * n / mass;
            for (c, s) in self.centres[at.clone()].iter_mut().zip(&b.sums[at]) {
                let mean = s / n;
                *c = if w == 1.0 { mean } else { *c + w * (mean - *c) };
            }
            self.mass[j] = mass;
        }
    }

    /// The pairs (donor, child) that lower the loss: see the module documentation.
    fn choose_splits(&self) -> Vec<(usize, usize)> {
        let cost: Vec<f64> = self.cost.iter().map(|&c| f64::from(c)).collect();
        let mut sorted = cost.clone();
        sorted.sort_by(f64::total_cmp);
        let half = self.k / 2;
        let median = if self.k % 2 == 1 { sorted[half] } else { (sorted[half - 1] + sorted[half]) / 2.0 };
        let cheap = |j: usize| cost[j] <= 0.0 || cost[j] < CHEAP * median;
        let long: Vec<f32> = self.long.chunks_exact(self.d).map(|u| norm(u) as f32).collect();
        // The sorts are stable: at a tie the lower number comes first.
        let mut candidates: Vec<usize> = (0..self.k).filter(|&j| cheap(j)).collect();
        candidates.sort_by(|&a, &b| cost[a].total_cmp(&cost[b]));
        let mut donors: Vec<usize> = (0..self.k).filter(|&j| !cheap(j) && self.mass[j] > 0.0).collect();
        donors.sort_by(|&a, &b| long[b].total_cmp(&long[a]));
        let pays = |&(donor, child): &(usize, usize)| cost[child] <= 0.0 || SPLIT_GAIN * f64::from(long[donor]) > cost[child];
        donors.into_iter().zip(candidates).take_while(pays).collect()
    }

    /// Move `child` to `donor` and set the two at the means of its halves.
    fn split(&mut self, donor: usize, child: usize) {
        let d = self.d;
        let (from, to) = (donor * d, child * d);
        let (length, mass) = (norm(&self.long[from..from + d]), f64::from(self.mass[donor]));
        let usable = length > 0.0 && mass > 0.0 && length.is_finite() && mass.is_finite();
        let reach = if usable { (2.0 * length / mass / std::f64::consts::PI).sqrt() } else { 0.0 };
        for a in 0..d {
            let (c, off) = (f64::from(self.centres[from + a]), reach * f64::from(self.axis[from + a]));
            self.centres[from + a] = (c - off) as f32;
            self.centres[to + a] = (c + off) as f32;
        }
        if self.centres[from..from + d] == self.centres[to..to + d] {
            // Two equal centres would never part.
            let c = &mut self.centres[to];
            *c = if c.next_up().is_finite() { c.next_up() } else { c.next_down() };
        }
        self.mass[donor] /= 2.0;
        self.mass[child] = self.mass[donor];
        self.cost[donor] /= 2.0;
        self.cost[child] = self.cost[donor];
        for a in 0..d {
            self.long[from + a] /= 2.0;
            self.long[to + a] = self.long[from + a];
            self.axis[to + a] = self.axis[from + a];
        }
        self.revived += 1;
    }
}

/// Find `o.k` centres for the rows `x` of `d` columns.
///
/// `start`: the start centres; `None` takes random rows. Errors: fewer rows than centres, a value
/// that is not a finite number, or a cancel.
pub fn emeans(x: &[f32], d: usize, o: &EMeans, start: Option<&[f32]>, cancel: &CancelToken) -> Result<Found> {
    let n = x.len().checked_div(d).unwrap_or(0);
    let bad = |what: String| Err(Error::invalid(what));
    if d == 0 || n * d != x.len() || n > u32::MAX as usize / 2 {
        return bad(format!("{} values are not rows of {d} columns", x.len()));
    }
    if o.k == 0 || n < o.k {
        return bad(format!("{n} rows are too few for {} groups", o.k));
    }
    if !(o.passes.is_finite() && o.passes * n as f64 >= 1.0) {
        return bad(format!("{} passes are not possible", o.passes));
    }
    if x.iter().any(|v| !v.is_finite()) {
        return bad("a value is not a finite number".into());
    }
    let k = o.k;
    let row = |i: usize| &x[i * d..(i + 1) * d];
    let centres = match start {
        Some(s) if s.len() == k * d => s.to_vec(),
        Some(s) => return bad(format!("{} start values are not {k} centres", s.len())),
        None if n == k => x.to_vec(),
        None => Rng::new(o.seed).permutation(n)[..k].iter().flat_map(|&i| row(i as usize)).copied().collect(),
    };
    let recipe = recipe(n, d, o);
    let mut state = State::new(d, centres, &mut Rng::new(o.seed));
    let mut objective = Vec::with_capacity(recipe.pass_rows.len());
    let (mut labels, mut second) = (vec![u32::MAX; n], vec![0u32; n]);
    let (mut sums, mut counts) = (vec![0f64; k * d], vec![0f64; k]);
    // When each centre was last moved in the last pass, in rows of that pass, and all moves.
    let (mut moved, mut splits) = (vec![0usize; k], Vec::<Split>::new());
    let mut order = Vec::new();
    let mut step = 0;
    for (pass, &rows) in recipe.pass_rows.iter().enumerate() {
        let last = pass + 1 == recipe.pass_rows.len();
        order = Rng::new(pass_seed(o.seed, pass)).permutation(n);
        order.truncate(rows);
        let mut total = 0.0;
        let mut done = 0;
        for ids in order.chunks(recipe.batch) {
            cancel.check()?;
            let mut b = Batch { sums: vec![0.0; k * d], counts: vec![0.0; k], long: vec![0.0; k * d], cost: vec![0.0; k], objective: 0.0 };
            for &i in ids {
                let r = row(i as usize);
                let ([j, other], [d1, d2]) = two_nearest(r, &state.centres);
                let at = j * d..(j + 1) * d;
                let (c, v) = (&state.centres[at.clone()], &state.axis[at.clone()]);
                // Oja's rule: the sum of p y, with y = row - centre and p its length along the axis.
                let p: f32 = r.iter().zip(c).zip(v).map(|((r, c), v)| (r - c) * v).sum();
                for a in 0..d {
                    b.long[j * d + a] += p * (r[a] - c[a]);
                    b.sums[j * d + a] += r[a];
                }
                b.counts[j] += 1.0;
                let margin = d2 - d1;
                b.cost[j] += if margin.is_finite() { margin } else { 0.0 };
                b.objective += f64::from(d1);
                if last {
                    (labels[i as usize], second[i as usize]) = (j as u32, other as u32);
                }
            }
            if last {
                sums.iter_mut().zip(&b.sums).for_each(|(s, &v)| *s += f64::from(v));
                counts.iter_mut().zip(&b.counts).for_each(|(s, &v)| *s += f64::from(v));
            }
            done += ids.len();
            total += b.objective;
            // Formula: a = a0 (0.1 + 0.9 (1 + cos(pi step / steps)) / 2).
            let cosine = 0.5 * (1.0 + (std::f64::consts::PI * step as f64 / recipe.steps as f64).cos());
            state.update(&b, recipe.alpha0 * (ALPHA_FLOOR + (1.0 - ALPHA_FLOOR) * cosine));
            step += 1;
            if k > 1 && step % REVIVE_EVERY == 0 {
                for (donor, child) in state.choose_splits() {
                    state.split(donor, child);
                    if last {
                        moved[child] = done;
                        splits.push(Split { donor, rows: done, child });
                    }
                }
            }
        }
        objective.push(total);
    }
    let mut relabelled = [0; 2];
    if !splits.is_empty() {
        relabelled = close(x, d, &state.centres, &order, &mut labels, &second, &moved, splits);
        // The sums again, with the new labels.
        sums.fill(0.0);
        counts.fill(0.0);
        for &i in &order {
            let j = labels[i as usize] as usize;
            sums[j * d..(j + 1) * d].iter_mut().zip(row(i as usize)).for_each(|(s, &v)| *s += f64::from(v));
            counts[j] += 1.0;
        }
    }
    let mut centres = state.centres;
    for (j, c) in centres.chunks_exact_mut(d).enumerate() {
        // A centre without rows keeps its place.
        if counts[j] > 0.0 {
            c.iter_mut().zip(&sums[j * d..]).for_each(|(c, s)| *c = (s / counts[j]) as f32);
        }
    }
    Ok(Found { centres, labels, objective, recipe, revived: state.revived, relabelled })
}

/// Put the labels of the last pass right after centres moved in it. Row number `rank` of the pass
/// saw centre `j` before its last move when `rank < moved[j]`.
#[allow(clippy::too_many_arguments)]
fn close(x: &[f32], d: usize, centres: &[f32], order: &[u32], labels: &mut [u32], second: &[u32], moved: &[usize], mut splits: Vec<Split>) -> [usize; 2] {
    splits.sort_by_key(|s| (s.donor, s.rows));
    let mut relabelled = [0; 2];
    for (rank, &i) in order.iter().enumerate() {
        let i = i as usize;
        let row = &x[i * d..(i + 1) * d];
        let own = labels[i] as usize;
        if rank < moved[own] {
            let next = second[i] as usize;
            if moved[next] <= rank {
                labels[i] = second[i];
                relabelled[0] += 1;
            } else {
                labels[i] = crate::nearest(row, centres).0 as u32;
                relabelled[1] += 1;
            }
            continue;
        }
        // The first split of its centre after the row: one of the two halves is nearer. Not when
        // the other half has moved on since.
        let at = splits.partition_point(|s| (s.donor, s.rows) <= (own, rank));
        if let Some(s) = splits.get(at).filter(|s| s.donor == own && moved[s.child] == s.rows) {
            let to = |j: usize| -> f64 { row.iter().zip(&centres[j * d..]).map(|(a, c)| f64::from(a - c)).map(|v| v * v).sum() };
            let (child, stay) = (to(s.child), to(own));
            if child < stay || child == stay && s.child < own {
                labels[i] = s.child as u32;
            }
        }
    }
    relabelled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_laws_give_the_published_numbers() {
        // By hand for 262 144 rows, k = 4, T = 5: 0.00181075 * 0.96756 * 372 100 * 4.2577 = 2775.
        let r = recipe(262_144, 4, &EMeans::default());
        assert_eq!((r.batch, r.alpha0, r.steps), (2048, 1.0, 640));
        // 8 times as large above 16 columns.
        assert_eq!(recipe(262_144, 17, &EMeans::default()).batch, 16_384);
        // The example of the README of e-means: the batch doubles between 2.8 and 3 passes.
        let big = |passes| recipe(4_000_000, 64, &EMeans { k: 16_384, passes, ..Default::default() }).batch;
        assert_eq!(big(3.0), 2 * big(2.8));
        // Never more than half of the rows.
        assert_eq!(recipe(5, 2, &EMeans { law: BatchLaw::Quality, passes: 1e6, ..Default::default() }).batch, 2);
        assert_eq!([0.5, 1.4, 1.5, 3000.0, 2775.0].map(power_of_two), [1, 1, 2, 4096, 2048]);
    }

    #[test]
    fn passes_can_have_parts() {
        let rows = |passes| recipe(1000, 2, &EMeans { passes, ..Default::default() }).pass_rows;
        assert_eq!(rows(5.0), [1000; 5]);
        assert_eq!(rows(2.5), [1000, 500, 1000]);
        assert_eq!(rows(0.3), [300]);
    }

    #[test]
    fn odd_input_is_an_error_or_an_answer() {
        let run = |x: &[f32], d, k| emeans(x, d, &EMeans { k, ..Default::default() }, None, &CancelToken::new());
        assert!(run(&[1.0, 2.0, 3.0], 2, 1).is_err());
        assert!(run(&[1.0, 2.0], 1, 3).is_err());
        assert!(run(&[1.0, f32::NAN, 3.0], 1, 2).is_err());
        assert!(run(&[], 1, 1).is_err() && run(&[1.0], 0, 1).is_err() && run(&[1.0], 1, 0).is_err());
        // All rows equal, fewer different values than groups, one group, as many groups as rows.
        assert!(run(&[7.0; 100], 1, 4).unwrap().centres.iter().all(|c| (c - 7.0).abs() < 1e-5));
        let two: Vec<f32> = (0..200).map(|i| (i % 2) as f32).collect();
        let found = run(&two, 1, 5).unwrap();
        assert!(crate::loss(&two, 1, &found.centres) < 1e-6, "{found:?}");
        assert!((run(&two, 1, 1).unwrap().centres[0] - 0.5).abs() < 1e-6);
        assert_eq!(run(&[3.0, 1.0, 2.0], 1, 3).unwrap().labels.len(), 3);
        let stop = CancelToken::new();
        stop.cancel();
        assert!(matches!(emeans(&two, 1, &EMeans::default(), None, &stop), Err(Error::Cancelled)));
    }
}
