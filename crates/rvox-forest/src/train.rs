//! Training of the forest.

use crate::predict::{argmax, leaf_of};
use crate::rng::SplitMix64;
use rayon::prelude::*;
use rvox_core::{CancelToken, Error, Forest, ForestNode, LEAF, Result};

/// Largest number of training samples (a sample rank must fit in 24 bits).
pub const MAX_SAMPLES: usize = 1 << 24;
/// Largest number of classes (a label is a byte and 0 means "no label").
pub const MAX_CLASSES: usize = 255;
/// Samples handled by one task of the out-of-bag test.
const OOB_CHUNK: usize = 1024;

/// Labelled samples. `x` is row-major: [sample][feature]; `y[i]` is the class index (0-based).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrainingSet {
    pub num_features: usize,
    pub num_classes: usize,
    pub x: Vec<f32>,
    pub y: Vec<u8>,
}

/// Settings of [`train`].
#[derive(Clone, Debug, PartialEq)]
pub struct TrainOptions {
    /// Number of trees (at least 1). Default 100.
    pub trees: u32,
    /// Largest number of cuts between the root and a leaf. Default 24.
    pub max_depth: u32,
    /// Smallest number of drawn samples in a leaf (repeated draws of one sample count).
    /// 0 is read as 1. Default 1.
    pub min_leaf: u32,
    /// Features tried at each node; `None` = round(sqrt(num_features)), at least 1. A larger
    /// value than the number of features means all of them; `Some(0)` is an error.
    pub features_per_split: Option<u32>,
    /// Start value of the random numbers. Default 1.
    pub seed: u64,
    /// Each tree draws the same number of samples per class. Default true.
    ///
    /// Formula: `per_class = floor(n / k)` (at least 1), where `n` is the number of samples
    /// and `k` the number of classes that have samples. In words: a tree draws about as many
    /// samples as there are, split evenly over the classes. Example: 900 background and 100
    /// object voxels give 500 draws of each. So a small class is not drowned by a large one.
    /// The probabilities of the forest then describe a world where all classes are equally
    /// frequent, not the class frequencies of the labels.
    ///
    /// A class with fewer than `per_class` samples is first drawn as often as it has
    /// samples, and these draws are then repeated until `per_class` is reached. This way a
    /// tree still misses about 37 % of its samples, and the out-of-bag test covers small
    /// classes too.
    ///
    /// With `false` each tree draws `n` samples from all samples together.
    pub balance_classes: bool,
}

impl Default for TrainOptions {
    fn default() -> Self {
        Self { trees: 100, max_depth: 24, min_leaf: 1, features_per_split: None, seed: 1, balance_classes: true }
    }
}

/// Result of [`train`].
#[derive(Clone, Debug, PartialEq)]
pub struct TrainedForest {
    pub forest: Forest,
    /// Share of correct out-of-bag answers (None when no sample was ever out of bag).
    pub oob_accuracy: Option<f32>,
    /// num_classes * num_classes counts, row = true class, column = predicted class (out of bag).
    pub oob_confusion: Vec<u64>,
    /// One value per feature, sum 1 (all 0 when no split was made): total impurity decrease.
    pub feature_importance: Vec<f32>,
}

/// The values of every feature replaced by their position in the sorted order. Sorting whole
/// numbers is much faster than sorting the values again at every node.
struct Ranked {
    /// `ranks[f][s]`: position of the value of sample `s` among the different values of feature `f`.
    ranks: Vec<Vec<u32>>,
    /// `values[f][r]`: the different values of feature `f`, smallest first.
    values: Vec<Vec<f32>>,
}

/// The settings that every node needs, already checked.
struct Params {
    num_classes: usize,
    max_depth: u32,
    min_leaf: usize,
    tried: usize,
    balance: bool,
    seed: u64,
}

/// One finished tree. Node and leaf indices count from the start of the tree.
struct Tree {
    nodes: Vec<ForestNode>,
    leaf_probs: Vec<f32>,
    importance: Vec<f64>,
    /// One bit per sample: was it drawn for this tree?
    in_bag: Vec<u64>,
}

/// The best cut found at a node: samples with a rank up to `rank_lo` go left.
#[derive(Clone, Copy)]
struct Split {
    feature: usize,
    rank_lo: u32,
    rank_hi: u32,
    score: f64,
}

/// Buffers reused by all nodes of one tree.
struct Scratch {
    features: Vec<usize>,
    keys: Vec<u32>,
    left: Vec<u32>,
    right: Vec<u32>,
}

