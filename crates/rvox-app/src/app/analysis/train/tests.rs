//! The training screen without a window: brush to labels, labels to training and prediction,
//! and what is written to the project.

use super::*;
use rvox_core::{NeighbourUse, phantom};
use rvox_measure::SlicePoint;
use rvox_proc::Axis;
use std::path::Path;

/// The XY slice through the middle of the 32-voxel phantom.
const MIDDLE: SliceRef = SliceRef { axis: Axis::Z, index: 16 };

fn screen(target: Option<Target>) -> Screen {
    let mut s = Screen::default();
    s.open(phantom::cube(32), IntensityWindow { lo: 0.0, hi: 1.0 }, None, target);
    s.classifier_ui.brush_radius = 1.5;
    s
}

fn target(folder: &Path, scan: &str) -> Target {
    let labels = folder.join("labels").join(format!("{scan}.rvlbl"));
    Target { scan: scan.into(), samples: labels.with_extension("samples.json"), labels }
}

fn stroke(s: &mut Screen, class: usize, slice: SliceRef, from: [f32; 2], to: [f32; 2]) {
    s.classifier_ui.active = class;
    let p = |[u, v]: [f32; 2]| SlicePoint::new(u, v);
    // As the viewer reports it: points in small steps.
    let steps: Vec<SlicePoint> = (1..=8).map(|k| p([0, 1].map(|a| from[a] + (to[a] - from[a]) * k as f32 / 8.0))).collect();
    s.brush_events(&[BrushEvent::Begin(p(from)), BrushEvent::Move(steps), BrushEvent::End], slice);
}

/// One stroke in the dense ball, one on the specimen, one in the air.
fn three_strokes(s: &mut Screen) {
    stroke(s, 0, MIDDLE, [22.0, 16.0], [25.0, 16.0]);
    stroke(s, 1, MIDDLE, [12.0, 9.0], [19.0, 9.0]);
    stroke(s, 2, MIDDLE, [1.5, 2.0], [8.0, 2.0]);
}

