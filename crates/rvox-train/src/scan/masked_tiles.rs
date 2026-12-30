use rvox_core::{BitMask, CancelToken, Dims, Result, VoxelBox};

/// Crop an existing grid of slice tiles. Each box still uses the feature and vote margins
/// of the caller, including the mask voxels outside its cropped bounds.
pub(crate) fn crop_masked_tiles(
    tiles: Vec<VoxelBox>,
    mask: &BitMask,
    cancel: &CancelToken,
) -> Result<Vec<VoxelBox>> {
    let mut cropped = Vec::with_capacity(tiles.len());
    for tile in tiles {
        cancel.check()?;
        if let Some((bounds, _)) = mask.bounds_in(tile) {
            cropped.push(bounds);
        }
    }
    cancel.check()?;
    Ok(cropped)
}

/// A split can make additional submissions, readbacks, and file writes. Charge each tile
/// some fixed work and require a saving beyond the cost estimate before splitting.
const TILE_OVERHEAD: u128 = 32 * 32 * 32;
const MIN_HALF: u32 = 32;
const MAX_TILES_PER_BASE: usize = 12;

pub(super) struct MaskPlan {
    alignment: u32,
    halo: [u32; 3],
}

impl MaskPlan {
    pub(super) fn new(alignment: u32, halo: [u32; 3]) -> Self {
        Self {
            alignment: alignment.max(1),
            halo,
        }
    }

    /// Plan one base tile. None means planning stopped before the tile's contents were known.
    pub(super) fn tile(
        &self,
        mask: &BitMask,
        base: VoxelBox,
        cancel: &CancelToken,
    ) -> Option<(Vec<VoxelBox>, u64)> {
        if cancel.is_cancelled() {
            return None;
        }
        let Some((bounds, count)) = mask.bounds_in(base) else {
            return Some((Vec::new(), 0));
        };
        let core = self.aligned(bounds, base);
        // Dense boxes would need to retain most of their voxels after any split.
        let Some(first) = (count <= core.voxels() as u64 / 2)
            .then(|| self.split(mask, core, cancel, MAX_TILES_PER_BASE))
            .flatten()
        else {
            return Some((vec![core], count));
        };

        // A wide filter margin duplicates work across child boundaries. Keep
        // one level when both margins together cover the smallest half.
        if self.halo.iter().any(|&h| h >= MIN_HALF / 2) {
            return Some((first.into_iter().map(|(b, _)| b).collect(), count));
        }
        // The first split already counted each child's occupancy. Only revisit sparse children,
        // and only once. The extra scans cover at most the disjoint cores from the first split.
        let dims = mask.dims();
        let mut remaining = MAX_TILES_PER_BASE - first.len();
        let mut tiles = Vec::with_capacity(first.len());
        for (parent, occupied) in first {
            if remaining > 0
                && occupied <= parent.voxels() as u64 / 2
                && let Some(children) = self.split(mask, parent, cancel, remaining + 1)
                && children.iter().map(|(b, _)| self.expanded_voxels(*b, dims)).sum::<u128>()
                    < self.expanded_voxels(parent, dims)
            {
                remaining -= children.len() - 1;
                tiles.extend(children.into_iter().map(|(b, _)| b));
            } else {
                tiles.push(parent);
            }
        }
        Some((tiles, count))
    }

    /// A reduced overlay cell can be written by only one tile. At the outer edges the base
    /// grid is already clipped to the requested region.
    fn aligned(&self, bounds: VoxelBox, base: VoxelBox) -> VoxelBox {
        let f = self.alignment;
        let start = std::array::from_fn(|a| (bounds.origin[a] / f * f).max(base.origin[a]));
        let end = bounds.end();
        let base_end = base.end();
        VoxelBox::new(
            start,
            std::array::from_fn(|a| {
                end[a].div_ceil(f).saturating_mul(f).min(base_end[a]) - start[a]
            }),
        )
    }

    fn cost(&self, tile: VoxelBox, dims: Dims) -> u128 {
        tile.voxels() as u128 + self.expanded_voxels(tile, dims) + TILE_OVERHEAD
    }

    fn expanded_voxels(&self, tile: VoxelBox, dims: Dims) -> u128 {
        tile.expanded(self.halo, dims).voxels() as u128
    }

