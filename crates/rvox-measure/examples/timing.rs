//! Release timing: wand and polygon covering a 4000x4000 slice. `cargo run --release -p rvox-measure --example timing`
use rvox_core::{Dims, Volume};
use rvox_measure::*;
use std::time::Instant;

fn main() {
    let n = 4000u32;
    let data: Vec<u16> = (0..(n * n)).map(|i| ((i % n) / 7 % 3) as u16 + 1000).collect();
    let v = Volume::from_u16(Dims::new(n, n, 1), [1.0; 3], data).unwrap();
    let s = SliceRef { axis: Axis::Z, index: 0 };
    let t = Instant::now();
    let m = measure(&v, s, &Draft::Wand { seed: SlicePoint::new(10.5, 10.5) }, &MeasureOptions { wand_tolerance: 65535, wand_eight_connected: false, wand_smooth: 0 }).unwrap();
    println!("wand full slice (tol 65535): {:?} ms, pixels {:?}, contours {}", t.elapsed().as_secs_f64() * 1e3, m.pixels, m.paths.len());
    // noisy slice: ~70% of pixels equal 1, the rest 0 -> huge, ragged boundary
    let noise: Vec<u16> = (0..(n * n)).map(|i| (((i as u64).wrapping_mul(2654435761) >> 7) % 10 < 7) as u16).collect();
    let vn = Volume::from_u16(Dims::new(n, n, 1), [1.0; 3], noise).unwrap();
    let t = Instant::now();
    let m = measure(&vn, s, &Draft::Wand { seed: SlicePoint::new(10.5, 10.5) }, &MeasureOptions { wand_tolerance: 0, wand_eight_connected: true, wand_smooth: 0 }).unwrap();
    println!("wand noisy (tol 0, 8-conn): {:?} ms, pixels {:?}, contours {}", t.elapsed().as_secs_f64() * 1e3, m.pixels, m.paths.len());
    for smooth in [1u32, 3, 10] {
        let t = Instant::now();
        let m = measure(&vn, s, &Draft::Wand { seed: SlicePoint::new(10.5, 10.5) }, &MeasureOptions { wand_tolerance: 0, wand_eight_connected: true, wand_smooth: smooth }).unwrap();
        println!("wand noisy, smoothing {smooth} px: {:?} ms, pixels {:?}, contours {}", t.elapsed().as_secs_f64() * 1e3, m.pixels, m.paths.len());
    }
    let t = Instant::now();
    let m = measure(&v, s, &Draft::Polygon { points: vec![SlicePoint::new(0.0, 0.0), SlicePoint::new(4000.0, 0.0), SlicePoint::new(4000.0, 4000.0), SlicePoint::new(0.0, 4000.0)] }, &MeasureOptions::default()).unwrap();
    println!("polygon full slice: {:?} ms, pixels {:?}", t.elapsed().as_secs_f64() * 1e3, m.pixels);
    let pts: Vec<SlicePoint> = (0..2000).map(|i| { let a = i as f32 / 2000.0 * std::f32::consts::TAU; SlicePoint::new(2000.0 + 1900.0 * a.cos(), 2000.0 + 1900.0 * a.sin()) }).collect();
    let t = Instant::now();
    let m = measure(&v, s, &Draft::Polygon { points: pts }, &MeasureOptions::default()).unwrap();
    println!("polygon 2000-gon circle: {:?} ms, pixels {:?}", t.elapsed().as_secs_f64() * 1e3, m.pixels);
}
