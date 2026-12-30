//! Honest scores of a classifier: on painted voxels that the training did not see.
//!
//! The out-of-bag figure of the forest tests each tree on single voxels that it did not draw.
//! The neighbours of such a voxel are almost the same voxel, and they were drawn: the figure
//! is too good. The two scores here leave out more than single voxels:
//!
//! * held-out strokes ([`Session::check_strokes`](crate::Session::check_strokes)): whole
//!   painted areas of the open scan are left out of the training and then classified;
//! * another scan ([`Session::score_rows`](crate::Session::score_rows)): the painted voxels
//!   of a scan that did not train the classifier.
//!
//! A "stroke" is here a group of painted voxels of one class that touch each other (also at
//! an edge or a corner). The label volume does not keep the strokes of the mouse, and two
//! strokes that touch are near copies of each other, so they must be left out together.

use crate::changes::Changes;
use crate::samples::ScanSamples;
use rvox_core::{CancelToken, Error, Forest, Result};
use rvox_forest::{TrainOptions, TrainingSet};
use std::collections::HashMap;

/// Most folds of the held-out strokes.
pub const MAX_FOLDS: usize = 5;
/// A class with fewer strokes than this gives a warning.
pub const FEW_STROKES: u32 = 3;
/// A class with fewer tested voxels than this gives a warning.
pub const FEW_VOXELS: u64 = 100;

/// The group of each voxel of `voxels`: voxels of one class that touch (26 neighbours) have
/// one number. The numbers start at 0, in the order of the first voxel of each group.
pub fn stroke_groups(voxels: &[([u32; 3], u8)]) -> Vec<u32> {
    let mut at: HashMap<[u32; 3], usize> = HashMap::with_capacity(voxels.len());
    for (i, v) in voxels.iter().enumerate() {
        at.insert(v.0, i);
    }
    // Union-find: each voxel points to another voxel of its group, the root to itself.
    let mut parent: Vec<u32> = (0..voxels.len() as u32).collect();
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            // Point to the grandparent: the paths get short.
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    for (i, &(p, class)) in voxels.iter().enumerate() {
        // The 13 neighbours that come before the voxel in scan order; the other 13 find it.
        for dz in -1i64..=0 {
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if dz == 0 && (dy > 0 || (dy == 0 && dx >= 0)) {
                        continue;
                    }
                    let q = [p[0] as i64 + dx, p[1] as i64 + dy, p[2] as i64 + dz];
                    if q.iter().any(|&c| c < 0) {
                        continue;
                    }
                    let Some(&j) = at.get(&q.map(|c| c as u32)) else { continue };
                    if voxels[j].1 != class {
                        continue;
                    }
                    let (a, b) = (root(&mut parent, i as u32), root(&mut parent, j as u32));
                    // The smaller number stays the root.
                    parent[a.max(b) as usize] = a.min(b);
                }
            }
        }
    }
    let mut number: HashMap<u32, u32> = HashMap::new();
    (0..voxels.len() as u32)
        .map(|i| {
            let r = root(&mut parent, i);
            let next = number.len() as u32;
            *number.entry(r).or_insert(next)
        })
        .collect()
}

/// Which fold leaves out each stroke, or `None` for a stroke that is in every training.
///
/// `strokes[i]` = (class, voxels of the stroke). A class with one stroke only cannot be
/// tested: without it the training would not know the class. For every other class the
/// strokes go, largest first, to the fold that has the fewest voxels of that class. So a
/// class with 2 or more strokes is in the training of every fold. Returns the folds and
/// their number (0: nothing can be tested).
pub fn plan_folds(strokes: &[(u8, u64)]) -> (Vec<Option<usize>>, usize) {
    let mut by_class: HashMap<u8, Vec<usize>> = HashMap::new();
    for (i, s) in strokes.iter().enumerate() {
        by_class.entry(s.0).or_default().push(i);
    }
    let most = by_class.values().map(Vec::len).filter(|&n| n >= 2).max().unwrap_or(0);
    let folds = most.min(MAX_FOLDS);
    let mut out = vec![None; strokes.len()];
    if folds == 0 {
        return (out, 0);
    }
    let mut classes: Vec<u8> = by_class.keys().copied().collect();
    classes.sort_unstable();
    // The classes start at different folds, so that the folds get about the same size.
    let mut start = 0;
    for class in classes {
        let mut mine = by_class.remove(&class).unwrap_or_default();
        if mine.len() < 2 {
            continue;
        }
        mine.sort_by_key(|&i| (std::cmp::Reverse(strokes[i].1), i));
        let mut load = vec![0u64; folds];
        for &i in &mine {
            let f = (0..folds).map(|k| (start + k) % folds).min_by_key(|&f| load[f]).unwrap_or(0);
            load[f] += strokes[i].1.max(1);
            out[i] = Some(f);
        }
        start += 1;
    }
    (out, folds)
}

