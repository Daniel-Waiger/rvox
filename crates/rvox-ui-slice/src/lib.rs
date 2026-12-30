//! rvox-ui-slice - the slice-view tab: [`SliceViewer`] (image area with measuring tools) and
//! [`measure_panel`] (the "Measure" side-panel section). Both are pure UI: the application owns
//! the data, renders the slice image, and calls the maths crate for the [`Draft`] it receives.
//!
//! # Usage
//! ```ignore
//! // Once: load the slice image with SLICE_TEXTURE_OPTIONS (nearest-neighbour when magnified).
//! let tex = ctx.load_texture("slice", color_image, rvox_ui_slice::SLICE_TEXTURE_OPTIONS);
//!
//! // State kept by the app:
//! viewer: SliceViewer, panel: MeasurePanelState, tool: Tool, opts: MeasureOptions,
//! list: MeasureList, selected: Option<u32>, slice: SliceRef, hover_text: Option<String>
//!
//! // Side panel, inside the colour-coded "Measure" section. `groups` = rvox_measure::summarize(&list, &frame)
//! // (recompute when the list changes; pass `&[]` to get counts only; `measure_panel(..)` = empty extras).
//! match measure_panel_with(ui, &mut panel, &mut tool, &mut opts, &list, selected, hover_text.as_deref(),
//!                          MeasurePanelExtras { groups: &groups }) {
//!     Some(MeasureAction::Select(id)) => selected = id,
//!     Some(MeasureAction::Delete(id)) => { list.remove(id); }
//!     Some(MeasureAction::Clear) => list.clear(),
//!     Some(MeasureAction::GoTo(id)) => { /* set slice to list.get(id).slice, rebuild texture */ }
//!     Some(MeasureAction::CopyTable) | Some(MeasureAction::ExportCsv) => { /* app builds text / file */ }
//!     Some(MeasureAction::CopyGroups) | Some(MeasureAction::ExportGroupsCsv) => { /* groups_to_tsv / save_groups_csv */ }
//!     Some(MeasureAction::Rename(id, text)) => { list.set_label(id, &text); }           // once per edit
//!     Some(MeasureAction::RenameLabel { from, to }) => { list.rename_label(&from, &to); } // merges if `to` exists
//!     Some(MeasureAction::MergeLabels { from, into }) => { list.merge_labels(&from, &into); }
//!     Some(MeasureAction::SelectLabel(label)) => { /* optional: highlight the group; safe to ignore */ }
//!     None => {}
//! }
//! // After any label change (Rename / RenameLabel / MergeLabels / Delete / Clear) recompute `groups`.
//! ```
//!
//! # Shared labels
//! The id is unique per measurement; the LABEL names the structure and is shared by many
//! measurements (`MeasureList::set_label` joins an existing label, case-insensitively).
//! * Label field in each row: edits a private buffer (kept in [`MeasurePanelState`]); reports
//!   `Rename(id, text)` once, on Enter or when the field loses focus and only if the text changed;
//!   Esc restores the old text. Clicking into the field selects the row. While it has focus a popup
//!   under it lists the labels in use matching the text (case-insensitive substring, colour swatch
//!   each); click, or Up/Down + Enter, commits that label. The popup never takes the keyboard focus.
//! * Colours: [`label_color32`] maps a label colour slot (`MeasureList::label_color`) to a colour
//!   (14 distinct, cycling). It is the swatch in the list rows and the colour of labelled
//!   measurements in the viewer (unlabelled ones keep their per-kind colour; [`measurement_color`]).
//! * Toggle "All" / "By label" above the table (`MeasurePanelState::view`). "By label": one
//!   collapsible block per label (the unlabelled group, "(no label)", last) with swatch, count,
//!   total length / area / volume (tooltip: plane and slice count) and, for real labels: tick box,
//!   "Rename" (`RenameLabel`; asks "Merge into existing label ...?" first when `to` exists),
//!   "Merge into" menu (`MergeLabels` with one source). Two or more ticks show a "Merge N labels into
//!   [target] [Merge]" bar (one `MergeLabels` with all ticked labels). Clicking a group's name reports
//!   `SelectLabel`. Extra buttons in this view: "Copy summary" (`CopyGroups`), "Export summary CSV..."
//!   (`ExportGroupsCsv`). The panel scrolls horizontally when narrow.
//!
//! ```ignore
//! // Slice tab, central area:
//! let out = viewer.show(ui, SliceViewInput {
//!     texture: tex.as_ref(), slice, image_size: [w, h], pixel_size_um: frame.pixel_size_um(slice.axis),
//!     slice_count, tool, measurements: &list, selected, wand_preview: None,
//! });
//! slice.index = (slice.index as i64 + out.slice_delta as i64).clamp(0, slice_count as i64 - 1) as u32; // rebuild texture if changed
//! if let Some(id) = out.clicked_measurement { selected = Some(id); } else if out.clicked_blank { selected = None; }
//! hover_text = out.hover.map(|p| format!("value {} at x {:.1} ...", ..));
//! if let Some(draft) = out.finished { /* measure it with rvox-measure, then list.push(m) */ }
//! ```
//! `slice_delta` is already limited to the valid range. When the slice, plane or tool changes,
//! the viewer cancels a shape in progress by itself.
//!
//! # Overlay and brush
//! Both are optional: [`SliceViewer::show_painted`] takes a [`SlicePaint`] next to the usual
//! input and extras; `show` and `show_with` are `show_painted` with an empty one.
//! ```ignore
//! // Pictures of the slice size, transparent where there is nothing. Label 0 = transparent,
//! // label k = palette[k - 1]. Rebuild when the labels, the prediction or the slice change.
//! let image = rvox_ui_slice::overlay_image(&labels, [w, h], &palette);
//! let labels_tex = ctx.load_texture("labels", image, rvox_ui_slice::SLICE_TEXTURE_OPTIONS);
//!
//! let paint = SlicePaint {
//!     below: prediction_tex.as_ref().map(|t| OverlayLayer { texture: t, opacity: 0.4 }),
//!     marks: None, // over `below`, not cut by the wipe line
//!     above: Some(OverlayLayer { texture: &labels_tex, opacity: 0.7 }),
//!     brush: Some(Brush { radius, erase: false }), // `None`: the measuring tools work
//!     wipe: Some(wipe), // `below` right of the line only; keep `out.wipe` when it is given
//! };
//! let out = viewer.show_painted(ui, input, extras, paint);
//! for event in &out.brush_events {
//!     match event {
//!         // One stroke = one undo step. `last` is kept by the app to join the segments.
//!         BrushEvent::Begin(p) => { labels.begin_stroke(); last = [p.u, p.v]; /* paint_disc */ }
//!         BrushEvent::Move(points) => { /* paint_stroke(last, points...); last = the last one */ }
//!         BrushEvent::End => { labels.end_stroke(); }
//!     }
//! }
//! radius = (radius + out.brush_radius_delta as f32).clamp(1.0, 64.0);
//! if let Some(k) = out.class_key { class = k; }        // 1 to 9
//! // Then apply out.slice_delta, as above. Request a repaint after a change of the labels.
//! ```
//! * A stroke is `Begin`, `Move`s, `End`. Points are slice coordinates inside the image
//!   (`0 <= u < width`): a stroke that leaves the image runs along its border. The gap
//!   between two points is at most half the radius (at least 0.5 pixel), so dabs
//!   ([`brush_pixels`]) leave no holes. The viewer stores no labels.
//! * A stroke also ends when the slice or the image size changes, when there is no image
//!   any more, when the window loses focus or when the brush is taken away. Every `Begin`
//!   has its `End`, at the latest the next time the viewer is shown.
//! * While a brush is given, the measuring tools draw, select and pick nothing, and a
//!   double-click does not fit the image. Pan, zoom, wheel and arrow keys work as before.
//!   Shift + wheel asks for another radius; keys 1 to 9 over the image give `class_key`.
//! * The outline is a circle of the radius in slice pixels; where pixels are not square it
//!   is the ellipse that is painted.
//! * Each viewer (also each pane of the orthogonal layout) takes its own overlays and brush
//!   and reports only the strokes that start on its own image.
//! * The wipe line has one handle. A press on the handle drags the line and nothing else,
//!   with a brush or a tool; everywhere else the tool works as without a line.
//!
//! # Mouse and keyboard
//! * Left button: the active tool. Line: press-drag-release. Freehand: press and draw.
//!   Polygon: click corners; double-click, Enter, or a click on the first corner closes
//!   (>= 3 corners); Backspace removes the last corner; Esc cancels. Wand: click a seed.
//!   Pointer: click selects a measurement (`clicked_measurement`), blank click sets `clicked_blank`;
//!   double-click fits the image to the view.
//! * Ctrl + wheel or pinch: zoom about the cursor. Middle / right drag: pan.
//! * Wheel, Up/Down/Left/Right, PageUp/PageDown over the image: `slice_delta`
//!   (wheel up and Up/Left/PageUp = previous slice, i.e. negative).
//! * Orthogonal views: show several viewers with [`SliceViewer::show_with`], passing a
//!   [`Crosshair`] (lines where the other planes cut) and an accent colour. With the Pointer tool a
//!   press or drag on blank image reports `SliceViewOutput::picked`; the app moves the crosshair.
//! * Slice numbers shown and used are 0-based, like [`SliceRef::index`].

