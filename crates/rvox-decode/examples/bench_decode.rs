//! Single-threaded decode benchmark on synthetic slices.
//!
//! `cargo run --release -p rvox-decode --example bench_decode -- [N slices] [size]`
//! (defaults: 100 slices of 2000x2000). Files live in the OS temp dir and are deleted afterwards.
//! Each row is the best of 3 passes. Slices are read from the OS cache after being written, so numbers show decoder
//! overhead on top of memory-speed file reads (the baseline "raw read" row).

use rvox_decode::*;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

fn bmp8(w: u32, h: u32, seed: u32) -> Vec<u8> {
    let off = 14 + 40 + 1024;
    let stride = (w as usize).div_ceil(4) * 4;
    let mut b = Vec::with_capacity(off + stride * h as usize);
    b.extend(b"BM");
    b.extend(((off + stride * h as usize) as u32).to_le_bytes());
    b.extend([0u8; 4]);
    b.extend((off as u32).to_le_bytes());
    b.extend(40u32.to_le_bytes());
    b.extend((w as i32).to_le_bytes());
    b.extend((h as i32).to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(8u16.to_le_bytes());
    b.extend([0u8; 24]);
    for v in 0..=255u8 {
        b.extend([v, v, v, 0]);
    }
    let mut s = seed;
    for _ in 0..h {
        for x in 0..w {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            b.push((s >> 24) as u8 / 2 + (x % 64) as u8);
        }
        b.resize(b.len() + stride - w as usize, 0);
    }
    b
}

fn tiff16(w: u32, h: u32, seed: u32) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(b"II*\0");
    b.extend(8u32.to_le_bytes());
    let mut s = seed;
    let data_off = 8 + 2 + 9 * 12 + 4;
    let entries: [(u16, u16, u32, u32); 9] = [
        (256, 4, 1, w),
        (257, 4, 1, h),
        (258, 3, 1, 16),
        (259, 3, 1, 1),
        (262, 3, 1, 1),
        (273, 4, 1, data_off),
        (277, 3, 1, 1),
        (278, 4, 1, h),
        (279, 4, 1, w * h * 2),
    ];
    b.extend(9u16.to_le_bytes());
    for (t, ty, c, v) in entries {
        b.extend(t.to_le_bytes());
        b.extend(ty.to_le_bytes());
        b.extend(c.to_le_bytes());
        b.extend(v.to_le_bytes());
    }
    b.extend(0u32.to_le_bytes());
    for _ in 0..w * h {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        b.extend(((s >> 16) as u16).to_le_bytes());
    }
    b
}

fn main() {
    let mut args = std::env::args().skip(1);
    let n: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(100);
    let size: u32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(2000);
    let dir = tempfile::tempdir().expect("tempdir");
    println!("writing {n} slices of {size}x{size} to {}", dir.path().display());
    let mut sets: Vec<(&str, Vec<PathBuf>, bool)> = Vec::new();
    for (name, ext, wide) in [("8-bit BMP", "bmp", false), ("16-bit TIFF", "tif", true)] {
        let mut v = Vec::new();
        for i in 0..n {
            let p = dir.path().join(format!("s{i:05}.{ext}"));
            let bytes = if wide { tiff16(size, size, i as u32) } else { bmp8(size, size, i as u32) };
            std::fs::File::create(&p).unwrap().write_all(&bytes).unwrap();
            v.push(p);
        }
        sets.push((name, v, wide));
    }
    println!("{:<12} {:<22} {:>9} {:>10} {:>12}", "format", "mode", "ms/slice", "MB/s file", "slices/s");
    for (name, files, wide) in &sets {
        let fsize = std::fs::metadata(&files[0]).unwrap().len() as f64;
        // Baseline: plain read into a reused buffer (best of 3, first pass warms the OS cache).
        {
            let mut buf = vec![0u8; fsize as usize];
            let mut best = f64::MAX;
            for _ in 0..3 {
                let t = Instant::now();
                for p in files {
                    use std::io::Read;
                    std::fs::File::open(p).unwrap().read_exact(&mut buf).unwrap();
                }
                best = best.min(t.elapsed().as_secs_f64());
            }
            report(name, "raw read (baseline)", best, files.len(), fsize);
        }
        let info = probe(&files[0]).unwrap();
        let modes: [(&str, u32, XyFilter, ReadStrategy); 7] = [
            ("full-res", 1, XyFilter::Point, ReadStrategy::Auto),
            ("Box step 2", 2, XyFilter::Box, ReadStrategy::Auto),
            ("Box step 4", 4, XyFilter::Box, ReadStrategy::Auto),
            ("Point step 8 (auto)", 8, XyFilter::Point, ReadStrategy::Auto),
            ("Point step 8 sparse", 8, XyFilter::Point, ReadStrategy::Sparse),
            ("Point step 8 dense", 8, XyFilter::Point, ReadStrategy::Dense),
            ("Point step 2", 2, XyFilter::Point, ReadStrategy::Auto),
        ];
        for (label, step, filter, strat) in modes {
            let plan = DecodePlan::new(info, None, step, filter).unwrap().with_read_strategy(strat);
            let mut scratch = Scratch::default();
            let (mut o8, mut o16) = (vec![0u8; plan.out_len()], vec![0u16; plan.out_len()]);
            let run = |scratch: &mut Scratch, p: &PathBuf, o8: &mut [u8], o16: &mut [u16]| {
                if *wide { decode_u16(p, &plan, scratch, o16).unwrap() } else { decode_u8(p, &plan, scratch, o8).unwrap() }
            };
            run(&mut scratch, &files[0], &mut o8, &mut o16); // warm up buffers
            let mut best = f64::MAX;
            for _ in 0..3 {
                let t = Instant::now();
                for p in files {
                    run(&mut scratch, p, &mut o8, &mut o16);
                }
                best = best.min(t.elapsed().as_secs_f64());
            }
            report(name, label, best, files.len(), fsize);
        }
    }
}

fn report(name: &str, mode: &str, secs: f64, n: usize, fsize: f64) {
    let per = secs / n as f64;
    println!("{:<12} {:<22} {:>9.3} {:>10.0} {:>12.0}", name, mode, per * 1e3, fsize / per / 1e6, 1.0 / per);
}
