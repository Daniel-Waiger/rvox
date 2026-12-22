use rvox_core::{Dims, Roi, Volume, phantom};
use rvox_measure::*;

fn vol8(d: (u32, u32, u32), sp: [f64; 3], f: impl Fn(u32, u32, u32) -> u8) -> Volume {
    let mut data = Vec::new();
    for z in 0..d.2 {
        for y in 0..d.1 {
            for x in 0..d.0 {
                data.push(f(x, y, z));
            }
        }
    }
    Volume::from_u8(Dims::new(d.0, d.1, d.2), sp, data).unwrap()
}
fn vol16(d: (u32, u32, u32), sp: [f64; 3], f: impl Fn(u32, u32, u32) -> u16) -> Volume {
    let mut data = Vec::new();
    for z in 0..d.2 {
        for y in 0..d.1 {
            for x in 0..d.0 {
                data.push(f(x, y, z));
            }
        }
    }
    Volume::from_u16(Dims::new(d.0, d.1, d.2), sp, data).unwrap()
}
fn z(i: u32) -> SliceRef {
    SliceRef { axis: Axis::Z, index: i }
}
fn pt(u: f32, v: f32) -> SlicePoint {
    SlicePoint::new(u, v)
}
fn near(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps, "{a} vs {b}");
}
fn opts() -> MeasureOptions {
    MeasureOptions::default()
}

#[test]
fn line_axis_aligned_diagonal_and_anisotropic() {
    let v = vol8((40, 40, 2), [2.0, 3.0, 5.0], |x, _, _| x as u8);
    let m = measure(&v, z(0), &Draft::Line { a: pt(2.0, 5.0), b: pt(12.0, 5.0) }, &opts()).unwrap();
    near(m.length_um.unwrap(), 20.0, 1e-9); // 10 px * 2 um
    near(m.angle_deg.unwrap(), 0.0, 1e-9);
    assert!(!m.closed && m.paths[0].len() == 2 && m.area_um2.is_none());
    near(m.anchor.voxel[0], 6.5, 1e-9); // midpoint u = 7.0 -> voxel 6.5
    // vertical: v points down, so going down is -90 degrees
    let m = measure(&v, z(0), &Draft::Line { a: pt(5.0, 2.0), b: pt(5.0, 12.0) }, &opts()).unwrap();
    near(m.length_um.unwrap(), 30.0, 1e-9);
    near(m.angle_deg.unwrap(), -90.0, 1e-9);
    let m = measure(&v, z(0), &Draft::Line { a: pt(5.0, 12.0), b: pt(5.0, 2.0) }, &opts()).unwrap();
    near(m.angle_deg.unwrap(), 90.0, 1e-9);
    let m = measure(&v, z(0), &Draft::Line { a: pt(12.0, 5.0), b: pt(2.0, 5.0) }, &opts()).unwrap();
    near(m.angle_deg.unwrap(), 180.0, 1e-9);
    // anisotropic diagonal: du=3 px (6 um), dv=-4/3 px... choose dv = -4 px = 12 um up: 6,12 -> hypot
    let m = measure(&v, z(0), &Draft::Line { a: pt(1.0, 10.0), b: pt(4.0, 6.0) }, &opts()).unwrap();
    near(m.length_um.unwrap(), (6.0f64).hypot(12.0), 1e-9);
    near(m.angle_deg.unwrap(), (12.0f64).atan2(6.0).to_degrees(), 1e-9);
    // statistics: u8 ramp value = x along a horizontal line from u=2 to u=12 -> pixels 2..=12
    let m = measure(&v, z(0), &Draft::Line { a: pt(2.5, 5.5), b: pt(12.5, 5.5) }, &opts()).unwrap();
    assert_eq!(m.pixels, Some(11));
    assert_eq!((m.min, m.max), (Some(2), Some(12)));
    near(m.mean.unwrap(), 7.0, 1e-9);
    near(m.sd.unwrap(), (10.0f64).sqrt(), 1e-9); // population sd of 2..=12
}

