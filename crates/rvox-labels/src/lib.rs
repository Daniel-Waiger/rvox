//! # rvox-labels — storage and editing of voxel labels
//!
//! Two jobs, two types:
//!
//! * [`LabelVolume`]: the sparse brush strokes a user paints as training labels. Memory
//!   is used only where something was painted (cubes of 32^3 voxels). It has undo and
//!   redo, and it is saved as one small file.
//! * [`DenseWriter`] / [`DenseReader`]: a file with a value for EVERY voxel of a volume
//!   (`u8` class labels or `u32` object ids), written and read tile by tile, so the
//!   dense volume is never held in memory.
//!
//! ## Labels
//! A label is a `u8`: [`rvox_core::LABEL_NONE`] (0) = no label, `k` = class index `k - 1`.
//! Painting with label 0 erases.
//!
//! ## Coordinates
//! Voxel `i` covers `[i, i+1)` on its axis, so its centre is `i + 0.5`. All painting
//! coordinates use this rule. Slices use the orientation of
//! `rvox_proc::slice_to_frame` (the same as in `rvox-measure`, `model.rs`):
//!
//! | [`SliceAxis`] | plane | u | v | slice index |
//! |---|---|---|---|---|
//! | `Z` | xy | x | y | z |
//! | `Y` | xz | x | z | y |
//! | `X` | yz | y | z | x |
//!
//! ## Usage
//! ```no_run
//! use rvox_core::Dims;
//! use rvox_labels::{LabelVolume, SliceAxis};
//!
//! let mut labels = LabelVolume::new(Dims::new(512, 512, 200));
//! // One mouse drag = one undo step.
//! labels.begin_stroke();
//! labels.paint_stroke(SliceAxis::Z, 100, &[[10.0, 10.0], [40.0, 25.0]], 5.0, 1);
//! labels.end_stroke();
//! let overlay = labels.slice(SliceAxis::Z, 100); // size [512, 512, 1]
//! let training = labels.sample(20_000, 7);       // (position, class index)
//! labels.undo();
//! labels.save("labels.rvl".as_ref())?;
//! # let _ = (overlay, training);
//! # Ok::<(), rvox_core::Error>(())
//! ```

mod dense;
mod fileio;
mod history;
mod paint;
mod sparse_file;
mod volume;

pub use dense::{DenseReader, DenseWriter, LabelValue, MAX_READ_VOXELS};
pub use paint::MAX_BRUSH_RADIUS;
pub use volume::{CHUNK_EDGE, LabelVolume, SliceAxis};
