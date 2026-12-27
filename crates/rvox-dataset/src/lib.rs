//! rvox-dataset: discover slice stacks in a folder and parse SkyScan logs.
//!
//! # Usage
//!
//! ```no_run
//! use std::path::Path;
//! // `path` may be a folder or any file inside the dataset folder.
//! let stack = rvox_dataset::open_stack(Path::new(r"D:\scans\sample")).unwrap();
//! println!("{} slices of {}x{}", stack.files.len(), stack.info.width, stack.info.height);
//! let (spacing_um, known) = stack.spacing_um();
//! for w in rvox_dataset::check_stack(&stack) { eprintln!("warning: {w}"); }
//! ```
//!
//! * [`find_stacks`] does ONE `read_dir` pass (no per-file `metadata()` calls),
//!   groups image files by (prefix, extension) where the stem is the prefix
//!   plus a trailing decimal index, natural-sorts each group by that index and
//!   drops SkyScan side images (`*_spr`, `*_arc`, `*_pp`, files without an
//!   index). Only the header of the first slice of each stack is read (via the
//!   `image` crate, no pixel decoding). Order: the stack containing the given
//!   file first, then by slice count descending. Stacks need >= 2 slices unless
//!   they are the one pointed at.
//! * [`open_stack`] returns the first stack or `Error::NotFound`.
//! * `SliceStack.scan` is filled from the SkyScan log ([`find_log`],
//!   [`parse_skyscan_log`]); `scan.pixel_size_um` is the voxel size in um.
//! * [`check_stack`] reports gaps in the slice numbering as warnings.
//! * `SliceStack.files` are in z order; paths are `dir.join(name)` of the
//!   given input path (absolute if the input was absolute).

use image::{ColorType, ImageDecoder, ImageReader};
use rvox_core::{Error, Result, ScanInfo, SliceFormat, SliceInfo, SliceStack, VoxelType};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Parse a file stem into (prefix, digits).
fn split_index(stem: &str) -> Option<(&str, &str)> {
    let cut = stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if cut == stem.len() { None } else { Some((&stem[..cut], &stem[cut..])) }
}

fn is_side_image(prefix: &str) -> bool {
    let p = prefix.trim_end_matches('_').to_ascii_lowercase();
    p.ends_with("_spr") || p.ends_with("_arc") || p.ends_with("_pp")
}

fn numeric_index(digits: &str) -> u64 {
    digits.parse::<u64>().unwrap_or(u64::MAX)
}

struct Entry {
    index: u64,
    name: OsString,
}

fn split_ext(name: &str) -> Option<(&str, &str)> {
    let dot = name.rfind('.')?;
    Some((&name[..dot], &name[dot + 1..]))
}

