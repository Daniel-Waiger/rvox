//! Applying a forest.

use crate::validate::{check_header, validate};
use rayon::prelude::*;
use rvox_core::{Block, BlockF32, BlockU8, CancelToken, Error, Forest, ForestNode, LEAF, Result};

/// Voxels handled by one task.
const CHUNK: usize = 4096;

/// The row in `leaf_probs` of the leaf that `row` reaches in the tree that starts at `root`.
/// The forest must be valid ([`validate`] or freshly trained).
pub(crate) fn leaf_of(nodes: &[ForestNode], root: u32, row: &[f32]) -> usize {
    let mut node = &nodes[root as usize];
    while node.feature != LEAF {
        // The traversal rule of the contract: left when x[feature] <= threshold.
        let next = if row[node.feature as usize] <= node.threshold { node.left } else { node.right };
        node = &nodes[next as usize];
    }
    node.left as usize
}

/// Index of the first largest value (ties go to the lower index).
pub(crate) fn argmax(p: &[f32]) -> usize {
    let mut best = 0;
    for (i, &v) in p.iter().enumerate() {
        if v > p[best] {
            best = i;
        }
    }
    best
}

/// How unsure the answer `p` (one probability per class) is.
///
/// Formula: `uncertainty = 1 - (p1 - p2)`, where `p1` is the largest and `p2` the second
/// largest class probability. In words: how close the second choice is to the first one.
/// 0 means a clear answer, 1 means a tie. Example: (0.7, 0.2, 0.1) gives `1 - 0.5 = 0.5`.
/// It points at the voxels where more labels help most.
fn uncertainty(p: &[f32]) -> f32 {
    let (mut p1, mut p2) = (0.0f32, 0.0f32);
    for &v in p {
        if v > p1 {
            (p1, p2) = (v, p1);
        } else if v > p2 {
            p2 = v;
        }
    }
    (1.0 - (p1 - p2)).clamp(0.0, 1.0)
}

/// Turn the sums of the leaf rows of all trees into probabilities.
///
/// Formula: `p_k = (q_1k + q_2k + ... + q_Tk) / T`, where `q_tk` is the share of class `k`
/// in the leaf that the voxel reaches in tree `t`, and `T` is the number of trees. In words:
/// every tree gives its opinion and the forest answers with the average. Example: trees that
/// say (1, 0), (1, 0) and (0.25, 0.75) give (0.75, 0.25).
fn mean_over_trees(sums: &mut [f32], trees: usize) {
    let t = trees as f32;
    sums.iter_mut().for_each(|p| *p /= t);
}

/// Class probabilities of one feature row (length num_features) -> length num_classes.
///
/// Values that are not finite follow the rule literally: `x <= threshold` is false for
/// "not a number", so it goes right. A broken forest gives an error, never a panic.
pub fn predict_row(forest: &Forest, row: &[f32]) -> Result<Vec<f32>> {
    check_header(forest)?;
    let nc = forest.num_classes as usize;
    if row.len() != forest.num_features as usize {
        return Err(Error::invalid(format!("row has {} values, the forest needs {}", row.len(), forest.num_features)));
    }
    let broken = || Error::invalid("broken forest: an index is out of range or the nodes form a cycle");
    let mut sums = vec![0.0f32; nc];
    for &root in &forest.tree_roots {
        let mut node = forest.nodes.get(root as usize).ok_or_else(broken)?;
        let mut steps = 0;
        while node.feature != LEAF {
            let x = *row.get(node.feature as usize).ok_or_else(broken)?;
            let next = if x <= node.threshold { node.left } else { node.right };
            node = forest.nodes.get(next as usize).ok_or_else(broken)?;
            steps += 1;
            if steps > forest.nodes.len() {
                return Err(broken());
            }
        }
        let leaf = forest.leaf_probs.chunks_exact(nc).nth(node.left as usize).ok_or_else(broken)?;
        sums.iter_mut().zip(leaf).for_each(|(s, p)| *s += p);
    }
    mean_over_trees(&mut sums, forest.tree_roots.len());
    Ok(sums)
}

/// Check the forest and the channel blocks; returns the common block size.
fn check_blocks(forest: &Forest, features: &[BlockF32]) -> Result<[u32; 3]> {
    validate(forest)?;
    if features.len() != forest.num_features as usize {
        return Err(Error::invalid(format!("{} feature blocks, the forest needs {}", features.len(), forest.num_features)));
    }
    let size = features[0].size;
    let voxels = size.iter().try_fold(1usize, |n, &s| n.checked_mul(s as usize));
    if features.iter().any(|b| b.size != size || Some(b.data.len()) != voxels) {
        return Err(Error::invalid("the feature blocks do not all have the same size"));
    }
    Ok(size)
}

