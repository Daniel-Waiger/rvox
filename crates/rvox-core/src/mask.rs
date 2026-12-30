//! A mask of a volume with one bit for each voxel.
//!
//! The bits are stored row by row (a row runs along x). Each row starts in a new 64-bit word, so
//! that rows and slices can be written by different threads. Bit `x % 64` of word `x / 64` of a
//! row is voxel `x`. The unused bits of the last word of a row are always 0.
//!
//! Memory: about `voxels / 8` bytes (a little more when the width is not a multiple of 64).

use crate::analysis::{Block, BlockU8, VoxelBox};
use crate::error::{Error, Result};
use crate::volume::Dims;

/// One bit for each voxel of a volume (or of a box of it). See the module text.
#[derive(Clone, PartialEq, Eq)]
pub struct BitMask {
    dims: Dims,
    row_words: usize,
    words: Vec<u64>,
}

impl std::fmt::Debug for BitMask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BitMask").field("dims", &self.dims).field("set", &self.count()).finish()
    }
}

impl BitMask {
    /// A mask with no voxel set.
    pub fn new(dims: Dims) -> Self {
        let row_words = (dims.x as usize).div_ceil(64);
        Self { dims, row_words, words: vec![0; row_words * dims.y as usize * dims.z as usize] }
    }

    pub fn dims(&self) -> Dims {
        self.dims
    }

    /// Words of one row.
    pub fn row_words(&self) -> usize {
        self.row_words
    }

    /// Words of one z-slice.
    pub fn slice_words(&self) -> usize {
        self.row_words * self.dims.y as usize
    }

    /// The bits of the last word of a row that belong to voxels.
    pub fn last_word_bits(&self) -> u64 {
        match self.dims.x % 64 {
            0 => u64::MAX,
            n => (1u64 << n) - 1,
        }
    }

    /// All words: rows in the order of the volume (y fastest, then z).
    pub fn words(&self) -> &[u64] {
        &self.words
    }

    /// All words, to fill the mask. The caller must leave the unused bits of each row at 0.
    pub fn words_mut(&mut self) -> &mut [u64] {
        &mut self.words
    }

    /// The words of the row `(y, z)`.
    pub fn row(&self, y: u32, z: u32) -> &[u64] {
        let i = (y as usize + self.dims.y as usize * z as usize) * self.row_words;
        &self.words[i..i + self.row_words]
    }

    /// The words of the row `(y, z)`. The caller must leave the unused bits at 0.
    pub fn row_mut(&mut self, y: u32, z: u32) -> &mut [u64] {
        let i = (y as usize + self.dims.y as usize * z as usize) * self.row_words;
        &mut self.words[i..i + self.row_words]
    }

    /// Is the voxel set? Panics when it is outside the mask.
    #[inline]
    pub fn get(&self, x: u32, y: u32, z: u32) -> bool {
        assert!(x < self.dims.x && y < self.dims.y && z < self.dims.z, "voxel outside the mask");
        self.row(y, z)[x as usize / 64] >> (x % 64) & 1 != 0
    }

    /// Set or clear one voxel. Panics when it is outside the mask.
    #[inline]
    pub fn set(&mut self, x: u32, y: u32, z: u32, on: bool) {
        assert!(x < self.dims.x && y < self.dims.y && z < self.dims.z, "voxel outside the mask");
        let word = &mut self.row_mut(y, z)[x as usize / 64];
        let bit = 1u64 << (x % 64);
        if on {
            *word |= bit;
        } else {
            *word &= !bit;
        }
    }

    /// Set the voxels `from..to` of the row `(y, z)`.
    pub fn set_run(&mut self, y: u32, z: u32, from: u32, to: u32) {
        let to = to.min(self.dims.x);
        fill_bits(self.row_mut(y, z), from, to, true);
    }

    /// Number of set voxels.
    pub fn count(&self) -> u64 {
        self.words.iter().map(|w| u64::from(w.count_ones())).sum()
    }

    /// Set voxels as a fraction of all voxels, 0 to 1. A mask of no voxels gives 0.
    pub fn fraction(&self) -> f64 {
        match self.dims.voxels() {
            0 => 0.0,
            n => self.count() as f64 / n as f64,
        }
    }

    fn check_box(&self, b: VoxelBox) -> Result<()> {
        let d = self.dims.as_array();
        if (0..3).any(|a| u64::from(b.origin[a]) + u64::from(b.size[a]) > u64::from(d[a])) {
            return Err(Error::invalid(format!("box {b:?} leaves the mask of size {:?}", self.dims)));
        }
        Ok(())
    }

