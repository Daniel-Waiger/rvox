//! What the counting screen draws over the data: one byte per voxel (see the `OVERLAY_*`
//! values of `rvox-count`), for the 3-D picture and for the slice viewer.
//!
//! The objects come from one of three places, and each needs its own way to find the voxels:
//! the regions of the picker (they have masks), a label file of a classifier (the voxels of
//! the particle class, split between the objects), or only an object table (a stored result of
//! picks has no masks: each object is drawn as a ball of its volume).

use rvox_core::{Block, BlockU8, CancelToken, Dims, LabelReduction, ObjectRecord, Result, VoxelBox};
use rvox_count::{
    OVERLAY_CLUMP, OVERLAY_FOUND, OVERLAY_OUTSIDE, OVERLAY_PICKED, OVERLAY_REJECTED, OVERLAY_SELECTED, Picker,
    picker_overlay,
};
use rvox_labels::DenseReader;
use std::path::Path;

/// Voxels of one slab of the label file that is read at once (at least one slice).
const SLAB_VOXELS: usize = 8 * 1024 * 1024;

/// Which value a block of a reduced overlay takes, when it holds several: the selected object,
/// then a clump, a picked, a found, a rejected object and one that the surface rule left out.
pub fn rank() -> [u8; 256] {
    let mut rank = [0; 256];
    for (place, value) in [OVERLAY_OUTSIDE, OVERLAY_REJECTED, OVERLAY_FOUND, OVERLAY_PICKED, OVERLAY_CLUMP, OVERLAY_SELECTED]
        .into_iter()
        .enumerate()
    {
        rank[usize::from(value)] = place as u8 + 1;
    }
    rank
}

/// The colour of each overlay value, straight alpha. Entry `k - 1` belongs to value `k`.
pub fn colors() -> Vec<[u8; 4]> {
    let mut c = vec![[0u8; 4]; usize::from(OVERLAY_OUTSIDE)];
    c[usize::from(OVERLAY_PICKED - 1)] = [255, 170, 20, 255]; // amber
    c[usize::from(OVERLAY_FOUND - 1)] = [190, 230, 240, 255]; // pale
    c[usize::from(OVERLAY_CLUMP - 1)] = [196, 110, 255, 255]; // violet
    c[usize::from(OVERLAY_REJECTED - 1)] = [120, 120, 130, 200]; // grey
    c[usize::from(OVERLAY_SELECTED - 1)] = [255, 255, 255, 255]; // white
    c[usize::from(OVERLAY_OUTSIDE - 1)] = [235, 60, 60, 255]; // red: left out by the surface rule
    c
}

/// One object as far as drawing needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub bbox: VoxelBox,
    pub value: u8,
    pub voxels: u64,
    /// Centre in voxels (the centre of voxel `i` is at `i + 0.5`).
    centre: [f64; 3],
    /// Half axes, in voxels, of the ball with the same volume.
    half: [f64; 3],
}

/// What makes a drawn object different from another one: if this is the same, the object does
/// not have to be drawn again.
pub type Signature = ([u32; 3], [u32; 3], u8, u64);

impl Item {
    pub fn new(o: &ObjectRecord, value: u8, spacing_um: [f64; 3]) -> Self {
        // Half axis along x, y or z, in voxels = radius of the ball with the object's volume
        // (half its equivalent diameter) / voxel edge along that axis. Example: diameter 40 um
        // and voxels of 2 x 2 x 4 um give half axes of 10, 10 and 5 voxels.
        let half = std::array::from_fn(|a| (o.equiv_diameter_um / 2.0 / spacing_um[a].max(1e-9)).max(0.5));
        Self { bbox: o.bbox, value, voxels: o.voxels, centre: o.centroid_vox, half }
    }

    pub fn signature(&self) -> Signature {
        (self.bbox.origin, self.bbox.size, self.value, self.voxels)
    }

    /// How far a voxel is from the centre, in units of the object's own radius: 0 at the
    /// centre, 1 on the surface of the ball of the same volume.
    fn distance2(&self, voxel: [u32; 3]) -> f64 {
        // d^2 = sum over x, y, z of ((voxel centre - object centre) / half axis)^2
        // (Pythagoras, each axis measured in half axes). Example: a voxel 5 voxels right of
        // the centre of a ball of radius 10 voxels has d^2 = (5 / 10)^2 = 0.25.
        (0..3).map(|a| ((f64::from(voxel[a]) + 0.5 - self.centre[a]) / self.half[a]).powi(2)).sum()
    }
}

/// Call `f` with every voxel of a box.
fn each_voxel(b: VoxelBox, mut f: impl FnMut([u32; 3])) {
    if b.is_empty() {
        return;
    }
    let end = b.end();
    for z in b.origin[2]..end[2] {
        for y in b.origin[1]..end[1] {
            for x in b.origin[0]..end[0] {
                f([x, y, z]);
            }
        }
    }
}

/// Place of a volume voxel in the block that covers `region`.
fn place(out: &BlockU8, region: VoxelBox, v: [u32; 3]) -> usize {
    out.index(v[0] - region.origin[0], v[1] - region.origin[1], v[2] - region.origin[2])
}

