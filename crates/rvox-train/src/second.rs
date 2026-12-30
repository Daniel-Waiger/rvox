//! Training of the second pass.
//!
//! **The problem.** The second forest learns from the votes of the first one. A first forest that
//! was trained on a painted voxel is almost always right there, and sure of it. Away from the
//! painted voxels it is not. A second forest that learned from such votes would trust them too
//! much, and its own out-of-bag figure would be far too good.
//!
//! **The scheme: cross-fitting over strokes.** The painted voxels are split into [`FOLDS`] parts of
//! whole strokes. For each part a first forest is trained on the other parts only, and this forest
//! gives the votes around the painted voxels of the part. So no vote that a training voxel sees
//! comes from a forest that saw this voxel, or another voxel of its stroke. The out-of-bag votes of
//! one forest would not do: a tree that did not draw a voxel mostly drew its neighbours in the same
//! stroke, which look almost the same.
//!
//! A stroke that holds more than its share of the voxels of a class is cut into slabs along its
//! longest side, so that every training knows every class, also a class with one stroke only. Then
//! the cut faces are the only places where neighbours are in two parts.
//!
//! The first forest of the finished classifier is the one trained on ALL painted voxels. It is a
//! little better than the forests of the parts, so the second pass learns from votes that are a
//! little less sure than those that it sees later. That is the safe side.
//!
//! **The figure.** The out-of-bag figure of the second forest itself would be too good, much more
//! than that of a first pass: the smoothed votes hardly differ between the voxels of one stroke, so
//! a tree knows a stroke again from the voxels of it that it drew. In place of it, for each part a
//! second forest is trained on the other parts and tested on the part: neither forest has seen the
//! strokes that it is tested on.
//!
//! Test: `random_labels_give_a_guess`. Classes drawn at random, for single voxels and for whole
//! patches, give the accuracy of a guess; with votes of a forest that saw the same voxels the
//! figure would be 100 %.

use crate::check::{Confusion, answer, stroke_groups};
use crate::compute::Compute;
use crate::predictor::Predictor;
use rvox_core::{
    BitMask, CancelToken, ClassDef, Error, FeatureSet, Forest, IntensityWindow, Neighbours, PixelClassifier, Progress, Result, SecondPass, TrainingInfo,
    Volume, VoxelBox,
};
use rvox_forest::{TrainOptions, TrainingSet};
use std::collections::BTreeMap;
use std::time::Instant;

/// Parts of the cross-fitting. More parts: the forests of the parts are nearer to the finished one,
/// and the training takes longer.
pub const FOLDS: usize = 3;
/// Side of the boxes in which the votes around the painted voxels are made.
const CELL: u32 = 96;

/// The painted voxels of one scan that train a second pass.
pub struct SecondSource {
    /// Id of the scan.
    pub scan: String,
    pub volume: Volume,
    /// Only the voxels of the mask vote.
    pub mask: Option<std::sync::Arc<BitMask>>,
    /// The image features in voxels of this scan.
    pub features: FeatureSet,
    /// The scales of the vote images in voxels of this scan.
    pub context: FeatureSet,
    pub points: Vec<([u32; 3], u8)>,
    /// The image features of the points, row after row.
    pub x: Vec<f32>,
    /// The stroke of each point.
    pub strokes: Vec<u32>,
}

/// Where the votes of the training voxels come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VotesFrom {
    /// Forests that did not see the stroke of the voxel.
    OtherParts,
    /// Forests that saw all of them: wrong, and here to show in a test how wrong.
    #[doc(hidden)]
    TheSameVoxels,
}

/// What a training of the second pass gave.
#[derive(Clone, Debug)]
pub struct SecondTrained {
    pub second: SecondPass,
    /// `num_classes * num_classes` counts, row = true class, column = answer, on held-out strokes.
    pub confusion: Vec<u64>,
}

/// The stroke of each of the `points`, found among all painted voxels: a sample of a large stroke
/// would fall apart into several.
pub(crate) fn strokes_of(points: &[([u32; 3], u8)], painted: &[([u32; 3], u8)]) -> Vec<u32> {
    let groups = stroke_groups(painted);
    let of: std::collections::HashMap<[u32; 3], u32> = painted.iter().zip(&groups).map(|(v, &g)| (v.0, g)).collect();
    points.iter().map(|p| of.get(&p.0).copied().unwrap_or(u32::MAX)).collect()
}

