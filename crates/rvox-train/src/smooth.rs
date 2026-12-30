//! "Smooth the result": each voxel takes the class that its neighbourhood supports most.
//!
//! **What is smoothed.** The votes of the trees, not the class numbers. A voxel asks the trees
//! of the forest in order and stops, as it does without smoothing, when the trees that are left
//! cannot change its own class (a look every 4 trees). Every tree asked gives a share for each
//! class; the vote of class `c` is the mean share of the trees asked, kept as one byte:
//! `q[c] = round(255 * sum[c] / trees asked)`. The stop saves about half of the trees; to walk
//! all of them made a run over a whole scan 70 % slower.
//!
//! **The formula.** `score[c] = sum of q[c] over the neighbourhood`, and the voxel takes the
//! class with the largest score. The neighbourhood is a box of `2 r + 1` voxels on a side
//! around the voxel (`r` = the radius, 1 to 3); with the neighbourhood 2-D of the classifier it
//! is a square within the slice. It is a box mean: every neighbour counts the same, and the
//! division by the number of voxels is left out because it is the same for every class.
//!
//! * Voxels outside the scan and outside the mask do not vote. A voxel outside the mask has no
//!   class.
//! * A tie keeps the class that the voxel has on its own (the one with the largest `p`); when
//!   that class is not among the tied ones, the first of them in the class list.
//!
//! The numbers are whole numbers, so the graphics card (`scan/smooth.wgsl`) and the processor
//! (here) give the same class for every voxel.

use rayon::prelude::*;
use rvox_core::{BitMask, BlockF32, Dims, Forest, LEAF, VoxelBox};

