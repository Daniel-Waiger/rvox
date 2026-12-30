//! The bit mask of a [`ThresholdRule`] on a volume.
//!
//! The mask takes 1 bit per voxel (a scan of 3712 x 3712 x 2511 voxels: 4.3 GB). Besides the
//! mask, [`threshold_mask`] needs nothing that grows with the scan, [`grow`] a copy of
//! `radius + 1` slices, and the clean-up steps 4 bytes per run of voxels along x (see
//! `rvox-objects`).

use crate::Axis;
use crate::threshold::auto_thresholds;
use rayon::prelude::*;
use rvox_core::{
    BitMask, CancelToken, Dims, Error, Histogram, KeptRange, Result, ThresholdRule, ThresholdSource, Volume, VoxelBox,
    mask::fill_bits, threshold::MAX_GROW_VOXELS,
};
use rvox_objects::{Connectivity, fill_holes, remove_small_objects};

/// The mask of one rule, with what it was made from.
#[derive(Clone, Debug)]
pub struct RuleOutcome {
    /// Of the size of the volume, or of the box that was asked for.
    pub mask: BitMask,
    /// The thresholds of an automatic rule; empty for a manual rule.
    pub thresholds: Vec<u32>,
    /// The raw values that the rule keeps (before the clean-up steps).
    pub range: KeptRange,
}

/// The values of one row that are in `min..=min + span`, as bits.
fn pack<T: Copy + Into<u32>>(values: &[T], min: u32, span: u32, row: &mut [u64]) {
    for (word, chunk) in row.iter_mut().zip(values.chunks(64)) {
        let mut w = 0u64;
        for (i, &v) in chunk.iter().enumerate() {
            w |= u64::from(v.into().wrapping_sub(min) <= span) << i;
        }
        *word = w;
    }
}

fn threshold_rows<T: Copy + Into<u32> + Sync>(
    data: &[T],
    dims: Dims,
    at: VoxelBox,
    range: KeptRange,
    mask: &mut BitMask,
    cancel: &CancelToken,
) -> Result<()> {
    let (row_words, slice_words) = (mask.row_words(), mask.slice_words());
    let (width, span) = (at.size[0] as usize, range.max - range.min);
    mask.words_mut().par_chunks_mut(slice_words).enumerate().try_for_each(|(z, slice)| {
        cancel.check()?;
        for (y, row) in slice.chunks_mut(row_words).enumerate() {
            let start = dims.index(at.origin[0], at.origin[1] + y as u32, at.origin[2] + z as u32);
            pack(&data[start..start + width], range.min, span, row);
        }
        Ok(())
    })
}

/// The voxels of the box `at` whose raw value is in `range`, as a mask of the size of the box.
/// Use [`VoxelBox::of_dims`] for the whole volume.
pub fn threshold_mask(volume: &Volume, at: VoxelBox, range: KeptRange, cancel: &CancelToken) -> Result<BitMask> {
    let dims = volume.dims();
    if at.is_empty() || VoxelBox::of_dims(dims).intersect(&at) != at {
        return Err(Error::invalid(format!("the box {at:?} is empty or outside the scan of size {dims:?}")));
    }
    cancel.check()?;
    let mut mask = BitMask::new(Dims::new(at.size[0], at.size[1], at.size[2]));
    if range.min > range.max {
        return Ok(mask);
    }
    if let Some(data) = volume.as_u8() {
        threshold_rows(data, dims, at, range, &mut mask, cancel)?;
    } else if let Some(data) = volume.as_u16() {
        threshold_rows(data, dims, at, range, &mut mask, cancel)?;
    }
    Ok(mask)
}

/// Grow the dilated row `row` by `by` voxels to both sides (`by` < 64).
fn widen(row: &mut [u64], by: u32) {
    let mut done = 0;
    while done < by {
        // A row that reaches `done` voxels has no gaps when it is shifted by `done + 1` at most.
        let step = (done + 1).min(by - done);
        for i in (0..row.len()).rev() {
            let carry = if i > 0 { row[i - 1] >> (64 - step) } else { 0 };
            row[i] |= (row[i] << step) | carry;
        }
        for i in 0..row.len() {
            let carry = row.get(i + 1).map_or(0, |&next| next << (64 - step));
            row[i] |= (row[i] >> step) | carry;
        }
        done += step;
    }
}