    /// Examine the half-boxes once. Their bounds also give the bounds of every partition
    /// that splits along one or two of those axes, which can cost less with a wide halo.
    fn split(
        &self,
        mask: &BitMask,
        core: VoxelBox,
        cancel: &CancelToken,
        max_tiles: usize,
    ) -> Option<Vec<(VoxelBox, u64)>> {
        let mid: [u32; 3] = std::array::from_fn(|a| {
            (core.origin[a] + core.size[a] / 2) / self.alignment * self.alignment
        });
        let end = core.end();
        let axes = (0..3)
            .filter(|&a| {
                mid[a].saturating_sub(core.origin[a]) >= MIN_HALF
                    && end[a].saturating_sub(mid[a]) >= MIN_HALF
            })
            .fold(0, |bits, a| bits | 1 << a);
        if axes == 0 {
            return None;
        }
        let mut bounds = [None; 8];
        for (cell, to) in bounds
            .iter_mut()
            .enumerate()
            .filter(|(cell, _)| cell & !axes == 0)
        {
            if cancel.is_cancelled() {
                return None;
            }
            let start = std::array::from_fn(|a| {
                if cell & (1 << a) == 0 {
                    core.origin[a]
                } else {
                    mid[a]
                }
            });
            let part = VoxelBox::new(
                start,
                std::array::from_fn(|a| {
                    let hi = if axes & (1 << a) != 0 && cell & (1 << a) == 0 {
                        mid[a]
                    } else {
                        end[a]
                    };
                    hi - start[a]
                }),
            );
            *to = mask.bounds_in(part);
        }
        let dims = mask.dims();
        let original = self.cost(core, dims);
        let mut best_cost = original;
        let mut best = Vec::new();
        for split in (1..=axes).filter(|&s| s & !axes == 0) {
            let mut groups = [None; 8];
            for (cell, &part) in bounds.iter().enumerate() {
                if let Some((bounds, count)) = part {
                    let group = &mut groups[cell & split];
                    *group = Some(group.map_or((bounds, count), |(b, n)| {
                        (enclose(b, bounds), n + count)
                    }));
                }
            }
            let boxes = groups.into_iter().flatten().map(|(b, n)| (self.aligned(b, core), n));
            let tiles = boxes.clone().count();
            if tiles < 2 || tiles > max_tiles {
                continue;
            }
            let cost = boxes.clone().map(|(b, _)| self.cost(b, dims)).sum();
            if cost < best_cost && cost <= original - original / 8 {
                best_cost = cost;
                best.clear();
                best.extend(boxes);
            }
        }
        (!best.is_empty()).then_some(best)
    }
}

