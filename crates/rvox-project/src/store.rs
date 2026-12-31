//! The project folder: create, open, save, validate.

use crate::files::{atomic_write, classifier_path, is_safe_id, result_path};
use rvox_core::{ANALYSIS_PROJECT_VERSION, AnalysisProject, Error, Result};
use std::collections::{BTreeMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub(crate) const PROJECT_FILE: &str = "project.json";
const BACKUP_FILE: &str = "project.json.bak";
const DAMAGED_FILE: &str = "project.json.damaged";
const EXTENSION: &str = "rvoxproj";
const SUBFOLDERS: [&str; 3] = ["labels", "classifiers", "results"];

/// An open analysis project: the folder, its [`AnalysisProject`] and, after
/// [`lock`](Self::lock), the lock (released on drop).
#[derive(Debug)]
pub struct ProjectStore {
    pub(crate) folder: PathBuf,
    pub(crate) project: AnalysisProject,
    pub(crate) warnings: Vec<String>,
    /// Set while this store holds the lock.
    pub(crate) lock_token: Option<String>,
    /// The marker of the lock, held open while the program runs.
    pub(crate) alive: Option<std::fs::File>,
    /// Keeps the lock young.
    pub(crate) heartbeat: Option<crate::lock::Heartbeat>,
    /// Opened with [`ProjectStore::open_read_only`]: nothing is written.
    pub(crate) read_only: bool,
    /// Hash of `project.json` as this store last read or wrote it.
    seen: Option<String>,
    /// Rules text of results begun and not yet replaced, for `provenance.json`.
    pub(crate) rules: BTreeMap<(String, String, u32), String>,
}

/// Why a `project.json` text was not accepted.
enum Rejected {
    /// Broken file: the backup may be used instead.
    Damaged(String),
    /// Readable but not allowed (newer version, unsafe paths): never fall back.
    Refused(Error),
}

fn parse(text: &str) -> std::result::Result<AnalysisProject, Rejected> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| Rejected::Damaged(e.to_string()))?;
    let version = value.get("version").and_then(serde_json::Value::as_u64);
    if let Some(v) = version
        && v > u64::from(ANALYSIS_PROJECT_VERSION)
    {
        return Err(Rejected::Refused(Error::unsupported(format!(
            "the project was saved by a newer version of the program (file format {v}, \
             this program reads up to {ANALYSIS_PROJECT_VERSION})"
        ))));
    }
    let project: AnalysisProject = serde_json::from_value(value).map_err(|e| Rejected::Damaged(e.to_string()))?;
    let unsafe_items = unsafe_content(&project);
    if !unsafe_items.is_empty() {
        return Err(Rejected::Refused(Error::invalid(format!("project file refused: {}", unsafe_items.join("; ")))));
    }
    Ok(project)
}

/// Ids and file paths that could make the program read or write outside the project folder.
fn unsafe_content(p: &AnalysisProject) -> Vec<String> {
    // The folder does not matter for the check of a stored path.
    let folder = Path::new("");
    let mut out = Vec::new();
    for d in &p.datasets {
        if !is_safe_id(&d.id) {
            out.push(format!("unsafe dataset id {:?}", d.id));
        }
    }
    for c in &p.classifiers {
        if let Err(e) = classifier_path(folder, &c.file) {
            out.push(e.to_string());
        }
    }
    for r in &p.results {
        if !is_safe_id(&r.dataset_id) {
            out.push(format!("unsafe dataset id {:?} in a result", r.dataset_id));
            continue;
        }
        for file in [&r.labels_file, &r.objects_file] {
            if let Err(e) = result_path(folder, file, &r.dataset_id) {
                out.push(e.to_string());
            }
        }
    }
    out
}

/// The text of a file, `None` when there is no such file.
fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(path, e)),
    }
}

fn hash_bytes(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn parse_bytes(bytes: &[u8]) -> std::result::Result<AnalysisProject, Rejected> {
    match std::str::from_utf8(bytes) {
        Ok(text) => parse(text),
        Err(e) => Err(Rejected::Damaged(e.to_string())),
    }
}

fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).map_err(|e| Error::io(path, e))
}