/// Set every voxel within the distance `radius` (in voxels, centre to centre) of a set voxel:
/// a dilation by a ball. `radius` is at most [`MAX_GROW_VOXELS`].
///
/// Why a ball and not a cube: a separable cube (x, then y, then z) is a little faster but grows
/// `radius * 1.7` along the diagonals, so the result would depend on how an object is turned.
/// The ball is still cheap on bits: for a row of the result, the rows within the radius are
/// combined with OR, from the far reach along x to the near one, and widened along x between
/// the groups. Voxels are taken as cubes.
///
/// The mask is changed in place, slice by slice; a copy of the last `radius + 1` slices keeps
/// what they were before.
pub fn grow(mask: &mut BitMask, radius: u32, cancel: &CancelToken) -> Result<()> {
    if radius > MAX_GROW_VOXELS {
        return Err(Error::invalid(format!("grow by {MAX_GROW_VOXELS} voxels at most, got {radius}")));
    }
    let d = mask.dims();
    if radius == 0 || d.voxels() == 0 {
        return Ok(());
    }
    cancel.check()?;
    // A ball of radius 64 reaches 64 voxels along x; one shift moves less than a word.
    const { assert!(MAX_GROW_VOXELS <= 64) };
    let (row_words, slice_words, tail) = (mask.row_words(), mask.slice_words(), mask.last_word_bits());
    let (ny, nz) = (d.y as usize, d.z as usize);
    let r = radius as i64;
    // The rows (dy, dz) of the ball, with their reach along x, farthest reach first:
    // reach = the largest w with w^2 + dy^2 + dz^2 <= r^2.
    let mut rows: Vec<(u32, isize, isize)> = Vec::new();
    for dz in -r..=r {
        for dy in -r..=r {
            let rest = r * r - dy * dy - dz * dz;
            if rest >= 0 {
                rows.push((rest.isqrt() as u32, dy as isize, dz as isize));
            }
        }
    }
    rows.sort_unstable_by_key(|&(reach, ..)| std::cmp::Reverse(reach));
    // Rows with no voxel set, as they were before the step.
    let used: Vec<bool> = mask.words().par_chunks(row_words).map(|row| row.iter().any(|&w| w != 0)).collect();

    let keep = radius as usize + 1;
    let mut before: Vec<Vec<u64>> = vec![Vec::new(); keep.min(nz)];
    let slots = before.len();
    let words = mask.words_mut();
    for z in 0..nz {
        cancel.check()?;
        let (_, from_here) = words.split_at_mut(z * slice_words);
        let (here, after) = from_here.split_at_mut(slice_words);
        before[z % slots].clear();
        before[z % slots].extend_from_slice(here);
        let (before, after) = (&before, &*after);
        here.par_chunks_mut(row_words).enumerate().for_each(|(y, out)| {
            out.fill(0);
            let mut reach = None;
            for &(w, dy, dz) in &rows {
                let (sy, sz) = (y as isize + dy, z as isize + dz);
                if sy < 0 || sy >= ny as isize || sz < 0 || sz >= nz as isize {
                    continue;
                }
                let (sy, sz) = (sy as usize, sz as usize);
                if !used[sy + ny * sz] {
                    continue;
                }
                let source = if sz <= z {
                    &before[sz % slots][sy * row_words..]
                } else {
                    &after[(sz - z - 1) * slice_words + sy * row_words..]
                };
                if let Some(last) = reach {
                    widen(out, last - w);
                }
                reach = Some(w);
                for (a, &b) in out.iter_mut().zip(source) {
                    *a |= b;
                }
            }
            if let Some(last) = reach {
                widen(out, last);
                if let Some(end) = out.last_mut() {
                    *end &= tail;
                }
            }
        });
    }
    Ok(())
}

