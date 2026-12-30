//! Small made-up scan folders for the tests.

use crate::ProjectStore;
use rvox_core::{ClassDef, Dims, FeatureSet, Forest, ForestNode, LEAF, PixelClassifier, TrainingInfo};
use std::path::Path;

/// A folder with `slices` small "slice" files (100 bytes each) and a log.
pub fn make_scan(folder: &Path, slices: u32) {
    std::fs::create_dir_all(folder).unwrap();
    for i in 0..slices {
        std::fs::write(folder.join(format!("slice_{i:04}.raw")), [i as u8; 100]).unwrap();
    }
    std::fs::write(folder.join("slice.log"), "voxel size = 2.5\n").unwrap();
}

pub fn copy_scan(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

/// A temporary folder with a project `p.rvoxproj` and the scans `names` next to it.
/// The dataset ids are the names.
pub fn project_with(names: &[&str]) -> (tempfile::TempDir, ProjectStore) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ProjectStore::create(&dir.path().join("p"), "demo").unwrap();
    for name in names {
        let scan = dir.path().join("scans").join(name);
        make_scan(&scan, 3);
        store.add_dataset(&scan, Dims::new(4, 4, 3), [2.5; 3]).unwrap();
    }
    (dir, store)
}

/// The smallest possible classifier: one tree, one leaf.
pub fn classifier(name: &str) -> PixelClassifier {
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
        trained_voxel_um: 2.5,
        training: TrainingInfo::default(),
        neighbours: Default::default(),
        second: None,
    }
}
