//! Forest checks and the CPU reference of the prediction rule. No GPU needed.

use crate::{MAX_CLASSES, MAX_DEPTH};
use rvox_core::{Error, Forest, LEAF, Result};

/// Everything [`GpuForest::new`](crate::GpuForest::new) checks before upload:
///
/// * at least one tree, one class, one feature channel and one node;
/// * at most [`MAX_CLASSES`] classes;
/// * `leaf_probs` holds a whole number of rows of `num_classes` finite values;
/// * every root, child, feature channel and leaf row index is in range;
/// * every threshold of a split node is finite (the threshold of a leaf is not used);
/// * from every root, every path reaches a leaf after at most [`MAX_DEPTH`] split nodes
///   (so there is no cycle).
pub fn check_forest(forest: &Forest) -> Result<()> {
    checked_depth(forest).map(|_| ())
}

/// [`check_forest`] that also returns the longest path (number of split nodes) of any tree.
pub(crate) fn checked_depth(forest: &Forest) -> Result<u32> {
    let classes = forest.num_classes as usize;
    if classes == 0 {
        return Err(Error::invalid("forest has no classes"));
    }
    if forest.num_classes > MAX_CLASSES {
        return Err(Error::unsupported(format!(
            "forest has {} classes; GPU prediction supports at most {MAX_CLASSES}",
            forest.num_classes
        )));
    }
    if forest.num_features == 0 {
        return Err(Error::invalid("forest uses no feature channels"));
    }
    if forest.tree_roots.is_empty() {
        return Err(Error::invalid("forest has no trees"));
    }
    if forest.nodes.is_empty() {
        return Err(Error::invalid("forest has no nodes"));
    }
    // Node, leaf and tree numbers are 32 bit in the shader.
    let fits = |n: usize| u32::try_from(n).is_ok();
    if !fits(forest.nodes.len()) || !fits(forest.leaf_probs.len()) || !fits(forest.tree_roots.len()) {
        return Err(Error::unsupported("forest is too large (more than 2^32 entries)"));
    }
    if forest.leaf_probs.is_empty() || !forest.leaf_probs.len().is_multiple_of(classes) {
        return Err(Error::invalid(format!(
            "forest has {} leaf values, which is not a whole number of rows of {classes} classes",
            forest.leaf_probs.len()
        )));
    }
    if let Some(i) = forest.leaf_probs.iter().position(|p| !p.is_finite()) {
        return Err(Error::invalid(format!("leaf value {i} is not a finite number")));
    }
    // Formula: each leaf row holds one value per class, so rows = values / classes.
    // Example: 12 values and 3 classes are 4 rows, numbered 0 to 3.
    let rows = forest.leaf_probs.len() / classes;
    let count = forest.nodes.len();
    for (i, n) in forest.nodes.iter().enumerate() {
        if n.feature == LEAF {
            if n.left as usize >= rows {
                return Err(Error::invalid(format!("node {i}: leaf row {} of {rows} rows", n.left)));
            }
            continue;
        }
        if n.feature >= forest.num_features {
            return Err(Error::invalid(format!(
                "node {i}: feature channel {} but the forest has {}",
                n.feature, forest.num_features
            )));
        }
        if !n.threshold.is_finite() {
            return Err(Error::invalid(format!("node {i}: threshold is not a finite number")));
        }
        if n.left as usize >= count || n.right as usize >= count {
            return Err(Error::invalid(format!("node {i}: child index out of range ({count} nodes)")));
        }
    }
    if let Some(r) = forest.tree_roots.iter().find(|&&r| r as usize >= count) {
        return Err(Error::invalid(format!("tree root {r} is out of range ({count} nodes)")));
    }
    longest_path(forest)
}

