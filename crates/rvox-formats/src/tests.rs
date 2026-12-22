use super::*;
use rvox_core::{Dims, phantom};
use std::fs;
use std::path::PathBuf;

fn tok() -> (CancelToken, Progress) {
    (CancelToken::new(), Progress::default())
}

fn vols() -> Vec<Volume> {
    let odd = phantom::generate(Dims::new(20, 13, 7), [4.0, 4.0, 12.5]);
    let data: Vec<u16> = (0..11 * 5 * 9).map(|i| (i * 977 % 65536) as u16).collect();
    let odd16 = Volume::from_u16(Dims::new(11, 5, 9), [2.5, 2.5, 7.0], data).unwrap();
    vec![phantom::cube(24), phantom::cube_u16(24), odd, odd16]
}

fn same(a: &Volume, b: &Volume, spacing: bool) {
    assert_eq!(a.dims(), b.dims());
    assert_eq!(a.voxel_type(), b.voxel_type());
    assert_eq!(a.as_bytes(), b.as_bytes());
    if spacing {
        for (x, y) in a.spacing_um().iter().zip(b.spacing_um()) {
            assert!((x - y).abs() < 1e-9, "{x} vs {y}");
        }
    }
}

#[test]
fn raw_roundtrip_and_guess() {
    let dir = tempfile::tempdir().unwrap();
    for (i, v) in vols().iter().enumerate() {
        let d = v.dims();
        let bits = if v.voxel_type() == rvox_core::VoxelType::U8 { "u8" } else { "u16" };
        let p = dir.path().join(format!("my scan{i}_{}x{}x{}_{bits}_5um.raw", d.x, d.y, d.z));
        let spec = write_raw(&p, v).unwrap();
        assert_eq!(spec.dims, d);
        let (c, pr) = tok();
        let r = read_raw(&p, &spec, &c, &pr).unwrap();
        same(v, &r, true);
        assert_eq!(pr.done(), pr.total());
        let g = guess_raw_spec(&p).unwrap();
        assert_eq!((g.dims, g.voxel, g.header_bytes, g.spacing_um), (d, v.voxel_type(), 0, [5.0; 3]));
        let r = read_volume(&p, &c, &pr).unwrap();
        same(v, &r, false);
        assert!(r.meta.spacing_known);
        assert_eq!(r.meta.source_dims, Some(d));
        assert_eq!(r.meta.decimation, 1);
    }
}

#[test]
fn guess_variants() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a_4x3x2_8bit.raw");
    fs::write(&p, vec![0u8; 24]).unwrap();
    assert_eq!(guess_raw_spec(&p).unwrap().voxel, rvox_core::VoxelType::U8);
    // no type token: inferred from size
    let p = dir.path().join("a_4x3x2.raw");
    fs::write(&p, vec![0u8; 48]).unwrap();
    assert_eq!(guess_raw_spec(&p).unwrap().voxel, rvox_core::VoxelType::U16);
    // too small
    fs::write(&p, vec![0u8; 20]).unwrap();
    assert!(guess_raw_spec(&p).is_none());
    // header present
    let p = dir.path().join("b_4x3x2_u16_be.raw");
    fs::write(&p, vec![0u8; 48 + 100]).unwrap();
    let g = guess_raw_spec(&p).unwrap();
    assert_eq!((g.header_bytes, g.big_endian), (100, true));
    // no dims
    let p = dir.path().join("plain.raw");
    fs::write(&p, [0u8; 8]).unwrap();
    assert!(guess_raw_spec(&p).is_none());
    let (c, pr) = tok();
    assert!(matches!(read_volume(&p, &c, &pr), Err(Error::Invalid(_))));
}

#[test]
fn raw_big_endian_and_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let v = phantom::cube_u16(10);
    let be: Vec<u8> = v.as_u16().unwrap().iter().flat_map(|x| x.to_be_bytes()).collect();
    let p = dir.path().join("be.raw");
    fs::write(&p, &be).unwrap();
    let spec = RawSpec { dims: v.dims(), voxel: v.voxel_type(), big_endian: true, header_bytes: 0, spacing_um: [10.0; 3] };
    let (c, pr) = tok();
    same(&v, &read_raw(&p, &spec, &c, &pr).unwrap(), true);
    fs::write(&p, &be[..be.len() - 3]).unwrap();
    assert!(matches!(read_raw(&p, &spec, &c, &pr), Err(Error::Invalid(_))));
    let bad = RawSpec { dims: Dims::new(0, 1, 1), ..spec.clone() };
    assert!(read_raw(&p, &bad, &c, &pr).is_err());
    let bad = RawSpec { spacing_um: [0.0; 3], ..spec };
    assert!(read_raw(&p, &bad, &c, &pr).is_err());
}

