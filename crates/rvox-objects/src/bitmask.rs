//! Clean-up of a [`BitMask`] of a whole scan: remove small objects, fill holes.
//!
//! Both steps label connected runs along x, with the run joining of [`crate::label_components`].
//! That function writes a 32-bit id for every voxel, which is too much for a large scan. Here
//! the runs stay in the bit mask (they are read from it again when needed) and only one `u32`
//! per run is kept. So the memory besides the mask is 4 bytes per run, 8 bytes per row, and the
//! runs of a few slices.
//!
//! The limit is 2^31 - 1 runs. A mask of fine noise over a very large scan has more; the steps
//! then give an error and leave the mask as it was.

mod extent;

use crate::Connectivity;
use crate::components::{Run, earlier_rows, touching_runs};
use rayon::prelude::*;
use rvox_core::{BitMask, CancelToken, Dims, Error, Result, mask::fill_bits};

/// Mark of a root in the union-find array. The other 31 bits of a root are its weight.
const ROOT: u32 = 1 << 31;
const MAX_WEIGHT: u32 = ROOT - 1;

fn indexed_root(run: usize, entry: u32) -> usize {
    if entry & ROOT != 0 { run } else { entry as usize }
}

fn wrong_mask() -> Error {
    Error::invalid("the mask no longer matches the component index")
}

/// Append the runs of one row: stretches of set bits, or of clear bits when `clear`.
fn row_runs(row: &[u64], nx: u32, tail: u64, clear: bool, runs: &mut Vec<Run>) {
    let first = runs.len();
    for (i, &w) in row.iter().enumerate() {
        let mut bits = if clear { !w } else { w };
        if i + 1 == row.len() {
            bits &= tail;
        }
        let base = i as u32 * 64;
        while bits != 0 {
            let from = bits.trailing_zeros();
            let len = (bits >> from).trailing_ones();
            let (start, end) = (base + from, (base + from + len).min(nx));
            match runs[first..].last_mut() {
                // A run that goes on from the word before.
                Some(r) if r.end == start => r.end = end,
                _ => runs.push(Run { start, end }),
            }
            if from + len >= 64 {
                break;
            }
            bits &= u64::MAX << (from + len);
        }
    }
}

/// The runs of one slice; `ends[y]` is one past the last run of row `y`.
struct Slice {
    runs: Vec<Run>,
    ends: Vec<usize>,
}

impl Slice {
    fn read(mask: &BitMask, z: u32, clear: bool) -> Self {
        let d = mask.dims();
        let mut runs = Vec::new();
        let mut ends = Vec::with_capacity(d.y as usize);
        for y in 0..d.y {
            row_runs(mask.row(y, z), d.x, mask.last_word_bits(), clear, &mut runs);
            ends.push(runs.len());
        }
        Self { runs, ends }
    }

    fn row(&self, y: usize) -> std::ops::Range<usize> {
        let from = if y == 0 { 0 } else { self.ends[y - 1] };
        from..self.ends[y]
    }
}

fn root(parent: &mut [u32], mut i: u32) -> u32 {
    loop {
        let up = parent[i as usize];
        if up & ROOT != 0 {
            return i;
        }
        let above = parent[up as usize];
        if above & ROOT != 0 {
            return up;
        }
        parent[i as usize] = above;
        i = above;
    }
}

fn join(parent: &mut [u32], a: u32, b: u32) {
    let (a, b) = (root(parent, a), root(parent, b));
    if a != b {
        let (keep, drop) = (a.min(b), a.max(b));
        let weight = (parent[keep as usize] & MAX_WEIGHT).saturating_add(parent[drop as usize] & MAX_WEIGHT);
        parent[keep as usize] = ROOT | weight.min(MAX_WEIGHT);
        parent[drop as usize] = keep;
    }
}