/// The smallest box containing both input boxes.
fn enclose(a: VoxelBox, b: VoxelBox) -> VoxelBox {
    let start = std::array::from_fn(|i| a.origin[i].min(b.origin[i]));
    let ae = a.end();
    let be = b.end();
    VoxelBox::new(start, std::array::from_fn(|i| ae[i].max(be[i]) - start[i]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::LabelReduction;

    fn check_coverage(mask: &BitMask, base: VoxelBox, boxes: &[VoxelBox], factor: u32) {
        let reduction = LabelReduction::new(factor);
        for (i, at) in boxes.iter().enumerate() {
            assert_eq!(at.intersect(&base), *at);
            assert!(mask.any_in(*at));
            for prev in &boxes[..i] {
                let overlap = reduction
                    .reduced_box(*at)
                    .intersect(&reduction.reduced_box(*prev));
                assert!(
                    overlap.is_empty(),
                    "{at:?} and {prev:?} share a reduced cell"
                );
            }
        }
        assert_eq!(
            boxes.iter().map(|&b| mask.count_in(b)).sum::<u64>(),
            mask.count_in(base)
        );
    }

    #[test]
    fn separated_clusters_are_classified_in_smaller_aligned_boxes() {
        let dims = Dims::new(131, 128, 126);
        let mut mask = BitMask::new(dims);
        let base = VoxelBox::new([3, 4, 5], [123, 117, 114]);
        for [x, y, z] in [[4, 5, 5], [64, 107, 31], [124, 118, 117]] {
            for dz in 0..2 {
                for dy in 0..2 {
                    mask.set_run(y + dy, z + dz, x, x + 2);
                }
            }
        }
        mask.set(130, 100, 80, true);
        let (boxes, count) = MaskPlan::new(7, [6, 5, 4])
            .tile(&mask, base, &CancelToken::new())
            .unwrap();
        assert_eq!(count, 24);
        assert!(boxes.len() > 1);
        assert!(boxes.iter().map(VoxelBox::voxels).sum::<usize>() < base.voxels() / 40);
        check_coverage(&mask, base, &boxes, 7);
    }

    #[test]
    fn wide_halo_can_make_a_split_more_expensive() {
        let dims = Dims::new(128, 128, 128);
        let mut mask = BitMask::new(dims);
        let base = VoxelBox::of_dims(dims);
        mask.set(0, 60, 60, true);
        mask.set(127, 67, 67, true);
        let cancel = CancelToken::new();
        let (narrow, _) = MaskPlan::new(1, [0; 3]).tile(&mask, base, &cancel).unwrap();
        let (wide, _) = MaskPlan::new(1, [128; 3])
            .tile(&mask, base, &cancel)
            .unwrap();
        // For this narrow core, even with no halo the extra submission outweighs a split.
        assert_eq!(narrow, [VoxelBox::new([0, 60, 60], [128, 8, 8])]);
        assert_eq!(wide, narrow);
        mask.set(0, 0, 0, true);
        mask.set(127, 127, 127, true);
        assert!(
            MaskPlan::new(1, [0; 3])
                .tile(&mask, base, &cancel)
                .unwrap()
                .0
                .len()
                > 1
        );
        assert_eq!(
            MaskPlan::new(1, [128; 3])
                .tile(&mask, base, &cancel)
                .unwrap()
                .0,
            [base]
        );
    }

    #[test]
    fn second_level_reduces_expanded_volume_along_a_clipped_diagonal() {
        let dims = Dims::new(224, 224, 224);
        let base = VoxelBox::new([3; 3], [220; 3]);
        let mut mask = BitMask::new(dims);
        for x in 0..dims.x {
            mask.set(x, x, x, true);
        }
        let cancel = CancelToken::new();
        let plan = MaskPlan::new(7, [6, 5, 4]);
        let first = plan.split(&mask, base, &cancel, MAX_TILES_PER_BASE).unwrap();
        let (boxes, count) = plan.tile(&mask, base, &cancel).unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(boxes.len(), 4);
        let wide = MaskPlan::new(7, [35; 3]);
        let first_only = wide.split(&mask, base, &cancel, MAX_TILES_PER_BASE).unwrap();
        assert_eq!(wide.tile(&mask, base, &cancel).unwrap().0, first_only.into_iter().map(|t| t.0).collect::<Vec<_>>());
        assert_eq!(count, 220);
        let before: u128 = first.iter().map(|(b, _)| plan.expanded_voxels(*b, dims)).sum();
        let after: u128 = boxes.iter().map(|&b| plan.expanded_voxels(b, dims)).sum();
        assert!(after < before);
        check_coverage(&mask, base, &boxes, 7);
    }

    #[test]
    fn second_level_respects_the_submission_limit() {
        let dims = Dims::new(224, 224, 224);
        let base = VoxelBox::of_dims(dims);
        let mut mask = BitMask::new(dims);
        // Leave enough empty space between octants to pay for the first
        // split, and at least two 32-voxel halves within each octant.
        for x in [0, 154] {
            for y in [0, 154] {
                for z in [0, 154] {
                    for offset in [0, 65] {
                        mask.set(x + offset, y + offset, z + offset, true);
                    }
                }
            }
        }
        let (boxes, count) = MaskPlan::new(7, [6, 5, 4])
            .tile(&mask, base, &CancelToken::new())
            .unwrap();
        assert_eq!(count, 16);
        assert_eq!(boxes.len(), MAX_TILES_PER_BASE);
        check_coverage(&mask, base, &boxes, 7);
    }

    #[test]
    fn dense_tiles_keep_the_grid_and_empty_tiles_are_left_out() {
        let dims = Dims::new(65, 64, 64);
        let mut mask = BitMask::new(dims);
        let base = VoxelBox::of_dims(dims);
        let plan = MaskPlan::new(1, [0; 3]);
        let cancel = CancelToken::new();
        assert_eq!(plan.tile(&mask, base, &cancel), Some((vec![], 0)));
        for z in 0..dims.z {
            for y in 0..dims.y {
                mask.set_run(y, z, 0, dims.x);
            }
        }
        assert_eq!(
            plan.tile(&mask, base, &cancel),
            Some((vec![base], base.voxels() as u64))
        );
        cancel.cancel();
        assert_eq!(plan.tile(&mask, base, &cancel), None);
    }

    #[test]
    fn slice_tiles_are_cropped_and_empty_slices_are_skipped() {
        let dims = Dims::new(130, 8, 4);
        let mut mask = BitMask::new(dims);
        mask.set(64, 2, 1, true);
        mask.set(66, 3, 1, true);
        mask.set(129, 7, 3, true);
        mask.set(1, 0, 1, true);
        let requested = vec![
            VoxelBox::new([63, 1, 0], [67, 7, 1]),
            VoxelBox::new([63, 1, 1], [67, 7, 1]),
            VoxelBox::new([63, 1, 3], [67, 7, 1]),
        ];
        let cancel = CancelToken::new();
        assert_eq!(
            crop_masked_tiles(requested.clone(), &mask, &cancel).unwrap(),
            [
                VoxelBox::new([64, 2, 1], [3, 2, 1]),
                VoxelBox::new([129, 7, 3], [1; 3]),
            ]
        );
        cancel.cancel();
        assert!(matches!(
            crop_masked_tiles(requested, &mask, &cancel),
            Err(rvox_core::Error::Cancelled)
        ));
        assert!(matches!(
            crop_masked_tiles(Vec::new(), &mask, &cancel),
            Err(rvox_core::Error::Cancelled)
        ));
    }
}
