use rvox_core::{CancelToken, Dims, Histogram, Roi, TfLut, Volume, VoxelType, phantom};
use rvox_proc::*;

fn noise_u16(d: Dims) -> Volume {
    let mut s = 12345u32;
    let data: Vec<u16> = (0..d.voxels())
        .map(|_| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 16) as u16
        })
        .collect();
    Volume::from_u16(d, [2.0, 3.0, 4.0], data).unwrap()
}

fn naive_hist(v: &Volume) -> Vec<u64> {
    let mut b = vec![0u64; v.voxel_type().max_value() as usize + 1];
    let d = v.dims();
    for z in 0..d.z {
        for y in 0..d.y {
            for x in 0..d.x {
                b[v.get(x, y, z) as usize] += 1;
            }
        }
    }
    b
}

#[test]
fn histogram_matches_naive() {
    for v in [phantom::cube(33), phantom::cube_u16(17), noise_u16(Dims::new(70, 33, 21)), phantom::generate(Dims::new(7, 5, 3), [1.0; 3])] {
        let h = histogram(&v);
        assert_eq!(h.bins, naive_hist(&v));
        assert_eq!(h.total(), v.dims().voxels() as u64);
    }
}

#[test]
fn accumulate_blocks() {
    let data: Vec<u8> = (0..1003u32).map(|i| (i * 7 % 256) as u8).collect();
    let mut bins = vec![0u64; 256];
    accumulate_u8(&data, &mut bins);
    accumulate_u8(&data, &mut bins);
    let mut want = vec![0u64; 256];
    for &d in &data {
        want[d as usize] += 2;
    }
    assert_eq!(bins, want);
    let d16: Vec<u16> = (0..300_001u32).map(|i| (i * 31 % 65536) as u16).collect();
    let mut b16 = vec![0u64; 65536];
    accumulate_u16(&d16, &mut b16);
    let mut want = vec![0u64; 65536];
    for &d in &d16 {
        want[d as usize] += 1;
    }
    assert_eq!(b16, want);
    let mut short = vec![0u64; 4];
    accumulate_u8(&[0, 1, 200], &mut short);
    assert_eq!(short, vec![1, 1, 0, 1]);
}

fn hist_of(vals: &[(u32, u64)], vt: VoxelType) -> Histogram {
    let mut h = Histogram::new(vt);
    for &(v, c) in vals {
        h.bins[v as usize] = c;
    }
    h
}

#[test]
fn stats_percentile_window() {
    let h = hist_of(&[(10, 50), (20, 50)], VoxelType::U8);
    let s = stats(&h);
    assert_eq!((s.min, s.max, s.total), (10, 20, 100));
    assert!((s.mean - 15.0).abs() < 1e-9 && (s.std_dev - 5.0).abs() < 1e-9);
    assert_eq!(percentile(&h, 0.0), 10);
    assert_eq!(percentile(&h, 50.0), 10);
    assert_eq!(percentile(&h, 50.1), 20);
    assert_eq!(percentile(&h, 100.0), 20);
    assert_eq!(percentile(&Histogram::new(VoxelType::U8), 50.0), 0);
    assert_eq!(stats(&Histogram::new(VoxelType::U16)).total, 0);
    let c = hist_of(&[(100, 1000)], VoxelType::U8);
    let w = auto_window(&c, 1.0, 99.0);
    assert!(w[0] < w[1]);
    let c = hist_of(&[(255, 1000)], VoxelType::U8);
    let w = auto_window(&c, 1.0, 99.0);
    assert!(w[0] < w[1] && w[1] <= 1.0);
    let z = hist_of(&[(0, 1000)], VoxelType::U8);
    let w = auto_window(&z, 1.0, 99.0);
    assert!(w[0] < w[1] && w[0] >= 0.0);
    let w = auto_window(&Histogram::new(VoxelType::U16), 1.0, 99.0);
    assert_eq!(w, [0.0, 1.0]);
    let a = hist_of(&[(0, 9000), (100, 500), (200, 500)], VoxelType::U8);
    let w = auto_window(&a, 0.0, 100.0);
    assert!((w[0] - 100.0 / 255.0).abs() < 1e-6 && (w[1] - 200.0 / 255.0).abs() < 1e-6);
    let w = auto_window(&a, 100.0, 0.0);
    assert!(w[0] < w[1]);
}