/// Join the runs of `slice` with those that touch them: in the same slice (`dz` 0) or in the
/// slice before (`dz` -1, `other`). `base` and `other_base` are the places in `parent` of the
/// first run of the two slices.
fn link(
    parent: &mut [u32],
    (slice, base): (&Slice, usize),
    (other, other_base): (&Slice, usize),
    dz: isize,
    conn: Connectivity,
) {
    let (neighbours, reach) = earlier_rows(conn);
    let ny = slice.ends.len();
    for y in 0..ny {
        let here = slice.row(y);
        for &(dy, _) in neighbours.iter().filter(|n| n.1 == dz) {
            let oy = y as isize + dy;
            if oy < 0 || oy >= ny as isize {
                continue;
            }
            let there = other.row(oy as usize);
            let (a, b) = (base + here.start, other_base + there.start);
            touching_runs(&slice.runs[here.clone()], &other.runs[there], reach, |i, j| {
                join(parent, (a + i) as u32, (b + j) as u32);
            });
        }
    }
}

/// The connected parts of the set (or clear) voxels, one entry per run.
struct Parts {
    /// Number of the first run of every slice, and the number of runs at the end.
    first: Vec<usize>,
    /// Every entry is the root itself or points at it.
    parent: Vec<u32>,
}

impl Parts {
    /// `weight(y, z, run)` is added up over the runs of each part (to 2^31 - 1 at most).
    ///
    /// Slabs of slices are joined in parallel, each in its own part of the array; then the
    /// slices on the two sides of every slab border are joined.
    fn find(
        mask: &BitMask,
        clear: bool,
        conn: Connectivity,
        weight: impl Fn(u32, u32, Run) -> u32 + Sync,
        cancel: &CancelToken,
    ) -> Result<Parts> {
        let d = mask.dims();
        let counts: Vec<usize> = (0..d.z)
            .into_par_iter()
            .map(|z| {
                cancel.check()?;
                Ok(Slice::read(mask, z, clear).runs.len())
            })
            .collect::<Result<_>>()?;
        let mut first = Vec::with_capacity(counts.len() + 1);
        first.push(0usize);
        for c in counts {
            first.push(first[first.len() - 1].saturating_add(c));
        }
        let total = first[first.len() - 1];
        if total >= MAX_WEIGHT as usize {
            return Err(Error::unsupported("the mask has too many separate pieces to clean up: use narrower limits"));
        }
        let mut parent = Vec::new();
        parent.try_reserve_exact(total).map_err(|_| Error::unsupported("not enough memory to index mask components"))?;
        parent.resize(total, 0u32);

        let slab = (d.z as usize).div_ceil(rayon::current_num_threads().max(1) * 2).max(1);
        let mut slabs = Vec::new();
        let mut rest = parent.as_mut_slice();
        for z0 in (0..d.z as usize).step_by(slab) {
            let z1 = (z0 + slab).min(d.z as usize);
            let (mine, after) = std::mem::take(&mut rest).split_at_mut(first[z1] - first[z0]);
            slabs.push((z0, z1, mine));
            rest = after;
        }
        slabs.into_par_iter().try_for_each(|(z0, z1, mine)| {
            // Places in `mine` count from the first run of the slab.
            let start = first[z0];
            let mut previous: Option<Slice> = None;
            for z in z0..z1 {
                cancel.check()?;
                let slice = Slice::read(mask, z as u32, clear);
                let base = first[z] - start;
                for y in 0..slice.ends.len() {
                    for i in slice.row(y) {
                        let w = weight(y as u32, z as u32, slice.runs[i]).min(MAX_WEIGHT);
                        mine[base + i] = ROOT | w;
                    }
                }
                link(mine, (&slice, base), (&slice, base), 0, conn);
                if let Some(p) = &previous {
                    link(mine, (&slice, base), (p, first[z - 1] - start), -1, conn);
                }
                previous = Some(slice);
            }
            for v in mine.iter_mut().filter(|v| **v & ROOT == 0) {
                *v += start as u32;
            }
            Ok::<(), Error>(())
        })?;
        for z in (slab..d.z as usize).step_by(slab) {
            cancel.check()?;
            let slice = Slice::read(mask, z as u32, clear);
            let previous = Slice::read(mask, z as u32 - 1, clear);
            link(&mut parent, (&slice, first[z]), (&previous, first[z - 1]), -1, conn);
        }
        for start in (0..parent.len()).step_by(65_536) {
            cancel.check()?;
            for i in start..(start + 65_536).min(parent.len()) {
                if parent[i] & ROOT == 0 {
                    parent[i] = root(&mut parent, i as u32);
                }
            }
        }
        Ok(Parts { first, parent })
    }