/// The part (0 to `folds - 1`) of each point. `points`: scan, place, class and stroke.
///
/// For each class: a stroke with more than `total / folds` points of the class is cut into slabs
/// of about that size along its longest side; then the pieces go, largest first, to the part that
/// has the fewest points of the class.
fn parts(points: &[(usize, [u32; 3], u8, u32)], folds: usize) -> Vec<usize> {
    let mut out = vec![0; points.len()];
    let mut by_class: BTreeMap<u8, BTreeMap<(usize, u32), Vec<usize>>> = BTreeMap::new();
    for (i, &(scan, _, class, stroke)) in points.iter().enumerate() {
        by_class.entry(class).or_default().entry((scan, stroke)).or_default().push(i);
    }
    for (class, strokes) in by_class {
        let total: usize = strokes.values().map(Vec::len).sum();
        let share = total.div_ceil(folds).max(1);
        let mut pieces: Vec<Vec<usize>> = Vec::new();
        for mut stroke in strokes.into_values() {
            let n = stroke.len().div_ceil(share);
            if n > 1 {
                let side = |a: usize| {
                    let of = stroke.iter().map(|&i| points[i].1[a]);
                    of.clone().max().unwrap_or(0) - of.min().unwrap_or(0)
                };
                let longest = (0..3).max_by_key(|&a| side(a)).unwrap_or(0);
                stroke.sort_by_key(|&i| (points[i].1[longest], i));
            }
            let size = stroke.len().div_ceil(n.max(1)).max(1);
            pieces.extend(stroke.chunks(size).map(<[usize]>::to_vec));
        }
        pieces.sort_by_key(|p| std::cmp::Reverse(p.len()));
        let mut load = vec![0usize; folds];
        for piece in pieces {
            // The classes start at different parts, so that the parts get about the same size.
            let part = (0..folds).map(|k| (k + usize::from(class)) % folds).min_by_key(|&k| load[k]).unwrap_or(0);
            load[part] += piece.len();
            piece.iter().for_each(|&i| out[i] = part);
        }
    }
    out
}

/// The context features of the points `which` of a source, with the votes of `first`:
/// `rows[k]` belongs to `which[k]`.
fn context_rows(first: &Predictor, source: &SecondSource, which: &[usize], channels: usize, cancel: &CancelToken) -> Result<Vec<Vec<f32>>> {
    let mask = source.mask.as_deref();
    let mut cells: BTreeMap<[u32; 3], Vec<usize>> = BTreeMap::new();
    for (k, &i) in which.iter().enumerate() {
        cells.entry(source.points[i].0.map(|v| v / CELL)).or_default().push(k);
    }
    let mut rows = vec![Vec::new(); which.len()];
    for members in cells.values() {
        let place = |k: usize| source.points[which[k]].0;
        let low = [0, 1, 2].map(|a| members.iter().map(|&k| place(k)[a]).min().unwrap_or(0));
        let high = [0, 1, 2].map(|a| members.iter().map(|&k| place(k)[a]).max().unwrap_or(0) + 1);
        let core = VoxelBox::new(low, [0, 1, 2].map(|a| high[a] - low[a]));
        let blocks = first.context(&source.volume, core, &source.context, mask, cancel)?;
        debug_assert_eq!(blocks.len(), channels);
        for &k in members {
            let [x, y, z] = [0, 1, 2].map(|a| place(k)[a] - low[a]);
            rows[k] = blocks.iter().map(|b| b.get(x, y, z)).collect();
        }
    }
    Ok(rows)
}

