//! Time of the histogram, the automatic thresholds and the mask on a synthetic 8-bit volume.
//!
//! `cargo run --release -p rvox-proc --example bench_threshold [edge]` (edge: default 1024).

use rayon::prelude::*;
use rvox_core::{CancelToken, Dims, Keep, ThresholdMethod, ThresholdRule, Volume, VoxelBox};
use rvox_objects::Connectivity;
use rvox_proc::{Axis, apply_rule, auto_thresholds, fill_holes, grow, histogram, mask_slice, range_slice, remove_small_objects, threshold_mask};
use std::time::Instant;

/// Noisy air (about 30), a noisy ball (about 100) with small bright cubes (about 200) and holes.
fn synthetic(edge: u32) -> Volume {
    let dims = Dims::new(edge, edge, edge);
    let mut data = vec![0u8; dims.voxels()];
    let e = edge as usize;
    data.par_chunks_mut(e * e).enumerate().for_each(|(z, slice)| {
        let mut state = 0x9e37_79b9_7f4a_7c15u64.wrapping_mul(z as u64 + 1);
        for (i, v) in slice.iter_mut().enumerate() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let p = [i % e, i / e, z];
            let d2: f64 = p.iter().map(|&c| (c as f64 / e as f64 - 0.5).powi(2)).sum();
            let cube = p.iter().all(|&c| c % 64 < 8);
            let base = if d2 > 0.16 {
                30
            } else if cube {
                200
            } else {
                100
            };
            // Noise of -12 to 12, roughly bell shaped (sum of two).
            let noise = (state % 13) as i32 + ((state >> 32) % 13) as i32 - 12;
            *v = (base + noise).clamp(0, 255) as u8;
        }
    });
    Volume::from_u8(dims, [10.0; 3], data).expect("valid volume")
}

fn timed<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    println!("{what:<44} {:>10.1} ms", start.elapsed().as_secs_f64() * 1e3);
    out
}

fn main() -> rvox_core::Result<()> {
    let edge: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(1024);
    println!("{edge}^3 voxels, 8 bit, {} threads", rayon::current_num_threads());
    let volume = synthetic(edge);
    let cancel = CancelToken::new();
    let h = timed("histogram", || histogram(&volume));
    for method in ThresholdMethod::ALL {
        let t = timed(method.name(), || auto_thresholds(&h, method));
        println!("    thresholds {t:?}");
    }
    let whole = VoxelBox::of_dims(volume.dims());
    // A clean mask (ball and cubes) by a rule, and a hard one: a limit inside the noise of the
    // air, which gives very many small pieces.
    let rule = ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above);
    let clean = timed("rule: Otsu, keep above (with histogram)", || apply_rule(&volume, &rule, None, None, &cancel))?.mask;
    println!("    kept {:.3} %", 100.0 * clean.fraction());
    let range = ThresholdRule::manual(Keep::Above, 31, 255).kept_range(&[], 255);
    let noisy = timed("mask only, noisy limit", || threshold_mask(&volume, whole, range, &cancel))?;
    println!("    kept {:.3} %", 100.0 * noisy.fraction());
    for (name, mask) in [("clean", &clean), ("noisy", &noisy)] {
        let mut m = mask.clone();
        timed(&format!("remove objects under 100 voxels, {name}"), || {
            remove_small_objects(&mut m, 100, Connectivity::TwentySix, &cancel)
        })?;
        let mut m = mask.clone();
        timed(&format!("fill holes, {name}"), || fill_holes(&mut m, &cancel))?;
    }
    for r in [1, 3, 8] {
        let mut m = clean.clone();
        timed(&format!("grow by {r}"), || grow(&mut m, r, &cancel))?;
    }
    // What the step Mask draws for one slice, from the scan and from a mask that was made.
    let kept = ThresholdRule::manual(Keep::Above, 65, 255).kept_range(&[], 255);
    for (name, axis) in [("XY", Axis::Z), ("XZ", Axis::Y), ("YZ", Axis::X)] {
        for step in [1, 2] {
            let picture = timed(&format!("preview of a slice {name}, every {step}"), || range_slice(&volume, axis, edge / 2, kept, step, ([80u8, 140, 255, 255], [0; 4])));
            println!("    {} x {} pixels", picture.1[0], picture.1[1]);
        }
        timed(&format!("the same from the mask, {name}"), || mask_slice(&clean, axis, edge / 2, 1, ([80u8, 140, 255, 255], [0; 4])));
    }
    timed("fraction kept", || clean.fraction());
    timed("reduced by 4 for an overlay", || clean.reduced(4));
    Ok(())
}