#[test]
fn freehand_length_and_simplification() {
    let v = vol8((300, 300, 1), [1.0, 1.0, 1.0], |x, y, _| (x + y) as u8);
    let pts: Vec<SlicePoint> = (0..=2000)
        .map(|i| {
            let t = i as f32 / 2000.0 * std::f32::consts::TAU * 0.9;
            pt(150.0 + 100.0 * t.cos(), 150.0 + 100.0 * t.sin())
        })
        .collect();
    let m = measure(&v, z(0), &Draft::Freehand { points: pts.clone() }, &opts()).unwrap();
    let sum: f64 = pts.windows(2).map(|w| ((w[1].u - w[0].u) as f64).hypot((w[1].v - w[0].v) as f64)).sum();
    near(m.length_um.unwrap(), sum, 1e-6);
    let stored = &m.paths[0];
    assert!(stored.len() < 400, "simplified to {}", stored.len());
    let slen: f64 = stored.windows(2).map(|w| ((w[1].u - w[0].u) as f64).hypot((w[1].v - w[0].v) as f64)).sum();
    assert!((slen - sum).abs() / sum < 0.01);
    assert_eq!(stored[0], pts[0]);
    assert_eq!(*stored.last().unwrap(), *pts.last().unwrap());
    // anchor is half-way along the path
    let circ_half = pts[1000];
    near(m.anchor.voxel[0] + 0.5, circ_half.u as f64, 0.5);
    assert!(m.start.is_some() && m.end.is_some() && m.angle_deg.is_none());
    // duplicates only -> Err
    assert!(measure(&v, z(0), &Draft::Freehand { points: vec![pt(5.0, 5.0), pt(5.0, 5.0)] }, &opts()).is_err());
}

fn brute_count(pts: &[SlicePoint], w: u32, h: u32) -> (u64, f64) {
    let (mut n, mut sum) = (0u64, 0.0);
    for j in 0..h {
        for i in 0..w {
            let (px, py) = (i as f64 + 0.5, j as f64 + 0.5);
            let mut inside = false;
            for k in 0..pts.len() {
                let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
                let (ax, ay, bx, by) = (a.u as f64, a.v as f64, b.u as f64, b.v as f64);
                if (ay <= py) != (by <= py) {
                    let x = ax + (py - ay) * (bx - ax) / (by - ay);
                    if x > px {
                        inside = !inside;
                    }
                }
            }
            if inside {
                n += 1;
                sum += ((i + j * 3) % 251) as f64;
            }
        }
    }
    (n, sum)
}

#[test]
fn polygon_rectangle_triangle_l_shape() {
    let v = vol8((40, 30, 1), [2.0, 3.0, 1.0], |x, y, _| ((x + y * 3) % 251) as u8);
    let rect = vec![pt(4.0, 4.0), pt(14.0, 4.0), pt(14.0, 10.0), pt(4.0, 10.0)];
    let m = measure(&v, z(0), &Draft::Polygon { points: rect }, &opts()).unwrap();
    near(m.area_um2.unwrap(), 10.0 * 6.0 * 6.0, 1e-9);
    near(m.length_um.unwrap(), 2.0 * (10.0 * 2.0 + 6.0 * 3.0), 1e-9);
    assert_eq!(m.pixels, Some(60));
    assert!(m.closed);
    near(m.anchor.voxel[0], 8.5, 1e-9);
    near(m.anchor.voxel[1], 6.5, 1e-9);

    let tri = vec![pt(2.0, 2.0), pt(22.0, 2.0), pt(2.0, 17.0)];
    let m = measure(&v, z(0), &Draft::Polygon { points: tri.clone() }, &opts()).unwrap();
    near(m.area_um2.unwrap(), 0.5 * 20.0 * 15.0 * 6.0, 1e-9);
    near(m.length_um.unwrap(), 40.0 + 45.0 + (40.0f64).hypot(45.0), 1e-9);
    let (n, sum) = brute_count(&tri, 40, 30);
    assert_eq!(m.pixels, Some(n));
    near(m.mean.unwrap(), sum / n as f64, 1e-9);
    near(m.anchor.voxel[0] + 0.5, 26.0 / 3.0, 1e-4);
    near(m.anchor.voxel[1] + 0.5, 21.0 / 3.0, 1e-4);

    let l = vec![pt(2.0, 2.0), pt(12.0, 2.0), pt(12.0, 6.0), pt(6.0, 6.0), pt(6.0, 12.0), pt(2.0, 12.0)];
    let m = measure(&v, z(0), &Draft::Polygon { points: l }, &opts()).unwrap();
    near(m.area_um2.unwrap(), 64.0 * 6.0, 1e-9);
    near(m.length_um.unwrap(), 20.0 * 2.0 + 20.0 * 3.0, 1e-9);
    assert_eq!(m.pixels, Some(64));
    near(m.anchor.voxel[0] + 0.5, 5.875, 1e-9);
    near(m.anchor.voxel[1] + 0.5, 5.875, 1e-9);

    // irregular polygon with fractional vertices vs brute force
    let irr = vec![pt(3.3, 2.7), pt(30.1, 4.2), pt(36.9, 20.5), pt(18.4, 27.8), pt(5.5, 15.2), pt(14.0, 14.0)];
    let m = measure(&v, z(0), &Draft::Polygon { points: irr.clone() }, &opts()).unwrap();
    let (n, sum) = brute_count(&irr, 40, 30);
    assert_eq!(m.pixels, Some(n));
    near(m.mean.unwrap(), sum / n as f64, 1e-9);
}

