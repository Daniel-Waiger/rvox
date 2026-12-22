//! NRRD (`.nrrd` attached, `.nhdr` detached) reader.

use crate::io::*;
use rvox_core::{CancelToken, Dims, Error, Progress, Result, Volume, VoxelType};
use std::collections::HashMap;
use std::path::Path;

fn unit_to_um(u: &str) -> f64 {
    match u.trim().to_lowercase().as_str() {
        "mm" | "millimeter" | "millimeters" | "millimetre" | "millimetres" => 1000.0,
        "cm" | "centimeter" | "centimeters" => 1e4,
        "m" | "meter" | "meters" => 1e6,
        "nm" | "nanometer" | "nanometers" => 1e-3,
        _ => 1.0,
    }
}

/// First quoted string (or first word) of a `space units` value.
fn first_unit(v: &str) -> &str {
    let v = v.trim();
    match v.strip_prefix('"') {
        Some(r) => r.split('"').next().unwrap_or(""),
        None => v.split_whitespace().next().unwrap_or(""),
    }
}

/// Lengths of the `(a,b,c)` vectors of a `space directions` value.
fn direction_lengths(v: &str) -> Result<Vec<f64>> {
    let mut out = Vec::new();
    let mut rest = v;
    while let Some(i) = rest.find('(') {
        let j = rest[i..].find(')').ok_or_else(|| Error::invalid("unterminated vector in space directions"))? + i;
        let comps: Vec<f64> = parse_nums(&rest[i + 1..j], "space directions")?;
        let nz: Vec<f64> = comps.iter().copied().filter(|c| *c != 0.0).collect();
        out.push(if nz.len() == 1 { nz[0].abs() } else { comps.iter().map(|c| c * c).sum::<f64>().sqrt() });
        rest = &rest[j + 1..];
    }
    Ok(out)
}

/// Read a `.nrrd` or `.nhdr` file.
pub fn read_nrrd(path: &Path, cancel: &CancelToken, progress: &Progress) -> Result<Volume> {
    let (lines, hdr_end) = read_header(path, HeaderEnd::BlankLine)?;
    if !lines.first().is_some_and(|l| l.starts_with("NRRD")) {
        return Err(Error::invalid(format!("{} is not a NRRD file (missing NRRD magic)", path.display())));
    }
    let mut f: HashMap<String, String> = HashMap::new();
    for l in &lines[1..] {
        if l.starts_with('#') || l.trim().is_empty() {
            continue;
        }
        if let Some((k, v)) = l.split_once(':') {
            if v.starts_with('=') {
                continue; // key/value pair, not a field
            }
            f.entry(k.trim().to_lowercase()).or_insert_with(|| v.trim().to_string());
        }
    }
    let get = |k: &str| f.get(k).map(String::as_str);

    let ty = get("type").ok_or_else(|| Error::invalid("NRRD header has no type"))?.to_lowercase();
    let voxel = match ty.as_str() {
        "uint8" | "uchar" | "unsigned char" | "uint8_t" => VoxelType::U8,
        "uint16" | "ushort" | "unsigned short" | "unsigned short int" | "uint16_t" => VoxelType::U16,
        other => return Err(Error::unsupported(format!("NRRD type {other:?} (only 8/16-bit unsigned integers are supported)"))),
    };
    let sizes: Vec<u32> = parse_nums(get("sizes").ok_or_else(|| Error::invalid("NRRD header has no sizes"))?, "sizes")?;
    let dimension: usize = match get("dimension") {
        Some(d) => d.parse().map_err(|_| Error::invalid(format!("bad dimension {d:?}")))?,
        None => sizes.len(),
    };
    if dimension != 3 {
        return Err(Error::unsupported(format!("{dimension}-dimensional NRRD (only 3-D volumes are supported)")));
    }
    if sizes.len() != 3 {
        return Err(Error::invalid(format!("NRRD sizes has {} entries, expected 3", sizes.len())));
    }
    let dims = Dims::new(sizes[0], sizes[1], sizes[2]);
    let enc = get("encoding").unwrap_or("raw").to_lowercase();
    if enc != "raw" {
        return Err(Error::unsupported(format!("NRRD encoding {enc:?} (only raw is supported; re-save uncompressed)")));
    }
    let big = match get("endian").map(str::to_lowercase).as_deref() {
        Some("big") => true,
        Some("little") | None => false,
        Some(o) => return Err(Error::invalid(format!("bad endian {o:?}"))),
    };

    let mult = get("space units").or(get("units")).map_or(1.0, |u| unit_to_um(first_unit(u)));
    let mut spacing: Option<[f64; 3]> = None;
    if let Some(sd) = get("space directions") {
        let l = direction_lengths(sd)?;
        if l.len() == 3 {
            spacing = Some([l[0] * mult, l[1] * mult, l[2] * mult]);
        }
    }
    if spacing.is_none()
        && let Some(s) = get("spacings")
    {
        let v: Vec<f64> = s.split_whitespace().map(|t| t.parse().unwrap_or(f64::NAN)).collect();
        if v.len() == 3 {
            spacing = Some([v[0] * mult, v[1] * mult, v[2] * mult]);
        }
    }
    let (spacing, known) = match spacing {
        Some(s) if valid_spacing(s) => (s, true),
        _ => ([1.0; 3], false),
    };

    let (data_path, base) = match get("data file").or(get("datafile")) {
        Some(d) => {
            if d.contains('%') || d.starts_with("LIST") || d.split_whitespace().count() > 1 {
                return Err(Error::unsupported("NRRD data file lists / printf patterns"));
            }
            (path.parent().unwrap_or(Path::new("")).join(d), 0)
        }
        None => (path.to_path_buf(), hdr_end),
    };
    let bytes = payload_bytes(dims, voxel)?;
    let skip: i64 = match get("byte skip") {
        Some(s) => s.parse().map_err(|_| Error::invalid(format!("bad byte skip {s:?}")))?,
        None => 0,
    };
    let offset = if skip >= 0 {
        base + skip as u64
    } else {
        file_len(&data_path)?.checked_sub(bytes).ok_or_else(|| Error::invalid("NRRD data file is truncated"))?
    };
    let s = read_samples(&data_path, offset, dims, voxel, big, cancel, progress)?;
    build_volume(s, dims, spacing, known, path)
}