/// Gini impurity of a group of samples.
///
/// Formula: `G = 1 - sum over classes k of (c_k / n)^2`, where `c_k` is the number of
/// samples of class `k` in the group and `n` the number of all samples in the group.
/// In words: the chance that two samples taken at random from the group (with putting the
/// first one back) belong to different classes. 0 means the group holds one class only.
/// Example: 3 samples of class A and 1 of class B give `1 - (0.75^2 + 0.25^2) = 0.375`.
fn gini(counts: &[u32]) -> f64 {
    let n: f64 = counts.iter().map(|&c| f64::from(c)).sum();
    if n == 0.0 {
        return 0.0;
    }
    1.0 - counts.iter().map(|&c| (f64::from(c) / n).powi(2)).sum::<f64>()
}

/// The threshold between two neighbouring different values `a < b`.
///
/// Formula: `threshold = a / 2 + b / 2` (the middle), so that new values are given to the
/// nearer side. In computer numbers the middle of two very close values can be rounded up
/// to `b`, which would send `b` to the wrong side; then `a` itself is used.
fn midpoint(a: f32, b: f32) -> f32 {
    let m = a * 0.5 + b * 0.5;
    if m >= a && m < b { m } else { a }
}

/// Number of features tried at each node.
///
/// Formula (default): `round(sqrt(f))`, at least 1, where `f` is the number of features.
/// In words: each cut looks at only a few randomly chosen features, so that the trees
/// differ from each other; the square root is the usual choice. Example: 12 features give 3.
fn features_tried(num_features: usize, wanted: Option<u32>) -> usize {
    let k = match wanted {
        Some(k) => k as usize,
        None => (num_features as f64).sqrt().round() as usize,
    };
    k.clamp(1, num_features)
}

/// Check the input and return the sample numbers of each class that has samples.
fn check_input(set: &TrainingSet, opts: &TrainOptions) -> Result<Vec<Vec<u32>>> {
    let (nf, nc, n) = (set.num_features, set.num_classes, set.y.len());
    if nf == 0 || nf >= LEAF as usize {
        return Err(Error::invalid(format!("number of features must be at least 1, got {nf}")));
    }
    if !(2..=MAX_CLASSES).contains(&nc) {
        return Err(Error::invalid(format!("number of classes must be 2 to {MAX_CLASSES}, got {nc}")));
    }
    if n == 0 {
        return Err(Error::invalid("the training set is empty"));
    }
    if n > MAX_SAMPLES {
        return Err(Error::invalid(format!("{n} training samples, at most {MAX_SAMPLES} are possible")));
    }
    if n.checked_mul(nf) != Some(set.x.len()) {
        return Err(Error::invalid(format!("{} feature values do not fit {n} samples with {nf} features", set.x.len())));
    }
    if opts.trees == 0 {
        return Err(Error::invalid("number of trees must be at least 1"));
    }
    if opts.features_per_split == Some(0) {
        return Err(Error::invalid("features per split must be at least 1"));
    }
    let mut by_class = vec![Vec::new(); nc];
    for (i, (&class, row)) in set.y.iter().zip(set.x.chunks_exact(nf)).enumerate() {
        let class = usize::from(class);
        if class >= nc {
            return Err(Error::invalid(format!("sample {i}: class {class}, but there are {nc} classes")));
        }
        if let Some(f) = row.iter().position(|v| !v.is_finite()) {
            return Err(Error::invalid(format!("sample {i}: feature {f} is {} (not a finite number)", row[f])));
        }
        by_class[class].push(i as u32);
    }
    by_class.retain(|c| !c.is_empty());
    if by_class.len() < 2 {
        return Err(Error::invalid("samples of at least two classes are needed"));
    }
    Ok(by_class)
}

fn rank_features(set: &TrainingSet, cancel: &CancelToken) -> Result<Ranked> {
    let (nf, n) = (set.num_features, set.y.len());
    let columns = (0..nf)
        .into_par_iter()
        .map(|f| -> Result<(Vec<u32>, Vec<f32>)> {
            cancel.check()?;
            let mut order: Vec<(f32, u32)> = (0..n).map(|s| (set.x[s * nf + f], s as u32)).collect();
            order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut ranks = vec![0u32; n];
            let mut values: Vec<f32> = Vec::new();
            for (v, s) in order {
                if values.last().is_none_or(|&last| v > last) {
                    values.push(v);
                }
                ranks[s as usize] = (values.len() - 1) as u32;
            }
            Ok((ranks, values))
        })
        .collect::<Result<Vec<_>>>()?;
    let (ranks, values) = columns.into_iter().unzip();
    Ok(Ranked { ranks, values })
}