#[test]
fn otsu() {
    let h = hist_of(&[(10, 500), (200, 500)], VoxelType::U8);
    let t = otsu_threshold(&h);
    assert!((10..200).contains(&t));
    let h = hist_of(&[(1000, 400), (30000, 600), (31000, 100)], VoxelType::U16);
    let t = otsu_threshold(&h);
    assert!((1000..30000).contains(&t));
    assert_eq!(otsu_threshold(&hist_of(&[(77, 5)], VoxelType::U8)), 77);
    assert_eq!(otsu_threshold(&Histogram::new(VoxelType::U8)), 0);
    let t = otsu_threshold(&histogram(&phantom::cube(33)));
    assert!(t > 0 && t < 250);
}

fn naive_down(v: &Volume, s: u32) -> Vec<u32> {
    let d = v.dims();
    let od = d.decimated(s);
    let mut out = vec![];
    for z in 0..od.z {
        for y in 0..od.y {
            for x in 0..od.x {
                let (mut sum, mut n) = (0u64, 0u64);
                for k in z * s..((z + 1) * s).min(d.z) {
                    for j in y * s..((y + 1) * s).min(d.y) {
                        for i in x * s..((x + 1) * s).min(d.x) {
                            sum += v.get(i, j, k) as u64;
                            n += 1;
                        }
                    }
                }
                out.push(((sum + n / 2) / n) as u32);
            }
        }
    }
    out
}

#[test]
fn downsample_matches_naive() {
    let c = CancelToken::new();
    for v in [phantom::cube(33), noise_u16(Dims::new(23, 18, 11)), phantom::generate(Dims::new(10, 7, 5), [5.0; 3])] {
        for s in [1, 2, 3, 4, 7, 40] {
            let o = downsample(&v, s, &c).unwrap();
            assert_eq!(o.dims(), v.dims().decimated(s));
            assert_eq!(o.voxel_type(), v.voxel_type());
            let sp = v.spacing_um();
            assert_eq!(o.spacing_um(), [sp[0] * s as f64, sp[1] * s as f64, sp[2] * s as f64]);
            assert_eq!(o.meta.decimation, s);
            let want = naive_down(&v, s);
            let d = o.dims();
            let mut got = vec![];
            for z in 0..d.z {
                for y in 0..d.y {
                    for x in 0..d.x {
                        got.push(o.get(x, y, z));
                    }
                }
            }
            assert_eq!(got, want, "step {s}");
        }
    }
    let mut v = downsample(&phantom::cube(20), 2, &c).unwrap();
    v.meta.decimation = 2;
    assert_eq!(downsample(&v, 3, &c).unwrap().meta.decimation, 6);
    assert!(downsample(&v, 0, &c).is_err());
    c.cancel();
    assert!(matches!(downsample(&v, 2, &c), Err(rvox_core::Error::Cancelled)));
}

#[test]
fn downsample_constant_and_fit() {
    let c = CancelToken::new();
    let v = Volume::from_u16(Dims::new(9, 9, 9), [1.0; 3], vec![40000; 729]).unwrap();
    let o = downsample(&v, 4, &c).unwrap();
    assert!(o.as_u16().unwrap().iter().all(|&x| x == 40000));
    let o = downsample_to_fit(&phantom::cube(40), 1000, 100, &c).unwrap();
    assert!(o.byte_len() <= 1000);
    assert_eq!(o.meta.decimation, 4);
    let o = downsample_to_fit(&phantom::cube(40), usize::MAX, 16, &c).unwrap();
    assert!(o.dims().max_dim() <= 16);
    assert_eq!(downsample_to_fit(&phantom::cube(8), usize::MAX, 100, &c).unwrap().dims(), Dims::new(8, 8, 8));
    assert!(downsample_to_fit(&phantom::cube(8), 0, 100, &c).is_err());
}