    /// The bits of the words `first..=last` of a row that lie in `from..to` (`from < to`).
    fn row_bits(row: &[u64], from: u32, to: u32) -> impl Iterator<Item = u64> + '_ {
        let (first, last) = (from as usize / 64, (to - 1) as usize / 64);
        (first..=last).map(move |i| {
            let low = if i == first { u64::MAX << (from % 64) } else { u64::MAX };
            let high = if i == last { u64::MAX >> (63 - (to - 1) % 64) } else { u64::MAX };
            row[i] & low & high
        })
    }

    /// Number of set voxels in the box `b`. The part of the box outside the mask counts nothing.
    pub fn count_in(&self, b: VoxelBox) -> u64 {
        let b = b.intersect(&VoxelBox::of_dims(self.dims));
        if b.is_empty() {
            return 0;
        }
        let rows = (b.origin[2]..b.end()[2]).flat_map(|z| (b.origin[1]..b.end()[1]).map(move |y| (y, z)));
        rows.map(|(y, z)| Self::row_bits(self.row(y, z), b.origin[0], b.end()[0]).map(|w| u64::from(w.count_ones())).sum::<u64>()).sum()
    }

    /// The smallest box containing the set voxels in `b`, and their count. The part of `b`
    /// outside the mask is ignored.
    pub fn bounds_in(&self, b: VoxelBox) -> Option<(VoxelBox, u64)> {
        let b = b.intersect(&VoxelBox::of_dims(self.dims));
        if b.is_empty() {
            return None;
        }
        let [x, y, z] = b.origin;
        let [ex, ey, ez] = b.end();
        let first_word_x = x / 64 * 64;
        let mut low = [ex, ey, ez];
        let mut high = b.origin;
        let mut count = 0;
        for iz in z..ez {
            for iy in y..ey {
                let before = count;
                for (i, word) in Self::row_bits(self.row(iy, iz), x, ex).enumerate() {
                    if word != 0 {
                        let word_x = first_word_x + 64 * i as u32;
                        low[0] = low[0].min(word_x + word.trailing_zeros());
                        high[0] = high[0].max(word_x + (64 - word.leading_zeros()));
                        count += u64::from(word.count_ones());
                    }
                }
                if count != before {
                    low[1] = low[1].min(iy);
                    low[2] = low[2].min(iz);
                    high[1] = high[1].max(iy + 1);
                    high[2] = iz + 1;
                }
            }
        }
        (count > 0).then(|| (VoxelBox::new(low, std::array::from_fn(|a| high[a] - low[a])), count))
    }

    /// Is any voxel of the box `b` set? It stops at the first one.
    pub fn any_in(&self, b: VoxelBox) -> bool {
        let b = b.intersect(&VoxelBox::of_dims(self.dims));
        !b.is_empty()
            && (b.origin[2]..b.end()[2])
                .any(|z| (b.origin[1]..b.end()[1]).any(|y| Self::row_bits(self.row(y, z), b.origin[0], b.end()[0]).any(|w| w != 0)))
    }

    /// Set the labels of the voxels of the box `at` that are not in the mask to 0. `labels` has
    /// one byte per voxel of the box, x fastest.
    pub fn clear_outside(&self, at: VoxelBox, labels: &mut [u8]) -> Result<()> {
        self.check_box(at)?;
        if labels.len() != at.voxels() {
            return Err(Error::invalid(format!("{} labels given for the box {at:?}", labels.len())));
        }
        if labels.is_empty() {
            return Ok(());
        }
        let [nx, ny, _] = at.size;
        for (i, line) in labels.chunks_mut(nx as usize).enumerate() {
            let row = self.row(at.origin[1] + i as u32 % ny, at.origin[2] + i as u32 / ny);
            for (x, v) in (at.origin[0]..).zip(line) {
                // 0 - 1 = all bits, 0 - 0 = none.
                *v &= 0u8.wrapping_sub((row[x as usize / 64] >> (x % 64) & 1) as u8);
            }
        }
        Ok(())
    }

    /// The part of the mask inside `b`, as a mask of the size of the box.
    pub fn sub_box(&self, b: VoxelBox) -> Result<BitMask> {
        self.check_box(b)?;
        let mut out = BitMask::new(Dims::new(b.size[0], b.size[1], b.size[2]));
        let tail = out.last_word_bits();
        let (first, shift) = (b.origin[0] as usize / 64, b.origin[0] % 64);
        for z in 0..b.size[2] {
            for y in 0..b.size[1] {
                let from = self.row(b.origin[1] + y, b.origin[2] + z);
                let to = out.row_mut(y, z);
                for (i, word) in to.iter_mut().enumerate() {
                    let low = from[first + i] >> shift;
                    let high = match from.get(first + i + 1) {
                        Some(&next) if shift != 0 => next << (64 - shift),
                        _ => 0,
                    };
                    *word = low | high;
                }
                if let Some(last) = to.last_mut() {
                    *last &= tail;
                }
            }
        }
        Ok(out)
    }

    /// The box `b` as one byte per voxel (1 = set), the form that the object step reads.
    pub fn block_u8(&self, b: VoxelBox) -> Result<BlockU8> {
        self.check_box(b)?;
        let mut data = Vec::with_capacity(b.voxels());
        for z in b.origin[2]..b.end()[2] {
            for y in b.origin[1]..b.end()[1] {
                let row = self.row(y, z);
                data.extend((b.origin[0]..b.end()[0]).map(|x| (row[x as usize / 64] >> (x % 64) & 1) as u8));
            }
        }
        Ok(Block { size: b.size, data })
    }

    /// The mask of a block: every voxel that is not 0 is set.
    pub fn from_block_u8(block: &BlockU8) -> Result<BitMask> {
        let [x, y, z] = block.size;
        let mut out = BitMask::new(Dims::new(x, y, z));
        if block.data.len() != out.dims.voxels() {
            return Err(Error::invalid(format!("{} values given for size {:?}", block.data.len(), block.size)));
        }
        let row_words = out.row_words;
        if row_words > 0 {
            for (row, values) in out.words.chunks_mut(row_words).zip(block.data.chunks(x as usize)) {
                for (word, chunk) in row.iter_mut().zip(values.chunks(64)) {
                    *word = chunk.iter().enumerate().fold(0, |w, (i, &v)| w | (u64::from(v != 0) << i));
                }
            }
        }
        Ok(out)
    }

    /// A smaller mask for a reduced overlay: one voxel stands for a block of `factor` voxels on
    /// each axis (less at the far edges) and is set when ANY voxel of the block is set, so that
    /// a small object cannot vanish. Its size is [`Dims::decimated`].
    pub fn reduced(&self, factor: u32) -> BitMask {
        let f = factor.max(1);
        if f == 1 || self.dims.voxels() == 0 {
            return self.clone();
        }
        let mut out = BitMask::new(self.dims.decimated(f));
        let mut any = vec![0u64; self.row_words];
        for z in 0..out.dims.z {
            for y in 0..out.dims.y {
                any.fill(0);
                for sz in z * f..(z * f).saturating_add(f).min(self.dims.z) {
                    for sy in y * f..(y * f).saturating_add(f).min(self.dims.y) {
                        for (a, &w) in any.iter_mut().zip(self.row(sy, sz)) {
                            *a |= w;
                        }
                    }
                }
                let row = out.row_mut(y, z);
                for (i, &word) in any.iter().enumerate() {
                    let mut rest = word;
                    while rest != 0 {
                        let x = (i as u32 * 64 + rest.trailing_zeros()) / f;
                        row[x as usize / 64] |= 1 << (x % 64);
                        rest &= rest - 1;
                    }
                }
            }
        }
        out
    }
}

