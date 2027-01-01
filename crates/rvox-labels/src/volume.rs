//! The sparse label volume: chunk storage, single voxels, statistics and copies.

use crate::history::{History, Snapshots};
use rvox_core::{Block, BlockU8, Dims, VoxelBox};
use std::collections::HashMap;
use std::sync::Arc;

/// Edge length in voxels of one storage chunk.
pub const CHUNK_EDGE: u32 = 32;
const EDGE: usize = CHUNK_EDGE as usize;
/// Voxels in one chunk.
pub(crate) const CHUNK_VOXELS: usize = EDGE * EDGE * EDGE;
/// Largest number of voxels a copy ([`LabelVolume::read_box`], [`LabelVolume::slice`]) can have.
const MAX_COPY_VOXELS: u64 = 1 << 31;

/// Chunk position `(cz, cy, cx)`. z first, so that sorted keys are in scan order.
pub(crate) type Key = (u32, u32, u32);

/// The chunk that holds voxel `(x, y, z)` and the position of the voxel inside it.
///
/// Formula: chunk coordinate `c = x / 32` (same for y and z), and
/// `local = lx + 32 * (ly + 32 * lz)` with `lx = x % 32`. In words: the volume is cut
/// into cubes of 32 voxels per edge; the first part says which cube, the second which
/// cell of that cube, counted row by row, then plane by plane. Example: x = 70, y = 1,
/// z = 0 is in chunk (2, 0, 0) (as x, y, z) at cell `6 + 32 * 1 = 38`.
#[inline]
pub(crate) fn split(x: u32, y: u32, z: u32) -> (Key, usize) {
    let key = (z / CHUNK_EDGE, y / CHUNK_EDGE, x / CHUNK_EDGE);
    let local = (x % CHUNK_EDGE) as usize + EDGE * ((y % CHUNK_EDGE) as usize + EDGE * (z % CHUNK_EDGE) as usize);
    (key, local)
}

/// The voxel position `[x, y, z]` of cell `local` of chunk `key` (the reverse of [`split`]).
#[inline]
pub(crate) fn join(key: Key, local: usize) -> [u32; 3] {
    let (lx, ly, lz) = (local % EDGE, local / EDGE % EDGE, local / (EDGE * EDGE));
    [key.2 * CHUNK_EDGE + lx as u32, key.1 * CHUNK_EDGE + ly as u32, key.0 * CHUNK_EDGE + lz as u32]
}

/// One cube of 32^3 labels.
#[derive(Clone)]
pub(crate) struct Chunk {
    /// `CHUNK_VOXELS` labels.
    pub(crate) data: Arc<[u8]>,
    /// Number of voxels that are not 0. A chunk with 0 is removed from the map.
    pub(crate) used: u32,
}

impl Chunk {
    pub(crate) fn empty() -> Self {
        Self { data: vec![0; CHUNK_VOXELS].into(), used: 0 }
    }

    /// Change one cell and keep `used` and the per-label `counts` right.
    #[inline]
    pub(crate) fn write(&mut self, local: usize, label: u8, counts: &mut [u64; 256]) {
        let old = self.data[local];
        if old == label {
            return;
        }
        if old != 0 {
            self.used -= 1;
            counts[old as usize] -= 1;
        }
        if label != 0 {
            self.used += 1;
            counts[label as usize] += 1;
        }
        Arc::make_mut(&mut self.data)[local] = label;
    }
}

/// Slice orientation: the axis that is perpendicular to the slice.
///
/// The mapping of image coordinates `(u, v)` to voxels is the one of
/// `rvox_proc::slice_to_frame` (also documented in `rvox-measure`, `model.rs`):
/// `Z` = xy plane (u = x, v = y), `Y` = xz plane (u = x, v = z),
/// `X` = yz plane (u = y, v = z).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SliceAxis {
    X,
    Y,
    Z,
}

impl SliceAxis {
    /// The volume axes (0 = x, 1 = y, 2 = z) of `u`, `v` and of the slice index.
    pub(crate) fn axes(self) -> (usize, usize, usize) {
        match self {
            SliceAxis::X => (1, 2, 0),
            SliceAxis::Y => (0, 2, 1),
            SliceAxis::Z => (0, 1, 2),
        }
    }
}