#[test]
fn nrrd_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    for (i, v) in vols().iter().enumerate() {
        let p = dir.path().join(format!("v{i}.nrrd"));
        write_nrrd(&p, v).unwrap();
        assert!(is_volume_file(&p));
        let (c, pr) = tok();
        let r = read_volume(&p, &c, &pr).unwrap();
        same(v, &r, true);
        assert_eq!(r.spacing_um(), v.spacing_um());
        assert!(r.meta.spacing_known);
        assert_eq!(r.meta.name, format!("v{i}"));
        assert_eq!(r.meta.source.as_deref(), Some(p.as_path()));
    }
}

fn header_with(extra: &str, ty: &str) -> String {
    format!("NRRD0004\ntype: {ty}\ndimension: 3\nsizes: 2 2 2\n{extra}\n\n")
}

#[test]
fn nrrd_variants() {
    let dir = tempfile::tempdir().unwrap();
    let (c, pr) = tok();
    // big endian u16 + mm units via spacings
    let vals: Vec<u16> = (0..8).map(|i| 300 + i).collect();
    let mut bytes = header_with("endian: big\nencoding: raw\nspacings: 0.01 0.01 0.02\nunits: \"mm\" \"mm\" \"mm\"", "ushort").into_bytes();
    bytes.extend(vals.iter().flat_map(|x| x.to_be_bytes()));
    let p = dir.path().join("be.nrrd");
    fs::write(&p, &bytes).unwrap();
    let r = read_nrrd(&p, &c, &pr).unwrap();
    assert_eq!(r.as_u16().unwrap(), vals.as_slice());
    assert!((r.spacing_um()[0] - 10.0).abs() < 1e-9 && (r.spacing_um()[2] - 20.0).abs() < 1e-9);
    // no spacing -> unknown
    let mut b = header_with("encoding: raw", "uint8").into_bytes();
    b.extend([1u8; 8]);
    fs::write(&p, &b).unwrap();
    let r = read_nrrd(&p, &c, &pr).unwrap();
    assert!(!r.meta.spacing_known);
    // detached
    let h = dir.path().join("d.nhdr");
    fs::write(&h, header_with("encoding: raw\ndata file: d.dat\nspace directions: (3,0,0) (0,3,0) (0,0,4)\nspace units: \"microns\" \"microns\" \"microns\"", "uint8")).unwrap();
    fs::write(dir.path().join("d.dat"), [7u8; 8]).unwrap();
    let r = read_volume(&h, &c, &pr).unwrap();
    assert_eq!((r.as_u8().unwrap(), r.spacing_um()), (&[7u8; 8][..], [3.0, 3.0, 4.0]));
    // detached with byte skip
    fs::write(&h, header_with("encoding: raw\ndata file: d.dat\nbyte skip: 2", "uint8")).unwrap();
    fs::write(dir.path().join("d.dat"), [9u8; 10]).unwrap();
    assert_eq!(read_nrrd(&h, &c, &pr).unwrap().as_u8().unwrap(), &[9u8; 8]);
    // truncated
    fs::write(dir.path().join("d.dat"), [9u8; 5]).unwrap();
    assert!(matches!(read_nrrd(&h, &c, &pr), Err(Error::Invalid(_))));
}

#[test]
fn nrrd_unsupported_and_bad() {
    let dir = tempfile::tempdir().unwrap();
    let (c, pr) = tok();
    let p = dir.path().join("x.nrrd");
    for (extra, ty) in [("encoding: gzip", "uint8"), ("encoding: ascii", "uint8"), ("encoding: raw", "float"), ("encoding: raw", "int16")] {
        fs::write(&p, header_with(extra, ty)).unwrap();
        assert!(matches!(read_nrrd(&p, &c, &pr), Err(Error::Unsupported(_))), "{extra} {ty}");
    }
    fs::write(&p, "NRRD0004\ntype: uint8\ndimension: 4\nsizes: 2 2 2 2\nencoding: raw\n\n").unwrap();
    assert!(matches!(read_nrrd(&p, &c, &pr), Err(Error::Unsupported(_))));
    fs::write(&p, "not a nrrd at all").unwrap();
    assert!(matches!(read_nrrd(&p, &c, &pr), Err(Error::Invalid(_))));
    fs::write(&p, [0u8; 0]).unwrap();
    assert!(read_nrrd(&p, &c, &pr).is_err());
    fs::write(&p, [0xffu8; 100]).unwrap();
    assert!(read_nrrd(&p, &c, &pr).is_err());
    // truncated attached
    let v = phantom::cube(10);
    write_nrrd(&p, &v).unwrap();
    let b = fs::read(&p).unwrap();
    fs::write(&p, &b[..b.len() - 1]).unwrap();
    assert!(matches!(read_nrrd(&p, &c, &pr), Err(Error::Invalid(_))));
    // missing file
    assert!(matches!(read_nrrd(&dir.path().join("nope.nrrd"), &c, &pr), Err(Error::Io { .. })));
}