/// The bootstrap: the samples of one tree, drawn at random with repetition, and the bit set
/// of the samples that were drawn. See [`TrainOptions::balance_classes`] for the numbers.
fn draw_samples(n: usize, by_class: &[Vec<u32>], balance: bool, rng: &mut SplitMix64) -> (Vec<u32>, Vec<u64>) {
    let samples: Vec<u32> = if balance {
        // Formula: per_class = floor(n / k), at least 1: the draws are split evenly over the
        // k classes. Example: n = 1000 samples in 2 classes give 500 draws of each.
        let per_class = (n / by_class.len()).max(1);
        let mut out = Vec::with_capacity(per_class * by_class.len());
        for class in by_class {
            let first = out.len();
            // Formula: fresh = min(per_class, c), c = samples of this class. Only `fresh`
            // draws are random; a sample is then missed with the chance (1 - 1/c)^fresh,
            // about 37 % when fresh = c (c = 10: 0.9^10 = 0.35). Without this limit a class
            // of 10 samples drawn 500 times would never be left out of a tree.
            let fresh = per_class.min(class.len());
            out.extend((0..fresh).map(|_| class[rng.below(class.len())]));
            for i in fresh..per_class {
                out.push(out[first + i % fresh]);
            }
        }
        out
    } else {
        (0..n).map(|_| rng.below(n) as u32).collect()
    };
    let mut in_bag = vec![0u64; n.div_ceil(64)];
    for &s in &samples {
        in_bag[s as usize / 64] |= 1 << (s % 64);
    }
    (samples, in_bag)
}

/// Try a few random features and return the best cut of the samples `idx` (with `counts`
/// samples per class), or `None` when none is allowed.
fn best_split(
    set: &TrainingSet,
    ranked: &Ranked,
    p: &Params,
    idx: &[u32],
    counts: &[u32],
    rng: &mut SplitMix64,
    scratch: &mut Scratch,
) -> Option<Split> {
    let n = idx.len();
    let square = |c: u32| u64::from(c) * u64::from(c);
    let all_squares: u64 = counts.iter().map(|&c| square(c)).sum();
    let Scratch { features, keys, left, right } = scratch;
    let mut best: Option<Split> = None;
    let mut tried = 0;
    for i in 0..features.len() {
        if tried == p.tried {
            break;
        }
        // Take a random feature that was not taken yet at this node.
        let j = i + rng.below(features.len() - i);
        features.swap(i, j);
        let feature = features[i];
        // Sort key: rank of the value in the high bits, class in the low 8 bits.
        let ranks = &ranked.ranks[feature];
        keys.clear();
        keys.extend(idx.iter().map(|&s| (ranks[s as usize] << 8) | u32::from(set.y[s as usize])));
        keys.sort_unstable();
        if keys[0] >> 8 == keys[n - 1] >> 8 {
            continue; // one value only: nothing to cut
        }
        tried += 1;
        left.fill(0);
        right.copy_from_slice(counts);
        let (mut left_squares, mut right_squares) = (0u64, all_squares);
        for (i, pair) in keys.windows(2).enumerate() {
            // Move one sample from the right side to the left side and keep the sums of
            // squared class counts up to date: (c+1)^2 = c^2 + 2c + 1, (c-1)^2 = c^2 - 2c + 1.
            let class = (pair[0] & 0xff) as usize;
            left_squares += 2 * u64::from(left[class]) + 1;
            left[class] += 1;
            right_squares -= 2 * u64::from(right[class]) - 1;
            right[class] -= 1;
            let (rank_lo, rank_hi) = (pair[0] >> 8, pair[1] >> 8);
            let (n_left, n_right) = (i + 1, n - i - 1);
            if rank_lo == rank_hi || n_left < p.min_leaf || n_right < p.min_leaf {
                continue;
            }
            // Formula: score = sum_k(L_k^2) / nL + sum_k(R_k^2) / nR, where L_k, R_k are the
            // numbers of samples of class k left and right of the cut and nL, nR the sizes
            // of the two sides. Since n_side * G(side) = n_side - sum_k(c_k^2) / n_side, the
            // cut with the LARGEST score is the cut with the SMALLEST impurity left over,
            // that is the largest decrease of Gini impurity. It needs no loop over classes.
            let score = left_squares as f64 / n_left as f64 + right_squares as f64 / n_right as f64;
            if best.is_none_or(|b| score > b.score) {
                best = Some(Split { feature, rank_lo, rank_hi, score });
            }
        }
    }
    best
}