    /// Set or clear the runs of every component selected by its root and weight. Count a component
    /// only when painting its root run.
    fn paint(
        &self,
        mask: &mut BitMask,
        clear: bool,
        on: bool,
        pick: impl Fn(usize, u32) -> bool + Sync,
        cancel: Option<&CancelToken>,
    ) -> Result<SpeckStats> {
        let d = mask.dims();
        let (row_words, tail, slice_words) = (mask.row_words(), mask.last_word_bits(), mask.slice_words());
        if slice_words == 0 {
            return Ok(SpeckStats::default());
        }
        mask.words_mut()
            .par_chunks_mut(slice_words)
            .enumerate()
            .map(|(z, slice)| {
                if let Some(cancel) = cancel {
                    cancel.check()?;
                }
                let mut runs = Vec::new();
                let mut entries = self.first[z]..self.first[z + 1];
                let mut stats = SpeckStats::default();
                for row in slice.chunks_mut(row_words) {
                    runs.clear();
                    row_runs(row, d.x, tail, clear, &mut runs);
                    for r in &runs {
                        let run = entries.next().ok_or_else(wrong_mask)?;
                        let entry = self.parent[run];
                        let root = indexed_root(run, entry);
                        if pick(root, self.parent[root] & MAX_WEIGHT) {
                            fill_bits(row, r.start, r.end, on);
                            stats.voxels += u64::from(r.end - r.start);
                            stats.objects += u64::from(entry & ROOT != 0);
                        }
                    }
                }
                if !entries.is_empty() {
                    return Err(wrong_mask());
                }
                Ok(stats)
            })
            .try_reduce(SpeckStats::default, |a, b| {
                Ok(SpeckStats { objects: a.objects + b.objects, voxels: a.voxels + b.voxels })
            })
    }
}

/// Counts removed by small-object filtering.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SpeckStats {
    /// Number of connected components removed.
    pub objects: u64,
    /// Number of foreground voxels removed.
    pub voxels: u64,
}

/// Reusable 26-connected component index of a bit mask.
///
/// Stores four bytes per foreground run and one offset per slice. The caller controls
/// retention using [Self::bytes] and invalidates the index when the source mask changes.
pub struct SpeckIndex {
    dims: Dims,
    parts: Parts,
}

impl std::fmt::Debug for SpeckIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpeckIndex").field("dims", &self.dims).field("bytes", &self.bytes()).finish()
    }
}

impl SpeckIndex {
    /// Build the index from the full foreground mask before any cleanup.
    pub fn new(mask: &BitMask, cancel: &CancelToken) -> Result<Self> {
        let parts = Parts::find(mask, false, Connectivity::TwentySix, |_, _, r| r.end - r.start, cancel)?;
        cancel.check()?;
        Ok(Self { dims: mask.dims(), parts })
    }

    /// Bytes occupied by the index itself and its allocated backing storage.
    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(self)
            + self.parts.first.capacity() * std::mem::size_of::<usize>()
            + self.parts.parent.capacity() * std::mem::size_of::<u32>()
    }

    /// Clear every component of fewer than `minimum` voxels and return the removal counts.
    ///
    /// Pass an unmodified copy of the original mask for each call. The index matches runs
    /// by position in scan order, so the caller must ensure that the foreground is identical.
    /// Discard the working mask on error, since cancellation can interrupt a filtering pass.
    /// The cutoff is capped at 2^31 - 1 voxels, as in [remove_small_objects].
    pub fn filter(&self, mask: &mut BitMask, minimum: u64, cancel: &CancelToken) -> Result<SpeckStats> {
        cancel.check()?;
        if mask.dims() != self.dims {
            return Err(Error::invalid("the mask dimensions no longer match the component index"));
        }
        let minimum = minimum.min(u64::from(MAX_WEIGHT)) as u32;
        if minimum <= 1 {
            return Ok(SpeckStats::default());
        }
        let stats = self.parts.paint(mask, false, false, |_, size| size < minimum, Some(cancel))?;
        cancel.check()?;
        Ok(stats)
    }
}

