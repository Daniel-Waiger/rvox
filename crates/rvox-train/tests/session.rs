//! Training and prediction through a session, and the whole-scan run.

mod common;

use common::*;
use rvox_core::{CancelToken, Error, FeatureKind, IntensityWindow, Neighbourhood, Progress, VoxelBox, phantom};
use rvox_labels::DenseReader;
use rvox_train::{Compute, Predictor, ScanSamples, SessionEvent, classify_volume, feature_set_um, features_key};

#[test]
fn painted_phantom_is_recognised() {
    let mut s = trained();
    let c = s.classifier().unwrap().clone();
    assert_eq!((c.name.as_str(), c.version, c.trained_voxel_um), ("", 0, 10.0));
    assert_eq!(c.training.datasets, ["scan_01"]);
    assert!(c.training.oob_accuracy.unwrap() > 0.9);

    let region = VoxelBox::new([0, 0, 18], [SIDE, SIDE, 1]);
    s.predict(region, &Compute::cpu());
    let events = wait(&mut s);
    let [SessionEvent::Predicted { region: got, prediction, first_only: false }] = events.as_slice() else { panic!("{events:?}") };
    assert_eq!(*got, region);
    assert!(!prediction.used_gpu);
    let unsure = prediction.uncertainty.as_ref().unwrap();
    assert!(unsure.data.iter().all(|u| (0.0..=1.0).contains(u)));
    let volume = s.volume();
    let right = (0..SIDE * SIDE)
        .filter(|&i| prediction.labels.data[i as usize] == class_of(volume.get(i % SIDE, i / SIDE, 18)) + 1)
        .count();
    let share = right as f64 / f64::from(SIDE * SIDE);
    eprintln!("slice 18: {:.2} % right", share * 100.0);
    assert!(share >= 0.97, "only {:.2} % of the slice is right", share * 100.0);
}

#[test]
fn the_report_counts_and_names() {
    let mut s = session();
    paint(&mut s, &[0, 1, 2]);
    let rows = s.samples(&CancelToken::new()).unwrap();
    let counts = s.labels().counts();
    s.train(Vec::new(), options());
    let events = wait(&mut s);
    let [SessionEvent::Trained(report)] = events.as_slice() else { panic!("{events:?}") };
    assert_eq!(report.samples_per_class, counts[..3]);
    assert_eq!(report.samples_per_class.iter().sum::<u64>() as usize, rows.len());
    assert_eq!(report.scans, ["scan_01"]);
    assert!(report.skipped_scans.is_empty());
    assert!(report.weakest_class.is_some_and(|k| k < 3));
    assert!(report.seconds >= 0.0);
}

#[test]
fn rows_of_a_second_scan_and_skipped_scans() {
    // The first scan has air only, the second gives specimen and dense.
    let mut second = session();
    paint(&mut second, &[1, 2]);
    let mut stored = second.samples(&CancelToken::new()).unwrap();
    stored.scan = "scan_02".into();

    let mut s = session();
    paint(&mut s, &[0]);
    s.train(Vec::new(), options());
    assert!(matches!(wait(&mut s).as_slice(), [SessionEvent::TrainFailed(m)] if m == "Paint at least two classes."));
    assert!(s.classifier().is_none());

    let other_key = ScanSamples { scan: "scan_03".into(), features_key: "other".into(), ..stored.clone() };
    let other_classes = ScanSamples { scan: "scan_04".into(), classes: 4, ..stored.clone() };
    let mut broken = ScanSamples { scan: "scan_05".into(), ..stored.clone() };
    broken.x.pop();
    // Stored rows of the session's own scan are not used.
    let own = ScanSamples { scan: "scan_01".into(), ..stored.clone() };
    s.train(vec![stored.clone(), other_key, other_classes, broken, own], options());
    let events = wait(&mut s);
    let [SessionEvent::Trained(report)] = events.as_slice() else { panic!("{events:?}") };
    assert_eq!(report.scans, ["scan_01", "scan_02"]);
    assert_eq!(report.skipped_scans, ["scan_03", "scan_04", "scan_05"]);
    let air = s.labels().counts()[0];
    assert_eq!(report.samples_per_class.iter().sum::<u64>(), air + stored.len() as u64);
    assert_eq!(s.classifier().unwrap().training.datasets, ["scan_01", "scan_02"]);
}

