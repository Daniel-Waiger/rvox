//! The size and the voxel size of a scan, without reading its voxels.
//!
//! The rules are those of the loader (`rvox-loader`): a file that
//! [`rvox_formats::is_volume_file`] accepts is a volume file; everything else is looked for
//! as a stack of slices with [`rvox_dataset::open_stack`]. Only headers are read.
//!
//! `rvox-formats` has no function that reads only a header, so the NRRD, MetaImage and TIFF
//! headers are read here with the same rules as its readers.

use rvox_core::{Dims, Error, Result, VoxelType};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// Longest text header that is accepted.
const MAX_HEADER: usize = 4 << 20;
/// Most pages of a TIFF file that are counted.
const MAX_PAGES: u32 = 1 << 20;

/// How the loader reads a scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    SliceStack,
    VolumeFile,
}

/// Scan geometry and sample type reported by the headers.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceProbe {
    /// The path the loader can open. Adding a scan may normalize it to its folder.
    pub path: PathBuf,
    pub dims: Dims,
    pub voxel_um: [f64; 3],
    /// False when the files do not say the voxel size; `voxel_um` is then 1.
    pub voxel_known: bool,
    pub voxel: VoxelType,
    pub kind: SourceKind,
    /// The stored file is a header or stack anchor. Its fingerprint cannot cover all samples.
    pub primary_only: bool,
}

/// Inspect a linked source as stored, without decoding samples or searching for a new path.
pub fn probe_source(path: &Path) -> Result<SourceProbe> {
    inspect(path, false)
}

/// Inspect a source being added or relinked and choose the path to store in the project.
pub(crate) fn probe(path: &Path) -> Result<SourceProbe> {
    inspect(path, true)
}

fn inspect(path: &Path, normalize_path: bool) -> Result<SourceProbe> {
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::NotFound(format!("{} does not exist", path.display())),
        _ => Error::io(path, e),
    })?;
    let source = if meta.is_file() && rvox_formats::is_volume_file(path) {
        volume_file(path)?
    } else {
        slices(path, !meta.is_dir(), normalize_path)?
    };
    let d = source.dims;
    if d.x == 0 || d.y == 0 || d.z == 0 {
        return Err(Error::invalid(format!("{}: the volume is empty", path.display())));
    }
    Ok(source)
}

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn slices(path: &Path, anchored: bool, normalize_path: bool) -> Result<SourceProbe> {
    let stack = rvox_dataset::open_stack(path).map_err(|e| match e {
        Error::NotFound(_) => Error::NotFound(format!(
            "{} is not a scan: there are no numbered slice images and it is not a volume file \
             (NRRD, MetaImage, multi-page TIFF, raw)",
            path.display()
        )),
        e => e,
    })?;
    if stack.files.len() < 2 {
        return Err(Error::invalid(format!("{} is one image, not a scan: a scan has 2 slices or more", path.display())));
    }
    // A folder is stored as it is. For a file of the folder, the folder is stored too when
    // the loader finds the same slices there; else the first slice of this stack, so that
    // the loader opens this stack and not another one of the same folder.
    let (stored, primary_only) = if !normalize_path || !anchored {
        (path.to_path_buf(), anchored)
    } else if rvox_dataset::open_stack(&stack.dir).is_ok_and(|s| s.files == stack.files) {
        (stack.dir.clone(), false)
    } else {
        (stack.files[0].clone(), true)
    };
    let (voxel_um, voxel_known) = stack.spacing_um();
    Ok(SourceProbe { path: stored, dims: stack.dims(), voxel_um, voxel_known, voxel: stack.info.voxel, kind: SourceKind::SliceStack, primary_only })
}

struct VolumeHeader {
    dims: Dims,
    voxel: VoxelType,
    spacing: Option<[f64; 3]>,
    detached: bool,
}

