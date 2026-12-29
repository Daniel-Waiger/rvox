//! From a label file to counted objects.

use crate::{CountSettings, ObjectTable, ShellSide};
use rvox_pick::Region;
use rvox_core::{
    BitMask, Block, BlockU8, BorderNote, CancelToken, Dims, Error, ObjectRecord, Progress, Result, Volume, VoxelBox,
};
use rvox_labels::{DenseReader, DenseWriter};
use rvox_objects::{Connectivity, FnMask, Runs, keep_near, label_components, objects_tiled, objects_tiled_runs, tiling_summary};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// Objects whose boxes start in the same cube of this edge are tested for the shell rule
/// together, so the label file is read once for all of them.
const GROUP_EDGE: u32 = 64;
/// Edge of the tiles of [`write_mask_labels`].
const LABEL_TILE: u32 = 128;
/// Voxels of one slab read for the surface area (the slab has at least one slice).
const SLAB_VOXELS: usize = 32 * 1024 * 1024;

/// What [`count_from_labels`] gives.
#[derive(Clone, Debug, PartialEq)]
pub struct CountResult {
    pub table: ObjectTable,
    /// One line about the block borders, for example "3 objects near block borders, 0
    /// processed again, 0 pieces of too large objects".
    pub tiling_line: String,
    /// The objects that the shell rule left out, to show them. They are not in the table; their
    /// ids follow those of the table.
    pub dropped: Vec<ObjectRecord>,
}