/// Sparse label volume: chunks of 32^3 voxels, allocated on first write.
///
/// A new volume keeps at most 100 undo steps and about 64 MiB of history
/// (see [`LabelVolume::set_history_limit`]).
#[derive(Clone)]
pub struct LabelVolume {
    pub(crate) dims: Dims,
    pub(crate) chunks: HashMap<Key, Chunk>,
    /// Number of voxels of each label value (entry 0 is not used).
    pub(crate) counts: [u64; 256],
    pub(crate) history: History,
    /// `Some` while a stroke is open: the content of each changed chunk before the stroke.
    pub(crate) stroke: Option<Snapshots>,
}

impl std::fmt::Debug for LabelVolume {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LabelVolume").field("dims", &self.dims).field("chunks", &self.chunks.len()).finish()
    }
}

impl LabelVolume {
    /// An empty label volume (all voxels 0) of the given size.
    pub fn new(dims: Dims) -> Self {
        Self { dims, chunks: HashMap::new(), counts: [0; 256], history: History::default(), stroke: None }
    }

    pub fn dims(&self) -> Dims {
        self.dims
    }

    /// A bounded, read-only snapshot of completed labels. Chunk contents are shared until
    /// a later write, and the edit history is omitted.
    pub fn snapshot(&self, max_chunks: usize, max_labelled: u64) -> Option<Self> {
        if self.stroke.is_some() || self.chunks.len() > max_chunks || self.counts.iter().sum::<u64>() > max_labelled {
            return None;
        }
        Some(Self { dims: self.dims, chunks: self.chunks.clone(), counts: self.counts, history: History::default(), stroke: None })
    }

    /// True when `(x, y, z)` is a voxel of the volume.
    #[inline]
    pub(crate) fn inside(&self, x: u32, y: u32, z: u32) -> bool {
        x < self.dims.x && y < self.dims.y && z < self.dims.z
    }

    /// Label of one voxel; 0 outside the volume.
    #[inline]
    pub fn get(&self, x: u32, y: u32, z: u32) -> u8 {
        if !self.inside(x, y, z) {
            return 0;
        }
        let (key, local) = split(x, y, z);
        self.chunks.get(&key).map_or(0, |c| c.data[local])
    }

    /// True when no voxel has a label.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// Number of voxels of each label value 1..=255 (255 entries; index 0 = label 1).
    pub fn counts(&self) -> Vec<u64> {
        self.counts[1..].to_vec()
    }

    /// The chunk positions in scan order (z, then y, then x).
    pub(crate) fn sorted_keys(&self) -> Vec<Key> {
        let mut keys: Vec<Key> = self.chunks.keys().copied().collect();
        keys.sort_unstable();
        keys
    }

    /// Smallest box around all labelled voxels, `None` when empty.
    pub fn bounds(&self) -> Option<VoxelBox> {
        let mut lo = [u32::MAX; 3];
        let mut hi = [0u32; 3]; // highest labelled position on each axis
        for (&key, chunk) in &self.chunks {
            // A chunk that lies completely inside the box found so far cannot enlarge it.
            let first = join(key, 0);
            if (0..3).all(|a| first[a] >= lo[a] && first[a].saturating_add(CHUNK_EDGE - 1) <= hi[a]) {
                continue;
            }
            for (local, _) in chunk.data.iter().enumerate().filter(|(_, v)| **v != 0) {
                let p = join(key, local);
                for a in 0..3 {
                    lo[a] = lo[a].min(p[a]);
                    hi[a] = hi[a].max(p[a]);
                }
            }
        }
        // Size of a range that includes both ends: highest - lowest + 1.
        (lo[0] != u32::MAX).then(|| VoxelBox::new(lo, [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1]))
    }

