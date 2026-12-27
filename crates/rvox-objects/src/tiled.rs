//! The object step block by block, for scans whose mask does not fit in memory.
//!
//! The volume is cut into CORE blocks that do not overlap. A block reads its EXTENDED box (the
//! core grown by the margin) and owns every object whose first voxel in scan order lies in its
//! core. The first voxel is a voxel of the object, so exactly one block owns it: nothing is
//! counted twice and nothing is lost.
//!
//! * Level 1: a component (connected group of foreground voxels) that does not reach the edge
//!   of the extended box is whole. It is split and measured in the block.
//! * Level 2: a component that does reach the edge is followed with a growing box until it is
//!   whole, then split and measured once, on its own.
//! * Pieces: a component whose box holds more than the allowed number of voxels is not loaded
//!   whole. Every block reports the part in its own core as one record.
//!
//! A component can be whole in one block and reach the edge of the box in another. Level 2
//! then wins: the level 1 records of that component are dropped at the end.

use crate::components::label_components;
use crate::measure::{measure_objects, measure_region};
use crate::split::{Component, check_options, split_component};
use crate::{Connectivity, SplitOptions, check_block};
use rayon::prelude::*;
use rvox_core::{
    Block, BlockU8, BlockU32, BorderNote, CancelToken, Dims, Error, ObjectRecord, Progress, Result, Volume, VoxelBox,
};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Where the foreground mask comes from: any box of the volume on demand (non-zero = foreground).
pub trait MaskSource {
    /// Size of the whole mask. It must equal the size of the volume.
    fn dims(&self) -> Dims;
    /// The mask of the box `b`. `b` lies inside the volume; the block has `b.size`. The same
    /// box must give the same values every time it is read in one run.
    fn read(&mut self, b: VoxelBox) -> Result<BlockU8>;
}

/// A mask that is in memory (tests, small scans).
pub struct BlockMask<'a> {
    mask: &'a BlockU8,
}

impl<'a> BlockMask<'a> {
    /// The mask covers the whole volume: its size is the size of the volume.
    pub fn new(mask: &'a BlockU8) -> Self {
        Self { mask }
    }
}

impl MaskSource for BlockMask<'_> {
    fn dims(&self) -> Dims {
        let [x, y, z] = self.mask.size;
        Dims::new(x, y, z)
    }

    fn read(&mut self, b: VoxelBox) -> Result<BlockU8> {
        check_block(self.mask, "mask")?;
        if (0..3).any(|a| b.origin[a] as u64 + b.size[a] as u64 > self.mask.size[a] as u64) {
            return Err(Error::invalid(format!("box {b:?} leaves the mask of size {:?}", self.mask.size)));
        }
        Ok(sub_block(self.mask, b))
    }
}

/// A mask given by a function, for example a label file read box by box.
pub struct FnMask<F> {
    dims: Dims,
    read: F,
}

impl<F: FnMut(VoxelBox) -> Result<BlockU8>> FnMask<F> {
    /// `read(b)` must return the mask of the box `b` of a volume of size `dims`.
    pub fn new(dims: Dims, read: F) -> Self {
        Self { dims, read }
    }
}

impl<F: FnMut(VoxelBox) -> Result<BlockU8>> MaskSource for FnMask<F> {
    fn dims(&self) -> Dims {
        self.dims
    }

    fn read(&mut self, b: VoxelBox) -> Result<BlockU8> {
        (self.read)(b)
    }
}

/// How [`objects_tiled`] cuts the volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TilingOptions {
    /// Core size of a block in voxels (x, y, z), default 256 each.
    pub block: [u32; 3],
    /// Overlap in voxels on every side of a core, default 32.
    pub margin: u32,
    /// Largest box that may be loaded for one object that does not fit in the overlap,
    /// default 64 * 1024 * 1024 (a box of about 400 voxels per side). An object that does
    /// not fit in the overlap and whose box (one voxel of space around it included) holds
    /// more voxels is reported as pieces.
    /// Memory for such a box, about: with splitting 15 bytes per voxel of the box plus 50
    /// per foreground voxel, without splitting 9 plus 12. An object that fills a box of the
    /// default size can therefore need about 4 GB with splitting; raise the value on a
    /// machine with much memory when large objects must stay whole.
    pub max_object_voxels: u64,
    /// Which voxels are neighbours, default 26. With splitting it is always 26, as in
    /// [`crate::split_touching`].
    pub connectivity: Connectivity,
}

impl Default for TilingOptions {
    fn default() -> Self {
        Self { block: [256; 3], margin: 32, max_object_voxels: 64 * 1024 * 1024, connectivity: Connectivity::TwentySix }
    }
}