mod brush;
mod format;
mod labels;
mod logic;
mod overlay;
mod panel;
#[cfg(test)]
mod smoke_tests;
mod viewer;

pub use brush::{Brush, BrushEvent, brush_outline, brush_pixels, clamp_brush_point, stroke_points};
pub use overlay::{OverlayLayer, SlicePaint, overlay_image, wipe_geometry};
pub use format::{format_area_um2, format_length_um, plane_name, sig_digits};
pub use logic::{
    CrossSegments, Xform, clamp_pan, crosshair_segments, dist_point_polyline, dist_point_segment, fit_xform, hit_test, path_length_um, pixel_aspect, point_in_polygon, scale_bar,
    should_close_polygon, zoom_about, zoom_limits,
};
pub use labels::{GroupRow, PALETTE_LEN, format_volume_um3, group_rows, label_color32, measurement_color, merge_targets, suggest_labels};
pub use panel::{
    CoordSystem, GroupRename, LabelEdit, ListView, MeasureAction, MeasurePanelExtras, MeasurePanelState, anchor_xyz, column_headers, measure_panel, measure_panel_with, row_cells, tool_hint,
};
pub use viewer::{Crosshair, DRAFT_COLOR, SliceViewExtras, SliceViewInput, SliceViewOutput, SliceViewer, kind_color};

pub use rvox_measure::{Draft, LabelSummary, MeasureList, MeasureOptions, Measurement, SlicePoint, SliceRef, Tool};

/// Texture options for the slice image: nearest-neighbour when magnified (pixels stay visible
/// when zoomed in), linear when minified.
pub const SLICE_TEXTURE_OPTIONS: egui::TextureOptions = egui::TextureOptions {
    magnification: egui::TextureFilter::Nearest,
    minification: egui::TextureFilter::Linear,
    wrap_mode: egui::TextureWrapMode::ClampToEdge,
    mipmap_mode: None,
};
