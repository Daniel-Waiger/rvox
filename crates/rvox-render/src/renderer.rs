//! The ray-marching volume renderer.

use crate::crop::{CropView, MASK_EDGE, mask_texture};
use crate::overlay::{Overlay, OverlayStyle, OverlayTexture, preview_budget};
use rvox_core::{
    CameraState, Dims, Error, Frame, LabelReduction, LightSpace, Lighting, Projection, RenderMode, RenderSettings, Result, Sampling, TfLut, Volume,
    VoxelBox, VoxelType,
};

/// Hard cap on ray steps per pixel: keeps every frame bounded so the driver
/// watchdog (TDR) is never triggered. Rays that would need more steps use a
/// proportionally larger step instead of being cut off.
pub const MAX_RAY_STEPS: u32 = 3072;

/// Upload granularity for volume data.
pub(crate) const SLAB_BYTES: usize = 32 << 20;

const HEADLESS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    eye: [f32; 4],
    fwd: [f32; 4],
    rs: [f32; 4],
    us: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    world_size: [f32; 4],
    inv_dims: [f32; 4],
    clip_min: [f32; 4],
    clip_max: [f32; 4],
    plane: [f32; 4],
    light: [f32; 4],
    light2: [f32; 4],
    light_pos: [f32; 4],
    bg_top: [f32; 4],
    bg_bot: [f32; 4],
    p0: [f32; 4],
    p1: [f32; 4],
    p2: [u32; 4],
    p3: [u32; 4],
    ov: [f32; 4],
    crop_x: [f32; 4],
    crop_y: [f32; 4],
    crop_z: [f32; 4],
    crop_lo: [f32; 4],
    crop_hi: [f32; 4],
    crop_eye: [f32; 4],
}

/// The light of one frame, in the form the shader uses.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LightValues {
    /// Unit direction to a far light, in view space (x right, y up, z towards the viewer).
    direction: glam::Vec3,
    /// Position of a point light in world space (volume centre = origin). Zero for a far light.
    position: glam::Vec3,
    /// True for a point light: the shader then finds the direction for each sample from `position`.
    point: bool,
    /// Brightness of the light source, 0..=`Lighting::MAX_INTENSITY`.
    intensity: f32,
}

/// Turn the light settings into shader values for a camera with the unit axes `right`, `up` and
/// `forward` (all in world space).
///
/// Formulas, with `d` = the light direction scaled to length 1 (straight at the viewer, +Z, when
/// it is zero or not a number):
///
/// * World to view (a light fixed to the specimen): the view direction is
///   `(d . right, d . up, -(d . forward))`. A dot product with a camera axis says how much of the
///   direction lies along that axis. This is the inverse camera rotation, so the light stays on
///   the same side of the specimen while the camera moves. Example: the light comes from world
///   +X; after the camera turns 90 degrees to stand on the +X side, the light comes from the
///   viewer's side, view (0, 0, 1).
/// * A light that moves with the camera: `d` is already a view direction and is used as it is.
/// * Point light: the position is `w * distance` from the volume centre, where `w` is the
///   direction to the light in world space. A view direction goes to world space with
///   `w = right * d.x + up * d.y - forward * d.z`. The distance is in world units (the longest
///   volume edge is 1) and is kept inside `Lighting::POINT_DISTANCE_RANGE`.
fn light_values(l: &Lighting, right: glam::Vec3, up: glam::Vec3, forward: glam::Vec3) -> LightValues {
    use glam::Vec3;
    let unit = |v: Vec3| if v.is_finite() && v.length_squared() > 1e-12 { v.normalize_or(Vec3::Z) } else { Vec3::Z };
    let d = unit(l.light_dir);
    let (direction, world) = match l.space {
        LightSpace::Camera => (d, right * d.x + up * d.y - forward * d.z),
        LightSpace::Specimen => (unit(Vec3::new(d.dot(right), d.dot(up), -d.dot(forward))), d),
    };
    let intensity = if l.intensity.is_finite() { l.intensity.clamp(0.0, Lighting::MAX_INTENSITY) } else { 1.0 };
    let (near, far) = Lighting::POINT_DISTANCE_RANGE;
    match l.point_distance.filter(|x| x.is_finite()) {
        Some(distance) => LightValues { direction, position: unit(world) * distance.clamp(near, far), point: true, intensity },
        None => LightValues { direction, position: Vec3::ZERO, point: false, intensity },
    }
}

struct VolumeGpu {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    dims: [u32; 3],
    world_size: glam::Vec3,
    /// Largest raw value of the texture; `None` when it holds reduced values.
    raw_max: Option<u32>,
}

struct Headless {
    size: (u32, u32),
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
    padded_row: u32,
}