/// Remove every object of fewer than `min_voxels` voxels. Returns the number of voxels
/// removed. `min_voxels` of 0 or 1 removes nothing; above 2^31 - 1 it counts as 2^31 - 1.
pub fn remove_small_objects(
    mask: &mut BitMask,
    min_voxels: u64,
    conn: Connectivity,
    cancel: &CancelToken,
) -> Result<u64> {
    Ok(remove_small_objects_with_stats(mask, min_voxels, conn, cancel)?.voxels)
}

/// Remove objects with [remove_small_objects] and return both removal counts.
pub fn remove_small_objects_with_stats(
    mask: &mut BitMask,
    min_voxels: u64,
    conn: Connectivity,
    cancel: &CancelToken,
) -> Result<SpeckStats> {
    let min = min_voxels.min(u64::from(MAX_WEIGHT)) as u32;
    if min <= 1 {
        return Ok(SpeckStats::default());
    }
    let parts = Parts::find(mask, false, conn, |_, _, r| r.end - r.start, cancel)?;
    cancel.check()?;
    parts.paint(mask, false, false, |_, size| size < min, None)
}

/// Fill the holes: every group of background voxels (6 neighbours, the counterpart of objects
/// with 26 neighbours) that does not reach a face of the volume is set. This is a flood of the
/// background from the border, in 3-D. A volume of one slice has no holes, because every voxel
/// lies on a face. Returns the number of voxels filled.
pub fn fill_holes(mask: &mut BitMask, cancel: &CancelToken) -> Result<u64> {
    let d = mask.dims();
    let at_border = |y: u32, z: u32, r: Run| {
        u32::from(y == 0 || z == 0 || y + 1 == d.y || z + 1 == d.z || r.start == 0 || r.end == d.x)
    };
    let parts = Parts::find(mask, true, Connectivity::Six, at_border, cancel)?;
    cancel.check()?;
    Ok(parts.paint(mask, true, true, |_, border| border == 0, None)?.voxels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::label_components;
    use rvox_core::{Dims, VoxelBox};

    #[test]
    fn filtering_reuses_three_dimensional_components_and_reports_removed_counts() {
        let mut source = BitMask::new(Dims::new(130, 8, 4));
        source.set(63, 2, 0, true);
        source.set(64, 3, 1, true);
        source.set(128, 0, 3, true);
        source.set_run(6, 0, 2, 12);
        let token = CancelToken::new();
        let index = SpeckIndex::new(&source, &token).unwrap();
        for (cutoff, objects, voxels) in [(2, 1, 1), (3, 2, 3), (11, 3, 13), (1, 0, 0)] {
            let mut work = source.clone();
            assert_eq!(index.filter(&mut work, cutoff, &token).unwrap(), SpeckStats { objects, voxels });
            assert_eq!(work, remove_by_ids(&source, cutoff, Connectivity::TwentySix));
        }
        token.cancel();
        assert!(index.filter(&mut source.clone(), 3, &token).is_err());
    }

    fn noise(dims: Dims, percent: u64, seed: u64) -> BitMask {
        let mut state = seed;
        let mut m = BitMask::new(dims);
        for z in 0..dims.z {
            for y in 0..dims.y {
                for x in 0..dims.x {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    m.set(x, y, z, (state >> 33) % 100 < percent);
                }
            }
        }
        m
    }

    /// The same as [`remove_small_objects`], with the id block of [`label_components`].
    fn remove_by_ids(mask: &BitMask, min: u64, conn: Connectivity) -> BitMask {
        let block = mask.block_u8(VoxelBox::of_dims(mask.dims())).unwrap();
        let (ids, count) = label_components(&block, conn, &CancelToken::new()).unwrap();
        let mut size = vec![0u64; count as usize + 1];
        ids.data.iter().for_each(|&i| size[i as usize] += 1);
        let mut out = block;
        for (v, &id) in out.data.iter_mut().zip(&ids.data) {
            *v = u8::from(id != 0 && size[id as usize] >= min);
        }
        BitMask::from_block_u8(&out).unwrap()
    }

    /// Flood of the background from the faces, voxel by voxel.
    fn fill_by_flood(mask: &BitMask) -> BitMask {
        let d = mask.dims();
        let n = d.as_array().map(i64::from);
        let mut outside = BitMask::new(d);
        let mut stack = Vec::new();
        for z in 0..n[2] {
            for y in 0..n[1] {
                for x in 0..n[0] {
                    let p = [x, y, z];
                    if (0..3).any(|a| p[a] == 0 || p[a] + 1 == n[a]) {
                        stack.push(p);
                    }
                }
            }
        }
        while let Some(p) = stack.pop() {
            let q = p.map(|v| v as u32);
            if mask.get(q[0], q[1], q[2]) || outside.get(q[0], q[1], q[2]) {
                continue;
            }
            outside.set(q[0], q[1], q[2], true);
            for a in 0..3 {
                for step in [-1, 1] {
                    let mut r = p;
                    r[a] += step;
                    if r[a] >= 0 && r[a] < n[a] {
                        stack.push(r);
                    }
                }
            }
        }
        let mut out = BitMask::new(d);
        for z in 0..d.z {
            for y in 0..d.y {
                for x in 0..d.x {
                    out.set(x, y, z, !outside.get(x, y, z));
                }
            }
        }
        out
    }

    #[test]
    fn small_objects_agree_with_component_ids_on_noise() {
        // Widths on both sides of a word, and more slices than one batch.
        for (seed, dims) in [Dims::new(13, 11, 90), Dims::new(64, 7, 9), Dims::new(131, 6, 5)].into_iter().enumerate() {
            for percent in [5, 20, 45, 90] {
                let m = noise(dims, percent, seed as u64 + percent);
                for conn in [Connectivity::Six, Connectivity::TwentySix] {
                    for min in [2, 5, 40] {
                        let mut got = m.clone();
                        let removed = remove_small_objects(&mut got, min, conn, &CancelToken::new()).unwrap();
                        assert_eq!(got, remove_by_ids(&m, min, conn), "{dims:?} {percent} {conn:?} {min}");
                        assert_eq!(removed, m.count() - got.count());
                    }
                }
            }
        }
    }

    #[test]
    fn holes_agree_with_a_flood_on_noise() {
        for (seed, dims) in [Dims::new(12, 11, 40), Dims::new(64, 8, 7), Dims::new(130, 5, 6)].into_iter().enumerate() {
            for percent in [30, 60, 75, 90] {
                let m = noise(dims, percent, seed as u64 * 100 + percent);
                let mut got = m.clone();
                let filled = fill_holes(&mut got, &CancelToken::new()).unwrap();
                assert_eq!(got, fill_by_flood(&m), "{dims:?} {percent}");
                assert_eq!(filled, got.count() - m.count());
            }
        }
    }

    #[test]
    fn a_hollow_box_is_filled_and_an_open_one_is_not() {
        let dims = Dims::new(9, 9, 9);
        let mut m = BitMask::new(dims);
        for z in 1..8 {
            for y in 1..8 {
                for x in 1..8 {
                    let shell = [x, y, z].iter().any(|&v| v == 1 || v == 7);
                    m.set(x, y, z, shell);
                }
            }
        }
        let cancel = CancelToken::new();
        let mut closed = m.clone();
        assert_eq!(fill_holes(&mut closed, &cancel).unwrap(), 5 * 5 * 5);
        let mut open = m.clone();
        open.set(4, 4, 1, false);
        let before = open.clone();
        assert_eq!(fill_holes(&mut open, &cancel).unwrap(), 0);
        assert_eq!(open, before);
    }

    #[test]
    fn empty_full_and_cancelled() {
        let cancel = CancelToken::new();
        let mut m = BitMask::new(Dims::new(70, 3, 3));
        assert_eq!(fill_holes(&mut m, &cancel).unwrap(), 0);
        assert_eq!(remove_small_objects(&mut m, 10, Connectivity::TwentySix, &cancel).unwrap(), 0);
        m.words_mut().iter_mut().enumerate().for_each(|(i, w)| *w = if i % 2 == 0 { u64::MAX } else { 0x3f });
        assert_eq!(remove_small_objects(&mut m, u64::MAX, Connectivity::Six, &cancel).unwrap(), 630);
        let mut none = BitMask::new(Dims::new(0, 4, 4));
        assert_eq!(fill_holes(&mut none, &cancel).unwrap(), 0);
        cancel.cancel();
        assert!(matches!(fill_holes(&mut m, &cancel), Err(Error::Cancelled)));
    }
}