/// Buffers of one worker.
#[derive(Default)]
struct Scratch {
    /// Feature rows of the chunk: [voxel][feature].
    rows: Vec<f32>,
    /// Class probabilities of the chunk: [voxel][class].
    probs: Vec<f32>,
}

impl Scratch {
    /// Fill `probs` for the voxels `start .. start + len`.
    fn run(&mut self, forest: &Forest, features: &[BlockF32], start: usize, len: usize) {
        let (nf, nc) = (features.len(), forest.num_classes as usize);
        self.rows.clear();
        self.rows.resize(len * nf, 0.0);
        for (f, block) in features.iter().enumerate() {
            for (v, &x) in block.data[start..start + len].iter().enumerate() {
                self.rows[v * nf + f] = x;
            }
        }
        self.probs.clear();
        self.probs.resize(len * nc, 0.0);
        // Trees outside, voxels inside: the nodes of one tree stay in the processor cache.
        for &root in &forest.tree_roots {
            for (row, probs) in self.rows.chunks_exact(nf).zip(self.probs.chunks_exact_mut(nc)) {
                let leaf = leaf_of(&forest.nodes, root, row);
                probs.iter_mut().zip(&forest.leaf_probs[leaf * nc..(leaf + 1) * nc]).for_each(|(s, p)| *s += p);
            }
        }
        mean_over_trees(&mut self.probs, forest.tree_roots.len());
    }
}

/// `features`: one block per feature channel, all the same size. Returns one probability
/// block per class. The forest is checked first ([`validate`]).
pub fn predict_blocks(forest: &Forest, features: &[BlockF32], cancel: &CancelToken) -> Result<Vec<BlockF32>> {
    cancel.check()?;
    let size = check_blocks(forest, features)?;
    let (nc, n) = (forest.num_classes as usize, features[0].data.len());
    let mut out: Vec<Vec<f32>> = (0..nc).map(|_| vec![0.0; n]).collect();
    // For every chunk of voxels, the part of each class vector that it fills.
    let mut parts: Vec<Vec<&mut [f32]>> = (0..n.div_ceil(CHUNK)).map(|_| Vec::with_capacity(nc)).collect();
    for class in &mut out {
        parts.iter_mut().zip(class.chunks_mut(CHUNK)).for_each(|(p, c)| p.push(c));
    }
    parts.par_iter_mut().enumerate().try_for_each_init(Scratch::default, |scratch, (i, classes)| -> Result<()> {
        cancel.check()?;
        scratch.run(forest, features, i * CHUNK, classes[0].len());
        for (k, class) in classes.iter_mut().enumerate() {
            class.iter_mut().zip(scratch.probs[k..].iter().step_by(nc)).for_each(|(o, &p)| *o = p);
        }
        Ok(())
    })?;
    Ok(out.into_iter().map(|data| Block { size, data }).collect())
}

