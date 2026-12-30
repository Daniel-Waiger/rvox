use super::{ROOT, SpeckIndex, SpeckStats, indexed_root, row_runs, wrong_mask};
use rvox_core::{BitMask, CancelToken, Error, Result};

/// A bitmap of the root runs with a prefix count at each word. A rank is the
/// number of roots before a run, which indexes the component bounds directly.
struct RootWord {
    bits: u64,
    before: u32,
}

#[derive(Clone, Copy)]
struct Bounds {
    low: [u32; 3],
    high: [u32; 3],
}

impl Bounds {
    const EMPTY: Self = Self { low: [u32::MAX; 3], high: [0; 3] };

    fn include(&mut self, low: [u32; 3], high: [u32; 3]) {
        for axis in 0..3 {
            self.low[axis] = self.low[axis].min(low[axis]);
            self.high[axis] = self.high[axis].max(high[axis]);
        }
    }
}

impl SpeckIndex {
    /// Remove whole components based on their axis-aligned bounding box.
    /// Each span counts voxels, so a single voxel spans one on every axis.
    /// With `all_axes`, a component stays only if all three spans meet their minima.
    /// Otherwise meeting any one minimum is enough. Equality meets a minimum.
    ///
    /// As in [`Self::filter`], pass an unchanged copy of the mask used to build this index.
    /// Discard the working mask on error, since cancellation can interrupt painting.
    pub fn filter_extent(&self, mask: &mut BitMask, min_voxels: [u32; 3], all_axes: bool, cancel: &CancelToken) -> Result<SpeckStats> {
        cancel.check()?;
        if mask.dims() != self.dims {
            return Err(Error::invalid("the mask dimensions no longer match the component index"));
        }
        let already_qualifies = if all_axes {
            min_voxels.iter().all(|&n| n <= 1)
        } else {
            min_voxels.iter().any(|&n| n <= 1)
        };
        if already_qualifies || self.parts.parent.is_empty() {
            return Ok(SpeckStats::default());
        }

        let memory = |_| Error::unsupported("not enough memory to measure mask component extents");
        let mut words = Vec::new();
        words.try_reserve_exact(self.parts.parent.len().div_ceil(64)).map_err(memory)?;
        let mut count = 0u32;
        for (i, chunk) in self.parts.parent.chunks(64).enumerate() {
            if i % 1024 == 0 {
                cancel.check()?;
            }
            let mut bits = 0u64;
            for (bit, &entry) in chunk.iter().enumerate() {
                if entry & ROOT != 0 {
                    bits |= 1 << bit;
                }
            }
            words.push(RootWord { bits, before: count });
            count += bits.count_ones();
        }
        let rank = |root: usize| {
            let word = &words[root / 64];
            let preceding = (1u64 << (root % 64)) - 1;
            (word.before + (word.bits & preceding).count_ones()) as usize
        };
        let mut bounds = Vec::new();
        bounds.try_reserve_exact(count as usize).map_err(memory)?;
        bounds.resize(count as usize, Bounds::EMPTY);

        let mut runs = Vec::new();
        for z in 0..self.dims.z {
            cancel.check()?;
            let mut entries = self.parts.first[z as usize]..self.parts.first[z as usize + 1];
            for y in 0..self.dims.y {
                runs.clear();
                row_runs(mask.row(y, z), self.dims.x, mask.last_word_bits(), false, &mut runs);
                for run in &runs {
                    let i = entries.next().ok_or_else(wrong_mask)?;
                    let root = indexed_root(i, self.parts.parent[i]);
                    bounds[rank(root)].include([run.start, y, z], [run.end, y + 1, z + 1]);
                }
            }
            if !entries.is_empty() {
                return Err(wrong_mask());
            }
        }

        let remove = |root, _| {
            let b = bounds[rank(root)];
            let mut below = (0..3).map(|axis| b.high[axis] - b.low[axis] < min_voxels[axis]);
            if all_axes { below.any(|v| v) } else { below.all(|v| v) }
        };
        let stats = self.parts.paint(mask, false, false, remove, Some(cancel))?;
        cancel.check()?;
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Dims;

    #[test]
    fn filters_complete_components_by_axis_span() {
        let mut source = BitMask::new(Dims::new(130, 7, 4));
        source.set(0, 0, 0, true);
        source.set_run(3, 0, 62, 67);
        source.set(67, 4, 1, true);
        source.set_run(0, 3, 120, 124);
        let cancel = CancelToken::new();
        let index = SpeckIndex::new(&source, &cancel).unwrap();

        let mut longest = source.clone();
        assert_eq!(index.filter_extent(&mut longest, [4, 3, 3], false, &cancel).unwrap(), SpeckStats { objects: 1, voxels: 1 });
        let mut expected = source.clone();
        expected.set(0, 0, 0, false);
        assert_eq!(longest, expected);

        let mut shortest = source.clone();
        assert_eq!(index.filter_extent(&mut shortest, [6, 2, 2], true, &cancel).unwrap(), SpeckStats { objects: 2, voxels: 5 });
        for x in 120..124 {
            expected.set(x, 0, 3, false);
        }
        assert_eq!(shortest, expected);
    }

    #[test]
    fn ranks_roots_across_words_and_checks_the_source() {
        let mut source = BitMask::new(Dims::new(260, 2, 2));
        for x in (0..256).step_by(2) {
            source.set(x, 0, 0, true);
        }
        source.set(255, 1, 1, true);
        let cancel = CancelToken::new();
        let index = SpeckIndex::new(&source, &cancel).unwrap();
        let mut result = source.clone();
        assert_eq!(index.filter_extent(&mut result, [2; 3], true, &cancel).unwrap(), SpeckStats { objects: 127, voxels: 127 });
        let mut expected = BitMask::new(source.dims());
        expected.set(254, 0, 0, true);
        expected.set(255, 1, 1, true);
        assert_eq!(result, expected);

        let mut changed = source.clone();
        changed.set(0, 0, 0, false);
        let before = changed.clone();
        assert!(index.filter_extent(&mut changed, [2; 3], true, &cancel).is_err());
        assert_eq!(changed, before);
        let mut wrong_dims = BitMask::new(Dims::new(260, 1, 2));
        assert!(index.filter_extent(&mut wrong_dims, [2; 3], true, &cancel).is_err());
        cancel.cancel();
        assert!(matches!(index.filter_extent(&mut source, [2; 3], true, &cancel), Err(Error::Cancelled)));
    }
}
