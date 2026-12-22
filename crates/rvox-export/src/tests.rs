use super::*;
use rvox_core::Frame;
use std::path::Path;

fn gradient(w: u32, h: u32) -> Frame {
    let mut f = Frame::filled(w, h, [0, 0, 0, 255]);
    for y in 0..h {
        for x in 0..w {
            f.set_pixel(x, y, [(x * 255 / w.max(1)) as u8, (y * 255 / h.max(1)) as u8, 90, 255]);
        }
    }
    f
}

#[test]
fn format_from_path() {
    assert_eq!(ImageFormat::from_path(Path::new("a/b.PNG")), Some(ImageFormat::Png));
    assert_eq!(ImageFormat::from_path(Path::new("a.tiff")), Some(ImageFormat::Tiff));
    assert_eq!(ImageFormat::from_path(Path::new("a.jpeg")), Some(ImageFormat::Jpeg { quality: 90 }));
    assert_eq!(ImageFormat::from_path(Path::new("a.bmp")), Some(ImageFormat::Bmp));
    assert_eq!(ImageFormat::from_path(Path::new("a.xyz")), None);
    assert_eq!(ImageFormat::from_path(Path::new("noext")), None);
}

#[test]
fn lossless_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let f = gradient(33, 17);
    for (name, fmt) in [("a.png", ImageFormat::Png), ("a.tif", ImageFormat::Tiff), ("a.bmp", ImageFormat::Bmp)] {
        let p = dir.path().join("sub dir").join(name);
        save_frame(&f, &p, fmt).unwrap();
        let img = image::open(&p).unwrap().to_rgb8();
        assert_eq!((img.width(), img.height()), (33, 17));
        for (i, px) in img.pixels().enumerate() {
            assert_eq!(px.0, [f.rgba[i * 4], f.rgba[i * 4 + 1], f.rgba[i * 4 + 2]], "{name} px {i}");
        }
    }
}

#[test]
fn jpeg_round_trip_close() {
    let dir = tempfile::tempdir().unwrap();
    let f = Frame::filled(32, 32, [200, 100, 50, 255]);
    let p = dir.path().join("a.jpg");
    save_frame(&f, &p, ImageFormat::Jpeg { quality: 95 }).unwrap();
    let img = image::open(&p).unwrap().to_rgb8();
    let px = img.get_pixel(16, 16).0;
    assert!((px[0] as i32 - 200).abs() < 8 && (px[1] as i32 - 100).abs() < 8 && (px[2] as i32 - 50).abs() < 8);
}

#[test]
fn bad_frame_is_error() {
    let dir = tempfile::tempdir().unwrap();
    let bad = Frame { width: 4, height: 4, rgba: vec![0; 3] };
    assert!(save_frame(&bad, &dir.path().join("x.png"), ImageFormat::Png).is_err());
}

#[test]
fn sequence_naming_and_size_check() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = SequenceWriter::new(&dir.path().join("seq"), "turn_", ImageFormat::Png, 4).unwrap();
    let f = gradient(8, 8);
    let p0 = s.write(&f).unwrap();
    s.write(&f).unwrap();
    assert!(p0.ends_with("turn_0000.png"));
    assert!(s.write(&gradient(9, 8)).is_err());
    let all = s.finish().unwrap();
    assert_eq!(all.len(), 2);
    assert!(all[1].ends_with("turn_0001.png") && all[1].exists());
}

// ---- AVI ----