/// Labels (class index + 1, never 0) and uncertainty per voxel.
/// uncertainty = 1 - (largest probability - second largest probability), in 0..=1.
/// The class is the first one with the largest probability. The forest is checked first.
pub fn classify_blocks(forest: &Forest, features: &[BlockF32], cancel: &CancelToken) -> Result<(BlockU8, BlockF32)> {
    cancel.check()?;
    let size = check_blocks(forest, features)?;
    let (nc, n) = (forest.num_classes as usize, features[0].data.len());
    let mut labels = vec![0u8; n];
    let mut unsure = vec![0.0f32; n];
    labels
        .par_chunks_mut(CHUNK)
        .zip(unsure.par_chunks_mut(CHUNK))
        .enumerate()
        .try_for_each_init(Scratch::default, |scratch, (i, (labels, unsure))| -> Result<()> {
            cancel.check()?;
            scratch.run(forest, features, i * CHUNK, labels.len());
            for ((label, u), p) in labels.iter_mut().zip(unsure).zip(scratch.probs.chunks_exact(nc)) {
                // `validate` allows at most 255 classes, so the label fits in a byte.
                *label = (argmax(p) + 1) as u8;
                *u = uncertainty(p);
            }
            Ok(())
        })?;
    Ok((Block { size, data: labels }, Block { size, data: unsure }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(feature: u32, threshold: f32, left: u32, right: u32) -> ForestNode {
        ForestNode { feature, threshold, left, right }
    }

    /// Two trees on one feature, cut at 0.5 and at 1.5.
    fn two_stumps() -> Forest {
        Forest {
            num_classes: 2,
            num_features: 1,
            tree_roots: vec![0, 3],
            nodes: vec![
                node(0, 0.5, 1, 2),
                node(LEAF, 0.0, 0, 0),
                node(LEAF, 0.0, 1, 0),
                node(0, 1.5, 4, 5),
                node(LEAF, 0.0, 0, 0),
                node(LEAF, 0.0, 1, 0),
            ],
            leaf_probs: vec![1.0, 0.0, 0.0, 1.0],
        }
    }

    #[test]
    fn hand_made_forest() {
        let f = two_stumps();
        validate(&f).unwrap();
        assert_eq!(predict_row(&f, &[0.0]).unwrap(), vec![1.0, 0.0]);
        // exactly on the threshold goes left
        assert_eq!(predict_row(&f, &[0.5]).unwrap(), vec![1.0, 0.0]);
        assert_eq!(predict_row(&f, &[1.0]).unwrap(), vec![0.5, 0.5]);
        assert_eq!(predict_row(&f, &[2.0]).unwrap(), vec![0.0, 1.0]);
        assert_eq!(predict_row(&f, &[f32::NAN]).unwrap(), vec![0.0, 1.0]);

        let x = BlockF32::from_vec([4, 1, 1], vec![0.0, 1.0, 2.0, f32::NAN]).unwrap();
        let (labels, u) = classify_blocks(&f, std::slice::from_ref(&x), &CancelToken::new()).unwrap();
        // the tie goes to the lower class index
        assert_eq!(labels.data, vec![1, 1, 2, 2]);
        assert_eq!(u.data, vec![0.0, 1.0, 0.0, 0.0]);
        let p = predict_blocks(&f, &[x], &CancelToken::new()).unwrap();
        assert_eq!(p[0].data, vec![1.0, 0.5, 0.0, 0.0]);
        assert_eq!(p[1].data, vec![0.0, 0.5, 1.0, 1.0]);
    }

    #[test]
    fn helpers() {
        assert_eq!(argmax(&[0.2, 0.4, 0.4]), 1);
        assert_eq!(argmax(&[1.0]), 0);
        assert!((uncertainty(&[0.7, 0.2, 0.1]) - 0.5).abs() < 1e-6);
        assert!((uncertainty(&[0.1, 0.2, 0.7]) - 0.5).abs() < 1e-6);
        assert_eq!(uncertainty(&[1.0]), 0.0);
        assert_eq!(uncertainty(&[0.0, 1.0]), 0.0);
        assert_eq!(uncertainty(&[0.5, 0.5]), 1.0);
    }

    #[test]
    fn broken_forests_give_errors_not_panics() {
        let token = CancelToken::new();
        let x = [BlockF32::new([2, 1, 1])];
        let mut cycle = two_stumps();
        cycle.nodes[0].left = 0;
        cycle.nodes[0].right = 0;
        let mut range = two_stumps();
        range.nodes[0].left = 99;
        let mut feature = two_stumps();
        feature.nodes[0].feature = 7;
        let mut leaf = two_stumps();
        leaf.nodes[1].left = 99;
        for f in [cycle, range, feature, leaf, Forest::default()] {
            assert!(predict_row(&f, &[0.0]).is_err());
            assert!(predict_blocks(&f, &x, &token).is_err());
            assert!(classify_blocks(&f, &x, &token).is_err());
        }
    }

    #[test]
    fn wrong_sizes_empty_blocks_and_cancel() {
        let f = two_stumps();
        let token = CancelToken::new();
        assert!(predict_row(&f, &[]).is_err());
        assert!(predict_row(&f, &[0.0, 1.0]).is_err());
        assert!(predict_blocks(&f, &[], &token).is_err());
        assert!(classify_blocks(&f, &[BlockF32::new([1, 1, 1]), BlockF32::new([1, 1, 1])], &token).is_err());
        let short = BlockF32 { size: [2, 2, 2], data: vec![0.0; 7] };
        assert!(predict_blocks(&f, &[short], &token).is_err());
        let huge = BlockF32 { size: [u32::MAX; 3], data: Vec::new() };
        assert!(classify_blocks(&f, &[huge], &token).is_err());

        let empty = [BlockF32::new([0, 4, 4])];
        let p = predict_blocks(&f, &empty, &token).unwrap();
        assert!(p.len() == 2 && p.iter().all(|b| b.data.is_empty() && b.size == [0, 4, 4]));
        assert!(classify_blocks(&f, &empty, &token).unwrap().0.data.is_empty());

        token.cancel();
        let x = [BlockF32::new([4, 4, 4])];
        assert!(matches!(predict_blocks(&f, &x, &token), Err(Error::Cancelled)));
        assert!(matches!(classify_blocks(&f, &x, &token), Err(Error::Cancelled)));
    }
}
