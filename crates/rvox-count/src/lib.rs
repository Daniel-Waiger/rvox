//! # rvox-count: the objects of one scan
//!
//! This is the engine behind the screen "Count particles in 3D". It has no interface code.
//! There are three ways to get the objects:
//!
//! * **From a classifier.** [`count_from_labels`] reads the label file that a classifier
//!   wrote (class index + 1 per voxel), turns the voxels of the particle class into objects
//!   block by block, applies the size and shape rules and gives an [`ObjectTable`].
//! * **From a mask.** [`count_from_mask`] does the same for a bit mask, for example that of a
//!   threshold rule.
//! * **By picking.** A [`Picker`] selects objects in the 3-D view: a click takes one object,
//!   a brush stroke every object under it, and "find all like these" searches the rest.
//!   [`Picker::to_objects`] measures them.
//!
//! The [`ObjectTable`] holds the review state and keeps the count up to date.
//! [`save_result`] stores it in the analysis project, [`load_result`] reads it back.
//!
//! ```ignore
//! let settings = CountSettings { specimen_class: Some(0), ..CountSettings::for_object(25.0, 2.5, 1) };
//! let mut out = count_from_labels(&labels_file, &volume, &settings, &cancel, Some(&progress))?;
//! for id in out.table.review_queue() {
//!     out.table.set_state(id, ObjectState::Accepted);
//! }
//! println!("{} particles", out.table.summary().total);
//! ```
//!
//! ## Picked objects and the rules
//! An object that the user picked is an object: it counts as a particle even when the size
//! or shape rules would call it debris or elongated. The rules still say when it is a clump
//! and how many particles the clump stands for.
//!
//! ## Determinism
//! No result depends on the number of threads or on the tiling of the object step.

mod count;
mod draft;
mod pick;
pub mod recipe;
mod settings;
mod store;
mod table;

pub use count::{CountResult, count_from_labels, count_from_mask, object_voxels, region_runs, write_mask_labels};
pub use rvox_objects::Runs;
pub use rvox_project::ResultLabels;
pub use draft::{ClassifiedDraft, CountLimits, DRAFT_VERSION, Draft, PickDraft, RegionDraft, TableDraft};
pub use pick::{Picker, picker_overlay};
pub use settings::{CountSettings, ShellSide};
pub use store::{Method, load_result, publish_result_in_mask, save_result, save_result_in_mask};
pub use table::ObjectTable;

/// Value of an overlay voxel: an object that the user picked. 0 = nothing.
pub const OVERLAY_PICKED: u8 = 1;
/// An object that the search for similar objects found.
pub const OVERLAY_FOUND: u8 = 2;
/// An object that the rules call a clump.
pub const OVERLAY_CLUMP: u8 = 3;
/// An object that does not count.
pub const OVERLAY_REJECTED: u8 = 4;
/// The object that is selected in the table.
pub const OVERLAY_SELECTED: u8 = 5;
/// An object that the shell rule leaves out: it is not in the table.
pub const OVERLAY_OUTSIDE: u8 = 6;