/// Right and wrong answers: `confusion[true class * classes + answer]`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Confusion {
    pub classes: usize,
    pub counts: Vec<u64>,
}

impl Confusion {
    pub fn new(classes: usize) -> Self {
        Self { classes, counts: vec![0; classes * classes] }
    }

    pub fn add(&mut self, truth: usize, answer: usize) {
        if truth < self.classes && answer < self.classes {
            self.counts[truth * self.classes + answer] += 1;
        }
    }

    pub fn get(&self, truth: usize, answer: usize) -> u64 {
        self.counts.get(truth * self.classes + answer).copied().unwrap_or(0)
    }

    /// Tested voxels of a class.
    pub fn tested(&self, class: usize) -> u64 {
        (0..self.classes).map(|a| self.get(class, a)).sum()
    }

    /// All tested voxels.
    pub fn total(&self) -> u64 {
        self.counts.iter().sum()
    }

    /// Share of right answers over all tested voxels; `None` without a tested voxel.
    pub fn accuracy(&self) -> Option<f32> {
        let right: u64 = (0..self.classes).map(|k| self.get(k, k)).sum();
        share(right, self.total())
    }

    /// Of the tested voxels of `class`, the share that got that class.
    ///
    /// Formula: `recall_k = c[k][k] / sum over a of c[k][a]`.
    pub fn recall(&self, class: usize) -> Option<f32> {
        share(self.get(class, class), self.tested(class))
    }

    /// Of the tested voxels that got `class`, the share that really is of that class.
    ///
    /// Formula: `precision_k = c[k][k] / sum over t of c[t][k]`. `None` when no voxel got the
    /// class, or when only one class was tested (then nothing could be wrong).
    pub fn precision(&self, class: usize) -> Option<f32> {
        if (0..self.classes).filter(|&k| self.tested(k) > 0).count() < 2 {
            return None;
        }
        let got: u64 = (0..self.classes).map(|t| self.get(t, class)).sum();
        share(self.get(class, class), got)
    }
}

fn share(part: u64, whole: u64) -> Option<f32> {
    (whole > 0).then(|| (part as f64 / whole as f64) as f32)
}

/// What a score rests on, and what came out.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Score {
    pub confusion: Confusion,
    /// Strokes of each class whose voxels were tested.
    pub strokes: Vec<u32>,
    /// Classes that have painted voxels but too few strokes to be tested (one only).
    pub untested: Vec<usize>,
    /// Trainings that were made (0: the classifier was applied as it is).
    pub folds: usize,
    pub seconds: f32,
    /// For the tested voxels: the class of the first pass against the answer. It says which of the
    /// changes that the neighbours make the score knows. `None`: they are not used.
    pub changes: Option<Changes>,
}

impl Score {
    /// True when a number of this score rests on very little: a tested class with fewer than
    /// [`FEW_STROKES`] strokes or [`FEW_VOXELS`] voxels, or a painted class that was not tested.
    pub fn is_weak(&self) -> bool {
        let tested = |k: usize| self.confusion.tested(k);
        !self.untested.is_empty()
            || (0..self.confusion.classes)
                .any(|k| tested(k) > 0 && (tested(k) < FEW_VOXELS || self.strokes.get(k).copied().unwrap_or(0) < FEW_STROKES))
    }
}

