//! rvox-tf: transfer-function behaviour (curve evaluation, editing, LUT
//! baking, presets, colour maps, JSON, CTvox `.tf` import).
//!
//! The data types live in [`rvox_core::tf`]; this crate provides the logic.
//!
//! # Overview
//!
//! ```
//! use rvox_core::tf::{Curve, CurvePoint, CurveInterp};
//! let mut c = Curve::new(vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(1.0, 1.0)]);
//! c.interp = CurveInterp::Smooth;
//! assert!((rvox_tf::eval(&c, 0.5) - 0.5).abs() < 1e-6);
//!
//! // Editing (UI): all helpers keep the curve sorted with endpoints at x = 0 / 1.
//! let i = rvox_tf::insert_point(&mut c, 0.5, 0.9);
//! let i = rvox_tf::move_point(&mut c, i, 0.6, 0.8);
//! assert!(rvox_tf::remove_point(&mut c, i));
//!
//! // Presets and baking (renderer): straight-alpha linear RGBA.
//! let tf = rvox_tf::preset("Bone").unwrap();
//! let lut = rvox_tf::bake(&tf, 4096);
//! assert_eq!(lut.len(), 4096);
//! ```
//!
//! * Evaluation: [`eval`], [`sanitize`], [`sanitize_tf`]. Curves may be
//!   empty/unsorted/duplicated; evaluation never panics and returns a value
//!   in `[0,1]` (NaN input is treated as 0). Equal-x points make a step.
//! * Editing: [`insert_point`], [`move_point`], [`remove_point`].
//! * Baking: [`bake`] (`rgba = (r,g,b) * luminance`, `a = opacity`); about
//!   100 microseconds for 4096 entries, fine on every mouse move.
//! * Presets: [`presets`], [`preset`], [`preset_names`]; colour maps:
//!   [`colormap`] with [`ColorMap`].
//! * JSON: [`to_json`], [`from_json`] (sanitises), [`save`], [`load`].
//! * CTvox import: [`import_ctvox_tf`] and [`CTVOX_TF_FORMAT`] (documents
//!   the reverse-engineered layout).

use rvox_core::tf::{Curve, CurveInterp, CurvePoint, TfLut, TransferFunction};
use rvox_core::{Error, Result};
use std::path::Path;

// ---------------------------------------------------------------------------
// Evaluation
// ---------------------------------------------------------------------------

