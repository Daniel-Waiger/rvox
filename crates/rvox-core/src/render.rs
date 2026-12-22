use glam::Vec3;
use serde::{Deserialize, Serialize};

/// How samples along a ray are combined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RenderMode {
    /// Front-to-back alpha compositing through the transfer function.
    #[default]
    Composite,
    /// Maximum intensity projection.
    Mip,
    /// Minimum intensity projection.
    MinIp,
    /// Mean intensity along the ray (X-ray like).
    Average,
    /// First crossing of `iso_level`, shaded as a surface.
    Isosurface,
}

/// Voxel interpolation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Sampling {
    Nearest,
    #[default]
    Linear,
}

/// Phong lighting from the intensity gradient.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lighting {
    pub enabled: bool,
    pub ambient: f32,
    pub diffuse: f32,
    pub specular: f32,
    pub shininess: f32,
    /// Direction *towards* the light in view space (headlight = +Z).
    pub light_dir: Vec3,
}

impl Default for Lighting {
    fn default() -> Self {
        Self { enabled: true, ambient: 0.35, diffuse: 0.7, specular: 0.25, shininess: 24.0, light_dir: Vec3::new(0.3, 0.4, 1.0) }
    }
}

/// Axis-aligned clipping box in volume coordinates `[0,1]^3`.
/// Only voxels inside are rendered.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipBox {
    pub min: Vec3,
    pub max: Vec3,
}

impl Default for ClipBox {
    fn default() -> Self {
        Self { min: Vec3::ZERO, max: Vec3::ONE }
    }
}

impl ClipBox {
    /// Ordered, clamped to `[0,1]` copy.
    pub fn normalized(&self) -> Self {
        let a = self.min.min(self.max).clamp(Vec3::ZERO, Vec3::ONE);
        let b = self.min.max(self.max).clamp(Vec3::ZERO, Vec3::ONE);
        Self { min: a, max: b }
    }
    pub fn is_full(&self) -> bool {
        let n = self.normalized();
        n.min == Vec3::ZERO && n.max == Vec3::ONE
    }
}

/// Arbitrary cutting plane in world space. Points with
/// `dot(normal, p) > offset` are removed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipPlane {
    pub enabled: bool,
    /// Unit normal in world space.
    pub normal: Vec3,
    /// Signed distance of the plane from the world origin along `normal`.
    pub offset: f32,
}

impl Default for ClipPlane {
    fn default() -> Self {
        Self { enabled: false, normal: Vec3::Z, offset: 0.0 }
    }
}

/// Vertical background gradient, sRGB components in `[0,1]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Background {
    pub top: [f32; 3],
    pub bottom: [f32; 3],
}

impl Default for Background {
    fn default() -> Self {
        Self { top: [0.0; 3], bottom: [0.0; 3] }
    }
}

/// Everything the renderer needs besides volume, LUT and camera.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderSettings {
    pub mode: RenderMode,
    pub sampling: Sampling,
    /// Ray samples per voxel (1.0 = one sample per voxel edge). Typical
    /// range 0.25 (draft) .. 4.0 (final). Opacity is corrected for step size.
    pub quality: f32,
    /// Intensity window `[lo, hi]` in normalised intensity. The renderer
    /// remaps `t = clamp((v - lo) / (hi - lo))` before the LUT lookup.
    pub window: [f32; 2],
    /// Global multiplier on transfer-function opacity.
    pub opacity_scale: f32,
    /// Iso level (normalised intensity, after windowing) for `Isosurface`.
    pub iso_level: f32,
    pub lighting: Lighting,
    pub clip_box: ClipBox,
    pub clip_plane: ClipPlane,
    pub background: Background,
    /// Jitter ray start positions to hide wood-grain banding.
    pub jitter: bool,
    /// Overlay toggles (drawn by the UI, burnt into exports by rvox-export).
    pub show_bbox: bool,
    pub show_axes: bool,
    pub show_scale_bar: bool,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            mode: RenderMode::Composite,
            sampling: Sampling::Linear,
            quality: 1.0,
            window: [0.0, 1.0],
            opacity_scale: 1.0,
            iso_level: 0.5,
            lighting: Lighting::default(),
            clip_box: ClipBox::default(),
            clip_plane: ClipPlane::default(),
            background: Background::default(),
            jitter: true,
            show_bbox: true,
            show_axes: true,
            show_scale_bar: true,
        }
    }
}
