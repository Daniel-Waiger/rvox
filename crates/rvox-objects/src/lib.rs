//! # rvox-objects - from a mask of foreground voxels to a table of objects
//!
//! The input is a mask: a [`BlockU8`](rvox_core::BlockU8) in which every non-zero voxel is
//! foreground. The output is one [`ObjectRecord`](rvox_core::ObjectRecord) per object, with
//! its size, shape, position, grey values and a class ("particle", "clump", "elongated",
//! "debris"). The usual use is to count small round particles on the surface of a specimen.
//!
//! ```ignore
//! let cancel = CancelToken::new();
//! let spacing = volume.spacing_um();
//! // 1. drop foreground that is far from the specimen (optional)
//! let mask = keep_near(&mask, &specimen, spacing, 100.0, &cancel)?;
//! // 2. one id per object; touching objects are separated
//! let split = SplitOptions { min_depth_um: 5.0, smooth_vox: 1.0 };
//! let (ids, count) = split_touching(&mask, spacing, &split, &cancel)?;
//! // 3. measure and classify
//! let mut objects = measure_objects(&ids, count, &volume, origin, &cancel)?;
//! let rules = ObjectRules { min_diameter_um: 20.0, max_diameter_um: 40.0, ..Default::default() };
//! let outcome = apply_rules(&mut objects, &rules);
//! // 4. store
//! save_objects_csv(path, &objects)?;
//! let provenance = rules_text(&rules, Some(&split));
//! ```
//!
//! ## Large scans: block by block
//! [`objects_tiled`] does steps 2 and 3 above without the whole mask in memory. The mask comes
//! from a [`MaskSource`] box by box; every object is counted once, also on the borders of the
//! blocks, and `ObjectRecord::border` says how it relates to them.
//!
//! ```
//! use rvox_core::{Block, BlockU8, CancelToken, Dims, Volume};
//! use rvox_objects::{BlockMask, SplitOptions, TilingOptions, objects_tiled, tiling_summary};
//!
//! # fn main() -> rvox_core::Result<()> {
//! let volume = Volume::from_u8(Dims::new(40, 20, 20), [2.0; 3], vec![100; 40 * 20 * 20])?;
//! // One particle of 4 x 4 x 4 voxels on the border between two blocks.
//! let mut mask: BlockU8 = Block::new([40, 20, 20]);
//! for z in 8..12 {
//!     for y in 8..12 {
//!         for x in 14..18 {
//!             mask.set(x, y, z, 1);
//!         }
//!     }
//! }
//! let split = SplitOptions { min_depth_um: 5.0, smooth_vox: 1.0 };
//! let opts = TilingOptions { block: [16; 3], ..TilingOptions::for_object(4.0) };
//! let out = objects_tiled(&mut BlockMask::new(&mask), &volume, Some(&split), &opts, &CancelToken::new(), None)?;
//! assert_eq!((out.blocks, out.objects.len(), out.objects[0].voxels), (12, 1, 64));
//! assert_eq!(tiling_summary(&out), "1 object near block borders, 0 processed again, 0 pieces of too large objects");
//! # Ok(())
//! # }
//! ```
//!
//! For a mask in a file, use [`FnMask`] with a function that reads one box. Then measure,
//! classify ([`apply_rules`]) and store as above.
//!
//! ## API
//! * [`objects_tiled_runs`] - the same with the voxels of every object, for an id volume.
//! * [`objects_tiled`] - the same objects block by block, with [`TilingOptions`],
//!   [`MaskSource`] ([`BlockMask`], [`FnMask`]), [`TiledOutcome`] and [`tiling_summary`].
//! * [`remove_small_objects`] / [`fill_holes`] - clean-up of a bit mask of a whole scan.
//! * [`SpeckIndex`] - reuse the components of an unchanged whole-scan mask across cutoffs.
//! * [`label_components`] - connected components ([`Connectivity::Six`] or `TwentySix`).
//! * [`split_touching`] - components, with touching objects cut apart at their necks.
//! * [`measure_objects`] - one record per id: volume, diameter, shape, centre, grey values.
//! * [`apply_rules`] - class, count, confidence and review state from [`ObjectRules`].
//! * [`distance_transform`] - exact distance of every foreground voxel to the background.
//! * [`keep_near`] - keep only the foreground close to a second mask (the specimen).
//! * [`objects_to_csv`] / [`objects_from_csv`] / [`save_objects_csv`] / [`load_objects_csv`].
//! * [`rules_text`] - the rules as stable text for provenance.
//!
//! ## Ids
//! Id 0 is background. Objects are numbered 1, 2, 3, ... in the order in which a scan of the
//! block (x fastest, then y, then z) meets the first voxel of each object.
//!
//! ## Determinism and speed
//! Results do not depend on the number of threads. Component labelling works on runs of
//! foreground voxels, so empty space costs little.