/// Train the second pass of a classifier whose first forest is trained on the points of all
/// `sources` with the options `opts`. `progress` counts the forests (2 [`FOLDS`] + 1).
#[allow(clippy::too_many_arguments)]
pub fn train_second(
    sources: &[SecondSource],
    classes: &[ClassDef],
    window: IntensityWindow,
    opts: &TrainOptions,
    compute: &Compute,
    from: VotesFrom,
    progress: Option<&Progress>,
    cancel: &CancelToken,
) -> Result<SecondTrained> {
    let started = Instant::now();
    let Some(open) = sources.first() else { return Err(Error::invalid("no painted voxels for the second pass")) };
    let channels = open.features.channels();
    let folds = FOLDS;
    let first_trees = SecondPass::FIRST_TREES.min(opts.trees);
    let opts = &TrainOptions { trees: SecondPass::TREES.min(opts.trees), ..opts.clone() };
    if let Some(p) = progress {
        p.set_done(0);
        p.set_total(2 * folds as u64 + 1);
    }
    let mut points = Vec::new();
    for (s, source) in sources.iter().enumerate() {
        if source.x.len() != source.points.len() * channels || source.strokes.len() != source.points.len() || source.context.channels() != open.context.channels() {
            return Err(Error::invalid(format!("the painted voxels of scan {} do not fit their features", source.scan)));
        }
        points.extend(source.points.iter().zip(&source.strokes).map(|(p, &stroke)| (s, p.0, p.1, stroke)));
    }
    let part_of = parts(&points, folds);
    let of_context = SecondPass::context_channels(&open.context, classes.len());
    let all_channels = channels + of_context;
    let mut x = vec![0.0f32; points.len() * all_channels];
    // The first point of each source in `points`.
    let first_of: Vec<usize> = sources
        .iter()
        .scan(0, |n, s| {
            let at = *n;
            *n += s.points.len();
            Some(at)
        })
        .collect();
    let done = || {
        if let Some(p) = progress {
            p.add(1);
        }
    };
    // Time of the first forests, of their votes, and of the rest, for the log.
    let mut spent = [std::time::Duration::ZERO; 3];
    for part in 0..folds {
        cancel.check()?;
        let start = Instant::now();
        let mut set = TrainingSet { num_features: channels, num_classes: classes.len(), x: Vec::new(), y: Vec::new() };
        for (source, &first) in sources.iter().zip(&first_of) {
            for (i, row) in source.x.chunks_exact(channels.max(1)).enumerate() {
                if from == VotesFrom::TheSameVoxels || part_of[first + i] != part {
                    set.x.extend_from_slice(row);
                    set.y.push(source.points[i].1);
                }
            }
        }
        let forest = rvox_forest::train(&set, &TrainOptions { trees: first_trees, seed: opts.seed.wrapping_add(1000 * (part as u64 + 1)), ..opts.clone() }, cancel)?.forest;
        spent[0] += start.elapsed();
        let start = Instant::now();
        for (source, &first) in sources.iter().zip(&first_of) {
            let which: Vec<usize> = (0..source.points.len()).filter(|i| part_of[first + i] == part).collect();
            if which.is_empty() {
                continue;
            }
            let predictor = first_predictor(source, classes, forest.clone(), window, compute)?;
            let rows = context_rows(&predictor, source, &which, of_context, cancel)?;
            for (&i, row) in which.iter().zip(rows) {
                let at = (first + i) * all_channels;
                x[at..at + channels].copy_from_slice(&source.x[i * channels..(i + 1) * channels]);
                x[at + channels..at + all_channels].copy_from_slice(&row);
            }
        }
        spent[1] += start.elapsed();
        done();
    }
    let start = Instant::now();
    let y: Vec<u8> = points.iter().map(|p| p.2).collect();
    // The figure: each part is tested with a forest of the other parts.
    let mut confusion = Confusion::new(classes.len());
    for part in 0..folds {
        cancel.check()?;
        let test = |i: usize| part_of[i] == part;
        let mut set = TrainingSet { num_features: all_channels, num_classes: classes.len(), x: Vec::new(), y: Vec::new() };
        for (i, row) in x.chunks_exact(all_channels).enumerate() {
            if !test(i) {
                set.x.extend_from_slice(row);
                set.y.push(y[i]);
            }
        }
        // A part can be empty when there are very few painted voxels.
        if set.y.len() < y.len() {
            let forest = rvox_forest::train(&set, opts, cancel)?.forest;
            for (i, row) in x.chunks_exact(all_channels).enumerate().filter(|&(i, _)| test(i)) {
                confusion.add(usize::from(y[i]), answer(&forest, row)?);
            }
        }
        done();
    }
    let trained = rvox_forest::train(&TrainingSet { num_features: all_channels, num_classes: classes.len(), x, y }, opts, cancel)?;
    done();
    spent[2] = start.elapsed();
    log::debug!("second pass: first forests {:.2} s, votes and context {:.2} s, second forests {:.2} s", spent[0].as_secs_f32(), spent[1].as_secs_f32(), spent[2].as_secs_f32());
    let second = SecondPass {
        first_trees,
        context: open.context.clone(),
        forest: trained.forest,
        held_out_accuracy: confusion.accuracy(),
        seconds: started.elapsed().as_secs_f32(),
        datasets: sources.iter().filter(|s| !s.points.is_empty()).map(|s| s.scan.clone()).collect(),
    };
    Ok(SecondTrained { second, confusion: confusion.counts })
}