fn volume_file(path: &Path) -> Result<SourceProbe> {
    let VolumeHeader { dims, voxel, spacing, detached } = match extension(path).as_str() {
        "nrrd" | "nhdr" => nrrd(path)?,
        "mhd" | "mha" => mhd(path)?,
        "tif" | "tiff" => {
            let (dims, voxel) = tiff_pages(path)?;
            VolumeHeader { dims, voxel, spacing: None, detached: false }
        }
        _ => {
            let spec = rvox_formats::guess_raw_spec(path).ok_or_else(|| {
                Error::invalid(format!(
                    "{}: the size is not known. Put it in the file name, for example \
                     name_512x512x300_u16.raw, or convert the file to NRRD",
                    path.display()
                ))
            })?;
            // As the reader does: 1 um on every side means "not said in the name".
            VolumeHeader {
                dims: spec.dims,
                voxel: spec.voxel,
                spacing: (spec.spacing_um != [1.0; 3]).then_some(spec.spacing_um),
                detached: false,
            }
        }
    };
    Ok(SourceProbe {
        path: path.to_path_buf(),
        dims,
        voxel_um: spacing.unwrap_or([1.0; 3]),
        voxel_known: spacing.is_some(),
        voxel,
        kind: SourceKind::VolumeFile,
        primary_only: detached,
    })
}

/// The lines of a text header. `last` says which line ends it.
fn header_lines(path: &Path, last: impl Fn(&str) -> bool) -> Result<(Vec<String>, u64)> {
    let file = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut reader = BufReader::new(file).take(MAX_HEADER as u64);
    let (mut lines, mut bytes, mut buf) = (Vec::new(), 0u64, Vec::new());
    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf).map_err(|e| Error::io(path, e))?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        let line = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string();
        let end = !lines.is_empty() && last(&line);
        lines.push(line);
        if end {
            break;
        }
    }
    if bytes >= MAX_HEADER as u64 {
        return Err(Error::invalid(format!("{}: the header is too large", path.display())));
    }
    Ok((lines, bytes))
}

fn numbers<T: std::str::FromStr>(path: &Path, text: &str, what: &str) -> Result<Vec<T>> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .map(|t| t.parse().map_err(|_| Error::invalid(format!("{}: bad number {t:?} in {what}", path.display()))))
        .collect()
}

fn three_dims(path: &Path, sizes: &[u32]) -> Result<Dims> {
    match sizes {
        [x, y, z] => Ok(Dims::new(*x, *y, *z)),
        _ => Err(Error::unsupported(format!("{}: only 3-D volumes are supported", path.display()))),
    }
}

fn valid(spacing: [f64; 3]) -> bool {
    spacing.iter().all(|v| v.is_finite() && *v > 0.0)
}

/// Check that the data file covers the requested byte range. Opening a detached file
/// checks read access without reading its samples.
fn check_length(data: &Path, offset: u64, dims: Dims, bytes_per_voxel: u64, detached: bool) -> Result<()> {
    let metadata = std::fs::metadata(data).map_err(|e| Error::io(data, e))?;
    if !metadata.is_file() {
        return Err(Error::invalid(format!("{} is not a regular data file", data.display())));
    }
    if detached {
        File::open(data).map_err(|e| Error::io(data, e))?;
    }
    let need = u128::from(dims.x) * u128::from(dims.y) * u128::from(dims.z) * u128::from(bytes_per_voxel);
    if u128::from(metadata.len()) < u128::from(offset) + need {
        return Err(Error::invalid(format!("{} is truncated", data.display())));
    }
    Ok(())
}