/// Find all slice stacks in `path` (a folder, or a file inside the dataset folder).
pub fn find_stacks(path: &Path) -> Result<Vec<SliceStack>> {
    // A path with an extension that is not a directory is treated as a file.
    // Decide with one metadata call on the input path only.
    let md = std::fs::metadata(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::NotFound(format!("{} does not exist", path.display()))
        } else {
            Error::io(path, e)
        }
    })?;
    let (dir, target): (PathBuf, Option<String>) = if md.is_dir() {
        (path.to_path_buf(), None)
    } else {
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        (parent, path.file_name().map(|n| n.to_string_lossy().into_owned()))
    };

    let mut groups: HashMap<(String, String), Vec<Entry>> = HashMap::new();
    let mut logs: Vec<String> = Vec::new();
    let rd = std::fs::read_dir(&dir).map_err(|e| Error::io(&dir, e))?;
    for ent in rd {
        let Ok(ent) = ent else { continue };
        let name_os = ent.file_name();
        let Some(name) = name_os.to_str() else { continue };
        let Some((stem, ext)) = split_ext(name) else { continue };
        let ext_l = ext.to_ascii_lowercase();
        if ext_l == "log" {
            logs.push(name.to_owned());
            continue;
        }
        if SliceFormat::from_extension(&ext_l).is_none() {
            continue;
        }
        let Some((prefix, digits)) = split_index(stem) else { continue };
        if is_side_image(prefix) {
            continue;
        }
        groups
            .entry((prefix.to_owned(), ext_l))
            .or_default()
            .push(Entry { index: numeric_index(digits), name: name_os });
    }

    // Identify the group of the pointed-at file.
    let mut target_key: Option<(String, String)> = None;
    if let Some(t) = &target
        && let Some((stem, ext)) = split_ext(t)
            && let (Some((prefix, _)), Some(_)) = (split_index(stem), SliceFormat::from_extension(ext)) {
                let key = (prefix.to_owned(), ext.to_ascii_lowercase());
                if groups.contains_key(&key) {
                    target_key = Some(key);
                }
            }

    let mut list: Vec<((String, String), Vec<Entry>)> = groups.into_iter().collect();
    list.retain(|(k, v)| v.len() >= 2 || Some(k) == target_key.as_ref());
    for (_, v) in &mut list {
        v.sort_by(|a, b| a.index.cmp(&b.index).then_with(|| a.name.cmp(&b.name)));
    }
    list.sort_by(|(ka, a), (kb, b)| {
        let ta = Some(ka) == target_key.as_ref();
        let tb = Some(kb) == target_key.as_ref();
        tb.cmp(&ta).then(b.len().cmp(&a.len())).then_with(|| ka.cmp(kb))
    });

    let mut out = Vec::new();
    for (i, ((prefix, ext), entries)) in list.into_iter().enumerate() {
        let files: Vec<PathBuf> = entries.iter().map(|e| dir.join(&e.name)).collect();
        let pointed = i == 0 && target_key.is_some();
        match build_stack(&dir, &prefix, &ext, files, &logs) {
            Ok(s) => out.push(s),
            Err(e) if pointed => return Err(e),
            Err(e) => log::warn!("skipping stack {prefix}*.{ext}: {e}"),
        }
    }

    // Pointed at a single image that has no index / is a side image: offer it alone.
    if out.is_empty()
        && let (Some(t), false) = (&target, md.is_dir())
            && let Some((stem, ext)) = split_ext(t)
                && SliceFormat::from_extension(ext).is_some() {
                    let p = dir.join(t);
                    out.push(build_stack(&dir, stem, ext, vec![p], &logs)?);
                }
    Ok(out)
}

fn build_stack(dir: &Path, prefix: &str, ext: &str, files: Vec<PathBuf>, logs: &[String]) -> Result<SliceStack> {
    let format = SliceFormat::from_extension(ext).ok_or_else(|| Error::unsupported(format!("extension .{ext}")))?;
    let info = probe_header(&files[0], format)?;
    let scan = match pick_log(logs, prefix) {
        Some(name) => read_scan(&dir.join(name)),
        None => ScanInfo::default(),
    };
    Ok(SliceStack { dir: dir.to_path_buf(), name: prefix.to_owned(), files, info, scan })
}

/// Read dimensions and sample type from the header of one slice.
fn probe_header(path: &Path, format: SliceFormat) -> Result<SliceInfo> {
    let reader = ImageReader::open(path).map_err(|e| Error::io(path, e))?;
    let reader = reader.with_guessed_format().map_err(|e| Error::io(path, e))?;
    let decoder = reader.into_decoder().map_err(|e| Error::invalid(format!("{}: {e}", path.display())))?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return Err(Error::invalid(format!("{}: empty image", path.display())));
    }
    let voxel = if decoder.color_type() == ColorType::L16 { VoxelType::U16 } else { VoxelType::U8 };
    Ok(SliceInfo { width, height, voxel, format })
}

