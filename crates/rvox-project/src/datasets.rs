//! Scans, group factors, blind names and the resolution report.

use crate::files::{is_safe_id, safe_id};
use crate::fingerprint::fingerprint;
use crate::store::ProjectStore;
use rvox_core::{DatasetEntry, Dims, Error, Factor, ResolutionCheck, Result, resolution_check};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// Whether the source data of a dataset is where the project says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceStatus {
    Found,
    Missing,
    /// The path exists but the fingerprint differs.
    Changed,
}

/// Absolute path without `.` and `..` parts (text rule only, links are not followed).
fn clean_absolute(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path).map_err(|e| Error::io(path, e))?;
    let mut out = PathBuf::new();
    for c in absolute.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    Ok(out)
}

fn same_component(a: &Component, b: &Component) -> bool {
    if cfg!(windows) {
        a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// How a scan path is written into the project: relative to the project folder (with `/`)
/// when the scan is inside the folder that contains the project, else absolute. Both
/// arguments must come from [`clean_absolute`].
fn stored_form(scan: &Path, folder: &Path) -> Result<PathBuf> {
    let not_text = || Error::unsupported(format!("path is not valid text: {}", scan.display()));
    let s: Vec<Component> = scan.components().collect();
    let f: Vec<Component> = folder.components().collect();
    let common = s.iter().zip(&f).take_while(|(a, b)| same_component(a, b)).count();
    if common + 1 < f.len() {
        scan.to_str().ok_or_else(not_text)?;
        return Ok(scan.to_path_buf());
    }
    let mut parts = vec![".."; f.len() - common];
    for c in &s[common..] {
        parts.push(c.as_os_str().to_str().ok_or_else(not_text)?);
    }
    Ok(PathBuf::from(if parts.is_empty() { ".".to_string() } else { parts.join("/") }))
}

/// The absolute path of a stored scan path.
fn source_path(folder: &Path, stored: &Path) -> PathBuf {
    let text = stored.to_string_lossy();
    // A Windows path (drive letter or network share) read on another system stays as it is.
    let windows_absolute = text.starts_with("\\\\") || text.as_bytes().get(1) == Some(&b':');
    if stored.is_absolute() || stored.has_root() || windows_absolute {
        return stored.to_path_buf();
    }
    // Part by part, so that the result has the separators of this system and no "..".
    let mut out = folder.to_path_buf();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            p => out.push(p),
        }
    }
    out
}

/// Compare the data at `path` with a stored fingerprint (empty = only existence counts).
fn status_of(path: &Path, stored: &str) -> Result<SourceStatus> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(SourceStatus::Missing),
        Err(e) => return Err(Error::io(path, e)),
        Ok(_) if stored.is_empty() => return Ok(SourceStatus::Found),
        Ok(_) => {}
    }
    match fingerprint(path) {
        Ok(now) if now == stored => Ok(SourceStatus::Found),
        // Invalid: the folder has no files any more.
        Ok(_) | Err(Error::Invalid(_)) => Ok(SourceStatus::Changed),
        Err(Error::NotFound(_)) => Ok(SourceStatus::Missing),
        Err(e) => Err(e),
    }
}

impl ProjectStore {
    fn dataset_index(&self, id: &str) -> Result<usize> {
        self.project
            .datasets
            .iter()
            .position(|d| d.id == id)
            .ok_or_else(|| Error::NotFound(format!("no dataset {id:?} in the project")))
    }

    fn factor_index(&self, name: &str) -> Result<usize> {
        self.project
            .factors
            .iter()
            .position(|f| f.name == name)
            .ok_or_else(|| Error::NotFound(format!("no factor {name:?} in the project")))
    }

    /// Add a scan (folder or volume file) and return its new id.
    ///
    /// The id comes from the last part of the path ([`safe_id`]), with `_2`, `_3`, ... when
    /// it is taken, also by label or result files of a removed dataset (so that a new scan
    /// never picks up old labels). Error when the scan does not exist, a size is 0 or a
    /// voxel size is not a positive number. A warning is added when another dataset has the
    /// same data.
    pub fn add_dataset(&mut self, source: &Path, dims: Dims, voxel_um: [f64; 3]) -> Result<String> {
        if dims.as_array().contains(&0) {
            return Err(Error::invalid(format!("empty volume: {} x {} x {}", dims.x, dims.y, dims.z)));
        }
        if !voxel_um.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err(Error::invalid(format!("voxel size must be positive: {voxel_um:?} um")));
        }
        let source = clean_absolute(source)?;
        let print = fingerprint(&source)?;
        let stored = stored_form(&source, &self.folder)?;