fn nrrd(path: &Path) -> Result<VolumeHeader> {
    let (lines, header_bytes) = header_lines(path, str::is_empty)?;
    if !lines.first().is_some_and(|l| l.starts_with("NRRD")) {
        return Err(Error::invalid(format!("{} is not a NRRD file", path.display())));
    }
    let get = |key: &str| {
        lines.iter().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            (!l.starts_with('#') && !v.starts_with('=') && k.trim().eq_ignore_ascii_case(key)).then(|| v.trim())
        })
    };
    let kind = get("type").ok_or_else(|| Error::invalid(format!("{}: the header has no type", path.display())))?;
    let voxel = match kind.to_lowercase().as_str() {
        "uint8" | "uchar" | "unsigned char" | "uint8_t" => VoxelType::U8,
        "uint16" | "ushort" | "unsigned short" | "unsigned short int" | "uint16_t" => VoxelType::U16,
        other => return Err(Error::unsupported(format!("{}: type {other:?} (only 8 or 16 bit unsigned)", path.display()))),
    };
    let encoding = get("encoding").unwrap_or("raw");
    if !encoding.eq_ignore_ascii_case("raw") {
        return Err(Error::unsupported(format!("{}: encoding {encoding:?} (save it uncompressed)", path.display())));
    }
    let sizes = get("sizes").ok_or_else(|| Error::invalid(format!("{}: the header has no sizes", path.display())))?;
    let dims = three_dims(path, &numbers(path, sizes, "sizes")?)?;
    if let Some(dimension) = get("dimension") {
        let dimensions: u32 = dimension.parse().map_err(|_| Error::invalid(format!("{}: bad dimension", path.display())))?;
        if dimensions != 3 {
            return Err(Error::unsupported(format!("{}: only 3-D volumes are supported", path.display())));
        }
    }
    if get("endian").is_some_and(|v| !v.eq_ignore_ascii_case("little") && !v.eq_ignore_ascii_case("big")) {
        return Err(Error::invalid(format!("{}: bad endian", path.display())));
    }

    // Voxel size: the length of each direction vector (or the "spacings" list), in the unit
    // of the header. Example: "(0.0025,0,0)" in mm is 2.5 um.
    let unit = get("space units").or(get("units")).map_or("", |u| match u.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => u.split_whitespace().next().unwrap_or(""),
    });
    let factor = match unit.to_lowercase().as_str() {
        "mm" | "millimeter" | "millimeters" | "millimetre" | "millimetres" => 1000.0,
        "cm" | "centimeter" | "centimeters" => 1e4,
        "m" | "meter" | "meters" => 1e6,
        "nm" | "nanometer" | "nanometers" => 1e-3,
        _ => 1.0,
    };
    let mut lengths = Vec::new();
    if let Some(mut rest) = get("space directions") {
        while let Some(i) = rest.find('(') {
            let j = rest[i..].find(')').map(|j| j + i)
                .ok_or_else(|| Error::invalid(format!("{}: unterminated vector in space directions", path.display())))?;
            let parts: Vec<f64> = numbers(path, &rest[i + 1..j], "space directions")?;
            let mut nonzero = parts.iter().copied().filter(|c| *c != 0.0);
            let length = match (nonzero.next(), nonzero.next()) {
                (Some(side), None) => side.abs(),
                _ => parts.iter().map(|c| c * c).sum::<f64>().sqrt(),
            };
            lengths.push(length * factor);
            rest = &rest[j + 1..];
        }
    }
    if lengths.len() != 3 {
        lengths = get("spacings")
            .map(|s| s.split_whitespace().map(|t| t.parse().unwrap_or(f64::NAN) * factor).collect())
            .unwrap_or_default();
    }
    let spacing = <[f64; 3]>::try_from(lengths).ok().filter(|s| valid(*s));

    // A header with its data in another file. A negative skip means "the data is at the end".
    let skip: i64 = match get("byte skip") {
        Some(s) => s.parse().map_err(|_| Error::invalid(format!("{}: bad byte skip", path.display())))?,
        None => 0,
    };
    let data_file = get("data file").or(get("datafile"));
    let (data, start) = match data_file {
        Some(d) if d.contains('%') || d.starts_with("LIST") || d.split_whitespace().count() > 1 => {
            return Err(Error::unsupported(format!("{}: a list of data files", path.display())));
        }
        Some(d) => (path.parent().unwrap_or(Path::new("")).join(d), 0),
        None => (path.to_path_buf(), header_bytes),
    };
    let offset = if skip >= 0 { start + skip as u64 } else { 0 };
    let detached = data_file.is_some();
    check_length(&data, offset, dims, voxel.bytes() as u64, detached)?;
    Ok(VolumeHeader { dims, voxel, spacing, detached })
}

