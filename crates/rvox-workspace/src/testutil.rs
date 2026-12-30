//! Small made-up scans and results for the tests.

use crate::Workspace;
use rvox_core::{
    ClassDef, ClassifierRef, FeatureSet, Forest, ForestNode, LEAF, PixelClassifier, RESULT_SUMMARY_FILE, ResultRef,
    ResultSummary, ReviewStatus, TrainingInfo,
};
use std::path::Path;

/// One slice of 6 x 5 grey pixels.
pub fn write_slice(path: &Path) {
    image::DynamicImage::ImageLuma8(image::GrayImage::from_pixel(6, 5, image::Luma([50u8]))).save(path).unwrap();
}

/// A folder with `n` slices and, when a voxel size is given, a reconstruction log.
pub fn make_slices(folder: &Path, prefix: &str, n: u32, voxel_um: Option<f64>) {
    std::fs::create_dir_all(folder).unwrap();
    for i in 0..n {
        write_slice(&folder.join(format!("{prefix}{i:04}.png")));
    }
    if let Some(v) = voxel_um {
        std::fs::write(folder.join(format!("{prefix}.log")), format!("[Reconstruction]\nPixel Size (um)={v}\n")).unwrap();
    }
}

/// A workspace with the scans `names` (voxel size 2.5 um, 3 slices); the ids are the names.
pub fn workspace(names: &[&str]) -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Workspace::create(&dir.path().join("p"), "demo", Some(25.0)).unwrap();
    for (i, name) in names.iter().enumerate() {
        let scan = dir.path().join("scans").join(name);
        // another number of slices per scan: the data differ, so no "same data" warning
        make_slices(&scan, "s_", 3 + i as u32, Some(2.5));
        assert_eq!(w.add_scan(&scan).unwrap(), *name);
    }
    (dir, w)
}

pub fn classifier(w: &mut Workspace, name: &str) -> ClassifierRef {
    w.store_mut()
        .add_classifier(&PixelClassifier {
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
            trained_voxel_um: 2.5,
            training: TrainingInfo::default(),
            neighbours: Default::default(),
            second: None,
        })
        .unwrap()
}

/// A summary with `total` particles and nothing else.
pub fn summary(total: u32) -> ResultSummary {
    ResultSummary { objects: total, particles: total, total, ..Default::default() }
}

/// Commit a result (rules text "r") of a classifier, or a pick result, with a summary.
pub fn add_result(w: &mut Workspace, scan: &str, c: Option<&ClassifierRef>, s: Option<&ResultSummary>) -> ResultRef {
    let store = w.store_mut();
    let r = match c {
        Some(c) => store.begin_result(scan, c, "r").unwrap(),
        None => store.begin_pick_result(scan, "r").unwrap(),
    };
    let file = store.resolve_file(&r.objects_file).unwrap().with_file_name(RESULT_SUMMARY_FILE);
    if let Some(s) = s {
        std::fs::write(file, serde_json::to_string(s).unwrap()).unwrap();
    }
    store.commit_result(r.clone()).unwrap();
    r
}

pub fn review(w: &mut Workspace, scan: &str) {
    w.store_mut().set_review(scan, ReviewStatus::Reviewed).unwrap();
}
