//! The order of the tiles of a run.

use super::masked_tiles::MaskPlan;
use rayon::prelude::*;
use rvox_core::{BitMask, CancelToken, Dims, VoxelBox};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    /// Tiles that meet this box come before all others.
    first: VoxelBox,
    /// Then the tiles near this point, in voxels of the scan.
    near: [f32; 3],
}

/// What the user looks at. The window changes it while a run goes on, and the next tiles
/// follow.
#[derive(Debug)]
pub struct Focus(Mutex<Place>);

impl Focus {
    pub fn new(first: VoxelBox, near: [f32; 3]) -> Self {
        Self(Mutex::new(Place { first, near }))
    }

    pub fn set(&self, first: VoxelBox, near: [f32; 3]) {
        if let Ok(mut p) = self.0.lock() {
            *p = Place { first, near };
        }
    }
}

/// The tiles that are still to do.
pub(super) struct Tiles {
    /// In the order of the file, the next one last.
    left: Vec<VoxelBox>,
    spacing: [f32; 3],
}

impl Tiles {
    /// Cubes of `side` voxels, cut to `region`. The cubes start at multiples of `side` of the
    /// SCAN, so that a box gets the tiles of the whole scan.
    pub(super) fn new(dims: Dims, region: VoxelBox, side: u32, spacing: [f64; 3]) -> Self {
        let mut left: Vec<VoxelBox> =
            VoxelBox::tiles(dims, [side; 3]).iter().map(|t| t.intersect(&region)).filter(|t| !t.is_empty()).collect();
        left.reverse();
        let smallest = spacing.into_iter().fold(f64::INFINITY, f64::min);
        let spacing = spacing.map(|s| if smallest > 0.0 && s.is_finite() { (s / smallest) as f32 } else { 1.0 });
        Self { left, spacing }
    }

    pub(super) fn len(&self) -> usize {
        self.left.len()
    }

    /// Crop the grid tiles to the mask and split them where doing so saves enough work.
    pub(super) fn mask(&mut self, mask: &BitMask, plan: MaskPlan, cancel: &CancelToken) -> ((u32, u64), Option<u64>) {
        let planned: Vec<_> = self.left.par_iter().map(|&tile| plan.tile(mask, tile, cancel)).collect();
        let (mut skipped, mut pruned, mut mask_voxels) = (0, 0, Some(0));
        let originals = std::mem::take(&mut self.left);
        for (tile, planned) in originals.into_iter().zip(planned) {
            let Some((boxes, count)) = planned else {
                mask_voxels = None;
                self.left.push(tile);
                continue;
            };
            if let Some(total) = &mut mask_voxels {
                *total += count;
            }
            skipped += u32::from(boxes.is_empty());
            pruned += (tile.voxels() - boxes.iter().map(VoxelBox::voxels).sum::<usize>()) as u64;
            self.left.extend(boxes.into_iter().rev());
        }
        ((skipped, pruned), mask_voxels)
    }

    pub(super) fn give_back(&mut self, tile: VoxelBox) {
        self.left.push(tile);
    }

