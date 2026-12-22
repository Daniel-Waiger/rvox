//! MetaImage (`.mhd` + data file, `.mha` attached) reader.

use crate::io::*;
use rvox_core::{CancelToken, Dims, Error, Progress, Result, Volume, VoxelType};
use std::collections::HashMap;
use std::path::Path;

fn truthy(s: &str) -> bool {
    matches!(s.trim().to_lowercase().as_str(), "true" | "1" | "yes")
}

/// Read a `.mhd` or `.mha` file. Spacing is taken as millimetres.
pub fn read_mhd(path: &Path, cancel: &CancelToken, progress: &Progress) -> Result<Volume> {
    let (lines, hdr_end) = read_header(path, HeaderEnd::ElementDataFile)?;
    let mut f: HashMap<String, String> = HashMap::new();
    for l in &lines {
        if let Some((k, v)) = l.split_once('=') {
            f.entry(k.trim().to_lowercase()).or_insert_with(|| v.trim().to_string());
        }
    }
    let get = |k: &str| f.get(&k.to_lowercase()).map(String::as_str);
    if get("elementdatafile").is_none() {
        return Err(Error::invalid(format!("{} is not a MetaImage header (no ElementDataFile)", path.display())));
    }
    let nd: u32 = get("ndims").ok_or_else(|| Error::invalid("MetaImage header has no NDims"))?.parse().map_err(|_| Error::invalid("bad NDims"))?;
    if nd != 3 {
        return Err(Error::unsupported(format!("{nd}-dimensional MetaImage (only 3-D volumes are supported)")));
    }
    if get("compresseddata").is_some_and(truthy) {
        return Err(Error::unsupported("compressed MetaImage data (re-save uncompressed)"));
    }
    if get("elementnumberofchannels").is_some_and(|c| c.trim() != "1") {
        return Err(Error::unsupported("multi-channel MetaImage"));
    }
    let voxel = match get("elementtype").map(|t| t.to_uppercase()).as_deref() {
        Some("MET_UCHAR") => VoxelType::U8,
        Some("MET_USHORT") => VoxelType::U16,
        Some(o) => return Err(Error::unsupported(format!("MetaImage ElementType {o} (only MET_UCHAR / MET_USHORT)"))),
        None => return Err(Error::invalid("MetaImage header has no ElementType")),
    };
    let ds: Vec<u32> = parse_nums(get("dimsize").ok_or_else(|| Error::invalid("MetaImage header has no DimSize"))?, "DimSize")?;
    if ds.len() != 3 {
        return Err(Error::invalid(format!("DimSize has {} entries, expected 3", ds.len())));
    }
    let dims = Dims::new(ds[0], ds[1], ds[2]);
    let big = get("elementbyteordermsb").or(get("binarydatabyteordermsb")).is_some_and(truthy);

    let sp: Option<Vec<f64>> = get("elementspacing").or(get("elementsize")).and_then(|s| parse_nums(s, "ElementSpacing").ok());
    let (spacing, known) = match sp {
        Some(v) if v.len() == 3 && valid_spacing([v[0], v[1], v[2]]) => ([v[0] * 1000.0, v[1] * 1000.0, v[2] * 1000.0], true),
        _ => ([1.0; 3], false),
    };

    let bytes = payload_bytes(dims, voxel)?;
    let df = get("elementdatafile").unwrap_or("");
    let (data_path, offset) = if df.eq_ignore_ascii_case("LOCAL") {
        (path.to_path_buf(), hdr_end)
    } else {
        if df.eq_ignore_ascii_case("LIST") || df.contains('%') || df.split_whitespace().count() > 1 {
            return Err(Error::unsupported("MetaImage data file lists / patterns"));
        }
        let p = path.parent().unwrap_or(Path::new("")).join(df);
        let hs: i64 = match get("headersize") {
            Some(s) => s.parse().map_err(|_| Error::invalid(format!("bad HeaderSize {s:?}")))?,
            None => 0,
        };
        let off = if hs >= 0 {
            hs as u64
        } else {
            file_len(&p)?.checked_sub(bytes).ok_or_else(|| Error::invalid("MetaImage data file is truncated"))?
        };
        (p, off)
    };
    let s = read_samples(&data_path, offset, dims, voxel, big, cancel, progress)?;
    build_volume(s, dims, spacing, known, path)
}