/// Run a rule on a volume: threshold, then remove small objects (26 neighbours), fill holes and
/// grow, each only when the rule asks for it.
///
/// The thresholds of an automatic rule come from `histogram`, the histogram of the WHOLE scan;
/// `None` computes it here. `region` limits the mask to a box (for a preview or the clip box):
/// the clean-up steps then see the box only, so that near its faces they can differ from the
/// same part of the mask of the whole scan.
pub fn apply_rule(
    volume: &Volume,
    rule: &ThresholdRule,
    histogram: Option<&Histogram>,
    region: Option<VoxelBox>,
    cancel: &CancelToken,
) -> Result<RuleOutcome> {
    let rule = &rule.resolved(volume)?;
    cancel.check()?;
    let voxel = volume.voxel_type();
    let thresholds = match rule.source {
        ThresholdSource::Manual { .. } => Vec::new(),
        ThresholdSource::Auto { method, .. } => match histogram {
            Some(h) if h.voxel != voxel => {
                return Err(Error::invalid(format!("a {:?} histogram for a {voxel:?} scan", h.voxel)));
            }
            Some(h) => auto_thresholds(h, method),
            None => auto_thresholds(&crate::histogram(volume), method),
        },
    };
    let range = rule.kept_range(&thresholds, voxel.max_value());
    let at = region.unwrap_or_else(|| VoxelBox::of_dims(volume.dims()));
    let mut mask = threshold_mask(volume, at, range, cancel)?;
    clean_up(&mut mask, rule, volume.spacing_um(), cancel, &|_| {})?;
    Ok(RuleOutcome { mask, thresholds, range })
}

/// The steps of [`build_mask`], for a line about the work that goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskStage {
    Threshold,
    Specks,
    Holes,
    Grow,
}

/// The mask of a whole scan as the program shows it.
#[derive(Clone, Debug)]
pub struct BuiltMask {
    pub outcome: RuleOutcome,
    /// Why the clean-up steps were left out: they gave an error, and the mask is the plain
    /// threshold. `None`: the mask is that of the whole rule.
    pub plain_because: Option<String>,
}

/// [`apply_rule`] for the whole scan, in which an error of a clean-up step (for example a mask of
/// too many pieces) gives the plain threshold and a word about it, not an error. A cancel is an
/// error as always. `stage` hears of each step before it starts.
pub fn build_mask(
    volume: &Volume,
    rule: &ThresholdRule,
    histogram: Option<&Histogram>,
    cancel: &CancelToken,
    stage: &dyn Fn(MaskStage),
) -> Result<BuiltMask> {
    let rule = &rule.resolved(volume)?;
    stage(MaskStage::Threshold);
    let plain = ThresholdRule { min_object_voxels: 0, extent: None, fill_holes: false, grow_voxels: 0, ..*rule };
    rule.check()?;
    let mut outcome = apply_rule(volume, &plain, histogram, None, cancel)?;
    let cleaned = clean_up(&mut outcome.mask, rule, volume.spacing_um(), cancel, stage);
    let plain_because = match cleaned {
        Ok(()) => None,
        Err(Error::Cancelled) => return Err(Error::Cancelled),
        Err(e) => {
            cancel.check()?;
            // A step before the one that failed may have changed the mask.
            stage(MaskStage::Threshold);
            outcome.mask = threshold_mask(volume, VoxelBox::of_dims(volume.dims()), outcome.range, cancel)?;
            Some(e.to_string())
        }
    };
    Ok(BuiltMask { outcome, plain_because })
}