        let base = safe_id(&source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        let mut id = base.clone();
        let mut n = 1;
        loop {
            let used = self.project.datasets.iter().any(|d| d.id == id);
            if !used && !self.labels_path(&id).exists() && !self.folder.join("results").join(&id).exists() {
                break;
            }
            if !used {
                self.warn(format!("the project still has files of an earlier dataset {id:?}; they are not used for the new scan"));
            }
            n += 1;
            id = format!("{base}_{n}");
        }
        if let Some(other) = self.project.datasets.iter().find(|d| d.fingerprint == print) {
            let message = format!("dataset {id:?} looks like the same data as {:?}", other.id);
            self.warn(message);
        }
        self.project.datasets.push(DatasetEntry {
            id: id.clone(),
            path: stored,
            fingerprint: print,
            dims,
            voxel_um,
            user_resolution_um: None,
            levels: BTreeMap::new(),
            notes: String::new(),
        });
        Ok(id)
    }

    /// Take a dataset and its result entries out of the project. Label and result files stay
    /// on disk; the warnings name them.
    pub fn remove_dataset(&mut self, id: &str) -> Result<()> {
        let i = self.dataset_index(id)?;
        self.project.datasets.remove(i);
        self.project.results.retain(|r| r.dataset_id != id);
        // A draft is work in progress on a scan of the project: it goes with the scan.
        if let Err(e) = self.remove_draft(id) {
            self.warn(format!("the draft of dataset {id:?} was not removed: {e}"));
        }
        if self.has_labels(id) {
            let message = format!("removed dataset {id:?}; its labels were kept: {}", self.labels_path(id).display());
            self.warn(message);
        }
        let results = self.folder.join("results").join(safe_id(id));
        if is_safe_id(id) && results.exists() {
            self.warn(format!("removed dataset {id:?}; its result files were kept: {}", results.display()));
        }
        Ok(())
    }

    pub fn dataset(&self, id: &str) -> Option<&DatasetEntry> {
        self.project.datasets.iter().find(|d| d.id == id)
    }

    /// Absolute path of the source data of a dataset.
    pub fn dataset_path(&self, id: &str) -> Option<PathBuf> {
        self.dataset(id).map(|d| source_path(&self.folder, &d.path))
    }

    /// Point a dataset to another place (moved or renamed data).
    ///
    /// `Missing`: nothing exists there, the dataset is unchanged. `Found`: the data match.
    /// `Changed`: the path is stored, but the old fingerprint is kept, so the dataset stays
    /// "changed" until [`accept_source`](Self::accept_source).
    pub fn relink(&mut self, id: &str, new_source: &Path) -> Result<SourceStatus> {
        let i = self.dataset_index(id)?;
        let source = clean_absolute(new_source)?;
        let status = status_of(&source, &self.project.datasets[i].fingerprint)?;
        if status != SourceStatus::Missing {
            self.project.datasets[i].path = stored_form(&source, &self.folder)?;
            if self.project.datasets[i].fingerprint.is_empty() {
                self.project.datasets[i].fingerprint = fingerprint(&source)?;
            }
        }
        Ok(status)
    }

    /// Declare the data now on disk to be the data of this dataset (new fingerprint). Use
    /// only when the user confirms it: old labels and results may no longer fit.
    pub fn accept_source(&mut self, id: &str) -> Result<()> {
        let i = self.dataset_index(id)?;
        let path = source_path(&self.folder, &self.project.datasets[i].path);
        self.project.datasets[i].fingerprint = fingerprint(&path)?;
        Ok(())
    }

    /// Is the data of a dataset there, and unchanged?
    pub fn check_source(&self, id: &str) -> Result<SourceStatus> {
        let d = &self.project.datasets[self.dataset_index(id)?];
        status_of(&source_path(&self.folder, &d.path), &d.fingerprint)
    }