fn u32le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// Parse the file; returns the frame chunks (jpeg bytes).
fn validate_avi(bytes: &[u8], expect_frames: u32, w: u32, h: u32) -> Vec<Vec<u8>> {
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(u32le(bytes, 4) as usize, bytes.len() - 8);
    assert_eq!(&bytes[8..12], b"AVI ");
    assert_eq!(&bytes[20..24], b"hdrl");
    assert_eq!(&bytes[24..28], b"avih");
    assert_eq!(u32le(bytes, 48), expect_frames);
    assert_eq!(u32le(bytes, 64), w);
    assert_eq!(u32le(bytes, 68), h);
    assert_eq!(&bytes[108..116], b"vidsMJPG");
    assert_eq!(u32le(bytes, 140), expect_frames);
    assert_eq!(&bytes[164..168], b"strf");
    assert_eq!(&bytes[188..192], b"MJPG");
    assert_eq!(u32le(bytes, 176), w);
    assert_eq!(u32le(bytes, 180), h);
    assert_eq!(&bytes[212..216], b"LIST");
    assert_eq!(&bytes[220..224], b"movi");
    let movi_size = u32le(bytes, 216) as usize;
    let idx_pos = 216 + 4 + movi_size;
    assert_eq!(&bytes[idx_pos..idx_pos + 4], b"idx1");
    let idx_len = u32le(bytes, idx_pos + 4) as usize;
    assert_eq!(idx_len, 16 * expect_frames as usize);
    assert_eq!(idx_pos + 8 + idx_len, bytes.len());
    let mut out = Vec::new();
    for i in 0..expect_frames as usize {
        let e = idx_pos + 8 + i * 16;
        assert_eq!(&bytes[e..e + 4], b"00dc");
        let off = u32le(bytes, e + 8) as usize + 220;
        let len = u32le(bytes, e + 12) as usize;
        assert_eq!(&bytes[off..off + 4], b"00dc");
        assert_eq!(u32le(bytes, off + 4) as usize, len);
        assert_eq!(off % 2, 0);
        let jpg = bytes[off + 8..off + 8 + len].to_vec();
        let img = image::load_from_memory_with_format(&jpg, image::ImageFormat::Jpeg).unwrap();
        assert_eq!((img.width(), img.height()), (w, h));
        out.push(jpg);
    }
    out
}

fn color_frame(w: u32, h: u32, c: [u8; 3]) -> Frame {
    Frame::filled(w, h, [c[0], c[1], c[2], 255])
}

#[test]
fn avi_structure() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("m ovie").join("a.avi");
    let mut w = AviWriter::create(&p, 64, 48, 29.97, 90).unwrap();
    let cols = [[255, 0, 0], [0, 255, 0], [0, 0, 255]];
    for c in cols {
        w.write_frame(&color_frame(64, 48, c)).unwrap();
    }
    assert!(w.write_frame(&color_frame(32, 48, [0, 0, 0])).is_err());
    let info = w.finish().unwrap();
    assert_eq!(info.frames, 3);
    let bytes = std::fs::read(&p).unwrap();
    assert_eq!(info.bytes as usize, bytes.len());
    let jpgs = validate_avi(&bytes, 3, 64, 48);
    for (jpg, c) in jpgs.iter().zip(cols) {
        let img = image::load_from_memory(jpg).unwrap().to_rgb8();
        let px = img.get_pixel(32, 24).0;
        for k in 0..3 {
            assert!((px[k] as i32 - c[k] as i32).abs() < 40, "{px:?} vs {c:?}");
        }
    }
    // rate/scale
    assert_eq!(u32le(&bytes, 128), 1000);
    assert_eq!(u32le(&bytes, 132), 29970);
}

#[test]
fn avi_odd_dimensions_cropped() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("o.avi");
    let mut w = AviWriter::create(&p, 31, 17, 10.0, 80).unwrap();
    w.write_frame(&gradient(31, 17)).unwrap();
    w.write_frame(&gradient(31, 17)).unwrap();
    w.finish().unwrap();
    validate_avi(&std::fs::read(&p).unwrap(), 2, 30, 16);
}

#[test]
fn avi_zero_frames_and_drop() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("z.avi");
    let info = AviWriter::create(&p, 16, 16, 25.0, 80).unwrap().finish().unwrap();
    assert_eq!(info.frames, 0);
    validate_avi(&std::fs::read(&p).unwrap(), 0, 16, 16);

    let p2 = dir.path().join("d.avi");
    {
        let mut w = AviWriter::create(&p2, 16, 16, 25.0, 80).unwrap();
        w.write_frame(&color_frame(16, 16, [10, 200, 10])).unwrap();
    } // dropped
    validate_avi(&std::fs::read(&p2).unwrap(), 1, 16, 16);
}

#[test]
fn avi_rejects_bad_args() {
    let dir = tempfile::tempdir().unwrap();
    assert!(AviWriter::create(&dir.path().join("a.avi"), 1, 10, 25.0, 80).is_err());
    assert!(AviWriter::create(&dir.path().join("a.avi"), 10, 10, 0.0, 80).is_err());
    assert!(AviWriter::create(&dir.path().join("a.avi"), 10, 10, f32::NAN, 80).is_err());
}

// ---- overlay ----

