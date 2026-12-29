//! Classifier files (JSON).

use crate::validate::validate;
use rvox_core::{Error, PixelClassifier, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Check that the parts of a classifier fit together.
fn check(c: &PixelClassifier) -> Result<()> {
    validate(&c.forest)?;
    if c.classes.len() != c.forest.num_classes as usize {
        return Err(Error::invalid(format!(
            "classifier has {} class names, the forest has {} classes",
            c.classes.len(),
            c.forest.num_classes
        )));
    }
    if c.features.channels() != c.forest.num_features as usize {
        return Err(Error::invalid(format!(
            "classifier has {} feature channels, the forest needs {}",
            c.features.channels(),
            c.forest.num_features
        )));
    }
    // JSON cannot hold "not a number" or infinity: such a file could not be read back.
    let finite = c.trained_voxel_um.is_finite()
        && c.training.seconds.is_finite()
        && c.features.features.iter().all(|f| f.sigma_vox.is_finite());
    if !finite {
        return Err(Error::invalid("classifier holds a number that is not finite"));
    }
    Ok(())
}

/// Write to a new file in the same folder, then rename it over `path`, so that `path` holds
/// either the old content or the complete new content.
fn write_then_rename(path: &Path, bytes: &[u8]) -> Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let name = path.file_name().ok_or_else(|| Error::invalid(format!("not a file path: {}", path.display())))?;
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{}.{}.{unique}.tmp", name.to_string_lossy(), std::process::id()));
    let written = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    written.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(path, e)
    })
}

/// Save a classifier as JSON (written to a temporary file, then renamed). A classifier that
/// could not be loaded again is refused.
pub fn save_classifier(path: &Path, c: &PixelClassifier) -> Result<()> {
    check(c)?;
    let bytes = serde_json::to_vec(c).map_err(|e| Error::other(format!("cannot encode the classifier: {e}")))?;
    write_then_rename(path, &bytes)
}

/// Read a classifier file and check it ([`validate`], and class names and feature channels
/// must match the forest).
pub fn load_classifier(path: &Path) -> Result<PixelClassifier> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    let c: PixelClassifier = serde_json::from_slice(&bytes)
        .map_err(|e| Error::invalid(format!("{}: not a classifier file ({e})", path.display())))?;
    check(&c).map_err(|e| Error::invalid(format!("{}: {e}", path.display())))?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{ClassDef, FeatureKind, FeatureSet, FeatureSpec, Forest, ForestNode, LEAF, Neighbourhood, TrainingInfo};

    fn classifier() -> PixelClassifier {
        let leaf = |row| ForestNode { feature: LEAF, threshold: 0.0, left: row, right: 0 };
        PixelClassifier {
            name: "c".into(),
            version: 3,
            classes: ["a", "b"].map(|n| ClassDef { name: n.into(), color: [1, 2, 3] }).to_vec(),
            features: FeatureSet {
                version: 0,
                neighbourhood: Neighbourhood::Volume3D,
                features: vec![FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.6 }],
            },
            forest: Forest {
                num_classes: 2,
                num_features: 1,
                tree_roots: vec![0],
                nodes: vec![ForestNode { feature: 0, threshold: 0.1 + 0.2, left: 1, right: 2 }, leaf(0), leaf(1)],
                leaf_probs: vec![1.0 / 3.0, 2.0 / 3.0, 1.0, 0.0],
            },
            trained_voxel_um: 2.5,
            training: TrainingInfo {
                samples_per_class: vec![4, 5],
                datasets: vec!["scan_01".into()],
                oob_accuracy: Some(0.875),
                seconds: 0.25,
            },
            neighbours: Default::default(),
        }
    }

    #[test]
    fn save_and_load_round_trip_replaces_and_leaves_no_temp_file() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("sub folder").join("c.json");
        let mut c = classifier();
        save_classifier(&path, &c).unwrap();
        assert_eq!(load_classifier(&path).unwrap(), c);
        c.version = 4;
        save_classifier(&path, &c).unwrap();
        assert_eq!(load_classifier(&path).unwrap(), c);
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn bad_classifiers_are_not_saved_or_loaded() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("c.json");
        type Break = fn(&mut PixelClassifier);
        let cases: [Break; 5] = [
            |c| c.forest.nodes[0].left = 0,
            |c| c.classes.truncate(1),
            |c| c.features.features.clear(),
            |c| c.trained_voxel_um = f64::NAN,
            |c| c.features.features[0].sigma_vox = f32::INFINITY,
        ];
        for break_it in cases {
            let mut c = classifier();
            break_it(&mut c);
            assert!(save_classifier(&path, &c).is_err());
            assert!(!path.exists());
        }
        // a broken file that did not come from `save_classifier`
        let mut c = classifier();
        c.forest.nodes[0].right = 99;
        std::fs::write(&path, serde_json::to_vec(&c).unwrap()).unwrap();
        assert!(matches!(load_classifier(&path), Err(Error::Invalid(_))));
        std::fs::write(&path, b"{ not json").unwrap();
        assert!(matches!(load_classifier(&path), Err(Error::Invalid(_))));
        assert!(matches!(load_classifier(&d.path().join("missing.json")), Err(Error::Io { .. })));
        // a folder cannot be replaced by a file; the temporary file is removed
        let folder = d.path().join("folder");
        std::fs::create_dir_all(folder.join("x")).unwrap();
        assert!(matches!(save_classifier(&folder, &classifier()), Err(Error::Io { .. })));
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2);
    }
}