/// Set (`on`) or clear the bits `from..to` of a row of words.
pub fn fill_bits(row: &mut [u64], from: u32, to: u32, on: bool) {
    if from >= to {
        return;
    }
    let (first, last) = (from as usize / 64, (to - 1) as usize / 64);
    for (i, word) in row.iter_mut().enumerate().take(last + 1).skip(first) {
        let low = if i == first { from % 64 } else { 0 };
        let high = if i == last { (to - 1) % 64 } else { 63 };
        let bits = (u64::MAX >> (63 - (high - low))) << low;
        if on {
            *word |= bits;
        } else {
            *word &= !bits;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mask of pseudo-random voxels.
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

    #[test]
    fn bits_and_runs() {
        let mut m = BitMask::new(Dims::new(130, 2, 2));
        assert_eq!(m.row_words(), 3);
        m.set_run(1, 1, 60, 500);
        assert_eq!(m.count(), 70);
        assert!(m.get(60, 1, 1) && m.get(129, 1, 1) && !m.get(59, 1, 1) && !m.get(60, 0, 1));
        assert_eq!(m.row(1, 1)[2], 3);
        m.set(129, 1, 1, false);
        assert_eq!(m.count(), 69);
        fill_bits(m.row_mut(1, 1), 61, 129, false);
        assert_eq!(m.count(), 1);
    }

    #[test]
    fn sub_box_and_bytes_agree() {
        let dims = Dims::new(150, 5, 4);
        let m = noise(dims, 37, 1);
        for b in [VoxelBox::of_dims(dims), VoxelBox::new([3, 1, 1], [70, 3, 2]), VoxelBox::new([64, 0, 0], [86, 5, 4])] {
            let part = m.sub_box(b).unwrap();
            let bytes = m.block_u8(b).unwrap();
            assert_eq!(BitMask::from_block_u8(&bytes).unwrap(), part, "{b:?}");
            for (i, &v) in bytes.data.iter().enumerate() {
                let i = i as u32;
                let p = [i % b.size[0], i / b.size[0] % b.size[1], i / (b.size[0] * b.size[1])];
                assert_eq!(v != 0, m.get(b.origin[0] + p[0], b.origin[1] + p[1], b.origin[2] + p[2]));
            }
        }
        assert!(m.sub_box(VoxelBox::new([100, 0, 0], [51, 1, 1])).is_err());
    }

    #[test]
    fn boxes_are_counted_and_cleared() {
        let dims = Dims::new(150, 5, 4);
        let m = noise(dims, 20, 3);
        for b in [VoxelBox::of_dims(dims), VoxelBox::new([3, 1, 1], [70, 3, 2]), VoxelBox::new([63, 0, 0], [2, 5, 4]), VoxelBox::new([64, 2, 3], [64, 1, 1])] {
            let bytes = m.block_u8(b).unwrap();
            let want = bytes.data.iter().filter(|&&v| v != 0).count() as u64;
            assert_eq!((m.count_in(b), m.any_in(b)), (want, want > 0), "{b:?}");
            let mut labels: Vec<u8> = (0..b.voxels()).map(|i| (i % 250) as u8 + 1).collect();
            let before = labels.clone();
            m.clear_outside(b, &mut labels).unwrap();
            for ((l, o), k) in labels.iter().zip(&before).zip(&bytes.data) {
                assert_eq!(*l, if *k != 0 { *o } else { 0 });
            }
        }
        let mut one = BitMask::new(dims);
        one.set(100, 2, 2, true);
        assert!(one.any_in(VoxelBox::new([100, 2, 2], [1, 1, 1])) && !one.any_in(VoxelBox::new([101, 0, 0], [49, 5, 4])));
        assert!(!one.any_in(VoxelBox::new([0, 0, 0], [100, 5, 4])));
        assert_eq!(one.count_in(VoxelBox::new([90, 0, 0], [500, 500, 500])), 1, "cut to the mask");
        assert!(one.clear_outside(VoxelBox::of_dims(dims), &mut [0; 3]).is_err());
    }

    #[test]
    fn bounds_clip_the_mask_and_respect_word_edges() {
        let mut mask = BitMask::new(Dims::new(130, 5, 4));
        for [x, y, z] in [[63, 1, 1], [64, 2, 1], [100, 2, 2], [129, 0, 3]] {
            mask.set(x, y, z, true);
        }
        for (query, expected) in [
            (VoxelBox::new([64, 0, 0], [100, 10, 10]), Some((VoxelBox::new([64, 0, 1], [66, 3, 3]), 3))),
            (VoxelBox::new([60, 0, 0], [40, 4, 4]), Some((VoxelBox::new([63, 1, 1], [2, 2, 1]), 2))),
            (VoxelBox::new([100, 0, 0], [1, 5, 4]), Some((VoxelBox::new([100, 2, 2], [1; 3]), 1))),
            (VoxelBox::new([0, 0, 0], [63, 4, 4]), None),
            (VoxelBox::new([130, 0, 0], [2, 5, 4]), None),
            (VoxelBox::new([63, 1, 1], [1, 0, 1]), None),
        ] {
            assert_eq!(mask.bounds_in(query), expected, "{query:?}");
        }
    }

    #[test]
    fn reduced_keeps_every_set_voxel() {
        let dims = Dims::new(137, 9, 7);
        for f in [1, 2, 3, 5, 200] {
            let m = noise(dims, 2, 7);
            let r = m.reduced(f);
            assert_eq!(r.dims(), dims.decimated(f));
            let mut want = BitMask::new(r.dims());
            for z in 0..dims.z {
                for y in 0..dims.y {
                    for x in 0..dims.x {
                        if m.get(x, y, z) {
                            want.set(x / f, y / f, z / f, true);
                        }
                    }
                }
            }
            assert_eq!(r, want, "factor {f}");
        }
    }
}
