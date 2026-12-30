//! Speed of "Propose classes" on a synthetic scan.
//!
//! `cargo run --release -p rvox-train --example propose_speed -- 1024 1024 1024 [heavy] [k=4] [cpu]`

mod common;

use rvox_core::{CancelToken, Dims, IntensityWindow, VoxelBox};
use rvox_render::{BackendPref, GpuContext, same_model_cards};
use rvox_train::{Compute, Predictor, ProposeRequest, ScanRequest, classify_scan, propose, seed_voxels};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let numbers: Vec<u32> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let has = |key: &str| args.iter().any(|a| a == key);
    let k = args.iter().find_map(|a| a.strip_prefix("k=")).and_then(|v| v.parse().ok()).unwrap_or(4);
    let d = Dims::new(numbers[0], numbers[1], numbers[2]);
    let r = ProposeRequest { volume: common::scan(d, 60, false), mask: None, features: common::features(has("heavy"), 1), window: IntensityWindow::default(), k };
    let g = GpuContext::new_headless(BackendPref::Auto).unwrap();
    let one = Compute::gpu(&g.device, &g.queue);
    let all = one.clone().with_helpers(same_model_cards(&g.device.adapter_info()));
    let mut ways = vec![("one card", one), ("all cards", all)];
    if has("cpu") {
        ways.push(("processor", Compute::cpu()));
    }
    let cancel = CancelToken::new();
    let out = std::env::temp_dir().join(format!("propose_speed_{}.rvseg", std::process::id()));
    for (name, compute) in ways {
        for run in 0..2 {
            let start = Instant::now();
            let (p, times) = propose(&r, &compute, &cancel, None).unwrap();
            let proposed = start.elapsed().as_secs_f32();
            let predictor = Predictor::of_groups(&p, &compute, r.window).unwrap();
            let slice = VoxelBox::new([0, 0, d.z / 2], [d.x, d.y, 1]);
            let t = Instant::now();
            predictor.classify(&r.volume, slice, &cancel).unwrap();
            let sliced = t.elapsed().as_secs_f32();
            let preview = start.elapsed().as_secs_f32();
            let t = Instant::now();
            let seeds = seed_voxels(&p, &r, slice, &compute, &cancel).unwrap();
            let seeded = t.elapsed().as_secs_f32();
            let whole = (compute.is_gpu()).then(|| classify_scan(&predictor, ScanRequest { volume: &r.volume, region: VoxelBox::of_dims(d), file: Some(&out), show: None, focus: None }, &cancel, None).unwrap().seconds);
            println!(
                "{name}, run {run}: proposal {proposed:.2} s (features {:.2} s, e-means {:.2} s), slice {sliced:.2} s, first preview after {preview:.2} s, labels {seeded:.2} s ({} voxels), whole scan {whole:?} s",
                times.sample,
                times.cluster,
                seeds.iter().map(Vec::len).sum::<usize>()
            );
            if run == 0 {
                for g in &p.groups {
                    println!("  {}: {:.1} %, grey {:.0}", g.name, g.share * 100.0, g.grey);
                }
            }
        }
    }
    let _ = std::fs::remove_file(out);
}