fn grow_tree(
    set: &TrainingSet,
    ranked: &Ranked,
    by_class: &[Vec<u32>],
    p: &Params,
    tree: u32,
    cancel: &CancelToken,
) -> Result<Tree> {
    let (nf, nc) = (set.num_features, p.num_classes);
    let mut rng = SplitMix64::for_tree(p.seed, tree);
    let (mut samples, in_bag) = draw_samples(set.y.len(), by_class, p.balance, &mut rng);
    let mut scratch = Scratch { features: (0..nf).collect(), keys: Vec::new(), left: vec![0; nc], right: vec![0; nc] };
    let empty = ForestNode { feature: LEAF, threshold: 0.0, left: 0, right: 0 };
    let mut nodes = vec![empty];
    let mut leaf_probs: Vec<f32> = Vec::new();
    let mut importance = vec![0.0f64; nf];
    let mut counts = vec![0u32; nc];
    let mut left_counts = vec![0u32; nc];
    let mut right_counts = vec![0u32; nc];
    // Nodes still to do: node index, its range in `samples`, its depth.
    let mut todo = vec![(0usize, 0usize, samples.len(), 0u32)];

    while let Some((node, start, end, depth)) = todo.pop() {
        cancel.check()?;
        let idx = &mut samples[start..end];
        let n = idx.len();
        counts.fill(0);
        for &s in idx.iter() {
            counts[usize::from(set.y[s as usize])] += 1;
        }
        let pure = counts.iter().filter(|&&c| c > 0).count() <= 1;
        let split = if pure || depth >= p.max_depth || n < p.min_leaf.saturating_mul(2) {
            None
        } else {
            best_split(set, ranked, p, idx, &counts, &mut rng, &mut scratch)
        };

        if let Some(split) = split {
            // Reorder the samples of this node in place: the left side first.
            let ranks = &ranked.ranks[split.feature];
            let mut n_left = 0;
            left_counts.fill(0);
            for i in 0..n {
                let s = idx[i] as usize;
                if ranks[s] <= split.rank_lo {
                    left_counts[usize::from(set.y[s])] += 1;
                    idx.swap(i, n_left);
                    n_left += 1;
                }
            }
            // A cut improves nothing when both sides have the same class shares as the node,
            // that is L_k / nL = c_k / n for every class k (tested with whole numbers).
            let improves = left_counts.iter().zip(&counts).any(|(&l, &c)| u64::from(l) * n as u64 != u64::from(c) * n_left as u64);
            if improves {
                for ((r, &c), &l) in right_counts.iter_mut().zip(&counts).zip(&left_counts) {
                    *r = c - l;
                }
                // Formula: decrease = n * G(node) - nL * G(left) - nR * G(right), where G is
                // the Gini impurity and n, nL, nR the numbers of samples. In words: how much
                // "mixture of classes", counted per sample, the cut removes. Example: 4 + 4
                // samples (G = 0.5) cut into two pure halves give 8 * 0.5 - 0 - 0 = 4.
                let decrease = n as f64 * gini(&counts)
                    - n_left as f64 * gini(&left_counts)
                    - (n - n_left) as f64 * gini(&right_counts);
                importance[split.feature] += decrease.max(0.0);
                let child = nodes.len();
                if child >= (LEAF - 2) as usize {
                    return Err(Error::invalid("the forest has too many nodes; use a smaller max_depth"));
                }
                let values = &ranked.values[split.feature];
                nodes[node] = ForestNode {
                    feature: split.feature as u32,
                    threshold: midpoint(values[split.rank_lo as usize], values[split.rank_hi as usize]),
                    left: child as u32,
                    right: child as u32 + 1,
                };
                nodes.extend([empty, empty]);
                todo.push((child + 1, start + n_left, end, depth + 1));
                todo.push((child, start, start + n_left, depth + 1));
                continue;
            }
        }

        // Leaf. Formula: p_k = c_k / n, the share of class k among the samples of the leaf.
        // Example: 3 samples of class A and 1 of class B give (0.75, 0.25).
        nodes[node] = ForestNode { left: (leaf_probs.len() / nc) as u32, ..empty };
        leaf_probs.extend(counts.iter().map(|&c| (f64::from(c) / n as f64) as f32));
    }
    Ok(Tree { nodes, leaf_probs, importance, in_bag })
}