#[test]
fn polygon_degenerate_and_self_intersecting() {
    let v = vol8((20, 20, 1), [1.0; 3], |_, _, _| 7);
    assert!(measure(&v, z(0), &Draft::Polygon { points: vec![pt(1.0, 1.0), pt(5.0, 5.0)] }, &opts()).is_err());
    assert!(measure(&v, z(0), &Draft::Polygon { points: vec![pt(1.0, 1.0), pt(f32::NAN, 5.0), pt(3.0, 9.0)] }, &opts()).is_err());
    // collinear: area 0, no pixels, no panic
    let m = measure(&v, z(0), &Draft::Polygon { points: vec![pt(1.0, 1.0), pt(5.0, 5.0), pt(9.0, 9.0)] }, &opts()).unwrap();
    assert_eq!(m.area_um2, Some(0.0));
    assert_eq!(m.pixels, Some(0));
    assert!(m.mean.is_none());
    // bow-tie: no panic, signed areas cancel
    let bow = vec![pt(2.0, 2.0), pt(12.0, 12.0), pt(12.0, 2.0), pt(2.0, 12.0)];
    let m = measure(&v, z(0), &Draft::Polygon { points: bow }, &opts()).unwrap();
    near(m.area_um2.unwrap(), 0.0, 1e-9);
    assert!(m.pixels.unwrap() > 0);
    // far outside points are clamped, never out of bounds
    let m = measure(&v, z(0), &Draft::Polygon { points: vec![pt(-1e9, -1e9), pt(1e9, -1e9), pt(1e9, 1e9), pt(-1e9, 1e9)] }, &opts()).unwrap();
    assert_eq!(m.pixels, Some(400));
    near(m.area_um2.unwrap(), 400.0, 1e-9);
    let m = measure(&v, z(0), &Draft::Line { a: pt(-50.0, 5.0), b: pt(500.0, 5.0) }, &opts()).unwrap();
    near(m.length_um.unwrap(), 20.0, 1e-9);
}

fn rect_volume() -> Volume {
    // 30x20 slice, background 10, rectangle x 5..15, y 4..10 (inclusive-exclusive) = 100 -> 10x6=60 px
    vol8((30, 20, 1), [2.0, 3.0, 1.0], |x, y, _| if (5..15).contains(&x) && (4..10).contains(&y) { 100 } else { 10 })
}

#[test]
fn wand_rectangle() {
    let v = rect_volume();
    let m = measure(&v, z(0), &Draft::Wand { seed: pt(7.5, 6.5) }, &MeasureOptions { wand_tolerance: 0, wand_eight_connected: false, wand_smooth: 0 }).unwrap();
    assert_eq!(m.pixels, Some(60));
    near(m.area_um2.unwrap(), 60.0 * 6.0, 1e-9);
    assert_eq!(m.paths.len(), 1);
    assert_eq!(m.paths[0].len(), 4, "collinear points merged");
    near(m.length_um.unwrap(), 2.0 * 10.0 * 2.0 + 2.0 * 6.0 * 3.0, 1e-9);
    near(m.anchor.voxel[0], 9.5, 1e-9);
    near(m.anchor.voxel[1], 6.5, 1e-9);
    assert_eq!((m.min, m.max, m.mean, m.sd), (Some(100), Some(100), Some(100.0), Some(0.0)));
    assert!(m.closed);
    let c = &m.paths[0];
    for p in c {
        assert!([5.0, 15.0].contains(&p.u) && [4.0, 10.0].contains(&p.v));
    }
    // seed in the background: region is everything else (connected around the rectangle)
    let m = measure(&v, z(0), &Draft::Wand { seed: pt(0.5, 0.5) }, &MeasureOptions { wand_tolerance: 0, wand_eight_connected: false, wand_smooth: 0 }).unwrap();
    assert_eq!(m.pixels, Some(600 - 60));
    assert_eq!(m.paths.len(), 2); // outer border + hole around the rectangle
    // preview gives the same region
    let r = wand_preview(&v, z(0), pt(7.5, 6.5), &MeasureOptions { wand_tolerance: 0, wand_eight_connected: false, wand_smooth: 0 }).unwrap();
    assert_eq!(r.pixels, 60);
    assert!(r.mask.get(5, 4) && !r.mask.get(4, 4) && !r.mask.get(100, 100));
    near(r.perimeter_um((2.0, 3.0)), 76.0, 1e-9);
}