#[test]
fn nothing_painted_and_nothing_running() {
    let mut s = session();
    assert!(!s.is_busy());
    assert!(s.poll().is_empty());
    assert!(s.samples(&CancelToken::new()).unwrap().is_empty());
    s.train(Vec::new(), options());
    assert!(matches!(wait(&mut s).as_slice(), [SessionEvent::TrainFailed(m)] if m == "Paint at least two classes."));
    s.predict(VoxelBox::new([0, 0, 0], [4, 4, 1]), &Compute::cpu());
    assert!(matches!(wait(&mut s).as_slice(), [SessionEvent::PredictFailed(_)]));
    assert!(s.poll().is_empty());
}

#[test]
fn new_features_forget_the_classifier() {
    let mut s = trained();
    s.set_features(features());
    assert!(s.classifier().is_some(), "the same set changes nothing");
    let old = s.samples(&CancelToken::new()).unwrap();
    let mut set = features();
    set.features.pop();
    s.set_features(set);
    assert!(s.classifier().is_none());
    let new = s.samples(&CancelToken::new()).unwrap();
    assert_ne!(new.features_key, old.features_key);
    assert_eq!(new.x.len(), new.len() * 3);
}

#[test]
fn removing_a_class_erases_its_labels() {
    let mut s = trained();
    let counts = s.labels().counts();
    let mut list = classes();
    list[1].name = "inside".into();
    s.set_classes(list.clone());
    assert_eq!(s.labels().counts(), counts, "a rename keeps the labels");
    assert_eq!(s.classifier().unwrap().classes, list);

    list.remove(1);
    s.set_classes(list);
    let after = s.labels().counts();
    assert_eq!((after[0], after[1], after[2]), (counts[0], counts[2], 0));
    assert!(!s.labels().can_undo());
    assert!(s.classifier().is_none(), "the class numbers changed");
    let rows = s.samples(&CancelToken::new()).unwrap();
    assert_eq!((rows.classes, rows.len() as u64), (2, counts[0] + counts[2]));
}

#[test]
fn labels_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan_01.rvlbl");
    let mut s = session();
    paint(&mut s, &[0, 2]);
    s.save_labels(&path).unwrap();
    let mut t = session();
    t.load_labels(&path).unwrap();
    assert_eq!(t.labels().labelled(), s.labels().labelled());
    assert!(session_of(phantom::cube(24)).load_labels(&path).is_err(), "other size");
}

#[test]
fn a_newer_prediction_cancels_the_older_one() {
    let mut s = trained();
    let first = VoxelBox::of_dims(s.volume().dims());
    let second = VoxelBox::new([0, 0, 5], [SIDE, SIDE, 1]);
    s.predict(first, &Compute::cpu());
    s.predict(second, &Compute::cpu());
    let events = wait(&mut s);
    let [SessionEvent::Predicted { region, .. }] = events.as_slice() else { panic!("{events:?}") };
    assert_eq!(*region, second);
    // A region that reaches over the border is cut to the volume.
    s.predict(VoxelBox::new([30, 0, 0], [8, 2, 1]), &Compute::cpu());
    let events = wait(&mut s);
    let [SessionEvent::Predicted { region, prediction, first_only: false }] = events.as_slice() else { panic!("{events:?}") };
    assert_eq!((*region, prediction.labels.size), (VoxelBox::new([30, 0, 0], [2, 2, 1]), [2, 2, 1]));
}

#[test]
fn a_loaded_classifier_runs() {
    let c = trained().classifier().unwrap().clone();
    let mut s = session();
    s.set_classifier(c.clone());
    assert_eq!(s.classifier(), Some(&c));
    s.predict(VoxelBox::new([0, 0, 18], [SIDE, SIDE, 1]), &Compute::cpu());
    assert!(matches!(wait(&mut s).as_slice(), [SessionEvent::Predicted { .. }]));

    // A forest that does not fit the features is refused.
    let mut bad = c;
    bad.features.features.pop();
    assert!(matches!(Predictor::new(&bad, &Compute::cpu(), IntensityWindow::default()), Err(Error::Invalid(_))));
}

