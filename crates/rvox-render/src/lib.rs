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
mod renderer;

pub use context::{BackendPref, GpuContext, adapter_score, device_descriptor, list_adapters};
pub use renderer::{MAX_RAY_STEPS, VolumeRenderer, VolumeUpload};