/// Open the first stack found at `path` (see [`find_stacks`]).
pub fn open_stack(path: &Path) -> Result<SliceStack> {
    find_stacks(path)?.into_iter().next().ok_or_else(|| {
        Error::NotFound(format!(
            "no slice stack found in {} (expected numbered images such as name_rec0000.bmp/.tif/.png/.jpg, at least 2)",
            path.display()
        ))
    })
}

/// Warnings about a stack, currently gaps in the slice numbering.
pub fn check_stack(stack: &SliceStack) -> Vec<String> {
    let mut idx = Vec::with_capacity(stack.files.len());
    for f in &stack.files {
        let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if let Some((_, d)) = split_index(stem) {
            idx.push(numeric_index(d));
        }
    }
    let mut warnings = Vec::new();
    let mut missing = 0u64;
    let mut ranges: Vec<String> = Vec::new();
    for w in idx.windows(2) {
        if w[1] > w[0] + 1 && w[1] != u64::MAX {
            missing += w[1] - w[0] - 1;
            if ranges.len() < 5 {
                ranges.push(if w[1] - w[0] == 2 { format!("{}", w[0] + 1) } else { format!("{}-{}", w[0] + 1, w[1] - 1) });
            }
        } else if w[1] == w[0] {
            warnings.push(format!("duplicate slice index {} (different digit widths)", w[0]));
        }
    }
    if missing > 0 {
        let more = if ranges.len() == 5 { ", ..." } else { "" };
        warnings.insert(0, format!("{missing} slice number(s) missing in {}: {}{more}", stack.name, ranges.join(", ")));
    }
    warnings
}

fn pick_log(logs: &[String], prefix: &str) -> Option<String> {
    let name = prefix.trim_end_matches('_');
    let base = name.strip_suffix("_rec").or_else(|| name.strip_suffix("_REC")).unwrap_or(name).trim_end_matches('_');
    let candidates = [
        format!("{name}.log"),
        format!("{base}_rec.log"),
        format!("{base}__rec.log"),
        format!("{base}.log"),
    ];
    for c in &candidates {
        if let Some(l) = logs.iter().find(|l| l.eq_ignore_ascii_case(c)) {
            return Some(l.clone());
        }
    }
    if logs.len() == 1 { Some(logs[0].clone()) } else { None }
}

/// Locate the SkyScan log for the stack called `stack_name` in `dir`.
///
/// Tries `NAME.log`, `BASE_rec.log`, `BASE__rec.log`, `BASE.log` (BASE = name
/// without `_rec`), then the only `.log` file in the folder.
pub fn find_log(dir: &Path, stack_name: &str) -> Option<PathBuf> {
    let logs: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| split_ext(n).is_some_and(|(_, x)| x.eq_ignore_ascii_case("log")))
        .collect();
    pick_log(&logs, stack_name).map(|n| dir.join(n))
}

/// Decode log bytes: UTF-8 when valid, otherwise Latin-1 (so the micro sign survives).
fn decode_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

fn read_scan(path: &Path) -> ScanInfo {
    match std::fs::read(path) {
        Ok(bytes) => {
            let mut s = parse_skyscan_log(&decode_text(&bytes));
            s.log_path = Some(path.to_path_buf());
            s
        }
        Err(e) => {
            log::warn!("cannot read log {}: {e}", path.display());
            ScanInfo::default()
        }
    }
}

/// Read and parse a log file (lossy decoding). Errors only when unreadable.
pub fn read_skyscan_log(path: &Path) -> Result<ScanInfo> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    let mut s = parse_skyscan_log(&decode_text(&bytes));
    s.log_path = Some(path.to_path_buf());
    Ok(s)
}