/// Class of the forest for one row of features.
pub(crate) fn answer(forest: &Forest, row: &[f32]) -> Result<usize> {
    let p = rvox_forest::predict_row(forest, row)?;
    let mut best = 0;
    for (i, &v) in p.iter().enumerate() {
        if v > p[best] {
            best = i;
        }
    }
    Ok(best)
}

/// The class that `forest` gives each of the named rows of `samples`.
pub(crate) fn row_answers(forest: &Forest, samples: &ScanSamples, rows: &[usize], cancel: &CancelToken) -> Result<Vec<usize>> {
    let features = forest.num_features as usize;
    cancel.check()?;
    rows.iter().map(|&row| answer(forest, &samples.x[row * features..(row + 1) * features])).collect()
}

/// Rows of one stroke of the open scan that the sample holds, and the class of the stroke.
pub(crate) struct OwnRows<'a> {
    pub samples: &'a ScanSamples,
    /// Stroke of each row (numbers of [`stroke_groups`]).
    pub stroke_of_row: &'a [u32],
}

/// The classes of some voxels: the answer, and with the neighbours in use that of the first pass.
pub(crate) struct Answered {
    pub last: Vec<usize>,
    pub first: Option<Vec<usize>>,
}

/// The class that a forest gives each of the named rows of the open scan.
pub(crate) type Answers<'a> = dyn Fn(&Forest, &[usize]) -> Result<Answered> + 'a;

/// Train on all but the held-out strokes, `folds` times, and classify the held-out rows.
/// `others`: rows of other scans, which are in every training. `progress` counts the folds.
#[allow(clippy::too_many_arguments)]
pub(crate) fn held_out(
    own: OwnRows<'_>,
    others: &[&ScanSamples],
    classes: usize,
    features: usize,
    opts: &TrainOptions,
    cancel: &CancelToken,
    progress: &rvox_core::Progress,
    answers: &Answers<'_>,
) -> Result<Score> {
    let started = std::time::Instant::now();
    let strokes = own.stroke_of_row.iter().max().map_or(0, |&m| m as usize + 1);
    let mut info = vec![(0u8, 0u64); strokes];
    for (&s, &class) in own.stroke_of_row.iter().zip(&own.samples.y) {
        info[s as usize].0 = class;
        info[s as usize].1 += 1;
    }
    let (fold_of, folds) = plan_folds(&info);
    if folds == 0 {
        return Err(Error::invalid("Paint two or more separate strokes of a class: strokes that touch count as one."));
    }
    progress.set_total(folds as u64);
    let mut confusion = Confusion::new(classes);
    let mut changes = None;
    let mut tested_strokes = vec![0u32; classes];
    for fold in 0..folds {
        cancel.check()?;
        let mut x = Vec::new();
        let mut y = Vec::new();
        for (row, &s) in own.stroke_of_row.iter().enumerate() {
            if fold_of[s as usize] != Some(fold) {
                x.extend_from_slice(&own.samples.x[row * features..(row + 1) * features]);
                y.push(own.samples.y[row]);
            }
        }
        for other in others {
            x.extend_from_slice(&other.x);
            y.extend_from_slice(&other.y);
        }
        let set = TrainingSet { num_features: features, num_classes: classes, x, y };
        let forest = rvox_forest::train(&set, opts, cancel)?.forest;
        let held: Vec<usize> = (0..own.stroke_of_row.len()).filter(|&row| fold_of[own.stroke_of_row[row] as usize] == Some(fold)).collect();
        let answered = answers(&forest, &held)?;
        for (&row, &got) in held.iter().zip(&answered.last) {
            confusion.add(usize::from(own.samples.y[row]), got);
        }
        if let Some(first) = &answered.first {
            let changes = changes.get_or_insert_with(|| Changes::new(classes));
            first.iter().zip(&answered.last).for_each(|(&a, &b)| changes.add(a, b));
        }
        progress.add(1);
    }
    for (s, f) in fold_of.iter().enumerate() {
        if f.is_some()
            && let Some(n) = tested_strokes.get_mut(usize::from(info[s].0))
        {
            *n += 1;
        }
    }
    let mut untested: Vec<usize> = info
        .iter()
        .zip(&fold_of)
        .filter(|(_, f)| f.is_none())
        .map(|(s, _)| usize::from(s.0))
        .collect();
    untested.sort_unstable();
    untested.dedup();
    Ok(Score { confusion, strokes: tested_strokes, untested, folds, seconds: started.elapsed().as_secs_f32(), changes })
}