impl TilingOptions {
    /// Options for objects of about `diameter_vox` voxels across: margin = ceil(3 * diameter),
    /// at least 8 and at most 128. In words: three diameters hold a clump of many objects, so
    /// level 2 is needed only for unusual objects. A value that is not a number gives 8.
    pub fn for_object(diameter_vox: f64) -> Self {
        // margin = ceil(3 * diameter), kept within 8..=128. `diameter_vox` is the size of one
        // object in voxels. An object that starts in a core and is narrower than the margin
        // ends inside the extended box. Example: 9.5 voxels: ceil(28.5) = 29 voxels.
        let margin = ((3.0 * diameter_vox).ceil() as u32).clamp(8, 128);
        Self { margin, ..Self::default() }
    }
}

/// The result of [`objects_tiled`].
#[derive(Clone, Debug, PartialEq)]
pub struct TiledOutcome {
    /// Sorted by the first voxel of each object (z, then y, then x), ids 1..=n.
    pub objects: Vec<ObjectRecord>,
    /// Number of blocks processed.
    pub blocks: u32,
    /// Objects with [`BorderNote::NearBorder`].
    pub near_border: u32,
    /// Objects with [`BorderNote::Reprocessed`].
    pub reprocessed: u32,
    /// Components that went to level 2 (processed again or cut into pieces).
    pub large_components: u32,
    /// Records with [`BorderNote::Piece`].
    pub pieces: u32,
}

/// One line for the user, for example "214 objects near block borders, 3 processed again,
/// 0 pieces of too large objects".
pub fn tiling_summary(outcome: &TiledOutcome) -> String {
    let word = |n: u32, one: &'static str, many: &'static str| if n == 1 { one } else { many };
    format!(
        "{} {} near block borders, {} processed again, {} {} of too large objects",
        outcome.near_border,
        word(outcome.near_border, "object", "objects"),
        outcome.reprocessed,
        outcome.pieces,
        word(outcome.pieces, "piece", "pieces"),
    )
}

/// Read one box and check that the source gave what was asked for.
fn read_mask(mask: &mut dyn MaskSource, b: VoxelBox) -> Result<BlockU8> {
    let block = mask.read(b)?;
    check_block(&block, "mask")?;
    if block.size != b.size {
        return Err(Error::invalid(format!("the mask source gave size {:?} for the box {b:?}", block.size)));
    }
    Ok(block)
}

/// The box `part` (indices of `block`, inside it) as a block of its own.
fn sub_block(block: &BlockU8, part: VoxelBox) -> BlockU8 {
    let mut data = Vec::with_capacity(part.voxels());
    let end = part.end();
    for z in part.origin[2]..end[2] {
        for y in part.origin[1]..end[1] {
            let i = block.index(part.origin[0], y, z);
            data.extend_from_slice(&block.data[i..i + part.size[0] as usize]);
        }
    }
    Block { size: part.size, data }
}

/// The box `b` (volume voxels) in the indices of the box `frame` that holds it.
fn within(b: VoxelBox, frame: VoxelBox) -> VoxelBox {
    VoxelBox::new([0, 1, 2].map(|a| b.origin[a] - frame.origin[a]), b.size)
}

/// Volume position of voxel number `i` of the box `frame`.
fn position(frame: VoxelBox, i: usize) -> [u32; 3] {
    let (nx, ny) = (frame.size[0] as usize, frame.size[1] as usize);
    [
        frame.origin[0] + (i % nx) as u32,
        frame.origin[1] + ((i / nx) % ny) as u32,
        frame.origin[2] + (i / (nx * ny)) as u32,
    ]
}

/// Voxel number of the volume position `p` in the box `frame`.
fn offset(frame: VoxelBox, p: [u32; 3]) -> usize {
    let q = [0, 1, 2].map(|a| (p[a] - frame.origin[a]) as usize);
    q[0] + frame.size[0] as usize * (q[1] + frame.size[1] as usize * q[2])
}

/// The number of the voxel in a scan of the volume (x fastest, then y, then z). A smaller
/// number is an earlier voxel: this is the order of the records.
fn scan_index(dims: Dims, p: [u32; 3]) -> u64 {
    // number = x + nx * (y + ny * z), with nx, ny the size of the volume. Example, a volume
    // 10 x 20 voxels per slice: voxel (5, 3, 2) is number 5 + 10 * (3 + 20 * 2) = 435.
    p[0] as u64 + dims.x as u64 * (p[1] as u64 + dims.y as u64 * p[2] as u64)
}

/// Number of voxels of a box, without overflow.
fn voxel_count(b: VoxelBox) -> u64 {
    b.size.iter().fold(1u64, |n, &s| n.saturating_mul(s as u64))
}