#[test]
fn small_tiles_give_the_same_classes() {
    let s = trained();
    let c = s.classifier().unwrap();
    let cancel = CancelToken::new();
    let region = VoxelBox::new([1, 2, 3], [29, 27, 25]);
    let mut p = Predictor::new(c, &Compute::cpu(), s.window()).unwrap();
    let whole = p.classify(s.volume(), region, &cancel).unwrap();
    p.set_tile_limit(7);
    let tiled = p.classify(s.volume(), region, &cancel).unwrap();
    assert_eq!(tiled.labels, whole.labels);
    assert_eq!(tiled.uncertainty, whole.uncertainty);
    assert!(p.classify(s.volume(), VoxelBox::new([30, 0, 0], [8, 1, 1]), &cancel).is_err());
}

#[test]
fn the_volume_run_writes_what_classify_gives() {
    let s = trained();
    let mut p = Predictor::new(s.classifier().unwrap(), &Compute::cpu(), s.window()).unwrap();
    let cancel = CancelToken::new();
    let all = VoxelBox::of_dims(s.volume().dims());
    let want = p.classify(s.volume(), all, &cancel).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("labels.rvseg");
    p.set_tile_limit(16);
    let progress = Progress::new(0);
    let run = classify_volume(&p, s.volume(), &out, &cancel, Some(&progress)).unwrap();
    assert_eq!((run.tiles, run.used_gpu), (8, false));
    assert_eq!((progress.done(), progress.total()), (8, 8));
    let mut reader = DenseReader::<u8>::open(&out).unwrap();
    assert_eq!(reader.read_box(all).unwrap(), want.labels);
}

#[test]
fn a_cancelled_run_leaves_no_file() {
    let s = trained();
    let mut p = Predictor::new(s.classifier().unwrap(), &Compute::cpu(), s.window()).unwrap();
    p.set_tile_limit(4);
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("labels.rvseg");

    // Cancelled after the first of 512 tiles.
    let cancel = CancelToken::new();
    let progress = Progress::new(0);
    let done = std::thread::scope(|scope| {
        let volume = s.volume();
        let run = scope.spawn(|| classify_volume(&p, volume, &out, &cancel, Some(&progress)));
        while progress.done() == 0 && !run.is_finished() {
            std::thread::yield_now();
        }
        cancel.cancel();
        run.join().unwrap()
    });
    assert!(matches!(done, Err(Error::Cancelled)), "{done:?}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    assert!(progress.done() < progress.total());
}

#[test]
fn samples_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan_01.samples.json");
    let mut s = session();
    paint(&mut s, &[0, 1, 2]);
    let rows = s.samples(&CancelToken::new()).unwrap();
    rows.save(&path).unwrap();
    assert_eq!(ScanSamples::load(&path).unwrap(), rows);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

    let empty = ScanSamples { x: Vec::new(), y: Vec::new(), ..rows.clone() };
    assert!(empty.is_empty());
    empty.save(&path).unwrap();
    assert_eq!(ScanSamples::load(&path).unwrap(), empty);

    // Refused when saving.
    let mut bad = rows.clone();
    bad.x[0] = f32::NAN;
    assert!(bad.save(&path).is_err());
    let mut bad = rows.clone();
    bad.x.pop();
    assert!(bad.save(&path).is_err());

    // Refused when loading.
    let file = |format: u32, features: u32, x: &str, y: &str| {
        let text = format!(
            r#"{{"format":{format},"scan":"a","features_key":"k","classes":2,"features":{features},"x":{x},"y":{y}}}"#
        );
        std::fs::write(&path, text).unwrap();
        ScanSamples::load(&path)
    };
    assert_eq!(file(1, 2, "[1,2,3,4]", "[0,1]").unwrap().len(), 2);
    assert!(file(2, 2, "[1,2,3,4]", "[0,1]").is_err(), "format");
    assert!(file(1, 3, "[1,2,3,4]", "[0,1]").is_err(), "lengths");
    assert!(file(1, 2, "[1,2,3,4]", "[0,2]").is_err(), "class");
    assert!(file(1, 2, "[1,2,3,1e39]", "[0,1]").is_err(), "not finite");
    assert!(file(1, 2, "[1,2,3,null]", "[0,1]").is_err(), "null");
    std::fs::write(&path, "not json").unwrap();
    assert!(ScanSamples::load(&path).is_err());
    assert!(ScanSamples::load(&dir.path().join("missing")).is_err());
}

