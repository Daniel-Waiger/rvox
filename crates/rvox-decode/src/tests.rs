use super::*;
use std::io::Write;

// ---------- deterministic test data ----------

fn grey(w: u32, h: u32, wide: bool, seed: u32) -> Vec<u16> {
    let mut s = seed.wrapping_mul(2654435761).wrapping_add(12345);
    (0..w * h)
        .map(|_| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = (s >> 8) as u16;
            if wide { v } else { v & 0xFF }
        })
        .collect()
}

// ---------- file writers ----------

fn bmp8(w: u32, h: u32, top_down: bool, lut: &[u8; 256], pix: &[u16]) -> Vec<u8> {
    let stride = (w as usize).div_ceil(4) * 4;
    let off = 14 + 40 + 1024;
    let mut b = Vec::new();
    b.extend(b"BM");
    b.extend(((off + stride * h as usize) as u32).to_le_bytes());
    b.extend([0u8; 4]);
    b.extend((off as u32).to_le_bytes());
    b.extend(40u32.to_le_bytes());
    b.extend((w as i32).to_le_bytes());
    b.extend((if top_down { -(h as i32) } else { h as i32 }).to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(8u16.to_le_bytes());
    b.extend([0u8; 24]);
    for &v in lut.iter() {
        b.extend([v, v, v, 0]);
    }
    let rows: Vec<u32> = if top_down { (0..h).collect() } else { (0..h).rev().collect() };
    for y in rows {
        for x in 0..w {
            b.push(pix[(y * w + x) as usize] as u8);
        }
        b.resize(b.len() + stride - w as usize, 0);
    }
    b
}

fn identity_lut() -> [u8; 256] {
    std::array::from_fn(|i| i as u8)
}

fn bmp_rgb(w: u32, h: u32, top_down: bool, bytes_pp: usize, rgb: &[[u8; 3]]) -> Vec<u8> {
    let stride = (w as usize * bytes_pp).div_ceil(4) * 4;
    let off = 54;
    let mut b = Vec::new();
    b.extend(b"BM");
    b.extend(((off + stride * h as usize) as u32).to_le_bytes());
    b.extend([0u8; 4]);
    b.extend((off as u32).to_le_bytes());
    b.extend(40u32.to_le_bytes());
    b.extend((w as i32).to_le_bytes());
    b.extend((if top_down { -(h as i32) } else { h as i32 }).to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(((bytes_pp * 8) as u16).to_le_bytes());
    b.extend([0u8; 24]);
    let rows: Vec<u32> = if top_down { (0..h).collect() } else { (0..h).rev().collect() };
    for y in rows {
        for x in 0..w {
            let p = rgb[(y * w + x) as usize];
            b.extend([p[2], p[1], p[0]]);
            if bytes_pp == 4 {
                b.push(255);
            }
        }
        b.resize(b.len() + stride - w as usize * bytes_pp, 0);
    }
    b
}

struct TiffOpts {
    be: bool,
    rps: u32,
    min_white: bool,
    reverse_strips: bool,
    wide: bool,
    compression: u16,
}

impl Default for TiffOpts {
    fn default() -> Self {
        Self { be: false, rps: u32::MAX, min_white: false, reverse_strips: false, wide: true, compression: 1 }
    }
}

/// `pix` are the stored sample values (as written, MinIsWhite not applied).
fn tiff(w: u32, h: u32, o: &TiffOpts, pix: &[u16]) -> Vec<u8> {
    let p16 = |v: u16| if o.be { v.to_be_bytes() } else { v.to_le_bytes() };
    let p32 = |v: u32| if o.be { v.to_be_bytes() } else { v.to_le_bytes() };
    let rps = o.rps.min(h);
    let ns = h.div_ceil(rps) as usize;
    let mut b = Vec::new();
    b.extend(if o.be { b"MM\0*" } else { b"II*\0" });
    b.extend(p32(0)); // IFD offset patched later
    let mut strip_data: Vec<Vec<u8>> = Vec::new();
    for k in 0..ns as u32 {
        let mut d = Vec::new();
        for y in k * rps..((k + 1) * rps).min(h) {
            for x in 0..w {
                let v = pix[(y * w + x) as usize];
                if o.wide { d.extend(p16(v)) } else { d.push(v as u8) }
            }
        }
        strip_data.push(d);
    }
    let mut offs = vec![0u32; ns];
    let mut counts = vec![0u32; ns];
    let order: Vec<usize> = if o.reverse_strips { (0..ns).rev().collect() } else { (0..ns).collect() };
    for k in order {
        offs[k] = b.len() as u32;
        counts[k] = strip_data[k].len() as u32;
        b.extend(&strip_data[k]);
    }
    let offs_pos = b.len() as u32;
    for &v in &offs {
        b.extend(p32(v));
    }
    let counts_pos = b.len() as u32;
    for &v in &counts {
        b.extend(p32(v));
    }
    let ifd = b.len() as u32;
    let entries: Vec<(u16, u16, u32, [u8; 4])> = {
        let short = |v: u16| {
            let mut a = [0u8; 4];
            a[..2].copy_from_slice(&p16(v));
            a
        };
        let long = p32;
        vec![
            (256, 4, 1, long(w)),
            (257, 4, 1, long(h)),
            (258, 3, 1, short(if o.wide { 16 } else { 8 })),
            (259, 3, 1, short(o.compression)),
            (262, 3, 1, short(if o.min_white { 0 } else { 1 })),
            (273, 4, ns as u32, if ns == 1 { long(offs[0]) } else { long(offs_pos) }),
            (277, 3, 1, short(1)),
            (278, 4, 1, long(rps)),
            (279, 4, ns as u32, if ns == 1 { long(counts[0]) } else { long(counts_pos) }),
        ]
    };
    b.extend(p16(entries.len() as u16));
    for (t, ty, c, v) in entries {
        b.extend(p16(t));
        b.extend(p16(ty));
        b.extend(p32(c));
        b.extend(v);
    }
    b.extend(p32(0));
    b[4..8].copy_from_slice(&p32(ifd));
    b
}

// ---------- naive reference ----------

fn reference(samples: &[u32], w: u32, roi: [u32; 4], step: u32, filter: XyFilter) -> Vec<u32> {
    let [x0, y0, x1, y1] = roi;
    let ow = (x1 - x0).div_ceil(step);
    let oh = (y1 - y0).div_ceil(step);
    let mut out = Vec::new();
    for oy in 0..oh {
        for ox in 0..ow {
            let (sx, sy) = (x0 + ox * step, y0 + oy * step);
            if filter == XyFilter::Point || step == 1 {
                out.push(samples[(sy * w + sx) as usize]);
            } else {
                let (mut sum, mut n) = (0u64, 0u64);
                for y in sy..(sy + step).min(y1) {
                    for x in sx..(sx + step).min(x1) {
                        sum += samples[(y * w + x) as usize] as u64;
                        n += 1;
                    }
                }
                out.push(((sum + n / 2) / n) as u32);
            }
        }
    }
    out
}

fn same<T: PartialEq + std::fmt::Debug>(got: &[T], want: &[T], ctx: &str) {
    if got != want {
        let i = got.iter().zip(want).position(|(a, b)| a != b);
        panic!("{ctx}: len {} vs {}, first diff at {:?}: {:?} vs {:?}", got.len(), want.len(), i, i.map(|i| &got[i]), i.map(|i| &want[i]));
    }
}

fn to_u8(v: u16, src16: bool) -> u32 {
    if src16 { (v >> 8) as u32 } else { v as u32 }
}
fn to_u16(v: u16, src16: bool) -> u32 {
    if src16 { v as u32 } else { v as u32 * 257 }
}

/// Decode `file` through every route and compare with the reference built from `truth`
/// (the grey values the file is supposed to contain).
fn check_all(file: &[u8], truth: &[u16], w: u32, h: u32, src16: bool) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a b").with_extension("bin");
    std::fs::File::create(&path).unwrap().write_all(file).unwrap();
    let info = probe(&path).unwrap();
    assert_eq!((info.width, info.height), (w, h));
    assert_eq!(info.voxel == VoxelType::U16, src16);
    let s8: Vec<u32> = truth.iter().map(|&v| to_u8(v, src16)).collect();
    let s16: Vec<u32> = truth.iter().map(|&v| to_u16(v, src16)).collect();
    let rois: Vec<Option<[u32; 4]>> = [None, Some([3, 2, w - 1, h - 1]), Some([5, 4, 9.min(w), 7.min(h)]), Some([0, 1, w, h])]
        .into_iter()
        .filter(|r| r.is_none_or(|[x0, y0, x1, y1]| x0 < x1 && y0 < y1))
        .collect();
    let mut scratch = Scratch::default();
    for roi in rois {
        for step in [1, 2, 3, 4, 5, 8] {
            for filter in [XyFilter::Point, XyFilter::Box] {
                let plan = DecodePlan::new(info, roi, step, filter).unwrap();
                let r = roi.unwrap_or([0, 0, w, h]);
                let want8: Vec<u8> = reference(&s8, w, r, step, filter).iter().map(|&v| v as u8).collect();
                let want16: Vec<u16> = reference(&s16, w, r, step, filter).iter().map(|&v| v as u16).collect();
                assert_eq!(want8.len(), plan.out_len());
                let ctx = format!("roi {roi:?} step {step} {filter:?}");
                let mut o8 = vec![0u8; plan.out_len()];
                decode_u8(&path, &plan, &mut scratch, &mut o8).unwrap();
                same(&o8, &want8, &format!("u8 file {ctx}"));
                o8.fill(0);
                decode_u8_from_bytes(file, &plan, &mut scratch, &mut o8).unwrap();
                same(&o8, &want8, &format!("u8 mem {ctx}"));
                let mut o16 = vec![0u16; plan.out_len()];
                decode_u16(&path, &plan, &mut scratch, &mut o16).unwrap();
                same(&o16, &want16, &format!("u16 file {ctx}"));
                o16.fill(0);
                decode_u16_from_bytes(file, &plan, &mut scratch, &mut o16).unwrap();
                same(&o16, &want16, &format!("u16 mem {ctx}"));
            }
        }
    }
}

// ---------- tests ----------

#[test]
fn plan_validation_and_size_rule() {
    let info = SliceInfo { width: 10, height: 7, voxel: VoxelType::U8, format: SliceFormat::Bmp };
    let p = DecodePlan::new(info, None, 4, XyFilter::Box).unwrap();
    assert_eq!((p.out_width(), p.out_height()), (3, 2));
    let d = rvox_core::Dims::new(10, 7, 1).decimated(4);
    assert_eq!((p.out_width(), p.out_height()), (d.x, d.y));
    assert!(DecodePlan::new(info, None, 0, XyFilter::Point).is_err());
    assert!(DecodePlan::new(info, Some([0, 0, 11, 7]), 1, XyFilter::Point).is_err());
    assert!(DecodePlan::new(info, Some([3, 3, 3, 5]), 1, XyFilter::Point).is_err());
}

#[test]
fn bmp8_identity_both_orientations_odd_widths() {
    for (w, h) in [(37, 19), (40, 16), (1, 1), (13, 33)] {
        let g = grey(w, h, false, w + h);
        for td in [false, true] {
            check_all(&bmp8(w, h, td, &identity_lut(), &g), &g, w, h, false);
        }
    }
}

#[test]
fn bmp8_palette_lut() {
    let lut: [u8; 256] = std::array::from_fn(|i| 255 - i as u8);
    let (w, h) = (31, 17);
    let g = grey(w, h, false, 5);
    let truth: Vec<u16> = g.iter().map(|&v| lut[v as usize] as u16).collect();
    for td in [false, true] {
        check_all(&bmp8(w, h, td, &lut, &g), &truth, w, h, false);
    }
}

#[test]
fn bmp_colour_to_luma() {
    let (w, h) = (23, 14);
    let g = grey(w, h, true, 9);
    let rgb: Vec<[u8; 3]> = g.iter().map(|&v| [v as u8, (v >> 4) as u8, (v >> 8) as u8]).collect();
    let truth: Vec<u16> = rgb.iter().map(|p| parse::luma(p[0], p[1], p[2]) as u16).collect();
    for bpp in [3, 4] {
        for td in [false, true] {
            check_all(&bmp_rgb(w, h, td, bpp, &rgb), &truth, w, h, false);
        }
    }
}

#[test]
fn tiff_variants() {
    let (w, h) = (29, 23);
    for wide in [false, true] {
        let g = grey(w, h, wide, 77);
        for be in [false, true] {
            for rps in [u32::MAX, 1, 5, 23] {
                for rev in [false, true] {
                    let o = TiffOpts { be, rps, reverse_strips: rev, wide, ..Default::default() };
                    check_all(&tiff(w, h, &o, &g), &g, w, h, wide);
                }
            }
            let o = TiffOpts { be, rps: 4, min_white: true, wide, ..Default::default() };
            let inv: Vec<u16> = g.iter().map(|&v| if wide { !v } else { 255 - v }).collect();
            check_all(&tiff(w, h, &o, &g), &inv, w, h, wide);
        }
    }
}

#[test]
fn matches_image_crate_bit_exact() {
    let (w, h) = (45, 31);
    let g8 = grey(w, h, false, 1);
    let g16 = grey(w, h, true, 2);
    let plan = |i| DecodePlan::new(i, None, 1, XyFilter::Point).unwrap();
    let mut sc = Scratch::default();
    for td in [false, true] {
        let f = bmp8(w, h, td, &identity_lut(), &g8);
        let want = image::load_from_memory(&f).unwrap().to_luma8().into_raw();
        let p = plan(probe_bytes(&f).unwrap());
        let mut out = vec![0u8; p.out_len()];
        decode_u8_from_bytes(&f, &p, &mut sc, &mut out).unwrap();
        assert_eq!(out, want);
    }
    for be in [false, true] {
        let f = tiff(w, h, &TiffOpts { be, rps: 7, ..Default::default() }, &g16);
        let want = image::load_from_memory(&f).unwrap().to_luma16().into_raw();
        let p = plan(probe_bytes(&f).unwrap());
        let mut out = vec![0u16; p.out_len()];
        decode_u16_from_bytes(&f, &p, &mut sc, &mut out).unwrap();
        assert_eq!(out, want);
        let f = tiff(w, h, &TiffOpts { be, rps: 7, wide: false, ..Default::default() }, &g8);
        let want = image::load_from_memory(&f).unwrap().to_luma8().into_raw();
        let mut out = vec![0u8; p.out_len()];
        decode_u8_from_bytes(&f, &p, &mut sc, &mut out).unwrap();
        assert_eq!(out, want);
    }
}

#[test]
fn fallback_png_and_compressed_tiff_paths() {
    let (w, h) = (33, 21);
    let g8 = grey(w, h, false, 3);
    let g16 = grey(w, h, true, 4);
    let mut png8 = Vec::new();
    image::ImageBuffer::<image::Luma<u8>, _>::from_raw(w, h, g8.iter().map(|&v| v as u8).collect::<Vec<_>>())
        .unwrap()
        .write_to(&mut std::io::Cursor::new(&mut png8), image::ImageFormat::Png)
        .unwrap();
    let mut png16 = Vec::new();
    image::ImageBuffer::<image::Luma<u16>, _>::from_raw(w, h, g16.clone())
        .unwrap()
        .write_to(&mut std::io::Cursor::new(&mut png16), image::ImageFormat::Png)
        .unwrap();
    assert_eq!(probe_bytes(&png8).unwrap().format, SliceFormat::Png);
    assert_eq!(probe_bytes(&png16).unwrap().voxel, VoxelType::U16);
    check_all(&png8, &g8, w, h, false);
    check_all(&png16, &g16, w, h, true);
    // A TIFF flagged as LZW must be routed to the fallback (which then fails cleanly on our fake data).
    let f = tiff(w, h, &TiffOpts { compression: 5, ..Default::default() }, &g16);
    assert!(matches!(
        parse::parse(&MemSrc(&f), &mut Default::default(), &mut Vec::new()).unwrap(),
        Parsed::Fallback
    ));
    assert!(probe_bytes(&f).is_err());
}

#[test]
fn errors_not_panics() {
    let (w, h) = (37, 19);
    let g = grey(w, h, false, 8);
    let g16 = grey(w, h, true, 8);
    let files = [
        bmp8(w, h, false, &identity_lut(), &g),
        bmp8(w, h, true, &identity_lut(), &g),
        tiff(w, h, &TiffOpts { rps: 4, ..Default::default() }, &g16),
        tiff(w, h, &TiffOpts { wide: false, ..Default::default() }, &g),
    ];
    let mut sc = Scratch::default();
    for f in &files {
        let info = probe_bytes(f).unwrap();
        for filter in [XyFilter::Point, XyFilter::Box] {
            for step in [1, 4] {
                let plan = DecodePlan::new(info, None, step, filter).unwrap();
                let mut out = vec![0u8; plan.out_len()];
                decode_u8_from_bytes(f, &plan, &mut sc, &mut out).unwrap();
                let mut bad = vec![0u8; plan.out_len() + 1];
                assert!(decode_u8_from_bytes(f, &plan, &mut sc, &mut bad).is_err());
                bad.truncate(plan.out_len() - 1);
                assert!(decode_u8_from_bytes(f, &plan, &mut sc, &mut bad).is_err());
                for cut in [0, 1, 2, 10, 60, f.len() / 2, f.len() - 1] {
                    let r = decode_u8_from_bytes(&f[..cut], &plan, &mut sc, &mut out);
                    // A TIFF cut inside the trailing IFD or a BMP missing its last padding bytes
                    // may legitimately fail or succeed; it must never panic.
                    if cut < f.len() / 2 {
                        assert!(r.is_err(), "cut {cut}");
                    }
                }
            }
        }
        // Same through real files.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.bin");
        std::fs::write(&p, &f[..f.len() / 2]).unwrap();
        let plan = DecodePlan::new(info, None, 1, XyFilter::Point).unwrap();
        let mut out = vec![0u8; plan.out_len()];
        assert!(decode_u8(&p, &plan, &mut sc, &mut out).is_err());
        assert!(decode_u8(&dir.path().join("missing.bmp"), &plan, &mut sc, &mut out).is_err());
    }
    // Slice whose size differs from the plan.
    let other = SliceInfo { width: 10, height: 10, ..probe_bytes(&files[0]).unwrap() };
    let plan = DecodePlan::new(other, None, 1, XyFilter::Point).unwrap();
    assert!(decode_u8_from_bytes(&files[0], &plan, &mut sc, &mut [0u8; 100]).is_err());
    // Garbage and header-only files.
    let plan = DecodePlan::new(probe_bytes(&files[0]).unwrap(), None, 1, XyFilter::Point).unwrap();
    let mut out = vec![0u8; plan.out_len()];
    for junk in [&b""[..], b"BM", b"II*\0\x08\0\0\0", b"MM\0*\xff\xff\xff\xff", b"garbage garbage garbage"] {
        assert!(decode_u8_from_bytes(junk, &plan, &mut sc, &mut out).is_err());
    }
    let mut hostile = files[0].clone();
    hostile[18..22].copy_from_slice(&i32::MAX.to_le_bytes());
    assert!(decode_u8_from_bytes(&hostile, &plan, &mut sc, &mut out).is_err());
}

#[test]
fn box_rounding_is_exact_for_large_blocks() {
    // Exercises the reciprocal division with many block sizes against plain division.
    let (w, h) = (97, 61);
    let g = grey(w, h, true, 42);
    let f = tiff(w, h, &TiffOpts::default(), &g);
    let info = probe_bytes(&f).unwrap();
    let s: Vec<u32> = g.iter().map(|&v| v as u32).collect();
    let mut sc = Scratch::default();
    for step in [2, 6, 7, 16, 33, 64, 100] {
        let plan = DecodePlan::new(info, None, step, XyFilter::Box).unwrap();
        let mut out = vec![0u16; plan.out_len()];
        decode_u16_from_bytes(&f, &plan, &mut sc, &mut out).unwrap();
        let want: Vec<u16> = reference(&s, w, [0, 0, w, h], step, XyFilter::Box).iter().map(|&v| v as u16).collect();
        same(&out, &want, &format!("step {step}"));
    }
}