    /// [`check_source`](Self::check_source) for every dataset, in project order. Data that
    /// cannot be read (for example a share that is offline) count as `Missing`.
    pub fn check_sources(&self) -> Vec<(String, SourceStatus)> {
        self.project
            .datasets
            .iter()
            .map(|d| {
                let status = status_of(&source_path(&self.folder, &d.path), &d.fingerprint).unwrap_or_else(|e| {
                    log::warn!("{}: {e}", d.id);
                    SourceStatus::Missing
                });
                (d.id.clone(), status)
            })
            .collect()
    }

    /// Add a factor with its levels (the list may be empty). Error for an empty or existing
    /// name and for empty or repeated levels.
    pub fn add_factor(&mut self, name: &str, levels: &[&str]) -> Result<()> {
        if name.trim().is_empty() {
            return Err(Error::invalid("the factor name is empty"));
        }
        if self.factor_index(name).is_ok() {
            return Err(Error::invalid(format!("factor {name:?} exists already")));
        }
        for (i, level) in levels.iter().enumerate() {
            if level.trim().is_empty() || levels[..i].contains(level) {
                return Err(Error::invalid(format!("factor {name:?}: empty or repeated level {level:?}")));
            }
        }
        let levels = levels.iter().map(|l| l.to_string()).collect();
        self.project.factors.push(Factor { name: name.to_string(), levels });
        Ok(())
    }

    /// Give a dataset a level of an existing factor; a new level is added to the factor.
    /// An empty `level` takes the dataset out of the factor.
    pub fn set_level(&mut self, dataset_id: &str, factor: &str, level: &str) -> Result<()> {
        let d = self.dataset_index(dataset_id)?;
        let f = self.factor_index(factor)?;
        if level.is_empty() {
            self.project.datasets[d].levels.remove(factor);
            return Ok(());
        }
        if level.trim().is_empty() {
            return Err(Error::invalid("the level is only spaces"));
        }
        if !self.project.factors[f].levels.iter().any(|l| l == level) {
            self.project.factors[f].levels.push(level.to_string());
        }
        self.project.datasets[d].levels.insert(factor.to_string(), level.to_string());
        Ok(())
    }

    /// Rename a level and return the number of datasets changed. When `to` exists already,
    /// the two levels are merged.
    pub fn rename_level(&mut self, factor: &str, from: &str, to: &str) -> Result<usize> {
        let f = self.factor_index(factor)?;
        if to.trim().is_empty() {
            return Err(Error::invalid("the new level name is empty"));
        }
        let levels = &mut self.project.factors[f].levels;
        let Some(i) = levels.iter().position(|l| l == from) else {
            return Err(Error::NotFound(format!("factor {factor:?} has no level {from:?}")));
        };
        if from == to {
            return Ok(0);
        }
        if levels.iter().any(|l| l == to) {
            levels.remove(i);
        } else {
            levels[i] = to.to_string();
        }
        let mut changed = 0;
        for d in &mut self.project.datasets {
            if let Some(level) = d.levels.get_mut(factor)
                && level == from
            {
                *level = to.to_string();
                changed += 1;
            }
        }
        Ok(changed)
    }

    /// Rename a factor and return the number of datasets that have a level of it. The
    /// datasets keep their levels. Error for an unknown factor and for a new name that is
    /// empty or that another factor has.
    pub fn rename_factor(&mut self, from: &str, to: &str) -> Result<usize> {
        let f = self.factor_index(from)?;
        if to.trim().is_empty() {
            return Err(Error::invalid("the new factor name is empty"));
        }
        if from == to {
            return Ok(0);
        }
        if self.factor_index(to).is_ok() {
            return Err(Error::invalid(format!("factor {to:?} exists already")));
        }
        self.project.factors[f].name = to.to_string();
        let mut changed = 0;
        for d in &mut self.project.datasets {
            if let Some(level) = d.levels.remove(from) {
                d.levels.insert(to.to_string(), level);
                changed += 1;
            }
        }
        Ok(changed)
    }

