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
//! let mask = keep_near(&mask, &body, spacing, 100.0, &cancel)?;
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
//! ## API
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

mod components;
mod csv;
mod distance;
mod measure;
mod rules;
mod split;

pub use components::{Connectivity, label_components};
pub use csv::{load_objects_csv, objects_from_csv, objects_to_csv, save_objects_csv};
pub use distance::{distance_transform, keep_near};
pub use measure::measure_objects;
pub use rules::{ObjectRules, RulesOutcome, apply_rules, rules_text};
pub use split::{SplitOptions, split_touching};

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
