//! Per-label totals ("groups"): lengths, areas and a volume estimate for all
//! measurements that share one label (one structure / organ).

use crate::model::*;
use crate::text::{field, num, plane_name, sig};
use rvox_core::{Error, Result};
use rvox_proc::Axis;
use std::collections::BTreeMap;
use std::path::Path;

fn axis_index(a: Axis) -> usize {
    match a {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Z => 2,
    }
}

/// Volume of one plane's areas: `(volume, distinct slices)`; `None` with fewer than 2 slices.
fn integrate(areas: &BTreeMap<u32, f64>, thickness: f64) -> Option<(f64, usize)> {
    if areas.len() < 2 || !thickness.is_finite() || thickness <= 0.0 {
        return None;
    }
    let pts: Vec<(u32, f64)> = areas.iter().map(|(&z, &a)| (z, a)).collect();
    let mut v = 0.0;
    for w in pts.windows(2) {
        v += (w[0].1 + w[1].1) / 2.0 * (w[1].0 - w[0].0) as f64 * thickness;
    }
    v += (pts[0].1 + pts[pts.len() - 1].1) / 2.0 * thickness;
    v.is_finite().then_some((v, pts.len()))
}

fn summarize_group(label: &str, color: Option<usize>, members: &[&Measurement], frame: &VoxelFrame) -> LabelSummary {
    let mut length = None::<f64>;
    let mut area = None::<f64>;
    let mut pixels = 0u64;
    let (mut wsum, mut wn) = (0.0f64, 0.0f64);
    let mut planes: [BTreeMap<u32, f64>; 3] = Default::default();
    for m in members {
        match m.kind {
            Kind::Line | Kind::Freehand => {
                if let Some(l) = m.length_um.filter(|l| l.is_finite()) {
                    *length.get_or_insert(0.0) += l;
                }
            }
            Kind::Polygon | Kind::Wand => {
                if let Some(a) = m.area_um2.filter(|a| a.is_finite()) {
                    *area.get_or_insert(0.0) += a;
                    *planes[axis_index(m.slice.axis)].entry(m.slice.index).or_insert(0.0) += a;
                }
                if let Some(n) = m.pixels {
                    pixels += n;
                    if let Some(mean) = m.mean.filter(|x| x.is_finite()) {
                        wsum += mean * n as f64;
                        wn += n as f64;
                    }
                }
            }
        }
    }
    // Plane with the most distinct slices; ties go to Z, then Y, then X.
    let mut best: Option<(f64, usize, Axis)> = None;
    for (k, axis) in [(2, Axis::Z), (1, Axis::Y), (0, Axis::X)] {
        if let Some((v, n)) = integrate(&planes[k], frame.spacing_um[k])
            && best.is_none_or(|b| n > b.1)
        {
            best = Some((v, n, axis));
        }
    }
    LabelSummary {
        label: label.to_string(),
        color,
        ids: members.iter().map(|m| m.id).collect(),
        total_length_um: length,
        total_area_um2: area,
        pixels,
        mean: (wn > 0.0).then(|| wsum / wn),
        volume_um3: best.map(|b| b.0),
        volume_axis: best.map(|b| b.2),
        volume_slices: best.map_or(0, |b| b.1),
    }
}

/// Totals per label: one entry per label in use (in `list.labels()` order),
/// then one entry with an empty label for unlabelled measurements (if any).
///
/// Lengths sum the line / freehand members; areas, pixels and the
/// pixel-weighted mean come from the polygon / wand members. The volume
/// integrates area along the plane with the most distinct slices (ties: Z, Y,
/// X): areas on the same slice add, then with slices `z_1 < .. < z_n`, areas
/// `A_i` and slice thickness `t` (voxel size along that axis),
/// `V = sum (A_i + A_{i+1}) / 2 * (z_{i+1} - z_i) * t + (A_1 + A_n) / 2 * t`.
/// Needs at least 2 distinct slices in a plane, otherwise no volume.
pub fn summarize(list: &MeasureList, frame: &VoxelFrame) -> Vec<LabelSummary> {
    let mut out = Vec::new();
    for label in list.labels() {
        let members: Vec<&Measurement> = list.items.iter().filter(|m| label_key(&m.label) == label_key(&label)).collect();
        out.push(summarize_group(&label, list.label_color(&label), &members, frame));
    }
    let loose: Vec<&Measurement> = list.items.iter().filter(|m| label_key(&m.label).is_empty()).collect();
    if !loose.is_empty() {
        out.push(summarize_group("", None, &loose, frame));
    }
    out
}

