//! e-means against Lloyd's k-means with a k-means++ start: loss, passes and time, both on one
//! thread and with the same distance code.
//!
//! `cargo run --release -p rvox-cluster --example against_lloyd -- [rows] [columns]`

use rvox_cluster::{EMeans, Rng, emeans, lloyd, loss};
use std::time::Instant;

/// Materials with noise, some rare, and rows between two materials (the voxels of a border).
fn data(rows: usize, d: usize, materials: usize, seed: u64) -> Vec<f32> {
    let mut r = Rng::new(seed);
    let centres: Vec<f64> = (0..materials * d).map(|_| r.unit() * 4.0).collect();
    let mut x = Vec::with_capacity(rows * d);
    for _ in 0..rows {
        // Material m has a share proportional to 1 / 2^m.
        let pick = |r: &mut Rng| ((1.0 - r.unit()).log2().abs() as usize).min(materials - 1);
        let (a, b) = (pick(&mut r), pick(&mut r));
        let mix = if r.unit() < 0.15 { r.unit() } else { 0.0 };
        x.extend((0..d).map(|c| (centres[a * d + c] * (1.0 - mix) + centres[b * d + c] * mix + 0.25 * r.bell()) as f32));
    }
    x
}

fn main() {
    let arg = |i: usize, or: usize| std::env::args().nth(i).and_then(|a| a.parse().ok()).unwrap_or(or);
    let (rows, d) = (arg(1, 262_144), arg(2, 4));
    println!("{rows} rows of {d} columns, 10 starts; loss as a share of the best loss of all runs");
    println!("k | e-means: median, worst, passes, time | Lloyd: median, worst, passes, time | best of 8 e-means: worst, time");
    for k in 2..=8 {
        let x = data(rows, d, 5, 100 + k as u64);
        let mut e: Vec<(f64, f64, f64)> = Vec::new();
        let mut l = e.clone();
        for seed in 0..10 {
            let t = Instant::now();
            let found = emeans(&x, d, &EMeans { k, seed, ..Default::default() }, None, &Default::default()).unwrap();
            e.push((loss(&x, d, &found.centres), 5.0, t.elapsed().as_secs_f64()));
            let t = Instant::now();
            let found = lloyd(&x, d, k, 300, seed).unwrap();
            let time = t.elapsed().as_secs_f64();
            l.push((loss(&x, d, &found.centres), found.passes as f64, time));
        }
        let group = |g: u64| (0..8).map(|s| emeans(&x, d, &EMeans { k, seed: 1000 + g * 8 + s, ..Default::default() }, None, &Default::default()).unwrap()).map(|f| loss(&x, d, &f.centres)).fold(f64::INFINITY, f64::min);
        let t = Instant::now();
        let eight: Vec<f64> = (0..10).map(group).collect();
        let time8 = t.elapsed().as_secs_f64() / 10.0;
        let best = e.iter().chain(&l).map(|r| r.0).chain(eight.iter().copied()).fold(f64::INFINITY, f64::min);
        let line = |v: &[(f64, f64, f64)]| {
            let mut s: Vec<f64> = v.iter().map(|r| r.0 / best).collect();
            s.sort_by(f64::total_cmp);
            let mean = |f: fn(&(f64, f64, f64)) -> f64| v.iter().map(f).sum::<f64>() / v.len() as f64;
            format!("{:.4} {:.4} {:5.1} {:6.1} ms", (s[4] + s[5]) / 2.0, s[9], mean(|r| r.1), mean(|r| r.2) * 1e3)
        };
        println!("{k} | {} | {} | {:.4} {:.1} ms", line(&e), line(&l), eight.iter().map(|v| v / best).fold(0.0, f64::max), time8 * 1e3);
    }
}