#[test]
fn wand_ring_with_hole() {
    let v = vol8((20, 20, 1), [2.0, 3.0, 1.0], |x, y, _| {
        let outer = (3..17).contains(&x) && (3..17).contains(&y);
        let hole = (8..12).contains(&x) && (8..12).contains(&y);
        if outer && !hole { 200 } else { 0 }
    });
    let o = MeasureOptions { wand_tolerance: 0, wand_eight_connected: false, wand_smooth: 0 };
    let m = measure(&v, z(0), &Draft::Wand { seed: pt(3.5, 3.5) }, &o).unwrap();
    assert_eq!(m.pixels, Some(14 * 14 - 16));
    near(m.area_um2.unwrap(), 180.0 * 6.0, 1e-9);
    assert_eq!(m.paths.len(), 2);
    assert!(m.paths.iter().all(|p| p.len() == 4));
    near(m.length_um.unwrap(), (28.0 + 8.0) * 2.0 + (28.0 + 8.0) * 3.0, 1e-9);
    // inner hole region itself (background value 0) is separate from the outside
    let m = measure(&v, z(0), &Draft::Wand { seed: pt(9.5, 9.5) }, &o).unwrap();
    assert_eq!(m.pixels, Some(16));
    // tolerance 65535 selects the whole slice: one border contour
    let m = measure(&v, z(0), &Draft::Wand { seed: pt(9.5, 9.5) }, &MeasureOptions { wand_tolerance: 65535, wand_eight_connected: false, wand_smooth: 0 }).unwrap();
    assert_eq!(m.pixels, Some(400));
    assert_eq!(m.paths.len(), 1);
    near(m.length_um.unwrap(), 20.0 * 2.0 * 2.0 + 20.0 * 2.0 * 3.0, 1e-9);
    let m = measure(&v, z(0), &Draft::Wand { seed: pt(9.5, 9.5) }, &MeasureOptions { wand_tolerance: u32::MAX, wand_eight_connected: true, wand_smooth: 0 }).unwrap();
    assert_eq!(m.pixels, Some(400));
}

#[test]
fn wand_connectivity_and_u16() {
    let v = vol16((8, 8, 1), [1.0; 3], |x, y, _| if x == y { 60000 } else { 100 });
    let seed = pt(0.5, 0.5);
    let m4 = measure(&v, z(0), &Draft::Wand { seed }, &MeasureOptions { wand_tolerance: 0, wand_eight_connected: false, wand_smooth: 0 }).unwrap();
    assert_eq!(m4.pixels, Some(1));
    assert_eq!(m4.paths.len(), 1);
    let m8 = measure(&v, z(0), &Draft::Wand { seed }, &MeasureOptions { wand_tolerance: 0, wand_eight_connected: true, wand_smooth: 0 }).unwrap();
    assert_eq!(m8.pixels, Some(8));
    assert_eq!(m8.max, Some(60000));
    assert_eq!(m8.paths.len(), 1, "touching corners join in 8-connected mode");
    near(m8.length_um.unwrap(), 8.0 * 4.0, 1e-9);
    // tolerance bridges the values
    let mt = measure(&v, z(0), &Draft::Wand { seed }, &MeasureOptions { wand_tolerance: 65535, wand_eight_connected: false, wand_smooth: 0 }).unwrap();
    assert_eq!(mt.pixels, Some(64));
    // seed outside / NaN
    for s in [pt(-0.1, 1.0), pt(8.0, 1.0), pt(1.0, 8.0), pt(f32::NAN, 1.0), pt(f32::INFINITY, 0.0)] {
        assert!(measure(&v, z(0), &Draft::Wand { seed: s }, &opts()).is_err());
        assert!(wand_preview(&v, z(0), s, &opts()).is_err());
    }
}

#[test]
fn slice_data_all_axes() {
    let v = vol16((5, 4, 3), [1.0; 3], |x, y, z| (x + 10 * y + 100 * z) as u16);
    let mut buf = SliceBuf::new();
    for (axis, n) in [(Axis::Z, 3), (Axis::Y, 4), (Axis::X, 5)] {
        for idx in 0..n {
            let s = SliceRef { axis, index: idx };
            let a = SliceData::new(&v, s).unwrap();
            let b = buf.load(&v, s).unwrap();
            assert_eq!((a.width, a.height), (b.width, b.height));
            for j in 0..a.height as usize {
                for i in 0..a.width as usize {
                    let (x, y, zz) = match axis {
                        Axis::Z => (i as u32, j as u32, idx),
                        Axis::Y => (i as u32, idx, j as u32),
                        Axis::X => (idx, i as u32, j as u32),
                    };
                    let exp = v.get(x, y, zz);
                    assert_eq!(a.get(i, j), exp);
                    assert_eq!(b.get(i, j), exp);
                }
            }
            assert_eq!(a.is_borrowed(), axis == Axis::Z);
        }
    }
    assert!(SliceData::new(&v, SliceRef { axis: Axis::Z, index: 3 }).is_err());
    assert!(measure(&v, SliceRef { axis: Axis::X, index: 5 }, &Draft::Wand { seed: pt(1.0, 1.0) }, &opts()).is_err());
}

