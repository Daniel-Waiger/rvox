use serde::{Deserialize, Serialize};

/// One control point of a transfer-function curve. `x` = normalised
/// intensity in `[0,1]`, `y` = curve value in `[0,1]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub x: f32,
    pub y: f32,
}

impl CurvePoint {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Interpolation between control points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CurveInterp {
    #[default]
    Linear,
    /// Monotone cubic (no overshoot).
    Smooth,
}

/// A 1-D curve defined by control points sorted by `x`.
/// Evaluation (clamping outside the first/last point) lives in `rvox-tf`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub points: Vec<CurvePoint>,
    #[serde(default)]
    pub interp: CurveInterp,
}

impl Curve {
    pub fn new(points: Vec<CurvePoint>) -> Self {
        Self { points, interp: CurveInterp::Linear }
    }
    /// Constant curve.
    pub fn constant(y: f32) -> Self {
        Self::new(vec![CurvePoint::new(0.0, y), CurvePoint::new(1.0, y)])
    }
    /// Identity ramp from (0,0) to (1,1).
    pub fn ramp() -> Self {
        Self::new(vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(1.0, 1.0)])
    }
}

/// Transfer function: maps normalised intensity to colour and opacity.
///
/// Final colour = `(red, green, blue) * luminance`, final alpha = `opacity`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransferFunction {
    pub name: String,
    pub opacity: Curve,
    pub red: Curve,
    pub green: Curve,
    pub blue: Curve,
    pub luminance: Curve,
}

impl Default for TransferFunction {
    /// Greyscale ramp: opacity and colour rise linearly with intensity.
    fn default() -> Self {
        Self {
            name: "Greyscale".into(),
            opacity: Curve::ramp(),
            red: Curve::ramp(),
            green: Curve::ramp(),
            blue: Curve::ramp(),
            luminance: Curve::constant(1.0),
        }
    }
}

/// Baked lookup table: `rgba[i]` is the straight-alpha linear RGBA for
/// normalised intensity `i / (len - 1)`. Typical length 256..=4096.
#[derive(Clone, Debug, PartialEq)]
pub struct TfLut {
    pub rgba: Vec<[f32; 4]>,
}

impl TfLut {
    /// Greyscale ramp LUT (used before a real transfer function is baked).
    pub fn grey_ramp(len: usize) -> Self {
        let len = len.max(2);
        let rgba = (0..len)
            .map(|i| {
                let t = i as f32 / (len - 1) as f32;
                [t, t, t, t]
            })
            .collect();
        Self { rgba }
    }
    pub fn len(&self) -> usize {
        self.rgba.len()
    }
    pub fn is_empty(&self) -> bool {
        self.rgba.is_empty()
    }
    /// Nearest-entry lookup for normalised intensity `t`.
    pub fn sample(&self, t: f32) -> [f32; 4] {
        if self.rgba.is_empty() {
            return [0.0; 4];
        }
        let i = (t.clamp(0.0, 1.0) * (self.rgba.len() - 1) as f32).round() as usize;
        self.rgba[i]
    }
}
