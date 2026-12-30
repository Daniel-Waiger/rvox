//! Does the second pass help? A scan where only the neighbourhood tells two classes apart, and
//! the honest scores of the program on it. Run with `--nocapture` to see the table.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{ClassDef, Dims, FeatureKind, FeatureSet, IntensityWindow, NeighbourUse, Neighbours, Volume, VoxelBox};
use rvox_render::{BackendPref, GpuContext};
use rvox_train::{Compute, Confusion, Session, SessionEvent, feature_set_um};
use std::time::Duration;

fn compute() -> Compute {
    match GpuContext::new_headless(BackendPref::Auto) {
        Ok(g) => Compute::gpu(&g.device, &g.queue),
        Err(_) => Compute::cpu(),
    }
}

fn wait(s: &mut Session) -> SessionEvent {
    loop {
        if let Some(e) = s.poll().into_iter().next() {
            return e;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn session(volume: &Volume, names: &[&str], features: FeatureSet, painted: &[([u32; 3], u8)]) -> Session {
    let classes = names.iter().map(|n| ClassDef { name: (*n).into(), color: [0; 3] }).collect();
    let mut s = Session::new("scan", volume.clone(), classes, features, IntensityWindow::default());
    for class in 0..names.len() as u8 {
        let at: Vec<[u32; 3]> = painted.iter().filter(|p| p.1 == class).map(|p| p.0).collect();
        s.labels_mut().paint_voxels(&at, class + 1);
    }
    s
}

fn set(mode: NeighbourUse) -> Neighbours {
    Neighbours { mode, radius: 1 }
}

/// Share of the voxels of the classes `of` that got their class, over the box `region`.
fn score(s: &mut Session, compute: &Compute, region: VoxelBox, truth: &[u8], classes: usize) -> Confusion {
    s.predict(region, compute);
    let SessionEvent::Predicted { prediction, first_only: false, .. } = wait(s) else { panic!("no prediction") };
    let dims = s.volume().dims();
    let mut c = Confusion::new(classes);
    let [sx, sy, _] = region.size;
    for (i, &label) in prediction.labels.data.iter().enumerate() {
        let i = i as u32;
        let p = [region.origin[0] + i % sx, region.origin[1] + i / sx % sy, region.origin[2] + i / (sx * sy)];
        c.add(usize::from(truth[dims.index(p[0], p[1], p[2])]), usize::from(label) - 1);
    }
    c
}

/// Off, Smooth, Second pass and Both on one scan: the scores on held-out voxels.
fn table(name: &str, volume: &Volume, names: &[&str], features: FeatureSet, painted: &[([u32; 3], u8)], region: VoxelBox, truth: &[u8]) -> [Confusion; 4] {
    let compute = compute();
    let mut s = session(volume, names, features, painted);
    s.train(Vec::new(), Default::default());
    let SessionEvent::Trained(first) = wait(&mut s) else { panic!("not trained") };
    s.set_neighbours(set(NeighbourUse::SecondPass));
    s.train_second(Vec::new(), Default::default(), &compute);
    let second = match wait(&mut s) {
        SessionEvent::SecondTrained(r) => r,
        e => panic!("{e:?}"),
    };
    println!("{name}: {} painted voxels, first pass {:.2} s, second pass {:.2} s, held-out strokes {:?}", painted.len(), first.seconds, second.seconds, second.held_out_accuracy);
    [NeighbourUse::Off, NeighbourUse::Smooth, NeighbourUse::SecondPass, NeighbourUse::Both].map(|mode| {
        s.set_neighbours(set(mode));
        let c = score(&mut s, &compute, region, truth, names.len());
        let recall: Vec<String> = (0..names.len()).map(|k| format!("{} {:.1} %", names[k], 100.0 * c.recall(k).unwrap_or(0.0))).collect();
        println!("  {mode:?}: {:.1} % of all voxels; {}", 100.0 * c.accuracy().unwrap(), recall.join(", "));
        c
    })
}

/// The start features of the program.
fn start_features() -> FeatureSet {
    use FeatureKind::*;
    feature_set_um(&[(Smoothed, 1.0), (Smoothed, 2.0), (GradientMagnitude, 1.0), (LaplacianOfGaussian, 2.0)], 1.0, Default::default())
}

/// Right answers among the voxels of the two shells.
fn shells_right(c: &Confusion) -> f32 {
    (c.get(0, 0) + c.get(1, 1)) as f32 / (c.tested(0) + c.tested(1)) as f32
}

#[test]
fn the_second_pass_tells_apart_what_only_the_neighbourhood_can() {
    let d = Dims::new(240, 240, 80);
    let (volume, truth) = synthetic::shells(d, 20, 0);
    let painted = synthetic::strokes(d, &|x, y, z| truth[d.index(x, y, z)]);
    // The back part of the scan: nothing there is painted.
    let held_out = VoxelBox::new([0, 120, 0], [240, 120, 80]);
    let [off, smooth, second, both] = table("shells", &volume, &synthetic::SHELL_CLASSES, start_features(), &painted, held_out, &truth);
    let right = [&off, &smooth, &second, &both].map(shells_right);
    println!("  shells right: {right:?}");
    // The two shells look the same: without the neighbours it is a guess.
    assert!(right[0] < 0.65 && right[1] < 0.65, "{right:?}");
    assert!(right[2] > 0.97 && right[3] > 0.97, "{right:?}");
    assert!(second.accuracy() > off.accuracy() && both.accuracy() > smooth.accuracy());
    // A user who knows that the difference is 10 voxels away can tick larger features instead.
    let mut large = start_features();
    large.features.extend([4.0, 8.0].map(|sigma_vox| rvox_core::FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox }));
    let t = table("shells, image features up to 8 voxels", &volume, &synthetic::SHELL_CLASSES, large, &painted, held_out, &truth);
    println!("  shells right: {:?}", t.each_ref().map(shells_right));
}

/// Where the neighbourhood says nothing that the grey value does not: three materials of three
/// grey values with much noise. The second pass takes out speckle, as the smoothing does, and is
/// no better than the smoothing, which costs less.
#[test]
fn the_second_pass_is_not_better_than_smoothing_where_the_grey_value_decides() {
    let d = Dims::new(160, 160, 80);
    let volume = synthetic::scan(d, 130, false);
    let truth: Vec<u8> = (0..d.voxels() as u32).map(|i| synthetic::true_class(d, i % d.x, i / d.x % d.y, i / (d.x * d.y))).collect();
    let painted = synthetic::strokes(d, &|x, y, z| synthetic::true_class(d, x, y, z));
    let held_out = VoxelBox::new([0, 80, 0], [160, 80, 80]);
    let [off, smooth, second, both] = table("three grey values", &volume, &["Background", "Specimen", "Particle"], start_features(), &painted, held_out, &truth);
    let a = [&off, &smooth, &second, &both].map(|c| c.accuracy().unwrap());
    assert!(a[2] > a[0] - 0.01, "it does no harm here: {a:?}");
    assert!(a[2] < a[1].max(a[0]) + 0.02, "and hardly any good: {a:?}");
}

/// The scores of the program use the whole chain: with a second pass the held-out strokes of the
/// two shells are told apart, without it they are not. The rows of another scan of the project
/// train the second pass too, also with another voxel size.
#[test]
fn the_checks_and_other_scans_use_both_passes() {
    let compute = compute();
    let d = Dims::new(240, 240, 80);
    let (volume, truth) = synthetic::shells(d, 20, 0);
    let painted = synthetic::strokes(d, &|x, y, z| truth[d.index(x, y, z)]);
    let options = rvox_forest::TrainOptions { trees: 40, ..Default::default() };
    let mut s = session(&volume, &synthetic::SHELL_CLASSES, start_features(), &painted);
    let checked = |s: &mut Session| match wait(s) {
        SessionEvent::Checked(r) => r,
        e => panic!("{e:?}"),
    };
    s.check_strokes(Vec::new(), Vec::new(), options.clone(), &compute);
    let off = checked(&mut s);
    s.set_neighbours(set(NeighbourUse::SecondPass));
    s.check_strokes(Vec::new(), Vec::new(), options.clone(), &compute);
    let second = checked(&mut s);
    let right = [&off.score.confusion, &second.score.confusion].map(shells_right);
    println!("held-out strokes, shells right: {right:?}");
    assert!(second.neighbours.second_pass() && !off.neighbours.second_pass());
    assert!(right[0] < 0.65 && right[1] > 0.9, "{right:?}");

    // Another scan of the project: the same data. A new session has no strokes of its own but for
    // a few, and trains on both.
    let dir = tempfile::tempdir().unwrap();
    let labels = dir.path().join("scan.rvlbl");
    s.save_labels(&labels).unwrap();
    let rows = s.samples(&rvox_core::CancelToken::new()).unwrap();
    let loads = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let (stored, count) = (volume.clone(), loads.clone());
    let load: rvox_train::LoadScan = std::sync::Arc::new(move |_| {
        count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok((stored.clone(), None))
    });
    let other = rvox_train::OtherScan { scan: "scan".into(), labels: labels.clone(), key: "1".into(), load };
    let few: Vec<_> = painted.iter().copied().filter(|p| p.0[0] < 60 && p.0[2] < 30).collect();
    let mut t = session(&volume, &synthetic::SHELL_CLASSES, start_features(), &few);
    t.set_scan("second");
    t.set_neighbours(set(NeighbourUse::SecondPass));
    t.train(vec![rows.clone()], options.clone());
    assert!(matches!(wait(&mut t), SessionEvent::Trained(_)));
    assert!(t.second_missing(), "the first pass alone");
    assert!(!t.classifier().unwrap().neighbours.second_pass(), "and the classifier says so");
    t.train_second(vec![other.clone()], options.clone(), &compute);
    let SessionEvent::SecondTrained(report) = wait(&mut t) else { panic!("not trained") };
    assert!(report.skipped_scans.is_empty() && !t.second_missing(), "{report:?}");
    let c = t.classifier().unwrap();
    assert_eq!(c.second.as_ref().unwrap().datasets, ["second", "scan"]);
    assert_eq!(loads.load(std::sync::atomic::Ordering::Relaxed), 1);
    // Score on that scan. It trained the classifier, so one is trained again without it.
    let retrain = rvox_train::Retrain { own: true, others: Vec::new(), scans: vec![other.clone()] };
    t.score_scan(rvox_train::ScanCheck { target: rows.clone(), labels: labels.clone(), retrain: Some(retrain), scan: Some(other.clone()) }, options.clone(), &compute);
    let again = checked(&mut t);
    assert!(again.neighbours.second_pass() && again.score.confusion.total() == rows.len() as u64);
    // A scan that cannot be loaded is named; the second pass is trained on the others.
    let lost = rvox_train::OtherScan { load: std::sync::Arc::new(|_| Err(rvox_core::Error::other("gone"))), key: "2".into(), ..other };
    t.train_second(vec![lost], options, &compute);
    let SessionEvent::SecondTrained(report) = wait(&mut t) else { panic!("not trained") };
    assert_eq!(report.skipped_scans.len(), 1, "{report:?}");

    // The setting can be changed without a training: the second pass stays there.
    t.set_neighbours(set(NeighbourUse::Off));
    assert!(t.classifier().unwrap().second_in_use().is_none());
    t.set_neighbours(set(NeighbourUse::Both));
    assert!(t.classifier().unwrap().second_in_use().is_some() && !t.second_missing());
    // A new training of the first pass makes the second one old.
    t.train(vec![rows], Default::default());
    assert!(matches!(wait(&mut t), SessionEvent::Trained(_)) && t.second_missing());
}
