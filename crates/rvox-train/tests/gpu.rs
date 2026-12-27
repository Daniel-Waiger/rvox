//! The graphics path against the processor path, and the fallback. Skips without an adapter.

mod common;

use common::*;
use rvox_core::{CancelToken, VoxelBox};
use rvox_labels::DenseReader;
use rvox_train::{Compute, Predictor, SessionEvent, classify_volume};

fn share(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).filter(|(x, y)| x == y).count() as f64 / a.len() as f64
}

#[test]
fn gpu_and_cpu_give_the_same_classes() {
    let Some((device, queue)) = open_gpu(None) else {
        eprintln!("NOTE: no GPU adapter, skipping");
        return;
    };
    let mut s = trained();
    let c = s.classifier().unwrap().clone();
    let cancel = CancelToken::new();
    let gpu = Compute::gpu(&device, &queue);
    assert!(gpu.is_gpu() && gpu.describe().starts_with("GPU: "));
    assert_eq!(Compute::cpu().describe(), "CPU");
    let cpu = Predictor::new(&c, &Compute::cpu(), s.window()).unwrap();
    let mut on_gpu = Predictor::new(&c, &gpu, s.window()).unwrap();

    let region = VoxelBox::new([0, 0, 12], [SIDE, SIDE, 9]);
    let a = cpu.classify(s.volume(), region, &cancel).unwrap();
    let b = on_gpu.classify(s.volume(), region, &cancel).unwrap();
    assert!(b.used_gpu && !a.used_gpu);
    let same = share(&a.labels.data, &b.labels.data);
    eprintln!("GPU against CPU: {:.3} % of {} labels agree", same * 100.0, a.labels.data.len());
    assert!(same >= 0.995);
    let (ua, ub) = (a.uncertainty.unwrap(), b.uncertainty.unwrap());
    let close = ua.data.iter().zip(&ub.data).filter(|(x, y)| (*x - *y).abs() < 1e-3).count();
    assert!(close as f64 / ua.data.len() as f64 >= 0.99);

    // Small tiles: no seams.
    on_gpu.set_tile_limit(7);
    let tiled = on_gpu.classify(s.volume(), region, &cancel).unwrap();
    assert!(tiled.used_gpu);
    assert_eq!(tiled.labels, b.labels);
    assert_eq!(tiled.uncertainty.unwrap(), ub);

    // The whole volume into a file.
    on_gpu.set_tile_limit(16);
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("labels.rvseg");
    let run = classify_volume(&on_gpu, s.volume(), &out, &cancel, None).unwrap();
    assert!(run.used_gpu);
    let all = VoxelBox::of_dims(s.volume().dims());
    let file = DenseReader::<u8>::open(&out).unwrap().read_box(all).unwrap();
    let whole = on_gpu.classify(s.volume(), all, &cancel).unwrap();
    assert_eq!(file, whole.labels);

    // Through the session, twice with the kept predictor, then with a new classifier.
    let slice = VoxelBox::new([0, 0, 18], [SIDE, SIDE, 1]);
    for round in 0..3 {
        if round == 2 {
            s.train(Vec::new(), options());
            wait(&mut s);
        }
        s.predict(slice, &gpu);
        let events = wait(&mut s);
        let [SessionEvent::Predicted { prediction, .. }] = events.as_slice() else { panic!("{events:?}") };
        assert!(prediction.used_gpu && prediction.uncertainty.is_some());
    }
}

/// A 16-bit scan goes to the card in its own bit depth and gives the same classes.
#[test]
fn a_16_bit_scan() {
    let Some((device, queue)) = open_gpu(None) else {
        eprintln!("NOTE: no GPU adapter, skipping");
        return;
    };
    let s = trained();
    let c = s.classifier().unwrap();
    let cancel = CancelToken::new();
    let volume = rvox_core::phantom::cube_u16(SIDE);
    let region = VoxelBox::new([0, 0, 17], [SIDE, SIDE, 3]);
    let a = Predictor::new(c, &Compute::cpu(), s.window()).unwrap().classify(&volume, region, &cancel).unwrap();
    let p = Predictor::new(c, &Compute::gpu(&device, &queue), s.window()).unwrap();
    let b = p.classify(&volume, region, &cancel).unwrap();
    assert!(b.used_gpu);
    assert!(share(&a.labels.data, &b.labels.data) >= 0.995);
}

/// Devices that are too small: for the forest (the GPU part is not set up) and for one tile
/// (the call fails on the card). Both classify on the processor.
#[test]
fn a_device_that_is_too_small_falls_back() {
    let s = trained();
    let c = s.classifier().unwrap();
    let cancel = CancelToken::new();
    let region = VoxelBox::new([0, 0, 18], [SIDE, SIDE, 1]);
    let want = Predictor::new(c, &Compute::cpu(), s.window()).unwrap().classify(s.volume(), region, &cancel).unwrap();
    // 256 bytes hold no forest. The second size holds the forest, but not one voxel with
    // the halo of a wide feature.
    let forest_bytes = (c.forest.nodes.len() * 16).max(c.forest.leaf_probs.len() * 4) as u64;
    let mut wide = c.clone();
    wide.features.features[1].sigma_vox = 12.0;
    let wide_want =
        Predictor::new(&wide, &Compute::cpu(), s.window()).unwrap().classify(s.volume(), region, &cancel).unwrap();
    for (classifier, bytes, want) in [(c, 256, &want), (&wide, forest_bytes.next_multiple_of(256), &wide_want)] {
        let Some((device, queue)) = open_gpu(Some(bytes)) else {
            eprintln!("NOTE: no GPU adapter, skipping");
            return;
        };
        assert_eq!(device.limits().max_storage_buffer_binding_size, bytes);
        let p = Predictor::new(classifier, &Compute::gpu(&device, &queue), s.window()).unwrap();
        for _ in 0..2 {
            let got = p.classify(s.volume(), region, &cancel).unwrap();
            assert!(!got.used_gpu, "{bytes} bytes");
            assert_eq!(got.labels, want.labels);
        }
        // A run over the whole scan: the card gives its tiles back, the processor does them.
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("labels.rvseg");
        let run = classify_volume(&p, s.volume(), &out, &cancel, None).unwrap();
        assert!(run.complete && !run.used_gpu && run.cards == 0, "{bytes} bytes: {run:?}");
        assert_eq!(DenseReader::<u8>::open(&out).unwrap().read_box(region).unwrap(), want.labels);
    }
}