fn unit(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

/// A curve prepared for repeated evaluation (sorted finite points plus
/// monotone-cubic tangents).
struct Prepared {
    xs: Vec<f32>,
    ys: Vec<f32>,
    ms: Vec<f32>,
    smooth: bool,
}

impl Prepared {
    fn new(curve: &Curve) -> Self {
        let mut pts: Vec<CurvePoint> =
            curve.points.iter().copied().filter(|p| p.x.is_finite() && p.y.is_finite()).collect();
        if !pts.windows(2).all(|w| w[0].x <= w[1].x) {
            pts.sort_by(|a, b| a.x.total_cmp(&b.x));
        }
        let xs: Vec<f32> = pts.iter().map(|p| p.x).collect();
        let ys: Vec<f32> = pts.iter().map(|p| unit(p.y)).collect();
        let smooth = curve.interp == CurveInterp::Smooth && xs.len() >= 3;
        let ms = if smooth { tangents(&xs, &ys) } else { Vec::new() };
        Self { xs, ys, ms, smooth }
    }

    fn eval(&self, x: f32) -> f32 {
        let n = self.xs.len();
        if n == 0 {
            return 0.0;
        }
        let x = if x.is_nan() { 0.0 } else { x };
        // First index with xs[i] > x.
        let i = self.xs.partition_point(|&px| px <= x);
        if i == 0 {
            return self.ys[0];
        }
        if i >= n {
            return self.ys[n - 1];
        }
        let (x0, x1) = (self.xs[i - 1], self.xs[i]);
        let (y0, y1) = (self.ys[i - 1], self.ys[i]);
        let h = x1 - x0; // > 0 because xs[i-1] <= x < xs[i]
        let t = ((x - x0) / h).clamp(0.0, 1.0);
        let v = if self.smooth {
            let (t2, t3) = (t * t, t * t * t);
            (2.0 * t3 - 3.0 * t2 + 1.0) * y0
                + (t3 - 2.0 * t2 + t) * h * self.ms[i - 1]
                + (-2.0 * t3 + 3.0 * t2) * y1
                + (t3 - t2) * h * self.ms[i]
        } else {
            y0 + (y1 - y0) * t
        };
        unit(v)
    }
}

/// Fritsch-Carlson monotone tangents.
fn tangents(xs: &[f32], ys: &[f32]) -> Vec<f32> {
    let n = xs.len();
    let mut d = Vec::with_capacity(n - 1);
    for k in 0..n - 1 {
        let h = xs[k + 1] - xs[k];
        d.push(if h > 0.0 { (ys[k + 1] - ys[k]) / h } else { 0.0 });
    }
    let mut m = vec![0.0f32; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for k in 1..n - 1 {
        m[k] = if d[k - 1] * d[k] <= 0.0 { 0.0 } else { 0.5 * (d[k - 1] + d[k]) };
    }
    for k in 0..n - 1 {
        if d[k] == 0.0 {
            m[k] = 0.0;
            m[k + 1] = 0.0;
            continue;
        }
        let a = m[k] / d[k];
        let b = m[k + 1] / d[k];
        let s = a * a + b * b;
        if s > 9.0 {
            let tau = 3.0 / s.sqrt();
            m[k] = tau * a * d[k];
            m[k + 1] = tau * b * d[k];
        }
    }
    m
}

/// Evaluate `curve` at `x`. Clamps outside the first/last point, tolerates
/// empty, single-point, unsorted, duplicate-x and non-finite input, and
/// returns a value in `[0,1]`. `Smooth` is a monotone cubic (no overshoot).
pub fn eval(curve: &Curve, x: f32) -> f32 {
    // Fast path for tiny curves avoids allocation.
    match curve.points.as_slice() {
        [] => 0.0,
        [p] => {
            if p.y.is_finite() { unit(p.y) } else { 0.0 }
        }
        _ => Prepared::new(curve).eval(x),
    }
}

/// Make `curve` valid: drop non-finite points, clamp to `[0,1]`, sort by x,
/// and guarantee at least 2 points with first x = 0 and last x = 1.
pub fn sanitize(curve: &mut Curve) {
    curve.points.retain(|p| p.x.is_finite() && p.y.is_finite());
    for p in &mut curve.points {
        p.x = p.x.clamp(0.0, 1.0);
        p.y = p.y.clamp(0.0, 1.0);
    }
    curve.points.sort_by(|a, b| a.x.total_cmp(&b.x));
    match curve.points.len() {
        0 => {
            curve.points = vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(1.0, 0.0)];
            return;
        }
        1 => {
            let y = curve.points[0].y;
            curve.points = vec![CurvePoint::new(0.0, y), CurvePoint::new(1.0, y)];
            return;
        }
        _ => {}
    }
    if curve.points[0].x > 0.0 {
        let y = curve.points[0].y;
        curve.points.insert(0, CurvePoint::new(0.0, y));
    }
    let last = curve.points.len() - 1;
    if curve.points[last].x < 1.0 {
        let y = curve.points[last].y;
        curve.points.push(CurvePoint::new(1.0, y));
    }
}

/// [`sanitize`] all five curves of a transfer function.
pub fn sanitize_tf(tf: &mut TransferFunction) {
    sanitize(&mut tf.opacity);
    sanitize(&mut tf.red);
    sanitize(&mut tf.green);
    sanitize(&mut tf.blue);
    sanitize(&mut tf.luminance);
}

// ---------------------------------------------------------------------------
// Editing
// ---------------------------------------------------------------------------

fn clean_f(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

/// Insert a point at `(x, y)` (clamped to `[0,1]`), keeping the curve sorted
/// and the endpoints at the ends. Returns the index of the new point
/// (always an interior index, `1..len-1`).
pub fn insert_point(curve: &mut Curve, x: f32, y: f32) -> usize {
    if curve.points.len() < 2 {
        sanitize(curve);
    }
    let (x, y) = (clean_f(x), clean_f(y));
    let idx = curve.points.partition_point(|p| p.x < x).clamp(1, curve.points.len() - 1);
    curve.points.insert(idx, CurvePoint::new(x, y));
    idx
}

/// Move point `index` to `(x, y)`. Endpoints keep x = 0 / 1; interior
/// points cannot cross their neighbours. Returns the (unchanged) index; an
/// out-of-range index is a no-op.
pub fn move_point(curve: &mut Curve, index: usize, x: f32, y: f32) -> usize {
    let n = curve.points.len();
    if index >= n {
        return index;
    }
    let y = clean_f(y);
    let x = if index == 0 {
        0.0
    } else if index == n - 1 {
        1.0
    } else {
        let lo = curve.points[index - 1].x;
        let hi = curve.points[index + 1].x;
        clean_f(x).clamp(lo.min(hi), hi.max(lo))
    };
    curve.points[index] = CurvePoint::new(x, y);
    index
}

/// Remove an interior point. Returns false (and does nothing) for the
/// endpoints, an invalid index, or when only 2 points remain.
pub fn remove_point(curve: &mut Curve, index: usize) -> bool {
    let n = curve.points.len();
    if n <= 2 || index == 0 || index >= n - 1 {
        return false;
    }
    curve.points.remove(index);
    true
}

// ---------------------------------------------------------------------------
// Baking
// ---------------------------------------------------------------------------

/// Bake `tf` into a LUT of `len` entries (minimum 2). Entry `i` is the
/// straight-alpha linear RGBA `[r*l, g*l, b*l, opacity]` at intensity
/// `i / (len - 1)`.
pub fn bake(tf: &TransferFunction, len: usize) -> TfLut {
    let len = len.max(2);
    let curves = [
        Prepared::new(&tf.red),
        Prepared::new(&tf.green),
        Prepared::new(&tf.blue),
        Prepared::new(&tf.luminance),
        Prepared::new(&tf.opacity),
    ];
    let inv = 1.0 / (len - 1) as f32;
    let rgba = (0..len)
        .map(|i| {
            let x = if i == len - 1 { 1.0 } else { i as f32 * inv };
            let l = curves[3].eval(x);
            [curves[0].eval(x) * l, curves[1].eval(x) * l, curves[2].eval(x) * l, curves[4].eval(x)]
        })
        .collect();
    TfLut { rgba }
}

// ---------------------------------------------------------------------------
// Colour maps and presets
// ---------------------------------------------------------------------------

/// Built-in colour maps for [`colormap`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMap {
    Grey,
    Inverted,
    Viridis,
    CoolWarm,
    Rainbow,
    /// Black, red, yellow, white.
    Hot,
    /// Ivory-tinted greys.
    Ivory,
}

fn stops(map: ColorMap) -> &'static [[f32; 3]] {
    match map {
        ColorMap::Grey => &[[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
        ColorMap::Inverted => &[[1.0, 1.0, 1.0], [0.0, 0.0, 0.0]],
        ColorMap::Viridis => &[
            [0.267, 0.005, 0.329],
            [0.283, 0.141, 0.458],
            [0.254, 0.265, 0.530],
            [0.207, 0.372, 0.553],
            [0.164, 0.471, 0.558],
            [0.128, 0.567, 0.551],
            [0.135, 0.659, 0.518],
            [0.267, 0.749, 0.441],
            [0.478, 0.821, 0.320],
            [0.741, 0.873, 0.150],
            [0.993, 0.906, 0.144],
        ],
        ColorMap::CoolWarm => &[
            [0.230, 0.299, 0.754],
            [0.552, 0.691, 0.996],
            [0.865, 0.865, 0.865],
            [0.957, 0.604, 0.482],
            [0.706, 0.016, 0.150],
        ],
        ColorMap::Rainbow => &[
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
        ],
        ColorMap::Hot => &[[0.0, 0.0, 0.0], [0.9, 0.1, 0.0], [1.0, 0.8, 0.0], [1.0, 1.0, 1.0]],
        ColorMap::Ivory => &[[0.10, 0.09, 0.08], [0.93, 0.89, 0.78], [1.0, 0.98, 0.92]],
    }
}

/// Sample a colour map at `n_points` (minimum 2) evenly spaced positions.
/// Returns linear `(red, green, blue)` curves.
pub fn colormap(map: ColorMap, n_points: usize) -> (Curve, Curve, Curve) {
    let n = n_points.max(2);
    let s = stops(map);
    let mut ch = [Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n)];
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let f = t * (s.len() - 1) as f32;
        let k = (f.floor() as usize).min(s.len() - 2);
        let u = f - k as f32;
        for (c, v) in ch.iter_mut().enumerate() {
            v.push(CurvePoint::new(t, s[k][c] + (s[k + 1][c] - s[k][c]) * u));
        }
    }
    let [r, g, b] = ch;
    (Curve::new(r), Curve::new(g), Curve::new(b))
}