#[test]
fn crop_works() {
    let v = noise_u16(Dims::new(12, 10, 8));
    let r = Roi { x0: 2, y0: 3, z0: 1, x1: 9, y1: 8, z1: 5 };
    let o = crop(&v, r).unwrap();
    assert_eq!(o.dims(), Dims::new(7, 5, 4));
    assert_eq!(o.meta.roi, Some(r));
    for (x, y, z) in [(0, 0, 0), (6, 4, 3), (3, 2, 1)] {
        assert_eq!(o.get(x, y, z), v.get(x + 2, y + 3, z + 1));
    }
    let o2 = crop(&o, Roi { x0: 1, y0: 1, z0: 1, x1: 3, y1: 3, z1: 3 }).unwrap();
    assert_eq!(o2.meta.roi, Some(Roi { x0: 3, y0: 4, z0: 2, x1: 5, y1: 6, z1: 4 }));
    let o = crop(&v, Roi { x0: 0, y0: 0, z0: 0, x1: 100, y1: 100, z1: 100 }).unwrap();
    assert_eq!(o.dims(), v.dims());
    assert!(crop(&v, Roi { x0: 5, y0: 0, z0: 0, x1: 5, y1: 3, z1: 3 }).is_err());
    assert!(crop(&v, Roi { x0: 50, y0: 0, z0: 0, x1: 60, y1: 3, z1: 3 }).is_err());
    let p = phantom::cube(10);
    assert_eq!(crop(&p, Roi::full(p.dims())).unwrap().as_u8(), p.as_u8());
}

#[test]
fn to_u8_window() {
    let v = Volume::from_u16(Dims::new(5, 1, 1), [1.0; 3], vec![0, 100, 150, 200, 65535]).unwrap();
    let o = to_u8(&v, [100, 200]).unwrap();
    assert_eq!(o.as_u8().unwrap(), &[0, 0, 128, 255, 255]);
    assert!(to_u8(&v, [5, 5]).is_err());
    let p = phantom::cube(9);
    let o = to_u8(&p, [0, 255]).unwrap();
    assert_eq!(o.as_u8(), p.as_u8());
    let p16 = phantom::cube_u16(9);
    assert_eq!(to_u8(&p16, [0, 65535]).unwrap().as_u8(), p.as_u8());
}

#[test]
fn z_average() {
    let mut acc = vec![0u32; 3];
    average_into_u8(&mut acc, &[1, 2, 255]);
    average_into_u8(&mut acc, &[2, 2, 255]);
    average_into_u8(&mut acc, &[2, 2, 255]);
    let mut out = [0u8; 3];
    finish_average_u8(&acc, 3, &mut out);
    assert_eq!(out, [2, 2, 255]);
    let mut acc = vec![0u32; 2];
    average_into_u16(&mut acc, &[65535, 10]);
    average_into_u16(&mut acc, &[65535, 11]);
    let mut out = [0u16; 2];
    finish_average_u16(&acc, 2, &mut out);
    assert_eq!(out, [65535, 11]);
    finish_average_u16(&acc, 0, &mut out);
    assert_eq!(out, [0, 0]);
}