fn mhd(path: &Path) -> Result<VolumeHeader> {
    let data_key = |l: &str| l.split('=').next().is_some_and(|k| k.trim().eq_ignore_ascii_case("ElementDataFile"));
    let (lines, header_bytes) = header_lines(path, data_key)?;
    let get = |key: &str| {
        lines.iter().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            k.trim().eq_ignore_ascii_case(key).then(|| v.trim())
        })
    };
    let need = |key: &str| get(key).ok_or_else(|| Error::invalid(format!("{}: the header has no {key}", path.display())));
    let file = need("ElementDataFile")?;
    if need("NDims")? != "3" {
        return Err(Error::unsupported(format!("{}: only 3-D volumes are supported", path.display())));
    }
    let yes = |v: &str| matches!(v.to_lowercase().as_str(), "true" | "1" | "yes");
    if get("CompressedData").is_some_and(yes) {
        return Err(Error::unsupported(format!("{}: compressed data (save it uncompressed)", path.display())));
    }
    if get("ElementNumberOfChannels").is_some_and(|c| c != "1") {
        return Err(Error::unsupported(format!("{}: more than one channel", path.display())));
    }
    let voxel = match need("ElementType")?.to_uppercase().as_str() {
        "MET_UCHAR" => VoxelType::U8,
        "MET_USHORT" => VoxelType::U16,
        other => return Err(Error::unsupported(format!("{}: type {other} (only 8 or 16 bit unsigned)", path.display()))),
    };
    let dims = three_dims(path, &numbers(path, need("DimSize")?, "DimSize")?)?;
    // MetaImage gives the voxel size in millimetres: 0.0025 mm is 2.5 um.
    let spacing = get("ElementSpacing")
        .or(get("ElementSize"))
        .and_then(|s| numbers::<f64>(path, s, "ElementSpacing").ok())
        .and_then(|v| <[f64; 3]>::try_from(v).ok())
        .filter(|s| valid(*s))
        .map(|s| s.map(|v| v * 1000.0));

    let detached = !file.eq_ignore_ascii_case("LOCAL");
    let (data, offset) = if !detached {
        (path.to_path_buf(), header_bytes)
    } else if file.eq_ignore_ascii_case("LIST") || file.contains('%') || file.split_whitespace().count() > 1 {
        return Err(Error::unsupported(format!("{}: a list of data files", path.display())));
    } else {
        let skip: i64 = match get("HeaderSize") {
            Some(s) => s.parse().map_err(|_| Error::invalid(format!("{}: bad HeaderSize", path.display())))?,
            None => 0,
        };
        (path.parent().unwrap_or(Path::new("")).join(file), skip.max(0) as u64)
    };
    check_length(&data, offset, dims, voxel.bytes() as u64, detached)?;
    Ok(VolumeHeader { dims, voxel, spacing, detached })
}

