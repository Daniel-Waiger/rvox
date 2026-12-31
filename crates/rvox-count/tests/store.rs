//! Results in a project.

mod common;

use common::{VOXEL_UM, scene_labels, scene_volume, settings, write_labels};
use rvox_core::glam::Vec3;
use rvox_core::{
    CancelToken, ClassDef, Dims, FeatureSet, Forest, ForestNode, LEAF, ObjectState, PixelClassifier, ReviewStatus,
    TrainingInfo, Volume, VoxelBox,
};
use rvox_count::{CountSettings, Method, ObjectTable, Picker, ResultLabels, count_from_labels, load_result, publish_result_in_mask, save_result, save_result_in_mask};
use rvox_pick::{Ray, Visibility, WandOptions};
use rvox_project::{PICKS_NAME, ProjectStore, ResultStatus, StaleReason};

/// The smallest possible classifier: one tree, one leaf.
fn classifier(name: &str) -> PixelClassifier {
    PixelClassifier {
        name: name.into(),
        version: 0,
        classes: vec![ClassDef { name: "a".into(), color: [1, 2, 3] }],
        features: FeatureSet::default(),
        forest: Forest {
            num_classes: 1,
            num_features: 1,
            tree_roots: vec![0],
            nodes: vec![ForestNode { feature: LEAF, threshold: 0.0, left: 0, right: 0 }],
            leaf_probs: vec![1.0],
        },
        trained_voxel_um: VOXEL_UM,
        training: TrainingInfo::default(),
        neighbours: Default::default(),
        second: None,
    }
}

/// A temporary project with the scans "a" and "b".
fn project() -> (tempfile::TempDir, ProjectStore) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProjectStore::create(&dir.path().join("p"), "demo").unwrap();
    for name in ["a", "b"] {
        let scan = dir.path().join("scans").join(name);
        std::fs::create_dir_all(&scan).unwrap();
        std::fs::write(scan.join("slice_0000.raw"), [name.as_bytes()[0]; 100]).unwrap();
        store.add_dataset(&scan, Dims::new(64, 64, 64), [VOXEL_UM; 3]).unwrap();
    }
    (dir, store)
}

#[test]
fn classifier_and_pick_results_are_stored() {
    let (dir, mut store) = project();
    let labels = scene_labels();
    let volume = scene_volume(&labels);
    let file = dir.path().join("labels.rvseg");
    write_labels(&file, &labels);
    let settings = settings(Some(10.0));
    let mut table = count_from_labels(&file, &volume, &settings, &CancelToken::new(), None).unwrap().table;
    assert!(load_result(&store, "a", &settings).unwrap().is_none());

    // From a classifier.
    let classifier = store.add_classifier(&classifier("c")).unwrap();
    let method = Method::Classifier(classifier.clone());
    let result = save_result(&mut store, "a", &method, &settings, &table).unwrap();
    assert_eq!((result.classifier_name.as_str(), result.classifier_version), ("c", 1));
    assert_eq!(result.review, table.review_status());
    assert!(store.resolve_file(&result.objects_file).unwrap().is_file());
    assert_eq!(store.result_status("a", "c", &settings.text()), ResultStatus::Current);
    let wider = CountSettings { shell_um: Some(20.0), ..settings };
    assert_eq!(store.result_status("a", "c", &wider.text()), ResultStatus::Stale(StaleReason::RulesChanged));
    let mut rules = settings;
    rules.rules.max_diameter_um += 1.0;
    assert_eq!(store.result_status("a", "c", &rules.text()), ResultStatus::Stale(StaleReason::RulesChanged));

    let (stored, mut loaded) = load_result(&store, "a", &settings).unwrap().unwrap();
    assert_eq!(stored, result);
    assert_eq!(loaded.summary().method, "classifier c v1");
    assert_eq!(loaded.objects(), table.objects());
    loaded.set_method("classifier");
    assert_eq!(loaded, table);

    // Saving after a change replaces it; the label file stays.
    let label_path = store.resolve_file(&result.labels_file).unwrap();
    write_labels(&label_path, &labels);
    let id = table.objects()[0].id;
    table.set_state(id, ObjectState::Rejected);
    let again = save_result(&mut store, "a", &method, &settings, &table).unwrap();
    assert!(label_path.is_file());
    assert_eq!(store.project().results.len(), 1);
    assert_eq!(load_result(&store, "a", &settings).unwrap().unwrap().1.summary().total, table.summary().total);
    assert_eq!(again.review, ReviewStatus::Reviewed);

    // From picks, on the other scan.
    let result = save_result(&mut store, "b", &Method::Picks, &settings, &table).unwrap();
    assert_eq!((result.classifier_name.as_str(), result.classifier_version), ("picks", 0));
    assert_eq!(store.result_status("b", "picks", &settings.text()), ResultStatus::Current);
    assert_eq!(store.result_status("b", "picks", &wider.text()), ResultStatus::Stale(StaleReason::RulesChanged));

    // From a mask: the rule goes with the result, and the classes of the settings do not matter.
    let rule = rvox_core::ThresholdRule::manual(rvox_core::Keep::Above, 100, 0).text();
    let result = save_result_in_mask(&mut store, "a", &Method::Mask, &settings, &rule, &table).unwrap();
    assert_eq!((result.classifier_name.as_str(), result.mask.as_str()), (rvox_project::MASK_NAME, rule.as_str()));
    assert_eq!(load_result(&store, "a", &settings).unwrap().unwrap().1.summary().method, "from the mask");
    let other = CountSettings { particle_class: 7, ..settings };
    assert_eq!(store.result_status("a", rvox_project::MASK_NAME, &other.text()), ResultStatus::Current);

    // All of it is there after the project is saved and opened again.
    store.save().unwrap();
    let store = ProjectStore::open(store.folder()).unwrap();
    let (result, loaded) = load_result(&store, "b", &settings).unwrap().unwrap();
    assert_eq!(result.classifier_name, "picks");
    assert_eq!(loaded.summary().method, "picks");
    assert_eq!(loaded.objects(), table.objects());

    // Errors, not panics.
    let mut store = store;
    assert!(save_result(&mut store, "zz", &Method::Picks, &settings, &table).is_err());
    std::fs::remove_file(store.resolve_file(&result.objects_file).unwrap()).unwrap();
    assert!(load_result(&store, "b", &settings).is_err());
}