/// The overlay of `region` from the labels of that box: every voxel of the particle class
/// (label value `particle`) that lies in the box of an object gets the value of that object.
/// Where the boxes of several objects meet (touching particles), the object whose centre is
/// nearest in units of its own radius wins.
pub fn paint_labels(region: VoxelBox, labels: &BlockU8, particle: u8, items: &[Item]) -> BlockU8 {
    let mut out: BlockU8 = Block::new(region.size);
    let mut best = vec![f32::INFINITY; out.data.len()];
    for item in items {
        each_voxel(item.bbox.intersect(&region), |v| {
            let i = place(&out, region, v);
            if labels.data[i] == particle {
                let d = item.distance2(v) as f32;
                if d < best[i] {
                    best[i] = d;
                    out.data[i] = item.value;
                }
            }
        });
    }
    out
}

/// The overlay of `region` when there are no masks: each object as the ball (flattened by the
/// voxel shape) of its volume around its centre, cut to its box.
pub fn paint_balls(region: VoxelBox, items: &[Item]) -> BlockU8 {
    let mut out: BlockU8 = Block::new(region.size);
    for item in items {
        each_voxel(item.bbox.intersect(&region), |v| {
            // Inside the ball when the distance in units of the radius is at most 1.
            if item.distance2(v) <= 1.0 {
                let i = place(&out, region, v);
                out.data[i] = item.value;
            }
        });
    }
    out
}

/// The overlay of `region` from the picker. `special` holds the objects that are not drawn in
/// the colour of "picked" or "found": their place in the list "picked, then found", and value.
pub fn paint_picker(picker: &Picker, region: VoxelBox, special: &[(usize, u8)]) -> BlockU8 {
    let mut out = picker_overlay(picker, region);
    for &(index, value) in special {
        let Some(r) = picker.picked().iter().chain(picker.found()).nth(index) else { continue };
        each_voxel(r.bbox.intersect(&region), |v| {
            if r.contains(v) {
                let i = place(&out, region, v);
                out.data[i] = value;
            }
        });
    }
    out
}

/// The whole overlay of a label-backed result, read slab by slab. For a thread. `reduce`: the
/// labels come as the overlay takes them, one for each block.
pub fn compose_file(path: &Path, dims: Dims, particle: u8, items: &[Item], reduce: LabelReduction, cancel: &CancelToken) -> Result<Vec<u8>> {
    let mut reader = DenseReader::<u8>::open(path)?;
    if reader.dims() != dims {
        return Err(rvox_core::Error::invalid("the labels of this result have another size than the loaded scan"));
    }
    let slice = dims.x as usize * dims.y as usize;
    let f = reduce.factor.max(1);
    let out = dims.decimated(f);
    let mut all = vec![0u8; out.voxels()];
    // Whole blocks: a slab is a multiple of the factor deep.
    let step = ((SLAB_VOXELS / slice.max(1)).clamp(1, 64) as u32 / f * f).max(f);
    let mut z = 0;
    while z < dims.z {
        cancel.check()?;
        let region = VoxelBox::new([0, 0, z], [dims.x, dims.y, step.min(dims.z - z)]);
        // Slabs without any object are left empty.
        if items.iter().any(|i| !i.bbox.intersect(&region).is_empty()) {
            let block = paint_labels(region, &reader.read_box(region)?, particle, items);
            let data = if f == 1 { block.data } else { reduce.apply(region, &block.data).1 };
            let at = (z / f) as usize * out.slice_len();
            all[at..at + data.len()].copy_from_slice(&data);
        }
        z += region.size[2];
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(origin: [u32; 3], size: [u32; 3], centre: [f64; 3], diameter: f64) -> ObjectRecord {
        ObjectRecord {
            id: 1,
            class: "particle".into(),
            state: rvox_core::ObjectState::Found,
            voxels: 8,
            volume_um3: 8.0,
            bbox: VoxelBox::new(origin, size),
            centroid_vox: centre,
            centroid_um: centre,
            equiv_diameter_um: diameter,
            sphericity: 1.0,
            elongation: 1.0,
            mean: 1.0,
            min: 1,
            max: 1,
            confidence: 1.0,
            count: 1,
            region: String::new(),
            border: rvox_core::BorderNote::Inside,
        }
    }

    #[test]
    fn labels_are_split_between_touching_objects() {
        // A row of 8 particle voxels, two objects whose boxes overlap in the middle.
        let region = VoxelBox::new([0, 0, 0], [8, 1, 1]);
        let labels = Block { size: region.size, data: vec![2u8, 2, 2, 2, 2, 2, 0, 2] };
        let a = Item::new(&record([0, 0, 0], [5, 1, 1], [2.0, 0.5, 0.5], 4.0), 1, [1.0; 3]);
        let b = Item::new(&record([3, 0, 0], [5, 1, 1], [6.0, 0.5, 0.5], 4.0), 2, [1.0; 3]);
        assert_eq!(paint_labels(region, &labels, 2, &[a, b]).data, [1, 1, 1, 1, 2, 2, 0, 2]);
    }

    #[test]
    fn a_ball_is_cut_to_the_box() {
        let region = VoxelBox::new([0, 0, 0], [6, 1, 1]);
        let a = Item::new(&record([1, 0, 0], [4, 1, 1], [3.0, 0.5, 0.5], 2.0), 3, [1.0; 3]);
        // Radius 1 around 3.0: voxel centres 2.5 and 3.5.
        assert_eq!(paint_balls(region, &[a]).data, [0, 0, 3, 3, 0, 0]);
    }

    #[test]
    fn every_value_has_a_colour() {
        let c = colors();
        assert_eq!(c.len(), 6);
        assert!(c.iter().all(|c| c[3] > 0));
    }
}
