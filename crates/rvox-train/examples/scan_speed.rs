//! Speed of a run over a whole scan, in the ways that the program uses.
//!
//! `cargo run --release -p rvox-train --example scan_speed -- 1008 1008 439 [heavy] [u16]
//! [version=1] [noise=60] [wrong=5] [samples=20000] [runs=3] [side=...] [ways=...] [mask=ball|noise]`
//!
//! `mask=ball`: a ball in the middle that keeps 20 % of the scan. `mask=noise`: every fifth voxel
//! at random, so that no tile can be skipped.
//!
//! `smooth=1` (to 3): "Smooth the result" with that radius. `second`: "Second pass", with
//! `smooth=` "Both".
//!
//! `ways` is a list of: `file` (one card, tiles from the processor, to a file), `file2` (all
//! cards), `picture` (one card, from the volume texture into the overlay), `picture2` (all
//! cards), `both2` (all cards, picture and file: the 3-D view of the program), `count` and `count2`
//! (no labels leave the card: the step Check counts what the neighbours changed).
//!
//! `uncounted`: do not compare the first pass with the result, to see what that costs.

mod common;

use rvox_core::{BitMask, CancelToken, Dims, IntensityWindow, LabelReduction, VoxelBox};
use rvox_render::{BackendPref, GpuContext, VolumeRenderer, same_model_cards};
use rvox_train::{Compute, Focus, Inside, Predictor, ScanRequest, Show, classify_scan_inside};

fn mask(d: Dims, kind: &str) -> BitMask {
    let mut m = BitMask::new(d);
    let mut state = 1u64;
    let from_middle = |c: u32, n: u32| (f64::from(c) + 0.5) / f64::from(n) - 0.5;
    for z in 0..d.z {
        for y in 0..d.y {
            if kind == "noise" {
                for x in 0..d.x {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    if (state >> 33).is_multiple_of(5) {
                        m.set(x, y, z, true);
                    }
                }
            } else {
                // Volume 4/3 pi r^3 = 0.2 of the box: r = 0.3628 of its edges.
                let rest = 0.3628f64.powi(2) - from_middle(y, d.y).powi(2) - from_middle(z, d.z).powi(2);
                if rest > 0.0 {
                    let half = rest.sqrt() * f64::from(d.x);
                    let middle = f64::from(d.x) / 2.0;
                    m.set_run(y, z, (middle - half) as u32, (middle + half) as u32);
                }
            }
        }
    }
    m
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let numbers: Vec<u32> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let text = |key: &str| args.iter().find_map(|a| a.strip_prefix(key));
    let value = |key: &str, or: u32| text(key).and_then(|v| v.parse().ok()).unwrap_or(or);
    let has = |key: &str| args.iter().any(|a| a == key);
    let d = Dims::new(numbers[0], numbers[1], numbers[2]);
    let noise = value("noise=", 60) as i32;
    let set = common::features(has("heavy"), value("version=", 1));
    let volume = common::scan(d, noise, has("u16"));
    let (samples, wrong) = (value("samples=", 20000), value("wrong=", 5));
    let mut classifier = if has("second") { common::two_passes(&set, noise, samples, wrong) } else { common::classifier(&set, noise, samples, wrong) };
    let smooth = value("smooth=", 0) as u8;
    if smooth > 0 {
        let mode = if has("second") { rvox_core::NeighbourUse::Both } else { rvox_core::NeighbourUse::Smooth };
        classifier.neighbours = rvox_core::Neighbours { mode, radius: smooth };
    }
    if let Some(s) = &classifier.second {
        println!("second pass: trained in {:.2} s, {} channels, {} nodes", s.seconds, s.forest.num_features, s.forest.nodes.len());
    }
    let g = GpuContext::new_headless(BackendPref::Auto).unwrap();
    let one = Compute::gpu(&g.device, &g.queue);
    let all = one.clone().with_helpers(same_model_cards(&g.adapter_info));
    let mask = text("mask=").map(|kind| mask(d, kind));
    if let Some(m) = &mask {
        println!("mask keeps {:.1} %", 100.0 * m.fraction());
    }
    println!("{}x{}x{} on {} ({:?}), {} channels, {} nodes", d.x, d.y, d.z, g.adapter_info.name, g.adapter_info.backend, set.channels(), classifier.forest.nodes.len());
    let folder = std::env::temp_dir().join("rvox-scan-speed");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("labels.rvseg");
    let mut renderer = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
    for way in text("ways=").unwrap_or("file,file2,picture,picture2,both2").split(',') {
        let shows = !way.starts_with("file") && !way.starts_with("count");
        if shows && !renderer.has_volume() {
            renderer.set_volume(&g.device, &g.queue, &volume).unwrap();
        }
        let mut p = Predictor::new(&classifier, if way.ends_with('2') { &all } else { &one }, IntensityWindow::default()).unwrap();
        if let Some(side) = text("side=").and_then(|v| v.parse().ok()) {
            p.set_tile_limit(side);
        }
        if has("uncounted") {
            p.leave_changes_out();
        }
        for run in 0..value("runs=", 3) {
            let show = shows.then(|| {
                renderer.begin_overlay(&g.device, d).unwrap();
                Show { labels: renderer.overlay_texture().unwrap().texture().clone(), volume: renderer.volume_texture() }
            });
            let whole = VoxelBox::of_dims(d);
            let focus = Focus::new(whole, [d.x as f32 / 2.0, d.y as f32 / 2.0, d.z as f32]);
            let request = ScanRequest { volume: &volume, region: whole, file: (!way.starts_with("picture") && !way.starts_with("count")).then_some(&file), show: show.as_ref(), focus: shows.then_some(&focus) };
            let inside = mask.as_ref().map(|mask| Inside { mask, skipped: None });
            let r = classify_scan_inside(&p, request, LabelReduction::new(1), inside, &CancelToken::new(), None).unwrap();
            println!(
                "{way:<9} run {run}: {:>6.2} s, {:>6.1} Mvoxel/s, first tile {:.3} s, {} cards, {} of {} tiles from the texture, {} skipped",
                r.seconds, d.voxels() as f64 / f64::from(r.seconds) / 1e6, r.first_seconds, r.cards, r.from_texture, r.tiles, r.skipped
            );
            if let Some(c) = r.changes.filter(|_| run == 0) {
                println!("          {:.2} % changed", c.share() * 100.0);
            }
        }
    }
    if has("preview") {
        // The classes of one XY slice, as the step Train asks for them.
        let p = Predictor::new(&classifier, &one, IntensityWindow::default()).unwrap();
        for run in 0..value("runs=", 3) + 1 {
            let slice = VoxelBox::new([0, 0, d.z / 2 + run], [d.x, d.y, 1]);
            let start = std::time::Instant::now();
            p.classify(&volume, slice, &CancelToken::new()).unwrap();
            println!("preview of a slice of {} x {}: {:.0} ms", d.x, d.y, start.elapsed().as_secs_f32() * 1000.0);
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
}