/// GPU volume renderer. Create once per device, then `set_volume`,
/// `set_lut`, and call `render` / `render_to_frame` as often as needed.
pub struct VolumeRenderer {
    target_format: wgpu::TextureFormat,
    module: wgpu::ShaderModule,
    bgl: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    /// One pipeline for each target format, each without (false) and with (true) the label overlay
    /// and the crop view.
    pipelines: Vec<((wgpu::TextureFormat, bool, bool), wgpu::RenderPipeline)>,
    uniform: wgpu::Buffer,
    samp_lin: wgpu::Sampler,
    samp_nn: wgpu::Sampler,
    dummy_view: wgpu::TextureView,
    _dummy_tex: wgpu::Texture,
    volume: Option<VolumeGpu>,
    _lut_tex: wgpu::Texture,
    lut_view: wgpu::TextureView,
    lut_len: u32,
    bind_group: Option<wgpu::BindGroup>,
    overlay: Overlay,
    crop: Option<CropView>,
    /// The outline of a freeform crop region (one texel until there is one).
    crop_mask: (wgpu::Texture, wgpu::TextureView),
    headless: Option<Headless>,
}

fn oom_err(volume: &Volume, e: impl std::fmt::Display) -> Error {
    let d = volume.dims();
    Error::Gpu(format!(
        "GPU out of memory uploading a {}x{}x{} volume ({} MB): {e}. Load with a larger decimation factor.",
        d.x,
        d.y,
        d.z,
        volume.byte_len() >> 20
    ))
}

/// A volume upload in progress; see [`VolumeRenderer::begin_upload`].
pub struct VolumeUpload {
    volume: Volume,
    texture: wgpu::Texture,
    slab_z: usize,
    next_z: usize,
    convert: bool,
    bpv_gpu: usize,
    src_bpv: usize,
    tmp: Vec<u8>,
}

impl VolumeUpload {
    /// Fraction of the volume already sent to the GPU, in `[0, 1]`.
    pub fn fraction(&self) -> f32 {
        let nz = self.volume.dims().z.max(1) as f32;
        (self.next_z as f32 / nz).min(1.0)
    }
    /// The volume being uploaded.
    pub fn volume(&self) -> &Volume {
        &self.volume
    }
}

fn gpu_err(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Gpu(format!("{what}: {e}"))
}

fn make_lut(device: &wgpu::Device, queue: &wgpu::Queue, lut: &TfLut) -> (wgpu::Texture, wgpu::TextureView, u32) {
    let max = device.limits().max_texture_dimension_2d as usize;
    let fallback;
    let rgba: &[[f32; 4]] = if lut.rgba.len() >= 2 && lut.rgba.len() <= max {
        &lut.rgba
    } else if lut.rgba.len() > max {
        &lut.rgba[..max]
    } else {
        fallback = TfLut::grey_ramp(256);
        &fallback.rgba
    };
    let n = rgba.len() as u32;
    let texels: Vec<half::f16> = rgba.iter().flat_map(|c| c.iter().map(|&v| half::f16::from_f32(v.clamp(0.0, 1.0)))).collect();
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rvox lut"),
        size: wgpu::Extent3d { width: n, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        tex.as_image_copy(),
        bytemuck::cast_slice(&texels),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * 8), rows_per_image: Some(1) },
        wgpu::Extent3d { width: n, height: 1, depth_or_array_layers: 1 },
    );
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view, n)
}

impl VolumeRenderer {
    /// Largest per-axis volume size (voxels) this device can hold.
    pub fn max_volume_dim(device: &wgpu::Device) -> u32 {
        device.limits().max_texture_dimension_3d
    }