fn make_subfolders(folder: &Path) -> Result<()> {
    for name in SUBFOLDERS {
        let sub = folder.join(name);
        std::fs::create_dir_all(&sub).map_err(|e| Error::io(&sub, e))?;
    }
    Ok(())
}

impl ProjectStore {
    fn new(folder: PathBuf, project: AnalysisProject) -> Self {
        Self {
            folder,
            project,
            warnings: Vec::new(),
            lock_token: None,
            alive: None,
            heartbeat: None,
            read_only: false,
            seen: None,
            rules: BTreeMap::new(),
        }
    }

    /// Make a new project folder and write its `project.json`. `.rvoxproj` is added to the
    /// folder name when missing. Error when the folder exists and is not empty, or when
    /// `name` is empty.
    pub fn create(folder: &Path, name: &str) -> Result<Self> {
        if name.trim().is_empty() {
            return Err(Error::invalid("the project name is empty"));
        }
        let mut folder = absolute(folder)?;
        let has_extension = folder.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
        if !has_extension {
            let mut file_name = folder
                .file_name()
                .ok_or_else(|| Error::invalid(format!("not a folder name: {}", folder.display())))?
                .to_os_string();
            file_name.push(".");
            file_name.push(EXTENSION);
            folder.set_file_name(file_name);
        }
        match std::fs::read_dir(&folder) {
            Ok(mut entries) => {
                if entries.next().is_some() {
                    return Err(Error::invalid(format!("{} exists and is not empty", folder.display())));
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(Error::io(&folder, e)),
        }
        make_subfolders(&folder)?;
        let project = AnalysisProject { name: name.to_string(), ..Default::default() };
        let mut store = Self::new(folder, project);
        store.save()?;
        Ok(store)
    }

    /// Open a project folder. When `project.json` is damaged or gone, `project.json.bak` is
    /// read instead and [`warnings`](Self::warnings) says so. A newer file format and a
    /// file with unsafe ids or paths are refused. Problems that [`validate`](Self::validate)
    /// finds do not stop the opening; they are listed in the warnings.
    ///
    /// Opening does not take the lock; call [`lock`](Self::lock) before changing anything.
    pub fn open(folder: &Path) -> Result<Self> {
        Self::open_as(folder, false)
    }

    /// Like [`open`](Self::open), for a program that only looks: every call that writes fails
    /// with "the project is open read-only", no lock is taken and no folder is made.
    pub fn open_read_only(folder: &Path) -> Result<Self> {
        Self::open_as(folder, true)
    }

    fn open_as(folder: &Path, read_only: bool) -> Result<Self> {
        let folder = absolute(folder)?;
        let main = folder.join(PROJECT_FILE);
        let problem = match read_optional(&main)? {
            Some(bytes) => match parse_bytes(&bytes) {
                Ok(project) => {
                    let mut store = Self::opened(folder, project, None, read_only);
                    store.seen = Some(hash_bytes(&bytes));
                    return Ok(store);
                }
                Err(Rejected::Refused(e)) => return Err(e),
                Err(Rejected::Damaged(msg)) => Some(msg),
            },
            None => None,
        };
        let backup = folder.join(BACKUP_FILE);
        let what = match &problem {
            Some(msg) => format!("{} is damaged ({msg})", main.display()),
            None => format!("{} is missing", main.display()),
        };
        match read_optional(&backup)? {
            Some(bytes) => match parse_bytes(&bytes) {
                Ok(project) => {
                    let warning = format!("{what}; opened the previous version from {BACKUP_FILE}. Recent changes may be lost.");
                    Ok(Self::opened(folder, project, Some(warning), read_only))
                }
                Err(Rejected::Refused(e)) => Err(e),
                Err(Rejected::Damaged(msg)) => Err(Error::invalid(format!("{what} and {BACKUP_FILE} is damaged too ({msg})"))),
            },
            None if problem.is_some() => Err(Error::invalid(format!("{what} and there is no {BACKUP_FILE}"))),
            None => Err(Error::NotFound(format!("{} is not an analysis project (no {PROJECT_FILE})", folder.display()))),
        }
    }

    fn opened(folder: PathBuf, project: AnalysisProject, warning: Option<String>, read_only: bool) -> Self {
        // A missing subfolder (for example dropped by a copy tool) is made again. A
        // read-only project can still be opened.
        if !read_only && let Err(e) = make_subfolders(&folder) {
            log::warn!("{e}");
        }
        let mut store = Self::new(folder, project);
        store.read_only = read_only;
        if let Some(w) = warning {
            store.warn(w);
        }
        for p in store.validate() {
            store.warn(p);
        }
        store
    }

    /// True for a store of [`open_read_only`](Self::open_read_only).
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Error when this store must not write: it is read-only, or another one holds the lock
    /// that it took.
    pub(crate) fn writable(&self) -> Result<()> {
        if self.read_only {
            return Err(Error::other("the project is open read-only: nothing is written"));
        }
        self.check_lock_kept()
    }

    pub(crate) fn warn(&mut self, message: String) {
        log::warn!("{message}");
        self.warnings.push(message);
    }

    /// The project folder (absolute).
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn project(&self) -> &AnalysisProject {
        &self.project
    }

    /// Direct access, for fields without a helper (name, notes, target object, blind).
    /// [`save`](Self::save) checks the result.
    pub fn project_mut(&mut self) -> &mut AnalysisProject {
        &mut self.project
    }

    /// Messages for the user, collected since the project was opened.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Absolute path of a file stored in a [`ClassifierRef`](rvox_core::ClassifierRef) or
    /// [`ResultRef`](rvox_core::ResultRef). Error for a path that is not a classifier file
    /// or a result file inside the project folder.
    pub fn resolve_file(&self, stored: &Path) -> Result<PathBuf> {
        if let Some(["results", id, ..]) = crate::files::plain_parts(stored).as_deref() {
            result_path(&self.folder, stored, id)
        } else {
            classifier_path(&self.folder, stored)
        }
    }

    /// Write `project.json`: check with [`validate`](Self::validate), copy the old file to
    /// `project.json.bak`, then replace the file atomically.
    ///
    /// Error when another program wrote `project.json` since this store read or wrote it
    /// (open the project again; nothing is overwritten).
    ///
    /// A damaged old file does not replace the backup; it is kept as
    /// `project.json.damaged`. Error (nothing written) when there are validation problems,
    /// when another program took over the lock of this store, or when the file on disk is
    /// of a newer format.
    pub fn save(&mut self) -> Result<()> {
        self.save_project(None)
    }

    /// Save a prospective project before exposing it through the in-memory store.
    pub(crate) fn save_project(&mut self, prospective: Option<AnalysisProject>) -> Result<()> {
        self.writable()?;
        let project = prospective.as_ref().unwrap_or(&self.project);
        let problems = Self::validate_project(project);
        if !problems.is_empty() {
            return Err(Error::invalid(format!("the project cannot be saved: {}", problems.join("; "))));
        }
        let text = serde_json::to_string_pretty(project).map_err(|e| Error::other(e.to_string()))?;
        std::fs::create_dir_all(&self.folder).map_err(|e| Error::io(&self.folder, e))?;
        let main = self.folder.join(PROJECT_FILE);
        if let Some(old) = read_optional(&main)? {
            match parse_bytes(&old) {
                Ok(_) if self.seen.as_ref() != Some(&hash_bytes(&old)) => {
                    return Err(Error::other(format!(
                        "{} was changed by another program since it was opened; open the project again",
                        main.display()
                    )));
                }
                Ok(_) => atomic_write(&self.folder.join(BACKUP_FILE), &old)?,
                Err(Rejected::Damaged(_)) => atomic_write(&self.folder.join(DAMAGED_FILE), &old)?,
                Err(Rejected::Refused(e)) => return Err(e),
            }
        }
        atomic_write(&main, text.as_bytes())?;
        if let Some(project) = prospective {
            self.project = project;
        }
        self.seen = Some(hash_bytes(text.as_bytes()));
        self.refresh_lock_time();
        Ok(())
    }

    /// Problems that [`save`](Self::save) refuses, as texts for the user. Empty = good.
    ///
    /// Checked: format version; empty names; duplicate factors, levels, dataset ids,
    /// classifier versions and results; unsafe ids and file paths; levels that their
    /// factor does not list; sizes and voxel sizes that are zero or not a number; results
    /// of unknown datasets.
    pub fn validate(&self) -> Vec<String> {
        Self::validate_project(&self.project)
    }

    fn validate_project(p: &AnalysisProject) -> Vec<String> {
        let mut out = unsafe_content(p);
        if p.version != ANALYSIS_PROJECT_VERSION {
            out.push(format!("format version {} instead of {ANALYSIS_PROJECT_VERSION}", p.version));
        }
        if p.name.trim().is_empty() {
            out.push("the project name is empty".into());
        }
        let mut factors = HashSet::new();
        for f in &p.factors {
            if f.name.trim().is_empty() {
                out.push("a factor has an empty name".into());
            }
            if !factors.insert(f.name.as_str()) {
                out.push(format!("factor {:?} appears twice", f.name));
            }
            let mut levels = HashSet::new();
            for level in &f.levels {
                if level.trim().is_empty() {
                    out.push(format!("factor {:?} has an empty level", f.name));
                }
                if !levels.insert(level.as_str()) {
                    out.push(format!("factor {:?} lists level {level:?} twice", f.name));
                }
            }
        }
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let mut ids = HashSet::new();
        for d in &p.datasets {
            if !ids.insert(d.id.as_str()) {
                out.push(format!("dataset id {:?} appears twice", d.id));
            }
            if d.path.as_os_str().is_empty() {
                out.push(format!("dataset {:?} has an empty path", d.id));
            }
            if d.dims.as_array().contains(&0) {
                out.push(format!("dataset {:?} has size 0", d.id));
            }
            if !d.voxel_um.iter().all(|&v| positive(v)) {
                out.push(format!("dataset {:?} has a voxel size that is not a positive number", d.id));
            }
            for (factor, level) in &d.levels {
                match p.factors.iter().find(|f| &f.name == factor) {
                    None => out.push(format!("dataset {:?} has a level for the unknown factor {factor:?}", d.id)),
                    Some(f) if !f.levels.contains(level) => {
                        out.push(format!("dataset {:?}: factor {factor:?} does not list the level {level:?}", d.id));
                    }
                    Some(_) => {}
                }
            }
        }
        let mut versions = HashSet::new();
        for c in &p.classifiers {
            if c.name.trim().is_empty() {
                out.push("a classifier has an empty name".into());
            }
            if !versions.insert((c.name.as_str(), c.version)) {
                out.push(format!("classifier {:?} version {} appears twice", c.name, c.version));
            }
        }
        let mut results = HashSet::new();
        for r in &p.results {
            if !ids.contains(r.dataset_id.as_str()) {
                out.push(format!("a result belongs to the unknown dataset {:?}", r.dataset_id));
            }
            if !results.insert((r.dataset_id.as_str(), r.classifier_name.as_str(), r.classifier_version)) {
                out.push(format!(
                    "dataset {:?} has two results of classifier {:?} version {}",
                    r.dataset_id, r.classifier_name, r.classifier_version
                ));
            }
        }
        if let Some(t) = p.target
            && !positive(t.diameter_um)
        {
            out.push("the target object diameter is not a positive number".into());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::project_with;
    use rvox_core::{Factor, TargetObject};

    #[test]
    fn create_save_open_round_trip() {
        let (dir, mut s) = project_with(&["scan_a"]);
        assert_eq!(s.folder(), dir.path().join("p.rvoxproj"));
        for sub in SUBFOLDERS {
            assert!(s.folder().join(sub).is_dir(), "{sub}");
        }
        s.project_mut().blind = true;
        s.project_mut().target = Some(TargetObject { diameter_um: 25.0 });
        s.save().unwrap();
        assert!(s.folder().join(BACKUP_FILE).is_file());
        let t = ProjectStore::open(s.folder()).unwrap();
        assert_eq!(t.project(), s.project());
        assert!(t.warnings().is_empty() && t.validate().is_empty());
        // no temporary files left
        let names: Vec<_> = std::fs::read_dir(s.folder()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(names.iter().all(|n| !n.to_string_lossy().ends_with(".tmp")), "{names:?}");
    }

    #[test]
    fn create_refuses_bad_targets() {
        let d = tempfile::tempdir().unwrap();
        // the extension is not doubled
        let s = ProjectStore::create(&d.path().join("a.RVOXPROJ"), "a").unwrap();
        assert_eq!(s.folder().file_name().unwrap(), "a.RVOXPROJ");
        // not empty
        assert!(ProjectStore::create(s.folder(), "a").is_err());
        // a file
        std::fs::write(d.path().join("f.rvoxproj"), "x").unwrap();
        assert!(ProjectStore::create(&d.path().join("f"), "f").is_err());
        // an empty folder is fine
        std::fs::create_dir(d.path().join("e.rvoxproj")).unwrap();
        ProjectStore::create(&d.path().join("e"), "e").unwrap();
        assert!(ProjectStore::create(&d.path().join("g"), "  ").is_err());
        assert!(!d.path().join("g.rvoxproj").exists());
        assert!(matches!(ProjectStore::open(&d.path().join("nothing")), Err(Error::NotFound(_))));
        assert!(!d.path().join("nothing").exists());
    }

    #[test]
    fn damaged_file_falls_back_to_backup() {
        let (_d, mut s) = project_with(&["scan_a"]);
        s.project_mut().name = "first".into();
        s.save().unwrap();
        s.project_mut().name = "second".into();
        s.save().unwrap();
        let main = s.folder().join(PROJECT_FILE);
        let text = std::fs::read_to_string(&main).unwrap();
        std::fs::write(&main, &text[..text.len() / 2]).unwrap();
        let mut t = ProjectStore::open(s.folder()).unwrap();
        assert_eq!(t.project().name, "first");
        assert_eq!(t.warnings().len(), 1);
        // saving keeps the good backup and sets the damaged file aside
        t.save().unwrap();
        let bak = std::fs::read_to_string(t.folder().join(BACKUP_FILE)).unwrap();
        assert!(bak.contains("\"first\""));
        assert_eq!(std::fs::read_to_string(t.folder().join(DAMAGED_FILE)).unwrap(), &text[..text.len() / 2]);
        assert!(ProjectStore::open(t.folder()).unwrap().warnings().is_empty());
        // main file gone
        std::fs::remove_file(&main).unwrap();
        assert_eq!(ProjectStore::open(t.folder()).unwrap().warnings().len(), 1);
        // both damaged / no backup
        std::fs::write(&main, [0xff, 0x00]).unwrap();
        std::fs::write(t.folder().join(BACKUP_FILE), "{}").unwrap();
        assert!(matches!(ProjectStore::open(t.folder()), Err(Error::Invalid(_))));
        std::fs::remove_file(t.folder().join(BACKUP_FILE)).unwrap();
        assert!(matches!(ProjectStore::open(t.folder()), Err(Error::Invalid(_))));
    }

    #[test]
    fn a_change_by_another_program_is_not_overwritten() {
        let (_d, s) = project_with(&["scan_a"]);
        let mut a = s;
        a.save().unwrap();
        let mut b = ProjectStore::open(a.folder()).unwrap();
        b.project_mut().name = "from b".into();
        b.save().unwrap();
        b.save().unwrap(); // its own writes are fine
        a.project_mut().name = "from a".into();
        let e = a.save().unwrap_err().to_string();
        assert!(e.contains("another program"), "{e}");
        assert_eq!(ProjectStore::open(a.folder()).unwrap().project().name, "from b");
    }

    fn edit_json(s: &ProjectStore, edit: impl Fn(&mut serde_json::Value)) {
        let main = s.folder().join(PROJECT_FILE);
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&main).unwrap()).unwrap();
        edit(&mut v);
        std::fs::write(&main, v.to_string()).unwrap();
    }

    #[test]
    fn newer_version_is_refused_and_unknown_fields_are_ignored() {
        let (_d, mut s) = project_with(&["scan_a"]);
        s.save().unwrap();
        edit_json(&s, |v| v["extra"] = serde_json::json!({"a": 1}));
        assert!(ProjectStore::open(s.folder()).unwrap().warnings().is_empty());
        edit_json(&s, |v| v["version"] = 2.into());
        let e = ProjectStore::open(s.folder()).unwrap_err();
        assert!(matches!(e, Error::Unsupported(_)) && e.to_string().contains("newer"), "{e}");
        // an older store does not overwrite the newer file
        let before = std::fs::read(s.folder().join(PROJECT_FILE)).unwrap();
        assert!(s.save().is_err());
        assert_eq!(std::fs::read(s.folder().join(PROJECT_FILE)).unwrap(), before);
    }

    #[test]
    fn hostile_files_are_refused() {
        let (_d, mut s) = project_with(&["scan_a"]);
        let c = s.add_classifier(&crate::testutil::classifier("c")).unwrap();
        let r = s.begin_result("scan_a", &c, "").unwrap();
        s.commit_result(r).unwrap();
        s.save().unwrap();
        s.save().unwrap();
        let good = std::fs::read(s.folder().join(PROJECT_FILE)).unwrap();
        let outside = if cfg!(windows) { "C:/abs/x" } else { "/abs/x" };
        type Edit<'a> = Box<dyn Fn(&mut serde_json::Value) + 'a>;
        let edits: Vec<Edit<'_>> = vec![
            Box::new(|v| v["datasets"][0]["id"] = "../x".into()),
            Box::new(|v| v["datasets"][0]["id"] = "a/b".into()),
            Box::new(|v| v["classifiers"][0]["file"] = outside.into()),
            Box::new(|v| v["classifiers"][0]["file"] = "classifiers/../../x".into()),
            Box::new(|v| v["results"][0]["labels_file"] = "results/../../x".into()),
            Box::new(|v| v["results"][0]["objects_file"] = outside.into()),
            Box::new(|v| v["results"][0]["dataset_id"] = "..".into()),
        ];
        for (i, edit) in edits.iter().enumerate() {
            std::fs::write(s.folder().join(PROJECT_FILE), &good).unwrap();
            edit_json(&s, edit);
            // no fall back to the backup for a hostile file
            assert!(ProjectStore::open(s.folder()).is_err(), "edit {i}");
        }
        // the same values set in memory are refused by save and by the helpers
        std::fs::write(s.folder().join(PROJECT_FILE), &good).unwrap();
        s.project_mut().classifiers[0].file = PathBuf::from("../x");
        assert!(s.save().is_err());
        assert!(s.load_classifier("c", 1).is_err());
        assert!(s.resolve_file(Path::new("../x")).is_err());
        assert!(s.resolve_file(Path::new("results/scan_a/c-v1/labels.rvseg")).unwrap().starts_with(s.folder()));
        assert!(s.resolve_file(Path::new("classifiers/c-v1.json")).unwrap().is_file());
    }

    #[test]
    fn validate_messages() {
        let (_d, mut s) = project_with(&["scan_a"]);
        assert!(s.validate().is_empty());
        let p = s.project_mut();
        p.name.clear();
        p.factors.push(Factor { name: "F".into(), levels: vec!["x".into(), "x".into(), "".into()] });
        p.factors.push(Factor { name: "F".into(), levels: vec![] });
        p.factors.push(Factor { name: "".into(), levels: vec![] });
        let mut d = p.datasets[0].clone();
        d.voxel_um[0] = f64::NAN;
        d.dims.x = 0;
        d.path = PathBuf::new();
        d.levels.insert("F".into(), "y".into());
        d.levels.insert("G".into(), "y".into());
        p.datasets.push(d);
        p.target = Some(TargetObject { diameter_um: -1.0 });
        let all = s.validate().join("\n");
        for expected in [
            "project name is empty",
            "lists level \"x\" twice",
            "has an empty level",
            "factor \"F\" appears twice",
            "a factor has an empty name",
            "id \"scan_a\" appears twice",
            "voxel size",
            "size 0",
            "empty path",
            "does not list the level \"y\"",
            "unknown factor \"G\"",
            "target object",
        ] {
            assert!(all.contains(expected), "{expected} not in:\n{all}");
        }
        let before = std::fs::read(s.folder().join(PROJECT_FILE)).unwrap();
        assert!(s.save().is_err());
        assert_eq!(std::fs::read(s.folder().join(PROJECT_FILE)).unwrap(), before);
    }
}
