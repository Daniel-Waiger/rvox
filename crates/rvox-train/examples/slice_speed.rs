//! Time for one slice on screen, on synthetic scans of 1024, 1238 and 2048 voxels across: the groups
//! of "Propose classes", and a classifier with one pass, with "Smooth the result" and with a second
//! pass.
//!
//! `cargo run --release -p rvox-train --example slice_speed`
//!
//! Each slice is timed alone and then while the card also draws "frames", as it does under the
//! window: there every wait for the card is long, and the number of waits decides the time.

mod common;

use rvox_core::{BitMask, CancelToken, Dims, IntensityWindow, NeighbourUse, Neighbours, VoxelBox};
use rvox_render::{BackendPref, GpuContext};
use rvox_train::{Compute, Predictor, ProposeRequest, propose};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Slices of each scan; the middle one is timed.
const DEPTH: u32 = 32;
/// Copies of 256 MiB in one "frame": some 30 ms of work on a large card.
const COPIES: u32 = 100;

/// Keep one "frame" on the card at all times until `stop`.
fn frames(device: &wgpu::Device, queue: &wgpu::Queue, stop: &AtomicBool) {
    let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 256 << 20, usage, mapped_at_creation: false });
    let (from, to) = (buffer(wgpu::BufferUsages::COPY_SRC), buffer(wgpu::BufferUsages::COPY_DST));
    while !stop.load(Ordering::Relaxed) {
        let mut encoder = device.create_command_encoder(&Default::default());
        (0..COPIES).for_each(|_| encoder.copy_buffer_to_buffer(&from, 0, &to, 0, 256 << 20));
        let submission = queue.submit([encoder.finish()]);
        let wait = wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(Duration::from_secs(10)) };
        if device.poll(wait).is_err() {
            return;
        }
    }
}

fn main() {
    let g = GpuContext::new_headless(BackendPref::Auto).unwrap();
    let compute = Compute::gpu(&g.device, &g.queue);
    let (cancel, window) = (CancelToken::new(), IntensityWindow::default());
    let features = common::features(false, 1);
    let one = common::classifier(&features, 60, 6000, 0);
    let mut smooth = one.clone();
    smooth.neighbours = Neighbours { mode: NeighbourUse::Smooth, radius: 1 };
    let second = common::two_passes(&features, 60, 6000, 0);
    for n in [1024, 1238, 2048] {
        let d = Dims::new(n, n, DEPTH);
        let r = ProposeRequest { volume: common::scan(d, 60, false), mask: None, features: features.clone(), window, k: 4 };
        let (p, _) = propose(&r, &compute, &cancel, None).unwrap();
        let slice = VoxelBox::new([0, 0, DEPTH / 2], [n, n, 1]);
        // A mask of 1 row in 40, as one that keeps 2.5 %.
        let mut mask = BitMask::new(d);
        (0..d.z).for_each(|z| (0..n).step_by(40).for_each(|y| mask.set_run(y, z, 0, n)));
        let kinds = [("groups", Predictor::of_groups(&p, &compute, window)), ("one pass", Predictor::new(&one, &compute, window)), ("smoothed", Predictor::new(&smooth, &compute, window)), ("second pass", Predictor::new(&second, &compute, window))];
        for (name, predictor) in kinds {
            let predictor = predictor.unwrap();
            let time = |mask: Option<&BitMask>| {
                let start = Instant::now();
                let mut done = predictor.classify_inside(&r.volume, slice, mask, &cancel).unwrap();
                assert!(done.used_gpu);
                if let Some(m) = mask {
                    m.clear_outside(slice, &mut done.labels.data).unwrap();
                }
                start.elapsed().as_secs_f32()
            };
            // The first call makes the shaders.
            time(None);
            let quiet = (time(None), time(Some(&mask)));
            let stop = AtomicBool::new(false);
            let busy = std::thread::scope(|s| {
                s.spawn(|| frames(&g.device, &g.queue, &stop));
                std::thread::sleep(Duration::from_millis(200));
                let busy = (time(None), time(Some(&mask)));
                stop.store(true, Ordering::Relaxed);
                busy
            });
            println!("{n} x {n}, {name}: alone {:.3} s, with mask {:.3} s; with frames {:.3} s, with mask {:.3} s", quiet.0, quiet.1, busy.0, busy.1);
        }
    }
}