    /// Build pipelines for `target_format` (the format of the views later
    /// passed to [`render`](Self::render)). Both sRGB and linear formats work.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, target_format: wgpu::TextureFormat) -> Result<Self> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rvox volume shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let tex_entry = |binding, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension,
                multisampled: false,
            },
            count: None,
        };
        let samp_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let load_entry = |binding, sample_type, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension, multisampled: false },
            count: None,
        };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rvox bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex_entry(1, wgpu::TextureViewDimension::D3),
                tex_entry(2, wgpu::TextureViewDimension::D2),
                samp_entry(3),
                samp_entry(4),
                load_entry(5, wgpu::TextureSampleType::Uint, wgpu::TextureViewDimension::D3),
                load_entry(6, wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D2),
                tex_entry(7, wgpu::TextureViewDimension::D2),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rvox pipeline layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rvox uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mk_sampler = |f: wgpu::FilterMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: f,
                min_filter: f,
                ..Default::default()
            })
        };
        let dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rvox dummy volume"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_view = dummy_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let (lut_tex, lut_view, lut_len) = make_lut(device, queue, &TfLut::grey_ramp(256));
        let mut this = Self {
            target_format,
            module,
            bgl,
            layout,
            pipelines: Vec::new(),
            uniform,
            samp_lin: mk_sampler(wgpu::FilterMode::Linear),
            samp_nn: mk_sampler(wgpu::FilterMode::Nearest),
            dummy_view,
            _dummy_tex: dummy_tex,
            volume: None,
            _lut_tex: lut_tex,
            lut_view,
            lut_len,
            bind_group: None,
            overlay: Overlay::new(device),
            crop: None,
            crop_mask: mask_texture(device, 1),
            headless: None,
        };
        this.pipeline_index(device, target_format, false, false);
        this.pipeline_index(device, HEADLESS_FORMAT, false, false);
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(gpu_err("could not create the volume renderer pipeline", e));
        }
        Ok(this)
    }

    fn pipeline_index(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat, overlay: bool, crop: bool) -> usize {
        let key = (format, overlay, crop);
        if let Some(i) = self.pipelines.iter().position(|(k, _)| *k == key) {
            return i;
        }
        let constants = [("OVERLAY", f64::from(u8::from(overlay))), ("CROP", f64::from(u8::from(crop)))];
        let options = wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() };
        let p = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rvox volume pipeline"),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some("vs_main"),
                compilation_options: options.clone(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some("fs_main"),
                compilation_options: options,
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.push((key, p));
        self.pipelines.len() - 1
    }

    /// Hide or dim what is outside of a crop region; `None` shows all voxels. Takes effect with
    /// the next picture and costs nothing.
    pub fn set_crop(&mut self, crop: Option<CropView>) {
        self.crop = crop;
    }

    /// The outline of a freeform region, made by [`crop_mask`](crate::crop_mask).
    pub fn set_crop_mask(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mask: &[u8]) -> Result<()> {
        if mask.len() != (MASK_EDGE * MASK_EDGE) as usize {
            return Err(Error::invalid("the mask of the crop region has a wrong size"));
        }
        if self.crop_mask.0.width() != MASK_EDGE {
            self.crop_mask = mask_texture(device, MASK_EDGE);
            self.bind_group = None;
        }
        queue.write_texture(
            self.crop_mask.0.as_image_copy(),
            mask,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(MASK_EDGE), rows_per_image: Some(MASK_EDGE) },
            wgpu::Extent3d { width: MASK_EDGE, height: MASK_EDGE, depth_or_array_layers: 1 },
        );
        Ok(())
    }

    /// Size of the volume that is on the card; `None` without one. While a new scan is on its way
    /// this is still the size of the one before.
    pub fn volume_dims(&self) -> Option<Dims> {
        self.volume.as_ref().map(|v| Dims::new(v.dims[0], v.dims[1], v.dims[2]))
    }

    pub fn has_volume(&self) -> bool {
        self.volume.is_some()
    }

    /// Drop the GPU volume and the overlay (renders show only the background afterwards).
    pub fn clear_volume(&mut self) {
        self.volume = None;
        self.overlay.clear();
        self.bind_group = None;
    }

    /// Set or replace the whole label overlay. When the card has no room for one byte per voxel,
    /// the texture is reduced ([`overlay_factor`](Self::overlay_factor)); the call is the same.
    /// `labels` has one byte per voxel in the volume
    /// layout (x fastest): 0 = nothing, 1..=255 = a label. `dims` must be the size of the volume
    /// that is set. The colours come from [`set_overlay_style`](Self::set_overlay_style).
    ///
    /// The call sends all bytes before it returns (in slabs, like the volume). While only some
    /// voxels change, [`update_overlay`](Self::update_overlay) is much cheaper.
    pub fn set_overlay(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, dims: Dims, labels: &[u8]) -> Result<()> {
        self.ready_for_overlay(device, dims)?;
        let result = self.overlay.set_labels(device, queue, dims, labels);
        // A new texture, or no texture after an error, needs a new bind group.
        if !matches!(result, Ok(false)) {
            self.bind_group = None;
        }
        result.map(|_| ())
    }

    /// Make an overlay without any label, for a caller that sends the labels box by box with
    /// [`update_overlay`](Self::update_overlay), so that no frame has to send the whole volume.
    /// `dims` must be the size of the volume that is set. Nothing is sent by this call.
    pub fn begin_overlay(&mut self, device: &wgpu::Device, dims: Dims) -> Result<()> {
        self.begin_overlay_storage(device, dims, false, u64::MAX)
    }

    /// Begin a class preview whose dense texture payload is bounded before allocation.
    /// `free` is the current adapter memory headroom, if known. The full class map can be
    /// stored separately when the display needs reduction or the GPU cannot hold it.
    pub fn begin_class_preview(&mut self, device: &wgpu::Device, dims: Dims, free: Option<u64>) -> Result<()> {
        self.begin_overlay_storage(device, dims, false, preview_budget(free, false))
    }

    /// Begin a binary mask preview, one bit per voxel. The budget and texture limits may
    /// require spatial reduction. Supply bytes with [`write_overlay_reduced`](Self::write_overlay_reduced).
    pub fn begin_mask_preview(&mut self, device: &wgpu::Device, dims: Dims, free: Option<u64>) -> Result<()> {
        self.begin_overlay_storage(device, dims, true, preview_budget(free, true))
    }

    fn begin_overlay_storage(&mut self, device: &wgpu::Device, dims: Dims, packed: bool, budget: u64) -> Result<()> {
        self.ready_for_overlay(device, dims)?;
        self.overlay.make_empty(device, dims, packed, budget)?;
        self.bind_group = None;
        Ok(())
    }

    /// The label texture of the overlay, for work on the graphics card that writes labels into it.
    pub fn overlay_texture(&self) -> Option<OverlayTexture> {
        self.overlay.labels().cloned()
    }

    /// Show an overlay again that [`overlay_texture`](Self::overlay_texture) gave.
    pub fn use_overlay(&mut self, device: &wgpu::Device, overlay: OverlayTexture) -> Result<()> {
        self.ready_for_overlay(device, overlay.dims())?;
        self.overlay.use_labels(overlay);
        self.bind_group = None;
        Ok(())
    }

    /// The volume as it is on the graphics card, with its largest raw value: 255 (`R8Unorm`) or
    /// 65535 (`R16Unorm`). `None` without a volume, and when a 16-bit scan was reduced to 8 bit
    /// for the card: the texture then does not hold the values of the scan.
    pub fn volume_texture(&self) -> Option<(wgpu::TextureView, u32)> {
        self.volume.as_ref().and_then(|v| Some((v.view.clone(), v.raw_max?)))
    }

    /// Check that an overlay of `dims` voxels fits the volume, and make the overlay pipelines.
    fn ready_for_overlay(&mut self, device: &wgpu::Device, dims: Dims) -> Result<()> {
        let Some(v) = &self.volume else {
            return Err(Error::invalid("an overlay needs a volume; set the volume first"));
        };
        let [x, y, z] = v.dims;
        if dims != Dims::new(x, y, z) {
            return Err(Error::invalid(format!(
                "the overlay is {}x{}x{} voxels but the volume is {x}x{y}x{z}",
                dims.x, dims.y, dims.z
            )));
        }
        // The overlay pipelines are made when they are first needed, so that a start without
        // an overlay does not compile them.
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        self.pipeline_index(device, self.target_format, true, false);
        self.pipeline_index(device, HEADLESS_FORMAT, true, false);
        if let Some(e) = pollster::block_on(scope.pop()) {
            self.pipelines.retain(|((_, overlay, _), _)| !overlay);
            return Err(gpu_err("could not create the overlay pipeline", e));
        }
        Ok(())
    }

    /// Voxels of the volume per logical overlay voxel, on each axis. 1 = full resolution,
    /// also without an overlay.
    pub fn overlay_factor(&self) -> u32 {
        self.overlay.reduction().factor
    }

    /// Whether the preview budget increased the factor of the current overlay.
    pub fn overlay_budget_limited(&self) -> bool {
        self.overlay.labels().is_some_and(OverlayTexture::budget_limited)
    }

    /// How labels are reduced for the overlay that there is.
    pub fn overlay_reduction(&self) -> LabelReduction {
        self.overlay.reduction()
    }

    /// Which label a block of a reduced overlay takes: see [`LabelReduction`]. Set it before
    /// the labels are sent.
    pub fn set_overlay_rank(&mut self, rank: [u8; 256]) {
        self.overlay.set_rank(rank);
    }

    /// Reduce overlays made from now on by at least this factor (tests; the program reads
    /// `RVOX_OVERLAY_FACTOR`).
    pub fn set_overlay_min_factor(&mut self, factor: u32) {
        self.overlay.set_min_factor(factor);
    }

    /// The box around `at` that [`update_overlay`](Self::update_overlay) takes: `at` itself at
    /// full resolution, else the whole blocks that `at` touches.
    pub fn overlay_box(&self, at: VoxelBox) -> VoxelBox {
        match &self.volume {
            Some(v) => self.overlay.reduction().whole_blocks(at, v.dims),
            None => at,
        }
    }

    /// Replace a box of the overlay texture with texel bytes. For a class overlay the bytes
    /// are reduced labels, and at factor 1 this is the same as `update_overlay`. For a binary
    /// mask they are packed rows with bit `x % 8` for reduced voxel `x` in texel `x / 8`.
    pub fn write_overlay_reduced(&mut self, queue: &wgpu::Queue, at: VoxelBox, labels: &[u8]) -> Result<()> {
        self.overlay.write_reduced(queue, at, labels)
    }

    /// Replace the labels of one box of the overlay. `labels` has one byte per voxel of the box
    /// (x fastest). There must be an overlay, and the box must be inside the volume. A reduced
    /// overlay takes only the boxes that [`overlay_box`](Self::overlay_box) gives.
    pub fn update_overlay(&mut self, queue: &wgpu::Queue, at: VoxelBox, labels: &[u8]) -> Result<()> {
        self.overlay.update_labels(queue, at, labels)
    }

    /// Remove the overlay and free its texture. The colours and the opacity are kept.
    pub fn clear_overlay(&mut self) {
        self.overlay.clear();
        self.bind_group = None;
    }

    /// True while there is an overlay, also when its style hides it.
    pub fn has_overlay(&self) -> bool {
        self.overlay.has_labels()
    }

    /// Set the colours and the opacity of the overlay. Cheap, may be called every frame.
    pub fn set_overlay_style(&mut self, queue: &wgpu::Queue, style: &OverlayStyle) {
        self.overlay.set_style(queue, style);
    }

    /// Replace the transfer-function lookup table (any length 2..=max 2-D size).
    pub fn set_lut(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, lut: &TfLut) {
        let (tex, view, n) = make_lut(device, queue, lut);
        self._lut_tex = tex;
        self.lut_view = view;
        self.lut_len = n;
        self.bind_group = None;
    }

    /// Upload `volume` to a 3-D texture (R8Unorm, or R16Unorm for 16-bit data
    /// when the device has `TEXTURE_FORMAT_16BIT_NORM`; otherwise 16-bit data
    /// is reduced to 8 bit). Data is streamed from `volume.as_bytes()` in
    /// z-slabs of about 64 MB; nothing is copied beforehand. Replaces any
    /// previous volume (also on failure the old one is kept). An overlay of
    /// another size is dropped.
    pub fn set_volume(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, volume: &Volume) -> Result<()> {
        let mut up = self.begin_upload(device, volume)?;
        while !self.continue_upload(device, queue, &mut up, std::time::Duration::from_secs(3600))? {}
        Ok(())
    }

    /// Start uploading `volume` without blocking: creates the GPU texture and
    /// returns a [`VolumeUpload`] to feed to [`Self::continue_upload`] once
    /// per frame. The volume currently shown (e.g. the preview) stays on
    /// screen until the upload completes. Dropping the upload abandons it.
    pub fn begin_upload(&self, device: &wgpu::Device, volume: &Volume) -> Result<VolumeUpload> {
        let d = volume.dims();
        let limit = device.limits().max_texture_dimension_3d;
        if d.x == 0 || d.y == 0 || d.z == 0 {
            return Err(Error::Gpu("cannot upload an empty volume".into()));
        }
        if d.max_dim() > limit {
            return Err(Error::Gpu(format!(
                "volume is {}x{}x{} voxels but this GPU supports at most {limit} voxels per axis in a 3-D texture; \
                 load with a larger decimation factor",
                d.x, d.y, d.z
            )));
        }
        let src_16 = volume.voxel_type() == VoxelType::U16;
        let native16 = src_16 && device.features().contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM);
        let format = if native16 { wgpu::TextureFormat::R16Unorm } else { wgpu::TextureFormat::R8Unorm };
        let bpv_gpu = if native16 { 2usize } else { 1 };
        let src_bpv = if src_16 { 2usize } else { 1 };
        if volume.as_bytes().len() != d.voxels() * src_bpv {
            return Err(Error::Gpu("volume byte length does not match its dimensions".into()));
        }

        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let val = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rvox volume"),
            size: wgpu::Extent3d { width: d.x, height: d.y, depth_or_array_layers: d.z },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let e_val = pollster::block_on(val.pop());
        let e_oom = pollster::block_on(oom.pop());
        if let Some(e) = e_oom {
            return Err(oom_err(volume, e));
        }
        if let Some(e) = e_val {
            return Err(gpu_err("volume upload failed", e));
        }
        let slice_src = d.slice_len() * src_bpv;
        let slab_z = (SLAB_BYTES / slice_src.max(1)).clamp(1, d.z as usize);
        Ok(VolumeUpload { volume: volume.clone(), texture, slab_z, next_z: 0, convert: src_16 && !native16, bpv_gpu, src_bpv, tmp: Vec::new() })
    }

    /// Upload further slabs of `up` until `budget` has elapsed (always at
    /// least one slab). Returns `Ok(true)` once the whole volume is on the
    /// GPU; at that moment it replaces the volume being rendered.
    pub fn continue_upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        up: &mut VolumeUpload,
        budget: std::time::Duration,
    ) -> Result<bool> {
        let started = std::time::Instant::now();
        let d = up.volume.dims();
        let nz_total = d.z as usize;
        let slice_src = d.slice_len() * up.src_bpv;
        let slice_dst = d.slice_len() * up.bpv_gpu;
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let val = device.push_error_scope(wgpu::ErrorFilter::Validation);
        while up.next_z < nz_total {
            let z0 = up.next_z;
            let nz = up.slab_z.min(nz_total - z0);
            let src = &up.volume.as_bytes()[z0 * slice_src..(z0 + nz) * slice_src];
            let data: &[u8] = if up.convert {
                up.tmp.resize(nz * slice_dst, 0);
                for (o, px) in up.tmp.iter_mut().zip(src.as_chunks::<2>().0.iter()) {
                    *o = (u16::from_ne_bytes([px[0], px[1]]) >> 8) as u8;
                }
                &up.tmp
            } else {
                src
            };
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &up.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: z0 as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(d.x * up.bpv_gpu as u32),
                    rows_per_image: Some(d.y),
                },
                wgpu::Extent3d { width: d.x, height: d.y, depth_or_array_layers: nz as u32 },
            );
            // Flush the staging memory of this slab before queuing the next,
            // and let wgpu release staging buffers of finished submissions.
            queue.submit(std::iter::empty());
            let _ = device.poll(wgpu::PollType::Poll);
            up.next_z = z0 + nz;
            if started.elapsed() >= budget {
                break;
            }
        }
        let e_val = pollster::block_on(val.pop());
        let e_oom = pollster::block_on(oom.pop());
        if let Some(e) = e_oom {
            return Err(oom_err(&up.volume, e));
        }
        if let Some(e) = e_val {
            return Err(gpu_err("volume upload failed", e));
        }
        if up.next_z < nz_total {
            return Ok(false);
        }
        let view = up.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let raw_max = (!up.convert).then(|| up.volume.voxel_type().max_value());
        self.volume =
            Some(VolumeGpu { _texture: up.texture.clone(), view, dims: [d.x, d.y, d.z], world_size: up.volume.world_size(), raw_max });
        self.overlay.keep_only(d);
        self.bind_group = None;
        Ok(true)
    }

    fn ensure_bind_group(&mut self, device: &wgpu::Device) {
        if self.bind_group.is_some() {
            return;
        }
        let vol_view = self.volume.as_ref().map(|v| &v.view).unwrap_or(&self.dummy_view);
        let (label_view, color_view) = self.overlay.views();
        self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rvox bind group"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(vol_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.lut_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.samp_lin) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.samp_nn) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(label_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(color_view) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&self.crop_mask.1) },
            ],
        }));
    }

    fn uniforms(&self, size: (u32, u32), camera: &CameraState, s: &RenderSettings, srgb_target: bool) -> Uniforms {
        let aspect = size.0 as f32 / size.1 as f32;
        let right = camera.right().normalize_or_zero();
        let up = camera.up().normalize_or_zero();
        let fwd = camera.forward().normalize_or_zero();
        let (ortho, rs, us) = match camera.projection {
            Projection::Perspective => {
                let t = (camera.fov_y_deg.clamp(1.0, 170.0).to_radians() * 0.5).tan();
                (0.0, right * (t * aspect), up * t)
            }
            Projection::Orthographic => {
                let h = camera.ortho_height() * 0.5;
                (1.0, right * (h * aspect), up * h)
            }
        };
        let v4 = |v: glam::Vec3, w: f32| [v.x, v.y, v.z, w];
        let (world_size, inv_dims, step, ref_step, has_vol) = match &self.volume {
            Some(v) => {
                let dims = glam::Vec3::new(v.dims[0] as f32, v.dims[1] as f32, v.dims[2] as f32);
                let vox = v.world_size / dims;
                let m = vox.min_element().max(1e-9);
                (v.world_size, glam::Vec3::ONE / dims, m / s.quality.clamp(0.05, 16.0), m, true)
            }
            None => (glam::Vec3::ONE, glam::Vec3::ONE, 1.0, 1.0, false),
        };
        let cb = s.clip_box.normalized();
        let plane_n = s.clip_plane.normal.normalize_or(glam::Vec3::Z);
        let light = light_values(&s.lighting, right, up, fwd);
        let lo = s.window[0];
        let hi = s.window[1];
        let inv_range = 1.0 / (hi - lo).abs().max(1e-6) * if hi < lo { -1.0 } else { 1.0 };
        let mode = match s.mode {
            RenderMode::Composite => 0,
            RenderMode::Mip => 1,
            RenderMode::MinIp => 2,
            RenderMode::Average => 3,
            RenderMode::Isosurface => 4,
        };
        // The outside is dimmed in composite mode only.
        let outside = |c: &CropView| if s.mode == RenderMode::Composite { c.outside } else { 0.0 };
        let [crop_x, crop_y, crop_z] = self.crop.map_or([[0.0; 4]; 3], |c| c.rows);
        let c3 = |c: [f32; 3]| [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0), 1.0];
        Uniforms {
            eye: v4(camera.eye(), ortho),
            fwd: v4(fwd, 0.0),
            rs: v4(rs, 0.0),
            us: v4(us, 0.0),
            right: v4(right, 0.0),
            up: v4(up, 0.0),
            world_size: v4(world_size, 0.0),
            inv_dims: v4(inv_dims, 0.0),
            clip_min: v4(cb.min, 0.0),
            clip_max: v4(cb.max, 0.0),
            plane: v4(plane_n, s.clip_plane.offset),
            light: v4(light.direction, s.lighting.ambient),
            light2: [s.lighting.diffuse, s.lighting.specular, s.lighting.shininess.max(1.0), light.intensity],
            light_pos: v4(light.position, if light.point { 1.0 } else { 0.0 }),
            bg_top: c3(s.background.top),
            bg_bot: c3(s.background.bottom),
            p0: [step, ref_step, s.opacity_scale.max(0.0), s.iso_level],
            p1: [lo, inv_range, self.lut_len as f32, MAX_RAY_STEPS as f32],
            p2: [mode, s.jitter as u32, s.lighting.enabled as u32, (!srgb_target) as u32],
            p3: [
                size.0,
                size.1,
                (s.sampling == Sampling::Linear) as u32,
                (s.clip_plane.enabled as u32) | ((has_vol as u32) << 1),
            ],
            ov: [
                self.overlay.opacity(),
                f32::from(u8::from(self.overlay.labelled_only())),
                self.overlay.reduction().factor as f32,
                f32::from(u8::from(self.overlay.packed())),
            ],
            crop_x,
            crop_y,
            crop_z,
            crop_lo: self.crop.map_or([0.0; 4], |c| v4(c.lo, c.shape)),
            crop_hi: self.crop.map_or([0.0; 4], |c| v4(c.hi, outside(&c))),
            crop_eye: self.crop.map_or([0.0; 4], |c| v4(c.eye, 0.0)),
        }
    }

    fn check_size(device: &wgpu::Device, size: (u32, u32)) -> Result<()> {
        let max = device.limits().max_texture_dimension_2d;
        if size.0 == 0 || size.1 == 0 {
            return Err(Error::Gpu(format!("render size {}x{} is empty", size.0, size.1)));
        }
        if size.0 > max || size.1 > max {
            return Err(Error::Gpu(format!("render size {}x{} exceeds the GPU's 2-D texture limit of {max}", size.0, size.1)));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        camera: &CameraState,
        settings: &RenderSettings,
        extra: impl FnOnce(&mut wgpu::CommandEncoder),
    ) -> Result<()> {
        Self::check_size(device, size)?;
        self.ensure_bind_group(device);
        let pi = self.pipeline_index(device, format, self.overlay.visible(), self.crop.is_some());
        let u = self.uniforms(size, camera, settings, format.is_srgb());
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox render") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rvox volume pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_viewport(0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, size.0, size.1);
            pass.set_pipeline(&self.pipelines[pi].1);
            if let Some(bg) = &self.bind_group {
                pass.set_bind_group(0, bg, &[]);
            }
            pass.draw(0..3, 0..1);
        }
        extra(&mut enc);
        queue.submit([enc.finish()]);
        match pollster::block_on(scope.pop()) {
            Some(e) => Err(gpu_err("volume render failed", e)),
            None => Ok(()),
        }
    }

    /// Render into `target` (a view of a texture with the `target_format`
    /// given to [`new`](Self::new), at least `size` big, usage
    /// `RENDER_ATTACHMENT`). Submits its own command buffer.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        size: (u32, u32),
        camera: &CameraState,
        settings: &RenderSettings,
    ) -> Result<()> {
        let fmt = self.target_format;
        self.encode(device, queue, target, fmt, size, camera, settings, |_| {})
    }

    /// Offscreen render plus readback: 8-bit sRGB RGBA, row 0 at the top.
    /// Blocks until the GPU has finished (so its duration is the true frame time).
    pub fn render_to_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        camera: &CameraState,
        settings: &RenderSettings,
    ) -> Result<Frame> {
        Self::check_size(device, size)?;
        if self.headless.as_ref().map(|h| h.size) != Some(size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("rvox headless target"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HEADLESS_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
            let padded_row = (size.0 * 4).div_ceil(align) * align;
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rvox readback"),
                size: padded_row as u64 * size.1 as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.headless = Some(Headless { size, texture, view, buffer, padded_row });
        }
        let (view, tex, buf, padded) = {
            let h = self.headless.as_ref().expect("headless target was just created");
            (h.view.clone(), h.texture.clone(), h.buffer.clone(), h.padded_row)
        };
        self.encode(device, queue, &view, HEADLESS_FORMAT, size, camera, settings, |enc| {
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(size.1) },
                },
                wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            );
        })?;
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(60)) })
            .map_err(|e| gpu_err("waiting for the GPU (is the driver hung?)", e))?;
        match rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(gpu_err("could not read back the rendered image", e)),
            Err(_) => return Err(Error::Gpu("GPU readback callback never ran".into())),
        }
        let mut rgba = vec![0u8; size.0 as usize * size.1 as usize * 4];
        {
            let data = buf.slice(..).get_mapped_range().map_err(|e| gpu_err("could not map the readback buffer", e))?;
            let row = size.0 as usize * 4;
            for (y, out) in rgba.chunks_exact_mut(row).enumerate() {
                let s = y * padded as usize;
                out.copy_from_slice(&data[s..s + row]);
            }
        }
        buf.unmap();
        Frame::new(size.0, size.1, rgba)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Quat, Vec3};
    use std::f32::consts::FRAC_PI_2;
    use std::mem::offset_of;
    use wgpu::naga;

    const SHADER: &str = include_str!("shader.wgsl");

    /// Parse and validate the shader without a GPU, and compare the uniform struct of the shader
    /// with the Rust struct: same size, same members, same order, same byte offsets.
    #[test]
    fn shader_is_valid_and_uniforms_are_in_step() {
        let module = naga::front::wgsl::parse_str(SHADER).unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("shader is not valid: {e:?}"));
        for entry in ["vs_main", "fs_main"] {
            assert!(module.entry_points.iter().any(|e| e.name == entry), "{entry}");
        }
        let (_, ty) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("U")).expect("struct U");
        let naga::TypeInner::Struct { members, span } = &ty.inner else { panic!("U is not a struct") };
        macro_rules! fields {
            ($($f:ident),*) => { vec![$((stringify!($f), offset_of!(Uniforms, $f))),*] };
        }
        let rust = fields!(eye, fwd, rs, us, right, up, world_size, inv_dims, clip_min, clip_max, plane, light, light2, light_pos, bg_top, bg_bot, p0, p1, p2, p3, ov, crop_x, crop_y, crop_z, crop_lo, crop_hi, crop_eye);
        let wgsl: Vec<(&str, usize)> = members.iter().map(|m| (m.name.as_deref().unwrap_or(""), m.offset as usize)).collect();
        assert_eq!(wgsl, rust);
        assert_eq!(*span as usize, std::mem::size_of::<Uniforms>());
    }

    fn values(l: &Lighting, rotation: Quat) -> LightValues {
        let c = CameraState { rotation, ..Default::default() };
        light_values(l, c.right(), c.up(), c.forward())
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn camera_light_is_sent_unchanged() {
        let l = Lighting::default();
        for q in [Quat::IDENTITY, Quat::from_rotation_y(1.0), CameraState::default().rotation] {
            let v = values(&l, q);
            assert_eq!(v.direction, l.light_dir.normalize());
            assert_eq!((v.point, v.position, v.intensity), (false, Vec3::ZERO, 1.0));
        }
    }

    #[test]
    fn specimen_light_turns_against_the_camera() {
        let l = Lighting { light_dir: Vec3::X, space: LightSpace::Specimen, ..Default::default() };
        assert!(close(values(&l, Quat::IDENTITY).direction, Vec3::X), "from the right");
        // The camera turns 90 degrees about the vertical axis and now stands on the +X side.
        assert!(close(values(&l, Quat::from_rotation_y(FRAC_PI_2)).direction, Vec3::Z), "from the viewer");
        assert!(close(values(&l, Quat::from_rotation_y(-FRAC_PI_2)).direction, Vec3::NEG_Z), "from behind");
        // It is the inverse camera rotation for any orientation.
        let q = Quat::from_rotation_y(0.6) * Quat::from_rotation_x(-0.4);
        let l = Lighting { light_dir: Vec3::new(1.0, 2.0, -3.0), ..l };
        assert!(close(values(&l, q).direction, q.inverse() * l.light_dir.normalize()));
    }

    #[test]
    fn bad_light_values_are_repaired() {
        for dir in [Vec3::ZERO, Vec3::NAN, Vec3::new(f32::INFINITY, 0.0, 0.0)] {
            for space in [LightSpace::Camera, LightSpace::Specimen] {
                let v = values(&Lighting { light_dir: dir, space, ..Default::default() }, Quat::IDENTITY);
                assert!(close(v.direction, Vec3::Z), "{dir:?} {space:?} {v:?}");
            }
        }
        // A camera without a usable rotation must not give a NaN direction.
        let l = Lighting { space: LightSpace::Specimen, ..Default::default() };
        assert_eq!(light_values(&l, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO).direction, Vec3::Z);
        let intensity = |i: f32| values(&Lighting { intensity: i, ..Default::default() }, Quat::IDENTITY).intensity;
        assert_eq!(intensity(f32::NAN), 1.0);
        assert_eq!(intensity(f32::INFINITY), 1.0);
        assert_eq!(intensity(-2.0), 0.0);
        assert_eq!(intensity(99.0), Lighting::MAX_INTENSITY);
        assert_eq!(intensity(0.5), 0.5);
    }

    #[test]
    fn point_light_position() {
        let base = Lighting { light_dir: Vec3::new(0.0, 0.0, 5.0), point_distance: Some(2.0), ..Default::default() };
        let q = Quat::from_rotation_y(FRAC_PI_2);
        // Moves with the camera: the camera stands on the +X side, so "at the viewer" is world +X.
        let v = values(&base, q);
        assert!(v.point && close(v.position, Vec3::new(2.0, 0.0, 0.0)), "{v:?}");
        // Fixed to the specimen: stays on world +Z however the camera turns.
        let v = values(&Lighting { space: LightSpace::Specimen, ..base }, q);
        assert!(v.point && close(v.position, Vec3::new(0.0, 0.0, 2.0)), "{v:?}");
        // The distance is kept in the allowed range; a value that is not a number means "far".
        let far = |d: f32| values(&Lighting { point_distance: Some(d), ..base }, Quat::IDENTITY);
        assert!((far(0.0).position.length() - Lighting::POINT_DISTANCE_RANGE.0).abs() < 1e-5);
        assert!((far(1e9).position.length() - Lighting::POINT_DISTANCE_RANGE.1).abs() < 1e-5);
        assert!(!far(f32::NAN).point && !far(f32::INFINITY).point);
    }
}