    /// The next tile. With a focus: those that meet the box first, and of these the one whose
    /// centre is nearest to the point (distances in micrometres).
    pub(super) fn take(&mut self, focus: Option<&Focus>) -> Option<VoxelBox> {
        let Some(place) = focus.and_then(|f| f.0.lock().ok().map(|p| *p)) else { return self.left.pop() };
        let key = |t: &VoxelBox| {
            let away: f32 = (0..3)
                .map(|a| {
                    let centre = t.origin[a] as f32 + t.size[a] as f32 / 2.0;
                    ((centre - place.near[a]) * self.spacing[a]).powi(2)
                })
                .sum();
            (t.intersect(&place.first).is_empty(), away)
        };
        let next = (0..self.left.len()).min_by(|&a, &b| {
            let (a, b) = (key(&self.left[a]), key(&self.left[b]));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        })?;
        Some(self.left.swap_remove(next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(mut t: Tiles, focus: Option<&Focus>) -> Vec<VoxelBox> {
        std::iter::from_fn(|| t.take(focus)).collect()
    }

    #[test]
    fn tiles_of_a_box_lie_on_the_grid_of_the_scan() {
        let dims = Dims::new(100, 50, 40);
        let whole = Tiles::new(dims, VoxelBox::of_dims(dims), 32, [1.0; 3]);
        assert_eq!(whole.len(), 4 * 2 * 2);
        assert_eq!(all(whole, None)[1], VoxelBox::new([32, 0, 0], [32, 32, 32]), "x fastest");
        let region = VoxelBox::new([30, 10, 5], [40, 20, 10]);
        let part = all(Tiles::new(dims, region, 32, [1.0; 3]), None);
        assert_eq!(part.iter().map(|t| (t.origin[0], t.size[0])).collect::<Vec<_>>(), [(30, 2), (32, 32), (64, 6)]);
        assert_eq!(part.iter().map(|t| t.voxels()).sum::<usize>(), region.voxels());
    }

    #[test]
    fn masked_volume_accounting_includes_voxels_pruned_from_nonempty_tiles() {
        let dims = Dims::new(136, 40, 32);
        let mut mask = BitMask::new(dims);
        mask.set(2, 3, 1, true);
        mask.set(133, 12, 17, true);
        let region = VoxelBox::of_dims(dims);
        let cancel = CancelToken::new();
        let mut tiles = Tiles::new(dims, region, 32, [1.0; 3]);
        let ((skipped, pruned), count) = tiles.mask(&mask, MaskPlan::new(1, [0; 3]), &cancel);
        assert_eq!((skipped, count), (8, Some(2)));
        let wanted = [VoxelBox::new([2, 3, 1], [1; 3]), VoxelBox::new([133, 12, 17], [1; 3])];
        let focused = Focus::new(wanted[1], [130.0, 12.0, 17.0]);
        assert_eq!(tiles.take(Some(&focused)), Some(wanted[1]));
        tiles.give_back(wanted[1]);
        assert_eq!(all(tiles, None), wanted.into_iter().rev().collect::<Vec<_>>());
        assert_eq!(pruned + wanted.iter().map(|b| b.voxels() as u64).sum::<u64>(), region.voxels() as u64);

        cancel.cancel();
        let mut unfinished = Tiles::new(dims, region, 32, [1.0; 3]);
        assert_eq!(unfinished.mask(&mask, MaskPlan::new(1, [0; 3]), &cancel), ((0, 0), None));
        assert_eq!(unfinished.len(), 10);
    }

    #[test]
    fn masked_tiles_cover_a_clipped_grid_without_sharing_reduced_cells() {
        let dims = Dims::new(169, 102, 100);
        let region = VoxelBox::new([3, 4, 5], [164, 92, 89]);
        let points = [[3, 4, 5], [83, 83, 83], [84, 83, 83], [166, 95, 93]];
        let mut mask = BitMask::new(dims);
        for [x, y, z] in points.into_iter().chain([[2, 4, 5], [167, 95, 93]]) {
            mask.set(x, y, z, true);
        }
        let reduction = rvox_core::LabelReduction::new(7);
        let mut tiles = Tiles::new(dims, region, 84, [1.0; 3]);
        let ((skipped, pruned), count) = tiles.mask(
            &mask,
            MaskPlan::new(reduction.factor, [2; 3]),
            &CancelToken::new(),
        );
        assert_eq!((skipped, count), (5, Some(4)));
        assert_eq!(tiles.len(), 4, "two separated points split the first grid tile");
        assert_eq!(
            pruned + tiles.left.iter().map(|b| b.voxels() as u64).sum::<u64>(),
            region.voxels() as u64
        );
        for p in points {
            assert_eq!(tiles.left.iter().filter(|tile| tile.contains(p)).count(), 1);
        }
        for (i, tile) in tiles.left.iter().enumerate() {
            assert_eq!(tile.intersect(&region), *tile);
            for prev in &tiles.left[..i] {
                assert!(
                    reduction
                        .reduced_box(*tile)
                        .intersect(&reduction.reduced_box(*prev))
                        .is_empty(),
                    "{tile:?} and {prev:?} share a reduced cell"
                );
            }
        }
        let focus = Focus::new(VoxelBox::new(points[1], [1; 3]), [3.0, 4.0, 5.0]);
        assert!(tiles.take(Some(&focus)).unwrap().contains(points[1]));
        focus.set(VoxelBox::new(points[0], [1; 3]), [83.0; 3]);
        assert!(tiles.take(Some(&focus)).unwrap().contains(points[0]));
    }

    #[test]
    fn what_the_user_looks_at_comes_first() {
        let dims = Dims::new(128, 128, 32);
        let tiles = || Tiles::new(dims, VoxelBox::of_dims(dims), 32, [1.0; 3]);
        let clip = VoxelBox::new([64, 0, 0], [64, 128, 32]);
        let focus = Focus::new(clip, [64.0, 70.0, 0.0]);
        let order = all(tiles(), Some(&focus));
        assert_eq!(order.len(), 16);
        assert_eq!(order[0].origin, [64, 64, 0]);
        assert!(order[..8].iter().all(|t| t.origin[0] >= 64) && order[8..].iter().all(|t| t.origin[0] < 64));
        // The user turns the view during the run.
        let mut t = tiles();
        t.take(Some(&focus));
        focus.set(VoxelBox::of_dims(dims), [0.0, 0.0, 0.0]);
        assert_eq!(t.take(Some(&focus)).unwrap().origin, [0, 0, 0]);
        // A tile that a card could not do is there again.
        t.give_back(order[0]);
        assert_eq!(all(t, None).len(), 15);
    }

    #[test]
    fn distances_count_in_micrometres() {
        let dims = Dims::new(64, 8, 64);
        let mut t = Tiles::new(dims, VoxelBox::of_dims(dims), 32, [1.0, 1.0, 5.0]);
        let focus = Focus::new(VoxelBox::of_dims(dims), [16.0, 4.0, 16.0]);
        t.take(Some(&focus));
        assert_eq!(t.take(Some(&focus)).unwrap().origin, [32, 0, 0], "one tile along x is nearer than one along z");
    }
}