#[test]
fn failed_manifest_save_preserves_result_and_retries_one_snapshot() {
    let (_dir, mut store) = project();
    let classifier = store.add_classifier(&classifier("c")).unwrap();
    let method = Method::Classifier(classifier);
    let settings = settings(None);
    let mut table = ObjectTable::new(Vec::new(), &settings.rules, "classifier");
    table.set_counted_class("old");
    let mut pending = store.stage_result("a").unwrap();
    std::fs::write(pending.labels_path(), b"old labels").unwrap();
    let old = publish_result_in_mask(&mut store, &mut pending, &method, &settings, "", &table, ResultLabels::Staged).unwrap();
    store.set_review("a", ReviewStatus::Reviewed).unwrap();
    store.save().unwrap();
    let main = store.folder().join("project.json");
    let backup = store.folder().join("project.json.bak");
    let manifest = std::fs::read(&main).unwrap();
    let backup_manifest = std::fs::read(&backup).unwrap();
    let old_objects = store.resolve_file(&old.objects_file).unwrap();
    let old_labels = store.resolve_file(&old.labels_file).unwrap();
    let old_files = [old_labels, old_objects.clone(), old_objects.with_file_name("summary.json"), old_objects.with_file_name("provenance.json")];
    let old_bytes = old_files.each_ref().map(|file| std::fs::read(file).unwrap());

    let mut pending = store.stage_result("a").unwrap();
    table.set_counted_class("new");
    assert!(publish_result_in_mask(&mut store, &mut pending, &method, &settings, "", &table, ResultLabels::Staged).is_err());
    std::fs::write(pending.labels_path(), b"new labels").unwrap();
    store.project_mut().name.clear();
    assert!(publish_result_in_mask(&mut store, &mut pending, &method, &settings, "", &table, ResultLabels::Staged).is_err());
    assert!(store.staged_result_folder(&pending).unwrap().is_none());
    assert_eq!(store.newest_result("a").unwrap().review, ReviewStatus::Reviewed);
    assert_eq!(std::fs::read(&main).unwrap(), manifest);
    assert_eq!(std::fs::read(&backup).unwrap(), backup_manifest);
    assert_eq!(old_files.each_ref().map(|file| std::fs::read(file).unwrap()), old_bytes);

    store.project_mut().name = "demo".into();
    table.set_counted_class("different request");
    assert!(publish_result_in_mask(&mut store, &mut pending, &method, &settings, "", &table, ResultLabels::Staged).is_err());
    table.set_counted_class("new");
    std::fs::remove_file(pending.labels_path()).unwrap();
    assert!(publish_result_in_mask(&mut store, &mut pending, &method, &settings, "", &table, ResultLabels::Staged).is_err());
    std::fs::write(pending.labels_path(), b"new labels").unwrap();
    let new = publish_result_in_mask(&mut store, &mut pending, &method, &settings, "", &table, ResultLabels::Staged).unwrap();
    assert_ne!(new.labels_file, old.labels_file);
    assert_eq!(store.project().results.as_slice(), std::slice::from_ref(&new));
    assert_eq!(publish_result_in_mask(&mut store, &mut pending, &method, &settings, "", &table, ResultLabels::Staged).unwrap(), new);
    assert_eq!(std::fs::read(backup).unwrap(), manifest);
    assert_eq!(old_files.each_ref().map(|file| std::fs::read(file).unwrap()), old_bytes);
    assert_eq!(ProjectStore::open(store.folder()).unwrap().newest_result("a"), Some(&new));

    // A table-only save of a published result shares its immutable labels by reference.
    let labels = store.resolve_file(&new.labels_file).unwrap();
    let mut next = store.stage_result("a").unwrap();
    let revised = publish_result_in_mask(
        &mut store,
        &mut next,
        &method,
        &settings,
        "",
        &table,
        ResultLabels::Existing { path: &labels, result: &new },
    ).unwrap();
    assert_eq!(revised.labels_file, new.labels_file);
    assert_ne!(revised.objects_file, new.objects_file);
    assert_eq!(std::fs::read(labels).unwrap(), b"new labels");
}