/// Join the trees, in tree order, into one node array.
fn assemble(num_features: usize, num_classes: usize, trees: &[Tree]) -> Result<Forest> {
    let total: usize = trees.iter().map(|t| t.nodes.len()).sum();
    if total >= LEAF as usize {
        return Err(Error::invalid("the forest has too many nodes; use fewer trees or a smaller max_depth"));
    }
    let mut forest = Forest {
        num_classes: num_classes as u32,
        num_features: num_features as u32,
        tree_roots: Vec::with_capacity(trees.len()),
        nodes: Vec::with_capacity(total),
        leaf_probs: Vec::with_capacity(trees.iter().map(|t| t.leaf_probs.len()).sum()),
    };
    for tree in trees {
        let node_base = forest.nodes.len() as u32;
        let leaf_base = (forest.leaf_probs.len() / num_classes) as u32;
        forest.tree_roots.push(node_base);
        forest.nodes.extend(tree.nodes.iter().map(|&n| {
            if n.feature == LEAF {
                ForestNode { left: n.left + leaf_base, ..n }
            } else {
                ForestNode { left: n.left + node_base, right: n.right + node_base, ..n }
            }
        }));
        forest.leaf_probs.extend_from_slice(&tree.leaf_probs);
    }
    Ok(forest)
}

/// Let every sample be classified by the trees that did not draw it; returns the
/// confusion table (row = true class, column = answer).
fn out_of_bag(set: &TrainingSet, forest: &Forest, trees: &[Tree], cancel: &CancelToken) -> Result<Vec<u64>> {
    let (nf, nc) = (set.num_features, set.num_classes);
    set.y
        .par_chunks(OOB_CHUNK)
        .enumerate()
        .map(|(chunk, classes)| -> Result<Vec<u64>> {
            cancel.check()?;
            let mut confusion = vec![0u64; nc * nc];
            let mut votes = vec![0.0f32; nc];
            for (i, &class) in classes.iter().enumerate() {
                let s = chunk * OOB_CHUNK + i;
                let row = &set.x[s * nf..(s + 1) * nf];
                votes.fill(0.0);
                let mut voters = 0u32;
                for (tree, &root) in trees.iter().zip(&forest.tree_roots) {
                    if tree.in_bag[s / 64] & (1 << (s % 64)) == 0 {
                        let leaf = leaf_of(&forest.nodes, root, row);
                        for (v, &p) in votes.iter_mut().zip(&forest.leaf_probs[leaf * nc..(leaf + 1) * nc]) {
                            *v += p;
                        }
                        voters += 1;
                    }
                }
                if voters > 0 {
                    confusion[usize::from(class) * nc + argmax(&votes)] += 1;
                }
            }
            Ok(confusion)
        })
        .try_reduce(
            || vec![0u64; nc * nc],
            |mut a, b| {
                a.iter_mut().zip(&b).for_each(|(a, b)| *a += b);
                Ok(a)
            },
        )
}