/// Size of the first page and the number of pages. Only the page directories are read.
fn tiff_pages(path: &Path) -> Result<(Dims, VoxelType)> {
    let bad = |e: tiff::TiffError| Error::invalid(format!("{}: {e}", path.display()));
    let file = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut decoder = tiff::decoder::Decoder::new(BufReader::new(file))
        .map_err(bad)?
        .with_limits(tiff::decoder::Limits::unlimited());
    let (width, height) = decoder.dimensions().map_err(bad)?;
    let color = decoder.colortype().map_err(bad)?;
    let voxel = match color {
        tiff::ColorType::Gray(8) => VoxelType::U8,
        tiff::ColorType::Gray(16) => VoxelType::U16,
        _ => return Err(Error::unsupported(format!("{}: {color:?} (only 8 or 16 bit grey)", path.display()))),
    };
    let mut pages = 1u32;
    while decoder.more_images() {
        decoder.next_image().map_err(bad)?;
        if decoder.dimensions().map_err(bad)? != (width, height) || decoder.colortype().map_err(bad)? != color {
            return Err(Error::invalid(format!("{}: page {pages} differs in size or type from page 0", path.display())));
        }
        pages += 1;
        if pages > MAX_PAGES {
            return Err(Error::invalid(format!("{}: too many pages", path.display())));
        }
    }
    Ok((Dims::new(width, height, pages), voxel))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{make_slices, write_slice};
    use rvox_core::{CancelToken, Progress, Volume};

    /// The header probe and the full reader must agree.
    fn agrees(path: &Path) -> SourceProbe {
        let s = probe(path).unwrap();
        let v = rvox_formats::read_volume(path, &CancelToken::new(), &Progress::default()).unwrap();
        assert_eq!(s.dims, v.dims(), "{}", path.display());
        assert_eq!(s.voxel, v.voxel_type(), "{}", path.display());
        assert_eq!(s.voxel_known, v.meta.spacing_known, "{}", path.display());
        for i in 0..3 {
            assert!((s.voxel_um[i] - v.spacing_um()[i]).abs() < 1e-9, "{:?} {:?}", s.voxel_um, v.spacing_um());
        }
        s
    }

    fn volume(voxel: [f64; 3]) -> Volume {
        Volume::from_u8(Dims::new(5, 4, 3), voxel, vec![7; 60]).unwrap()
    }

    #[test]
    fn folders_and_files_of_slices() {
        let d = tempfile::tempdir().unwrap();
        let scan = d.path().join("scan");
        make_slices(&scan, "s_", 3, Some(2.5));
        let s = probe(&scan).unwrap();
        assert_eq!((s.path.clone(), s.dims, s.voxel_um, s.voxel_known), (scan.clone(), Dims::new(6, 5, 3), [2.5; 3], true));
        assert_eq!((s.voxel, s.kind), (VoxelType::U8, SourceKind::SliceStack));
        assert!(!s.primary_only);
        let anchored = probe_source(&scan.join("s_0002.png")).unwrap();
        assert_eq!(anchored.path, scan.join("s_0002.png"));
        assert!(anchored.primary_only);
        // a slice or the log of the folder names the folder
        assert_eq!(probe(&scan.join("s_0002.png")).unwrap().path, scan);
        assert_eq!(probe(&scan.join("s_.log")).unwrap().path, scan);
        // a second, shorter stack in the same folder keeps a file path
        for i in 0..2 {
            write_slice(&scan.join(format!("t_{i:04}.png")));
        }
        let t = probe(&scan.join("t_0001.png")).unwrap();
        assert_eq!((t.path, t.dims.z, t.primary_only), (scan.join("t_0000.png"), 2, true));
        // no log: the voxel size is not known
        let plain = d.path().join("plain");
        make_slices(&plain, "p_", 2, None);
        let p = probe(&plain).unwrap();
        assert_eq!((p.voxel_um, p.voxel_known), ([1.0; 3], false));
    }

    #[test]
    fn volume_files() {
        let d = tempfile::tempdir().unwrap();
        let nrrd = d.path().join("a.nrrd");
        rvox_formats::write_nrrd(&nrrd, &volume([2.0, 3.0, 4.0])).unwrap();
        let s = agrees(&nrrd);
        assert_eq!(s.voxel_um, [2.0, 3.0, 4.0]);
        assert!(!s.primary_only);
        let mhd = d.path().join("b.mhd");
        rvox_formats::write_mhd(&mhd, &volume([2.0, 3.0, 4.0])).unwrap();
        let s = agrees(&mhd);
        assert_eq!(s.dims, Dims::new(5, 4, 3));
        assert!(s.primary_only);
        let raw = d.path().join("c_5x4x3_u8_3um.raw");
        std::fs::write(&raw, [0u8; 60]).unwrap();
        assert_eq!(agrees(&raw).voxel_um, [3.0; 3]);
        // multi-page TIFF
        let tif = d.path().join("m.tif");
        let mut encoder = tiff::encoder::TiffEncoder::new(File::create(&tif).unwrap()).unwrap();
        for _ in 0..3 {
            encoder.write_image::<tiff::encoder::colortype::Gray8>(5, 4, &[9u8; 20]).unwrap();
        }
        drop(encoder);
        let s = agrees(&tif);
        assert_eq!((s.dims, s.voxel_known), (Dims::new(5, 4, 3), false));
    }

    #[test]
    fn payload_location_comes_from_the_header() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("payload.raw"), [0; 8]).unwrap();
        let nrrd = d.path().join("detached.nrrd");
        std::fs::write(&nrrd, "NRRD0005\ntype: uint8\ndimension: 3\nsizes: 2 2 2\ndata file: payload.raw\n\n").unwrap();
        assert!(agrees(&nrrd).primary_only);

        let mhd = d.path().join("embedded.mhd");
        std::fs::write(&mhd, b"NDims = 3\nDimSize = 2 2 2\nElementType = MET_UCHAR\nElementDataFile = LOCAL\nabcdefgh").unwrap();
        assert!(!agrees(&mhd).primary_only);
    }

    #[test]
    fn detached_payload_must_be_a_regular_file() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("data")).unwrap();
        let nrrd = d.path().join("scan.nhdr");
        std::fs::write(&nrrd, "NRRD0005\ntype: uint8\nsizes: 1 1 1\ndata file: data\n\n").unwrap();
        let mhd = d.path().join("scan.mhd");
        std::fs::write(&mhd, "NDims = 3\nDimSize = 1 1 1\nElementType = MET_UCHAR\nElementDataFile = data\n").unwrap();
        for path in [nrrd, mhd] {
            assert!(probe_source(&path).unwrap_err().to_string().contains("not a regular data file"));
        }
    }

    #[test]
    fn nrrd_directions_preserve_axis_lengths_and_reject_unterminated_vectors() {
        let d = tempfile::tempdir().unwrap();
        let nrrd = d.path().join("scan.nrrd");
        std::fs::write(&nrrd, b"NRRD0005\ntype: uint8\nsizes: 2 2 2\nspace directions: (-1e-200,0,0) (0,3.125,0) (0,0,4)\n\nabcdefgh").unwrap();
        assert_eq!(agrees(&nrrd).voxel_um, [1e-200, 3.125, 4.0]);
        std::fs::write(&nrrd, b"NRRD0005\ntype: uint8\nsizes: 2 2 2\nspace directions: (2,0,0) (0,3,0) (0,0,4\nspacings: 2 3 4\n\nabcdefgh").unwrap();
        assert!(probe_source(&nrrd).unwrap_err().to_string().contains("unterminated vector in space directions"));
    }

    #[test]
    fn things_that_are_no_scan() {
        let d = tempfile::tempdir().unwrap();
        let text = |p: &Path| probe(p).unwrap_err().to_string();
        assert!(matches!(probe(&d.path().join("nope")), Err(Error::NotFound(_))));
        assert!(text(d.path()).contains("not a scan"));
        let notes = d.path().join("notes.txt");
        std::fs::write(&notes, "hello").unwrap();
        assert!(text(&notes).contains("not a scan"));
        let one = d.path().join("picture.png");
        write_slice(&one);
        assert!(text(&one).contains("one image"));
        let raw = d.path().join("unknown.raw");
        std::fs::write(&raw, [0u8; 8]).unwrap();
        assert!(text(&raw).contains("size is not known"));
        let nrrd = d.path().join("broken.nrrd");
        std::fs::write(&nrrd, "junk\n").unwrap();
        assert!(text(&nrrd).contains("not a NRRD"));
        std::fs::write(&nrrd, "NRRD0004\ntype: uint8\ndimension: 3\nsizes: 100 100 100\n\nabc").unwrap();
        assert!(text(&nrrd).contains("truncated"));
        std::fs::write(&nrrd, "NRRD0004\ntype: float\nsizes: 2 2 2\n\n").unwrap();
        assert!(text(&nrrd).contains("only 8 or 16 bit"));
    }
}