fn clean_up(mask: &mut BitMask, rule: &ThresholdRule, spacing: [f64; 3], cancel: &CancelToken, stage: &dyn Fn(MaskStage)) -> Result<()> {
    if let Some(extent) = rule.extent {
        stage(MaskStage::Specks);
        let index = rvox_objects::SpeckIndex::new(mask, cancel)?;
        index.filter_extent(mask, extent.voxels(spacing)?, extent.all_axes, cancel)?;
    } else if rule.min_object_voxels > 1 {
        stage(MaskStage::Specks);
        remove_small_objects(mask, rule.min_object_voxels, Connectivity::TwentySix, cancel)?;
    }
    if rule.fill_holes {
        stage(MaskStage::Holes);
        fill_holes(mask, cancel)?;
    }
    if rule.grow_voxels > 0 {
        stage(MaskStage::Grow);
        grow(mask, rule.grow_voxels, cancel)?;
    }
    Ok(())
}

/// One slice as a picture of the kept voxels: `yes` where the grey value is in `range`, `no`
/// elsewhere, with the size `[width, height]` of the picture. `step` takes every `step`-th voxel
/// of both axes, for a picture that must follow the mouse. The axes are those of
/// [`slice_dims`](crate::slice_dims). An index past the end gives the last slice.
pub fn range_slice<T: Copy + Send + Sync>(volume: &Volume, axis: Axis, index: u32, range: KeptRange, step: u32, (yes, no): (T, T)) -> (Vec<T>, [u32; 2]) {
    let dims = volume.dims();
    if range.min > range.max {
        return picture(dims, axis, index, step, |_, _, _| no);
    }
    let span = range.max - range.min;
    let one = |v: u32| if v.wrapping_sub(range.min) <= span { yes } else { no };
    if let Some(data) = volume.as_u8() {
        picture(dims, axis, index, step, |x, y, z| one(u32::from(data[dims.index(x, y, z)])))
    } else if let Some(data) = volume.as_u16() {
        picture(dims, axis, index, step, |x, y, z| one(u32::from(data[dims.index(x, y, z)])))
    } else {
        picture(dims, axis, index, step, |_, _, _| no)
    }
}

/// [`range_slice`] for a mask that was made.
pub fn mask_slice<T: Copy + Send + Sync>(mask: &BitMask, axis: Axis, index: u32, step: u32, (yes, no): (T, T)) -> (Vec<T>, [u32; 2]) {
    picture(mask.dims(), axis, index, step, |x, y, z| if mask.get(x, y, z) { yes } else { no })
}

fn picture<T: Copy + Send + Sync>(dims: Dims, axis: Axis, index: u32, step: u32, at: impl Fn(u32, u32, u32) -> T + Sync) -> (Vec<T>, [u32; 2]) {
    let step = step.max(1);
    let (across, [w, h]) = match axis {
        Axis::Z => (dims.z, [dims.x, dims.y]),
        Axis::Y => (dims.y, [dims.x, dims.z]),
        Axis::X => (dims.x, [dims.y, dims.z]),
    };
    let i = index.min(across.saturating_sub(1));
    let size = [w.div_ceil(step), h.div_ceil(step)];
    let rows = (0..size[1]).into_par_iter().flat_map_iter(|v| {
        let at = &at;
        (0..size[0]).map(move |u| {
            let (u, v) = (u * step, v * step);
            match axis {
                Axis::Z => at(u, v, i),
                Axis::Y => at(u, i, v),
                Axis::X => at(i, u, v),
            }
        })
    });
    (rows.collect(), size)
}

