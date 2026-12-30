//! What a check needs to know of the places where nobody painted: how much the neighbours changed
//! in the scan ([`sample_changes`]), and which classes were painted far from all others only
//! ([`painted_apart`]). Both look at small boxes of the scan, not at all of it.

use crate::changes::Changes;
use crate::predictor::Predictor;
use rvox_core::{BitMask, CancelToken, Neighbourhood, Result, SecondPass, Volume, VoxelBox};
use std::collections::HashMap;

/// Side of the boxes of the sample, and their number: 16.8 million voxels, all of a scan of 256
/// voxels on a side.
const SAMPLE_SIDE: u32 = 64;
const SAMPLE_BOXES: usize = 64;
/// Largest reach, in voxels, of [`painted_apart`]: the boxes grow with its third power.
const MOST_REACH: u32 = 32;
/// Painted voxels of a class whose surroundings are looked at.
const LOOKS: usize = 48;
/// Another class is near when it has this share of the voxels around a painted one. A thread of 3
/// voxels across through a box of 33 voxels on a side has 0.6 %; single wrong voxels have less.
const NEAR_SHARE: f64 = 0.002;

/// A number that looks random, from another one.
fn mix(v: u64) -> u64 {
    let v = (v ^ (v >> 33)).wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_mul(0xff51_afd7_ed55_8ccd);
    let v = (v ^ (v >> 33)).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    v ^ (v >> 33)
}

/// What the neighbours change in a scan, from boxes at random places of it (always the same ones),
/// or from all of a small scan. `None`: the classifier does not use them. With a mask: boxes that
/// hold a voxel of it.
pub(crate) fn sample_changes(p: &Predictor, volume: &Volume, mask: Option<&BitMask>, cancel: &CancelToken) -> Result<Option<Changes>> {
    if !p.uses_neighbours() {
        return Ok(None);
    }
    let mut boxes = VoxelBox::tiles(volume.dims(), [SAMPLE_SIDE; 3]);
    boxes.retain(|b| mask.is_none_or(|m| m.any_in(*b)));
    if boxes.len() > SAMPLE_BOXES {
        let mut order: Vec<(u64, VoxelBox)> = boxes.into_iter().enumerate().map(|(i, b)| (mix(i as u64), b)).collect();
        order.sort_by_key(|o| o.0);
        boxes = order.into_iter().take(SAMPLE_BOXES).map(|o| o.1).collect();
    }
    let mut out = Changes::new(p.classes());
    p.classify_boxes(volume, &boxes, mask, cancel, |at, last, first| {
        if let Some(first) = first {
            out.add_box(at, &first, &last);
        }
    })?;
    Ok(Some(out))
}

/// How far a classifier looks, in voxels: twice the largest scale of its features and of the context
/// of its second pass, at most 32. The weights of a scale `s` lie to 95 % within `2 s` on each axis,
/// so a voxel farther than this from another class has features that know nothing of it.
/// Example: a second pass with its scales 2, 4 and 8 gives 16 voxels.
pub(crate) fn reach(features: &rvox_core::FeatureSet, second: Option<&SecondPass>) -> u32 {
    let context = second.into_iter().flat_map(|s| &s.context.features);
    let largest = features.features.iter().chain(context).map(|f| f.sigma_vox).fold(0.5, f32::max);
    ((2.0 * largest).ceil() as u32).min(MOST_REACH)
}

/// The classes that were painted only where no voxel within `reach` is painted as another class or
/// gets another class from `p`. `painted`: all painted voxels (inside the mask) with their class.
pub(crate) fn painted_apart(p: &Predictor, volume: &Volume, mask: Option<&BitMask>, painted: &[([u32; 3], u8)], reach: u32, cancel: &CancelToken) -> Result<Vec<usize>> {
    // Nothing of another slice is seen with the neighbourhood 2-D.
    let across = if p.features().neighbourhood == Neighbourhood::Slice2D { [reach, reach, 0] } else { [reach; 3] };
    let mut classes: Vec<u8> = painted.iter().map(|v| v.1).collect();
    classes.sort_unstable();
    classes.dedup();
    if classes.len() < 2 {
        return Ok(Vec::new());
    }
    let cell = |at: [u32; 3]| [0, 1, 2].map(|a| i64::from(at[a] / (across[a] + 1)));
    let mut cells: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (i, v) in painted.iter().enumerate() {
        cells.entry(cell(v.0)).or_default().push(i);
    }
    let touches = |&(at, class): &([u32; 3], u8)| {
        let c = cell(at);
        (0..27).any(|k| {
            let near = [c[0] + k % 3 - 1, c[1] + k / 3 % 3 - 1, c[2] + k / 9 - 1];
            cells.get(&near).is_some_and(|l| l.iter().any(|&i| painted[i].1 != class && (0..3).all(|a| painted[i].0[a].abs_diff(at[a]) <= across[a])))
        })
    };
    let mut out = Vec::new();
    for class in classes {
        cancel.check()?;
        let own: Vec<_> = painted.iter().filter(|v| v.1 == class).copied().collect();
        if own.iter().any(touches) {
            continue;
        }
        let dims = volume.dims();
        let boxes: Vec<VoxelBox> = own.iter().step_by(own.len().div_ceil(LOOKS)).map(|v| crate::smooth::grow(VoxelBox::new(v.0, [1; 3]), across, dims)).collect();
        let mut near = false;
        p.classify_boxes(volume, &boxes, mask, cancel, |_, labels, _| {
            let known = labels.iter().filter(|&&l| l != 0).count();
            let other = labels.iter().filter(|&&l| l != 0 && l != class + 1).count();
            near |= other as f64 > NEAR_SHARE * known as f64;
        })?;
        if !near {
            out.push(usize::from(class));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{FeatureKind, FeatureSet, FeatureSpec};

    #[test]
    fn the_reach_follows_the_largest_scale() {
        let set = |sigma_vox| FeatureSet { features: vec![FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox }], ..Default::default() };
        assert_eq!([1.0, 2.0, 5.2, 40.0].map(|s| reach(&set(s), None)), [2, 4, 11, MOST_REACH]);
        let second = SecondPass { context: SecondPass::new_context(Neighbourhood::Volume3D), ..Default::default() };
        // The context looks 2, 4 and 8 voxels far.
        assert_eq!((reach(&set(2.0), Some(&second)), reach(&set(12.0), Some(&second))), (16, 24));
    }
}