/// The voxels of the wanted components of a labelled block, each in scan order, with its box.
/// Entry `id - 1` belongs to component `id`; components that are not wanted stay empty.
fn gather(labels: &BlockU32, wanted: &[bool], cancel: &CancelToken) -> Result<Vec<Component>> {
    let mut comps: Vec<Component> =
        wanted.iter().map(|_| Component { voxels: Vec::new(), min: [u32::MAX; 3], max: [0; 3] }).collect();
    let frame = VoxelBox::new([0; 3], labels.size);
    for (z, slice) in labels.data.chunks((labels.size[0] as usize * labels.size[1] as usize).max(1)).enumerate() {
        cancel.check()?;
        let base = z * slice.len();
        for (i, &id) in slice.iter().enumerate() {
            if id == 0 || !wanted[id as usize - 1] {
                continue;
            }
            let c = &mut comps[id as usize - 1];
            let p = position(frame, base + i);
            for ((lo, hi), v) in c.min.iter_mut().zip(&mut c.max).zip(p) {
                *lo = (*lo).min(v);
                *hi = (*hi).max(v);
            }
            c.voxels.push(base + i);
        }
    }
    Ok(comps)
}

/// On which sides (low, high of each axis) a component of the box `frame` reaches the edge of
/// the box while the volume goes on behind it. With no such side the component is whole.
fn touching(c: &Component, frame: VoxelBox, dims: Dims) -> [[bool; 2]; 3] {
    let d = dims.as_array();
    [0, 1, 2].map(|a| {
        [c.min[a] == 0 && frame.origin[a] > 0, c.max[a] + 1 == frame.size[a] && frame.end()[a] < d[a]]
    })
}

/// The box of a component in volume voxels.
fn bounds(c: &Component, frame: VoxelBox) -> VoxelBox {
    VoxelBox::new([0, 1, 2].map(|a| frame.origin[a] + c.min[a]), [0, 1, 2].map(|a| c.max[a] - c.min[a] + 1))
}

/// The voxels of one object as runs along x: `[z, y, first x, x after the last]`, in volume
/// voxels and in scan order.
pub type Runs = Vec<[u32; 4]>;

/// Add a voxel to runs that are made in scan order.
fn push_run(runs: &mut Runs, [x, y, z]: [u32; 3]) {
    match runs.last_mut() {
        Some(r) if r[0] == z && r[1] == y && r[3] == x => r[3] = x + 1,
        _ => runs.push([z, y, x, x + 1]),
    }
}

/// Object number (0, 1, ...) of every voxel of one component.
fn regions(
    comp: &Component,
    frame: VoxelBox,
    spacing_um: [f64; 3],
    split: Option<&SplitOptions>,
    cancel: &CancelToken,
) -> Result<Vec<u32>> {
    match split {
        Some(opts) => split_component(comp, frame.size, spacing_um, opts, cancel),
        None => Ok(vec![0; comp.voxels.len()]),
    }
}

/// Write one id for every object of a component into `ids` and note where each object starts.
/// The voxel numbers of the component refer to the box `frame`, `ids` covers the box `out`
/// (both in volume voxels). An object is kept when `keep` is true for its first voxel; the
/// kept ones get the next free ids, and `starts` gets their first voxels in the same order.
/// With `runs`, the voxels of each kept object are collected there, in the order of the ids.
#[allow(clippy::too_many_arguments)]
fn number_objects(
    comp: &Component,
    region: &[u32],
    frame: VoxelBox,
    out: VoxelBox,
    ids: &mut BlockU32,
    starts: &mut Vec<[u32; 3]>,
    mut runs: Option<&mut Vec<Runs>>,
    keep: impl Fn([u32; 3]) -> bool,
) {
    // Id of every region; `None` = not seen yet, 0 = not kept.
    let mut id_of: Vec<Option<u32>> = vec![None; region.iter().max().map_or(0, |&m| m as usize + 1)];
    for (&v, &r) in comp.voxels.iter().zip(region) {
        let p = position(frame, v);
        let id = *id_of[r as usize].get_or_insert_with(|| {
            if keep(p) {
                starts.push(p);
                starts.len() as u32
            } else {
                0
            }
        });
        if id != 0 {
            ids.data[offset(out, p)] = id;
            if let Some(runs) = runs.as_deref_mut() {
                if runs.len() < id as usize {
                    runs.resize_with(id as usize, Vec::new);
                }
                push_run(&mut runs[id as usize - 1], p);
            }
        }
    }
}

/// A component that level 2 has processed whole, kept to recognise it in later blocks.
struct Done {
    bbox: VoxelBox,
    /// Its voxels as runs along x: `[z, y, first x, x after the last]`, in scan order.
    runs: Vec<[u32; 4]>,
}

impl Done {
    fn new(comp: &Component, frame: VoxelBox) -> Self {
        let mut runs = Runs::new();
        for &v in &comp.voxels {
            push_run(&mut runs, position(frame, v));
        }
        Self { bbox: bounds(comp, frame), runs }
    }

    fn contains(&self, p: [u32; 3]) -> bool {
        if !self.bbox.contains(p) {
            return false;
        }
        // The last run that starts at or before `p`.
        let at = self.runs.partition_point(|r| (r[0], r[1], r[2]) <= (p[2], p[1], p[0]));
        at > 0 && {
            let r = self.runs[at - 1];
            r[0] == p[2] && r[1] == p[1] && p[0] < r[3]
        }
    }
}