    /// Remove a level of a factor and return the number of datasets that had it. Those
    /// datasets go to the level `move_to`, or leave the factor when it is `None`. Error for
    /// an unknown factor or level, and when `move_to` is not another level of the factor.
    /// Datasets, labels and results are not removed.
    pub fn remove_level(&mut self, factor: &str, level: &str, move_to: Option<&str>) -> Result<usize> {
        let f = self.factor_index(factor)?;
        let levels = &self.project.factors[f].levels;
        let Some(i) = levels.iter().position(|l| l == level) else {
            return Err(Error::NotFound(format!("factor {factor:?} has no level {level:?}")));
        };
        if let Some(to) = move_to
            && (to == level || !levels.iter().any(|l| l == to))
        {
            return Err(Error::invalid(format!("factor {factor:?} has no other level {to:?}")));
        }
        self.project.factors[f].levels.remove(i);
        let mut changed = 0;
        for d in &mut self.project.datasets {
            if d.levels.get(factor).is_some_and(|l| l == level) {
                match move_to {
                    Some(to) => d.levels.insert(factor.to_string(), to.to_string()),
                    None => d.levels.remove(factor),
                };
                changed += 1;
            }
        }
        Ok(changed)
    }

    /// Remove a factor and return the number of datasets that had a level of it. Datasets,
    /// labels and results are not removed; the datasets only lose their level of this factor.
    pub fn remove_factor(&mut self, name: &str) -> Result<usize> {
        let f = self.factor_index(name)?;
        self.project.factors.remove(f);
        Ok(self.project.datasets.iter_mut().filter_map(|d| d.levels.remove(name)).count())
    }

    /// The datasets of each level of a factor, in level order (a level without datasets has
    /// an empty list). Datasets without a level come last under `""`. Empty for an unknown
    /// factor.
    pub fn groups(&self, factor: &str) -> Vec<(String, Vec<String>)> {
        let Ok(f) = self.factor_index(factor) else {
            return Vec::new();
        };
        let mut out: Vec<(String, Vec<String>)> =
            self.project.factors[f].levels.iter().map(|l| (l.clone(), Vec::new())).collect();
        let mut without = Vec::new();
        for d in &self.project.datasets {
            match d.levels.get(factor) {
                Some(level) => match out.iter_mut().find(|(l, _)| l == level) {
                    Some((_, ids)) => ids.push(d.id.clone()),
                    // A level that the factor does not list (see `validate`).
                    None => out.push((level.clone(), vec![d.id.clone()])),
                },
                None => without.push(d.id.clone()),
            }
        }
        if !without.is_empty() {
            out.push((String::new(), without));
        }
        out
    }

    /// Neutral names for blind work: dataset id -> `"Scan 01"`, `"Scan 02"`, ...
    ///
    /// The order is a fixed shuffle: each id gets the number `h = BLAKE3(id)`, a value that
    /// looks random but is always the same for the same id; the datasets are numbered in
    /// the order of `h`. So the names show neither the groups nor the order of adding, and
    /// the same set of datasets always gets the same names. Adding or removing a dataset
    /// can move later numbers by one.
    pub fn blind_names(&self) -> BTreeMap<String, String> {
        let mut order: Vec<([u8; 32], &str)> = self
            .project
            .datasets
            .iter()
            .map(|d| (*blake3::hash(format!("rvox-blind-1\0{}", d.id).as_bytes()).as_bytes(), d.id.as_str()))
            .collect();
        order.sort();
        let width = order.len().to_string().len().max(2);
        order.iter().enumerate().map(|(i, (_, id))| (id.to_string(), format!("Scan {:0width$}", i + 1))).collect()
    }

