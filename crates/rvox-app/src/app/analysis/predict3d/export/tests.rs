//! A prediction of the built-in phantom goes to files and comes back.

use super::super::job::{Rule, Work, classify};
use super::*;
use rvox_core::{FeatureKind, IntensityWindow, Neighbourhood, Volume, phantom};
use rvox_train::{Compute, Focus, Session, feature_set_um};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn class(name: &str, color: [u8; 3]) -> ClassDef {
    ClassDef { name: name.into(), color }
}

/// A classifier of three classes that was trained on the phantom, and its label file.
fn predicted(volume: &Volume, folder: &Path) -> (PathBuf, Vec<ClassDef>) {
    predicted_in(volume, folder, VoxelBox::of_dims(volume.dims()))
}

/// The same, only the voxels of a box.
fn predicted_in(volume: &Volume, folder: &Path, region: VoxelBox) -> (PathBuf, Vec<ClassDef>) {
    let classes = vec![class("Particle", [255, 214, 64]), class("Body / rest?", [48, 140, 255]), class("Background", [150, 40, 130])];
    let voxel = volume.spacing_um()[0];
    let set = feature_set_um(&[(FeatureKind::Smoothed, voxel)], voxel, Neighbourhood::Volume3D);
    let mut session = Session::new("phantom", volume.clone(), classes.clone(), set, IntensityWindow::default());
    // One ball of labels on a dense, on a middle and on an empty place, found by value.
    let values = volume.as_bytes();
    let d = volume.dims();
    for (label, wanted) in [(1u8, 255u8), (2, 110), (3, 0)] {
        let at = (0..d.voxels()).min_by_key(|&i| (i32::from(values[i]) - i32::from(wanted)).abs()).unwrap();
        let (x, y, z) = (at % d.x as usize, at / d.x as usize % d.y as usize, at / d.slice_len());
        session.labels_mut().paint_ball([x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5], 2.0, label);
    }
    session.train(Vec::new(), Default::default());
    while session.is_busy() {
        session.poll();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let classifier = session.classifier().expect("trained").clone();
    let labels = folder.join("labels.rvseg");
    let work = Work {
        volume: volume.clone(),
        rule: Rule::Classifier(Box::new(classifier)),
        compute: Compute::cpu(),
        path: labels.clone(),
        inside: None,
        skipped: Default::default(),
        region,
        show: None,
        reduce: Default::default(),
        focus: Arc::new(Focus::new(region, [0.0; 3])),
    };
    let run = classify(work, &CancelToken::new(), &Progress::default()).unwrap();
    assert!(!run.used_gpu && run.complete);
    (labels, classes)
}

fn spec(volume: &Volume, labels: PathBuf, classes: Vec<ClassDef>, folder: PathBuf, format: ExportFormat) -> ExportSpec {
    ExportSpec {
        labels,
        folder,
        what: ExportState { class_map: true, masks: true, format },
        dims: volume.dims(),
        spacing_um: volume.spacing_um(),
        step: 1,
        classes,
        classifier: Some(("demo".into(), 2)),
        neighbours: Default::default(),
        current: true,
        region: None,
    }
}

fn read_stack(folder: &Path, dims: Dims) -> Vec<u8> {
    let mut all = Vec::new();
    for z in 0..dims.z {
        let picture = image::open(folder.join(format!("slice_{z:04}.tif"))).unwrap().into_luma8();
        assert_eq!(picture.dimensions(), (dims.x, dims.y));
        all.extend_from_slice(picture.as_raw());
    }
    assert!(!folder.join(format!("slice_{:04}.tif", dims.z)).exists());
    all
}

#[test]
fn an_export_reads_back_as_the_prediction() {
    let work = tempfile::tempdir().unwrap();
    let volume = phantom::cube(32);
    let dims = volume.dims();
    let (labels, classes) = predicted(&volume, work.path());
    let truth = DenseReader::<u8>::open(&labels).unwrap().read_box(VoxelBox::of_dims(dims)).unwrap().data;
    for k in 1..=3u8 {
        assert!(truth.contains(&k), "class {k} is predicted somewhere");
    }

    let progress = Progress::default();
    let done = export(&spec(&volume, labels.clone(), classes.clone(), work.path().into(), ExportFormat::TiffSlices), &CancelToken::new(), &progress).unwrap();
    assert_eq!(done.folder, work.path().join("prediction"));
    assert_eq!((done.files, done.bytes), (4 * 32, 4 * 32 * 32 * 32));
    assert_eq!(progress.fraction(), 1.0);
    assert!(!done.folder.join(MARKER_FILE).exists());
    assert_eq!(read_stack(&done.folder.join("class-map"), dims), truth);
    let names = ["1_Particle", "2_Body___rest_", "3_Background"];
    let mut covered = vec![0u32; dims.voxels()];
    for (k, name) in (1..=3u8).zip(names) {
        let mask = read_stack(&done.folder.join("masks").join(name), dims);
        for ((&m, &t), c) in mask.iter().zip(&truth).zip(&mut covered) {
            assert_eq!(m, if t == k { 255 } else { 0 });
            *c += u32::from(m == 255);
        }
    }
    assert!(covered.iter().all(|&c| c == 1), "the masks do not overlap and cover the volume");

    let text = std::fs::read_to_string(done.folder.join(INFO_FILE)).unwrap();
    let info: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(info["size_voxels_xyz"], serde_json::json!([32, 32, 32]));
    assert_eq!(info["classes"][1]["name"], "Body / rest?");
    assert_eq!(info["classes"][1]["mask"], "masks/2_Body___rest_");
    assert_eq!(info["classes"][2]["number"], 3);
    assert_eq!(info["classifier"]["version"], 2);
    assert_eq!(info["prediction_current"], true);
    assert_eq!(info["decimation_step"], 1);
    assert!(!text.contains(&*work.path().file_name().unwrap().to_string_lossy()), "no folder of this computer");

    // A second export does not write into the first one; NRRD files hold the same voxels.
    let mut old = spec(&volume, labels, classes, work.path().into(), ExportFormat::Nrrd);
    old.current = false;
    let done = export(&old, &CancelToken::new(), &Progress::default()).unwrap();
    assert_eq!(done.folder, work.path().join("prediction-2"));
    assert_eq!(done.files, 4);
    let map = rvox_formats::read_volume(&done.folder.join("class-map.nrrd"), &CancelToken::new(), &Progress::default()).unwrap();
    assert_eq!((map.dims(), map.as_bytes()), (dims, truth.as_slice()));
    let mask = rvox_formats::read_volume(&done.folder.join("mask-1_Particle.nrrd"), &CancelToken::new(), &Progress::default()).unwrap();
    assert!(mask.as_bytes().iter().zip(&truth).all(|(&m, &t)| m == if t == 1 { 255 } else { 0 }));
    let info = std::fs::read_to_string(done.folder.join(INFO_FILE)).unwrap();
    assert!(info.contains("\"prediction_current\": false"));
}

/// A prediction of the clip box only: the files have the size of the volume, 0 outside the box
/// in the class map and in every mask, and the info file says so.
#[test]
fn an_export_of_a_box_says_what_is_not_classified() {
    let volume = phantom::cube(24);
    let d = volume.dims();
    let dir = tempfile::tempdir().unwrap();
    let region = VoxelBox::new([3, 0, 5], [10, 24, 7]);
    let (labels, classes) = predicted_in(&volume, dir.path(), region);
    let whole = predicted(&volume, &{
        let f = dir.path().join("whole");
        std::fs::create_dir(&f).unwrap();
        f
    });
    let all = DenseReader::<u8>::open(&whole.0).unwrap().read_box(VoxelBox::of_dims(d)).unwrap().data;
    let spec = ExportSpec { region: Some(region), ..spec(&volume, labels, classes, dir.path().to_path_buf(), ExportFormat::TiffSlices) };
    let done = export(&spec, &CancelToken::new(), &Progress::default()).unwrap();
    let map = read_stack(&done.folder.join("class-map"), d);
    let masks: Vec<Vec<u8>> =
        spec.classes.iter().enumerate().map(|(i, c)| read_stack(&done.folder.join("masks").join(safe_name(i + 1, &c.name)), d)).collect();
    for z in 0..d.z {
        for y in 0..d.y {
            for x in 0..d.x {
                let i = d.index(x, y, z);
                let inside = !region.intersect(&VoxelBox::new([x, y, z], [1; 3])).is_empty();
                assert_eq!(map[i], if inside { all[i] } else { 0 });
                assert_eq!(masks.iter().filter(|m| m[i] == 255).count(), usize::from(inside));
            }
        }
    }
    let info: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(done.folder.join(INFO_FILE)).unwrap()).unwrap();
    assert_eq!(info["whole_scan_classified"], false);
    assert_eq!(info["classified_box"]["first_voxel_xyz"], serde_json::json!([3, 0, 5]));
    assert!(info["class_map_values"].as_str().unwrap().contains("0 = not classified"));
}