/// 48 voxels of 5 um per side: three bright balls of radius 4 on their own and two that
/// touch each other. Six particles of 40 um.
fn pick_volume() -> Volume {
    let balls: [[i32; 3]; 5] = [[10, 10, 24], [34, 10, 24], [10, 34, 24], [30, 34, 24], [37, 34, 24]];
    let mut data = Vec::new();
    for z in 0..48i32 {
        for y in 0..48i32 {
            for x in 0..48i32 {
                let bright = balls.iter().any(|c| (x - c[0]).pow(2) + (y - c[1]).pow(2) + (z - c[2]).pow(2) <= 16);
                data.push(if bright { 200 } else { 10 });
            }
        }
    }
    Volume::from_u8(Dims::new(48, 48, 48), [5.0; 3], data).unwrap()
}

/// A ray along +z through the voxel column (x, y).
fn down(x: u32, y: u32) -> Ray {
    let at = |i: u32| (i as f32 + 0.5) / 48.0 - 0.5;
    Ray { origin: Vec3::new(at(x), at(y), -2.0), dir: Vec3::Z }
}

#[test]
fn a_result_made_of_picks_counts_every_object() {
    // The project has another voxel size stored (2.5 um) than the volume (5 um): the
    // measurements use that of the volume.
    let (_dir, mut store) = project();
    let volume = pick_volume();
    let cancel = CancelToken::new();
    let settings = CountSettings::for_object(40.0, 5.0, 1);
    let vis = Visibility { window: [0.4, 1.0], ..Default::default() };
    let wand = WandOptions { tolerance: 40, ..Default::default() };
    let mut picker = Picker::new();
    picker.click(&volume, &down(10, 10), &vis, &wand, &cancel).unwrap();
    picker.click(&volume, &down(34, 10), &vis, &wand, &cancel).unwrap();
    // The search finds the third single ball and the touching pair as one region.
    let found = picker.find_similar(&volume, VoxelBox::of_dims(volume.dims()), &wand, 0.5, &cancel, None).unwrap();
    assert_eq!(found, 2);

    let objects = picker.to_objects(&volume, &cancel).unwrap();
    assert_eq!(objects[0].volume_um3, objects[0].voxels as f64 * 125.0);
    let table = ObjectTable::new(objects, &settings.rules, PICKS_NAME);
    let s = table.summary();
    assert_eq!((s.objects, s.particles, s.clumps, s.in_clumps, s.total), (4, 3, 1, 2, 5), "{:?}", table.objects());
    assert!(table.objects().iter().all(|o| !o.class.is_empty()));

    save_result(&mut store, "a", &Method::Picks, &settings, &table).unwrap();
    assert_eq!(store.result_status("a", PICKS_NAME, &settings.text()), ResultStatus::Current);
    let (_, loaded) = load_result(&store, "a", &settings).unwrap().unwrap();
    assert_eq!(loaded.summary().total, 5);

    // The same with the pair picked by hand: it counts as two.
    let mut picker = Picker::new();
    for (x, y) in [(10, 10), (34, 10), (10, 34), (30, 34), (37, 34)] {
        picker.click(&volume, &down(x, y), &vis, &wand, &cancel).unwrap();
    }
    let table = ObjectTable::new(picker.to_objects(&volume, &cancel).unwrap(), &settings.rules, PICKS_NAME);
    let s = table.summary();
    assert_eq!((s.objects, s.total, s.to_review), (4, 5, 0));
    assert!(table.objects().iter().all(|o| o.state == ObjectState::Picked));
}