#[test]
fn slice_orientation_and_values() {
    let n = 64u32;
    let v = phantom::cube(n);
    assert_eq!(slice_dims(&v, Axis::Z), (64, 64));
    let w = [0.0, 1.0];
    let g = |f: &rvox_core::Frame, x: u32, y: u32| f.pixel(x, y)[0] as u32;
    let m = n / 2;
    let f = slice_to_frame(&v, Axis::Z, m, w, None).unwrap();
    assert_eq!((f.width, f.height), (n, n));
    assert_eq!(g(&f, (0.74 * n as f32) as u32, m), 250);
    assert!(g(&f, (0.26 * n as f32) as u32, m) < 250);
    for (x, y) in [(0, 0), (10, 20), (63, 5)] {
        assert_eq!(g(&f, x, y), v.get(x, y, m));
    }
    assert_eq!(f.pixel(3, 3)[3], 255);
    let f = slice_to_frame(&v, Axis::Y, m, w, None).unwrap();
    assert_eq!((f.width, f.height), (n, n));
    assert_eq!(g(&f, m, (0.76 * n as f32) as u32), 180);
    assert_ne!(g(&f, m, (0.24 * n as f32) as u32), 180);
    for (x, z) in [(1, 2), (30, 50), (60, 7)] {
        assert_eq!(g(&f, x, z), v.get(x, m, z));
    }
    assert_eq!(g(&f, (0.32 * n as f32) as u32, (0.36 * n as f32) as u32), 200);
    let f = slice_to_frame(&v, Axis::X, m, w, None).unwrap();
    assert_eq!(g(&f, m, (0.76 * n as f32) as u32), 180);
    for (y, z) in [(1, 2), (30, 50), (60, 7)] {
        assert_eq!(g(&f, y, z), v.get(m, y, z));
    }
    let nc = noise_u16(Dims::new(7, 5, 3));
    assert_eq!(slice_dims(&nc, Axis::X), (5, 3));
    assert_eq!(slice_dims(&nc, Axis::Y), (7, 3));
    let f = slice_to_frame(&nc, Axis::X, 4, [0.0, 1.0], None).unwrap();
    let want = (nc.get(4, 2, 1) as f32 / 65535.0 * 255.0 + 0.5) as u8;
    assert_eq!(f.pixel(2, 1)[0], want);
    assert!(slice_to_frame(&v, Axis::Z, n, w, None).is_err());
    assert!(slice_to_frame(&nc, Axis::X, 7, w, None).is_err());
    assert!(slice_to_frame(&nc, Axis::Y, 5, w, None).is_err());
    assert!(slice_to_frame(&nc, Axis::Z, 0, [f32::NAN, 1.0], None).is_err());
}

#[test]
fn window_and_lut() {
    let v = Volume::from_u8(Dims::new(3, 1, 1), [1.0; 3], vec![50, 100, 150]).unwrap();
    let f = slice_to_frame(&v, Axis::Z, 0, [100.0 / 255.0, 150.0 / 255.0], None).unwrap();
    assert_eq!([f.pixel(0, 0)[0], f.pixel(1, 0)[0], f.pixel(2, 0)[0]], [0, 0, 255]);
    let lut = TfLut { rgba: vec![[0.5, 0.5, 0.5, 0.1]; 256] };
    let f = slice_to_frame(&v, Axis::Z, 0, [0.0, 1.0], Some(&lut)).unwrap();
    assert_eq!(f.pixel(1, 0), [188, 188, 188, 255]);
    let ramp = TfLut::grey_ramp(256);
    let f = slice_to_frame(&v, Axis::Z, 0, [0.0, 1.0], Some(&ramp)).unwrap();
    assert!(f.pixel(0, 0)[0] < f.pixel(2, 0)[0]);
    assert!(slice_to_frame(&v, Axis::Z, 0, [0.5, 0.5], None).is_ok());
}

#[test]
fn mip_matches_naive() {
    for v in [phantom::cube(33), noise_u16(Dims::new(13, 9, 6))] {
        let d = v.dims();
        let maxv = v.voxel_type().max_value() as f32;
        let f = |raw: u32| (raw as f32 / maxv * 255.0 + 0.5) as u8;
        let fz = mip_frame(&v, Axis::Z, [0.0, 1.0]).unwrap();
        let fy = mip_frame(&v, Axis::Y, [0.0, 1.0]).unwrap();
        let fx = mip_frame(&v, Axis::X, [0.0, 1.0]).unwrap();
        assert_eq!((fz.width, fz.height), (d.x, d.y));
        assert_eq!((fy.width, fy.height), (d.x, d.z));
        assert_eq!((fx.width, fx.height), (d.y, d.z));
        for a in 0..d.x.min(d.y) {
            for b in 0..d.y.min(d.z) {
                let mz = (0..d.z).map(|z| v.get(a, b, z)).max().unwrap();
                assert_eq!(fz.pixel(a, b)[0], f(mz));
                let my = (0..d.y).map(|y| v.get(a, y, b)).max().unwrap();
                assert_eq!(fy.pixel(a, b)[0], f(my));
                let mx = (0..d.x).map(|x| v.get(x, a, b)).max().unwrap();
                assert_eq!(fx.pixel(a, b)[0], f(mx));
            }
        }
    }
    let v = phantom::cube(64);
    let f = mip_frame(&v, Axis::Z, [0.0, 1.0]).unwrap();
    assert_eq!(f.pixel(47, 32)[0], 250);
}
