//! # rvox-measure - measurements on orthogonal slices
//!
//! Users draw a shape on one slice of a [`Volume`]; the UI hands a finished [`Draft`]
//! (slice coordinates) to [`measure`], which returns a [`Measurement`] with physical sizes,
//! intensity statistics and 3-D positions. Append it to a [`MeasureList`]
//! (`list.push(m)` assigns the id) and export with [`to_csv`] / [`to_tsv`] / [`save_csv`].
//!
//! ```ignore
//! let slice = SliceRef { axis: Axis::Z, index: 10 };
//! let opts = MeasureOptions::default();
//! let m = measure(&volume, slice, &Draft::Line { a: SlicePoint::new(3.0, 4.0), b: SlicePoint::new(30.0, 4.0) }, &opts)?;
//! let id = list.push(m);
//! println!("{}", summary(list.get(id).unwrap()));
//! // live hover feedback:
//! let p = probe(&volume, slice, cursor);              // value + x,y,z of the cursor
//! let region = wand_preview(&volume, slice, cursor, &opts)?; // region.contours to draw
//! ```
//!
//! ## API
//! * `measure(&Volume, SliceRef, &Draft, &MeasureOptions) -> Result<Measurement>`;
//!   `measure_with(.., &SliceData, ..)` does the same on slice data you already hold.
//! * `wand_preview(&Volume, SliceRef, SlicePoint, &MeasureOptions) -> Result<WandRegion>` (mask,
//!   spans, contours, no statistics); `wand_region(&SliceData, ..)`.
//! * `probe(&Volume, SliceRef, SlicePoint) -> Option<Probe { value, position }>`.
//! * `SliceData::new(&Volume, SliceRef)` / `SliceBuf::load` - raw slice pixels (Z slices borrow
//!   the volume memory; X / Y are extracted, into a reusable buffer with `SliceBuf`).
//! * Text: `format_length`, `format_area`, `summary`, `plane_name`, `to_csv`, `to_tsv`, `save_csv`.
//!
//! ## Definitions
//! * **Units.** Pixels may be non-square. Every length, perimeter and area is computed in
//!   micrometres with the per-axis pixel size of `VoxelFrame::pixel_size_um(axis)`
//!   (`du * pu`, `dv * pv`); never one factor for both.
//! * **Clamping.** All shape points are clamped to the slice rectangle `[0,w] x [0,h]` before
//!   measuring (the stored `paths` are the clamped points). Non-finite coordinates give `Err`.
//!   A slice index out of range gives `Err`. A wand seed outside the slice gives `Err`.
//! * **Line.** `length_um` = physical distance; `angle_deg` = `atan2(-dv*pv, du*pu)` in degrees
//!   (counter-clockwise on screen from +u, v points down), mapped into `(-180, 180]`.
//!   Statistics: the segment is cut into `ceil(length in pixels)` equal steps (so every step is
//!   at most one pixel) and the raw value of the pixel containing each of the `steps + 1` points
//!   (both ends included) is taken (nearest-neighbour, no interpolation); `pixels` = that sample
//!   count. `anchor` = midpoint. A zero-length line is `Err`.
//! * **Freehand.** Consecutive duplicate points are removed (< 2 distinct points is `Err`).
//!   `length_um` = sum of the physical segment lengths of the full-resolution path; samples as for
//!   a line, segment by segment (shared vertices counted once). The stored `paths[0]` is
//!   simplified afterwards (drop points closer than 0.25 px to the last kept one, then
//!   Ramer-Douglas-Peucker with 0.1 px tolerance, ends kept); the measured length is NOT
//!   affected. `anchor` = the point half-way along the physical path length.
//! * **Polygon** (>= 3 points, else `Err`). `area_um2` = `|shoelace| / 2 * pu * pv`; for a
//!   self-intersecting polygon this is the winding-weighted (signed) area, where lobes of
//!   opposite orientation cancel, whereas the statistics use the even-odd rule, so `pixels * pu * pv`
//!   can differ from `area_um2`. `length_um` = perimeter (closing edge included). Statistics
//!   cover the pixels whose CENTRE `(i+0.5, j+0.5)` is inside by the even-odd rule (a centre
//!   exactly on the left/top boundary counts as inside, on the right/bottom as outside);
//!   scanline rasterised, `pixels` = their count (may be 0 for a sliver). `anchor` = area
//!   centroid (mean of the vertices if the area is ~0). `closed = true`.
//! * **Wand.** Flood fill on the slice from the seed pixel `floor(seed)` over pixels with raw
//!   value in `[seed - tol, seed + tol]` (saturating, so tolerance 65535 selects everything
//!   connected), 4- or 8-connected (`wand_eight_connected`). With `wand_smooth = r > 0` the
//!   comparison uses a smoothed copy of the slice (mean of the `(2r+1) x (2r+1)` square, two
//!   passes, border repeated) and the smoothed seed value; statistics still use the raw
//!   pixels. `pixels` = region size, `area_um2` =
//!   `pixels * pu * pv`, statistics over the region, `anchor` = centroid of the pixel centres.
//!   `paths` = boundary loops along pixel EDGES (outer boundaries clockwise on screen, holes
//!   counter-clockwise; collinear points merged); where two selected pixels touch only at a
//!   corner, 8-connected mode joins them into one loop and 4-connected mode keeps separate loops.
//!   `length_um` (perimeter) = number of unit edges between a selected and a non-selected pixel
//!   (or the slice border): horizontal edges * `pu` + vertical edges * `pv`, holes included.
//! * **Positions.** `anchor`, `start`, `end` are `VoxelFrame::position` of the slice point:
//!   loaded-volume voxel coordinates, source-dataset voxel coordinates (decimation and ROI
//!   applied) and micrometres from the source corner.
//! * **Statistics.** Raw voxel values; `sd` is the population standard deviation (divide by n).
//! * **CSV.** 32 columns, see [`to_csv`].
//!
//! ## Labels and groups
//! Labels are SHARED: measurements with the same label (compared by `label_key`, ignoring
//! case and surrounding spaces) belong to one structure, e.g. an organ outlined on many slices.
//! `MeasureList::{set_label, rename_label, merge_labels}` manage them.
//! `summarize(&list, &frame)` returns one `LabelSummary` per label (in `list.labels()` order)
//! plus one with an empty label for unlabelled measurements. Lengths sum line / freehand members;
//! area, pixels and pixel-weighted mean come from polygon / wand members. The **volume** groups
//! the areas by drawing plane; areas on the same slice add; a plane needs >= 2 distinct slices
//! `z_1 < .. < z_n` with areas `A_i` and voxel size `t` along that axis:
//! `V = sum (A_i + A_i+1) / 2 * (z_i+1 - z_i) * t + (A_1 + A_n) / 2 * t` (exactly `sum(A) * t` when
//! every slice of a run is measured). The plane with most slices wins (ties Z, Y, X); otherwise
//! no volume. Also `format_volume`, `group_summary_line`, `groups_to_csv` / `groups_to_tsv` /
//! `save_groups_csv`.

pub mod groups;
pub mod measure;
pub mod model;
pub mod slicedata;
pub mod smooth;
mod stats;
pub mod text;
pub mod wand;

pub use measure::{Probe, measure, measure_with, probe, WAND_DISPLAY_VERTICES};
pub use groups::{format_volume, group_summary_line, groups_to_csv, groups_to_tsv, save_groups_csv, summarize};
pub use model::{
    Draft, Kind, LabelSummary, MAX_LABEL_CHARS, MeasureList, MeasureOptions, Measurement, Position, SlicePoint, SliceRef, Tool, VoxelFrame, clean_label, label_key, slice_to_voxel,
};
pub use rvox_core::Volume;
pub use rvox_proc::Axis;
pub use slicedata::{SliceBuf, SliceData};
pub use smooth::{MAX_WAND_SMOOTH, SMOOTH_PASSES, smooth_slice};
pub use text::{format_area, format_length, plane_name, save_csv, summary, to_csv, to_tsv};
pub use wand::{Mask, Span, WandRegion, wand_preview, wand_region};
