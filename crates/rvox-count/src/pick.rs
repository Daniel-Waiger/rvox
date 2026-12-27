//! Picking objects in the 3-D view.

use crate::{OVERLAY_FOUND, OVERLAY_PICKED};
use rvox_core::{Block, BlockU8, BlockU32, CancelToken, ObjectRecord, ObjectState, Progress, Result, Volume, VoxelBox};
use rvox_objects::measure_objects;
use rvox_pick::{FindOptions, Ray, Region, Visibility, WandOptions, grow_region};

/// How far behind the surface hit [`Picker::erase`] looks for an object, voxels.
const ERASE_DEPTH_VOX: f32 = 4.0;
/// Largest number of operations that [`Picker::undo`] can take back.
const MAX_HISTORY: usize = 256;

/// One operation, as much as is needed to take it back.
#[derive(Clone, Debug)]
enum Step {
    /// Regions were added at the ends of the lists: the lengths before.
    Added { picked: usize, found: usize },
    /// One region was removed.
    Erased { found: bool, index: usize, region: Region },
}

/// The objects that the user selected in the 3-D view of one scan. No two of them share a
/// voxel, so no voxel is counted twice. All calls must get the same volume.
#[derive(Clone, Debug, Default)]
pub struct Picker {
    picked: Vec<Region>,
    found: Vec<Region>,
    history: Vec<Step>,
}

/// Do two regions share a voxel?
fn overlaps(a: &Region, b: &Region) -> bool {
    let common = a.bbox.intersect(&b.bbox);
    if common.is_empty() {
        return false;
    }
    let end = common.end();
    (common.origin[2]..end[2]).any(|z| {
        (common.origin[1]..end[1])
            .any(|y| (common.origin[0]..end[0]).any(|x| a.contains([x, y, z]) && b.contains([x, y, z])))
    })
}

/// Did the growth stop at the largest size? Such a region is not one object: it has run into
/// something large.
fn too_large(region: &Region, wand: &WandOptions) -> bool {
    region.hit_limit && region.voxels >= wand.max_voxels
}

impl Picker {
    pub fn new() -> Self {
        Self::default()
    }

    /// A picker that holds these regions (from a draft). There is nothing to undo.
    pub fn from_regions(picked: Vec<Region>, found: Vec<Region>) -> Self {
        Self { picked, found, history: Vec::new() }
    }

    /// The regions that the user picked, in the order picked.
    pub fn picked(&self) -> &[Region] {
        &self.picked
    }

    /// The regions that [`find_similar`](Self::find_similar) found, in the order found.
    pub fn found(&self) -> &[Region] {
        &self.found
    }

    /// Forget all objects and the operations that could be taken back.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// One click: the 3-D wand from the brightest voxel behind the surface hit. Gives the
    /// place of the new region in [`picked`](Self::picked). `None` when nothing is hit, or
    /// when the hit is inside (or the new region shares voxels with) an object that is
    /// already there. A region that reached `wand.max_voxels` is kept; its `hit_limit`
    /// says so.
    pub fn click(
        &mut self,
        volume: &Volume,
        ray: &Ray,
        vis: &Visibility,
        wand: &WandOptions,
        cancel: &CancelToken,
    ) -> Result<Option<usize>> {
        cancel.check()?;
        let Some(peak) = rvox_pick::pick_peak(volume, ray, vis, wand.seed_depth_vox, wand.seed_drop) else {
            return Ok(None);
        };
        let surface = rvox_pick::pick(volume, ray, vis);
        if self.selected(peak.voxel) || surface.is_some_and(|s| self.selected(s.voxel)) {
            return Ok(None);
        }
        let region = grow_region(volume, peak.voxel, wand, cancel)?;
        if self.overlaps_any(&region) {
            return Ok(None);
        }
        let before = self.lengths();
        self.picked.push(region);
        self.remember(before);
        Ok(Some(self.picked.len() - 1))
    }

