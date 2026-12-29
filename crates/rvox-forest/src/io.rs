//! Classifier files (JSON).
//!
//! A classifier with a second pass is stored under the key `two_pass`, and its first key,
//! `forest`, holds a sentence in place of a forest ([`TWO_PASS_NOTE`]). A program without the
//! second pass (RVox 0.3.0 and older) stops at that key and shows the sentence in its error
//! message; it can never use the first forest alone and give other classes without a word.

use crate::validate::validate;
use rvox_core::{Error, FeatureKind, PixelClassifier, Result, SecondPass};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// What an older program shows when it opens a classifier with two passes.
const TWO_PASS_NOTE: &str = "This classifier has a second pass. It needs RVox 0.4.0 or newer";

/// The file of a classifier with a second pass. The order of the fields matters: an older
/// program reads `forest` first.
#[derive(Serialize)]
struct TwoPassFile<'a> {
    forest: &'a str,
    two_pass: &'a PixelClassifier,
}

/// The same file, to read it.
#[derive(Deserialize)]
struct StoredTwoPass {
    two_pass: PixelClassifier,
}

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
    match c.second_in_use() {
        Some(second) => check_second(c, second),
        None if c.neighbours.second_pass() => Err(Error::invalid("the second pass of the classifier is not trained")),
        None => Ok(()),
    }
}

fn check_second(c: &PixelClassifier, second: &SecondPass) -> Result<()> {
    validate(&second.forest)?;
    let wanted = c.features.channels() + SecondPass::context_channels(&second.context, c.classes.len());
    if second.forest.num_classes != c.forest.num_classes || second.forest.num_features as usize != wanted {
        return Err(Error::invalid(format!(
            "the second pass has {} classes and {} channels, the classifier needs {} and {wanted}",
            second.forest.num_classes, second.forest.num_features, c.forest.num_classes
        )));
    }
    let usable = |f: &rvox_core::FeatureSpec| f.kind == FeatureKind::Smoothed && f.sigma_vox.is_finite();
    if !second.context.features.iter().all(usable) || second.context.neighbourhood != c.features.neighbourhood || second.first_trees == 0 || !second.seconds.is_finite() {
        return Err(Error::invalid("the second pass of the classifier has features that this program does not know"));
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
/// could not be loaded again is refused. A second pass that the setting does not use is left out.
pub fn save_classifier(path: &Path, c: &PixelClassifier) -> Result<()> {
    check(c)?;
    let bytes = if c.second_in_use().is_some() {
        serde_json::to_vec(&TwoPassFile { forest: TWO_PASS_NOTE, two_pass: c })
    } else if c.second.is_some() {
        serde_json::to_vec(&PixelClassifier { second: None, ..c.clone() })
    } else {
        serde_json::to_vec(c)
    };
    let bytes = bytes.map_err(|e| Error::other(format!("cannot encode the classifier: {e}")))?;
    write_then_rename(path, &bytes)
}

/// Read a classifier file and check it ([`validate`], and class names and feature channels
/// must match the forest).
pub fn load_classifier(path: &Path) -> Result<PixelClassifier> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    let read = if bytes.starts_with(br#"{"forest":""#) {
        serde_json::from_slice::<StoredTwoPass>(&bytes).map(|f| f.two_pass)
    } else {
        serde_json::from_slice(&bytes)
    };
    let c = read.map_err(|e| Error::invalid(format!("{}: not a classifier file ({e})", path.display())))?;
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
            second: None,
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

    /// The classifier with a second pass: its forest has the channel of the first pass and the
    /// four of the one vote image.
    fn two_passes() -> PixelClassifier {
        let mut c = classifier();
        c.neighbours.mode = rvox_core::NeighbourUse::SecondPass;
        let mut forest = c.forest.clone();
        forest.num_features = 5;
        forest.nodes[0].feature = 4;
        let context = SecondPass::new_context(Neighbourhood::Volume3D);
        c.second = Some(SecondPass { first_trees: 1, context, forest, held_out_accuracy: Some(0.75), seconds: 1.5, datasets: vec!["scan_01".into()] });
        c
    }

    #[test]
    fn a_second_pass_is_stored_and_an_old_program_says_why_it_cannot_read_it() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("c.json");
        let c = two_passes();
        save_classifier(&path, &c).unwrap();
        assert_eq!(load_classifier(&path).unwrap(), c);

        // How RVox 0.3.0 reads a classifier: these fields, unknown ones are skipped.
        #[derive(Debug, Deserialize)]
        #[allow(dead_code)]
        struct Old {
            name: String,
            version: u32,
            classes: Vec<ClassDef>,
            features: FeatureSet,
            forest: Forest,
            trained_voxel_um: f64,
            training: TrainingInfo,
        }
        let error = serde_json::from_slice::<Old>(&std::fs::read(&path).unwrap()).unwrap_err().to_string();
        assert!(error.contains("It needs RVox 0.4.0 or newer"), "{error}");

        // With the setting Off the file is that of one pass, for the old program too.
        let off = PixelClassifier { neighbours: Default::default(), ..c.clone() };
        save_classifier(&path, &off).unwrap();
        serde_json::from_slice::<Old>(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(load_classifier(&path).unwrap(), PixelClassifier { second: None, ..off });

        // A second pass that is not trained, or does not fit, is refused.
        for broken in [
            PixelClassifier { second: None, ..c.clone() },
            { let mut b = c.clone(); if let Some(s) = &mut b.second { s.forest.num_features = 4 }; b },
            { let mut b = c.clone(); if let Some(s) = &mut b.second { s.context.features[0].sigma_vox = f32::NAN }; b },
        ] {
            assert!(save_classifier(&path, &broken).is_err());
        }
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
