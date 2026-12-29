//! The honest checks of a session: held-out strokes and the painted voxels of another scan.

mod common;

use common::*;
use rvox_core::CancelToken;
use rvox_core::{NeighbourUse, Neighbours};
use rvox_train::{CheckKind, CheckReport, Compute, LoadScan, OtherScan, Retrain, ScanCheck, ScanSamples, Session, SessionEvent};
use std::path::Path;

fn checked(s: &mut Session) -> CheckReport {
    let events = wait(s);
    for e in events {
        if let SessionEvent::Checked(report) = e {
            return *report;
        }
    }
    panic!("no check report");
}

fn failed(s: &mut Session) -> String {
    let events = wait(s);
    let [SessionEvent::CheckFailed(text)] = events.as_slice() else { panic!("{events:?}") };
    text.clone()
}

/// The rows and the label file of a painted second scan.
fn second_scan(folder: &Path, name: &str) -> (ScanSamples, std::path::PathBuf) {
    let mut s = session();
    paint(&mut s, &[0, 1, 2]);
    let mut rows = s.samples(&CancelToken::new()).unwrap();
    rows.scan = name.into();
    let labels = folder.join(format!("{name}.rvlbl"));
    s.save_labels(&labels).unwrap();
    (rows, labels)
}

#[test]
fn held_out_strokes_test_every_stroke_once() {
    let mut s = session();
    paint(&mut s, &[0, 1, 2]);
    let painted: u64 = s.labels().counts().iter().sum();
    s.check_strokes(Vec::new(), Vec::new(), options(), &Compute::cpu());
    assert!(s.is_checking());
    // "Live update" off stops training, not a check.
    s.cancel();
    let report = checked(&mut s);
    assert_eq!(report.kind, CheckKind::Strokes);
    let score = &report.score;
    assert_eq!(score.folds, 5);
    assert_eq!(score.confusion.total(), painted, "every painted voxel was tested once");
    assert!(score.untested.is_empty());
    // Air and specimen voxels lie apart; the small dense shapes are one stroke each.
    assert!(score.strokes[0] > 100 && score.strokes[1] > 100 && (2..10).contains(&score.strokes[2]), "{:?}", score.strokes);
    let accuracy = score.confusion.accuracy().unwrap();
    assert!(accuracy > 0.9, "{accuracy} {:?}", score.confusion);
    // The check trains forests of its own: the session has none.
    assert!(s.classifier().is_none());
}

#[test]
fn one_stroke_per_class_cannot_be_tested() {
    let mut s = session();
    s.labels_mut().paint_ball([2.0, 2.0, 2.0], 2.0, 1);
    s.labels_mut().paint_ball([16.0, 16.0, 16.0], 2.0, 2);
    s.check_strokes(Vec::new(), Vec::new(), options(), &Compute::cpu());
    assert!(failed(&mut s).contains("two or more separate strokes"));

    // With a second stroke of one class, that class is tested and the other is named.
    s.labels_mut().paint_ball([29.0, 29.0, 2.0], 2.0, 1);
    s.check_strokes(Vec::new(), Vec::new(), options(), &Compute::cpu());
    let report = checked(&mut s);
    assert_eq!(report.score.untested, [1]);
    assert_eq!(report.score.confusion.tested(1), 0);
    assert_eq!(report.score.strokes, [2, 0, 0]);
    assert_eq!(report.score.folds, 2);
}

