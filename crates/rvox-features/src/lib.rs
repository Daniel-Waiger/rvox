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
//! Channel order: the features in the order of the [`FeatureSet`](rvox_core::FeatureSet)
//! list; inside one feature the eigenvalues, largest first.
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
mod sample;
#[cfg(test)]
mod tests;

pub use block::{extract_block, tile_input};
pub use compute::{MAX_SIGMA, compute_features, compute_region};
pub use eigen::{eigenvalues_sym2, eigenvalues_sym3};
pub use filter::gaussian_kernel;
pub use sample::sample_features;
