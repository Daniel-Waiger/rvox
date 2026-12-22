//! Text output: unit formatting, one-line summaries, CSV / TSV export.

use crate::model::*;
use rvox_core::{Error, Result};
use rvox_proc::Axis;
use std::path::Path;

/// `x` with `sig` significant digits, no trailing zeros, no exponent.
pub(crate) fn sig(x: f64, sig: i32) -> String {
    if !x.is_finite() {
        return "n/a".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    let digits = x.abs().log10().floor() as i32;
    let decimals = (sig - 1 - digits).clamp(0, 12) as usize;
    let s = format!("{x:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// Length with automatic unit: `< 1 µm` in nm, `< 1000 µm` in µm, else mm (4 significant digits).
pub fn format_length(um: f64) -> String {
    let a = um.abs();
    if !um.is_finite() {
        "n/a".into()
    } else if a < 1.0 {
        format!("{} nm", sig(um * 1000.0, 4))
    } else if a < 1000.0 {
        format!("{} \u{b5}m", sig(um, 4))
    } else {
        format!("{} mm", sig(um / 1000.0, 4))
    }
}

/// Area with automatic unit: `< 1 mm²` in µm², else mm² (4 significant digits).
pub fn format_area(um2: f64) -> String {
    if !um2.is_finite() {
        "n/a".into()
    } else if um2.abs() < 1.0e6 {
        format!("{} \u{b5}m\u{b2}", sig(um2, 4))
    } else {
        format!("{} mm\u{b2}", sig(um2 / 1.0e6, 4))
    }
}

/// Plane name of a slice along `axis`: Z -> "XY", Y -> "XZ", X -> "YZ".
pub fn plane_name(axis: Axis) -> &'static str {
    match axis {
        Axis::Z => "XY",
        Axis::Y => "XZ",
        Axis::X => "YZ",
    }
}

/// One-line human summary, e.g. `Line  12.34 µm  angle 45°  mean 120.5 (n=18)`.
pub fn summary(m: &Measurement) -> String {
    let mut s = m.kind.label().to_string();
    if let Some(l) = m.length_um {
        s += &format!("  {}{}", if m.area_um2.is_some() { "perimeter " } else { "" }, format_length(l));
    }
    if let Some(a) = m.area_um2 {
        s += &format!("  area {}", format_area(a));
    }
    if let Some(a) = m.angle_deg {
        s += &format!("  angle {}\u{b0}", sig(a, 3));
    }
    if let Some(mean) = m.mean {
        s += &format!("  mean {}", sig(mean, 4));
        if let (Some(sd), Some(n)) = (m.sd, m.pixels) {
            s += &format!(" \u{b1} {} (n={n})", sig(sd, 3));
        }
    }
    s
}

const HEADER: [&str; 14] =
    ["id", "label", "type", "plane", "slice", "slice_source", "length_um", "area_um2", "pixels", "mean", "sd", "min", "max", "angle_deg"];

/// A free-text cell: quoted for CSV when it contains the separator, a quote or
/// a line break (quotes doubled); tabs and line breaks become spaces for TSV.
pub(crate) fn field(text: &str, sep: char) -> String {
    if sep == ',' {
        if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
    } else {
        text.replace(['\t', '\n', '\r'], " ")
    }
}

/// Number cell: empty when absent or not finite.
pub(crate) fn num(v: Option<f64>) -> String {
    v.filter(|x| x.is_finite()).map(|x| x.to_string()).unwrap_or_default()
}

fn table(list: &MeasureList, frame: &VoxelFrame, sep: char) -> String {
    let mut out = String::new();
    let mut head: Vec<String> = HEADER.iter().map(|s| s.to_string()).collect();
    for p in ["anchor", "start", "end"] {
        for c in ["x", "y", "z"] {
            head.push(format!("{p}_{c}_um"));
        }
        for c in ["x", "y", "z"] {
            head.push(format!("{p}_{c}_vox"));
        }
    }
    out += &head.join(&sep.to_string());
    out.push('\n');
    for m in &list.items {
        let k = match m.slice.axis {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        };
        let d = frame.decimation as f64;
        let src = frame.roi_origin[k] as f64 + (m.slice.index as f64 + 0.5) * d - 0.5;
        let mut f: Vec<String> = vec![
            m.id.to_string(),
            field(&m.label, sep),
            m.kind.label().to_string(),
            plane_name(m.slice.axis).to_string(),
            m.slice.index.to_string(),
            num(Some(src)),
            num(m.length_um),
            num(m.area_um2),
            m.pixels.map(|v| v.to_string()).unwrap_or_default(),
            num(m.mean),
            num(m.sd),
            m.min.map(|v| v.to_string()).unwrap_or_default(),
            m.max.map(|v| v.to_string()).unwrap_or_default(),
            num(m.angle_deg),
        ];
        for p in [Some(m.anchor), m.start, m.end] {
            for c in 0..3 {
                f.push(num(p.map(|p| p.um[c])));
            }
            for c in 0..3 {
                f.push(num(p.map(|p| p.source_voxel[c])));
            }
        }
        out += &f.join(&sep.to_string());
        out.push('\n');
    }
    out
}

/// Comma-separated table: header row + one row per measurement, `.` decimal point.
/// Columns: id, label (the user's name for it), type, plane (XY/XZ/YZ), slice (index in the loaded volume), slice_source
/// (index in source voxels), length_um, area_um2, pixels, mean, sd, min, max, angle_deg, then
/// `anchor_`, `start_`, `end_` each as `x,y,z` in micrometres (`_um`) and in source voxels
/// (`_vox`). Absent values are empty cells. 32 columns in every row.
pub fn to_csv(list: &MeasureList, frame: &VoxelFrame) -> String {
    table(list, frame, ',')
}

/// Same table, tab separated (paste into Excel).
pub fn to_tsv(list: &MeasureList, frame: &VoxelFrame) -> String {
    table(list, frame, '\t')
}

/// Write [`to_csv`] to `path`.
pub fn save_csv(path: impl AsRef<Path>, list: &MeasureList, frame: &VoxelFrame) -> Result<()> {
    let path = path.as_ref();
    std::fs::write(path, to_csv(list, frame)).map_err(|e| Error::io(path, e))
}