fn wait(s: &mut Screen, done: impl Fn(&Screen) -> bool) {
    let start = Instant::now();
    while !done(s) {
        s.receive();
        assert!(start.elapsed() < Duration::from_secs(120), "timed out: {:?}", s.message);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn strokes_on_an_xz_slice_reach_the_right_voxels() {
    let mut s = screen(None);
    let slice = SliceRef { axis: Axis::Y, index: 5 };
    stroke(&mut s, 1, slice, [10.0, 20.0], [14.0, 20.0]);
    let labels = s.session.as_ref().unwrap().labels();
    // u is x, v is z, the slice is y.
    assert_eq!(labels.get(12, 5, 20), 2);
    assert_eq!(labels.get(12, 20, 5), 0);
    assert!(labels.labelled().iter().all(|(p, _)| p[1] == 5));
    assert!(s.labels_dirty && s.stroke.is_none());
    // One stroke is one undo step.
    s.classifier_action(ClassifierAction::Undo);
    assert!(s.session.as_ref().unwrap().labels().is_empty());
    s.classifier_action(ClassifierAction::Redo);
    assert_eq!(s.session.as_ref().unwrap().labels().get(12, 5, 20), 2);
    // The eraser takes it away again.
    s.classifier_ui.tool = BrushTool::Eraser;
    stroke(&mut s, 1, slice, [10.0, 20.0], [14.0, 20.0]);
    assert!(s.session.as_ref().unwrap().labels().is_empty());
}

#[test]
fn interrupting_an_active_stroke_keeps_an_undoable_edit() {
    let mut s = screen(None);
    s.paint_on = true;
    s.brush_events(&[BrushEvent::Begin(SlicePoint::new(10.0, 12.0))], MIDDLE);
    assert!(s.stroke.is_some());
    assert!(!s.labels_dirty);

    s.finish_stroke();
    assert!(s.stroke.is_none() && s.labels_dirty && s.paint_on);
    assert_ne!(s.session.as_ref().unwrap().labels().get(10, 12, MIDDLE.index), 0);
    s.classifier_action(ClassifierAction::Undo);
    assert!(s.session.as_ref().unwrap().labels().is_empty());
}

#[test]
fn three_strokes_train_and_the_slice_is_predicted() {
    let mut s = screen(None);
    s.set_live(true);
    stroke(&mut s, 0, MIDDLE, [22.0, 16.0], [25.0, 16.0]);
    s.train_if_due();
    wait(&mut s, |s| s.training.is_none());
    assert_eq!(s.message.as_deref(), Some("Paint at least two classes."));
    stroke(&mut s, 1, MIDDLE, [12.0, 9.0], [19.0, 9.0]);
    stroke(&mut s, 2, MIDDLE, [1.5, 2.0], [8.0, 2.0]);
    s.train_if_due();
    wait(&mut s, |s| s.training.is_none());
    assert_eq!(s.message, None);
    s.predict_next(vec![MIDDLE], Compute::cpu);
    wait(&mut s, |s| s.predicting.is_none());
    let stored = s.panes[2].stored.as_ref().expect("a prediction of the XY plane");
    let at = |x: usize, y: usize| stored.prediction.labels.data[y * 32 + x];
    assert_eq!((at(23, 16), at(12, 20), at(30, 30)), (1, 2, 3), "ball, specimen, air");
    let view = s.training_view("CPU".into(), false, 0, Vec::new());
    assert!(view.trained && view.voxels > 30 && view.scans == 1 && view.oob_accuracy.is_some());
    assert!(view.slice_ms.is_some());
    // Nothing is asked for twice.
    s.predict_next(vec![MIDDLE], Compute::cpu);
    assert!(s.predicting.is_none());
    // Other features: the classifier and its pictures are gone, live update trains again.
    s.features_ui.on[0][2] = true;
    s.set_features();
    assert!(s.panes[2].stored.is_none() && s.session.as_ref().unwrap().classifier().is_none());
    s.train_if_due();
    assert!(s.training.is_some());
    s.cancel_training();
    assert!(!s.session.as_ref().unwrap().is_busy());
}

#[test]
fn work_is_saved_to_the_project_and_read_back() {
    let folder = tempfile::tempdir().unwrap();
    let a = target(folder.path(), "scan_a");
    let mut s = screen(Some(a.clone()));
    three_strokes(&mut s);
    let painted = s.session.as_ref().unwrap().labels().labelled();
    assert_eq!(s.save(), Ok(true));
    assert!(s.worker.finish().is_empty());
    let rows = ScanSamples::load(&a.samples).unwrap();
    assert_eq!((rows.scan.as_str(), rows.classes, rows.len()), ("scan_a", 3, painted.len()));
    assert_eq!(s.save(), Ok(false), "nothing new");

    // Another scan of the project without labels starts empty, and the first one comes back.
    s.retarget(Some(target(folder.path(), "scan_b")));
    assert!(s.session.as_ref().unwrap().labels().is_empty());
    let again = screen(Some(a));
    assert_eq!(again.session.as_ref().unwrap().labels().labelled(), painted);
    assert!(!again.labels_dirty && !again.read_only);
}

#[test]
fn a_failed_class_list_write_is_retried_after_labels_are_saved() {
    let folder = tempfile::tempdir().unwrap();
    let t = target(folder.path(), "scan_a");
    let mut s = screen(Some(t.clone()));
    let classes_path = files::classes_path(&t.labels);
    std::fs::create_dir_all(&classes_path).unwrap();
    three_strokes(&mut s);

    let error = s.save().unwrap_err();
    assert!(error.contains("class names"));
    assert!(t.labels.is_file());
    assert!(!s.labels_dirty && s.classes_dirty && s.samples_dirty);
    assert!(!s.worker.is_saving());

    std::fs::remove_dir(&classes_path).unwrap();
    assert_eq!(s.save(), Ok(false));
    assert!(!s.labels_dirty && !s.classes_dirty && !s.samples_dirty);
    assert!(s.worker.finish().is_empty());
    assert_eq!(files::read_classes(&classes_path).unwrap().unwrap().as_slice(), s.session.as_ref().unwrap().classes());
    assert!(t.samples.is_file());
}

#[test]
fn labels_of_another_size_are_never_written_over() {
    let folder = tempfile::tempdir().unwrap();
    let t = target(folder.path(), "scan_a");
    std::fs::create_dir_all(t.labels.parent().unwrap()).unwrap();
    let mut other = rvox_labels::LabelVolume::new(rvox_core::Dims::new(8, 8, 8));
    other.paint_voxels(&[[1, 2, 3]], 1);
    other.save(&t.labels).unwrap();
    let before = std::fs::read(&t.labels).unwrap();
    let mut s = screen(Some(t.clone()));
    assert!(s.read_only && s.message.is_some());
    three_strokes(&mut s);
    assert_eq!(s.save(), Ok(false));
    assert_eq!(std::fs::read(&t.labels).unwrap(), before);
}

#[test]
fn a_classifier_of_the_project_keeps_the_painted_labels() {
    let mut s = screen(None);
    three_strokes(&mut s);
    let painted = s.session.as_ref().unwrap().labels().labelled();
    s.set_live(true);
    s.train_if_due();
    wait(&mut s, |s| s.training.is_none());
    let mut model = s.session.as_ref().unwrap().classifier().unwrap().clone();
    model.name = "grains".into();
    for (class, name) in model.classes.iter_mut().zip(["one", "two", "three"]) {
        class.name = name.into();
    }
    let mut fresh = screen(None);
    stroke(&mut fresh, 0, MIDDLE, [22.0, 16.0], [25.0, 16.0]);
    stroke(&mut fresh, 1, MIDDLE, [12.0, 9.0], [19.0, 9.0]);
    stroke(&mut fresh, 2, MIDDLE, [1.5, 2.0], [8.0, 2.0]);
    fresh.apply_classifier(&model);
    let session = fresh.session.as_ref().unwrap();
    assert_eq!(session.labels().labelled(), painted);
    assert_eq!(session.classes()[0].name, "one");
    assert!(session.classifier().is_some());
    assert_eq!(fresh.classifier_ui.name, "grains");
    // Live update is off after a classifier was taken: it is not trained over.
    assert!(!fresh.training_ui.live_update);
    fresh.train_if_due();
    assert!(fresh.training.is_none());
    // A click trains: it is not known which labels the classifier has seen.
    fresh.set_live(true);
    fresh.train_if_due();
    assert!(fresh.training.is_some());
}

#[test]
fn class_names_and_colours_come_back_after_a_new_start() {
    let folder = tempfile::tempdir().unwrap();
    let a = target(folder.path(), "scan_a");
    let mut s = screen(Some(a.clone()));
    // Renamed and added before anything is painted or trained, then painted.
    s.classifier_action(ClassifierAction::RenameClass(0, "Dense".into()));
    s.classifier_action(ClassifierAction::AddClass);
    s.classifier_action(ClassifierAction::RecolorClass(3, [1, 2, 3]));
    three_strokes(&mut s);
    let classes = s.session.as_ref().unwrap().classes().to_vec();
    let painted = s.session.as_ref().unwrap().labels().labelled();
    // No save of the labels: the names are on the disk at once.
    assert!(a.labels.with_file_name("classes.json").is_file() && !a.labels.is_file());
    assert_eq!(s.save(), Ok(true));
    assert!(s.worker.finish().is_empty());
    drop(s);

    let again = screen(Some(a.clone()));
    let session = again.session.as_ref().unwrap();
    assert_eq!(session.classes(), classes);
    assert_eq!(session.labels().labelled(), painted);
    // Another scan of the same project has the same list.
    let other = screen(Some(target(folder.path(), "scan_b")));
    assert_eq!(other.session.as_ref().unwrap().classes(), classes);

    // A project of an older version has no list: the start classes, as before.
    std::fs::remove_file(a.labels.with_file_name("classes.json")).unwrap();
    let old = screen(Some(a));
    assert_eq!(old.session.as_ref().unwrap().classes(), setup::default_classes());
    assert_eq!(old.session.as_ref().unwrap().labels().labelled(), painted);
}

#[test]
fn stored_class_names_go_before_those_of_the_classifier_in_use() {
    let folder = tempfile::tempdir().unwrap();
    let a = target(folder.path(), "scan_a");
    let mut s = screen(Some(a.clone()));
    three_strokes(&mut s);
    s.set_live(true);
    s.train_if_due();
    wait(&mut s, |s| s.training.is_none());
    let model = s.session.as_ref().unwrap().classifier().unwrap().clone();
    // Renamed after the classifier was saved.
    s.classifier_action(ClassifierAction::RenameClass(0, "Dense".into()));
    assert_eq!(s.save(), Ok(true));
    assert!(s.worker.finish().is_empty());

    let mut again = Screen::default();
    again.open(phantom::cube(32), IntensityWindow { lo: 0.0, hi: 1.0 }, Some(&model), Some(a));
    let session = again.session.as_ref().unwrap();
    assert_eq!(session.classes()[0].name, "Dense");
    assert_eq!(session.classifier().unwrap().classes[0].name, "Dense");
}

#[test]
fn class_buttons() {
    let mut s = screen(None);
    three_strokes(&mut s);
    s.classifier_action(ClassifierAction::AddClass);
    assert_eq!((s.classifier_view().classes.len(), s.classifier_ui.active), (4, 3));
    // A name that is in use would swap the voxels of two classes.
    s.classifier_action(ClassifierAction::RenameClass(0, "Specimen".into()));
    assert_eq!(s.classifier_view().classes[0].name, "Particle");
    let second = s.classifier_view().classes[1].voxels;
    s.classifier_action(ClassifierAction::RemoveClass(0));
    let view = s.classifier_view();
    assert_eq!(view.classes.len(), 3);
    assert_eq!((view.classes[0].name.as_str(), view.classes[0].voxels), ("Specimen", second));
    // A new session starts with the list of the last one.
    s.open(phantom::cube(32), IntensityWindow::default(), None, None);
    assert_eq!(s.classifier_view().classes[2].name, "Class 4");
}

#[test]
fn another_voxel_size_keeps_the_labels_and_left_out_scans_are_named() {
    let mut s = screen(None);
    three_strokes(&mut s);
    let labels = s.session.as_ref().unwrap().labels().clone();
    s.open(phantom::generate(rvox_core::Dims::new(32, 32, 32), [5.0; 3]), IntensityWindow::default(), None, None);
    s.restore_labels(labels.clone());
    assert_eq!(s.session.as_ref().unwrap().labels().labelled(), labels.labelled());
    // Rows of a scan that do not fit are named with the name that may be shown.
    s.others = vec![ScanSamples { scan: "scan_x".into(), features_key: "other".into(), classes: 3, x: Vec::new(), y: Vec::new() }];
    s.set_live(true);
    s.train_if_due();
    wait(&mut s, |s| s.training.is_none());
    let line = s.skipped_line(|_| "Scan 07".into()).unwrap();
    assert!(line.contains("Scan 07") && !line.contains("scan_x"), "{line}");
}

#[test]
fn nothing_trains_while_live_update_is_off() {
    let mut s = screen(None);
    assert!(!s.training_ui.live_update);
    three_strokes(&mut s);
    s.train_if_due();
    s.predict_next(vec![MIDDLE], Compute::cpu);
    assert!(s.training.is_none() && s.predicting.is_none());
    assert!(!s.session.as_ref().unwrap().is_busy());
    // Features and classes are changed: still nothing.
    s.features_ui.on[0][2] = true;
    s.set_features();
    s.classifier_action(ClassifierAction::AddClass);
    s.train_if_due();
    assert!(s.training.is_none() && !s.session.as_ref().unwrap().is_busy());
}

#[test]
fn a_click_starts_live_update_and_a_new_scan_ends_it() {
    let mut s = screen(None);
    three_strokes(&mut s);
    s.set_live(true);
    s.train_if_due();
    assert!(s.training.is_some());
    wait(&mut s, |s| s.training.is_none());
    assert!(s.session.as_ref().unwrap().classifier().is_some());
    // Off and on again without a new label: the classifier has seen them all.
    s.set_live(false);
    s.set_live(true);
    s.train_if_due();
    assert!(s.training.is_none());
    // A stroke while off is seen at the next click.
    s.set_live(false);
    stroke(&mut s, 0, MIDDLE, [22.0, 18.0], [25.0, 18.0]);
    s.train_if_due();
    assert!(s.training.is_none());
    s.set_live(true);
    s.train_if_due();
    assert!(s.training.is_some());
    // Another scan: off.
    s.open(phantom::cube(32), IntensityWindow::default(), None, None);
    assert!(!s.training_ui.live_update && s.training.is_none());
}

#[test]
fn strokes_after_the_training_are_said() {
    let folder = tempfile::tempdir().unwrap();
    let a = target(folder.path(), "scan_a");
    let mut s = screen(Some(a.clone()));
    let stale = |s: &Screen| s.training_view("CPU".into(), false, 2, Vec::new()).strokes_not_trained;
    three_strokes(&mut s);
    // Nothing is trained yet: there is nothing to save.
    assert!(!stale(&s));
    s.set_live(true);
    s.train_if_due();
    wait(&mut s, |s| s.training.is_none());
    assert!(!stale(&s));
    assert_eq!(saved_line("grains", 1, stale(&s)), ("Classifier \"grains\" saved as version 1.".into(), false));

    s.set_live(false);
    stroke(&mut s, 0, MIDDLE, [22.0, 18.0], [25.0, 18.0]);
    assert!(stale(&s));
    // Nothing trains by itself.
    s.train_if_due();
    assert!(s.training.is_none());
    let (line, warn) = saved_line("grains", 2, stale(&s));
    assert!(warn && line.ends_with("It does not include the latest strokes."), "{line}");

    assert_eq!(s.save(), Ok(true));
    // Another scan of the project: the saved classifier does not know those strokes either.
    let model = s.session.as_ref().unwrap().classifier().unwrap().clone();
    s.open(phantom::cube(32), IntensityWindow { lo: 0.0, hi: 1.0 }, Some(&model), Some(target(folder.path(), "scan_b")));
    assert!(stale(&s));
    // Another project: nothing to say.
    let other = tempfile::tempdir().unwrap();
    s.open(phantom::cube(32), IntensityWindow { lo: 0.0, hi: 1.0 }, Some(&model), Some(target(other.path(), "scan_a")));
    assert!(!stale(&s));

    // Live update trains them: the warning goes.
    s.open(phantom::cube(32), IntensityWindow { lo: 0.0, hi: 1.0 }, Some(&model), Some(a));
    assert!(stale(&s));
    s.set_live(true);
    s.train_if_due();
    wait(&mut s, |s| s.training.is_none());
    assert!(!stale(&s), "{:?}", s.message);
}

#[test]
fn a_second_click_cancels_the_run() {
    let mut s = screen(None);
    three_strokes(&mut s);
    s.set_live(true);
    s.train_if_due();
    assert!(s.training.is_some());
    s.set_live(false);
    assert!(s.training.is_none() && !s.session.as_ref().unwrap().is_busy());
    s.train_if_due();
    s.receive();
    assert!(s.training.is_none() && s.session.as_ref().unwrap().classifier().is_none());
    // The labels were not seen: the next click trains.
    s.set_live(true);
    s.train_if_due();
    wait(&mut s, |s| s.training.is_none());
    assert!(s.session.as_ref().unwrap().classifier().is_some());

    // A running prediction is cancelled too and is not asked for again on this slice.
    s.predict_next(vec![MIDDLE], Compute::cpu);
    assert!(s.predicting.is_some());
    s.set_live(false);
    s.predict_next(vec![MIDDLE], Compute::cpu);
    assert!(s.predicting.is_none() && !s.session.as_ref().unwrap().is_busy());
    assert!(s.panes[2].stored.is_none());
    // Another slice on screen is shown with the trained classifier.
    let other = SliceRef { axis: Axis::Z, index: 10 };
    s.predict_next(vec![other], Compute::cpu);
    assert!(s.predicting.is_some());
}

/// "Second pass": nothing trains without a click; "Train now" trains both passes; with "Live
/// update" the second one waits for a pause; the slice shows the first pass until the second one is
/// there, and says so.
#[test]
fn the_second_pass_waits_for_a_click_or_a_pause() {
    let mut s = screen(None);
    let compute = Compute::cpu();
    three_strokes(&mut s);
    s.set_neighbours(|n| n.mode = NeighbourUse::SecondPass);
    s.train_if_due();
    assert!(s.training.is_none() && !s.second_is_due() && !s.second_due, "no training by itself");

    s.train();
    assert!(s.second_due && !s.second_is_due(), "after the first pass");
    wait(&mut s, |s| s.training.is_none());
    assert!(s.second_is_due() && s.not_ready().is_some());
    s.predict_next(vec![MIDDLE], Compute::cpu);
    wait(&mut s, |s| s.predicting.is_none());
    assert_eq!(s.note(MIDDLE), Some("First pass. Second pass..."));
    s.train_second(Vec::new(), &compute);
    assert!(!s.second_is_due());
    wait(&mut s, |s| s.second_training.is_none());
    assert!(s.second_report.is_some() && s.not_ready().is_none(), "{:?}", s.message);
    // The colours of the first pass stay until those of both passes are there.
    assert!(s.panes[axis_slot(Axis::Z)].stored.as_ref().is_some_and(|p| p.first_only && p.model_rev == s.model_rev));
    assert_eq!(s.note(MIDDLE), Some("First pass. Second pass..."));
    s.predict_next(vec![MIDDLE], Compute::cpu);
    assert!(s.predicting.as_ref().is_some_and(|p| !p.first_only), "the first pass is there already");
    wait(&mut s, |s| s.predicting.is_none());
    assert_eq!(s.note(MIDDLE), None);
    // Another slice: the first pass at once, because two passes are slow here (or not yet timed).
    s.second_ms = Some(5000.0);
    let other = SliceRef { axis: Axis::Z, index: 12 };
    s.predict_next(vec![other], Compute::cpu);
    assert!(s.predicting.as_ref().is_some_and(|p| p.first_only));
    wait(&mut s, |s| s.predicting.is_none());
    assert!(s.note(other).is_some());

    // Live update: the first pass after the stroke, the second one after a pause.
    s.set_live(true);
    assert!(!s.second_due, "both are trained");
    stroke(&mut s, 2, MIDDLE, [2.0, 28.0], [8.0, 28.0]);
    s.train_if_due();
    assert!(s.training.is_some());
    wait(&mut s, |s| s.training.is_none());
    s.painted_at = Instant::now();
    assert!(s.second_due && !s.second_is_due(), "the user may go on painting");
    s.painted_at = Instant::now().checked_sub(QUIET).unwrap();
    assert!(s.second_is_due());
    s.train_second(Vec::new(), &compute);
    // A new class drops the training; the panel does not wait for it for ever.
    s.classifier_action(ClassifierAction::AddClass);
    s.receive();
    assert!(s.second_training.is_none());
    s.set_live(false);

    // Off: the classifier of the first pass can be used, and nothing is trained.
    s.set_neighbours(|n| n.mode = NeighbourUse::Off);
    assert!(s.not_ready().is_none() && !s.second_due && s.note(MIDDLE).is_none());
}

/// Wait for a proposal of the screen, as the frames do.
fn proposed(s: &mut Screen) {
    s.start_propose(None, Compute::cpu());
    let start = Instant::now();
    while s.proposal().is_none() {
        assert!(s.receive_propose().is_none());
        assert!(start.elapsed() < Duration::from_secs(120), "no proposal");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn labels_of_groups(s: &mut Screen) -> Option<String> {
    s.start_labels(MIDDLE, Compute::cpu());
    let start = Instant::now();
    loop {
        if let Some(voxels) = s.receive_propose() {
            return s.use_groups(&voxels);
        }
        assert!(start.elapsed() < Duration::from_secs(120), "no labels");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn groups_become_classes_with_a_few_labels_and_nothing_trains() {
    let mut s = screen(None);
    proposed(&mut s);
    let names = |s: &Screen| s.session.as_ref().unwrap().classes().iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&s), ["Particle", "Specimen", "Background"], "a proposal changes no class");
    s.propose_action(rvox_ui_analysis::ProposeAction::Rename(0, " Air ".into()));
    s.propose_action(rvox_ui_analysis::ProposeAction::Tick(2, false));
    let groups = s.groups_as_classes();
    assert_eq!(groups.iter().map(|g| g.color).collect::<Vec<_>>(), crate::palette::class_colors(crate::palette::current())[..4]);
    let line = labels_of_groups(&mut s).unwrap();
    // The names that nobody chose are gone.
    assert_eq!(names(&s), ["Air", "Group 2", "Group 4"]);
    let counts = s.session.as_ref().unwrap().labels().counts();
    assert!(counts[..3].iter().all(|&n| n > 5) && counts.iter().sum::<u64>() < 4000, "{line} {:?}", &counts[..4]);
    // Nothing trains by itself.
    s.train_if_due();
    assert!(s.training.is_none() && !s.session.as_ref().unwrap().is_busy() && s.session.as_ref().unwrap().classifier().is_none());
    // One Undo takes all of them away.
    s.classifier_action(ClassifierAction::Undo);
    assert!(s.session.as_ref().unwrap().labels().is_empty());
    s.classifier_action(ClassifierAction::Redo);
    s.train();
    wait(&mut s, |s| s.training.is_none());
    assert!(s.session.as_ref().unwrap().classifier().is_some(), "{:?}", s.message);
}

#[test]
fn groups_are_added_to_classes_that_are_in_use_and_respect_the_brush() {
    let mut s = screen(None);
    three_strokes(&mut s);
    let before = s.session.as_ref().unwrap().labels().labelled();
    proposed(&mut s);
    s.propose_action(rvox_ui_analysis::ProposeAction::Merge(vec![0, 1]));
    // The name of a class that is there: the group goes into that class.
    s.propose_action(rvox_ui_analysis::ProposeAction::Rename(0, "Background".into()));
    let groups = s.groups_as_classes();
    let session = s.session.as_ref().unwrap();
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[0].color, session.classes()[2].color);
    assert!(session.classes().iter().all(|c| groups[1..].iter().all(|g| g.color != c.color)));
    labels_of_groups(&mut s).unwrap();
    let session = s.session.as_ref().unwrap();
    let names: Vec<&str> = session.classes().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Particle", "Specimen", "Background", "Group 2", "Group 3"]);
    assert!(before.iter().all(|&([x, y, z], class)| session.labels().get(x, y, z) == class + 1), "painted voxels stay");
}

#[test]
fn a_proposal_is_kept_with_the_scan_and_only_there() {
    let dir = tempfile::tempdir().unwrap();
    let t = target(dir.path(), "scan_01");
    let file = t.labels.with_extension("proposal.json");
    let mut s = screen(None);
    proposed(&mut s);
    s.save_proposal().unwrap();
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "nothing is stored without a project");
    let mut s = screen(Some(t.clone()));
    s.frozen = true;
    proposed(&mut s);
    s.save_proposal().unwrap();
    assert!(!file.exists(), "a read-only project is not changed");
    s.frozen = false;
    s.save_proposal().unwrap();
    let stored = rvox_train::Proposal::load(&file).unwrap();
    assert_eq!(Some(&stored), s.proposal().as_ref().map(|p| &p.0));
    // The next session shows it when the window asks for it, and does not write it again.
    let mut s = screen(Some(t.clone()));
    assert!(s.proposal().is_none());
    s.propose.load(Some(&t), 1.0, None);
    assert_eq!(s.proposal().unwrap().0.centres, stored.centres);
    std::fs::write(&file, "{}").unwrap();
    s.save_proposal().unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}");
    // A file that is broken is a message, not an error of the scan.
    let mut s = screen(Some(t.clone()));
    s.propose.load(Some(&t), 1.0, None);
    assert!(s.proposal().is_none());
}

#[test]
fn the_changes_of_the_neighbours_are_counted_and_tinted() {
    let mut s = screen(None);
    three_strokes(&mut s);
    s.train();
    wait(&mut s, |s| s.training.is_none());
    s.predict_next(vec![MIDDLE], Compute::cpu);
    wait(&mut s, |s| s.predicting.is_none());
    assert!(s.changed_view(MIDDLE).is_none(), "the neighbours are off");
    s.set_neighbours(|n| n.mode = NeighbourUse::Smooth);
    let view = s.changed_view(MIDDLE).unwrap();
    assert!(view.slice.is_none() && view.checked.is_none() && !view.can_step, "nothing is known yet");
    // With the colours off, the step Check still gets the classes of the slice.
    s.classifier_ui.show_prediction = false;
    s.predict_next(vec![MIDDLE], Compute::cpu);
    assert!(s.predicting.is_none());
    s.changed.in_view = true;
    s.predict_next(vec![MIDDLE], Compute::cpu);
    wait(&mut s, |s| s.predicting.is_none());
    let share = s.changed_view(MIDDLE).unwrap().slice.unwrap().share;
    assert!(share > 0.0 && share < 0.5, "{share}");
    // The whole scan.
    s.count_changes(Compute::cpu());
    while s.poll_changes() {
        std::thread::sleep(Duration::from_millis(5));
    }
    let view = s.changed_view(MIDDLE).unwrap();
    assert!(view.error.is_none() && view.can_step && view.scan.unwrap().share > 0.0);
    let next = s.next_changed(MIDDLE).unwrap();
    assert!(next < 32);
    // The tint follows its switch and the prediction.
    let ctx = egui::Context::default();
    s.prepare_tint(&ctx, MIDDLE);
    assert!(s.tint(MIDDLE).is_none());
    s.changed.show = true;
    s.prepare_tint(&ctx, MIDDLE);
    assert!(s.tint(MIDDLE).is_some() && s.paint(MIDDLE).marks.is_some());
    assert!(s.tint(SliceRef { index: 3, ..MIDDLE }).is_none());
    // The check knows the changes of the voxels that it tested; its line says what is not covered.
    assert!(s.changed_line(MIDDLE).unwrap().0.ends_with(" changed"));
    // Another setting: all of it is forgotten, but the switch stays.
    s.set_neighbours(|n| n.mode = NeighbourUse::Off);
    assert!(s.changed_view(MIDDLE).is_none() && s.scan_changes().is_none() && s.changed.show);
}