#[test]
fn phantom_landmark_on_three_axes() {
    let v = phantom::cube(64); // ball centre (0.74, 0.5, 0.5) -> continuous (47.36, 32, 32), 10 um
    let o = MeasureOptions { wand_tolerance: 5, wand_eight_connected: false, wand_smooth: 0 };
    let want = [47.36 - 0.5, 32.0 - 0.5, 32.0 - 0.5];
    let cases = [
        (SliceRef { axis: Axis::Z, index: 32 }, pt(47.5, 32.5)),
        (SliceRef { axis: Axis::Y, index: 32 }, pt(47.5, 32.5)),
        (SliceRef { axis: Axis::X, index: 47 }, pt(32.5, 32.5)),
    ];
    for (s, seed) in cases {
        let m = measure(&v, s, &Draft::Wand { seed }, &o).unwrap();
        assert_eq!(m.min, Some(250));
        assert!(m.pixels.unwrap() > 50);
        let k = match s.axis {
            Axis::Z => 2,
            Axis::Y => 1,
            Axis::X => 0,
        };
        for c in 0..3 {
            if c == k {
                assert_eq!(m.anchor.voxel[c], s.index as f64);
            } else {
                near(m.anchor.voxel[c], want[c], 0.7);
                near(m.anchor.um[c], (want[c] + 0.5) * 10.0, 7.0);
            }
        }
        let p = probe(&v, s, seed).unwrap();
        assert_eq!(p.value, 250);
    }
    // 16-bit phantom reads 250 * 257
    let v16 = phantom::cube_u16(64);
    let p = probe(&v16, SliceRef { axis: Axis::Z, index: 32 }, pt(47.5, 32.5)).unwrap();
    assert_eq!(p.value, 250 * 257);
    assert!(probe(&v16, SliceRef { axis: Axis::Z, index: 32 }, pt(64.0, 1.0)).is_none());
    assert!(probe(&v16, SliceRef { axis: Axis::Z, index: 64 }, pt(1.0, 1.0)).is_none());
    assert!(probe(&v16, SliceRef { axis: Axis::Z, index: 1 }, pt(f32::NAN, 1.0)).is_none());
}

#[test]
fn positions_with_decimation_and_roi() {
    let mut v = vol8((16, 16, 4), [10.0; 3], |x, _, _| x as u8);
    v.meta.decimation = 2;
    v.meta.roi = Some(Roi { x0: 100, y0: 200, z0: 300, x1: 132, y1: 232, z1: 308 });
    let s = z(3);
    let m = measure(&v, s, &Draft::Line { a: pt(1.5, 0.5), b: pt(5.5, 0.5) }, &opts()).unwrap();
    let f = VoxelFrame::from_volume(&v);
    assert_eq!(m.start.unwrap(), f.position(s, pt(1.5, 0.5)));
    assert_eq!(m.start.unwrap().source_voxel, [102.5, 200.5, 306.5]);
    assert_eq!(m.start.unwrap().um, [515.0, 1005.0, 1535.0]);
    near(m.length_um.unwrap(), 40.0, 1e-9);
    let mut l = MeasureList::new();
    l.push(m);
    let csv = to_csv(&l, &f);
    let row: Vec<&str> = csv.lines().nth(1).unwrap().split(',').collect();
    assert_eq!(row[5], "306.5"); // slice index in source voxels
    assert_eq!(row[4], "3");
}