#[test]
fn a_cancelled_or_failed_export_leaves_no_folder() {
    let work = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let volume = phantom::cube(32);
    let (labels, classes) = predicted(&volume, work.path());
    let empty = || std::fs::read_dir(out.path()).unwrap().next().is_none();
    let good = spec(&volume, labels, classes, out.path().into(), ExportFormat::TiffSlices);

    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(export(&good, &cancel, &Progress::default()), Err(Error::Cancelled)));
    assert!(empty());

    // A cancel in the middle: the thread cancels when the first slices are written.
    let cancel = CancelToken::new();
    let progress = Progress::default();
    let ended = Arc::new(AtomicBool::new(false));
    let watch = {
        let (cancel, progress, ended) = (cancel.clone(), progress.clone(), ended.clone());
        std::thread::spawn(move || {
            while (progress.total() == 0 || progress.fraction() == 0.0) && !ended.load(Ordering::Relaxed) {
                std::hint::spin_loop();
            }
            cancel.cancel();
        })
    };
    let result = export(&good, &cancel, &progress);
    ended.store(true, Ordering::Relaxed);
    watch.join().unwrap();
    match result {
        Err(Error::Cancelled) => assert!(empty(), "the unfinished folder is gone"),
        // The export was faster than the cancel.
        Ok(done) => assert!(done.folder.join(INFO_FILE).exists()),
        Err(e) => panic!("{e}"),
    }
    let _ = std::fs::remove_dir_all(out.path().join("prediction"));

    // A label file that is not there, a chosen folder that is not there.
    let mut bad = good.clone();
    bad.labels = work.path().join("none.rvseg");
    assert!(export(&bad, &CancelToken::new(), &Progress::default()).is_err());
    let mut bad = good.clone();
    bad.folder = out.path().join("none").join("deeper");
    assert!(export(&bad, &CancelToken::new(), &Progress::default()).is_err());
    let mut bad = good.clone();
    bad.what.class_map = false;
    bad.what.masks = false;
    assert!(export(&bad, &CancelToken::new(), &Progress::default()).is_err());
    assert!(empty());

    // The folder of a running export is marked, and goes away when it is not kept.
    let unfinished = Unfinished::create(out.path(), FOLDER).unwrap();
    assert!(unfinished.path().join(MARKER_FILE).exists());
    drop(unfinished);
    assert!(empty());
}

#[test]
fn names_and_space() {
    assert_eq!(safe_name(1, "Particle"), "1_Particle");
    assert_eq!(safe_name(2, " a/b\\c:d*e?f\"g<h>i|j. "), "2_a_b_c_d_e_f_g_h_i_j_");
    assert_eq!(safe_name(3, "  "), "3");
    assert_eq!(safe_name(4, "CON"), "4_CON");
    assert!(safe_name(5, &"x".repeat(300)).len() < 50);

    assert!(check_space(1 << 30, Some(1 << 20)).is_err());
    assert!(check_space(1 << 30, Some(1 << 40)).is_ok());
    assert!(check_space(1 << 30, None).is_ok());
    let e = check_space(5_000_000_000, Some(1_000_000_000)).unwrap_err().to_string();
    assert!(e.contains("5.0 GB") && e.contains("1.0 GB"), "{e}");
    #[cfg(windows)]
    assert!(free_bytes(&std::env::temp_dir()).is_some_and(|b| b > 0));
}
