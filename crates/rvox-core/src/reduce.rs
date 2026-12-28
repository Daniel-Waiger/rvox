//! A label volume (one byte per voxel) at a lower resolution, for the colours of the 3-D view
//! when the graphics card has no room for one byte per voxel of a large scan.
//!
//! One voxel of the reduced volume stands for a block of `factor` x `factor` x `factor` voxels
//! (less at the far edges when the size is not a multiple of the factor).
//!
//! **The rule.** The block gets no label only when none of its voxels has one, so that a small
//! object cannot vanish. When the block holds several labels, the one with the highest RANK
//! wins (equal rank: the larger label value). The caller gives the ranks: the class of the
//! objects ranks above the specimen, and the specimen above the background. A "most frequent
//! label" rule would not do: a prediction gives every voxel a class, and a particle of one
//! voxel would lose against the seven voxels of background around it.
//!
//! The highest rank of a block is the highest of the highest ranks of its parts, so tiles that
//! are reduced on their own give the same as the whole, when each block lies in one tile.

use crate::VoxelBox;

/// How labels are reduced: the factor per axis and the rank of each label value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelReduction {
    /// Voxels per axis that become one; 1 = no reduction.
    pub factor: u32,
    /// Rank of label `k` (higher wins). Label 0 is "no label" and always loses.
    pub rank: [u8; 256],
}

impl Default for LabelReduction {
    fn default() -> Self {
        Self::new(1)
    }
}

impl LabelReduction {
    /// Reduction by `factor`, in which a larger label value wins.
    pub fn new(factor: u32) -> Self {
        Self { factor: factor.max(1), rank: std::array::from_fn(|k| k as u8) }
    }

    /// The box of the reduced volume that the voxels of `at` lie in.
    pub fn reduced_box(&self, at: VoxelBox) -> VoxelBox {
        let f = self.factor.max(1);
        let origin = at.origin.map(|o| o / f);
        let end = at.end();
        VoxelBox::new(origin, std::array::from_fn(|a| if at.size[a] == 0 { 0 } else { end[a].div_ceil(f) - origin[a] }))
    }

    /// The box of whole blocks around `at`, inside a volume of `dims` voxels. Voxels of the
    /// scan that are reduced together must come together.
    pub fn whole_blocks(&self, at: VoxelBox, dims: [u32; 3]) -> VoxelBox {
        if at.is_empty() {
            return at;
        }
        let f = self.factor.max(1);
        let origin = at.origin.map(|o| o / f * f);
        let end = at.end();
        VoxelBox::new(origin, std::array::from_fn(|a| end[a].div_ceil(f).saturating_mul(f).min(dims[a]) - origin[a]))
    }