#[test]
fn csv_columns_and_roundtrip() {
    let v = rect_volume();
    let f = VoxelFrame::from_volume(&v);
    let mut l = MeasureList::new();
    let o = MeasureOptions { wand_tolerance: 0, wand_eight_connected: false, wand_smooth: 0 };
    for d in [
        Draft::Line { a: pt(1.0, 1.0), b: pt(9.0, 7.0) },
        Draft::Freehand { points: vec![pt(1.0, 1.0), pt(4.0, 3.0), pt(9.0, 3.5)] },
        Draft::Polygon { points: vec![pt(1.0, 1.0), pt(9.0, 1.0), pt(5.0, 8.0)] },
        Draft::Wand { seed: pt(7.5, 6.5) },
    ] {
        l.push(measure(&v, z(0), &d, &o).unwrap());
    }
    let csv = to_csv(&l, &f);
    let tsv = to_tsv(&l, &f);
    assert_eq!(csv.lines().count(), 5);
    for line in csv.lines() {
        assert_eq!(line.split(',').count(), 32, "{line}");
    }
    for line in tsv.lines() {
        assert_eq!(line.split('\t').count(), 32);
    }
    let head: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
    assert_eq!(&head[..6], ["id", "label", "type", "plane", "slice", "slice_source"]);
    // number round trip
    for (k, m) in l.items.iter().enumerate() {
        let row: Vec<&str> = csv.lines().nth(k + 1).unwrap().split(',').collect();
        assert_eq!(row[0].parse::<u32>().unwrap(), m.id);
        assert_eq!(row[3], "XY");
        if let Some(len) = m.length_um {
            assert_eq!(row[6].parse::<f64>().unwrap(), len);
        }
        match m.area_um2 {
            Some(a) => assert_eq!(row[7].parse::<f64>().unwrap(), a),
            None => assert_eq!(row[7], ""),
        }
        assert_eq!(row[14].parse::<f64>().unwrap(), m.anchor.um[0]);
        assert_eq!(row[17].parse::<f64>().unwrap(), m.anchor.source_voxel[0]);
        // line has an angle, others do not
        assert_eq!(row[13].is_empty(), m.angle_deg.is_none());
    }
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("m.csv");
    save_csv(&p, &l, &f).unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), csv);
    assert!(save_csv(dir.path().join("no/such/dir/m.csv"), &l, &f).is_err());
}

#[test]
fn formatting() {
    assert_eq!(format_length(0.5), "500 nm");
    assert_eq!(format_length(12.5), "12.5 \u{b5}m");
    assert_eq!(format_length(12.0), "12 \u{b5}m");
    assert_eq!(format_length(123.456), "123.5 \u{b5}m");
    assert_eq!(format_length(1234.5), "1.234 mm");
    assert_eq!(format_length(25000.0), "25 mm");
    assert_eq!(format_length(0.0), "0 nm");
    assert_eq!(format_length(f64::NAN), "n/a");
    assert_eq!(format_area(2.5), "2.5 \u{b5}m\u{b2}");
    assert_eq!(format_area(2_500_000.0), "2.5 mm\u{b2}");
    assert_eq!(format_area(1234.0), "1234 \u{b5}m\u{b2}");
    let v = rect_volume();
    let m = measure(&v, z(0), &Draft::Line { a: pt(1.0, 1.0), b: pt(9.0, 1.0) }, &opts()).unwrap();
    let s = summary(&m);
    assert!(s.starts_with("Line") && s.contains("16 \u{b5}m") && s.contains("angle 0"), "{s}");
}

#[test]
fn degenerate_inputs_never_panic() {
    let v = rect_volume();
    let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    for b in bad {
        assert!(measure(&v, z(0), &Draft::Line { a: pt(1.0, 1.0), b: pt(b, 2.0) }, &opts()).is_err());
        assert!(measure(&v, z(0), &Draft::Freehand { points: vec![pt(1.0, 1.0), pt(2.0, b)] }, &opts()).is_err());
    }
    assert!(measure(&v, z(0), &Draft::Line { a: pt(3.0, 3.0), b: pt(3.0, 3.0) }, &opts()).is_err());
    assert!(measure(&v, z(0), &Draft::Freehand { points: vec![] }, &opts()).is_err());
    assert!(measure(&v, z(0), &Draft::Polygon { points: vec![] }, &opts()).is_err());
    assert!(measure(&v, z(5), &Draft::Line { a: pt(1.0, 1.0), b: pt(2.0, 2.0) }, &opts()).is_err());
    // 1x1x1 volume
    let t = vol8((1, 1, 1), [1.0; 3], |_, _, _| 9);
    let m = measure(&t, z(0), &Draft::Wand { seed: pt(0.5, 0.5) }, &opts()).unwrap();
    assert_eq!((m.pixels, m.paths.len()), (Some(1), 1));
}

