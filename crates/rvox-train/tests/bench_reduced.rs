//! Time of the prediction with large scales, on the full volume (version 0) and on reduced
//! copies (version 1). A measurement, not a check: run it by hand in a release build,
//!
//!     cargo test --release -p rvox-train --test bench_reduced -- --ignored --nocapture

mod common;

use common::open_gpu;
use rvox_core::{
    CancelToken, ClassDef, Dims, FEATURE_VERSION, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow,
    Neighbourhood, PixelClassifier, TrainingInfo, Volume, VoxelBox,
};
use rvox_forest::{TrainOptions, TrainingSet};
use rvox_train::{Compute, Predictor};
use std::time::Instant;

/// A noisy 8-bit volume.
fn volume(side: u32) -> Volume {
    let dims = Dims::new(side, side, side);
    let mut state = 9u32;
    let data = (0..dims.voxels())
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = i as u32 % side;
            (((x / 40 % 3) * 70 + 20) + (state >> 27)) as u8
        })
        .collect();
    Volume::from_u8(dims, [1.0; 3], data).unwrap()
}

fn classifier(v: &Volume, set: &FeatureSet) -> PixelClassifier {
    let points: Vec<[u32; 3]> = (0..600u32).map(|i| [(i * 37) % 128, (i * 53) % 128, (i * 71) % 128]).collect();
    let x = rvox_features::sample_features(v, set, IntensityWindow::default(), &points, &CancelToken::new()).unwrap();
    let y = points.iter().map(|p| (p[0] / 40 % 3) as u8).collect();
    let data = TrainingSet { num_features: set.channels(), num_classes: 3, x, y };
    let forest = rvox_forest::train(&data, &TrainOptions { trees: 100, ..Default::default() }, &CancelToken::new()).unwrap().forest;
    PixelClassifier {
        name: "bench".into(),
        version: 1,
        classes: ["a", "b", "c"].map(|n| ClassDef { name: n.into(), color: [0; 3] }).to_vec(),
        features: set.clone(),
        forest,
        trained_voxel_um: 1.0,
        training: TrainingInfo::default(),
        neighbours: Default::default(),
        second: None,
    }
}

#[test]
#[ignore = "a measurement: run it by hand in a release build"]
fn large_scales_full_against_reduced() {
    let v = volume(384);
    let f = |kind, sigma_vox| FeatureSpec { kind, sigma_vox };
    let sets = [
        ("sizes 1 and 8", vec![f(FeatureKind::Smoothed, 1.0), f(FeatureKind::GradientMagnitude, 1.0), f(FeatureKind::Smoothed, 8.0), f(FeatureKind::LaplacianOfGaussian, 8.0)]),
        ("sizes 1 and 16", vec![f(FeatureKind::Smoothed, 1.0), f(FeatureKind::GradientMagnitude, 1.0), f(FeatureKind::Smoothed, 16.0), f(FeatureKind::LaplacianOfGaussian, 16.0)]),
    ];
    let gpu = open_gpu(None);
    for (name, features) in sets {
        for version in [0, FEATURE_VERSION] {
            let set = FeatureSet { version, neighbourhood: Neighbourhood::Volume3D, features: features.clone() };
            let c = classifier(&v, &set);
            let run = |compute: &Compute, region: VoxelBox| {
                let p = Predictor::new(&c, compute, IntensityWindow::default()).unwrap();
                // A first small call builds the pipelines and warms up.
                p.classify(&v, VoxelBox::new([0; 3], [32, 32, 1]), &CancelToken::new()).unwrap();
                let start = Instant::now();
                let out = p.classify(&v, region, &CancelToken::new()).unwrap();
                (start.elapsed().as_secs_f64(), out)
            };
            let slice = VoxelBox::new([0, 0, 192], [384, 384, 1]);
            if let Some((device, queue)) = &gpu {
                let compute = Compute::gpu(device, queue);
                let (t_slice, _) = run(&compute, slice);
                let (t, out) = run(&compute, VoxelBox::new([0, 0, 0], [384, 384, 128]));
                assert!(out.used_gpu, "the card was not used");
                eprintln!("{name}, version {version}, GPU: one slice {:.0} ms; 384x384x128 voxels {t:.2} s = {:.1} million voxels/s", t_slice * 1e3, 384.0 * 384.0 * 128.0 / t / 1e6);
            }
            let (t, _) = run(&Compute::cpu(), VoxelBox::new([64, 64, 64], [192, 192, 96]));
            eprintln!("{name}, version {version}, CPU: 192x192x96 voxels {t:.2} s = {:.2} million voxels/s", 192.0 * 192.0 * 96.0 / t / 1e6);
        }
    }
}
