//! Checks of a forest that came from outside.

use rvox_core::{Error, Forest, LEAF, Result};

/// Largest allowed distance of the sum of a leaf row from 1.
pub const LEAF_SUM_TOLERANCE: f64 = 1e-3;

fn bad(msg: impl std::fmt::Display) -> Error {
    Error::invalid(format!("broken forest: {msg}"))
}

/// The cheap checks: numbers of classes, features and trees, and the leaf table length.
pub(crate) fn check_header(forest: &Forest) -> Result<()> {
    let nc = forest.num_classes as usize;
    if !(1..=crate::MAX_CLASSES).contains(&nc) {
        return Err(bad(format!("{nc} classes (allowed: 1 to {})", crate::MAX_CLASSES)));
    }
    if forest.num_features == 0 {
        return Err(bad("no features"));
    }
    if forest.tree_roots.is_empty() {
        return Err(bad("no trees"));
    }
    if !forest.leaf_probs.len().is_multiple_of(nc) {
        return Err(bad("the length of the leaf table is not a multiple of the number of classes"));
    }
    Ok(())
}

/// Check a forest that came from a file: sizes match, every index in range, no node reachable
/// twice / no cycles, every leaf row sums to 1 (tolerance 1e-3), thresholds finite. Leaf
/// values must also be finite and not negative, and a leaf must have `right == 0`.
pub fn validate(forest: &Forest) -> Result<()> {
    check_header(forest)?;
    let nc = forest.num_classes as usize;
    for (row, probs) in forest.leaf_probs.chunks_exact(nc).enumerate() {
        // Formula: sum = p_1 + p_2 + ... + p_k over the classes of the leaf; it must be 1
        // (100 %), allowing for rounding.
        let sum: f64 = probs.iter().map(|&p| f64::from(p)).sum();
        if probs.iter().any(|p| !p.is_finite() || *p < 0.0) || (sum - 1.0).abs() > LEAF_SUM_TOLERANCE {
            return Err(bad(format!("leaf row {row} is not a set of probabilities (sum {sum})")));
        }
    }
    let rows = forest.leaf_probs.len() / nc;
    let nodes = forest.nodes.len();
    for (i, n) in forest.nodes.iter().enumerate() {
        if !n.threshold.is_finite() {
            return Err(bad(format!("node {i}: threshold is not finite")));
        }
        if n.feature == LEAF {
            if n.left as usize >= rows || n.right != 0 {
                return Err(bad(format!("node {i}: bad leaf")));
            }
        } else if n.feature >= forest.num_features || n.left as usize >= nodes || n.right as usize >= nodes {
            return Err(bad(format!("node {i}: feature or child index out of range")));
        }
    }
    // Walk all trees. A node that is met a second time is shared or part of a cycle.
    let mut seen = vec![false; nodes];
    let mut todo = forest.tree_roots.clone();
    while let Some(i) = todo.pop() {
        let Some(node) = forest.nodes.get(i as usize) else {
            return Err(bad(format!("tree root {i} is out of range")));
        };
        if std::mem::replace(&mut seen[i as usize], true) {
            return Err(bad(format!("node {i} is reached twice (shared node or cycle)")));
        }
        if node.feature != LEAF {
            todo.extend([node.left, node.right]);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::ForestNode;

    fn leaf(row: u32) -> ForestNode {
        ForestNode { feature: LEAF, threshold: 0.0, left: row, right: 0 }
    }

    fn small() -> Forest {
        Forest {
            num_classes: 2,
            num_features: 1,
            tree_roots: vec![0],
            nodes: vec![ForestNode { feature: 0, threshold: 0.5, left: 1, right: 2 }, leaf(0), leaf(1)],
            leaf_probs: vec![1.0, 0.0, 0.25, 0.75],
        }
    }

    #[test]
    fn accepts_a_good_forest_and_small_rounding() {
        validate(&small()).unwrap();
        let mut f = small();
        f.leaf_probs[3] = 0.7505;
        validate(&f).unwrap();
    }

    #[test]
    fn rejects_broken_forests() {
        type Break = fn(&mut Forest);
        let cases: [(&str, Break); 18] = [
            ("no classes", |f| f.num_classes = 0),
            ("too many classes", |f| f.num_classes = 256),
            ("wrong num_classes", |f| f.num_classes = 3),
            ("wrong num_features", |f| f.num_features = 0),
            ("no trees", |f| f.tree_roots.clear()),
            ("root out of range", |f| f.tree_roots = vec![3]),
            ("root used twice", |f| f.tree_roots = vec![0, 0]),
            ("feature out of range", |f| f.nodes[0].feature = 1),
            ("child out of range", |f| f.nodes[0].right = 3),
            ("cycle", |f| f.nodes[0].left = 0),
            ("shared child", |f| f.nodes[0].right = 1),
            ("leaf row out of range", |f| f.nodes[1].left = 2),
            ("leaf with a right child", |f| f.nodes[1].right = 1),
            ("leaf sum", |f| f.leaf_probs[1] = 0.5),
            ("negative share", |f| f.leaf_probs[..2].copy_from_slice(&[2.0, -1.0])),
            ("leaf NaN", |f| f.leaf_probs[0] = f32::NAN),
            ("threshold NaN", |f| f.nodes[0].threshold = f32::NAN),
            ("short leaf table", |f| {
                f.leaf_probs.pop();
            }),
        ];
        for (name, break_it) in cases {
            let mut f = small();
            break_it(&mut f);
            assert!(validate(&f).is_err(), "{name} was accepted");
        }
    }
}