/// Classify every row of `target` with `forest`.
pub(crate) fn score_rows(forest: &Forest, target: &ScanSamples, cancel: &CancelToken) -> Result<Confusion> {
    let features = forest.num_features as usize;
    let mut confusion = Confusion::new(forest.num_classes as usize);
    for (row, &class) in target.y.iter().enumerate() {
        if row % 4096 == 0 {
            cancel.check()?;
        }
        let Some(x) = target.x.get(row * features..(row + 1) * features) else {
            return Err(Error::invalid("the stored samples do not have the features of the classifier"));
        };
        confusion.add(usize::from(class), answer(forest, x)?);
    }
    Ok(confusion)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touching_voxels_of_one_class_are_one_stroke() {
        let voxels = vec![
            ([1, 1, 1], 0),
            ([2, 2, 2], 0), // a corner of the first one
            ([2, 2, 3], 1), // another class, though it touches
            ([9, 1, 1], 0), // far away
            ([10, 1, 1], 0),
            ([4, 2, 2], 0), // a gap of one voxel
        ];
        assert_eq!(stroke_groups(&voxels), [0, 0, 1, 2, 2, 3]);
        // A path that joins at its far end only.
        let u = vec![([0, 0, 0], 0), ([4, 0, 0], 0), ([0, 1, 0], 0), ([4, 1, 0], 0), ([1, 2, 0], 0), ([2, 2, 0], 0), ([3, 2, 0], 0)];
        assert_eq!(stroke_groups(&u), [0; 7]);
        assert!(stroke_groups(&[]).is_empty());
    }

    #[test]
    fn folds_leave_each_class_in_every_training() {
        // Class 0: three strokes. Class 1: one. Class 2: seven.
        let mut strokes = vec![(0, 100), (0, 10), (0, 10), (1, 500)];
        strokes.extend((0..7).map(|i| (2, 10 + i)));
        let (fold, folds) = plan_folds(&strokes);
        assert_eq!(folds, MAX_FOLDS);
        assert_eq!(fold[3], None, "the only stroke of a class is never left out");
        for class in [0u8, 2] {
            let used: std::collections::BTreeSet<usize> = strokes.iter().zip(&fold).filter(|(s, _)| s.0 == class).map(|(_, f)| f.unwrap()).collect();
            assert!(used.len() >= 2, "class {class}: a training without any stroke of it: {fold:?}");
        }
        // Nothing to test.
        assert_eq!(plan_folds(&[(0, 5), (1, 5)]), (vec![None, None], 0));
    }

    #[test]
    fn scores_from_a_confusion_table() {
        let mut c = Confusion::new(3);
        for (t, a) in [(0, 0), (0, 0), (0, 1), (1, 1), (1, 1)] {
            c.add(t, a);
        }
        assert_eq!(c.total(), 5);
        assert_eq!(c.accuracy(), Some(0.8));
        assert_eq!(c.recall(0), Some(2.0 / 3.0));
        assert_eq!(c.recall(2), None, "no voxel of the class");
        assert_eq!(c.precision(1), Some(2.0 / 3.0));
        assert_eq!(c.precision(2), None);
        let mut one = Confusion::new(2);
        one.add(0, 0);
        assert_eq!(one.precision(0), None, "one class only: nothing could be wrong");
        let score = Score { confusion: c, strokes: vec![3, 3, 0], ..Default::default() };
        assert!(score.is_weak(), "few voxels");
    }
}
