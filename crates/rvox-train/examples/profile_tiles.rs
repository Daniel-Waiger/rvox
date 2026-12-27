//! Where the time of a whole-scan prediction goes, stage by stage, one tile at a time.
//!
//! `cargo run --release -p rvox-train --example profile_tiles -- 1008 1008 439 [heavy] [u16] [side=128] [noise=20]`

mod common;

use rvox_core::{Block, CancelToken, Dims, IntensityWindow, VoxelBox};
use rvox_features_gpu::GpuFeatures;
use rvox_forest_gpu::GpuForest;
use rvox_labels::DenseWriter;
use rvox_render::{BackendPref, GpuContext};
use rvox_train::{Compute, Predictor, classify_volume};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let numbers: Vec<u32> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let value = |key: &str, or: u32| args.iter().find_map(|a| a.strip_prefix(key)?.parse().ok()).unwrap_or(or);
    let has = |key: &str| args.iter().any(|a| a == key);
    let d = Dims::new(numbers[0], numbers[1], numbers[2]);
    let (side, noise) = (value("side=", 128), value("noise=", 20) as i32);
    let set = common::features(has("heavy"));
    let volume = common::scan(d, noise, has("u16"));
    let classifier = common::classifier(&set, noise, value("samples=", 20000), value("wrong=", 5));
    let g = GpuContext::new_headless(BackendPref::Auto).unwrap();
    println!(
        "{}x{}x{} on {} ({:?}), {} channels, halo {:?}, {} nodes, tile {side}",
        d.x, d.y, d.z, g.adapter_info.name, g.adapter_info.backend, set.channels(), set.halo(), classifier.forest.nodes.len()
    );
    let folder = std::env::temp_dir().join("rvox-profile");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("labels.rvseg");
    let cancel = CancelToken::new();

    let features = GpuFeatures::new(&g.device, &g.queue).unwrap();
    let forest = GpuForest::new(&g.device, &g.queue, &classifier.forest).unwrap();
    let wait = || {
        g.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(60)) }).unwrap();
    };
    for run in 0..value("runs=", 2) {
        let mut t = [Duration::ZERO; 8];
        let mut computed = 0usize;
        let mut writer = DenseWriter::<u8>::create(&file, d).unwrap();
        let tiles = VoxelBox::tiles(d, [side; 3]);
        let start = Instant::now();
        for &tile in &tiles {
            let mut last = Instant::now();
            let mut lap = |i: usize| {
                t[i] += last.elapsed();
                last = Instant::now();
            };
            let raw = rvox_features::tile_input_raw(&volume, tile, &set);
            lap(0);
            computed += raw.voxels();
            let f = features.compute_raw_to_buffer(&raw, IntensityWindow::default(), &set).unwrap();
            lap(1);
            wait();
            lap(2);
            let p = forest.predict(&f.buffer, f.voxels, f.channels).unwrap();
            lap(3);
            wait();
            lap(4);
            let labels = forest.read_labels(&p).unwrap();
            lap(5);
            let block = Block { size: tile.size, data: labels };
            writer.write_tile(tile, &block).unwrap();
            lap(6);
            drop((raw, f, p, block));
            lap(7);
        }
        writer.finish().unwrap();
        let all = start.elapsed().as_secs_f64();
        let names = [
            "cut tile + halo (CPU)", "record + upload (CPU)", "wait: features (GPU)", "record forest (CPU)", "wait: forest (GPU)",
            "label readback + map", "run-length + file write", "free buffers",
        ];
        println!("run {run}: {} tiles, {all:.1} s, {:.1} Mvoxel/s, computed/kept {:.2}", tiles.len(), d.voxels() as f64 / all / 1e6, computed as f64 / d.voxels() as f64);
        for (name, t) in names.iter().zip(t) {
            println!("  {name:<26} {:>8.2} ms/tile {:>6.1} %", t.as_secs_f64() * 1e3 / tiles.len() as f64, t.as_secs_f64() / all * 100.0);
        }
        println!("  file {} MB", std::fs::metadata(&file).unwrap().len() >> 20);
    }
    if !has("stages-only") {
        let p = Predictor::new(&classifier, &Compute::gpu(&g.device, &g.queue), IntensityWindow::default()).unwrap();
        for run in 0..value("runs=", 2) {
            let r = classify_volume(&p, &volume, &file, &cancel, None).unwrap();
            println!("classify_volume run {run}: {:.1} s, {:.1} Mvoxel/s, gpu {}", r.seconds, d.voxels() as f64 / f64::from(r.seconds) / 1e6, r.used_gpu);
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
}
