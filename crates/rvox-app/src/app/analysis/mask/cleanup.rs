//! Cache one threshold selection while the user adjusts the size cutoff.
//! Workers own the lock. The UI can discard the whole cache without waiting.
use super::{Arc, BitMask, Built, CancelToken, Key, KeptRange, MaskStage, Volume};
use rvox_core::{Error, Result, VoxelBox};
use rvox_objects::SpeckIndex;
use std::sync::Mutex;

#[derive(Clone, Default)]
pub(super) struct Cache(Arc<Mutex<Option<Entry>>>);

struct Entry {
    range: KeptRange,
    plain: BitMask,
    index: SpeckIndex,
}

impl Cache {
    /// A cached plain mask makes a direct before/after comparison cheap. Avoid a second
    /// full-volume import or allocation when memory constraints preclude that comparison.
    pub(super) fn estimate(&self, plan: rvox_train::TileEstimate, built: &Built, cancel: &CancelToken) -> Result<String> {
        let cache = self.0.lock().map_err(|_| Error::other("The mask worker stopped."))?;
        let fraction = |m: &BitMask| -> Result<f64> {
            Ok(100.0 * plan.core_voxels(m, cancel)? as f64 / m.dims().voxels() as f64)
        };
        let after = fraction(&built.mask)?;
        let message = if let Some(raw) = cache.as_ref().filter(|c| c.range == built.key.range && !built.key.is_plain()) {
            let before = fraction(&raw.plain)?;
            format!("Estimated tile coverage before clean-up {before:.2}%, after {after:.2}%.")
        } else {
            format!("Estimated tile coverage {after:.2}% of the scan.")
        };
        Ok(message)
    }

    pub(super) fn build(
        &self,
        volume: &Volume,
        key: Key,
        serial: u64,
        cancel: &CancelToken,
        stage: &dyn Fn(MaskStage),
    ) -> Result<Built> {
        let mut cache = self.0.lock().map_err(|_| Error::other("The mask worker stopped."))?;
        cancel.check()?;
        stage(MaskStage::Threshold);
        // Retain at most one eighth of available memory, up to 8 GiB.
        let free = crate::app::crop::free_memory().unwrap_or(512 << 20);
        let budget = (free / 8).min(8 << 30) as usize;
        if cache.as_ref().is_some_and(|e| e.range != key.range || e.bytes() > budget) {
            *cache = None;
        }
        let mut mask = match cache.as_ref() {
            Some(entry) => entry.plain.clone(),
            None => rvox_proc::threshold_mask(volume, VoxelBox::of_dims(volume.dims()), key.range, cancel)?,
        };
        let mut summary = None;
        let mut before_growth = None;
        if key.specks > 1 || key.extent.is_some() {
            let filter = |index: &SpeckIndex, mask: &mut BitMask| match key.extent {
                Some((minimum, all)) => index.filter_extent(mask, minimum, all, cancel),
                None => index.filter(mask, key.specks, cancel),
            };
            stage(MaskStage::Specks);
            let bytes = std::mem::size_of_val(mask.words());
            let stats = if let Some(entry) = cache.as_ref() {
                filter(&entry.index, &mut mask)?
            } else {
                let index = SpeckIndex::new(&mask, cancel)?;
                let plain = (bytes.saturating_add(index.bytes()) <= budget).then(|| mask.clone());
                let stats = filter(&index, &mut mask)?;
                if let Some(plain) = plain {
                    *cache = Some(Entry { range: key.range, plain, index });
                }
                stats
            };
            let original = mask.count() + stats.voxels;
            let share = 100.0 * stats.voxels as f64 / original.max(1) as f64;
            let objects = if stats.objects == 1 { "object" } else { "objects" };
            let voxels = if stats.voxels == 1 { "voxel" } else { "voxels" };
            let mut text = format!("Removed {} {objects}, {} {voxels} ({share:.3}% of the selection).", stats.objects, stats.voxels);
            if key.holes || key.grow > 0 {
                if bytes <= budget {
                    before_growth = Some(Arc::new(mask.clone()));
                } else {
                    text.push_str(" To see the removed objects with the available memory, turn off hole filling and growth.");
                }
            }
            summary = Some(text);
        }
        cancel.check()?;
        if key.holes {
            stage(MaskStage::Holes);
            rvox_objects::fill_holes(&mut mask, cancel)?;
        }
        if key.grow > 0 {
            stage(MaskStage::Grow);
            rvox_proc::grow(&mut mask, key.grow, cancel)?;
        }
        cancel.check()?;
        Ok(Built { key, serial, kept: mask.fraction(), mask: Arc::new(mask), summary, before_growth })
    }
}

impl Entry {
    fn bytes(&self) -> usize {
        self.index.bytes().saturating_add(std::mem::size_of_val(self.plain.words()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{Dims, Keep, ThresholdRule};

    #[test]
    fn interactive_extent_matches_both_project_paths() {
        let mut volume = Volume::from_u8(Dims::new(6,1,1), [2.0,1.0,1.0], vec![70,70,70,0,0,254]).unwrap();
        volume.meta.spacing_known = true;
        let cache = Cache::default();
        let token = CancelToken::new();
        for all_axes in [true, false] {
            let mut rule = ThresholdRule::manual(Keep::Between, 70, 254);
            rule.set_extent(rvox_core::ExtentMinimum { um: 6.0, all_axes });
            let key = Key::for_volume(&rule, KeptRange { min: 70, max: 254 }, &volume).unwrap();
            let built = cache.build(&volume, key, 1, &token, &|_| {}).unwrap();
            let batch = rvox_proc::build_mask(&volume, &rule, None, &token, &|_| {}).unwrap();
            let direct = rvox_proc::apply_rule(&volume, &rule, None, None, &token).unwrap();
            assert_eq!(built.mask.count(), if all_axes { 0 } else { 3 });
            assert_eq!(*built.mask, batch.outcome.mask);
            assert_eq!(*built.mask, direct.mask);
        }
    }

    #[test]
    fn interactive_cleanup_matches_project_processing_across_cutoffs() {
        let volume = Volume::from_u8(Dims::new(8,1,2), [1.0;3],
            vec![70,0,0,0,0,0,254,255, 0,88,0,0,0,0,0,0]).unwrap();
        let cache = Cache::default();
        let token = CancelToken::new();
        for (limit, lower, grow) in [(2,70,0),(3,70,0),(2,70,1),(2,71,0)] {
            let mut rule = ThresholdRule::manual(Keep::Between, lower, 254);
            rule.min_object_voxels = limit;
            rule.grow_voxels = grow;
            let key = Key::new(&rule, KeptRange { min:lower, max:254 });
            let built = cache.build(&volume, key, 1, &token, &|_| {}).unwrap();
            let expected = rvox_proc::apply_rule(&volume, &rule, None, None, &token).unwrap();
            assert_eq!(*built.mask, expected.mask);
            if lower==70 && limit==2 {
                assert!(built.summary.unwrap().contains("1 object, 1 voxel"));
            }
        }
    }
}
