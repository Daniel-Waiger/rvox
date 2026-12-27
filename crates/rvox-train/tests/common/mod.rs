//! Shared parts of the tests: a painted phantom, waiting for a session, a software GPU.
//!
//! The phantom values are mapped to three classes like this: 0 = class 0 "air"; 60 (sphere)
//! and 140 (shell) = class 1 "specimen"; 180, 200 and 250 (cube, rod, ball) = class 2 "dense".
#![allow(dead_code)]

use rvox_core::{
    CancelToken, ClassDef, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow, Neighbourhood, Volume, phantom,
};
use rvox_forest::TrainOptions;
use rvox_train::{Session, SessionEvent};
use std::time::{Duration, Instant};

pub const SIDE: u32 = 32;

pub fn class_of(value: u32) -> u8 {
    match value {
        0 => 0,
        60 | 140 => 1,
        _ => 2,
    }
}

pub fn classes() -> Vec<ClassDef> {
    ["air", "specimen", "dense"].iter().map(|n| ClassDef { name: n.to_string(), color: [10, 20, 30] }).collect()
}

pub fn features() -> FeatureSet {
    FeatureSet {
        version: 0,
        neighbourhood: Neighbourhood::Volume3D,
        features: vec![
            FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 0.3 },
            FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.0 },
            FeatureSpec { kind: FeatureKind::GradientMagnitude, sigma_vox: 1.0 },
            FeatureSpec { kind: FeatureKind::LaplacianOfGaussian, sigma_vox: 1.0 },
        ],
    }
}

pub fn options() -> TrainOptions {
    TrainOptions { trees: 20, ..Default::default() }
}

/// Paint small balls on voxels of every phantom value, spread over the volume. A ball of
/// radius 0.4 paints exactly the voxel at its centre.
pub fn paint(session: &mut Session, wanted: &[u8]) {
    let volume = session.volume().clone();
    let d = volume.dims();
    let mut seen = [0usize; 256];
    for z in 0..d.z {
        for y in 0..d.y {
            for x in 0..d.x {
                let value = volume.get(x, y, z);
                let class = class_of(value);
                if !wanted.contains(&class) {
                    continue;
                }
                seen[value as usize] += 1;
                // Every 2nd to 29th voxel of a value, so that rare values get enough.
                let step = match value {
                    0 => 29,
                    60 => 23,
                    140 => 5,
                    _ => 2,
                };
                if seen[value as usize] % step == 0 {
                    let centre = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
                    session.labels_mut().paint_ball(centre, 0.4, class + 1);
                }
            }
        }
    }
}

pub fn session_of(volume: Volume) -> Session {
    Session::new("scan_01", volume, classes(), features(), IntensityWindow::default())
}

pub fn session() -> Session {
    session_of(phantom::cube(SIDE))
}

/// Poll until the session has nothing left to do; all events.
pub fn wait(session: &mut Session) -> Vec<SessionEvent> {
    let start = Instant::now();
    let mut events = Vec::new();
    loop {
        events.extend(session.poll());
        if !session.is_busy() {
            return events;
        }
        assert!(start.elapsed() < Duration::from_secs(120), "the session did not finish in 120 s");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A painted and trained session.
pub fn trained() -> Session {
    let mut s = session();
    paint(&mut s, &[0, 1, 2]);
    s.train(Vec::new(), options());
    let events = wait(&mut s);
    assert!(matches!(events.as_slice(), [SessionEvent::Trained(_)]), "{events:?}");
    assert!(s.samples(&CancelToken::new()).is_ok());
    s
}

/// A device of the first adapter; `tiny` caps the size of a storage binding.
pub fn open_gpu(tiny: Option<u64>) -> Option<(wgpu::Device, wgpu::Queue)> {
    let backends = wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL;
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.enumerate_adapters(backends)).into_iter().next()?;
    let mut limits = wgpu::Limits::default().or_worse_values_from(&adapter.limits());
    if let Some(bytes) = tiny {
        limits.max_storage_buffer_binding_size = bytes;
    }
    let request = wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() };
    pollster::block_on(adapter.request_device(&request)).ok()
}