#[test]
fn keys_and_scales() {
    let set = features();
    // The key is in physical size: the same scales in micrometres give the same key for
    // scans with different voxel sizes.
    let coarse = rvox_core::FeatureSet {
        version: 0,
        neighbourhood: set.neighbourhood,
        features: set.features.iter().map(|f| rvox_core::FeatureSpec { kind: f.kind, sigma_vox: f.sigma_vox / 2.0 }).collect(),
    };
    assert_eq!(features_key(&set, 2.5), features_key(&coarse, 5.0));
    assert_ne!(features_key(&set, 2.5), features_key(&set, 5.0));
    let mut other = set.clone();
    other.neighbourhood = Neighbourhood::Slice2D;
    assert_ne!(features_key(&set, 2.5), features_key(&other, 2.5));
    let mut other = set.clone();
    other.features[1].sigma_vox = 1.5;
    assert_ne!(features_key(&set, 2.5), features_key(&other, 2.5));
    let mut other = set.clone();
    other.features[1].kind = FeatureKind::HessianEigenvalues;
    assert_ne!(features_key(&set, 2.5), features_key(&other, 2.5));
    // Rounding noise does not change the key.
    let mut other = set.clone();
    other.features[0].sigma_vox *= 1.000_001;
    assert_eq!(features_key(&set, 2.5), features_key(&other, 2.5));

    // 25 um at 2.5 um voxels are 10 voxels; small scales become 0.3 and are merged.
    let k = FeatureKind::Smoothed;
    let got = feature_set_um(
        &[(k, 25.0), (k, 0.1), (k, 0.5), (FeatureKind::GradientMagnitude, 0.0), (k, f64::NAN), (k, -1.0)],
        2.5,
        Neighbourhood::Slice2D,
    );
    assert_eq!(got.neighbourhood, Neighbourhood::Slice2D);
    let pairs: Vec<(FeatureKind, f32)> = got.features.iter().map(|f| (f.kind, f.sigma_vox)).collect();
    assert_eq!(pairs, [(k, 10.0), (k, 0.3), (FeatureKind::GradientMagnitude, 0.3)]);
    assert!(feature_set_um(&[(k, 25.0)], 0.0, Neighbourhood::Volume3D).features.is_empty());
}

#[test]
fn only_the_voxels_of_a_mask_train_and_get_a_class() {
    let mut s = trained();
    let dims = s.volume().dims();
    let all = s.samples(&CancelToken::new()).unwrap();
    assert_eq!((s.labels_outside(), all.len() as u64), (0, s.labels().counts().iter().sum::<u64>()));

    // The half with the smaller x.
    let mut mask = rvox_core::BitMask::new(dims);
    for z in 0..dims.z {
        for y in 0..dims.y {
            mask.set_run(y, z, 0, dims.x / 2);
        }
    }
    let mask = std::sync::Arc::new(mask);
    s.set_inside(Some(mask.clone())).unwrap();
    assert!(s.classifier().is_some(), "the classifier stays");
    let outside = s.labels().labelled().iter().filter(|(p, _)| p[0] >= dims.x / 2).count() as u64;
    assert!(outside > 0);
    assert_eq!(s.labels_outside(), outside);
    let inside = s.samples(&CancelToken::new()).unwrap();
    assert_eq!(inside.len() as u64 + outside, all.len() as u64, "painted voxels stay but do not train");

    let slice = VoxelBox::new([0, 0, dims.z / 2], [dims.x, dims.y, 1]);
    s.predict(slice, &Compute::cpu());
    let cut = wait(&mut s);
    let [SessionEvent::Predicted { prediction: cut, .. }] = cut.as_slice() else { panic!("{cut:?}") };
    s.set_inside(None).unwrap();
    s.predict(slice, &Compute::cpu());
    let free = wait(&mut s);
    let [SessionEvent::Predicted { prediction: free, .. }] = free.as_slice() else { panic!("{free:?}") };
    for (i, (&c, &f)) in cut.labels.data.iter().zip(&free.labels.data).enumerate() {
        assert_eq!(c, if (i as u32 % dims.x) < dims.x / 2 { f } else { 0 });
    }
    assert!(s.set_inside(Some(std::sync::Arc::new(rvox_core::BitMask::new(rvox_core::Dims::new(1, 1, 1))))).is_err());
}