#[test]
fn drawing_is_clipped() {
    let mut f = Frame::filled(10, 10, [0, 0, 0, 255]);
    draw_rect(&mut f, -5, -5, 8, 8, [255, 255, 255, 255]);
    assert_eq!(f.pixel(2, 2), [255, 255, 255, 255]);
    assert_eq!(f.pixel(3, 3), [0, 0, 0, 255]);
    draw_rect(&mut f, 8, 8, 1000, 1000, [255, 0, 0, 255]);
    assert_eq!(f.pixel(9, 9), [255, 0, 0, 255]);
    draw_rect(&mut f, i32::MAX, i32::MAX, i32::MAX, i32::MAX, [1, 1, 1, 255]);
    draw_line(&mut f, -100, -100, 100, 100, [0, 255, 0, 255]);
    assert_eq!(f.pixel(5, 5), [0, 255, 0, 255]);
    draw_line(&mut f, i32::MIN, 0, i32::MAX, 5, [0, 255, 0, 255]);
    draw_text(&mut f, -3, -3, "Hello", 3, [255, 255, 255, 255]);
    draw_text(&mut f, 9, 9, "Hello", 3, [255, 255, 255, 255]);
    draw_scale_bar(&mut f, 1e9, "1 mm", Corner::BottomRight, [255, 255, 255, 255]);
    let mut empty = Frame { width: 0, height: 0, rgba: vec![] };
    draw_rect(&mut empty, 0, 0, 5, 5, [1, 1, 1, 255]);
    draw_text(&mut empty, 0, 0, "x", 1, [1, 1, 1, 255]);
}

#[test]
fn alpha_blending() {
    let mut f = Frame::filled(4, 4, [0, 0, 0, 255]);
    draw_rect(&mut f, 0, 0, 4, 4, [255, 255, 255, 128]);
    let p = f.pixel(1, 1);
    assert!((p[0] as i32 - 128).abs() <= 1 && p[3] == 255);
}

#[test]
fn text_glyph_coverage() {
    // '-' is five lit pixels in row 3; '.' is a 2x2 block (cols 1-2, rows 5-6).
    let mut f = Frame::filled(20, 10, [0, 0, 0, 255]);
    draw_text(&mut f, 0, 0, "-", 1, [255, 255, 255, 255]);
    for x in 0..5 {
        assert_eq!(f.pixel(x, 3)[0], 255);
    }
    let lit = f.rgba.chunks(4).filter(|p| p[0] == 255).count();
    assert_eq!(lit, 5);
    let mut g = Frame::filled(8, 16, [0, 0, 0, 255]);
    draw_text(&mut g, 0, 0, ".", 2, [255, 255, 255, 255]);
    assert_eq!(g.rgba.chunks(4).filter(|p| p[0] == 255).count(), 16);
    assert_eq!(text_width("", 3), 0);
    assert_eq!(text_width("nm", 1), 11);
    assert_eq!(text_width("nm", 2), 22);
}

#[test]
fn micro_sign_renders() {
    let mut f = Frame::filled(12, 10, [0, 0, 0, 255]);
    draw_text(&mut f, 0, 0, "µm", 1, [255, 255, 255, 255]);
    assert!(f.rgba.chunks(4).any(|p| p[0] == 255));
    let mut g = Frame::filled(12, 10, [0, 0, 0, 255]);
    draw_text(&mut g, 0, 0, "um", 1, [255, 255, 255, 255]);
    assert_ne!(f, g);
}

#[test]
fn scale_bar_draws_in_corner() {
    for corner in [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight] {
        let mut f = Frame::filled(400, 300, [128, 128, 128, 255]);
        draw_scale_bar(&mut f, 100.0, "100 µm", corner, [255, 255, 255, 255]);
        let white = f.rgba.chunks(4).filter(|p| p[0] == 255).count();
        let dark = f.rgba.chunks(4).filter(|p| p[0] == 0).count();
        assert!(white > 200 && dark > 100, "{corner:?} {white} {dark}");
        let (mut minx, mut maxx) = (u32::MAX, 0);
        for y in 0..300 {
            for x in 0..400 {
                if f.pixel(x, y)[0] != 128 {
                    minx = minx.min(x);
                    maxx = maxx.max(x);
                }
            }
        }
        match corner {
            Corner::TopLeft | Corner::BottomLeft => assert!(minx < 100),
            _ => assert!(maxx > 300),
        }
    }
}
