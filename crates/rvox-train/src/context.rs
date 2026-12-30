//! The second pass: what its forest sees of the votes of the first one, on the processor.
//!
//! The definition is that of [`rvox_core::SecondPass`]. The first forest gives votes (module
//! `smooth`: the share of the trees asked, one byte for each class). For each vote image the
//! second forest gets the vote of the voxel itself, and the image smoothed at a few scales. The
//! smoothing is the ordinary feature code: an image is handed to it as if it were a small scan.
//!
//! * A smoothed value is rounded to steps of 1 / 1024. In an even area (all trees agree, which is
//!   most of a scan) the sum of the filter weights is 1 with an error in the last digit that
//!   differs between a graphics card and the processor; the rounding takes it away, so that a cut
//!   of the forest cannot fall between the two.
//! * Voxels outside the mask do not vote: with a mask the smoothed image is divided by the
//!   smoothed mask. Past the edge of the scan the nearest voxel is repeated, as for all features.
//!
//! The graphics card does the same in `scan/context.wgsl` and with `compute_votes_to_buffer` of
//! `rvox-features-gpu`.

use crate::smooth::Votes;
use rayon::prelude::*;
use rvox_core::{BitMask, BlockF32, CancelToken, Dims, FeatureSet, Forest, IntensityWindow, Result, SecondPass, Volume, VoxelBox};
use rvox_features::reduced::{input_box, levels};

/// Steps of a smoothed vote between 0 and 1 (also in `scan/context.wgsl`).
const STEPS: f32 = 1024.0;

/// `round(1024 v) / 1024`.
fn rounded(v: f32) -> f32 {
    (v * STEPS + 0.5).floor() * (1.0 / STEPS)
}

/// `round(1024 v / m) / 1024`, 0 without a mask voxel near (`m = 0`).
///
/// The step `k` is the largest whole number with `(k - 0.5) m <= 1024 v`. The division finds it up
/// to one step; the products, which every device rounds alike, then decide. So a graphics card
/// that rounds a division in another way gives the same number.
fn mean(v: f32, m: f32) -> f32 {
    if m <= 0.0 {
        return 0.0;
    }
    let x = v * STEPS;
    let mut steps = (x / m + 0.5).floor();
    if (steps - 0.5) * m > x {
        steps -= 1.0;
    } else if (steps + 0.5) * m <= x {
        steps += 1.0;
    }
    steps * (1.0 / STEPS)
}

/// The box whose votes of the first pass the second pass of the voxels of `out` needs.
pub(crate) fn votes_box(out: VoxelBox, context: &FeatureSet, dims: Dims) -> VoxelBox {
    input_box(dims, out, context)
}

/// Voxels that [`votes_box`] adds at most on each side of each axis.
///
/// Formula, for each scale: `(halo on the copy + 1) * f + f`, where `f` is the factor of the
/// reduced copy: the filter reaches `halo` voxels of the copy, the enlargement one more, and the
/// box starts at a multiple of `f`. With `f = 1` it is the halo itself.
pub(crate) fn margin(context: &FeatureSet) -> [u32; 3] {
    let mut out = [0u32; 3];
    for level in levels(context) {
        let factor = rvox_features::reduced::factors(&level.set, level.factor);
        let halo = level.set.halo();
        for a in 0..3 {
            let f = factor[a];
            let more = if f > 1 { (halo[a] + 1) * f + f } else { halo[a] };
            out[a] = out[a].max(more);
        }
    }
    out
}