    /// All labelled voxels as (position, class index = label - 1), in x-fastest scan
    /// order (by z, then y, then x).
    pub fn labelled(&self) -> Vec<([u32; 3], u8)> {
        let total: u64 = self.counts[1..].iter().sum();
        let mut out = Vec::with_capacity(total as usize);
        let mut chunks: Vec<(Key, &Chunk)> = self.chunks.iter().map(|(&k, c)| (k, c)).collect();
        chunks.sort_unstable_by_key(|c| c.0);
        // Chunks of one layer (same cz) share their z planes; chunks of one row (same
        // cy) share their x rows. Walking layer, z, row, y, chunk, x gives scan order.
        for layer in chunks.chunk_by(|a, b| a.0.0 == b.0.0) {
            for lz in 0..EDGE {
                for row in layer.chunk_by(|a, b| a.0.1 == b.0.1) {
                    for ly in 0..EDGE {
                        // First cell of this x row inside a chunk (see `split`).
                        let start = EDGE * (ly + EDGE * lz);
                        for &(key, chunk) in row {
                            for (lx, &label) in chunk.data[start..start + EDGE].iter().enumerate() {
                                if label != 0 {
                                    out.push((join(key, start + lx), label - 1));
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// At most `max_per_class` voxels of each class, chosen with a seeded shuffle: the
    /// same labels and the same seed give the same result. The result is in scan order.
    ///
    /// The choice for one class does not depend on the other classes.
    pub fn sample(&self, max_per_class: usize, seed: u64) -> Vec<([u32; 3], u8)> {
        self.sample_where(max_per_class, seed, |_| true)
    }

    /// [`sample`](Self::sample) of the voxels that `keep` takes.
    pub fn sample_where(&self, max_per_class: usize, seed: u64, keep: impl Fn([u32; 3]) -> bool) -> Vec<([u32; 3], u8)> {
        let mut per_class: Vec<Vec<[u32; 3]>> = vec![Vec::new(); 256];
        for (p, class) in self.labelled().into_iter().filter(|l| keep(l.0)) {
            per_class[class as usize].push(p);
        }
        let mut out = Vec::new();
        for (class, mut positions) in per_class.into_iter().enumerate() {
            if positions.len() > max_per_class {
                // A different random sequence for each class: the seed mixed with the
                // class number times a large odd number (so that nearby seeds and
                // classes give unrelated sequences).
                let mut rng = SplitMix64(seed ^ (class as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03));
                // Seeded shuffle (Fisher-Yates, only the first `max_per_class` places):
                // for place i, pick one of the not yet used entries i..n at random and
                // swap it to place i. Every voxel has the same chance to be kept.
                // Example: n = 5, keep 2: place 0 gets one of 5, place 1 one of the 4 left.
                for i in 0..max_per_class {
                    let j = i + rng.below((positions.len() - i) as u64) as usize;
                    positions.swap(i, j);
                }
                positions.truncate(max_per_class);
            }
            out.extend(positions.into_iter().map(|p| (p, class as u8)));
        }
        out.sort_unstable_by_key(|(p, _)| (p[2], p[1], p[0]));
        out
    }

    /// Labels of one slice as a 2-D image (size `[w, h, 1]`) for the overlay. The
    /// orientation is given at [`SliceAxis`]. An index outside the volume gives a slice
    /// of zeros.
    pub fn slice(&self, axis: SliceAxis, index: u32) -> BlockU8 {
        let (ua, va, na) = axis.axes();
        let d = self.dims.as_array();
        let mut origin = [0u32; 3];
        origin[na] = index;
        let mut size = d;
        size[na] = 1;
        let block = self.read_box(VoxelBox::new(origin, size));
        if block.size == [0; 3] {
            // Too large to copy.
            return block;
        }
        // The box has size 1 on the slice axis, so its data is already in (u, v) order:
        // only the size has to be renamed to [w, h, 1].
        Block { size: [d[ua], d[va], 1], data: block.data }
    }

    /// Dense copy of a box (voxels outside the volume are 0). A box of more than 2^31
    /// voxels gives an empty block of size `[0, 0, 0]`.
    pub fn read_box(&self, b: VoxelBox) -> BlockU8 {
        let voxels = b.size.iter().try_fold(1u64, |n, &s| n.checked_mul(s as u64));
        if voxels.is_none_or(|n| n > MAX_COPY_VOXELS) {
            log::warn!("label box {b:?} is too large to copy");
            return Block { size: [0; 3], data: Vec::new() };
        }
        let mut out: BlockU8 = Block::new(b.size);
        // The part of the box that is inside the volume: from `lo` up to, not with, `hi`.
        let d = self.dims.as_array();
        let lo = b.origin;
        let hi = [0, 1, 2].map(|a| lo[a].saturating_add(b.size[a]).min(d[a]));
        if out.data.is_empty() || (0..3).any(|a| lo[a] >= hi[a]) {
            return out;
        }
        for_each_chunk(lo, hi, |key, from, to| {
            let Some(chunk) = self.chunks.get(&key) else { return };
            let n = (to[0] - from[0]) as usize;
            for z in from[2]..to[2] {
                for y in from[1]..to[1] {
                    let src = split(from[0], y, z).1;
                    let dst = out.index(from[0] - lo[0], y - lo[1], z - lo[2]);
                    out.data[dst..dst + n].copy_from_slice(&chunk.data[src..src + n]);
                }
            }
        });
        out
    }
}

/// Call `f(key, from, to)` for every chunk that meets the voxel range `lo..hi` (`hi` not
/// included, no axis empty). `from..to` is the part of the range inside that chunk.
pub(crate) fn for_each_chunk(lo: [u32; 3], hi: [u32; 3], mut f: impl FnMut(Key, [u32; 3], [u32; 3])) {
    let first = lo.map(|v| v / CHUNK_EDGE);
    let last = hi.map(|v| (v - 1) / CHUNK_EDGE);
    for cz in first[2]..=last[2] {
        for cy in first[1]..=last[1] {
            for cx in first[0]..=last[0] {
                let c = [cx, cy, cz];
                let from = [0, 1, 2].map(|a| lo[a].max(c[a] * CHUNK_EDGE));
                let to = [0, 1, 2].map(|a| hi[a].min((c[a] * CHUNK_EDGE).saturating_add(CHUNK_EDGE)));
                f((cz, cy, cx), from, to);
            }
        }
    }
}

/// A small seeded random number generator (SplitMix64, a published standard method).
struct SplitMix64(u64);

impl SplitMix64 {
    /// The next 64 random bits: a counter that moves in big steps, then its bits are
    /// mixed by shifting and multiplying so that neighbouring counts look unrelated.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number from 0 to `n - 1`.
    ///
    /// Formula: `r * n / 2^64` with `r` a random 64-bit number. `r / 2^64` is a random
    /// fraction between 0 and 1; times `n` and cut to a whole number it picks one of `n`
    /// places. Example: fraction 0.5, n = 10 gives 5.
    fn below(&mut self, n: u64) -> u64 {
        ((self.next() as u128 * n as u128) >> 64) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> LabelVolume {
        LabelVolume::new(Dims::new(40, 36, 34))
    }

    #[test]
    fn get_set_and_outside() {
        let mut v = small();
        assert!(v.is_empty());
        assert_eq!(v.dims(), Dims::new(40, 36, 34));
        assert!(v.set(39, 35, 33, 3));
        assert!(!v.set(40, 0, 0, 1) && !v.set(0, 36, 0, 1) && !v.set(0, 0, 34, 1));
        assert_eq!(v.get(39, 35, 33), 3);
        assert_eq!(v.get(0, 0, 0), 0);
        assert_eq!(v.get(u32::MAX, 0, 0), 0);
        assert!(!v.is_empty());
        assert!(v.set(39, 35, 33, 0));
        assert!(v.is_empty());
        assert!(v.chunks.is_empty());
    }

    #[test]
    fn chunk_formula() {
        assert_eq!(split(70, 1, 0), ((0, 0, 2), 38));
        assert_eq!(join((0, 0, 2), 38), [70, 1, 0]);
        assert_eq!(join(split(31, 33, 65).0, split(31, 33, 65).1), [31, 33, 65]);
    }

    #[test]
    fn counts_bounds_and_labelled_order() {
        let mut v = small();
        assert_eq!(v.bounds(), None);
        assert!(v.labelled().is_empty());
        // Positions in different chunks, given out of order.
        v.set(35, 2, 33, 2);
        v.set(1, 34, 0, 1);
        v.set(33, 1, 0, 1);
        v.set(2, 1, 0, 255);
        v.set(0, 2, 0, 1);
        let c = v.counts();
        assert_eq!(c.len(), 255);
        assert_eq!((c[0], c[1], c[254]), (3, 1, 1));
        assert_eq!(v.bounds(), Some(VoxelBox::new([0, 1, 0], [36, 34, 34])));
        assert_eq!(
            v.labelled(),
            vec![([2, 1, 0], 254), ([33, 1, 0], 0), ([0, 2, 0], 0), ([1, 34, 0], 0), ([35, 2, 33], 1)]
        );
        let mut one = small();
        one.set(5, 6, 7, 1);
        assert_eq!(one.bounds(), Some(VoxelBox::new([5, 6, 7], [1, 1, 1])));
    }

    #[test]
    fn sample_is_seeded_and_capped() {
        let mut v = small();
        for x in 0..40 {
            v.set(x, 3, 4, 1);
            v.set(x, 5, 4, 2);
        }
        v.set(7, 7, 7, 3);
        let a = v.sample(10, 42);
        assert_eq!(a, v.sample(10, 42));
        assert_ne!(a, v.sample(10, 43));
        for (class, n) in [(0u8, 10), (1, 10), (2, 1)] {
            assert_eq!(a.iter().filter(|s| s.1 == class).count(), n);
        }
        // Every sample is a real labelled voxel, none twice, in scan order.
        for w in a.windows(2) {
            assert!((w[0].0[2], w[0].0[1], w[0].0[0]) < (w[1].0[2], w[1].0[1], w[1].0[0]));
        }
        assert!(a.iter().all(|(p, c)| v.get(p[0], p[1], p[2]) == c + 1));
        // Another class does not change the choice for class 0.
        let mut w = v.clone();
        w.relabel(2, 0);
        let class0 = |s: Vec<([u32; 3], u8)>| s.into_iter().filter(|s| s.1 == 0).collect::<Vec<_>>();
        assert_eq!(class0(w.sample(10, 42)), class0(a));
        assert_eq!(v.sample(1000, 1).len(), 81);
        assert!(v.sample(0, 1).is_empty());
        assert!(small().sample(5, 1).is_empty());
    }

    #[test]
    fn random_numbers_stay_below_the_limit() {
        let mut rng = SplitMix64(1);
        let mut seen = [false; 7];
        for _ in 0..200 {
            seen[rng.below(7) as usize] = true;
        }
        assert!(seen.iter().all(|s| *s));
        assert_eq!(rng.below(1), 0);
    }

    #[test]
    fn slices_use_the_project_orientation() {
        let mut v = small();
        v.set(3, 4, 5, 9);
        for (axis, index, size, u, vv) in [
            (SliceAxis::Z, 5, [40, 36, 1], 3, 4),
            (SliceAxis::Y, 4, [40, 34, 1], 3, 5),
            (SliceAxis::X, 3, [36, 34, 1], 4, 5),
        ] {
            let s = v.slice(axis, index);
            assert_eq!(s.size, size);
            assert_eq!(s.get(u, vv, 0), 9);
            assert_eq!(s.data.iter().filter(|v| **v != 0).count(), 1);
        }
        let out = v.slice(SliceAxis::Z, 1000);
        assert_eq!(out.size, [40, 36, 1]);
        assert!(out.data.iter().all(|v| *v == 0));
    }

    #[test]
    fn read_box_across_chunks_and_outside() {
        let mut v = small();
        v.set(31, 31, 31, 1);
        v.set(32, 32, 32, 2);
        v.set(39, 35, 33, 3);
        let b = v.read_box(VoxelBox::new([30, 30, 30], [20, 20, 20]));
        assert_eq!(b.size, [20, 20, 20]);
        assert_eq!((b.get(1, 1, 1), b.get(2, 2, 2), b.get(9, 5, 3)), (1, 2, 3));
        assert_eq!(b.data.iter().filter(|v| **v != 0).count(), 3);
        assert!(v.read_box(VoxelBox::new([100, 0, 0], [2, 2, 2])).data.iter().all(|v| *v == 0));
        assert!(v.read_box(VoxelBox::new([0, 0, 0], [0, 4, 4])).data.is_empty());
        assert_eq!(v.read_box(VoxelBox::new([0, 0, 0], [u32::MAX; 3])).size, [0, 0, 0]);
    }
}
