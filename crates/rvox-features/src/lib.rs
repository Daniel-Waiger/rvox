//! # rvox-features - image features on the CPU
//!
//! A voxel classifier does not look at one grey value only. It looks at several numbers
//! ("features") that describe the surroundings of each voxel: the smoothed grey value,
//! how strong an edge is there, whether it sits in a blob, on a ridge or on a plate, and
//! how textured the neighbourhood is. This crate computes those numbers on the CPU. It is
//! also the reference that the GPU implementation is checked against.
//!
//! The exact numeric definitions are in the module documentation of
//! [`rvox_core::analysis`] ("Feature definitions").
//!
//! ## Usage
//! * A whole region: [`compute_region`] gives one block per channel.
//! * Tile by tile: [`tile_input`] (core box plus halo), then [`compute_features`]. The
//!   result does not depend on how a region is cut into tiles.
//! * Training rows for single labelled voxels: [`sample_features`]. Its values are
//!   bit-identical to those of [`compute_region`] at the same voxels.
//! * Building blocks: [`extract_block`], [`gaussian_kernel`], [`eigenvalues_sym2`],
//!   [`eigenvalues_sym3`].
//!
//! ## Raw tiles for the GPU
//! [`tile_input_raw`] (and [`extract_raw_block`]) give a [`RawBlock`]: the same voxels as
//! [`tile_input`], but in the bit depth of the scan and not yet normalised. Use it for every
//! tile of a scan that goes to the GPU (`rvox-features-gpu`, `compute_raw`): it takes 1 byte
//! per voxel (8-bit scans) or 2 bytes (16-bit scans) instead of the 4 bytes of a float block,
//! so a quarter or half of the data is copied and sent. The float blocks stay for the CPU
//! path and for data that is already float. [`normalise`] turns a raw block into exactly the
//! float block.
//!
//! Channel order: the features in the order of the [`FeatureSet`](rvox_core::FeatureSet)
//! list; inside one feature the eigenvalues, largest first.
//!
//! A set of version 1 computes scales above 4 voxels on a reduced copy of the volume
//! ([`reduced`]): use [`compute_region`] (or [`tile_levels`] for the graphics card) for it;
//! [`compute_features`] takes a full-volume block only and refuses such a set.
//!
//! ## Limits
//! A sigma must be finite, greater than 0 and at most [`MAX_SIGMA`] voxels. Values that
//! are not numbers (NaN) in a hand-made input block spread to the results around them.
//!
//! ```
//! use rvox_core::{CancelToken, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow};
//! use rvox_core::{Neighbourhood, VoxelBox};
//!
//! let volume = rvox_core::phantom::cube(16);
//! let set = FeatureSet {
//!     version: rvox_core::FEATURE_VERSION,
//!     neighbourhood: Neighbourhood::Volume3D,
//!     features: vec![FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.0 }],
//! };
//! let region = VoxelBox::new([4, 4, 4], [8, 8, 8]);
//! let channels = rvox_features::compute_region(&volume, region, &set, IntensityWindow::default(), &CancelToken::new())?;
//! assert_eq!(channels.len(), 1);
//! assert_eq!(channels[0].size, [8, 8, 8]);
//! # Ok::<(), rvox_core::Error>(())
//! ```

mod block;
mod compute;
mod eigen;
mod filter;
pub mod reduced;
mod sample;
#[cfg(test)]
mod tests;

pub use block::{RawBlock, extract_block, extract_raw_block, normalise, tile_input, tile_input_raw};
pub use compute::{MAX_SIGMA, compute_features, compute_region};
pub use eigen::{eigenvalues_sym2, eigenvalues_sym3};
pub use filter::gaussian_kernel;
pub use reduced::{Level, ReducedInput, TileLevels, largest_input, levels, tile_levels};
pub use sample::sample_features;
