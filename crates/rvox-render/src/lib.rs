//! # rvox-render: GPU volume renderer
//!
//! wgpu (Vulkan / DirectX 12) ray marcher for the RVox volume model in
//! `rvox-core`. All conventions (uvw / world space, camera, windowing, LUT
//! colour space) are those of `rvox-core`.
//!
//! ## Usage
//!
//! ```no_run
//! use rvox_core::{phantom, CameraState, RenderSettings, TfLut};
//! use rvox_render::{BackendPref, GpuContext, VolumeRenderer};
//!
//! # fn main() -> rvox_core::Result<()> {
//! // Headless (CLI, tests, movie export). The GUI instead creates the device
//! // through eframe and passes `rvox_render::device_descriptor(&adapter)`.
//! let gpu = GpuContext::new_headless(BackendPref::Auto)?;
//! let mut r = VolumeRenderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8UnormSrgb)?;
//! r.set_volume(&gpu.device, &gpu.queue, &phantom::cube(128))?;   // fast streamed upload
//! r.set_lut(&gpu.device, &gpu.queue, &TfLut::grey_ramp(256));
//! let frame = r.render_to_frame(&gpu.device, &gpu.queue, (800, 600),
//!                               &CameraState::default(), &RenderSettings::default())?;
//! assert_eq!(frame.rgba.len(), 800 * 600 * 4);
//! # Ok(()) }
//! ```
//!
//! * `render(device, queue, &target_view, size, camera, settings)` draws into
//!   a caller-owned texture view whose format equals the `target_format`
//!   given to `VolumeRenderer::new` (sRGB or linear: colours are encoded
//!   correctly in both cases). The texture needs `RENDER_ATTACHMENT`. `size`
//!   is the viewport in pixels and must not exceed the texture. Alpha is
//!   written as 1 (the background gradient is composited inside the shader).
//! * `render_to_frame` renders offscreen and reads back a `rvox_core::Frame`.
//! * Call `set_volume` when a (preview or full) volume arrives; call
//!   `set_lut` whenever the transfer function changes (cheap). Neither needs
//!   to be repeated per frame. Without a volume, rendering gives the
//!   background only.
//! * Use `VolumeRenderer::max_volume_dim(device)` before loading to pick a
//!   decimation that fits; `set_volume` returns a clear `Error::Gpu` otherwise.
//! * Per-frame cost is bounded: at most [`MAX_RAY_STEPS`] samples per ray (a
//!   larger step is used instead of truncating), so one frame cannot trigger
//!   a driver watchdog reset. Lower `RenderSettings::quality` while
//!   interacting.
//! * All entry points return `Err(Error::Gpu(..))` instead of panicking.
//!
//! ## Label overlay
//!
//! A second volume with one byte per voxel (0 = nothing, 1..=255 = a label) can be drawn into
//! the picture, to light up picked objects or the classes of a classifier.
//!
//! ```no_run
//! # use rvox_core::{Dims, VoxelBox};
//! # use rvox_render::{GpuContext, OverlayStyle, VolumeRenderer};
//! # fn demo(gpu: &GpuContext, r: &mut VolumeRenderer, dims: Dims) -> rvox_core::Result<()> {
//! let labels = vec![0u8; dims.voxels()]; // the volume layout, x fastest
//! r.set_overlay(&gpu.device, &gpu.queue, dims, &labels)?;
//! // Label 1 red, label 2 green.
//! let style = OverlayStyle { colors: vec![[255, 0, 0, 255], [0, 255, 0, 255]], opacity: 0.8, enabled: true, labelled_only: false };
//! r.set_overlay_style(&gpu.queue, &style);
//! // While the user picks objects: send only the box that changed.
//! r.update_overlay(&gpu.queue, VoxelBox::new([4, 4, 4], [2, 2, 2]), &[1; 8])?;
//! # Ok(()) }
//! ```
//!
//! * A label is drawn when the table has a colour for it with alpha above 0. The strength of a
//!   label is `opacity * alpha of its colour`. No colours are set at the start.
//! * Labels are read voxel by voxel (nearest), at the same positions as the data. The clip box
//!   and the clip plane cut them like the data.
//! * Composite: the label colour replaces the transfer-function colour of the sample (lighting
//!   stays), and a labelled sample has an opacity of at least 0.25 per voxel at full strength,
//!   so that it shows where the data is dim. Objects in front of it still hide it.
//! * Isosurface: the surface takes the label colour when the voxel at the hit, or the voxel
//!   one step inwards (along the surface normal), is labelled. A label that the surface does
//!   not touch in this way is not seen.
//! * MIP, MinIP and average: the pixel is tinted with the colour of the first labelled voxel
//!   on the ray, over the grey result.
//! * `set_volume` with another size drops the overlay, as `clear_volume` does. A new volume of
//!   the same size keeps it: clear it when the data changes.
//! * The labels take one byte of GPU memory per voxel. A card without room for that gets them
//!   at a lower resolution ([`VolumeRenderer::overlay_factor`]).
//! * Without a visible overlay the renderer uses the pipeline that has no overlay code.
//!
//! ## Crop region
//!
//! [`VolumeRenderer::set_crop`] hides or dims what is outside of a [`CropView`]; a freeform region
//! also needs its [`crop_mask`]. Moving, turning or resizing the region sends a few numbers only.
//! Without a crop view the renderer uses the pipeline that has no crop code.
//!
//! ## Notes
//!
//! * 8-bit volumes are stored as `R8Unorm`; 16-bit as `R16Unorm` when the
//!   device was created with `TEXTURE_FORMAT_16BIT_NORM` (done by
//!   [`device_descriptor`]), otherwise reduced to 8 bit.
//! * `ClipPlane` is in world space; `ClipBox` in uvw. The opacity reference step is one
//!   (smallest) voxel edge.
//! * `Lighting::light_dir` is in view space (`LightSpace::Camera`: the light moves with the
//!   camera) or in world space (`LightSpace::Specimen`: the renderer turns it into view space
//!   for each frame). `point_distance` makes a point light; `intensity` scales the diffuse and
//!   specular parts.
//! * Rays are built from the camera basis (not from an inverse view-projection
//!   matrix) for precision; they match `CameraState::view_proj` exactly.

mod context;
mod crop;
mod facts;
mod overlay;
mod renderer;

pub use context::{BackendPref, GpuContext, adapter_score, device_descriptor, enumerate, list_adapters, same_model_cards};
pub use facts::{card_facts, card_facts_of, free_memory};
pub use crop::{CropView, crop_mask};
pub use overlay::{MAX_OVERLAY_FACTOR, OVERLAY_FACTOR_VAR, OverlayStyle, OverlayTexture};
pub use renderer::{MAX_RAY_STEPS, VolumeRenderer, VolumeUpload};