#[test]
fn mhd_roundtrip_and_variants() {
    let dir = tempfile::tempdir().unwrap();
    let (c, pr) = tok();
    for (i, v) in vols().iter().enumerate() {
        let p = dir.path().join(format!("m{i}.mhd"));
        let raw = write_mhd(&p, v).unwrap();
        assert!(raw.exists());
        same(v, &read_volume(&p, &c, &pr).unwrap(), true);
    }
    // .mha with LOCAL data and MSB
    let vals: Vec<u16> = (0..8).map(|i| 1000 + i).collect();
    let mut b = b"NDims = 3\nDimSize = 2 2 2\nElementSpacing = 0.5 0.5 1\nElementType = MET_USHORT\nElementByteOrderMSB = True\nElementDataFile = LOCAL\n".to_vec();
    b.extend(vals.iter().flat_map(|x| x.to_be_bytes()));
    let p = dir.path().join("a.mha");
    fs::write(&p, &b).unwrap();
    let r = read_volume(&p, &c, &pr).unwrap();
    assert_eq!(r.as_u16().unwrap(), vals.as_slice());
    assert_eq!(r.spacing_um(), [500.0, 500.0, 1000.0]);
    // header size
    let p = dir.path().join("h.mhd");
    fs::write(&p, "NDims = 3\nDimSize = 2 2 2\nElementType = MET_UCHAR\nHeaderSize = 4\nElementDataFile = h.raw\n").unwrap();
    fs::write(dir.path().join("h.raw"), [1u8, 2, 3, 4, 5, 5, 5, 5, 5, 5, 5, 5]).unwrap();
    assert_eq!(read_mhd(&p, &c, &pr).unwrap().as_u8().unwrap(), &[5u8; 8]);
    // unsupported
    fs::write(&p, "NDims = 3\nDimSize = 2 2 2\nElementType = MET_UCHAR\nCompressedData = True\nElementDataFile = h.raw\n").unwrap();
    assert!(matches!(read_mhd(&p, &c, &pr), Err(Error::Unsupported(_))));
    fs::write(&p, "NDims = 3\nDimSize = 2 2 2\nElementType = MET_FLOAT\nElementDataFile = h.raw\n").unwrap();
    assert!(matches!(read_mhd(&p, &c, &pr), Err(Error::Unsupported(_))));
    // truncated
    fs::write(&p, "NDims = 3\nDimSize = 4 4 4\nElementType = MET_UCHAR\nElementDataFile = h.raw\n").unwrap();
    assert!(matches!(read_mhd(&p, &c, &pr), Err(Error::Invalid(_))));
    fs::write(&p, "garbage").unwrap();
    assert!(read_mhd(&p, &c, &pr).is_err());
}

fn read_back_tiffs(paths: &[PathBuf], v: &Volume) {
    let d = v.dims();
    assert_eq!(paths.len(), d.z as usize);
    let mut out8 = Vec::new();
    let mut out16 = Vec::new();
    for p in paths {
        let mut dec = tiff::decoder::Decoder::new(std::io::BufReader::new(fs::File::open(p).unwrap())).unwrap();
        assert_eq!(dec.dimensions().unwrap(), (d.x, d.y));
        match dec.read_image().unwrap() {
            tiff::decoder::DecodingResult::U8(a) => out8.extend(a),
            tiff::decoder::DecodingResult::U16(a) => out16.extend(a),
            _ => panic!("type"),
        }
    }
    match v.voxel_type() {
        rvox_core::VoxelType::U8 => assert_eq!(out8, v.as_u8().unwrap()),
        rvox_core::VoxelType::U16 => assert_eq!(out16, v.as_u16().unwrap()),
    }
}

#[test]
fn tiff_stack_files() {
    let dir = tempfile::tempdir().unwrap();
    let (c, pr) = tok();
    for (i, v) in vols().iter().enumerate() {
        let sub = dir.path().join(format!("s{i}"));
        let paths = write_tiff_stack(&sub, "sl", v, &c, &pr).unwrap();
        assert_eq!(paths[0].file_name().unwrap(), "sl0000.tif");
        assert_eq!(pr.done(), pr.total());
        read_back_tiffs(&paths, v);
    }
}