/// The context features of the voxels of `core`: for each vote image the vote, then the smoothed
/// votes. `votes` holds at least [`votes_box`] of the core.
pub(crate) fn context_features(votes: &Votes, core: VoxelBox, context: &FeatureSet, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Vec<BlockF32>> {
    let n = votes.at.voxels();
    let [sx, sy, sz] = votes.at.size;
    let small = Dims::new(sx, sy, sz);
    let inner = VoxelBox::new([0, 1, 2].map(|a| core.origin[a] - votes.at.origin[a]), core.size);
    let inside = votes.inside(mask);
    let mut images: Vec<Vec<u8>> = (0..SecondPass::images(votes.classes))
        .map(|class| {
            let image = &votes.votes[class * n..(class + 1) * n];
            match &inside {
                Some(m) => image.iter().zip(m).map(|(&q, &i)| if i { q } else { 0 }).collect(),
                None => image.to_vec(),
            }
        })
        .collect();
    images.extend(inside.as_ref().map(|m| m.iter().map(|&i| if i { 255 } else { 0 }).collect()));
    let mut smoothed = Vec::new();
    for image in images {
        let image = Volume::from_u8(small, [1.0; 3], image)?;
        smoothed.extend(rvox_features::compute_region(&image, inner, context, IntensityWindow::default(), cancel)?);
    }
    Ok(finish(votes, core, context.channels(), smoothed, mask.is_some()))
}

/// The context features from the smoothed images (`smoothed[image * scales + scale]`, with a mask
/// the scales of the mask image last): the vote of the voxel in front of its scales, the mean over
/// the mask, the rounding.
pub(crate) fn finish(votes: &Votes, core: VoxelBox, scales: usize, mut smoothed: Vec<BlockF32>, masked: bool) -> Vec<BlockF32> {
    let n = votes.at.voxels();
    let images = SecondPass::images(votes.classes);
    let of_mask = smoothed.split_off(if masked { images * scales } else { smoothed.len() });
    let off = [0, 1, 2].map(|a| core.origin[a] - votes.at.origin[a]);
    let [sx, sy, _] = votes.at.size;
    let mut out = Vec::with_capacity(images * (1 + scales));
    let mut smoothed = smoothed.into_iter();
    for class in 0..images {
        let image = &votes.votes[class * n..(class + 1) * n];
        let mut own = BlockF32::new(core.size);
        for z in 0..core.size[2] {
            for y in 0..core.size[1] {
                let from = off[0] as usize + sx as usize * ((y + off[1]) as usize + sy as usize * (z + off[2]) as usize);
                let to = own.index(0, y, z);
                let row = &image[from..from + core.size[0] as usize];
                own.data[to..to + row.len()].iter_mut().zip(row).for_each(|(v, &q)| *v = f32::from(q) * (1.0 / 255.0));
            }
        }
        out.push(own);
        for (k, mut block) in smoothed.by_ref().take(scales).enumerate() {
            match of_mask.get(k) {
                Some(m) => block.data.par_iter_mut().zip(&m.data).for_each(|(v, &m)| *v = mean(*v, m)),
                None => block.data.par_iter_mut().for_each(|v| *v = rounded(*v)),
            }
            out.push(block);
        }
    }
    out
}

/// The votes of the second forest for the voxels of `out`. `features`: the image features of the
/// box of `first`, the votes of the first forest.
pub(crate) fn second_votes(first: &Votes, features: &[BlockF32], out: VoxelBox, context: &FeatureSet, forest: &Forest, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Votes> {
    let off = [0, 1, 2].map(|a| out.origin[a] - first.at.origin[a]);
    let mut all: Vec<BlockF32> = features.par_iter().map(|f| crop(f, off, out.size)).collect();
    all.extend(context_features(first, out, context, mask, cancel)?);
    Ok(Votes::from_features(out, forest, &all))
}

/// The box of `size` voxels that starts `off` voxels into `block`.
fn crop(block: &BlockF32, off: [u32; 3], size: [u32; 3]) -> BlockF32 {
    let mut out = BlockF32::new(size);
    for z in 0..size[2] {
        for y in 0..size[1] {
            let from = block.index(off[0], off[1] + y, off[2] + z);
            let to = out.index(0, y, z);
            out.data[to..to + size[0] as usize].copy_from_slice(&block.data[from..from + size[0] as usize]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Neighbourhood;

    /// Votes of two classes from the vote of the first one.
    fn votes(size: [u32; 3], first: impl Fn(u32, u32, u32) -> u8) -> Votes {
        let at = VoxelBox::new([0; 3], size);
        let mut a = Vec::new();
        for z in 0..size[2] {
            for y in 0..size[1] {
                for x in 0..size[0] {
                    a.push(first(x, y, z));
                }
            }
        }
        let own = a.iter().map(|&q| if q > 127 { 1 } else { 2 }).collect();
        let b: Vec<u8> = a.iter().map(|&q| 255 - q).collect();
        Votes { at, classes: 2, own, first: None, votes: [a, b].concat() }
    }

    #[test]
    fn an_even_area_gives_the_vote_itself_at_every_scale() {
        let set = SecondPass::new_context(Neighbourhood::Volume3D);
        let core = VoxelBox::new([20, 20, 20], [3, 2, 1]);
        for (q, want) in [(255, 1.0), (0, 0.0), (128, (128.0f32 / 255.0 * 1024.0).round() / 1024.0)] {
            let f = context_features(&votes([44, 44, 44], |_, _, _| q), core, &set, None, &CancelToken::new()).unwrap();
            assert_eq!(f.len(), 1 + 3, "two classes: one image");
            assert_eq!(f[0].data, [f32::from(q) / 255.0; 6]);
            assert!(f[1..].iter().all(|b| b.data.iter().all(|&v| v == want)), "{q}: {:?}", f[1].data);
        }
    }

    #[test]
    fn the_mean_over_a_mask_does_not_depend_on_the_rounding_of_a_division() {
        assert_eq!((mean(0.3, 0.6), mean(0.2, 0.2), mean(0.0, 0.7), mean(0.1, 0.0)), (0.5, 1.0, 0.0, 0.0));
        for i in 1..2000 {
            let (m, v) = (i as f32 / 2000.0, i as f32 / 2000.0 * ((i * 37) % 1000) as f32 / 1000.0);
            assert!((mean(v, m) - v / m).abs() <= 0.5001 / STEPS, "{v} / {m}");
        }
    }

    #[test]
    fn voxels_outside_the_mask_do_not_vote() {
        let set = SecondPass::new_context(Neighbourhood::Volume3D);
        // Inside the mask everything votes for the first class, outside nothing does.
        let mut mask = BitMask::new(Dims::new(40, 40, 40));
        for z in 0..40 {
            for y in 0..40 {
                mask.set_run(y, z, 0, 21);
            }
        }
        let v = votes([40, 40, 40], |x, _, _| if x < 21 { 255 } else { 0 });
        let core = VoxelBox::new([18, 18, 18], [3, 3, 3]);
        let with = context_features(&v, core, &set, Some(&mask), &CancelToken::new()).unwrap();
        assert!(with.iter().all(|b| b.data.iter().all(|&x| x == 1.0)), "the mean over the mask");
        let without = context_features(&v, core, &set, None, &CancelToken::new()).unwrap();
        assert!(without[3].data[0] < 0.8);
    }

    #[test]
    fn the_margin_covers_the_box() {
        for neighbourhood in [Neighbourhood::Volume3D, Neighbourhood::Slice2D] {
            let set = SecondPass::new_context(neighbourhood);
            let m = margin(&set);
            assert_eq!(m, if neighbourhood == Neighbourhood::Volume3D { [28; 3] } else { [28, 28, 0] });
            for o in 90..110 {
                let out = VoxelBox::new([o; 3], [17, 1, 30]);
                let b = votes_box(out, &set, Dims::new(400, 400, 400));
                for a in 0..3 {
                    assert!(out.origin[a] - b.origin[a] <= m[a] && b.end()[a] - out.end()[a] <= m[a], "{b:?}");
                }
            }
        }
    }
}