mod bitmask;
mod components;
mod csv;
mod distance;
mod measure;
mod rules;
mod split;
mod tiled;

pub use bitmask::{SpeckIndex, SpeckStats, fill_holes, remove_small_objects, remove_small_objects_with_stats};
pub use components::{Connectivity, label_components};
pub use csv::{load_objects_csv, objects_from_csv, objects_to_csv, objects_to_csv_with, save_objects_csv};
pub use distance::{distance_transform, keep_near};
pub use measure::measure_objects;
pub use rules::{ObjectRules, RulesOutcome, apply_rules, rules_text};
pub use split::{SplitOptions, split_touching};
pub use tiled::{BlockMask, FnMask, MaskSource, Runs, TiledOutcome, TilingOptions, objects_tiled, objects_tiled_runs, tiling_summary};

use rvox_core::{Block, Error, Result};

/// Number of voxels of a block, after a check that the data has exactly that length.
pub(crate) fn check_block<T>(block: &Block<T>, what: &str) -> Result<usize> {
    let [x, y, z] = block.size;
    let n = (x as usize).checked_mul(y as usize).and_then(|v| v.checked_mul(z as usize));
    match n {
        Some(n) if n == block.data.len() => Ok(n),
        _ => Err(Error::invalid(format!("{what}: {} values given for size {:?}", block.data.len(), block.size))),
    }
}

/// Voxel sizes must be positive finite numbers.
pub(crate) fn check_spacing(spacing_um: [f64; 3]) -> Result<()> {
    if spacing_um.iter().all(|s| s.is_finite() && *s > 0.0) {
        Ok(())
    } else {
        Err(Error::invalid(format!("voxel spacing must be positive and finite, got {spacing_um:?}")))
    }
}

/// Root of `i` in a union-find forest, with path compression.
pub(crate) fn find(parent: &mut [u32], i: u32) -> u32 {
    let mut root = i;
    while parent[root as usize] != root {
        root = parent[root as usize];
    }
    let mut cur = i;
    while parent[cur as usize] != root {
        let next = parent[cur as usize];
        parent[cur as usize] = root;
        cur = next;
    }
    root
}

#[cfg(test)]
pub(crate) mod testutil {
    use rvox_core::BlockU8;

    /// Set every voxel whose centre index lies within `r` voxels of `c`.
    pub fn ball(mask: &mut BlockU8, c: [f64; 3], r: f64) {
        for z in 0..mask.size[2] {
            for y in 0..mask.size[1] {
                for x in 0..mask.size[0] {
                    let d2 = (x as f64 - c[0]).powi(2) + (y as f64 - c[1]).powi(2) + (z as f64 - c[2]).powi(2);
                    if d2 <= r * r {
                        mask.set(x, y, z, 1);
                    }
                }
            }
        }
    }

    /// Set the box of `size` voxels whose lowest corner is `o`.
    pub fn cuboid(mask: &mut BlockU8, o: [u32; 3], size: [u32; 3]) {
        for z in o[2]..o[2] + size[2] {
            for y in o[1]..o[1] + size[1] {
                for x in o[0]..o[0] + size[0] {
                    mask.set(x, y, z, 1);
                }
            }
        }
    }
}
