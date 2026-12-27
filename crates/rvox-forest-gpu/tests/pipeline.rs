//! The whole classifier on the GPU against the whole classifier on the CPU: features, then
//! forest. The two paths must give the same class for (almost) every voxel, because the CPU
//! path is the fallback for computers without a usable GPU. The GPU path runs twice, with the
//! tile uploaded as floats and raw in the bit depth of the scan; both must give the same class
//! for every voxel. Skips when no GPU exists.

use rvox_core::{
    CancelToken, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow, Neighbourhood, VoxelBox, phantom,
};
use rvox_features::{compute_features, sample_features, tile_input, tile_input_raw};
use rvox_features_gpu::GpuFeatures;
use rvox_forest::{TrainOptions, TrainingSet, classify_blocks, train};
use rvox_forest_gpu::GpuForest;

fn open() -> Option<(wgpu::Device, wgpu::Queue)> {
    let backends = wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL;
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.enumerate_adapters(backends)).into_iter().next()?;
    let limits = wgpu::Limits::default().or_worse_values_from(&adapter.limits());
    let request = wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() };
    pollster::block_on(adapter.request_device(&request)).ok()
}

#[test]
fn gpu_and_cpu_classify_a_tile_the_same() {
    let Some((device, queue)) = open() else {
        eprintln!("NOTE: no GPU adapter, skipping the GPU pipeline test");
        return;
    };
    let cancel = CancelToken::new();
    let window = IntensityWindow::default();
    let volume = phantom::cube(40);
    let d = volume.dims();
    for neighbourhood in [Neighbourhood::Volume3D, Neighbourhood::Slice2D] {
        let set = FeatureSet {
            version: 0,
            neighbourhood,
            features: vec![
                FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.0 },
                FeatureSpec { kind: FeatureKind::GradientMagnitude, sigma_vox: 1.0 },
                FeatureSpec { kind: FeatureKind::LaplacianOfGaussian, sigma_vox: 2.0 },
                FeatureSpec { kind: FeatureKind::HessianEigenvalues, sigma_vox: 1.0 },
                FeatureSpec { kind: FeatureKind::StructureTensorEigenvalues, sigma_vox: 1.5 },
            ],
        };

        // Training labels from the phantom itself, on every third voxel: air, specimen, dense parts.
        let mut points = Vec::new();
        let mut y = Vec::new();
        for z in (0..d.z).step_by(3) {
            for yy in (0..d.y).step_by(3) {
                for x in (0..d.x).step_by(3) {
                    let class = match volume.get(x, yy, z) {
                        0 => 0u8,
                        60 | 140 => 1,
                        _ => 2,
                    };
                    points.push([x, yy, z]);
                    y.push(class);
                }
            }
        }
        let x = sample_features(&volume, &set, window, &points, &cancel).unwrap();
        let training = TrainingSet { num_features: set.channels(), num_classes: 3, x, y };
        let trained = train(&training, &TrainOptions { trees: 20, ..Default::default() }, &cancel).unwrap();

        // One tile that does not touch the volume border on all sides, and one that does.
        for core in [VoxelBox::new([8, 6, 10], [20, 24, 16]), VoxelBox::new([0, 0, 0], [16, 16, 16])] {
            let input = tile_input(&volume, core, &set, window);
            let cpu_features = compute_features(&input, &set, &cancel).unwrap();
            let (cpu_labels, _) = classify_blocks(&trained.forest, &cpu_features, &cancel).unwrap();

            let features = GpuFeatures::new(&device, &queue).unwrap();
            let forest = GpuForest::new(&device, &queue, &trained.forest).unwrap();
            // The features stay on the GPU; only the labels come back.
            let tile = features.compute_to_buffer(&input, &set).unwrap();
            assert_eq!((tile.size, tile.channels as usize), (core.size, set.channels()));
            let prediction = forest.predict(&tile.buffer, tile.voxels, tile.channels).unwrap();
            let gpu_labels = forest.read_labels(&prediction).unwrap();

            // The same tile uploaded raw, in the bit depth of the scan, and normalised on the GPU.
            let raw = tile_input_raw(&volume, core, &set);
            let tile = features.compute_raw_to_buffer(&raw, window, &set).unwrap();
            assert_eq!((tile.size, tile.channels as usize), (core.size, set.channels()));
            let prediction = forest.predict(&tile.buffer, tile.voxels, tile.channels).unwrap();
            let raw_labels = forest.read_labels(&prediction).unwrap();
            let differ = raw_labels.iter().zip(&gpu_labels).filter(|(a, b)| a != b).count();
            assert_eq!(raw_labels.len(), gpu_labels.len());
            assert_eq!(differ, 0, "{neighbourhood:?} {core:?}: raw and float upload give different labels");

            assert_eq!(gpu_labels.len(), cpu_labels.data.len());
            let same = gpu_labels.iter().zip(&cpu_labels.data).filter(|(a, b)| a == b).count();
            let share = same as f64 / gpu_labels.len() as f64;
            let raw_same = raw_labels.iter().zip(&cpu_labels.data).filter(|(a, b)| a == b).count();
            let raw_share = raw_same as f64 / raw_labels.len() as f64;
            // Feature values differ by rounding (f32 on the GPU), so a voxel that sits exactly
            // on a threshold can fall on the other side. That must stay rare.
            assert!(share >= 0.995, "{neighbourhood:?} {core:?}: only {:.2} % of the labels agree", share * 100.0);
            assert!(raw_share >= 0.995, "{neighbourhood:?} {core:?}: raw path, only {:.2} % agree", raw_share * 100.0);
            // The classifier must have learned something: all three classes occur.
            assert!((1..=3).all(|l| cpu_labels.data.contains(&l) || core.origin == [0, 0, 0]));
            eprintln!("{neighbourhood:?} {core:?}: {:.3} % of {} labels agree", share * 100.0, gpu_labels.len());
        }
    }
}