#[test]
fn noisy_wand_region_keeps_exact_numbers_but_a_bounded_outline() {
    use rvox_core::{Dims, Volume};
    use rvox_measure::{Axis, Draft, MeasureOptions, SlicePoint, SliceRef, WAND_DISPLAY_VERTICES, measure, wand_preview};
    // 600x600 slice of "air" (value 10) with a regular speckle of isolated bright pixels:
    // one connected region with ~40,000 one-pixel holes.
    let n = 600u32;
    let mut data = vec![10u8; (n * n) as usize];
    for y in (1..n - 1).step_by(3) {
        for x in (1..n - 1).step_by(3) {
            data[(y * n + x) as usize] = 200;
        }
    }
    let v = Volume::from_u8(Dims::new(n, n, 1), [2.0, 2.0, 2.0], data).unwrap();
    let slice = SliceRef { axis: Axis::Z, index: 0 };
    let seed = SlicePoint::new(0.5, 0.5);
    let opts = MeasureOptions { wand_tolerance: 5, wand_eight_connected: false, wand_smooth: 0 };
    let full = wand_preview(&v, slice, seed, &opts).unwrap();
    let holes = ((n - 2) as u64).div_ceil(3).pow(2);
    assert_eq!(full.pixels, (n as u64 * n as u64) - holes);
    assert!(full.contours.len() as u64 > holes, "outer loop plus one loop per hole");
    let m = measure(&v, slice, &Draft::Wand { seed }, &opts).unwrap();
    // Numbers come from the full region ...
    assert_eq!(m.pixels, Some(full.pixels));
    assert!((m.area_um2.unwrap() - full.pixels as f64 * 4.0).abs() < 1e-6);
    assert!((m.length_um.unwrap() - full.perimeter_um((2.0, 2.0))).abs() < 1e-6);
    // ... while the stored outline is bounded and still has the outer boundary (the longest loop).
    let verts: usize = m.paths.iter().map(Vec::len).sum();
    assert!(verts <= WAND_DISPLAY_VERTICES, "{verts} outline points stored");
    assert!(!m.paths.is_empty() && m.paths[0].len() == 4, "outer square first: {:?}", m.paths[0].len());
}

#[test]
fn labels_are_exported_and_escaped() {
    use rvox_core::{Dims, Volume};
    use rvox_measure::{Axis, Draft, MeasureList, MeasureOptions, SlicePoint, SliceRef, VoxelFrame, measure, to_csv, to_tsv};
    let v = Volume::from_u8(Dims::new(8, 8, 1), [1.0; 3], vec![5; 64]).unwrap();
    let slice = SliceRef { axis: Axis::Z, index: 0 };
    let line = Draft::Line { a: SlicePoint::new(1.0, 1.0), b: SlicePoint::new(6.0, 1.0) };
    let mut list = MeasureList::new();
    let a = list.push(measure(&v, slice, &line, &MeasureOptions::default()).unwrap());
    let b = list.push(measure(&v, slice, &line, &MeasureOptions::default()).unwrap());
    assert!(list.get(a).unwrap().label.is_empty(), "new measurements start unlabelled");
    list.set_label(a, "femur, \"left\"");
    list.set_label(b, "plain name");
    let frame = VoxelFrame::from_volume(&v);
    let csv = to_csv(&list, &frame);
    let rows: Vec<&str> = csv.lines().collect();
    assert!(rows[0].starts_with("id,label,type,"), "{}", rows[0]);
    assert!(rows[1].starts_with("1,\"femur, \"\"left\"\"\",Line,"), "{}", rows[1]);
    assert!(rows[2].starts_with("2,plain name,Line,"), "{}", rows[2]);
    assert_eq!(rows[2].split(',').count(), 32);
    let tsv = to_tsv(&list, &frame);
    let r: Vec<&str> = tsv.lines().nth(1).unwrap().split('\t').collect();
    assert_eq!(r.len(), 32);
    assert_eq!(r[1], "femur, \"left\"");
}

/// A noisy disc (about 180) on a noisy background (about 80), 8-bit, noise +-70: the two
/// value ranges overlap, as on a real scan.
fn noisy_disc(n: u32, c: f64, r: f64) -> (Volume, u64) {
    let mut seed = 2024u32;
    let mut inside = 0u64;
    let mut data = Vec::with_capacity((n * n) as usize);
    for y in 0..n {
        for x in 0..n {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (seed >> 16) as i32 % 141 - 70;
            let (dx, dy) = (x as f64 + 0.5 - c, y as f64 + 0.5 - c);
            let base = if dx * dx + dy * dy <= r * r {
                inside += 1;
                180
            } else {
                80
            };
            data.push((base + noise) as u8);
        }
    }
    (Volume::from_u8(Dims::new(n, n, 1), [2.0, 2.0, 2.0], data).unwrap(), inside)
}

