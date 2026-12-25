//! # rvox-ui-panels — egui side panels and viewport overlays for RVox
//!
//! Every panel is a plain function that edits `rvox-core` types **in place**
//! and returns what changed or what the user asked for. Panels never open
//! dialogs, touch files or talk to the GPU: they return *intent* values and
//! the application acts on them. Every numeric control clamps to a valid
//! range, and non-finite values handed in are repaired instead of panicking.
//!
//! ## Panels (call inside any `egui::Ui`, e.g. a `SidePanel`)
//!
//! | Function | Edits | Returns |
//! |---|---|---|
//! | [`load_options_panel`]`(ui, &mut LoadOptions, Option<&SliceStack>)` | decimation, quality, budget, ROI, preview, cache, threads | `bool` changed |
//! | [`render_panel`]`(ui, &mut RenderSettings)` | mode, sampling, quality, window, opacity, iso, lighting, background, jitter, overlay toggles | `bool` changed |
//! | [`render_panel_in_view`]`(ui, &mut RenderSettings, camera_rotation)` | the same; the light controls show directions as seen by this camera | `bool` changed |
//! | [`light::light_ball`]`(ui, view_dir)` | nothing | `(Response, Option<Vec3>)` picked light direction |
//! | [`clip_panel`]`(ui, &mut ClipBox, &mut ClipPlane)` | box ranges (cannot cross), plane | [`ClipPanelOutput`] `{ changed, request }` (`ClipRequest::PlaneFromView`: the app sets the plane normal from the camera) |
//! | [`camera_panel`]`(ui, &mut CameraState)` | projection, field of view | [`CameraPanelOutput`] `{ changed, request: Option<ViewRequest> }`; the app maps `ViewRequest` onto the camera crate |
//! | [`timeline_panel`]`(ui, &mut Animation, &mut TimelineState)` | keyframe times (drag), fps, loop, playback clock | `Option<`[`TimelineAction`]`>` |
//! | [`info_panel`]`(ui, Option<&Volume>, Option<&SliceStack>, &[(String, String)])` | read-only | nothing |
//! | [`progress_row`]`(ui, label, &Progress)` | read-only | `bool` cancel clicked |
//! | [`slice_view`]`(ui, Option<&TextureHandle>, title, &mut u32, count)` | slice index (slider / mouse wheel) | `bool` index changed |
//!
//! ### Timeline conventions
//! [`TimelineState`] `{ time, playing, selected }` is owned by the app. While
//! `playing`, the panel advances `time` by the frame's stable delta time,
//! wraps (if `anim.looped`) or stops at the end, and requests repaints. The
//! app should then sample the animation at `state.time` and apply the camera.
//! Clicking a keyframe marker selects it, moves `time` to it and returns
//! `GotoKeyframe(i)`; dragging a marker retimes it in place (order kept).
//! `AddKeyframe`, `UpdateKeyframe(i)`, `RemoveKeyframe(i)`, `MakeTurntable`,
//! `ExportMovie`, `ExportFrames` and `Clear` are only reported; the app does
//! the work (and should fix up `selected` after removals).
//!
//! ## Viewport overlays (draw with a painter limited to the viewport rect)
//!
//! * [`paint_bounding_box`]`(painter, rect, view_proj, world_size, &ClipBox, color)`
//!   draws the volume box and, if the clip box is not full, the clip box in
//!   a second colour. Edges are clipped in clip space before the divide.
//! * [`paint_axes_gizmo`]`(painter, rect, camera.rotation)` draws the X/Y/Z triad.
//! * [`paint_light_marker`]`(painter, rect, view_dir, note)` shows where the light comes from
//!   while it is moved with the mouse; [`overlay::viewport_light_dir`] maps the pointer to it.
//! * [`paint_scale_bar`]`(painter, rect, um_per_pixel)` draws a 1-2-5 scale bar.
//!   Compute `um_per_pixel` as `volume.um_per_world_unit() * world_units_per_pixel`
//!   (for a perspective camera, at the target distance:
//!   `2 * distance * tan(fov/2) / rect.height()`).
//!
//! The pure maths (projection, clipping, nice numbers, range limits, ROI
//! clamping) lives in public functions in [`overlay`], [`util`], [`load_options`]
//! and [`timeline`] and is unit tested.

pub mod camera_panel;
pub mod clip_panel;
pub mod info_panel;
pub mod light;
pub mod load_options;
pub mod overlay;
pub mod progress;
pub mod render_panel;
pub mod slice_view;
pub mod timeline;
pub mod util;

pub use camera_panel::{CameraPanelOutput, ViewRequest, camera_panel};
pub use clip_panel::{ClipPanelOutput, ClipRequest, clip_panel};
pub use info_panel::info_panel;
pub use load_options::{LoadOutcome, load_options_panel, load_outcome};
pub use overlay::{paint_axes_gizmo, paint_bounding_box, paint_light_marker, paint_scale_bar};
pub use progress::progress_row;
pub use render_panel::{render_panel, render_panel_in_view};
pub use slice_view::slice_view;
pub use timeline::{TimelineAction, TimelineState, timeline_panel};

#[cfg(test)]
mod smoke_tests;