fn write_multipage(path: &std::path::Path, v: &Volume) {
    use tiff::encoder::{TiffEncoder, colortype};
    let d = v.dims();
    let mut enc = TiffEncoder::new(std::io::BufWriter::new(fs::File::create(path).unwrap())).unwrap();
    for z in 0..d.z as usize {
        let n = d.slice_len();
        if let Some(a) = v.as_u8() {
            enc.write_image::<colortype::Gray8>(d.x, d.y, &a[z * n..(z + 1) * n]).unwrap();
        } else {
            enc.write_image::<colortype::Gray16>(d.x, d.y, &v.as_u16().unwrap()[z * n..(z + 1) * n]).unwrap();
        }
    }
}

#[test]
fn multipage_tiff_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let (c, pr) = tok();
    for (i, v) in vols().iter().enumerate() {
        let p = dir.path().join(format!("mp{i}.tif"));
        write_multipage(&p, v);
        assert!(is_volume_file(&p));
        let r = read_volume(&p, &c, &pr).unwrap();
        same(v, &r, false);
        assert!(!r.meta.spacing_known);
    }
    // single page tiff is not "multi-page plausible"
    let sp = write_tiff_stack(&dir.path().join("one"), "a", &phantom::cube(4), &c, &pr).unwrap();
    assert!(!is_volume_file(&sp[0]));
    // truncated
    let p = dir.path().join("mp0.tif");
    let b = fs::read(&p).unwrap();
    fs::write(&p, &b[..b.len() / 2]).unwrap();
    assert!(read_volume(&p, &c, &pr).is_err());
    // rgb unsupported
    let p = dir.path().join("rgb.tif");
    let mut enc = tiff::encoder::TiffEncoder::new(std::io::BufWriter::new(fs::File::create(&p).unwrap())).unwrap();
    enc.write_image::<tiff::encoder::colortype::RGB8>(2, 2, &[0u8; 12]).unwrap();
    drop(enc);
    assert!(matches!(read_tiff_stack(&p, &c, &pr), Err(Error::Unsupported(_))));
}

#[test]
fn bmp_stack() {
    let dir = tempfile::tempdir().unwrap();
    let (c, pr) = tok();
    let v = phantom::generate(Dims::new(13, 6, 3), [1.0; 3]);
    let paths = write_bmp_stack(dir.path(), "b", &v, &c, &pr).unwrap();
    assert_eq!(paths.len(), 3);
    let img = image::open(&paths[1]).unwrap();
    assert_eq!((img.width(), img.height()), (13, 6));
    let b = fs::read(&paths[2]).unwrap();
    assert_eq!(u16::from_le_bytes([b[28], b[29]]), 8);
    let off = u32::from_le_bytes([b[10], b[11], b[12], b[13]]) as usize;
    assert_eq!(off, 1078);
    let stride = 16;
    let s = &v.as_u8().unwrap()[2 * 13 * 6..];
    for y in 0..6 {
        let row = &b[off + (5 - y) * stride..off + (5 - y) * stride + 13];
        assert_eq!(row, &s[y * 13..(y + 1) * 13]);
    }
    assert!(matches!(write_bmp_stack(dir.path(), "x", &phantom::cube_u16(4), &c, &pr), Err(Error::Unsupported(_))));
}

#[test]
fn cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let v = phantom::cube(16);
    let p = dir.path().join("c.nrrd");
    write_nrrd(&p, &v).unwrap();
    let (c, pr) = tok();
    c.cancel();
    assert!(matches!(read_volume(&p, &c, &pr), Err(Error::Cancelled)));
    let tp = dir.path().join("mp.tif");
    write_multipage(&tp, &v);
    assert!(matches!(read_volume(&tp, &c, &pr), Err(Error::Cancelled)));
    assert!(matches!(write_tiff_stack(&dir.path().join("o"), "a", &v, &c, &pr), Err(Error::Cancelled)));
    assert!(matches!(write_bmp_stack(&dir.path().join("o2"), "a", &v, &c, &pr), Err(Error::Cancelled)));
}

#[test]
fn dispatch_misc() {
    assert!(!is_volume_file(std::path::Path::new("a.txt")));
    assert!(!is_volume_file(std::path::Path::new("missing.tif")));
    assert!(is_volume_file(std::path::Path::new("A.NRRD")));
    let (c, pr) = tok();
    assert!(matches!(read_volume(std::path::Path::new("a.txt"), &c, &pr), Err(Error::Unsupported(_))));
}