/// Set every voxel of the box `b` of a mask (for tests and tools).
pub fn fill_box(mask: &mut BitMask, b: VoxelBox) {
    let b = b.intersect(&VoxelBox::of_dims(mask.dims()));
    for z in b.origin[2]..b.end()[2] {
        for y in b.origin[1]..b.end()[1] {
            fill_bits(mask.row_mut(y, z), b.origin[0], b.end()[0], true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_of_a_range_and_of_its_mask_are_equal() {
        let dims = Dims::new(70, 9, 5);
        let data: Vec<u16> = (0..dims.voxels()).map(|i| (i * 7919 % 1000) as u16).collect();
        let v = Volume::from_u16(dims, [1.0; 3], data).unwrap();
        let range = KeptRange { min: 200, max: 450 };
        let m = threshold_mask(&v, VoxelBox::of_dims(dims), range, &CancelToken::new()).unwrap();
        for (axis, n, size) in [(Axis::Z, 5, [70, 9]), (Axis::Y, 9, [70, 5]), (Axis::X, 70, [9, 5])] {
            assert_eq!(crate::slice_dims(&v, axis), (size[0], size[1]));
            for i in 0..n {
                let (a, s) = range_slice(&v, axis, i, range, 1, (true, false));
                assert_eq!(s, size);
                assert_eq!((a.clone(), s), mask_slice(&m, axis, i, 1, (true, false)));
                let (few, s) = range_slice(&v, axis, i, range, 2, (true, false));
                assert_eq!(s, size.map(|n| n.div_ceil(2)));
                assert_eq!(few[0], a[0]);
                assert_eq!(few[s[0] as usize + 1], a[size[0] as usize * 2 + 2]);
            }
        }
        assert!(range_slice(&v, Axis::Z, 99, KeptRange::NOTHING, 1, (1, 0)).0.iter().all(|&k| k == 0));
    }

    #[test]
    fn built_mask_is_that_of_the_rule() {
        let v = phantom::cube(40);
        let mut rule = ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above);
        (rule.min_object_voxels, rule.fill_holes, rule.grow_voxels) = (30, true, 1);
        let stages = std::cell::RefCell::new(Vec::new());
        let built = build_mask(&v, &rule, None, &CancelToken::new(), &|s| stages.borrow_mut().push(s)).unwrap();
        let want = apply_rule(&v, &rule, None, None, &CancelToken::new()).unwrap();
        assert!(built.plain_because.is_none() && built.outcome.mask == want.mask && built.outcome.range == want.range);
        assert_eq!(*stages.borrow(), [MaskStage::Threshold, MaskStage::Specks, MaskStage::Holes, MaskStage::Grow]);
        // A cancel in the middle is an error, not a plain mask.
        let cancel = CancelToken::new();
        let stop = |s| if s == MaskStage::Holes { cancel.cancel() };
        assert!(matches!(build_mask(&v, &rule, None, &cancel, &stop), Err(Error::Cancelled)));
    }
    use rvox_core::{Keep, ThresholdMethod, phantom};

    fn noise(dims: Dims, per_thousand: u64, seed: u64) -> BitMask {
        let mut state = seed;
        let mut m = BitMask::new(dims);
        for z in 0..dims.z {
            for y in 0..dims.y {
                for x in 0..dims.x {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    m.set(x, y, z, (state >> 33) % 1000 < per_thousand);
                }
            }
        }
        m
    }

    /// The dilation voxel by voxel.
    fn grow_slowly(m: &BitMask, r: i64) -> BitMask {
        let d = m.dims();
        let mut out = BitMask::new(d);
        for z in 0..d.z {
            for y in 0..d.y {
                for x in 0..d.x {
                    if !m.get(x, y, z) {
                        continue;
                    }
                    for dz in -r..=r {
                        for dy in -r..=r {
                            for dx in -r..=r {
                                let q = [i64::from(x) + dx, i64::from(y) + dy, i64::from(z) + dz];
                                if dx * dx + dy * dy + dz * dz <= r * r
                                    && (0..3).all(|a| q[a] >= 0 && q[a] < i64::from(d.as_array()[a]))
                                {
                                    out.set(q[0] as u32, q[1] as u32, q[2] as u32, true);
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn grow_is_a_ball() {
        for (dims, radii) in [
            (Dims::new(150, 7, 6), vec![1, 2, 5]),
            (Dims::new(20, 18, 25), vec![1, 3, 4, 9]),
            (Dims::new(200, 3, 2), vec![63, 64]),
        ] {
            for r in radii {
                let m = noise(dims, 8, u64::from(r));
                let mut got = m.clone();
                grow(&mut got, r, &CancelToken::new()).unwrap();
                assert_eq!(got, grow_slowly(&m, i64::from(r)), "{dims:?} radius {r}");
            }
        }
        let mut m = BitMask::new(Dims::new(4, 4, 4));
        assert!(grow(&mut m, MAX_GROW_VOXELS + 1, &CancelToken::new()).is_err());
    }

    #[test]
    fn mask_is_the_range_for_both_depths() {
        let cancel = CancelToken::new();
        for volume in [phantom::cube(70), phantom::cube_u16(70)] {
            let scale = if volume.as_u16().is_some() { 257 } else { 1 };
            let range = KeptRange { min: 140 * scale, max: 200 * scale };
            for at in [VoxelBox::of_dims(volume.dims()), VoxelBox::new([3, 5, 7], [66, 20, 9])] {
                let m = threshold_mask(&volume, at, range, &cancel).unwrap();
                for z in 0..at.size[2] {
                    for y in 0..at.size[1] {
                        for x in 0..at.size[0] {
                            let v = volume.get(at.origin[0] + x, at.origin[1] + y, at.origin[2] + z);
                            assert_eq!(m.get(x, y, z), range.contains(v));
                        }
                    }
                }
            }
            let all = threshold_mask(&volume, VoxelBox::of_dims(volume.dims()), range, &cancel).unwrap();
            let fraction = crate::threshold::fraction_in_range(&crate::histogram(&volume), range);
            assert_eq!(all.fraction(), fraction);
        }
        let v = phantom::cube(8);
        assert!(threshold_mask(&v, VoxelBox::new([4, 0, 0], [8, 8, 8]), KeptRange::NOTHING, &cancel).is_err());
    }

    #[test]
    fn rules_on_the_phantom() {
        // The phantom: air 0 (with a cavity), a ball of 60 with a shell of 140, and inside it a
        // dense ball 250, a rod 200 and a cube 180.
        let volume = phantom::cube(64);
        let cancel = CancelToken::new();
        let run = |rule: &ThresholdRule| apply_rule(&volume, rule, None, None, &cancel).unwrap();

        // Air against specimen: Otsu keeps all that is not air and not the grey 60, or all that
        // is not air; both are above 0.
        let otsu = run(&ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above));
        assert_eq!(otsu.thresholds.len(), 1);
        assert_eq!(otsu.range.min, otsu.thresholds[0] + 1);

        // All that is not air; with filled holes the cavity belongs to the specimen.
        let mut rule = ThresholdRule::manual(Keep::Above, 1, 255);
        let open = run(&rule).mask;
        rule.fill_holes = true;
        let full = run(&rule).mask;
        let cavity = [(0.36 * 64.0) as u32, (0.62 * 64.0) as u32, (0.62 * 64.0) as u32];
        assert!(!open.get(cavity[0], cavity[1], cavity[2]));
        assert!(full.get(cavity[0], cavity[1], cavity[2]));
        assert!(!full.get(0, 0, 0));
        let cavity_voxels = full.count() - open.count();
        // A ball of radius 0.07 * 64 = 4.5 voxels.
        assert!((300..500).contains(&cavity_voxels), "{cavity_voxels}");

        // The dense ball, the rod and the cube; the small-object step drops the smaller ones.
        let mut bright = ThresholdRule::manual(Keep::Above, 170, 255);
        let all = run(&bright).mask;
        bright.min_object_voxels = 600;
        let large = run(&bright).mask;
        let ball = run(&ThresholdRule::manual(Keep::Above, 245, 255)).mask;
        assert!(large.count() >= ball.count() && large.count() < all.count());
        bright.grow_voxels = 2;
        let grown = run(&bright).mask;
        assert!(grown.count() > large.count());

        // A box of the mask equals the box of the whole mask when there is no clean-up.
        let at = VoxelBox::new([10, 20, 30], [40, 30, 20]);
        let plain = ThresholdRule::manual(Keep::Between, 100, 200);
        let part = apply_rule(&volume, &plain, None, Some(at), &cancel).unwrap().mask;
        assert_eq!(part, run(&plain).mask.sub_box(at).unwrap());

        cancel.cancel();
        assert!(matches!(apply_rule(&volume, &plain, None, None, &cancel), Err(Error::Cancelled)));
    }
}
