//! Benchmark: histogram, downsample x2 and MIP on 512^3 and 1024^3 volumes.
use rayon::prelude::*;
use rvox_core::{CancelToken, Dims, Volume};
use rvox_proc::{Axis, downsample, histogram, mip_frame};
use std::time::Instant;

fn make(n: u32, u16v: bool) -> Volume {
    let d = Dims::new(n, n, n);
    let nn = d.voxels();
    let h = |i: usize| {
        let mut x = i as u64 ^ 0x9E37_79B9_7F4A_7C15;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        (x >> 40) as u32
    };
    if u16v {
        let data: Vec<u16> = (0..nn).into_par_iter().map(|i| (h(i) & 0xFFF) as u16 + ((i / (n as usize * n as usize)) as u16 & 0x7F)).collect();
        Volume::from_u16(d, [1.0; 3], data).unwrap()
    } else {
        let data: Vec<u8> = (0..nn).into_par_iter().map(|i| ((h(i) & 0x3F) + ((i % n as usize) as u32 / 4)) as u8).collect();
        Volume::from_u8(d, [1.0; 3], data).unwrap()
    }
}

fn time<T>(label: &str, f: impl Fn() -> T) {
    f();
    let t = Instant::now();
    let r = 3;
    for _ in 0..r {
        std::hint::black_box(f());
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0 / r as f64;
    println!("  {label:<22} {ms:8.1} ms");
}

fn main() {
    let c = CancelToken::new();
    println!("threads: {}", rayon::current_num_threads());
    for (n, u16v) in [(512, false), (512, true), (1024, false)] {
        let v = make(n, u16v);
        println!("{n}^3 {} ({} MB)", if u16v { "u16" } else { "u8" }, v.byte_len() >> 20);
        time("histogram", || histogram(&v));
        time("downsample x2", || downsample(&v, 2, &c).unwrap());
        time("mip Z", || mip_frame(&v, Axis::Z, [0.0, 1.0]).unwrap());
        time("mip Y", || mip_frame(&v, Axis::Y, [0.0, 1.0]).unwrap());
        time("mip X", || mip_frame(&v, Axis::X, [0.0, 1.0]).unwrap());
    }
}
