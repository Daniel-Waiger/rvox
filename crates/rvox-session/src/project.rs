//! Project files (`.rvox.json`).

use crate::util::{atomic_write, merge_over_default, relative_to};
use rvox_core::{Error, PROJECT_VERSION, Project, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Extra top-level JSON field holding the dataset path relative to the project file.
pub const RELATIVE_FIELD: &str = "dataset_relative_path";

fn parent_dir(path: &Path) -> &Path {
    path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

/// Save `project` as pretty JSON, atomically. The dataset path is stored as
/// given, plus (field `dataset_relative_path`) relative to the project file
/// when that is possible.
pub fn save_project(path: &Path, project: &Project) -> Result<()> {
    let mut v = serde_json::to_value(project).map_err(|e| Error::other(e.to_string()))?;
    if let (Some(ds), Value::Object(m)) = (&project.dataset, &mut v)
        && let Some(rel) = relative_to(&ds.path, parent_dir(path))
    {
        m.insert(RELATIVE_FIELD.into(), Value::String(rel.to_string_lossy().into_owned()));
    }
    let text = serde_json::to_string_pretty(&v).map_err(|e| Error::other(e.to_string()))?;
    atomic_write(path, text.as_bytes())?;
    log::info!("saved project {}", path.display());
    Ok(())
}

/// Load a project tolerantly: missing fields get defaults, unknown fields are
/// ignored, a newer `version` loads with a warning, and if the stored dataset
/// path is gone the relative one (next to the project file) is tried.
pub fn load_project(path: &Path) -> Result<Project> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    let stored: Value =
        serde_json::from_str(&text).map_err(|e| Error::invalid(format!("{}: not valid JSON: {e}", path.display())))?;
    if !stored.is_object() {
        return Err(Error::invalid(format!("{}: not a project file (expected a JSON object)", path.display())));
    }
    let mut project: Project = merge_over_default(&stored, "project")?;
    if project.version > PROJECT_VERSION {
        log::warn!(
            "project {} has newer version {} (this build understands {}); loading best-effort",
            path.display(),
            project.version,
            PROJECT_VERSION
        );
    } else if project.version < PROJECT_VERSION {
        migrate(&mut project);
    }
    if let Some(ds) = &mut project.dataset
        && !ds.path.exists()
    {
        match stored.get(RELATIVE_FIELD).and_then(Value::as_str) {
            Some(rel) => {
                let cand: PathBuf = parent_dir(path).join(rel);
                if cand.exists() {
                    log::info!("dataset {} missing; using relative path {}", ds.path.display(), cand.display());
                    ds.path = cand;
                } else {
                    log::warn!("dataset not found at {} nor {}", ds.path.display(), cand.display());
                }
            }
            None => log::warn!("dataset not found at {}", ds.path.display()),
        }
    }
    Ok(project)
}

/// Migration hook for older project versions (identity for now).
fn migrate(p: &mut Project) {
    log::info!("migrating project from version {} to {}", p.version, PROJECT_VERSION);
    p.version = PROJECT_VERSION;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{DatasetRef, LoadOptions};

    fn with_dataset(p: PathBuf) -> Project {
        Project { dataset: Some(DatasetRef { path: p, load: LoadOptions::default() }), ..Default::default() }
    }

    #[test]
    fn round_trip() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("scan");
        std::fs::create_dir(&data).unwrap();
        let mut p = with_dataset(data);
        p.camera.distance = 3.5;
        let f = d.path().join("a.rvox.json");
        save_project(&f, &p).unwrap();
        assert_eq!(load_project(&f).unwrap(), p);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v[RELATIVE_FIELD], "scan");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2);
    }

    #[test]
    fn missing_unknown_and_future() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.rvox.json");
        std::fs::write(&f, r#"{"version": 99, "mystery": {"a": 1}, "camera": {"distance": 7.0}}"#).unwrap();
        let p = load_project(&f).unwrap();
        assert_eq!(p.version, 99);
        assert_eq!(p.camera.distance, 7.0);
        assert_eq!(p.render, Default::default());
        std::fs::write(&f, "{}").unwrap();
        assert_eq!(load_project(&f).unwrap(), Project::default());
        // wrong type in one field falls back to default for that field only
        std::fs::write(&f, r#"{"camera": "oops", "render": {"quality": 0.25}}"#).unwrap();
        let p = load_project(&f).unwrap();
        assert_eq!(p.camera, Default::default());
        assert_eq!(p.render.quality, 0.25);
    }

    #[test]
    fn bad_files_error() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.rvox.json");
        assert!(load_project(&f).is_err());
        std::fs::write(&f, "not json").unwrap();
        assert!(load_project(&f).is_err());
        std::fs::write(&f, "[1]").unwrap();
        assert!(load_project(&f).is_err());
    }

    #[test]
    fn relative_fallback_after_move() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        std::fs::create_dir_all(a.join("scan")).unwrap();
        let f = a.join("p.rvox.json");
        save_project(&f, &with_dataset(a.join("scan"))).unwrap();
        let b = d.path().join("b");
        std::fs::rename(&a, &b).unwrap();
        let p = load_project(&b.join("p.rvox.json")).unwrap();
        assert_eq!(p.dataset.unwrap().path, b.join("scan"));
    }
}