/// A part of the block that reaches the edge of the extended box: level 2 must look at it.
struct Open {
    /// Its first voxel in the core (volume voxels).
    seed: [u32; 3],
    /// Number of the connected part of the CORE ALONE that holds `seed`.
    core_id: u32,
    bbox: VoxelBox,
    touching: [[bool; 2]; 3],
}

/// What the growing box found.
enum Extent {
    /// The whole component; its voxel numbers refer to `frame`.
    Whole { frame: VoxelBox, comp: Component },
    TooLarge,
}

/// Everything one run of [`objects_tiled`] works with and collects.
struct Run<'a> {
    mask: &'a mut dyn MaskSource,
    volume: &'a Volume,
    split: Option<&'a SplitOptions>,
    cancel: &'a CancelToken,
    dims: Dims,
    margin: u32,
    max_object_voxels: u64,
    conn: Connectivity,
    /// Core size, never larger than the volume.
    core_size: [u32; 3],
    cores: Vec<VoxelBox>,
    /// Collect the voxels of every object too.
    keep_runs: bool,
    /// Level 1 records: first voxel of the component, first voxel of the object, record and
    /// voxels.
    first: Vec<(u64, u64, ObjectRecord, Runs)>,
    /// Level 2 records and pieces: first voxel of the object, record and voxels.
    second: Vec<(u64, ObjectRecord, Runs)>,
    /// First voxel of every component that went to level 2.
    large: HashSet<u64>,
    done: Vec<Done>,
    /// Of too large components: for each block the numbers of the connected parts of its
    /// core that belong to one of them.
    marked: BTreeMap<usize, BTreeSet<u32>>,
}