#[test]
fn another_scan_is_scored_with_the_classifier_as_it_is() {
    let folder = tempfile::tempdir().unwrap();
    let (rows, labels) = second_scan(folder.path(), "scan_02");
    let total = rows.len() as u64;
    let mut s = trained();
    s.score_scan(ScanCheck { target: rows.clone(), labels, retrain: None, scan: None }, options(), &Compute::cpu());
    let report = checked(&mut s);
    assert_eq!(report.kind, CheckKind::Scan { id: "scan_02".into(), trained_again_on: None, rows_are_old: false });
    assert_eq!(report.score.confusion.total(), total);
    assert!(report.score.strokes.iter().all(|&n| n >= 2), "{:?}", report.score.strokes);
    assert!(report.score.confusion.accuracy().unwrap() > 0.9);

    // Without the label file the strokes are not known, and the rows cannot be compared.
    s.score_scan(ScanCheck { target: rows.clone(), labels: folder.path().join("none.rvlbl"), retrain: None, scan: None }, options(), &Compute::cpu());
    let report = checked(&mut s);
    assert!(report.score.strokes.is_empty());

    // Rows of other features are refused.
    let other = ScanSamples { features_key: "other".into(), ..rows };
    s.score_scan(ScanCheck { target: other, labels: folder.path().join("none.rvlbl"), retrain: None, scan: None }, options(), &Compute::cpu());
    assert!(failed(&mut s).contains("other features or classes"));
}

#[test]
fn a_scan_that_trained_the_classifier_is_left_out_first() {
    let folder = tempfile::tempdir().unwrap();
    let (rows, labels) = second_scan(folder.path(), "scan_02");
    let (third, _) = second_scan(folder.path(), "scan_03");
    let mut s = trained();
    let retrain = Retrain { own: true, others: vec![rows.clone(), third], scans: Vec::new() };
    s.score_scan(ScanCheck { target: rows.clone(), labels: labels.clone(), retrain: Some(retrain), scan: None }, options(), &Compute::cpu());
    let report = checked(&mut s);
    let CheckKind::Scan { trained_again_on, .. } = &report.kind else { panic!("{:?}", report.kind) };
    // The scored scan is not among them, although its rows were given.
    assert_eq!(trained_again_on.as_deref(), Some(&["scan_01".to_string(), "scan_03".to_string()][..]));

    let retrain = Retrain { own: false, others: vec![rows.clone()], scans: Vec::new() };
    s.score_scan(ScanCheck { target: rows, labels, retrain: Some(retrain), scan: None }, options(), &Compute::cpu());
    assert!(failed(&mut s).contains("trained on this scan only"));
}

#[test]
fn other_features_drop_a_running_check() {
    let mut s = trained();
    s.check_strokes(Vec::new(), Vec::new(), options(), &Compute::cpu());
    let mut set = features();
    set.features.truncate(2);
    s.set_features(set);
    assert!(!s.is_checking());
    assert!(wait(&mut s).is_empty());
}

/// With "Smooth the result" both scores classify as a prediction does, with the neighbours.
#[test]
fn a_smoothed_classifier_is_scored_smoothed() {
    let folder = tempfile::tempdir().unwrap();
    let (rows, labels) = second_scan(folder.path(), "scan_02");
    let total = rows.len() as u64;
    let smooth = Neighbours { mode: NeighbourUse::Smooth, radius: 1 };
    let mut s = trained();
    s.set_neighbours(smooth);
    assert_eq!(s.classifier().unwrap().neighbours, smooth, "the trees stay, the setting changes");
    s.check_strokes(Vec::new(), Vec::new(), options(), &Compute::cpu());
    let report = checked(&mut s);
    assert_eq!(report.neighbours.smoothing(), 1);
    let painted: u64 = s.labels().counts().iter().sum();
    assert_eq!(report.score.confusion.total(), painted);

    let volume = s.volume().clone();
    let load: LoadScan = std::sync::Arc::new(move |_| Ok((volume.clone(), None)));
    let scan = OtherScan { scan: rows.scan.clone(), labels: labels.clone(), key: String::new(), load };
    s.score_scan(ScanCheck { target: rows.clone(), labels: labels.clone(), retrain: None, scan: Some(scan) }, options(), &Compute::cpu());
    let report = checked(&mut s);
    assert_eq!((report.neighbours.smoothing(), report.score.confusion.total()), (1, total));
    assert!(report.score.confusion.accuracy().unwrap() > 0.9, "{:?}", report.score.confusion);
    // Without a way to load the scan there is no smoothed score, and no plain one in its place.
    s.score_scan(ScanCheck { target: rows, labels, retrain: None, scan: None }, options(), &Compute::cpu());
    assert!(failed(&mut s).contains("Use the neighbours"));
}