/// Parse SkyScan log text (INI-like). Never fails; unknown values stay `None`.
pub fn parse_skyscan_log(text: &str) -> ScanInfo {
    let mut info = ScanInfo::default();
    let mut section = String::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            if let Some(end) = rest.find(']') {
                section = rest[..end].trim().to_owned();
            }
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = if section.is_empty() { k.trim().to_owned() } else { format!("{section}/{}", k.trim()) };
            info.properties.entry(key).or_insert_with(|| v.trim().to_owned());
        }
    }
    let get = |key: &str| -> Option<&String> {
        info.properties.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
    };
    let num = |key: &str| -> Option<f64> {
        let v = get(key)?;
        let t = v.split_whitespace().next()?.replace(',', ".");
        t.parse::<f64>().ok().filter(|x| x.is_finite())
    };
    let text_of = |key: &str| get(key).filter(|v| !v.is_empty()).cloned();
    let pixel = num("Reconstruction/Pixel Size (um)")
        .filter(|p| *p > 0.0)
        .or_else(|| num("Acquisition/Image Pixel Size (um)").filter(|p| *p > 0.0));
    let scanner = text_of("System/Scanner").or_else(|| text_of("Acquisition/Scanner"));
    let kv = num("Acquisition/Source Voltage (kV)");
    let ua = num("Acquisition/Source Current (uA)");
    let filter = text_of("Acquisition/Filter");
    info.pixel_size_um = pixel;
    info.scanner = scanner;
    info.source_voltage_kv = kv;
    info.source_current_ua = ua;
    info.filter = filter;
    info
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, GrayImage, ImageBuffer, Luma};
    use std::fs;

    fn write8(p: &Path) {
        DynamicImage::ImageLuma8(GrayImage::from_pixel(4, 3, Luma([7u8]))).save(p).unwrap();
    }
    fn write16(p: &Path) {
        DynamicImage::ImageLuma16(ImageBuffer::from_pixel(5, 2, Luma([1000u16]))).save(p).unwrap();
    }

    const LOG: &str = "[System]\r\nScanner=SkyScan1272\r\n[Acquisition]\r\nSource Voltage (kV)=70\r\nSource Current (uA)=142\r\nFilter=Al 0.5 mm\r\nImage Pixel Size (um)=9.0\r\n[Reconstruction]\r\nPixel Size (um)=8.5\r\n";

    #[test]
    fn parse_log() {
        let s = parse_skyscan_log(LOG);
        assert_eq!(s.pixel_size_um, Some(8.5));
        assert_eq!(s.scanner.as_deref(), Some("SkyScan1272"));
        assert_eq!(s.source_voltage_kv, Some(70.0));
        assert_eq!(s.source_current_ua, Some(142.0));
        assert_eq!(s.filter.as_deref(), Some("Al 0.5 mm"));
        assert_eq!(s.properties["Reconstruction/Pixel Size (um)"], "8.5");
        let fb = parse_skyscan_log("[Acquisition]\nImage Pixel Size (um)=9,5\n");
        assert_eq!(fb.pixel_size_um, Some(9.5));
        assert_eq!(parse_skyscan_log("garbage\n[x\n=\n").pixel_size_um, None);
    }

    #[test]
    fn latin1_log() {
        let mut bytes = b"[Acquisition]\nCamera=Pixel \xb5m\n[Reconstruction]\nPixel Size (um)=4.2\n".to_vec();
        bytes.extend_from_slice(b"Note=\xe9\n");
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a_rec.log");
        fs::write(&p, &bytes).unwrap();
        let s = read_skyscan_log(&p).unwrap();
        assert_eq!(s.pixel_size_um, Some(4.2));
        assert_eq!(s.properties["Acquisition/Camera"], "Pixel \u{b5}m");
        assert_eq!(s.log_path.as_deref(), Some(p.as_path()));
    }

    #[test]
    fn natural_sort_spr_and_log() {
        let d = tempfile::tempdir().unwrap();
        for i in [1, 2, 9, 10, 11, 100] {
            write8(&d.path().join(format!("bone_rec{i}.bmp")));
        }
        write8(&d.path().join("bone_rec_spr.bmp"));
        write8(&d.path().join("bone_spr0001.bmp"));
        write8(&d.path().join("bone_pp0001.bmp"));
        write8(&d.path().join("bone_arc0001.bmp"));
        write8(&d.path().join("noindex.bmp"));
        fs::write(d.path().join("bone_rec.log"), LOG).unwrap();
        let st = find_stacks(d.path()).unwrap();
        assert_eq!(st.len(), 1);
        let names: Vec<_> = st[0].files.iter().map(|f| f.file_name().unwrap().to_str().unwrap().to_owned()).collect();
        assert_eq!(names, ["bone_rec1.bmp", "bone_rec2.bmp", "bone_rec9.bmp", "bone_rec10.bmp", "bone_rec11.bmp", "bone_rec100.bmp"]);
        assert_eq!(st[0].name, "bone_rec");
        assert_eq!((st[0].info.width, st[0].info.height), (4, 3));
        assert_eq!(st[0].info.voxel, VoxelType::U8);
        assert_eq!(st[0].info.format, SliceFormat::Bmp);
        assert_eq!(st[0].scan.pixel_size_um, Some(8.5));
        assert_eq!(check_stack(&st[0]).len(), 1);
    }

    #[test]
    fn mixed_stacks_and_file_input() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..5 {
            write8(&d.path().join(format!("a_rec{i:04}.bmp")));
        }
        for i in 0..3 {
            write16(&d.path().join(format!("b_rec_voi_{i:04}.TIF")));
        }
        write8(&d.path().join("lonely0001.png"));
        let st = find_stacks(d.path()).unwrap();
        assert_eq!(st.len(), 2);
        assert_eq!(st[0].name, "a_rec");
        assert_eq!(st[1].name, "b_rec_voi_");
        assert_eq!(st[1].info.voxel, VoxelType::U16);
        assert_eq!(st[1].info.format, SliceFormat::Tiff);
        assert_eq!((st[1].info.width, st[1].info.height), (5, 2));
        // file input puts its stack first
        let st = find_stacks(&d.path().join("b_rec_voi_0001.TIF")).unwrap();
        assert_eq!(st[0].name, "b_rec_voi_");
        assert_eq!(st.len(), 2);
        // pointed single file is allowed
        let st = find_stacks(&d.path().join("lonely0001.png")).unwrap();
        assert_eq!(st[0].files.len(), 1);
        assert_eq!(open_stack(d.path()).unwrap().name, "a_rec");
    }

    #[test]
    fn errors_and_log_fallbacks() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(open_stack(d.path()), Err(Error::NotFound(_))));
        assert!(matches!(open_stack(&d.path().join("nope")), Err(Error::NotFound(_))));
        fs::write(d.path().join("scan.log"), LOG).unwrap();
        assert!(find_log(d.path(), "x_rec").is_some());
        fs::write(d.path().join("x__rec.log"), LOG).unwrap();
        assert_eq!(find_log(d.path(), "x_rec").unwrap().file_name().unwrap(), "x__rec.log");
        assert_eq!(find_log(d.path(), "zzz_rec"), None);
        // corrupt first slice -> error, not panic
        fs::write(d.path().join("c0001.bmp"), b"junk").unwrap();
        fs::write(d.path().join("c0002.bmp"), b"junk").unwrap();
        assert!(find_stacks(d.path()).unwrap().is_empty());
        assert!(find_stacks(&d.path().join("c0001.bmp")).is_err());
    }

    #[test]
    fn many_files_fast() {
        let d = tempfile::tempdir().unwrap();
        write8(&d.path().join("big_rec0000.bmp"));
        for i in 1..5000 {
            fs::write(d.path().join(format!("big_rec{i:04}.bmp")), b"").unwrap();
        }
        let t = std::time::Instant::now();
        let st = find_stacks(d.path()).unwrap();
        let el = t.elapsed();
        assert_eq!(st[0].files.len(), 5000);
        assert!(el.as_millis() < 1000, "took {el:?}");
    }
}