fn curve(pts: &[(f32, f32)]) -> Curve {
    Curve::new(pts.iter().map(|&(x, y)| CurvePoint::new(x, y)).collect())
}

fn mapped(name: &str, opacity: &[(f32, f32)], map: ColorMap) -> TransferFunction {
    let (red, green, blue) = colormap(map, 33);
    TransferFunction {
        name: name.into(),
        opacity: curve(opacity),
        red,
        green,
        blue,
        luminance: Curve::constant(1.0),
    }
}

fn rgb(name: &str, opacity: &[(f32, f32)], r: &[(f32, f32)], g: &[(f32, f32)], b: &[(f32, f32)]) -> TransferFunction {
    TransferFunction {
        name: name.into(),
        opacity: curve(opacity),
        red: curve(r),
        green: curve(g),
        blue: curve(b),
        luminance: Curve::constant(1.0),
    }
}

/// Names of the built-in presets, in [`presets`] order.
pub fn preset_names() -> Vec<String> {
    presets().into_iter().map(|p| p.name).collect()
}

/// Look a preset up by name (case-insensitive).
pub fn preset(name: &str) -> Option<TransferFunction> {
    presets().into_iter().find(|p| p.name.eq_ignore_ascii_case(name))
}

/// The built-in presets (at least 12), all sanitised.
pub fn presets() -> Vec<TransferFunction> {
    let ramp = [(0.0, 0.0), (1.0, 1.0)];
    let mut v = vec![
        mapped("Greyscale", &ramp, ColorMap::Grey),
        mapped("Inverted", &[(0.0, 1.0), (1.0, 0.0)], ColorMap::Inverted),
        // Ivory dense material, transparent soft tissue.
        mapped("Bone", &[(0.0, 0.0), (0.30, 0.0), (0.50, 0.55), (0.75, 0.95), (1.0, 1.0)], ColorMap::Ivory),
        rgb(
            "Soft tissue",
            &[(0.0, 0.0), (0.12, 0.0), (0.25, 0.25), (0.45, 0.35), (0.6, 0.0), (1.0, 0.0)],
            &[(0.0, 0.4), (0.3, 0.9), (1.0, 1.0)],
            &[(0.0, 0.2), (0.3, 0.55), (1.0, 0.9)],
            &[(0.0, 0.2), (0.3, 0.45), (1.0, 0.8)],
        ),
        mapped("Hot metal", &[(0.0, 0.0), (0.15, 0.0), (0.6, 0.6), (1.0, 1.0)], ColorMap::Hot),
        mapped("Viridis-like", &[(0.0, 0.0), (0.1, 0.05), (1.0, 0.9)], ColorMap::Viridis),
        mapped("Cool-warm", &[(0.0, 0.0), (0.2, 0.0), (0.5, 0.3), (1.0, 0.9)], ColorMap::CoolWarm),
        mapped("Rainbow", &[(0.0, 0.0), (0.1, 0.1), (1.0, 0.9)], ColorMap::Rainbow),
        // X-ray film: dense = dark, summed look.
        mapped("X-ray film", &[(0.0, 0.0), (1.0, 0.35)], ColorMap::Inverted),
        mapped("Dense only", &[(0.0, 0.0), (0.68, 0.0), (0.72, 1.0), (1.0, 1.0)], ColorMap::Grey),
        mapped("One peak", &[(0.0, 0.0), (0.35, 0.0), (0.5, 1.0), (0.65, 0.0), (1.0, 0.0)], ColorMap::Viridis),
        rgb(
            "Two peaks",
            &[(0.0, 0.0), (0.2, 0.0), (0.3, 0.6), (0.4, 0.0), (0.65, 0.0), (0.78, 1.0), (0.9, 0.0), (1.0, 0.0)],
            &[(0.0, 0.2), (0.4, 0.2), (0.6, 1.0), (1.0, 1.0)],
            &[(0.0, 0.5), (0.4, 0.6), (0.6, 0.9), (1.0, 0.9)],
            &[(0.0, 1.0), (0.4, 0.9), (0.6, 0.2), (1.0, 0.2)],
        ),
        mapped(
            "Translucent shell",
            &[(0.0, 0.0), (0.2, 0.0), (0.3, 0.12), (0.6, 0.06), (0.8, 0.5), (1.0, 0.9)],
            ColorMap::CoolWarm,
        ),
    ];
    for p in &mut v {
        sanitize_tf(p);
    }
    v
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

/// Serialise a transfer function as pretty JSON.
pub fn to_json(tf: &TransferFunction) -> String {
    serde_json::to_string_pretty(tf).unwrap_or_else(|_| "{}".into())
}

/// Parse JSON and sanitise the result.
pub fn from_json(s: &str) -> Result<TransferFunction> {
    let mut tf: TransferFunction =
        serde_json::from_str(s).map_err(|e| Error::invalid(format!("transfer function JSON: {e}")))?;
    sanitize_tf(&mut tf);
    Ok(tf)
}

/// Write `tf` as JSON to `path`.
pub fn save(path: &Path, tf: &TransferFunction) -> Result<()> {
    std::fs::write(path, to_json(tf)).map_err(|e| Error::io(path, e))
}

/// Load a JSON transfer function from `path`.
pub fn load(path: &Path) -> Result<TransferFunction> {
    let s = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    from_json(&s)
}

// ---------------------------------------------------------------------------
// CTvox .tf import
// ---------------------------------------------------------------------------

/// Reverse-engineered layout of CTvox `.tf` files (all little-endian),
/// derived from 26 sample files:
///
/// ```text
/// "tf"            2 bytes magic
/// u16             version = 1
/// u8              0x17 (constant in all samples; meaning unknown)
/// 4 x curve:
///   u8            smooth flag (0 = linear, 1 = smooth); curve 0's flag is
///                 the byte right after the constant above
///   u8            point count n
///   n x (f32 x, f32 y)
/// ```
///
/// Curve order is red, green, blue, opacity (identified from the
/// `0 red-green-blue*.tf` / `0 blue-green-red*.tf` test files). The file ends
/// exactly after the last point. CTvox has no luminance curve, so luminance
/// is imported as constant 1. The smooth-flag reading is the least certain
/// part (the flags only vary in 2 of the samples).
pub const CTVOX_TF_FORMAT: &str = "tf, u16 version=1, u8 0x17, 4 x [u8 smooth, u8 n, n x (f32 x, f32 y)]; R,G,B,opacity";

/// Best-effort import of a CTvox `.tf` file. Anything that does not match
/// the known layout exactly returns [`Error::Unsupported`].
pub fn import_ctvox_tf(bytes: &[u8], name: &str) -> Result<TransferFunction> {
    let bad = |why: &str| Error::unsupported(format!("CTvox .tf file '{name}': {why}"));
    if bytes.len() < 6 || &bytes[0..2] != b"tf" {
        return Err(bad("missing 'tf' signature"));
    }
    let version = u16::from_le_bytes([bytes[2], bytes[3]]);
    if version != 1 {
        return Err(bad(&format!("unknown version {version}")));
    }
    if bytes[4] != 0x17 {
        return Err(bad(&format!("unknown header byte 0x{:02x}", bytes[4])));
    }
    let mut pos = 5;
    let mut curves = Vec::with_capacity(4);
    for k in 0..4 {
        let Some(&flag) = bytes.get(pos) else { return Err(bad("truncated")) };
        let Some(&count) = bytes.get(pos + 1) else { return Err(bad("truncated")) };
        if flag > 1 {
            return Err(bad(&format!("unknown curve flag {flag} on curve {k}")));
        }
        let n = count as usize;
        if n < 2 {
            return Err(bad("curve with fewer than 2 points"));
        }
        pos += 2;
        let end = pos + n * 8;
        if end > bytes.len() {
            return Err(bad("truncated"));
        }
        let mut pts = Vec::with_capacity(n);
        for rec in bytes[pos..end].as_chunks::<8>().0 {
            let x = f32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]);
            let y = f32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]);
            let ok = |v: f32| v.is_finite() && (-0.001..=1.001).contains(&v);
            if !ok(x) || !ok(y) {
                return Err(bad("point value out of range"));
            }
            pts.push(CurvePoint::new(x, y));
        }
        pos = end;
        let mut c = Curve::new(pts);
        if flag == 1 {
            c.interp = CurveInterp::Smooth;
        }
        curves.push(c);
    }
    if pos != bytes.len() {
        return Err(bad("unexpected trailing data"));
    }
    let opacity = curves.pop().unwrap_or_else(|| Curve::constant(1.0));
    let blue = curves.pop().unwrap_or_else(|| Curve::constant(1.0));
    let green = curves.pop().unwrap_or_else(|| Curve::constant(1.0));
    let red = curves.pop().unwrap_or_else(|| Curve::constant(1.0));
    let mut tf = TransferFunction { name: name.into(), opacity, red, green, blue, luminance: Curve::constant(1.0) };
    sanitize_tf(&mut tf);
    Ok(tf)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 40) as f32) / (1u64 << 24) as f32
        }
    }

    fn c(pts: &[(f32, f32)]) -> Curve {
        curve(pts)
    }

    fn valid(c: &Curve) -> bool {
        c.points.len() >= 2
            && c.points[0].x == 0.0
            && c.points.last().unwrap().x == 1.0
            && c.points.windows(2).all(|w| w[0].x <= w[1].x)
            && c.points.iter().all(|p| (0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y))
    }

    #[test]
    fn eval_linear() {
        let k = c(&[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]);
        assert_eq!(eval(&k, 0.0), 0.0);
        assert!((eval(&k, 0.25) - 0.5).abs() < 1e-6);
        assert!((eval(&k, 0.5) - 1.0).abs() < 1e-6);
        assert!((eval(&k, 0.75) - 0.5).abs() < 1e-6);
        assert_eq!(eval(&k, -3.0), 0.0);
        assert_eq!(eval(&k, 9.0), 0.0);
    }

    #[test]
    fn eval_clamps_before_first_and_after_last() {
        let k = c(&[(0.2, 0.3), (0.6, 0.9)]);
        assert!((eval(&k, 0.0) - 0.3).abs() < 1e-6);
        assert!((eval(&k, 1.0) - 0.9).abs() < 1e-6);
    }

    #[test]
    fn eval_degenerate() {
        assert_eq!(eval(&c(&[]), 0.5), 0.0);
        assert_eq!(eval(&c(&[(0.3, 0.7)]), 0.9), 0.7);
        assert_eq!(eval(&c(&[(0.3, 7.0)]), 0.9), 1.0);
        let unsorted = c(&[(1.0, 1.0), (0.0, 0.0)]);
        assert!((eval(&unsorted, 0.25) - 0.25).abs() < 1e-6);
        let nan = c(&[(0.0, f32::NAN), (0.5, 0.5), (f32::NAN, 1.0), (1.0, 1.0)]);
        assert!(eval(&nan, 0.25).is_finite());
        assert!(eval(&unsorted, f32::NAN).is_finite());
        assert!(eval(&unsorted, f32::INFINITY).is_finite());
    }

    #[test]
    fn eval_duplicate_x_is_step() {
        let k = c(&[(0.0, 0.0), (0.5, 0.0), (0.5, 1.0), (1.0, 1.0)]);
        assert_eq!(eval(&k, 0.49), 0.0);
        assert_eq!(eval(&k, 0.51), 1.0);
        let mut s = k.clone();
        s.interp = CurveInterp::Smooth;
        assert!(eval(&s, 0.49) <= 1e-6);
        assert!(eval(&s, 0.51) >= 1.0 - 1e-6);
    }

    #[test]
    fn eval_output_clamped() {
        let k = c(&[(0.0, -5.0), (1.0, 5.0)]);
        for i in 0..=10 {
            let v = eval(&k, i as f32 / 10.0);
            assert!((0.0..=1.0).contains(&v));
        }
    }

    #[test]
    fn smooth_hits_points_and_is_monotone() {
        let mut k = c(&[(0.0, 0.0), (0.1, 0.05), (0.5, 0.9), (0.55, 0.92), (1.0, 1.0)]);
        k.interp = CurveInterp::Smooth;
        for p in &k.points {
            assert!((eval(&k, p.x) - p.y).abs() < 1e-5);
        }
        let mut prev = -1.0;
        for i in 0..=1000 {
            let v = eval(&k, i as f32 / 1000.0);
            assert!(v >= prev - 1e-6, "not monotone at {i}");
            prev = v;
        }
    }

    #[test]
    fn smooth_no_overshoot_random() {
        let mut rng = Rng(7);
        for _ in 0..200 {
            let n = 3 + (rng.next() * 6.0) as usize;
            let mut ys: Vec<f32> = (0..n).map(|_| rng.next()).collect();
            ys.sort_by(f32::total_cmp);
            let mut xs: Vec<f32> = (0..n).map(|_| rng.next()).collect();
            xs.sort_by(f32::total_cmp);
            let mut k = Curve::new(xs.iter().zip(&ys).map(|(&x, &y)| CurvePoint::new(x, y)).collect());
            k.interp = CurveInterp::Smooth;
            let mut prev = -1.0;
            for i in 0..=200 {
                let v = eval(&k, i as f32 / 200.0);
                assert!(v >= prev - 1e-5);
                assert!(v >= ys[0] - 1e-5 && v <= ys[n - 1] + 1e-5);
                prev = v;
            }
        }
    }

    #[test]
    fn smooth_two_points_is_linear() {
        let mut k = Curve::ramp();
        k.interp = CurveInterp::Smooth;
        assert!((eval(&k, 0.3) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn sanitize_cases() {
        let mut k = c(&[]);
        sanitize(&mut k);
        assert!(valid(&k));
        let mut k = c(&[(0.4, 0.5)]);
        sanitize(&mut k);
        assert!(valid(&k));
        assert_eq!(k.points.len(), 2);
        let mut k = c(&[(0.9, 2.0), (f32::NAN, 0.5), (0.2, -1.0), (0.5, f32::INFINITY)]);
        sanitize(&mut k);
        assert!(valid(&k));
        assert_eq!(k.points.len(), 4); // 0.2, 0.9 + added endpoints
        let mut k = c(&[(0.0, 0.0), (1.0, 1.0)]);
        sanitize(&mut k);
        assert_eq!(k, Curve::ramp());
        let mut tf = TransferFunction { red: c(&[]), ..Default::default() };
        sanitize_tf(&mut tf);
        assert!(valid(&tf.red));
    }

    #[test]
    fn editing_basic() {
        let mut k = Curve::ramp();
        let i = insert_point(&mut k, 0.5, 0.2);
        assert_eq!(i, 1);
        assert_eq!(k.points.len(), 3);
        let i = move_point(&mut k, i, 5.0, 0.4);
        assert_eq!(k.points[i].x, 1.0); // clamped to the right neighbour
        move_point(&mut k, 0, 0.7, 0.1);
        assert_eq!(k.points[0], CurvePoint::new(0.0, 0.1));
        move_point(&mut k, 2, 0.1, 0.1);
        assert_eq!(k.points[2].x, 1.0);
        assert!(!remove_point(&mut k, 0));
        assert!(!remove_point(&mut k, 2));
        assert!(!remove_point(&mut k, 99));
        assert!(remove_point(&mut k, 1));
        assert!(!remove_point(&mut k, 1));
        assert_eq!(move_point(&mut k, 50, 0.5, 0.5), 50);
        let mut e = c(&[]);
        insert_point(&mut e, 0.5, 0.5);
        assert!(valid(&e));
    }

    #[test]
    fn editing_random_invariants() {
        let mut rng = Rng(12345);
        let mut k = Curve::ramp();
        for step in 0..5000 {
            let r = rng.next();
            let n = k.points.len();
            match (rng.next() * 3.0) as u32 {
                0 => {
                    let i = insert_point(&mut k, rng.next() * 1.4 - 0.2, rng.next() * 1.4 - 0.2);
                    assert!(i >= 1 && i < k.points.len() - 1);
                }
                1 => {
                    let idx = (r * (n + 1) as f32) as usize;
                    move_point(&mut k, idx, rng.next() * 1.6 - 0.3, rng.next() * 1.6 - 0.3);
                }
                _ => {
                    let idx = (r * (n + 1) as f32) as usize;
                    let before = k.points.len();
                    let ok = remove_point(&mut k, idx);
                    assert_eq!(ok, k.points.len() == before - 1);
                }
            }
            assert!(valid(&k), "invalid at step {step}: {:?}", k.points);
        }
    }

    #[test]
    fn bake_endpoints_and_len() {
        let tf = TransferFunction::default();
        let lut = bake(&tf, 4096);
        assert_eq!(lut.len(), 4096);
        assert_eq!(lut.rgba[0], [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(lut.rgba[4095], [1.0, 1.0, 1.0, 1.0]);
        assert!((lut.rgba[2048][3] - 2048.0 / 4095.0).abs() < 1e-5);
        assert_eq!(bake(&tf, 0).len(), 2);
    }

    #[test]
    fn bake_applies_luminance() {
        let tf = TransferFunction { luminance: Curve::constant(0.5), ..Default::default() };
        let lut = bake(&tf, 3);
        assert_eq!(lut.rgba[2], [0.5, 0.5, 0.5, 1.0]);
    }

    #[test]
    fn presets_sane() {
        let ps = presets();
        assert!(ps.len() >= 12);
        for name in [
            "Greyscale", "Inverted", "Bone", "Soft tissue", "Hot metal", "Viridis-like", "Cool-warm", "Rainbow",
            "X-ray film", "Dense only", "One peak", "Two peaks", "Translucent shell",
        ] {
            assert!(preset(name).is_some(), "missing {name}");
        }
        assert!(preset("bone").is_some());
        assert!(preset("nope").is_none());
        let mut seen = std::collections::HashSet::new();
        for p in &ps {
            assert!(seen.insert(p.name.clone()), "duplicate name");
            for k in [&p.opacity, &p.red, &p.green, &p.blue, &p.luminance] {
                assert!(valid(k), "{} invalid", p.name);
            }
            let lut = bake(p, 256);
            assert!(lut.rgba.iter().any(|v| v[3] > 0.0), "{} opacity all zero", p.name);
            assert!(lut.rgba.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        }
        assert_eq!(preset_names().len(), ps.len());
    }

    #[test]
    fn colormaps() {
        for m in [ColorMap::Grey, ColorMap::Viridis, ColorMap::CoolWarm, ColorMap::Rainbow, ColorMap::Hot] {
            let (r, g, b) = colormap(m, 16);
            assert_eq!(r.points.len(), 16);
            assert!(valid(&r) && valid(&g) && valid(&b));
        }
        let (r, _, _) = colormap(ColorMap::Grey, 0);
        assert_eq!(r.points.len(), 2);
        let (r, g, b) = colormap(ColorMap::Inverted, 2);
        assert_eq!((r.points[0].y, g.points[1].y, b.points[1].y), (1.0, 0.0, 0.0));
    }

    #[test]
    fn json_round_trip() {
        let mut tf = preset("Two peaks").unwrap();
        tf.opacity.interp = CurveInterp::Smooth;
        let back = from_json(&to_json(&tf)).unwrap();
        assert_eq!(tf, back);
        assert!(from_json("not json").is_err());
        let messy = r#"{"name":"x","opacity":{"points":[]},"red":{"points":[{"x":2,"y":3}]},
            "green":{"points":[]},"blue":{"points":[]},"luminance":{"points":[]}}"#;
        let t = from_json(messy).unwrap();
        assert!(valid(&t.red) && valid(&t.opacity));
    }

    #[test]
    fn save_load() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a b.json");
        let tf = preset("Bone").unwrap();
        save(&p, &tf).unwrap();
        assert_eq!(load(&p).unwrap(), tf);
        assert!(matches!(load(&dir.path().join("missing.json")), Err(Error::Io { .. })));
    }

    /// Bytes of a CTvox-style `.tf` file built from curves (smooth flag, points), in the
    /// file's curve order red, green, blue, opacity. Synthetic test data: no third-party
    /// sample files are stored in this repository.
    fn tf_bytes(curves: [(bool, &[(f32, f32)]); 4]) -> Vec<u8> {
        let mut b = vec![b't', b'f', 0x01, 0x00, 0x17];
        for (smooth, pts) in curves {
            b.push(smooth as u8);
            b.push(pts.len() as u8);
            for (x, y) in pts {
                b.extend_from_slice(&x.to_le_bytes());
                b.extend_from_slice(&y.to_le_bytes());
            }
        }
        b
    }

    /// One opacity peak, linear curves (4, 5, 4 and 3 points).
    fn one_peak() -> Vec<u8> {
        tf_bytes([
            (false, &[(0.0, 0.0), (0.278, 0.996), (0.627, 0.0), (1.0, 0.0)]),
            (false, &[(0.0, 0.0), (0.118, 0.0), (0.404, 1.0), (0.66, 0.0), (1.0, 0.0)]),
            (false, &[(0.0, 0.0), (0.34, 0.0), (0.547, 1.0), (1.0, 1.0)]),
            (false, &[(0.0, 0.0), (0.144, 0.0), (1.0, 1.0)]),
        ])
    }

    /// Smooth colour curves (6, 7 and 4 points) with a linear opacity curve.
    fn smooth_sample() -> Vec<u8> {
        tf_bytes([
            (true, &[(0.0, 0.0), (0.075, 0.58), (0.33, 0.37), (0.57, 0.03), (0.8, 0.49), (1.0, 1.0)]),
            (true, &[(0.0, 0.0), (0.1, 0.2), (0.25, 0.6), (0.4, 0.3), (0.6, 0.9), (0.8, 0.5), (1.0, 1.0)]),
            (true, &[(0.0, 0.0), (0.3, 0.8), (0.7, 0.2), (1.0, 1.0)]),
            (false, &[(0.0, 0.0), (0.17, 0.0), (1.0, 1.0)]),
        ])
    }

    #[test]
    fn import_one_peak() {
        let tf = import_ctvox_tf(&one_peak(), "1-peak").unwrap();
        assert_eq!(tf.name, "1-peak");
        assert_eq!(tf.red.points.len(), 4);
        assert!((tf.red.points[1].x - 0.278).abs() < 1e-3);
        assert!((tf.red.points[1].y - 0.996).abs() < 1e-3);
        assert_eq!(tf.green.points.len(), 5);
        assert_eq!(tf.blue.points.len(), 4);
        assert_eq!(tf.opacity.points.len(), 3);
        assert!((tf.opacity.points[1].x - 0.144).abs() < 1e-3);
        assert_eq!(tf.red.interp, CurveInterp::Linear);
        assert_eq!(tf.luminance, Curve::constant(1.0));
    }

    #[test]
    fn import_smooth_flags() {
        let tf = import_ctvox_tf(&smooth_sample(), "smooth").unwrap();
        assert_eq!(tf.red.points.len(), 6);
        assert_eq!(tf.green.points.len(), 7);
        assert_eq!(tf.blue.points.len(), 4);
        assert_eq!(tf.opacity.points.len(), 3);
        assert_eq!(tf.red.interp, CurveInterp::Smooth);
        assert_eq!(tf.green.interp, CurveInterp::Smooth);
        assert_eq!(tf.blue.interp, CurveInterp::Smooth);
        assert_eq!(tf.opacity.interp, CurveInterp::Linear);
    }

    #[test]
    fn import_rejects_garbage() {
        let u = |r: Result<TransferFunction>| matches!(r, Err(Error::Unsupported(_)));
        assert!(u(import_ctvox_tf(&[], "x")));
        assert!(u(import_ctvox_tf(b"xx\x01\x00\x17\x00", "x")));
        let mut b = one_peak();
        b[2] = 2;
        assert!(u(import_ctvox_tf(&b, "x")));
        let mut b = one_peak();
        b[4] = 0x18;
        assert!(u(import_ctvox_tf(&b, "x")));
        assert!(u(import_ctvox_tf(&one_peak()[..100], "x")));
        let mut b = one_peak();
        b.push(0);
        assert!(u(import_ctvox_tf(&b, "x")));
        let mut b = one_peak();
        b[7..11].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(u(import_ctvox_tf(&b, "x")));
        // Fuzz: random mutations never panic.
        let mut rng = Rng(99);
        for _ in 0..2000 {
            let mut b = smooth_sample();
            for _ in 0..3 {
                let i = (rng.next() * b.len() as f32) as usize % b.len();
                b[i] = (rng.next() * 256.0) as u8;
            }
            let cut = (rng.next() * b.len() as f32) as usize + 1;
            let _ = import_ctvox_tf(&b[..cut.min(b.len())], "x");
        }
    }

    #[test]
    fn import_all_sample_files_if_present() {
        // Optional: point RVOX_CTVOX_TF_DIR at a folder of real CTvox .tf files to check them all.
        let Some(dir) = std::env::var_os("RVOX_CTVOX_TF_DIR") else { return };
        let Ok(rd) = std::fs::read_dir(Path::new(&dir)) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("tf") {
                continue;
            }
            let bytes = std::fs::read(&p).unwrap();
            let name = p.file_stem().unwrap().to_string_lossy().to_string();
            let tf = import_ctvox_tf(&bytes, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
            for k in [&tf.opacity, &tf.red, &tf.green, &tf.blue] {
                assert!(valid(k), "{name}");
            }
            assert_eq!(bake(&tf, 64).len(), 64);
        }
    }
}