    /// A brush stroke: every object under the rays. Regions that share voxels with an object
    /// that is already there, and regions that reached `wand.max_voxels`, are left out.
    /// Returns how many are new.
    pub fn spray(
        &mut self,
        volume: &Volume,
        rays: &[Ray],
        vis: &Visibility,
        wand: &WandOptions,
        cancel: &CancelToken,
    ) -> Result<usize> {
        let regions = rvox_pick::spray(volume, rays, vis, wand, cancel)?;
        let before = self.lengths();
        for region in regions {
            cancel.check()?;
            if !too_large(&region, wand) && !self.overlaps_any(&region) {
                self.picked.push(region);
            }
        }
        self.remember(before);
        Ok(self.picked.len() - before.0)
    }

    /// Remove the picked or found object that the ray hits: at the surface hit or up to 4
    /// voxels behind it. False when there is none.
    pub fn erase(&mut self, volume: &Volume, ray: &Ray, vis: &Visibility) -> bool {
        let Some(hit) = rvox_pick::pick(volume, ray, vis) else { return false };
        let behind = rvox_pick::surface_voxels(volume, std::slice::from_ref(ray), vis, ERASE_DEPTH_VOX);
        for voxel in std::iter::once(hit.voxel).chain(behind) {
            let (found, index) = if let Some(i) = self.picked.iter().position(|r| r.contains(voxel)) {
                (false, i)
            } else if let Some(i) = self.found.iter().position(|r| r.contains(voxel)) {
                (true, i)
            } else {
                continue;
            };
            let list = if found { &mut self.found } else { &mut self.picked };
            let region = list.remove(index);
            self.push_step(Step::Erased { found, index, region });
            return true;
        }
        false
    }

    /// "Find all like these": a blob search in `search` with the picks as examples, then the
    /// wand at every candidate. Candidates that share voxels with an object that is already
    /// there, or whose region reaches `wand.max_voxels`, are left out. `wand.tolerance` is
    /// also how far the grey value of a candidate may lie from those of the picks. Returns
    /// how many objects are new. `progress` counts the candidates.
    ///
    /// Error when nothing is picked, or when the picks are not bright, compact objects.
    pub fn find_similar(
        &mut self,
        volume: &Volume,
        search: VoxelBox,
        wand: &WandOptions,
        min_score: f32,
        cancel: &CancelToken,
        progress: Option<&Progress>,
    ) -> Result<usize> {
        self.find_similar_visible(volume, search, None, wand, min_score, cancel, progress)
    }

    /// [`find_similar`](Self::find_similar) that looks only at what can be seen: with
    /// `visible`, a candidate counts only when its centre voxel is visible (clip box, clip
    /// plane, window and lookup table, as for a click). The region that grows from it is taken
    /// whole, as with a click.
    #[allow(clippy::too_many_arguments)]
    pub fn find_similar_visible(
        &mut self,
        volume: &Volume,
        search: VoxelBox,
        visible: Option<&Visibility>,
        wand: &WandOptions,
        min_score: f32,
        cancel: &CancelToken,
        progress: Option<&Progress>,
    ) -> Result<usize> {
        let options = FindOptions { min_score, ..FindOptions::new(search) };
        let candidates = rvox_pick::find_similar(volume, &self.picked, wand.tolerance, &options, cancel)?;
        if let Some(p) = progress {
            p.set_total(candidates.len() as u64);
        }
        // Collected apart, so that a cancelled search changes nothing.
        let mut new: Vec<Region> = Vec::new();
        for c in candidates {
            cancel.check()?;
            let seen = visible.is_none_or(|vis| rvox_pick::voxel_visible(volume, vis, c.voxel));
            if seen && !self.selected(c.voxel) && !new.iter().any(|r| r.contains(c.voxel)) {
                let region = grow_region(volume, c.voxel, wand, cancel)?;
                if !too_large(&region, wand) && !self.overlaps_any(&region) && !new.iter().any(|r| overlaps(r, &region))
                {
                    new.push(region);
                }
            }
            if let Some(p) = progress {
                p.add(1);
            }
        }
        let before = self.lengths();
        let count = new.len();
        self.found.extend(new);
        self.remember(before);
        Ok(count)
    }