    /// [`resolution_check`] of every dataset for the project's target object, in project
    /// order. Empty when no target is set.
    ///
    /// Formula: `voxels_across = diameter / (smallest voxel edge * decimation)`, all in
    /// micrometres: how many voxels lie side by side across the smallest object. Example:
    /// 25 um object, voxels 2.5 x 2.5 x 5 um, decimation 2: `25 / (2.5 * 2) = 5`. The
    /// smallest edge is the best case when the voxels are not cubes.
    pub fn resolution_report(&self, decimation: u32) -> Vec<(String, ResolutionCheck)> {
        let Some(target) = self.project.target else {
            return Vec::new();
        };
        self.project
            .datasets
            .iter()
            .map(|d| {
                let edge = d.voxel_um.iter().copied().fold(f64::INFINITY, f64::min);
                (d.id.clone(), resolution_check(target.diameter_um, edge, decimation))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{make_scan, project_with};
    use rvox_core::{ResolutionLevel, TargetObject};

    const DIMS: Dims = Dims::new(4, 4, 3);

    #[test]
    fn ids_are_safe_and_unique() {
        let (dir, mut s) = project_with(&[]);
        let mut add = |sub: &str| {
            let scan = dir.path().join(sub).join("My Scan");
            make_scan(&scan, 3);
            s.add_dataset(&scan, DIMS, [1.0; 3]).unwrap()
        };
        assert_eq!(add("a"), "my_scan");
        assert_eq!(add("b"), "my_scan_2");
        assert_eq!(add("c"), "my_scan_3");
        // the same data is noticed
        assert_eq!(s.warnings().len(), 2);
        // a removed id with left-over labels is not used again
        std::fs::write(s.labels_path("my_scan"), "x").unwrap();
        s.remove_dataset("my_scan").unwrap();
        assert_eq!(s.add_dataset(&dir.path().join("a").join("My Scan"), DIMS, [1.0; 3]).unwrap(), "my_scan_4");
        assert!(s.warnings().iter().any(|w| w.contains("labels were kept")));
        // a single volume file
        let file = dir.path().join("Volume.raw");
        std::fs::write(&file, [1u8; 48]).unwrap();
        assert_eq!(s.add_dataset(&file, DIMS, [1.0; 3]).unwrap(), "volume_raw");
    }

    #[test]
    fn bad_input_is_refused() {
        let (dir, mut s) = project_with(&["a"]);
        let scan = dir.path().join("scans").join("a");
        assert!(s.add_dataset(&dir.path().join("nope"), DIMS, [1.0; 3]).is_err());
        assert!(s.add_dataset(&scan, Dims::new(0, 1, 1), [1.0; 3]).is_err());
        assert!(s.add_dataset(&scan, DIMS, [f64::NAN, 1.0, 1.0]).is_err());
        assert!(s.add_dataset(&scan, DIMS, [1.0, 0.0, 1.0]).is_err());
        assert_eq!(s.project().datasets.len(), 1);
        assert!(s.remove_dataset("b").is_err());
        assert!(s.check_source("b").is_err());
        assert!(s.relink("b", &scan).is_err());
        assert!(s.accept_source("b").is_err());
        assert!(s.dataset("b").is_none() && s.dataset_path("b").is_none());
    }

    #[test]
    fn stored_paths_are_relative_inside_the_parent_folder() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("work");
        let mut s = ProjectStore::create(&home.join("p"), "p").unwrap();
        let near = home.join("data").join("near");
        let inside = s.folder().join("inside");
        let far = d.path().join("elsewhere").join("far");
        for p in [&near, &inside, &far] {
            make_scan(p, 2);
        }
        let near_id = s.add_dataset(&near, DIMS, [1.0; 3]).unwrap();
        let inside_id = s.add_dataset(&inside, DIMS, [1.0; 3]).unwrap();
        // a path with ".." is cleaned
        let far_id = s.add_dataset(&home.join("..").join("elsewhere").join("far"), DIMS, [1.0; 3]).unwrap();
        assert_eq!(s.dataset(&near_id).unwrap().path.to_str(), Some("../data/near"));
        assert_eq!(s.dataset(&inside_id).unwrap().path.to_str(), Some("inside"));
        assert_eq!(s.dataset(&far_id).unwrap().path, far);
        assert_eq!(s.dataset_path(&near_id).unwrap(), near);
        assert_eq!(s.dataset_path(&inside_id).unwrap(), inside);
        assert_eq!(s.dataset_path(&far_id).unwrap(), far);
        // project and data move together: relative paths still work
        s.save().unwrap();
        let moved = d.path().join("moved");
        std::fs::rename(&home, &moved).unwrap();
        let t = ProjectStore::open(&moved.join("p.rvoxproj")).unwrap();
        assert!(t.check_sources().iter().all(|(_, st)| *st == SourceStatus::Found));
        // a Windows path on any system is left as it is
        assert_eq!(source_path(Path::new("x"), Path::new("D:\\a\\b")), Path::new("D:\\a\\b"));
    }

    #[test]
    fn missing_changed_and_relink() {
        let (dir, mut s) = project_with(&["a", "b"]);
        let scan = dir.path().join("scans").join("a");
        assert_eq!(s.check_source("a").unwrap(), SourceStatus::Found);
        let renamed = dir.path().join("scans").join("a moved");
        std::fs::rename(&scan, &renamed).unwrap();
        assert_eq!(s.check_source("a").unwrap(), SourceStatus::Missing);
        assert_eq!(
            s.check_sources(),
            vec![("a".to_string(), SourceStatus::Missing), ("b".to_string(), SourceStatus::Found)]
        );
        // relinking to nothing changes nothing
        assert_eq!(s.relink("a", &scan).unwrap(), SourceStatus::Missing);
        assert_eq!(s.relink("a", &renamed).unwrap(), SourceStatus::Found);
        assert_eq!(s.dataset_path("a").unwrap(), renamed);
        assert_eq!(s.check_source("a").unwrap(), SourceStatus::Found);
        // one slice replaced by one of another size
        std::fs::write(renamed.join("slice_0001.raw"), [0u8; 77]).unwrap();
        assert_eq!(s.check_source("a").unwrap(), SourceStatus::Changed);
        assert_eq!(s.relink("a", &renamed).unwrap(), SourceStatus::Changed);
        assert_eq!(s.check_source("a").unwrap(), SourceStatus::Changed);
        s.accept_source("a").unwrap();
        assert_eq!(s.check_source("a").unwrap(), SourceStatus::Found);
        // emptied folder
        std::fs::remove_dir_all(&renamed).unwrap();
        std::fs::create_dir(&renamed).unwrap();
        assert_eq!(s.check_source("a").unwrap(), SourceStatus::Changed);
        // without a stored fingerprint only existence counts; relink makes one
        s.project_mut().datasets[1].fingerprint.clear();
        assert_eq!(s.check_source("b").unwrap(), SourceStatus::Found);
        let b = s.dataset_path("b").unwrap();
        assert_eq!(s.relink("b", &b).unwrap(), SourceStatus::Found);
        assert_eq!(s.dataset("b").unwrap().fingerprint.len(), 64);
    }

    #[test]
    fn factors_levels_and_groups() {
        let (_d, mut s) = project_with(&["a", "b", "c"]);
        s.add_factor("Group", &["x", "y"]).unwrap();
        assert!(s.add_factor("Group", &[]).is_err());
        assert!(s.add_factor(" ", &[]).is_err());
        assert!(s.add_factor("H", &["1", "1"]).is_err());
        assert!(s.add_factor("H", &[""]).is_err());
        assert!(s.set_level("a", "Nope", "x").is_err());
        assert!(s.set_level("z", "Group", "x").is_err());
        assert!(s.set_level("a", "Group", "  ").is_err());
        s.set_level("a", "Group", "x").unwrap();
        s.set_level("b", "Group", "z").unwrap(); // new level
        assert_eq!(s.project().factors[0].levels, ["x", "y", "z"]);
        let text = |g: Vec<(String, Vec<String>)>| format!("{g:?}");
        assert_eq!(text(s.groups("Group")), r#"[("x", ["a"]), ("y", []), ("z", ["b"]), ("", ["c"])]"#);
        assert!(s.groups("Nope").is_empty());
        assert_eq!(s.rename_level("Group", "x", "control").unwrap(), 1);
        assert_eq!(s.rename_level("Group", "z", "control").unwrap(), 1); // merge
        assert_eq!(s.project().factors[0].levels, ["control", "y"]);
        assert_eq!(s.rename_level("Group", "y", "y").unwrap(), 0);
        assert!(s.rename_level("Group", "x", "q").is_err());
        assert!(s.rename_level("Group", "y", "").is_err());
        assert!(s.rename_level("Nope", "y", "q").is_err());
        assert_eq!(text(s.groups("Group")), r#"[("control", ["a", "b"]), ("y", []), ("", ["c"])]"#);
        s.set_level("a", "Group", "").unwrap();
        assert!(s.dataset("a").unwrap().levels.is_empty());
        assert!(s.validate().is_empty());
    }

    #[test]
    fn rename_and_remove_factors_and_levels() {
        let (_d, mut s) = project_with(&["a", "b", "c"]);
        s.add_factor("Group", &["x", "y", "z"]).unwrap();
        s.add_factor("Side", &["1"]).unwrap();
        for (id, level) in [("a", "x"), ("b", "x"), ("c", "y")] {
            s.set_level(id, "Group", level).unwrap();
        }
        s.set_level("a", "Side", "1").unwrap();
        let c = s.add_classifier(&crate::testutil::classifier("k")).unwrap();
        let r = s.begin_result("a", &c, "rules").unwrap();
        s.commit_result(r).unwrap();
        let results = s.project().results.clone();

        assert!(s.rename_factor("Group", "Side").is_err());
        assert!(s.rename_factor("Group", " ").is_err());
        assert!(s.rename_factor("Nope", "q").is_err());
        assert_eq!(s.rename_factor("Group", "Group").unwrap(), 0);
        assert_eq!(s.rename_factor("Group", "Treatment").unwrap(), 3);
        assert_eq!(s.dataset("a").unwrap().levels.get("Treatment").map(String::as_str), Some("x"));
        assert_eq!(s.dataset("a").unwrap().levels.get("Side").map(String::as_str), Some("1"));
        assert!(s.validate().is_empty());

        // a level with datasets: they move, or leave the factor
        assert!(s.remove_level("Treatment", "nope", None).is_err());
        assert!(s.remove_level("Treatment", "x", Some("x")).is_err());
        assert!(s.remove_level("Treatment", "x", Some("nope")).is_err());
        assert_eq!(s.project().factors[0].levels, ["x", "y", "z"]);
        assert_eq!(s.remove_level("Treatment", "x", Some("z")).unwrap(), 2);
        assert_eq!(s.dataset("b").unwrap().levels.get("Treatment").map(String::as_str), Some("z"));
        assert_eq!(s.remove_level("Treatment", "z", None).unwrap(), 2);
        assert!(s.dataset("b").unwrap().levels.is_empty());
        assert_eq!(s.project().factors[0].levels, ["y"]);

        assert_eq!(s.remove_factor("Side").unwrap(), 1);
        assert!(s.remove_factor("Side").is_err());
        assert!(s.dataset("a").unwrap().levels.is_empty());
        // no scan and no result is touched
        assert_eq!((s.project().datasets.len(), &s.project().results), (3, &results));
        assert_eq!(s.result_status("a", "k", "rules"), crate::ResultStatus::Current);
        assert!(s.validate().is_empty());
        s.save().unwrap();
        assert_eq!(crate::ProjectStore::open(s.folder()).unwrap().project(), s.project());
    }

    #[test]
    fn blind_names_are_stable_and_hide_the_groups() {
        let names: Vec<String> = (0..12).map(|i| format!("{}{}", if i < 6 { "a" } else { "b" }, i % 6)).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (_d, mut s) = project_with(&refs);
        let blind = s.blind_names();
        assert_eq!(blind.len(), 12);
        let mut by_name: Vec<(&String, &String)> = blind.iter().map(|(id, n)| (n, id)).collect();
        by_name.sort();
        assert_eq!(by_name[0].0, "Scan 01");
        assert_eq!(by_name[11].0, "Scan 12");
        // the groups are mixed: more than one change from "a" to "b" along the names
        let groups: Vec<char> = by_name.iter().map(|(_, id)| id.chars().next().unwrap()).collect();
        assert!(groups.windows(2).filter(|w| w[0] != w[1]).count() > 1, "{groups:?}");
        // same datasets in another order, same names
        s.project_mut().datasets.reverse();
        assert_eq!(s.blind_names(), blind);
        assert!(project_with(&[]).1.blind_names().is_empty());
    }

    #[test]
    fn resolution_report_uses_the_smallest_edge() {
        let (_d, mut s) = project_with(&["a"]);
        assert!(s.resolution_report(1).is_empty());
        s.project_mut().target = Some(TargetObject { diameter_um: 25.0 });
        s.project_mut().datasets[0].voxel_um = [5.0, 2.5, 5.0];
        for (decimation, across, level) in [
            (1, 10.0, ResolutionLevel::Good),
            (2, 5.0, ResolutionLevel::CountOnly),
            (4, 2.5, ResolutionLevel::TooCoarse),
        ] {
            let report = s.resolution_report(decimation);
            assert_eq!(report[0].0, "a");
            assert_eq!((report[0].1.voxels_across, report[0].1.level), (across, level));
        }
    }
}