/// Volume with automatic unit: `< 1 mm³` in µm³, else mm³ (4 significant digits).
pub fn format_volume(um3: f64) -> String {
    if !um3.is_finite() {
        "n/a".into()
    } else if um3.abs() < 1.0e6 {
        // Below 0.001 mm³; larger values read better in mm³ than as long digit strings.
        format!("{} \u{b5}m\u{b3}", sig(um3, 4))
    } else {
        format!("{} mm\u{b3}", sig(um3 / 1.0e9, 4))
    }
}

/// One-line human summary of a group, e.g. `3 measurements  length 1.2 mm  area 4 mm²  volume 6.4 mm³ (2 slices XY)`.
pub fn group_summary_line(s: &LabelSummary) -> String {
    let n = s.ids.len();
    let mut t = format!("{n} measurement{}", if n == 1 { "" } else { "s" });
    if let Some(l) = s.total_length_um {
        t += &format!("  length {}", format_len(l));
    }
    if let Some(a) = s.total_area_um2 {
        t += &format!("  area {}", crate::text::format_area(a));
    }
    if let Some(m) = s.mean {
        t += &format!("  mean {}", sig(m, 4));
    }
    if let Some(v) = s.volume_um3 {
        t += &format!("  volume {}", format_volume(v));
        if let Some(a) = s.volume_axis {
            t += &format!(" ({} slices {})", s.volume_slices, plane_name(a));
        }
    }
    t
}

fn format_len(um: f64) -> String {
    crate::text::format_length(um)
}

const GROUP_HEADER: [&str; 10] =
    ["label", "count", "ids", "total_length_um", "total_area_um2", "pixels", "mean", "volume_um3", "volume_plane", "volume_slices"];

fn group_table(groups: &[LabelSummary], sep: char) -> String {
    let s = sep.to_string();
    let mut out = GROUP_HEADER.join(&s);
    out.push('\n');
    for g in groups {
        let label = if g.label.is_empty() { "(no label)" } else { g.label.as_str() };
        let f = [
            field(label, sep),
            g.ids.len().to_string(),
            g.ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(" "),
            num(g.total_length_um),
            num(g.total_area_um2),
            g.pixels.to_string(),
            num(g.mean),
            num(g.volume_um3),
            g.volume_axis.map(|a| plane_name(a).to_string()).unwrap_or_default(),
            if g.volume_um3.is_some() { g.volume_slices.to_string() } else { String::new() },
        ];
        out += &f.join(&s);
        out.push('\n');
    }
    out
}

/// Comma-separated table of group totals: header + one row per group. Columns:
/// label (`(no label)` for the unlabelled group), count, ids (space separated),
/// total_length_um, total_area_um2, pixels, mean, volume_um3, volume_plane
/// (XY/XZ/YZ), volume_slices. Absent values are empty cells.
pub fn groups_to_csv(groups: &[LabelSummary]) -> String {
    group_table(groups, ',')
}

/// Same table, tab separated.
pub fn groups_to_tsv(groups: &[LabelSummary]) -> String {
    group_table(groups, '\t')
}

/// Write [`groups_to_csv`] to `path`.
pub fn save_groups_csv(path: impl AsRef<Path>, groups: &[LabelSummary]) -> Result<()> {
    let path = path.as_ref();
    std::fs::write(path, groups_to_csv(groups)).map_err(|e| Error::io(path, e))
}
