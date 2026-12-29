//! # rvox-proc - CPU volume processing
//!
//! Rayon-parallel building blocks for histograms, resampling and CPU slice
//! extraction. Everything operates on [`rvox_core::Volume`] (8 or 16 bit,
//! owned or memory-mapped) and returns [`rvox_core::Result`]; nothing panics
//! on bad input.
//!
//! ## Histogram and statistics
//! * [`histogram`] - whole volume, parallel, thread-local bins merged at the end.
//! * [`accumulate_u8`] / [`accumulate_u16`] - slice-level building blocks for
//!   the loader: call per decoded slice with a shared `&mut [u64]` of 256 /
//!   65536 bins (shorter tables are clamped into the last bin, never panic).
//!   Wrap into a [`rvox_core::Histogram`] with `Histogram { voxel, bins }`.
//! * [`stats`] -> [`Stats`] (raw values), [`percentile`] (`p` in **percent**,
//!   0..=100, returns a raw value), [`auto_window`] (normalised `[lo, hi]`,
//!   `lo < hi` always; a dominant zero/air bin (>20 % of voxels) is ignored),
//!   [`otsu_threshold`] (raw value; class 0 = values `<=` threshold).
//!
//! ## Resampling (all take a [`rvox_core::CancelToken`] where they are long)
//! * [`downsample`]`(vol, step, &cancel)` - box average, dims exactly
//!   `Dims::decimated(step)`, spacing x step, `meta.decimation` x step.
//! * [`downsample_to_fit`]`(vol, max_bytes, max_dim, &cancel)` - smallest step
//!   satisfying both limits.
//! * [`crop`]`(vol, roi)` - `meta.roi` is expressed in *source* voxels
//!   (composed with an existing ROI and `meta.decimation`).
//! * [`to_u8`]`(vol, [lo, hi])` - linear window in raw units, 16 -> 8 bit.
//! * Loader z-averaging: [`average_into_u8`] / [`average_into_u16`] add a
//!   slice into a `u32` accumulator; [`finish_average_u8`] /
//!   [`finish_average_u16`] write the rounded mean of `count` slices.
//!
//! ## Crop regions
//! * [`CutPlan`], [`cut`], [`cut_volume`] - a box, cylinder or freeform region (which can be
//!   turned) as a volume of its own: copied voxel for voxel, or resampled.
//!
//! ## Thresholds
//! * [`auto_thresholds`] - Otsu (2 or 3 classes), Triangle, Li, Yen, k-means on a histogram.
//! * [`apply_rule`] - a [`ThresholdRule`] on a volume as a [`BitMask`]; its steps
//!   [`threshold_mask`], [`remove_small_objects`], [`fill_holes`], [`grow`].
//!
//! ## CPU slice views
//! * [`Axis`] `{ X, Y, Z }`, [`slice_dims`], [`slice_count`].
//!   Orientation: **Z slice** = image as stored (x right, y down, size
//!   `nx x ny`); **Y slice** = x right, z down (`nx x nz`); **X slice** =
//!   y right, z down (`ny x nz`). Row 0 is the top row of the output.
//! * [`slice_to_frame`]`(vol, axis, index, [lo, hi], lut)` - 8-bit sRGB RGBA
//!   frame. Without a LUT: grey display value = windowed normalised
//!   intensity (no gamma). With a LUT: the LUT's linear colour is converted
//!   to sRGB, alpha forced to 255.
//! * [`mip_frame`]`(vol, axis, [lo, hi])` - maximum-intensity projection with
//!   the same orientation and windowing (thumbnail / non-GPU fallback).
//!
//! Windows are normalised `[0,1]` floats for frames and raw integer values
//! for [`to_u8`].

mod cut;
mod hist;
mod maskops;
mod resample;
mod slice;
mod threshold;

pub use cut::{CutPlan, CutVoxels, MAX_CUT_THREADS, Pixels, SliceWriter, cut, cut_volume};
pub use hist::{Stats, accumulate_u8, accumulate_u16, auto_window, histogram, otsu_threshold, percentile, stats};
pub use maskops::{BuiltMask, MaskStage, RuleOutcome, apply_rule, build_mask, fill_box, grow, mask_slice, range_slice, threshold_mask};
pub use resample::{
    average_into_u8, average_into_u16, crop, downsample, downsample_to_fit, finish_average_u8, finish_average_u16, to_u8,
};
pub use slice::{Axis, mip_frame, slice_count, slice_dims, slice_to_frame};
pub use threshold::{auto_thresholds, fraction_in_range};
// The parts of a rule and the mask are types of rvox-core; the clean-up steps are in rvox-objects.
pub use rvox_core::{BitMask, Keep, KeptRange, ThresholdMethod, ThresholdRule, ThresholdSource};
pub use rvox_objects::{fill_holes, remove_small_objects};