/// From a label file (class index + 1 per voxel) to counted objects.
///
/// The voxels of the particle class become objects, block by block ([`objects_tiled`]); the
/// rules class them; the summary counts them. With a specimen class the surface area of the
/// specimen is measured too, and with `shell_um` also the shell rule applies:
///
/// **Shell rule.** An object is NEAR the specimen when at least one of its voxels is within
/// `shell_um` of a specimen voxel (voxel centre to voxel centre, so a voxel next to the
/// specimen is one voxel size away; an object inside the specimen is near). With
/// [`ShellSide::Near`] the near objects are kept, with [`ShellSide::Away`] the others. A kept
/// object is kept whole; a dropped object is not listed in the table but in
/// [`CountResult::dropped`]. The rule is decided object by object after the object step, from the object's box grown by the
/// shell width. Two things follow from that: particles that touch each other are judged by
/// all their voxels inside the box, and a piece of a too large object is kept when any
/// particle voxel in its box is near the specimen.
///
/// The table's method is "classifier"; [`save_result`](crate::save_result) writes the name
/// and version. `progress` counts the blocks of the object step.
pub fn count_from_labels(
    labels: &Path,
    volume: &Volume,
    settings: &CountSettings,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<CountResult> {
    settings.check()?;
    cancel.check()?;
    let mut reader = DenseReader::<u8>::open(labels)?;
    let dims = volume.dims();
    if reader.dims() != dims {
        return Err(Error::invalid(format!(
            "{}: the labels have the size {:?}, the scan {dims:?}",
            labels.display(),
            reader.dims()
        )));
    }
    let spacing = volume.spacing_um();
    let particle = settings.particle_class + 1;
    let surface = match settings.specimen_class {
        Some(c) => Some(specimen_area_mm2(&mut reader, spacing, c + 1, cancel)?),
        None => None,
    };

    let mut outcome = {
        let mut mask = FnMask::new(dims, |b: VoxelBox| {
            let mut block = reader.read_box(b)?;
            block.data.iter_mut().for_each(|v| *v = u8::from(*v == particle));
            Ok(block)
        });
        objects_tiled(&mut mask, volume, settings.split.as_ref(), &settings.tiling, cancel, progress)?
    };

    let mut dropped = Vec::new();
    if let (Some(specimen), Some(shell)) = (settings.specimen_class, settings.shell_um) {
        let near = near_specimen(&mut reader, spacing, settings, (specimen + 1, shell), &outcome.objects, cancel)?;
        let wanted = settings.shell_side == ShellSide::Near;
        let all = std::mem::take(&mut outcome.objects);
        for (o, near) in all.into_iter().zip(near) {
            if near == wanted { outcome.objects.push(o) } else { dropped.push(o) }
        }
        for (o, id) in outcome.objects.iter_mut().chain(&mut dropped).zip(1..) {
            o.id = id;
        }
        // The line about the block borders speaks about the listed objects only.
        let count = |n: BorderNote| outcome.objects.iter().filter(|o| o.border == n).count() as u32;
        (outcome.near_border, outcome.reprocessed, outcome.pieces) =
            (count(BorderNote::NearBorder), count(BorderNote::Reprocessed), count(BorderNote::Piece));
    }

    let tiling_line = tiling_summary(&outcome);
    let mut table = ObjectTable::new(outcome.objects, &settings.rules, "classifier");
    table.set_surface_mm2(surface);
    cancel.check()?;
    Ok(CountResult { table, tiling_line, dropped })
}

/// [`count_from_labels`] for a bit mask, for example that of a threshold rule: its set voxels
/// become objects with the same object step, splitting and rules, and the table is used in the
/// same way. The mask is read box by box, so it needs no byte per voxel.
///
/// A mask has no classes: `settings.particle_class` is not read, there is no surface area and no
/// shell rule, and settings with a `specimen_class` or a `shell_um` are refused. The method of
/// the table is "threshold".
pub fn count_from_mask(
    mask: &BitMask,
    volume: &Volume,
    settings: &CountSettings,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<CountResult> {
    settings.check()?;
    cancel.check()?;
    if settings.specimen_class.is_some() || settings.shell_um.is_some() {
        return Err(Error::invalid("a count from a mask has no specimen class and no surface rule"));
    }
    let outcome = {
        let mut source = FnMask::new(mask.dims(), |b: VoxelBox| mask.block_u8(b));
        objects_tiled(&mut source, volume, settings.split.as_ref(), &settings.tiling, cancel, progress)?
    };
    let tiling_line = tiling_summary(&outcome);
    let table = ObjectTable::new(outcome.objects, &settings.rules, "threshold");
    cancel.check()?;
    Ok(CountResult { table, tiling_line, dropped: Vec::new() })
}

/// Write the voxels of a mask into a label file with the value 1, so that a count from a mask has
/// its voxels on the disk like that of a classifier: for the pictures, the export of the objects
/// and a stored result. Parts without a set voxel are left out of the file (they read as 0).
/// `progress` counts the tiles.
pub fn write_mask_labels(mask: &BitMask, path: &Path, cancel: &CancelToken, progress: Option<&Progress>) -> Result<()> {
    let tiles = VoxelBox::tiles(mask.dims(), [LABEL_TILE; 3]);
    if let Some(p) = progress {
        p.set_done(0);
        p.set_total(tiles.len() as u64);
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16);
    let mut writer = DenseWriter::<u8>::create(path, mask.dims())?;
    for group in tiles.chunks(threads) {
        cancel.check()?;
        // Unpacking the bits is the slow part: one thread for each tile of a group.
        let blocks: Vec<Option<Result<BlockU8>>> = std::thread::scope(|s| {
            let running: Vec<_> = group.iter().map(|&t| s.spawn(move || mask.any_in(t).then(|| mask.block_u8(t)))).collect();
            running.into_iter().map(|r| r.join().unwrap_or_else(|_| Some(Err(Error::other("a thread stopped"))))).collect()
        });
        for (&tile, block) in group.iter().zip(blocks) {
            if let Some(block) = block {
                writer.write_tile(tile, &block?)?;
            }
            if let Some(p) = progress {
                p.add(1);
            }
        }
    }
    writer.finish()?;
    Ok(())
}

/// The voxels of the objects of a table that was counted from `labels`, for an id volume:
/// entry `i` belongs to `objects[i]`. The object step runs again with `settings` (class, split
/// and tiling must be those of the count; the surface rule does not matter, its objects are not
/// in the table). Error when an object of the table is not found again: the table then belongs
/// to other classes or settings. `progress` counts the blocks.
pub fn object_voxels(
    labels: &Path,
    volume: &Volume,
    settings: &CountSettings,
    objects: &[ObjectRecord],
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<Vec<Runs>> {
    settings.check()?;
    let mut reader = DenseReader::<u8>::open(labels)?;
    let dims = volume.dims();
    if reader.dims() != dims {
        return Err(Error::invalid(format!("{}: the labels have the size {:?}, the scan {dims:?}", labels.display(), reader.dims())));
    }
    let particle = settings.particle_class + 1;
    let (outcome, mut runs) = {
        let mut mask = FnMask::new(dims, |b: VoxelBox| {
            let mut block = reader.read_box(b)?;
            block.data.iter_mut().for_each(|v| *v = u8::from(*v == particle));
            Ok(block)
        });
        objects_tiled_runs(&mut mask, volume, settings.split.as_ref(), &settings.tiling, cancel, progress)?
    };
    // An object is the same when its box, its number of voxels and its centre are.
    let mut found: HashMap<([u32; 3], [u32; 3], u64), Vec<usize>> = HashMap::new();
    for (i, o) in outcome.objects.iter().enumerate() {
        found.entry((o.bbox.origin, o.bbox.size, o.voxels)).or_default().push(i);
    }
    objects
        .iter()
        .map(|o| {
            let same_centre = |&i: &usize| {
                let c = outcome.objects[i].centroid_vox;
                (0..3).all(|a| (c[a] - o.centroid_vox[a]).abs() < 1e-6)
            };
            let list = found.get_mut(&(o.bbox.origin, o.bbox.size, o.voxels));
            let i = list.and_then(|l| l.iter().position(same_centre).map(|at| l.swap_remove(at)));
            i.map(|i| std::mem::take(&mut runs[i])).ok_or_else(|| {
                Error::invalid("the objects of this count do not fit its classes and settings any more: count again")
            })
        })
        .collect()
}

/// The voxels of a picked or found region, as runs in volume voxels.
pub fn region_runs(region: &Region) -> Runs {
    let [nx, ny, _] = region.mask.size.map(|s| (s as usize).max(1));
    let [ox, oy, oz] = region.bbox.origin;
    let mut runs = Runs::new();
    for (row, line) in region.mask.data.chunks(nx).enumerate() {
        let (y, z) = (oy + (row % ny) as u32, oz + (row / ny) as u32);
        let mut x = 0;
        while x < line.len() {
            if line[x] == 0 {
                x += 1;
                continue;
            }
            let from = x;
            while x < line.len() && line[x] != 0 {
                x += 1;
            }
            runs.push([z, y, ox + from as u32, ox + x as u32]);
        }
    }
    runs
}

/// Surface area of the specimen (label value `value`) in square millimetres. The label file
/// is read slab by slab; the last slice of a slab is kept for the faces to the next one.
fn specimen_area_mm2(reader: &mut DenseReader<u8>, spacing: [f64; 3], value: u8, cancel: &CancelToken) -> Result<f64> {
    let Dims { x: nx, y: ny, z: nz } = reader.dims();
    let (row, slice) = (nx as usize, nx as usize * ny as usize);
    let slab = (SLAB_VOXELS / slice.max(1)).clamp(1, 32) as u32;
    // Faces between a specimen voxel and a voxel that is not specimen, by the direction
    // that they look in (x, y, z). The border of the volume has no faces.
    let mut faces = [0u64; 3];
    let mut previous: Vec<u8> = Vec::new();
    let mut z = 0;
    while z < nz {
        cancel.check()?;
        let size = [nx, ny, slab.min(nz - z)];
        let block = reader.read_box(VoxelBox::new([0, 0, z], size))?;
        for s in block.data.chunks(slice) {
            for line in s.chunks(row) {
                faces[0] += line.windows(2).filter(|w| (w[0] == value) != (w[1] == value)).count() as u64;
            }
            faces[1] += s.iter().zip(&s[row..]).filter(|&(&a, &b)| (a == value) != (b == value)).count() as u64;
            if !previous.is_empty() {
                faces[2] += s.iter().zip(&previous).filter(|&(&a, &b)| (a == value) != (b == value)).count() as u64;
            }
            previous.clear();
            previous.extend_from_slice(s);
        }
        z += size[2];
    }
    // Surface area A = (faces_x * sy*sz + faces_y * sx*sz + faces_z * sx*sy) / 1.5, in um^2.
    // faces_x is the number of faces that look along x, each with the area sy*sz (sx, sy, sz
    // = voxel edge lengths). Why divide by 1.5: the faces only point along the three axes,
    // so a round surface becomes a staircase. On a digital ball of radius R the faces add up
    // to about 6 pi R^2, while the true area is 4 pi R^2: 1.5 times less. This is the same
    // estimate as rvox-objects uses for the objects. It is right on average for round
    // shapes; a flat face that lies along the axes comes out 1.5 times too small.
    // 1 mm^2 = 1 000 000 um^2. Example: 60 000 faces of 2.5 um x 2.5 um give
    // 60 000 * 6.25 / 1.5 = 250 000 um^2 = 0.25 mm^2.
    let face_area = [spacing[1] * spacing[2], spacing[0] * spacing[2], spacing[0] * spacing[1]];
    Ok((0..3).map(|a| faces[a] as f64 * face_area[a]).sum::<f64>() / 1.5 / 1e6)
}

/// For every object: has it a voxel within the shell? `shell` = (label value of the
/// specimen, distance in um).
fn near_specimen(
    reader: &mut DenseReader<u8>,
    spacing: [f64; 3],
    settings: &CountSettings,
    shell: (u8, f64),
    objects: &[ObjectRecord],
    cancel: &CancelToken,
) -> Result<Vec<bool>> {
    let (specimen, distance) = shell;
    let dims = reader.dims();
    let particle = settings.particle_class + 1;
    let connectivity = if settings.split.is_some() { Connectivity::TwentySix } else { settings.tiling.connectivity };
    // How many voxels the shell reaches along each axis: ceil(distance / voxel edge). A
    // specimen voxel within the distance of an object voxel is not farther than that along
    // any axis. Example: shell 30 um, voxels of 2.5 um: 12 voxels.
    let reach: [u32; 3] = std::array::from_fn(|a| (distance / spacing[a]).ceil() as u32);

    // Objects close to each other share one read. A large object is read alone.
    let mut groups: BTreeMap<(u32, [u32; 3]), Vec<usize>> = BTreeMap::new();
    for (i, o) in objects.iter().enumerate() {
        let large = o.bbox.size.iter().any(|&s| s > GROUP_EDGE);
        let key = if large { (o.id, [0; 3]) } else { (0, o.bbox.origin.map(|v| v / GROUP_EDGE)) };
        groups.entry(key).or_default().push(i);
    }

    let mut keep = vec![false; objects.len()];
    for members in groups.values() {
        cancel.check()?;
        let mut low = [u32::MAX; 3];
        let mut high = [0u32; 3];
        for &i in members {
            let b = objects[i].bbox.expanded(reach, dims);
            for a in 0..3 {
                low[a] = low[a].min(b.origin[a]);
                high[a] = high[a].max(b.end()[a]);
            }
        }
        let group = VoxelBox::new(low, std::array::from_fn(|a| high[a] - low[a]));
        let block = reader.read_box(group)?;
        let mask_of =
            |value: u8| Block { size: block.size, data: block.data.iter().map(|&v| u8::from(v == value)).collect() };
        let particles: BlockU8 = mask_of(particle);
        // The particle voxels that are within the shell.
        let near = keep_near(&particles, &mask_of(specimen), spacing, distance, cancel)?;
        for &i in members {
            cancel.check()?;
            keep[i] = object_is_near(&objects[i], &particles, &near, group, connectivity, cancel)?;
        }
    }
    Ok(keep)
}

/// Has the object a voxel that is set in `near`? `particles` and `near` cover the box
/// `frame` of the volume.
fn object_is_near(
    object: &ObjectRecord,
    particles: &BlockU8,
    near: &BlockU8,
    frame: VoxelBox,
    connectivity: Connectivity,
    cancel: &CancelToken,
) -> Result<bool> {
    let b = object.bbox;
    let start: [u32; 3] = std::array::from_fn(|a| b.origin[a] - frame.origin[a]);
    let crop = |from: &BlockU8| {
        let mut data = Vec::with_capacity(b.voxels());
        for z in 0..b.size[2] {
            for y in 0..b.size[1] {
                let i = from.index(start[0], start[1] + y, start[2] + z);
                data.extend_from_slice(&from.data[i..i + b.size[0] as usize]);
            }
        }
        Block { size: b.size, data }
    };
    let near = crop(near);
    if !near.data.iter().any(|&v| v != 0) {
        return Ok(false);
    }
    if object.border == BorderNote::Piece {
        return Ok(true);
    }
    // The box of an object can hold parts of its neighbours. The object is the connected
    // group of particle voxels that reaches all six faces of the box and has at least as
    // many voxels as the object (more when it touches another one inside the box).
    let (ids, count) = label_components(&crop(particles), connectivity, cancel)?;
    let n = count as usize + 1;
    let (mut size, mut low, mut high) = (vec![0u64; n], vec![[u32::MAX; 3]; n], vec![[0u32; 3]; n]);
    for (i, &id) in ids.data.iter().enumerate() {
        let id = id as usize;
        let (nx, ny) = (b.size[0] as usize, b.size[1] as usize);
        let p = [(i % nx) as u32, (i / nx % ny) as u32, (i / (nx * ny)) as u32];
        size[id] += 1;
        for a in 0..3 {
            low[id][a] = low[id][a].min(p[a]);
            high[id][a] = high[id][a].max(p[a]);
        }
    }
    let spans = |id: usize| (0..3).all(|a| low[id][a] == 0 && high[id][a] + 1 == b.size[a]);
    let own = (1..n)
        .filter(|&id| spans(id) && size[id] >= object.voxels)
        .min_by_key(|&id| size[id])
        .or_else(|| (1..n).max_by_key(|&id| size[id]));
    Ok(own.is_some_and(|own| ids.data.iter().zip(&near.data).any(|(&id, &v)| id as usize == own && v != 0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_of_a_box_is_the_faces_over_one_and_a_half() {
        let dir = std::env::temp_dir().join(format!("rvox-count-area-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("box.rvseg");
        // A box of 4 x 5 x 40 voxels of value 1, away from the border, in two tiles; the
        // volume is higher than one slab of 32 slices.
        let dims = Dims::new(10, 10, 48);
        let mut writer = rvox_labels::DenseWriter::<u8>::create(&path, dims).unwrap();
        for (z0, nz) in [(0, 20), (20, 28)] {
            let at = VoxelBox::new([0, 0, z0], [10, 10, nz]);
            let mut block: BlockU8 = Block::new(at.size);
            for z in 0..nz {
                for y in 2..7 {
                    for x in 3..7 {
                        block.set(x, y, z, u8::from((4..44).contains(&(z + z0))));
                    }
                }
            }
            writer.write_tile(at, &block).unwrap();
        }
        writer.finish().unwrap();
        let mut reader = DenseReader::<u8>::open(&path).unwrap();
        let area = specimen_area_mm2(&mut reader, [2.0, 3.0, 5.0], 1, &CancelToken::new()).unwrap();
        // Faces: along x 2 * 5 * 40 of 3 x 5 um, along y 2 * 4 * 40 of 2 x 5 um, along z
        // 2 * 4 * 5 of 2 x 3 um.
        let want = (400.0 * 15.0 + 320.0 * 10.0 + 40.0 * 6.0) / 1.5 / 1e6;
        assert!((area - want).abs() < 1e-12, "{area} {want}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