/// The first pass of a scan with this forest.
fn first_predictor(source: &SecondSource, classes: &[ClassDef], forest: Forest, window: IntensityWindow, compute: &Compute) -> Result<Predictor> {
    let classifier = PixelClassifier {
        name: String::new(),
        version: 0,
        classes: classes.to_vec(),
        features: source.features.clone(),
        forest,
        trained_voxel_um: 1.0,
        training: TrainingInfo::default(),
        neighbours: Neighbours::default(),
        second: None,
    };
    Predictor::new(&classifier, compute, window)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{Dims, FeatureKind, FeatureSpec, Neighbourhood};

    #[test]
    fn parts_keep_strokes_together_and_every_class_in_every_training() {
        let mut points = Vec::new();
        // Class 0: six strokes in two scans. Class 1: one long stroke. Class 2: one voxel.
        for s in 0..6u32 {
            points.extend((0..50).map(|x| (s as usize % 2, [x, 10 * s, 0], 0u8, s)));
        }
        points.extend((0..300).map(|i| (0, [i % 3, 100 + i, 0], 1, 77)));
        points.push((1, [9, 9, 9], 2, 78));
        let part = parts(&points, 3);
        for s in 0..6 {
            let mine: Vec<usize> = points.iter().zip(&part).filter(|(p, _)| p.2 == 0 && p.3 == s).map(|(_, &k)| k).collect();
            assert!(mine.iter().all(|&k| k == mine[0]), "stroke {s} is in one part");
        }
        for class in [0u8, 1] {
            for k in 0..3 {
                let n = points.iter().zip(&part).filter(|(p, q)| p.2 == class && **q == k).count();
                assert_eq!(n, 100, "class {class} part {k}");
            }
        }
        // The long stroke is cut into slabs along its longest side.
        let slabs: Vec<usize> = points.iter().zip(&part).filter(|(p, _)| p.2 == 1).map(|(_, &k)| k).collect();
        assert_eq!(slabs.windows(2).filter(|w| w[0] != w[1]).count(), 2);
    }

    /// Noise without any order.
    fn noise(dims: Dims) -> Volume {
        let mut state = 7u64;
        let data = (0..dims.voxels())
            .map(|_| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (state >> 40) as u8
            })
            .collect();
        Volume::from_u8(dims, [1.0; 3], data).unwrap()
    }

    /// Labels that say nothing about the data cannot be learned. A training that lets the votes
    /// see the labels that it is tested on finds them again all the same.
    #[test]
    fn random_labels_give_a_guess() {
        let dims = Dims::new(200, 200, 24);
        let volume = noise(dims);
        let features = FeatureSet {
            version: rvox_core::FEATURE_VERSION,
            neighbourhood: Neighbourhood::Volume3D,
            features: vec![
                FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 0.3 },
                FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.0 },
                FeatureSpec { kind: FeatureKind::GradientMagnitude, sigma_vox: 1.0 },
            ],
        };
        // Single voxels with a class drawn for each, and patches with a class drawn for each patch.
        let coin = |v: u32| (v.wrapping_mul(2654435761) >> 21) & 1;
        let single: Vec<([u32; 3], u8)> = (0..1600).map(|i| ([(i % 40) * 2, (i / 40) * 2, 11], coin(i) as u8)).collect();
        let patches: Vec<([u32; 3], u8)> = (0..400u32)
            .flat_map(|p| (0..36).map(move |i| ([(p % 20) * 10 + i % 6, (p / 20) * 10 + i / 6, 11], (p.wrapping_mul(2654435761) >> 21 & 1) as u8)))
            .collect();
        let classes = ["a", "b"].map(|n| ClassDef { name: n.into(), color: [0; 3] });
        let cancel = CancelToken::new();
        let train = |points: &Vec<([u32; 3], u8)>, from| {
            let at: Vec<[u32; 3]> = points.iter().map(|p| p.0).collect();
            let source = SecondSource {
                scan: "s".into(),
                volume: volume.clone(),
                mask: None,
                x: rvox_features::sample_features(&volume, &features, IntensityWindow::default(), &at, &cancel).unwrap(),
                features: features.clone(),
                context: SecondPass::new_context(Neighbourhood::Volume3D),
                strokes: strokes_of(points, points),
                points: points.clone(),
            };
            let opts = TrainOptions { trees: 60, ..Default::default() };
            let t = train_second(&[source], &classes, IntensityWindow::default(), &opts, &Compute::cpu(), from, None, &cancel).unwrap();
            t.second.held_out_accuracy.unwrap()
        };
        let (honest, leaking) = (train(&single, VotesFrom::OtherParts), train(&single, VotesFrom::TheSameVoxels));
        println!("single voxels: other parts {honest}, the same voxels {leaking}");
        assert!((honest - 0.5).abs() < 0.05, "random labels were learned: {honest}");
        assert!(leaking > 0.9, "the test must see a leak: {leaking}");
        let (honest, leaking) = (train(&patches, VotesFrom::OtherParts), train(&patches, VotesFrom::TheSameVoxels));
        println!("patches: other parts {honest}, the same voxels {leaking}");
        assert!((honest - 0.5).abs() < 0.08, "random labels of patches were learned: {honest}");
        assert!(leaking > 0.9, "{leaking}");
    }
}