/// Longest root-to-leaf path over all trees; an error for a cycle or a path above
/// [`MAX_DEPTH`]. Indices must have been checked before. No recursion, and every node is
/// worked out only once, so a damaged file cannot make this slow or overflow the stack.
fn longest_path(forest: &Forest) -> Result<u32> {
    const NEW: u32 = u32::MAX;
    const OPEN: u32 = u32::MAX - 1;
    // Per node: NEW, OPEN (on the path being followed) or the longest path below it.
    let mut height = vec![NEW; forest.nodes.len()];
    let mut stack = Vec::new();
    let mut longest = 0;
    for &root in &forest.tree_roots {
        stack.push(root as usize);
        while let Some(&i) = stack.last() {
            let n = forest.nodes[i];
            if height[i] < OPEN {
                stack.pop();
            } else if n.feature == LEAF {
                height[i] = 0;
            } else if height[i] == NEW {
                height[i] = OPEN;
                for child in [n.left as usize, n.right as usize] {
                    match height[child] {
                        OPEN => return Err(Error::invalid(format!("node {child}: the tree has a cycle"))),
                        NEW => stack.push(child),
                        _ => {}
                    }
                }
            } else {
                // Formula: longest path below a split node = 1 (this split) + the longer of
                // the paths below its two children; a leaf counts 0. Example: children with
                // 2 and 5 splits below them give 6.
                height[i] = 1 + height[n.left as usize].max(height[n.right as usize]);
            }
        }
        let depth = height[root as usize];
        if depth > MAX_DEPTH {
            return Err(Error::invalid(format!("a tree has {depth} levels of splits; at most {MAX_DEPTH} are allowed")));
        }
        longest = longest.max(depth);
    }
    Ok(longest)
}