impl Run<'_> {
    /// Connected parts of the core of a box, labelled on the core alone. The same core always
    /// gets the same numbers, so a number can name a part later.
    fn core_labels(&self, m: &BlockU8, frame: VoxelBox, core: VoxelBox) -> Result<(BlockU32, u32)> {
        label_components(&sub_block(m, within(core, frame)), self.conn, self.cancel)
    }

    /// Level 1 for block `t`; returns the parts that level 2 must look at.
    fn level_one(&mut self, t: usize) -> Result<Vec<Open>> {
        let core = self.cores[t];
        let ext = core.expanded([self.margin; 3], self.dims);
        let m = read_mask(&mut *self.mask, ext)?;
        let inner = within(core, ext);
        let end = inner.end();
        let row = |y, z| {
            let i = m.index(inner.origin[0], y, z);
            i..i + inner.size[0] as usize
        };
        // Nothing to do when the core is empty: every object of this block has voxels there.
        let empty = (inner.origin[2]..end[2])
            .all(|z| (inner.origin[1]..end[1]).all(|y| m.data[row(y, z)].iter().all(|&v| v == 0)));
        if empty {
            return Ok(Vec::new());
        }
        let (labels, n) = label_components(&m, self.conn, self.cancel)?;
        // The first core voxel of every component that has one.
        let mut seeds: Vec<Option<[u32; 3]>> = vec![None; n as usize];
        for z in inner.origin[2]..end[2] {
            self.cancel.check()?;
            for y in inner.origin[1]..end[1] {
                for i in row(y, z) {
                    let id = labels.data[i];
                    if id != 0 {
                        seeds[id as usize - 1].get_or_insert_with(|| position(ext, i));
                    }
                }
            }
        }
        let wanted: Vec<bool> = seeds.iter().map(Option::is_some).collect();
        let comps = gather(&labels, &wanted, self.cancel)?;
        drop(labels);

        let mut core_labels: Option<BlockU32> = None;
        if self.marked.contains_key(&t) {
            core_labels = Some(self.core_labels(&m, ext, core)?.0);
        }
        let mut whole: Vec<Component> = Vec::new();
        let mut open = Vec::new();
        for (c, seed) in comps.into_iter().zip(seeds) {
            let Some(seed) = seed else { continue };
            if self.done.iter().any(|d| d.contains(seed)) {
                continue;
            }
            if let (Some(marks), Some(l)) = (self.marked.get(&t), &core_labels)
                && marks.contains(&l.data[offset(core, seed)])
            {
                continue;
            }
            let sides = touching(&c, ext, self.dims);
            if !sides.as_flattened().contains(&true) {
                whole.push(c);
                continue;
            }
            if core_labels.is_none() {
                core_labels = Some(self.core_labels(&m, ext, core)?.0);
            }
            if let Some(l) = &core_labels {
                open.push(Open { seed, core_id: l.data[offset(core, seed)], bbox: bounds(&c, ext), touching: sides });
            }
        }
        drop(core_labels);
        drop(m);
        if whole.is_empty() {
            return Ok(open);
        }

        let spacing = self.volume.spacing_um();
        let (split, cancel) = (self.split, self.cancel);
        let split_up: Vec<Vec<u32>> =
            whole.par_iter().map(|c| regions(c, ext, spacing, split, cancel)).collect::<Result<_>>()?;
        let mut ids: BlockU32 = Block::new(ext.size);
        let mut starts = Vec::new();
        let mut runs: Vec<Runs> = Vec::new();
        // For every id: the first voxel of its component.
        let mut component = Vec::new();
        for (c, r) in whole.iter().zip(&split_up) {
            self.cancel.check()?;
            number_objects(c, r, ext, ext, &mut ids, &mut starts, self.keep_runs.then_some(&mut runs), |p| core.contains(p));
            if let Some(&v) = c.voxels.first() {
                component.resize(starts.len(), scan_index(self.dims, position(ext, v)));
            }
        }
        if starts.is_empty() {
            return Ok(open);
        }
        let records = measure_objects(&ids, starts.len() as u32, self.volume, ext.origin, self.cancel)?;
        let core_end = core.end();
        runs.resize_with(starts.len(), Vec::new);
        for (((mut r, start), comp), runs) in records.into_iter().zip(starts).zip(component).zip(runs) {
            let end = r.bbox.end();
            let inside = (0..3).all(|a| r.bbox.origin[a] >= core.origin[a] && end[a] <= core_end[a]);
            r.border = if inside { BorderNote::Inside } else { BorderNote::NearBorder };
            self.first.push((comp, scan_index(self.dims, start), r, runs));
        }
        Ok(open)
    }

    /// Level 2 for one part of block `t`, unless its component was processed before.
    fn level_two(&mut self, t: usize, open: &Open) -> Result<()> {
        if self.done.iter().any(|d| d.contains(open.seed))
            || self.marked.get(&t).is_some_and(|m| m.contains(&open.core_id))
        {
            return Ok(());
        }
        match self.grow(open)? {
            Extent::Whole { frame, comp } => self.reprocess(frame, &comp),
            Extent::TooLarge => self.pieces(open.seed),
        }
    }

    /// Grow a box around the component until the component is whole in it.
    fn grow(&mut self, open: &Open) -> Result<Extent> {
        let d = self.dims.as_array();
        let (mut found, mut sides) = (open.bbox, open.touching);
        loop {
            self.cancel.check()?;
            // A whole component needs one voxel of space around its box. The test depends
            // only on the box of the component, not on the block that asks: every block gets
            // the same answer.
            if voxel_count(found.expanded([1; 3], self.dims)) > self.max_object_voxels {
                return Ok(Extent::TooLarge);
            }
            // Grow by the margin where the component reached the edge, by 1 elsewhere. A
            // smaller step when the box would be too large; a step of 1 always fits.
            let mut step = self.margin;
            let frame = loop {
                let end = found.end();
                let origin = [0, 1, 2].map(|a| found.origin[a].saturating_sub(if sides[a][0] { step } else { 1 }));
                let size = [0, 1, 2]
                    .map(|a| end[a].saturating_add(if sides[a][1] { step } else { 1 }).min(d[a]) - origin[a]);
                let frame = VoxelBox::new(origin, size);
                if step == 1 || voxel_count(frame) <= self.max_object_voxels {
                    break frame;
                }
                step /= 2;
            };
            let m = read_mask(&mut *self.mask, frame)?;
            let (labels, n) = label_components(&m, self.conn, self.cancel)?;
            drop(m);
            let id = labels.data[offset(frame, open.seed)];
            if id == 0 {
                return Err(Error::invalid("the mask source gave different values for the same voxel"));
            }
            let mut wanted = vec![false; n as usize];
            wanted[id as usize - 1] = true;
            let comp = gather(&labels, &wanted, self.cancel)?.swap_remove(id as usize - 1);
            drop(labels);
            found = bounds(&comp, frame);
            sides = touching(&comp, frame, self.dims);
            if !sides.as_flattened().contains(&true) {
                return Ok(Extent::Whole { frame, comp });
            }
        }
    }

    /// Split and measure a whole level 2 component on its own, and keep all its objects.
    fn reprocess(&mut self, frame: VoxelBox, comp: &Component) -> Result<()> {
        let Some(&first) = comp.voxels.first() else { return Ok(()) };
        self.large.insert(scan_index(self.dims, position(frame, first)));
        let done = Done::new(comp, frame);
        let out = done.bbox;
        self.done.push(done);
        let region = regions(comp, frame, self.volume.spacing_um(), self.split, self.cancel)?;
        let mut ids: BlockU32 = Block::new(out.size);
        let mut starts = Vec::new();
        let mut runs: Vec<Runs> = Vec::new();
        number_objects(comp, &region, frame, out, &mut ids, &mut starts, self.keep_runs.then_some(&mut runs), |_| true);
        let records = measure_objects(&ids, starts.len() as u32, self.volume, out.origin, self.cancel)?;
        runs.resize_with(starts.len(), Vec::new);
        for ((mut r, start), runs) in records.into_iter().zip(starts).zip(runs) {
            r.border = BorderNote::Reprocessed;
            self.second.push((scan_index(self.dims, start), r, runs));
        }
        Ok(())
    }

    /// Number of the block that holds the voxel `p`.
    fn block_of(&self, p: [u32; 3]) -> usize {
        let t = self.core_size;
        let d = self.dims.as_array();
        let n = [d[0].div_ceil(t[0]) as usize, d[1].div_ceil(t[1]) as usize];
        // The block is bx = x / tx (rounded down), likewise by and bz, and its number is
        // bx + nx * (by + ny * bz), the order of `VoxelBox::tiles`; t is the core size and
        // nx, ny the number of blocks along x and y. Example, core 16, 3 blocks per row and
        // per column: voxel (40, 5, 20) is in block 2 + 3 * (0 + 3 * 1) = 11.
        (p[0] / t[0]) as usize + n[0] * ((p[1] / t[1]) as usize + n[1] * (p[2] / t[2]) as usize)
    }

    /// A component that is too large to load: follow it from block to block, one block in
    /// memory at a time, to find the part of it in every core. Each of these parts becomes
    /// one record.
    fn pieces(&mut self, seed: [u32; 3]) -> Result<()> {
        let d = self.dims.as_array();
        // Seeds that wait to be followed, by block; and the parts found so far.
        let mut waiting: BTreeMap<usize, BTreeSet<u64>> =
            BTreeMap::from([(self.block_of(seed), BTreeSet::from([scan_index(self.dims, seed)]))]);
        let mut parts: BTreeMap<usize, BTreeSet<u32>> = BTreeMap::new();
        let mut anchor = u64::MAX;
        // The neighbour steps of the connectivity.
        let mut steps: Vec<[i64; 3]> = Vec::new();
        for dz in -1..=1i64 {
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    let moved = dx.abs() + dy.abs() + dz.abs();
                    if moved == 1 || (moved > 1 && self.conn == Connectivity::TwentySix) {
                        steps.push([dx, dy, dz]);
                    }
                }
            }
        }
        while let Some((t, seeds)) = waiting.pop_first() {
            self.cancel.check()?;
            let core = self.cores[t];
            let halo = core.expanded([1; 3], self.dims);
            let m = read_mask(&mut *self.mask, halo)?;
            let (labels, n) = self.core_labels(&m, halo, core)?;
            let known = parts.entry(t).or_default();
            let mut new = vec![false; n as usize + 1];
            for s in seeds {
                let p = [s % d[0] as u64, (s / d[0] as u64) % d[1] as u64, s / (d[0] as u64 * d[1] as u64)];
                let id = labels.data[offset(core, p.map(|v| v as u32))];
                if id != 0 && known.insert(id) {
                    new[id as usize] = true;
                }
            }
            if !new.contains(&true) {
                continue;
            }
            for (i, &id) in labels.data.iter().enumerate() {
                if !new[id as usize] {
                    continue;
                }
                let p = position(core, i);
                anchor = anchor.min(scan_index(self.dims, p));
                // Only a voxel on a face of the core has neighbours in other blocks.
                let end = core.end();
                if !(0..3).any(|a| p[a] == core.origin[a] || p[a] + 1 == end[a]) {
                    continue;
                }
                for s in &steps {
                    let q = [0, 1, 2].map(|a| p[a] as i64 + s[a]);
                    if (0..3).any(|a| q[a] < 0 || q[a] >= d[a] as i64) {
                        continue;
                    }
                    let q = q.map(|v| v as u32);
                    if !core.contains(q) && m.data[offset(halo, q)] != 0 {
                        waiting.entry(self.block_of(q)).or_default().insert(scan_index(self.dims, q));
                    }
                }
            }
        }
        self.large.insert(anchor);

        for (t, known) in parts {
            self.cancel.check()?;
            let core = self.cores[t];
            let halo = core.expanded([1; 3], self.dims);
            let m = read_mask(&mut *self.mask, halo)?;
            let (labels, _) = self.core_labels(&m, halo, core)?;
            // 1 = the piece (inside the core) and the foreground around the core. The latter
            // is not measured; it only tells that there is no surface at the cut.
            let mut ids: BlockU32 = Block::new(halo.size);
            let mut start = None;
            for (i, (&v, id)) in m.data.iter().zip(&mut ids.data).enumerate() {
                let p = position(halo, i);
                if !core.contains(p) {
                    *id = u32::from(v != 0);
                } else if known.contains(&labels.data[offset(core, p)]) {
                    *id = 1;
                    start.get_or_insert_with(|| scan_index(self.dims, p));
                }
            }
            let records = measure_region(&ids, 1, self.volume, halo.origin, within(core, halo), self.cancel)?;
            if let (Some(start), Some(mut r)) = (start, records.into_iter().next()) {
                r.border = BorderNote::Piece;
                let mut runs = Runs::new();
                if self.keep_runs {
                    for (i, &id) in ids.data.iter().enumerate() {
                        let p = position(halo, i);
                        if id == 1 && core.contains(p) {
                            push_run(&mut runs, p);
                        }
                    }
                }
                self.second.push((start, r, runs));
            }
            self.marked.entry(t).or_default().extend(known);
        }
        Ok(())
    }
}