    /// Take back the last click, stroke, search or erase. False when there is nothing left.
    pub fn undo(&mut self) -> bool {
        match self.history.pop() {
            None => false,
            Some(Step::Added { picked, found }) => {
                self.picked.truncate(picked);
                self.found.truncate(found);
                true
            }
            Some(Step::Erased { found, index, region }) => {
                let list = if found { &mut self.found } else { &mut self.picked };
                list.insert(index.min(list.len()), region);
                true
            }
        }
    }

    /// The picks and then the found objects as records (state `Picked` / `Found`), ids 1, 2,
    /// 3, ... Each is measured from its own mask, so touching regions do not disturb each
    /// other. The class is empty: the rules give it
    /// ([`ObjectTable::new`](crate::ObjectTable::new)).
    pub fn to_objects(&self, volume: &Volume, cancel: &CancelToken) -> Result<Vec<ObjectRecord>> {
        let states = std::iter::repeat_n(ObjectState::Picked, self.picked.len())
            .chain(std::iter::repeat_n(ObjectState::Found, self.found.len()));
        let mut out = Vec::with_capacity(self.picked.len() + self.found.len());
        for ((region, state), id) in self.picked.iter().chain(&self.found).zip(states).zip(1..) {
            cancel.check()?;
            let ids: BlockU32 =
                Block { size: region.mask.size, data: region.mask.data.iter().map(|&v| u32::from(v != 0)).collect() };
            for mut record in measure_objects(&ids, 1, volume, region.bbox.origin, cancel)? {
                record.id = id;
                record.state = state;
                record.confidence = 1.0;
                out.push(record);
            }
        }
        Ok(out)
    }

    fn selected(&self, voxel: [u32; 3]) -> bool {
        self.picked.iter().chain(&self.found).any(|r| r.contains(voxel))
    }

    fn overlaps_any(&self, region: &Region) -> bool {
        self.picked.iter().chain(&self.found).any(|r| overlaps(r, region))
    }

    fn lengths(&self) -> (usize, usize) {
        (self.picked.len(), self.found.len())
    }

    /// Note an operation that added regions; nothing when it added none.
    fn remember(&mut self, before: (usize, usize)) {
        if self.lengths() != before {
            self.push_step(Step::Added { picked: before.0, found: before.1 });
        }
    }

    fn push_step(&mut self, step: Step) {
        if self.history.len() == MAX_HISTORY {
            self.history.remove(0);
        }
        self.history.push(step);
    }
}

/// The overlay of the picker for a box of the volume: [`OVERLAY_PICKED`] or
/// [`OVERLAY_FOUND`] where a region has a voxel, 0 elsewhere. Regions that do not meet the
/// box cost only a comparison of the boxes.
pub fn picker_overlay(p: &Picker, region: VoxelBox) -> BlockU8 {
    let mut out: BlockU8 = Block::new(region.size);
    let lists = [(p.found(), OVERLAY_FOUND), (p.picked(), OVERLAY_PICKED)];
    for (list, value) in lists {
        for r in list {
            let common = r.bbox.intersect(&region);
            if common.is_empty() {
                continue;
            }
            let end = common.end();
            for z in common.origin[2]..end[2] {
                for y in common.origin[1]..end[1] {
                    let from =
                        r.mask.index(common.origin[0] - r.bbox.origin[0], y - r.bbox.origin[1], z - r.bbox.origin[2]);
                    let to = out.index(common.origin[0] - region.origin[0], y - region.origin[1], z - region.origin[2]);
                    let n = common.size[0] as usize;
                    for (o, &m) in out.data[to..to + n].iter_mut().zip(&r.mask.data[from..from + n]) {
                        if m != 0 {
                            *o = value;
                        }
                    }
                }
            }
        }
    }
    out
}