#[test]
fn wand_smoothing_gives_a_clean_region_on_noisy_data() {
    let (n, c, r) = (240u32, 120.0, 70.0);
    let (v, disc) = noisy_disc(n, c, r);
    let seed = pt(120.5, 120.5);
    // Tolerance = half of the step between background and disc: the smoothed edge is cut
    // at its middle, so the outline stays on the true edge.
    let o = |smooth| MeasureOptions { wand_tolerance: 50, wand_eight_connected: false, wand_smooth: smooth };

    // Without smoothing the one noisy pixel under the pointer decides: at every seed the
    // region is speckled with holes, or far from the area of the disc.
    for s in [seed, pt(100.5, 131.5), pt(140.5, 90.5), pt(121.5, 160.5)] {
        let raw = wand_preview(&v, z(0), s, &o(0)).unwrap();
        let off = (raw.pixels as f64 - disc as f64).abs() / disc as f64;
        assert!(raw.contours.len() > 50 || off > 0.1, "seed {s:?}: {} loops, area off by {off}", raw.contours.len());
    }

    // With smoothing: one loop, the area of the disc, a perimeter close to the pixel-edge
    // perimeter of a disc (8 r).
    for radius in [2u32, 3, 5] {
        let reg = wand_preview(&v, z(0), seed, &o(radius)).unwrap();
        assert_eq!(reg.contours.len(), 1, "radius {radius}: one outline, no holes");
        near(reg.pixels as f64, disc as f64, disc as f64 * 0.03);
        let per = (reg.horizontal_edges + reg.vertical_edges) as f64;
        assert!(per < 8.0 * r * 1.25 && per > 8.0 * r * 0.95, "radius {radius}: perimeter {per} px");
        let (cu, cv) = reg.centroid();
        near(cu, c, 1.0);
        near(cv, c, 1.0);
        assert!((reg.seed_value as i32 - 180).abs() <= 15, "smoothed seed value {}", reg.seed_value);
    }

    // The statistics of the measurement come from the raw pixels, not the smoothed copy.
    let m = measure(&v, z(0), &Draft::Wand { seed }, &o(3)).unwrap();
    near(m.mean.unwrap(), 180.0, 2.0);
    assert!(m.min.unwrap() <= 120 && m.max.unwrap() >= 240, "raw range {:?}..{:?}", m.min, m.max);
    assert!(m.sd.unwrap() > 20.0, "raw noise is still in the standard deviation");
    near(m.area_um2.unwrap(), disc as f64 * 4.0, disc as f64 * 4.0 * 0.03);
}

#[test]
fn wand_smoothing_is_off_by_default_and_exact_on_clean_data() {
    assert_eq!(MeasureOptions::default().wand_smooth, 0);
    // 16-bit clean square 20..40: smoothing moves no boundary when the tolerance holds the
    // half-way value, and every axis works (X and Y slices are extracted copies).
    let v = vol16((60, 60, 60), [1.0; 3], |x, y, z| if (20..40).contains(&x) && (20..40).contains(&y) && (20..40).contains(&z) { 30_000 } else { 1_000 });
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let s = SliceRef { axis, index: 30 };
        for smooth in [0u32, 1, 2, 4] {
            let m = measure(&v, s, &Draft::Wand { seed: pt(30.5, 30.5) }, &MeasureOptions { wand_tolerance: 14_000, wand_eight_connected: false, wand_smooth: smooth }).unwrap();
            let px = m.pixels.unwrap() as f64;
            // Smoothing rounds the corners (more with a larger radius); the region never
            // grows past the square, and the straight sides do not move.
            let least = match smooth {
                0 => 400.0,
                1 => 396.0,
                2 => 376.0,
                _ => 340.0,
            };
            assert!(px <= 400.0 && px >= least, "{axis:?} smooth {smooth}: {px} pixels");
            near(m.mean.unwrap(), 30_000.0, 0.5);
            let reg = wand_preview(&v, s, pt(30.5, 30.5), &MeasureOptions { wand_tolerance: 14_000, wand_eight_connected: false, wand_smooth: smooth }).unwrap();
            for (inside, outside) in [((20, 30), (19, 30)), ((39, 30), (40, 30)), ((30, 20), (30, 19)), ((30, 39), (30, 40))] {
                assert!(reg.mask.get(inside.0, inside.1) && !reg.mask.get(outside.0, outside.1), "{axis:?} smooth {smooth}: side at {inside:?}");
            }
        }
    }
    // A radius above the limit acts as the limit.
    let big = |smooth| wand_preview(&v, z(30), pt(30.5, 30.5), &MeasureOptions { wand_tolerance: 5_000, wand_eight_connected: false, wand_smooth: smooth }).unwrap().pixels;
    assert_eq!(big(99), big(MAX_WAND_SMOOTH));
    // A seed outside the slice is still an error with smoothing on.
    assert!(measure(&v, z(0), &Draft::Wand { seed: pt(-1.0, 3.0) }, &MeasureOptions { wand_smooth: 3, ..opts() }).is_err());
}