/// The tiled object step. `volume` gives the intensities and the voxel size; its dims must
/// equal `mask.dims()`. `split`: `None` = connected components only; `Some` = also split
/// touching objects. `progress`: total = number of blocks.
///
/// As long as the result has no [`BorderNote::Piece`], it is equal to the untiled run
/// ([`crate::label_components`] or [`crate::split_touching`] on the whole mask, then
/// [`crate::measure_objects`]) in everything but `border`, for every block size and margin.
///
/// `border` says where an object came from: `Inside` (its box lies in the core of its block),
/// `NearBorder` (it reaches over the core but was whole in the overlap), `Reprocessed`
/// (processed again on its own) or `Piece`. A piece is the part of a too large component in
/// one core. It is measured like an object, but it is never split, and a face at the cut is
/// not surface (so its sphericity says little; a piece with no surface at all gets 1). The
/// pieces of one component do not overlap: their volumes add up to the whole.
///
/// Memory, besides the records: one extended block (mask, ids and the data of the split) or
/// one level 2 box at a time (see [`TilingOptions::max_object_voxels`]), and to recognise the
/// components already processed, 16 bytes for every run along x of each of them (a ball 20
/// voxels across has about 300 runs, 5 KB) and a few bytes for every block part of a too
/// large one. Blocks are processed one after the other, so the result does not depend on the
/// number of threads.
pub fn objects_tiled(
    mask: &mut dyn MaskSource,
    volume: &Volume,
    split: Option<&SplitOptions>,
    opts: &TilingOptions,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<TiledOutcome> {
    run_tiled(mask, volume, split, opts, cancel, progress, false).map(|(outcome, _)| outcome)
}

/// [`objects_tiled`] with the voxels of every object: entry `i` of the second value belongs to
/// `objects[i]`. The objects are those of [`objects_tiled`] with the same arguments. It needs
/// 16 bytes more for every run along x of every object.
pub fn objects_tiled_runs(
    mask: &mut dyn MaskSource,
    volume: &Volume,
    split: Option<&SplitOptions>,
    opts: &TilingOptions,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<(TiledOutcome, Vec<Runs>)> {
    run_tiled(mask, volume, split, opts, cancel, progress, true)
}

fn run_tiled(
    mask: &mut dyn MaskSource,
    volume: &Volume,
    split: Option<&SplitOptions>,
    opts: &TilingOptions,
    cancel: &CancelToken,
    progress: Option<&Progress>,
    keep_runs: bool,
) -> Result<(TiledOutcome, Vec<Runs>)> {
    let dims = volume.dims();
    if mask.dims() != dims {
        return Err(Error::invalid(format!("the mask has size {:?}, the volume {dims:?}", mask.dims())));
    }
    if opts.block.contains(&0) {
        return Err(Error::invalid(format!("the block size must be 1 or more, got {:?}", opts.block)));
    }
    if opts.margin == 0 {
        return Err(Error::invalid("the margin must be 1 or more"));
    }
    if let Some(s) = split {
        check_options(s)?;
    }
    cancel.check()?;

    let d = dims.as_array();
    let core_size = [0, 1, 2].map(|a| opts.block[a].min(d[a]).max(1));
    let cores = VoxelBox::tiles(dims, core_size);
    let blocks = cores.len();
    if let Some(p) = progress {
        p.set_total(blocks as u64);
    }
    let mut run = Run {
        mask,
        volume,
        split,
        cancel,
        dims,
        margin: opts.margin,
        max_object_voxels: opts.max_object_voxels,
        conn: if split.is_some() { Connectivity::TwentySix } else { opts.connectivity },
        core_size,
        cores,
        keep_runs,
        first: Vec::new(),
        second: Vec::new(),
        large: HashSet::new(),
        done: Vec::new(),
        marked: BTreeMap::new(),
    };
    for t in 0..blocks {
        cancel.check()?;
        // The extended block is dropped before the level 2 boxes are loaded.
        for open in run.level_one(t)? {
            run.level_two(t, &open)?;
        }
        if let Some(p) = progress {
            p.add(1);
        }
    }

    let Run { first, second, large, .. } = run;
    let mut all = second;
    all.extend(first.into_iter().filter(|(comp, ..)| !large.contains(comp)).map(|(_, start, r, runs)| (start, r, runs)));
    // Every voxel belongs to one object, so no two objects start at the same voxel.
    all.sort_unstable_by_key(|&(start, ..)| start);
    let mut voxels = Vec::with_capacity(all.len());
    let mut out = TiledOutcome {
        objects: Vec::with_capacity(all.len()),
        blocks: blocks as u32,
        near_border: 0,
        reprocessed: 0,
        large_components: large.len() as u32,
        pieces: 0,
    };
    for (i, (_, mut r, runs)) in all.into_iter().enumerate() {
        r.id = i as u32 + 1;
        voxels.push(runs);
        match r.border {
            BorderNote::Inside => {}
            BorderNote::NearBorder => out.near_border += 1,
            BorderNote::Reprocessed => out.reprocessed += 1,
            BorderNote::Piece => out.pieces += 1,
        }
        out.objects.push(r);
    }
    log::debug!("objects_tiled: {blocks} blocks, {} objects, {}", out.objects.len(), tiling_summary(&out));
    Ok((out, voxels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{ball, cuboid};

    #[test]
    fn done_component_knows_its_voxels() {
        let mut m: BlockU8 = Block::new([20, 20, 20]);
        ball(&mut m, [8.0, 9.0, 10.0], 5.0);
        cuboid(&mut m, [13, 9, 10], [5, 1, 1]);
        let cancel = CancelToken::new();
        let (labels, n) = label_components(&m, Connectivity::TwentySix, &cancel).unwrap();
        assert_eq!(n, 1);
        let comp = gather(&labels, &[true], &cancel).unwrap().remove(0);
        // The frame starts at (100, 200, 300): positions are volume voxels.
        let frame = VoxelBox::new([100, 200, 300], m.size);
        let done = Done::new(&comp, frame);
        for (i, &v) in m.data.iter().enumerate() {
            assert_eq!(done.contains(position(frame, i)), v != 0, "voxel {i}");
        }
        assert!(!done.contains([0, 0, 0]));
        assert_eq!(done.bbox, bounds(&comp, frame));
    }

    #[test]
    fn the_voxels_of_every_object_are_its_own() {
        // Two balls that touch, one over a block border, and a block of voxels far away.
        let mut m: BlockU8 = Block::new([40, 24, 24]);
        ball(&mut m, [12.0, 12.0, 12.0], 5.0);
        ball(&mut m, [21.0, 12.0, 12.0], 5.0);
        cuboid(&mut m, [33, 2, 2], [3, 4, 5]);
        let dims = Dims::new(40, 24, 24);
        let volume = Volume::from_u8(dims, [2.0; 3], vec![9; dims.voxels()]).unwrap();
        let split = SplitOptions { min_depth_um: 2.0, smooth_vox: 0.0 };
        let cancel = CancelToken::new();
        for (block, margin, most) in [(64, 16, 1 << 20), (16, 16, 1 << 20), (16, 2, 1 << 20), (16, 2, 400)] {
            let opts = TilingOptions { block: [block; 3], margin, max_object_voxels: most, ..TilingOptions::for_object(10.0) };
            let plain = objects_tiled(&mut BlockMask::new(&m), &volume, Some(&split), &opts, &cancel, None).unwrap();
            let (out, runs) = objects_tiled_runs(&mut BlockMask::new(&m), &volume, Some(&split), &opts, &cancel, None).unwrap();
            assert_eq!(out, plain, "block {block}, margin {margin}, at most {most}");
            assert_eq!(runs.len(), out.objects.len());
            // Every voxel of the mask belongs to exactly one object, and each object has as
            // many voxels as its record says, inside its box.
            let mut seen = vec![0u32; dims.voxels()];
            for (o, runs) in out.objects.iter().zip(&runs) {
                let mut n = 0;
                for &[z, y, from, to] in runs {
                    for x in from..to {
                        assert!(o.bbox.contains([x, y, z]), "{o:?}");
                        seen[scan_index(dims, [x, y, z]) as usize] += 1;
                        n += 1;
                    }
                }
                assert_eq!(n, o.voxels, "{o:?}");
            }
            assert!(seen.iter().zip(&m.data).all(|(&s, &v)| s == u32::from(v != 0)), "block {block}, margin {margin}, at most {most}");
        }
    }

    #[test]
    fn boxes_and_positions() {
        let frame = VoxelBox::new([2, 3, 4], [5, 6, 7]);
        for i in [0, 1, 7, 33, 209] {
            assert_eq!(offset(frame, position(frame, i)), i);
        }
        assert_eq!(position(frame, 33), [5, 3, 5]);
        assert_eq!(scan_index(Dims::new(10, 20, 30), [5, 3, 5]), 5 + 10 * (3 + 20 * 5));
        assert_eq!(voxel_count(frame), 210);
        assert_eq!(voxel_count(VoxelBox::new([0; 3], [u32::MAX; 3])), u64::MAX);
        let m = Block { size: [3, 3, 2], data: (0..18).collect::<Vec<u8>>() };
        assert_eq!(sub_block(&m, VoxelBox::new([1, 1, 0], [2, 2, 2])).data, [4, 5, 7, 8, 13, 14, 16, 17]);
    }
}