/// Train a random forest. Method: see the crate documentation.
///
/// Errors: empty set, sizes that do not match, a class index out of range, samples of fewer
/// than two classes, a feature value that is not finite (the message names the sample),
/// bad options, and [`Error::Cancelled`]. The result does not depend on the number of threads.
pub fn train(set: &TrainingSet, opts: &TrainOptions, cancel: &CancelToken) -> Result<TrainedForest> {
    cancel.check()?;
    let by_class = check_input(set, opts)?;
    let ranked = rank_features(set, cancel)?;
    let params = Params {
        num_classes: set.num_classes,
        max_depth: opts.max_depth,
        min_leaf: opts.min_leaf.max(1) as usize,
        tried: features_tried(set.num_features, opts.features_per_split),
        balance: opts.balance_classes,
        seed: opts.seed,
    };
    let trees = (0..opts.trees)
        .into_par_iter()
        .map(|t| grow_tree(set, &ranked, &by_class, &params, t, cancel))
        .collect::<Result<Vec<_>>>()?;
    let forest = assemble(set.num_features, set.num_classes, &trees)?;
    let oob_confusion = out_of_bag(set, &forest, &trees, cancel)?;

    // Formula: out-of-bag accuracy = correct / asked, where `asked` counts the samples that
    // at least one tree did not draw and `correct` those of them whose answer from these
    // trees is the true class (the diagonal of the confusion table). Example: 90 correct of
    // 100 asked gives 0.9.
    let asked: u64 = oob_confusion.iter().sum();
    let correct: u64 = (0..set.num_classes).map(|k| oob_confusion[k * set.num_classes + k]).sum();
    let oob_accuracy = (asked > 0).then(|| (correct as f64 / asked as f64) as f32);

    // Formula: importance_f = D_f / (D_1 + D_2 + ...), where D_f is the sum of the impurity
    // decreases of all cuts, in all trees, that test feature f. In words: the part of the
    // whole class separation that feature f did. Example: D = (6, 2, 0) gives (0.75, 0.25, 0).
    let mut total = vec![0.0f64; set.num_features];
    for tree in &trees {
        total.iter_mut().zip(&tree.importance).for_each(|(t, d)| *t += d);
    }
    let sum: f64 = total.iter().sum();
    let feature_importance = total.iter().map(|&d| if sum > 0.0 { (d / sum) as f32 } else { 0.0 }).collect();

    log::debug!(
        "forest trained: {} samples, {} trees, {} nodes, out-of-bag accuracy {oob_accuracy:?}",
        set.y.len(),
        opts.trees,
        forest.nodes.len()
    );
    Ok(TrainedForest { forest, oob_accuracy, oob_confusion, feature_importance })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gini_hand_values() {
        assert_eq!(gini(&[4, 0]), 0.0);
        assert_eq!(gini(&[4, 4]), 0.5);
        assert_eq!(gini(&[3, 1]), 0.375);
        assert!((gini(&[2, 2, 2]) - 2.0 / 3.0).abs() < 1e-12);
        assert_eq!(gini(&[0, 0]), 0.0);
        assert_eq!(gini(&[]), 0.0);
    }

    #[test]
    fn score_orders_cuts_like_the_impurity_decrease() {
        // n * G(side) = n - sum(c^2) / n
        for side in [[3u32, 1], [5, 5], [7, 0], [2, 9]] {
            let n = f64::from(side[0] + side[1]);
            let squares: f64 = side.iter().map(|&c| f64::from(c * c)).sum();
            assert!((n * gini(&side) - (n - squares / n)).abs() < 1e-12);
        }
    }

    #[test]
    fn midpoint_keeps_the_two_values_apart() {
        assert_eq!(midpoint(1.0, 2.0), 1.5);
        let a = 1.0f32;
        let b = a.next_up();
        let t = midpoint(a, b);
        assert!(a <= t && b > t);
        let t = midpoint(f32::MIN, f32::MAX);
        assert!(t.is_finite() && t < f32::MAX);
    }

    #[test]
    fn number_of_tried_features() {
        assert_eq!(features_tried(1, None), 1);
        assert_eq!(features_tried(12, None), 3);
        assert_eq!(features_tried(40, None), 6);
        assert_eq!(features_tried(4, Some(10)), 4);
        assert_eq!(features_tried(4, Some(2)), 2);
    }

    #[test]
    fn balanced_draw_has_equal_class_counts_and_leaves_samples_out() {
        // 10 samples of one class, 990 of another
        let by_class = vec![(0..10u32).collect::<Vec<_>>(), (10..1000u32).collect()];
        let mut rng = SplitMix64::new(3);
        let mut minority_out = 0;
        for _ in 0..50 {
            let (samples, in_bag) = draw_samples(1000, &by_class, true, &mut rng);
            assert_eq!(samples.len(), 1000);
            assert_eq!(samples.iter().filter(|&&s| s < 10).count(), 500);
            minority_out += (0..10).filter(|s| in_bag[0] & (1 << s) == 0).count();
        }
        // about 0.9^10 = 35 % of the 500 (sample, tree) pairs
        assert!((125..230).contains(&minority_out), "{minority_out}");
    }

    #[test]
    fn plain_draw_takes_n_samples() {
        let by_class = vec![vec![0, 1], vec![2, 3, 4]];
        let (samples, in_bag) = draw_samples(5, &by_class, false, &mut SplitMix64::new(1));
        assert_eq!(samples.len(), 5);
        assert!(samples.iter().all(|&s| s < 5 && in_bag[0] & (1 << s) != 0));
    }
}