/// The vote of a probability: `round(255 * p)`.
pub(crate) fn quantize(p: f32) -> u8 {
    // `as` cuts the fraction and gives 0 for a value that is not a number.
    (p.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Trees between two looks at the lead (`LOOK` of `forest.wgsl`).
const LOOK: usize = 4;

/// The class (index + 1) of one row of features on its own, and its votes into `votes` (one
/// byte for each class): the walk of `scan/forest.wgsl`, step for step.
pub(crate) fn tree_votes(forest: &Forest, row: &[f32], sum: &mut [f32], votes: &mut [u8]) -> u8 {
    let classes = sum.len();
    let trees = forest.tree_roots.len();
    sum.fill(0.0);
    let mut asked = 0;
    let mut best = 0;
    while asked < trees {
        for &root in &forest.tree_roots[asked..(asked + LOOK).min(trees)] {
            let mut node = forest.nodes[root as usize];
            while node.feature != LEAF {
                let left = row[node.feature as usize] <= node.threshold;
                node = forest.nodes[if left { node.left } else { node.right } as usize];
            }
            let at = node.left as usize * classes;
            sum.iter_mut().zip(&forest.leaf_probs[at..at + classes]).for_each(|(s, p)| *s += p);
        }
        asked = (asked + LOOK).min(trees);
        best = (1..classes).fold(0, |best, c| if sum[c] > sum[best] { c } else { best });
        let second = (0..classes).filter(|&c| c != best).map(|c| sum[c]).fold(0.0, f32::max);
        if sum[best] - second > (trees - asked) as f32 * 1.002 + 0.05 {
            break;
        }
    }
    let t = asked as u32;
    for (q, s) in votes.iter_mut().zip(sum) {
        let sixteenths = (*s * 16.0 + 0.5) as u32;
        *q = ((sixteenths * 510 + 16 * t) / (32 * t)).min(255) as u8;
    }
    (best + 1) as u8
}

/// The box that votes for the voxels of `tile`: `tile` grown by `reach` on each axis, cut to
/// the scan.
pub(crate) fn grow(tile: VoxelBox, reach: [u32; 3], dims: Dims) -> VoxelBox {
    let end = dims.as_array();
    let from = [0, 1, 2].map(|a| tile.origin[a].saturating_sub(reach[a]));
    let to = [0, 1, 2].map(|a| (tile.origin[a] + tile.size[a]).saturating_add(reach[a]).min(end[a]));
    VoxelBox::new(from, [0, 1, 2].map(|a| to[a] - from[a]))
}

/// The votes of the voxels of a box.
pub(crate) struct Votes {
    pub at: VoxelBox,
    pub classes: usize,
    /// The class of each voxel on its own (index + 1), x fastest.
    pub own: Vec<u8>,
    /// For the votes of a second pass: the class of each voxel in the first pass (index + 1).
    pub first: Option<Vec<u8>>,
    /// `votes[c * voxels + voxel]`.
    pub votes: Vec<u8>,
}

impl Votes {
    /// From the probabilities `p(class, voxel)`; the class of a voxel on its own is the first
    /// one with the largest probability.
    pub fn from_probs(at: VoxelBox, classes: usize, p: impl Fn(usize, usize) -> f32) -> Self {
        let n = at.voxels();
        let own = (0..n)
            .map(|v| {
                let best = (1..classes).fold(0, |best, c| if p(c, v) > p(best, v) { c } else { best });
                (best + 1) as u8
            })
            .collect();
        let mut votes = vec![0; classes * n];
        for (c, out) in votes.chunks_exact_mut(n.max(1)).enumerate() {
            out.iter_mut().enumerate().for_each(|(v, q)| *q = quantize(p(c, v)));
        }
        Self { at, classes, own, first: None, votes }
    }

    /// From the features of the box, on the processor.
    pub fn from_features(at: VoxelBox, forest: &Forest, features: &[BlockF32]) -> Self {
        let (n, classes) = (at.voxels(), forest.num_classes as usize);
        // Own class and votes of each voxel, side by side.
        let mut all = vec![0u8; n * (classes + 1)];
        all.par_chunks_mut(classes + 1).enumerate().for_each_init(
            || (vec![0.0; features.len()], vec![0.0; classes]),
            |(row, sum), (v, out)| {
                row.iter_mut().zip(features).for_each(|(r, f)| *r = f.data[v]);
                let (own, votes) = out.split_at_mut(1);
                own[0] = tree_votes(forest, row, sum, votes);
            },
        );
        let own = all.chunks_exact(classes + 1).map(|v| v[0]).collect();
        let mut votes = vec![0; classes * n];
        for (v, bytes) in all.chunks_exact(classes + 1).enumerate() {
            for c in 0..classes {
                votes[c * n + v] = bytes[1 + c];
            }
        }
        Self { at, classes, own, first: None, votes }
    }

    /// The class (index + 1) that the first pass alone gives each voxel of `tile`, a box within
    /// that of the votes; 0 outside the mask.
    pub fn first_of(&self, tile: VoxelBox, mask: Option<&BitMask>) -> Vec<u8> {
        let from = self.first.as_ref().unwrap_or(&self.own);
        let [nx, ny, _] = self.at.size.map(|s| s as usize);
        let off = [0, 1, 2].map(|a| (tile.origin[a] - self.at.origin[a]) as usize);
        let [sx, sy, sz] = tile.size;
        let mut out = Vec::with_capacity(tile.voxels());
        for z in 0..sz {
            for y in 0..sy {
                let start = off[0] + nx * (off[1] + y as usize + ny * (off[2] + z as usize));
                out.extend_from_slice(&from[start..start + sx as usize]);
                if let Some(m) = mask {
                    let row = out.len() - sx as usize;
                    for x in 0..sx {
                        if !m.get(x + tile.origin[0], y + tile.origin[1], z + tile.origin[2]) {
                            out[row + x as usize] = 0;
                        }
                    }
                }
            }
        }
        out
    }

    /// Which voxels of the box the mask keeps; `None`: no mask.
    pub fn inside(&self, mask: Option<&BitMask>) -> Option<Vec<bool>> {
        let ([ox, oy, oz], [sx, sy, sz]) = (self.at.origin, self.at.size);
        mask.map(|m| {
            (0..sz)
                .flat_map(|z| (0..sy).flat_map(move |y| (0..sx).map(move |x| (x + ox, y + oy, z + oz))))
                .map(|(x, y, z)| m.get(x, y, z))
                .collect()
        })
    }

    /// The smoothed classes of the voxels of `tile` (inside the box of the votes, which holds
    /// every neighbour of it that the scan has) and how unsure each is, `1 - (first score -
    /// second score) / sum of the scores`: 0 = clear, 1 = a tie.
    pub fn smooth(&self, tile: VoxelBox, reach: [u32; 3], mask: Option<&BitMask>) -> (Vec<u8>, Vec<f32>) {
        let size = self.at.size.map(|s| s as usize);
        let [nx, ny, nz] = size;
        let n = nx * ny * nz;
        let off = [0, 1, 2].map(|a| (tile.origin[a] - self.at.origin[a]) as usize);
        let core = tile.size.map(|s| s as usize);
        let out_len = core[0] * core[1] * core[2];
        let inside = self.inside(mask);
        // The range of the neighbours of position `i` on an axis of `len` voxels.
        let span = |i: usize, axis: usize, len: usize| i.saturating_sub(reach[axis] as usize)..(i + reach[axis] as usize + 1).min(len);

        // One class at a time, in parallel: the sums along x, then y, then z.
        let scores: Vec<Vec<u32>> = (0..self.classes)
            .into_par_iter()
            .map(|c| {
                let votes = &self.votes[c * n..(c + 1) * n];
                let value = |v: usize| if inside.as_ref().is_none_or(|m| m[v]) { u32::from(votes[v]) } else { 0 };
                let mut along_x = vec![0u32; core[0] * ny * nz];
                for (row, out) in along_x.chunks_exact_mut(core[0]).enumerate() {
                    for (x, out) in out.iter_mut().enumerate() {
                        *out = span(x + off[0], 0, nx).map(|i| value(row * nx + i)).sum();
                    }
                }
                let mut along_y = vec![0u32; core[0] * core[1] * nz];
                for (at, out) in along_y.iter_mut().enumerate() {
                    let (x, y, z) = (at % core[0], at / core[0] % core[1], at / (core[0] * core[1]));
                    *out = span(y + off[1], 1, ny).map(|j| along_x[x + core[0] * (j + ny * z)]).sum();
                }
                (0..out_len)
                    .map(|at| {
                        let (xy, z) = (at % (core[0] * core[1]), at / (core[0] * core[1]));
                        span(z + off[2], 2, nz).map(|k| along_y[xy + core[0] * core[1] * k]).sum()
                    })
                    .collect()
            })
            .collect();

        (0..out_len)
            .into_par_iter()
            .map(|at| {
                let (x, y, z) = (at % core[0], at / core[0] % core[1], at / (core[0] * core[1]));
                let v = x + off[0] + nx * (y + off[1] + ny * (z + off[2]));
                if inside.as_ref().is_some_and(|m| !m[v]) {
                    return (0, 0.0);
                }
                let own = usize::from(self.own[v]) - 1;
                let (mut best, mut first, mut second, mut sum) = (0, 0u32, 0u32, 0u64);
                for (c, s) in scores.iter().enumerate() {
                    let s = s[at];
                    sum += u64::from(s);
                    if c == 0 || s > first || (s == first && c == own) {
                        second = if c == 0 { 0 } else { first };
                        (best, first) = (c, s);
                    } else if s > second {
                        second = s;
                    }
                }
                let unsure = if sum == 0 { 1.0 } else { 1.0 - (first - second) as f32 / sum as f32 };
                ((best + 1) as u8, unsure)
            })
            .unzip()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Votes of a 2-class box from the class of each voxel, all trees for it.
    fn of_labels(size: [u32; 3], labels: &[u8]) -> Votes {
        Votes::from_probs(VoxelBox::new([0; 3], size), 2, |c, v| if usize::from(labels[v]) == c + 1 { 1.0 } else { 0.0 })
    }

    #[test]
    fn a_single_wrong_voxel_goes_and_a_square_stays() {
        // 7 x 7: a square of 4 x 4 of class 2, and one single voxel of class 2.
        let labels: Vec<u8> = (0..49).map(|i| if (i % 7 < 4 && i / 7 < 4) || i == 6 * 7 + 6 { 2 } else { 1 }).collect();
        let all = VoxelBox::new([0; 3], [7, 7, 1]);
        let (got, unsure) = of_labels(all.size, &labels).smooth(all, [1, 1, 0], None);
        assert_eq!(got[6 * 7 + 6], 1, "the speckle");
        assert_eq!((got[0], got[7 + 1], got[2 * 7 + 2]), (2, 2, 2), "the square");
        assert_eq!(got[3 * 7 + 3], 1, "its corner has 4 votes of 9");
        assert!(unsure.iter().all(|u| (0.0..=1.0).contains(u)));
    }

    #[test]
    fn a_tie_keeps_the_own_class_and_the_mask_does_not_vote() {
        // Two voxels of two classes: each has one vote for each class.
        let all = VoxelBox::new([0; 3], [2, 1, 1]);
        let votes = of_labels(all.size, &[1, 2]);
        assert_eq!(votes.smooth(all, [1, 0, 0], None).0, [1, 2]);
        // Three voxels, the middle one outside the mask: it gets no class and gives no vote.
        let all = VoxelBox::new([0; 3], [3, 1, 1]);
        let mut mask = BitMask::new(Dims::new(3, 1, 1));
        mask.set(0, 0, 0, true);
        mask.set(2, 0, 0, true);
        assert_eq!(of_labels(all.size, &[1, 2, 1]).smooth(all, [1, 0, 0], Some(&mask)).0, [1, 0, 1]);
        assert_eq!((quantize(0.0), quantize(1.0), quantize(0.5), quantize(f32::NAN)), (0, 255, 128, 0));
    }
}