/// The class probabilities of one voxel, computed on the CPU. `row[f]` is the value of
/// feature channel `f`. This is the rule that the shader follows.
///
/// A NaN value goes right at every split (`NaN <= t` is false). A channel that `row` does
/// not have counts as NaN. For a forest that fails [`check_forest`] the numbers have no
/// meaning, but the function neither panics nor loops forever.
///
/// ```
/// use rvox_core::{Forest, ForestNode, LEAF};
/// let leaf = |row| ForestNode { feature: LEAF, threshold: 0.0, left: row, right: 0 };
/// // One tree: "feature 0 <= 0.5?" yes -> class 0, no -> class 1.
/// let forest = Forest {
///     num_classes: 2,
///     num_features: 1,
///     tree_roots: vec![0],
///     nodes: vec![ForestNode { feature: 0, threshold: 0.5, left: 1, right: 2 }, leaf(0), leaf(1)],
///     leaf_probs: vec![1.0, 0.0, 0.0, 1.0],
/// };
/// assert_eq!(rvox_forest_gpu::reference_predict_row(&forest, &[0.5]), [1.0, 0.0]);
/// assert_eq!(rvox_forest_gpu::reference_predict_row(&forest, &[f32::NAN]), [0.0, 1.0]);
/// ```
pub fn reference_predict_row(forest: &Forest, row: &[f32]) -> Vec<f32> {
    let classes = forest.num_classes as usize;
    // A usable forest has at least one full leaf row.
    if classes > forest.leaf_probs.len() {
        return Vec::new();
    }
    let mut sum = vec![0.0f32; classes];
    for &root in &forest.tree_roots {
        let mut i = root as usize;
        for _ in 0..=MAX_DEPTH {
            let Some(n) = forest.nodes.get(i) else { break };
            if n.feature == LEAF {
                // Formula: value of class c in leaf row r = leaf_probs[r * classes + c].
                let base = (n.left as usize).saturating_mul(classes);
                for (s, p) in sum.iter_mut().zip(forest.leaf_probs.iter().skip(base)) {
                    *s += p;
                }
                break;
            }
            // Formula: the split rule. Go left when value <= threshold, else right.
            // Example: threshold 0.5: values 0.2 and 0.5 go left, 0.7 and NaN go right.
            let x = row.get(n.feature as usize).copied().unwrap_or(f32::NAN);
            i = if x <= n.threshold { n.left } else { n.right } as usize;
        }
    }
    let trees = forest.tree_roots.len().max(1) as f32;
    // Formula: probability of class c = (sum over all trees of the leaf value of c) / trees,
    // that is the mean vote of the trees. Example: two trees give class c 1.0 and 0.5, so
    // its probability is (1.0 + 0.5) / 2 = 0.75.
    sum.iter().map(|s| s / trees).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rvox_core::ForestNode;

    pub(crate) fn split(feature: u32, threshold: f32, left: u32, right: u32) -> ForestNode {
        ForestNode { feature, threshold, left, right }
    }

    pub(crate) fn leaf(row: u32) -> ForestNode {
        ForestNode { feature: LEAF, threshold: 0.0, left: row, right: 0 }
    }

    /// Two trees, two features, three classes.
    pub(crate) fn two_trees() -> Forest {
        Forest {
            num_classes: 3,
            num_features: 2,
            tree_roots: vec![0, 5],
            nodes: vec![
                split(0, 0.5, 1, 2),
                leaf(0),
                split(1, 0.25, 3, 4),
                leaf(1),
                leaf(2),
                split(1, 0.75, 6, 7),
                leaf(3),
                leaf(2),
            ],
            leaf_probs: vec![
                1.0, 0.0, 0.0, // row 0
                0.0, 1.0, 0.0, // row 1
                0.0, 0.0, 1.0, // row 2
                0.5, 0.5, 0.0, // row 3
            ],
        }
    }

    /// One tree that is a chain of `depth` splits, all on feature 0.
    fn chain(depth: u32) -> Forest {
        let mut nodes = Vec::new();
        for d in 0..depth {
            // Node d is a split: left = the shared leaf at index `depth`, right = next.
            let next = if d + 1 == depth { depth } else { d + 1 };
            nodes.push(split(0, 0.0, depth, next));
        }
        nodes.push(leaf(0));
        Forest { num_classes: 1, num_features: 1, tree_roots: vec![0], nodes, leaf_probs: vec![1.0] }
    }

    fn broken(change: impl FnOnce(&mut Forest)) -> String {
        let mut f = two_trees();
        change(&mut f);
        check_forest(&f).expect_err("must be rejected").to_string()
    }

    #[test]
    fn accepts_good_forests() {
        check_forest(&two_trees()).unwrap();
        assert_eq!(checked_depth(&two_trees()).unwrap(), 2);
        // A tree that is only a leaf, and the same root used twice.
        let mut f = two_trees();
        f.tree_roots = vec![1, 1];
        assert_eq!(checked_depth(&f).unwrap(), 0);
        // The leaf threshold is not used.
        f.nodes[1].threshold = f32::NAN;
        check_forest(&f).unwrap();
        // The largest allowed number of classes.
        let mut f = two_trees();
        f.num_classes = MAX_CLASSES;
        f.leaf_probs = vec![0.0; MAX_CLASSES as usize * 4];
        check_forest(&f).unwrap();
    }

    #[test]
    fn rejects_wrong_counts() {
        assert!(broken(|f| f.num_classes = 0).contains("no classes"));
        assert!(broken(|f| f.num_classes = MAX_CLASSES + 1).contains("at most 32"));
        assert!(broken(|f| f.num_features = 0).contains("no feature"));
        assert!(broken(|f| f.tree_roots.clear()).contains("no trees"));
        assert!(broken(|f| f.nodes.clear()).contains("no nodes"));
        assert!(broken(|f| f.leaf_probs.clear()).contains("whole number"));
        assert!(broken(|f| f.leaf_probs.push(0.0)).contains("whole number"));
        assert!(check_forest(&Forest::default()).is_err());
    }

    #[test]
    fn rejects_bad_indices() {
        assert!(broken(|f| f.tree_roots[1] = 8).contains("tree root 8"));
        assert!(broken(|f| f.nodes[0].left = 8).contains("child index"));
        assert!(broken(|f| f.nodes[0].right = u32::MAX).contains("child index"));
        assert!(broken(|f| f.nodes[0].feature = 2).contains("feature channel 2"));
        assert!(broken(|f| f.nodes[1].left = 4).contains("leaf row 4"));
    }

    #[test]
    fn rejects_non_finite_numbers() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(broken(|f| f.nodes[0].threshold = bad).contains("threshold"));
            assert!(broken(|f| f.leaf_probs[5] = bad).contains("leaf value 5"));
        }
    }

    #[test]
    fn rejects_cycles() {
        assert!(broken(|f| f.nodes[0].left = 0).contains("cycle"));
        assert!(broken(|f| f.nodes[2].right = 0).contains("cycle"));
        assert!(broken(|f| f.nodes[5].left = 5).contains("cycle"));
    }

    #[test]
    fn depth_limit() {
        assert_eq!(checked_depth(&chain(MAX_DEPTH)).unwrap(), MAX_DEPTH);
        let e = check_forest(&chain(MAX_DEPTH + 1)).unwrap_err().to_string();
        assert!(e.contains("65 levels"), "{e}");
        // A very long chain must be rejected without a stack overflow.
        assert!(check_forest(&chain(200_000)).is_err());
        // The CPU walk stops at the limit: a too deep path adds nothing.
        assert_eq!(reference_predict_row(&chain(MAX_DEPTH), &[1.0]), [1.0]);
        assert_eq!(reference_predict_row(&chain(MAX_DEPTH + 1), &[1.0]), [0.0]);
    }

    #[test]
    fn shared_children_are_checked_once() {
        // Both children of every split are the next node: 2^64 paths, but only 65 nodes.
        let mut nodes: Vec<_> = (0..MAX_DEPTH).map(|d| split(0, 0.0, d + 1, d + 1)).collect();
        nodes.push(leaf(0));
        let f = Forest { num_classes: 1, num_features: 1, tree_roots: vec![0], nodes, leaf_probs: vec![1.0] };
        assert_eq!(checked_depth(&f).unwrap(), MAX_DEPTH);
    }

    #[test]
    fn reference_known_answers() {
        let f = two_trees();
        // Tree 1: x0 <= 0.5 -> row 0. Tree 2: x1 <= 0.75 -> row 3.
        assert_eq!(reference_predict_row(&f, &[0.2, 0.1]), [0.75, 0.25, 0.0]);
        // x0 > 0.5, x1 <= 0.25 -> row 1; row 3.
        assert_eq!(reference_predict_row(&f, &[0.9, 0.1]), [0.25, 0.75, 0.0]);
        // x1 > 0.25 -> row 2; x1 > 0.75 -> row 2.
        assert_eq!(reference_predict_row(&f, &[0.9, 0.8]), [0.0, 0.0, 1.0]);
        // Exactly on the threshold goes left.
        assert_eq!(reference_predict_row(&f, &[0.5, 0.75]), [0.75, 0.25, 0.0]);
    }

    #[test]
    fn reference_non_finite_values() {
        let f = two_trees();
        // NaN goes right everywhere: row 2 in both trees.
        assert_eq!(reference_predict_row(&f, &[f32::NAN, f32::NAN]), [0.0, 0.0, 1.0]);
        assert_eq!(reference_predict_row(&f, &[f32::NEG_INFINITY, f32::INFINITY]), [0.5, 0.0, 0.5]);
        // Missing channels count as NaN.
        assert_eq!(reference_predict_row(&f, &[]), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn reference_never_panics_on_broken_forests() {
        assert!(reference_predict_row(&Forest::default(), &[]).is_empty());
        let mut f = two_trees();
        f.num_classes = u32::MAX;
        assert!(reference_predict_row(&f, &[0.0, 0.0]).is_empty());
        let mut f = two_trees();
        f.nodes[0] = split(0, 0.5, 0, 0);
        f.nodes[5] = split(9, 0.5, 99, 99);
        assert_eq!(reference_predict_row(&f, &[0.0, 0.0]), [0.0, 0.0, 0.0]);
        f.nodes[0] = leaf(u32::MAX - 1);
        assert_eq!(reference_predict_row(&f, &[0.0, 0.0]), [0.0, 0.0, 0.0]);
        f.tree_roots.clear();
        assert_eq!(reference_predict_row(&f, &[0.0, 0.0]), [0.0, 0.0, 0.0]);
    }
}