    /// Reduce the labels of the box `at` of the volume (x fastest, one byte per voxel of the
    /// box). Gives the box in the reduced volume and its labels. A block that reaches out of
    /// `at` counts only the voxels in `at`. Several threads do the work of a large box.
    pub fn apply(&self, at: VoxelBox, labels: &[u8]) -> (VoxelBox, Vec<u8>) {
        assert_eq!(labels.len(), at.voxels(), "one label for each voxel of the box");
        let out_box = self.reduced_box(at);
        let mut out = vec![0u8; out_box.voxels()];
        if out.is_empty() {
            return (out_box, out);
        }
        let f = self.factor.max(1);
        let slice = out_box.size[0] as usize * out_box.size[1] as usize;
        let [nx, ny, _] = at.size.map(|n| n as usize);
        // Order of two labels: rank first, then value. Label 0 is below all.
        let key = |k: u8| if k == 0 { 0 } else { (u32::from(self.rank[usize::from(k)]) << 8 | u32::from(k)) + 1 };
        let one_slice = |z: u32, out: &mut [u8]| {
            // The voxel layers of the box that fall into reduced layer `z`.
            let layer = (out_box.origin[2] + z) * f;
            let from = layer.max(at.origin[2]) - at.origin[2];
            let to = (layer + f).min(at.end()[2]) - at.origin[2];
            for vz in from..to {
                for y in 0..ny {
                    let oy = ((at.origin[1] + y as u32) / f - out_box.origin[1]) as usize;
                    let row = &labels[(vz as usize * ny + y) * nx..][..nx];
                    let first = oy * out_box.size[0] as usize;
                    let out = &mut out[first..first + out_box.size[0] as usize];
                    for (x, &k) in row.iter().enumerate() {
                        let ox = ((at.origin[0] + x as u32) / f - out_box.origin[0]) as usize;
                        if k != out[ox] && key(k) > key(out[ox]) {
                            out[ox] = k;
                        }
                    }
                }
            }
        };
        // Below this size, one thread is faster than several.
        const ALONE: usize = 4 << 20;
        let threads = if labels.len() < ALONE { 1 } else { std::thread::available_parallelism().map_or(4, |n| n.get()) };
        let per = (out_box.size[2] as usize).div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            for (i, part) in out.chunks_mut(per * slice).enumerate() {
                let one_slice = &one_slice;
                let mut work = move || {
                    for (j, out) in part.chunks_mut(slice).enumerate() {
                        one_slice((i * per + j) as u32, out);
                    }
                };
                if threads == 1 {
                    work();
                } else {
                    scope.spawn(work);
                }
            }
        });
        (out_box, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dims;

    /// Labels of a box of a volume whose voxel (x, y, z) has `f(x, y, z)`.
    fn labels(at: VoxelBox, f: impl Fn(u32, u32, u32) -> u8) -> Vec<u8> {
        let end = at.end();
        let mut out = Vec::new();
        for z in at.origin[2]..end[2] {
            for y in at.origin[1]..end[1] {
                for x in at.origin[0]..end[0] {
                    out.push(f(x, y, z));
                }
            }
        }
        out
    }

    #[test]
    fn a_small_object_survives() {
        // One voxel of label 2 in a background of label 3: it wins when its rank says so.
        let at = VoxelBox::of_dims(Dims::new(6, 6, 6));
        let data = labels(at, |x, y, z| if (x, y, z) == (3, 0, 5) { 2 } else { 3 });
        let mut r = LabelReduction::new(3);
        r.rank[2] = 9;
        let (out_box, out) = r.apply(at, &data);
        assert_eq!(out_box, VoxelBox::new([0; 3], [2; 3]));
        // Block (1, 0, 1) holds that voxel.
        assert_eq!(out, [3, 3, 3, 3, 3, 2, 3, 3]);
        // In a volume without any other label it survives with every rank.
        let alone = labels(at, |x, y, z| u8::from((x, y, z) == (3, 0, 5)));
        assert_eq!(LabelReduction::new(3).apply(at, &alone).1, [0, 0, 0, 0, 0, 1, 0, 0]);
    }

    #[test]
    fn sizes_that_the_factor_does_not_divide() {
        let at = VoxelBox::of_dims(Dims::new(7, 5, 3));
        // The last voxel of the volume is the only one with a label: the last, smaller block.
        let data = labels(at, |x, y, z| u8::from((x, y, z) == (6, 4, 2)) * 5);
        let (out_box, out) = LabelReduction::new(2).apply(at, &data);
        assert_eq!(out_box.size, [4, 3, 2]);
        assert_eq!(out.iter().filter(|&&k| k != 0).count(), 1);
        assert_eq!(out[4 * 3 + 2 * 4 + 3], 5);
        assert_eq!(LabelReduction::new(1).apply(at, &data).1, data);
    }

    #[test]
    fn a_region_maps_to_its_blocks_and_parts_give_the_whole() {
        let dims = [10, 9, 8];
        let r = LabelReduction::new(4);
        let region = r.whole_blocks(VoxelBox::new([5, 1, 7], [2, 1, 1]), dims);
        assert_eq!(region, VoxelBox::new([4, 0, 4], [4, 4, 4]));
        assert_eq!(r.reduced_box(region), VoxelBox::new([1, 0, 1], [1, 1, 1]));
        // The far edge is cut at the size of the volume.
        assert_eq!(r.whole_blocks(VoxelBox::new([9, 8, 0], [1, 1, 1]), dims), VoxelBox::new([8, 8, 0], [2, 1, 4]));
        let value = |x: u32, y: u32, z: u32| u8::from((x * 7 + y * 3 + z * 11).is_multiple_of(13)) * (1 + (x % 3) as u8);
        let all = VoxelBox::new([0; 3], dims);
        let (whole_box, whole) = r.apply(all, &labels(all, value));
        // A part of whole blocks gives the same numbers as the whole volume did there.
        let part = r.whole_blocks(VoxelBox::new([3, 3, 3], [6, 2, 2]), dims);
        let (at, out) = r.apply(part, &labels(part, value));
        let there = labels(at, |x, y, z| whole[(x + whole_box.size[0] * (y + whole_box.size[1] * z)) as usize]);
        assert_eq!(out, there);
    }

    #[test]
    fn a_large_box_on_several_threads_gives_the_same() {
        let at = VoxelBox::of_dims(Dims::new(256, 256, 96));
        let data = labels(at, |x, y, z| if (x + 2 * y + 5 * z).is_multiple_of(97) { (x % 6) as u8 } else { 0 });
        let r = LabelReduction::new(3);
        let (out_box, out) = r.apply(at, &data);
        for z in [0, 7, 31] {
            let layer = VoxelBox::new([0, 0, z * 3], [256, 256, 3.min(96 - z * 3)]);
            let part = &data[(z * 3 * 256 * 256) as usize..][..layer.voxels()];
            let slice = (out_box.size[0] * out_box.size[1]) as usize;
            assert_eq!(r.apply(layer, part).1, out[z as usize * slice..][..slice]);
        }
    }
}
