//! # rvox-workspace - the project level of the analysis screens
//!
//! A user makes a project, adds scans, puts them into groups (factors and levels), sees one
//! row per scan with its state, and compares the groups. Everything a screen needs comes from
//! here as plain data; there is no drawing in this crate. The files are kept by
//! [`rvox_project::ProjectStore`].
//!
//! ```no_run
//! use rvox_workspace::{CompareOptions, Metric, Workspace, comparison_csv};
//! use std::path::Path;
//! # fn main() -> rvox_core::Result<()> {
//! let mut w = Workspace::create(Path::new("study"), "Study", Some(25.0))?;
//! let id = w.add_scan(Path::new("scans/scan 1"))?;
//! w.set_level(&id, "Group", "A")?;
//! w.save()?;
//! let rows = w.rows(None, "rules text");
//! let opts = CompareOptions { rules_text: "rules text".into(), ..Default::default() };
//! let comparison = w.compare(Metric::Count, "Group", &opts);
//! let csv = comparison_csv(&comparison);
//! # let _ = (rows, csv); Ok(()) }
//! ```
//!
//! ## Which kinds of source [`Workspace::add_scan`] takes
//! * a folder of numbered slice images (BMP, TIFF, PNG, JPEG; 2 slices or more), or any file
//!   inside such a folder;
//! * a volume file: NRRD (`.nrrd`, `.nhdr`), MetaImage (`.mhd`, `.mha`), multi-page TIFF, or
//!   raw (`.raw`, `.vol`) with the size in the file name. 8 or 16 bit, not compressed.
//!
//! Only headers are read, never the voxels. For a header file with its data in a second file
//! (`.nhdr`, `.mhd`) the check "did the scan change" covers the header file only.
//!
//! ## Voxel size
//! Slice images without a log, TIFF files and some raw files do not say their voxel size.
//! Such a scan is stored with 1 um and a note; [`Workspace::voxel_size_known`] then says no
//! until [`Workspace::set_voxel_um`] is called.
//!
//! ## Blind work
//! When the project is blind, [`Workspace::rows`] gives blind names, no levels and the order
//! of the blind names, and [`Workspace::tree`] gives one group without a level. The field
//! `id` is still the real id (it names files); a screen must show `display`. The comparison
//! is **not** blind: its groups are the real levels, so it shows which blind name belongs to
//! which level.
//!
//! ## Saving and speed
//! The editing functions change the project in memory only; call [`Workspace::save`]. The
//! lock is not taken here: call `store_mut().lock(..)` before changing a shared project, or
//! open it with [`Workspace::open_read_only`], which can write nothing.
//! [`Workspace::rows`], [`Workspace::tree`] and [`Workspace::compare`] read files of the
//! project (rows and tree also look at the data of every scan): call them when something
//! changed, not in every frame.

mod compare;
mod probe;
pub mod recipe_preflight;
mod rows;
#[cfg(test)]
mod testutil;

pub use compare::{CompareOptions, ComparePoint, Comparison, CountSource, Metric, comparison_csv, mixed_note};
pub use rows::{ScanRow, TreeGroup};

use rvox_core::{Error, Result, TargetObject};
use rvox_project::{ProjectStore, SourceStatus};
use std::path::Path;

/// The factor that a new project has, so that its scans can be grouped at once.
const FIRST_FACTOR: &str = "Group";

/// The line in the notes of a scan whose files do not give the voxel size.
const VOXEL_UNKNOWN_NOTE: &str = "Voxel size not found: 1 um is assumed.";

/// An open project with everything the project screens need.
#[derive(Debug)]
pub struct Workspace {
    store: ProjectStore,
}

fn checked_diameter(diameter_um: Option<f64>) -> Result<Option<TargetObject>> {
    match diameter_um {
        Some(d) if !(d.is_finite() && d > 0.0) => {
            Err(Error::invalid(format!("the object diameter must be a positive number, not {d}")))
        }
        d => Ok(d.map(|diameter_um| TargetObject { diameter_um })),
    }
}

impl Workspace {
    /// Make a new project folder with the smallest object to find and the factor "Group"
    /// (no levels yet), and write it.
    pub fn create(folder: &Path, name: &str, target_diameter_um: Option<f64>) -> Result<Self> {
        // Checked first, so that a bad number does not leave a folder behind.
        let target = checked_diameter(target_diameter_um)?;
        let mut store = ProjectStore::create(folder, name)?;
        store.project_mut().target = target;
        store.add_factor(FIRST_FACTOR, &[])?;
        store.save()?;
        Ok(Self { store })
    }

    /// Open a project folder. See `store().warnings()` afterwards.
    pub fn open(folder: &Path) -> Result<Self> {
        Ok(Self { store: ProjectStore::open(folder)? })
    }

    /// Open a project folder to look at it only: nothing can be written.
    pub fn open_read_only(folder: &Path) -> Result<Self> {
        Ok(Self { store: ProjectStore::open_read_only(folder)? })
    }

    pub fn store(&self) -> &ProjectStore {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut ProjectStore {
        &mut self.store
    }

    pub fn save(&mut self) -> Result<()> {
        self.store.save()
    }

    /// Read the size and the voxel size of a scan (folder of slices or volume file) without
    /// loading the voxels, then add it to the project. Returns the scan id. An error when
    /// `source` is not a scan; the text says why. The same data added twice gives a warning
    /// in `store().warnings()`.
    pub fn add_scan(&mut self, source: &Path) -> Result<String> {
        let found = probe::probe(source)?;
        let id = self.store.add_dataset(&found.path, found.dims, found.voxel_um)?;
        if !found.voxel_known
            && let Some(d) = self.store.project_mut().datasets.iter_mut().find(|d| d.id == id)
        {
            d.notes = VOXEL_UNKNOWN_NOTE.to_string();
        }
        Ok(id)
    }

    /// The name to show for a scan: its id, or its blind name when the project is blind.
    pub fn display_name(&self, scan_id: &str) -> String {
        let blind = self.store.project().blind.then(|| self.store.blind_names());
        blind.and_then(|mut names| names.remove(scan_id)).unwrap_or_else(|| scan_id.to_string())
    }

    /// False when the files of the scan did not say the voxel size and nobody set it. Sizes
    /// in micrometres of such a scan mean nothing.
    pub fn voxel_size_known(&self, scan_id: &str) -> bool {
        self.store.dataset(scan_id).is_some_and(|d| !d.notes.lines().any(|l| l == VOXEL_UNKNOWN_NOTE))
    }

    /// Set the voxel size of a scan in micrometres (x, y, z). Results made before keep the
    /// numbers of the old size; make them again.
    pub fn set_voxel_um(&mut self, scan_id: &str, voxel_um: [f64; 3]) -> Result<()> {
        if !voxel_um.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err(Error::invalid(format!("the voxel size must be positive: {voxel_um:?} um")));
        }
        let d = self
            .store
            .project_mut()
            .datasets
            .iter_mut()
            .find(|d| d.id == scan_id)
            .ok_or_else(|| Error::NotFound(format!("no scan {scan_id:?} in the project")))?;
        d.voxel_um = voxel_um;
        d.notes = d.notes.lines().filter(|l| *l != VOXEL_UNKNOWN_NOTE).collect::<Vec<_>>().join("\n");
        Ok(())
    }

    /// Give a scan a level of a factor; a new level is added to the factor. An empty level
    /// takes the scan out of the factor.
    pub fn set_level(&mut self, scan_id: &str, factor: &str, level: &str) -> Result<()> {
        self.store.set_level(scan_id, factor, level)
    }

    /// Add a factor with its levels (the list may be empty).
    pub fn add_factor(&mut self, name: &str, levels: &[&str]) -> Result<()> {
        self.store.add_factor(name, levels)
    }

    /// Add a level without scans to a factor. An error for an empty or existing name.
    pub fn add_level(&mut self, factor: &str, level: &str) -> Result<()> {
        if level.trim().is_empty() {
            return Err(Error::invalid("the level name is empty"));
        }
        let f = self
            .store
            .project_mut()
            .factors
            .iter_mut()
            .find(|f| f.name == factor)
            .ok_or_else(|| Error::NotFound(format!("no factor {factor:?} in the project")))?;
        if f.levels.iter().any(|l| l == level) {
            return Err(Error::invalid(format!("factor {factor:?} has the level {level:?} already")));
        }
        f.levels.push(level.to_string());
        Ok(())
    }

    /// Rename a level (a group); returns the number of scans changed. An error when the
    /// factor has a level of the new name already: two groups are never joined by a rename.
    /// The scans keep their membership; results hold no group names and stay as they are.
    pub fn rename_level(&mut self, factor: &str, from: &str, to: &str) -> Result<usize> {
        let taken = self.store.project().factors.iter().any(|f| f.name == factor && f.levels.iter().any(|l| l == to));
        if from != to && taken {
            return Err(Error::invalid(format!("factor {factor:?} has the group {to:?} already")));
        }
        self.store.rename_level(factor, from, to)
    }

    /// Rename a factor; returns the number of scans that have a group in it.
    pub fn rename_factor(&mut self, from: &str, to: &str) -> Result<usize> {
        self.store.rename_factor(from, to)
    }

    /// The number of scans in a level of a factor.
    pub fn level_size(&self, factor: &str, level: &str) -> usize {
        self.store.project().datasets.iter().filter(|d| d.levels.get(factor).is_some_and(|l| l == level)).count()
    }

    /// Remove a level. Its scans go to the level `move_to`, or have no group of this factor
    /// afterwards when it is None. Returns the number of those scans. No scan and no result
    /// is removed.
    pub fn remove_level(&mut self, factor: &str, level: &str, move_to: Option<&str>) -> Result<usize> {
        self.store.remove_level(factor, level, move_to)
    }

    /// Remove a factor with its levels; returns the number of scans that had a group in it.
    /// The last factor of a project stays: the Compare screen groups by a factor.
    pub fn remove_factor(&mut self, name: &str) -> Result<usize> {
        if self.store.project().factors.len() == 1 && self.store.project().factors[0].name == name {
            return Err(Error::invalid("the last factor of a project cannot be removed"));
        }
        self.store.remove_factor(name)
    }

    /// Hide the group names while the user labels and reviews.
    pub fn set_blind(&mut self, blind: bool) {
        self.store.project_mut().blind = blind;
    }

    /// The diameter of the smallest object to find, in micrometres (None: not set).
    pub fn set_target_diameter(&mut self, diameter_um: Option<f64>) -> Result<()> {
        self.store.project_mut().target = checked_diameter(diameter_um)?;
        Ok(())
    }

    /// Take a scan out of the project. Its label and result files stay on disk.
    pub fn remove_scan(&mut self, scan_id: &str) -> Result<()> {
        self.store.remove_dataset(scan_id)
    }

    /// Point a scan to the place its data moved to. An error when something is there that is
    /// not a scan. See [`ProjectStore::relink`] for the answer.
    pub fn relink_scan(&mut self, scan_id: &str, new_source: &Path) -> Result<SourceStatus> {
        match probe::probe(new_source) {
            Ok(found) => self.store.relink(scan_id, &found.path),
            // Nothing there: the store says "missing" and changes nothing.
            Err(_) if !new_source.exists() => self.store.relink(scan_id, new_source),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{make_slices, workspace};
    use rvox_core::{Dims, Factor, Volume};

    #[test]
    fn create_open_save() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("study");
        assert!(Workspace::create(&folder, "s", Some(-1.0)).is_err());
        assert!(Workspace::create(&folder, "s", Some(f64::NAN)).is_err());
        assert!(!dir.path().join("study.rvoxproj").exists());
        let mut w = Workspace::create(&folder, "s", Some(25.0)).unwrap();
        let p = w.store().project();
        assert_eq!(p.target, Some(TargetObject { diameter_um: 25.0 }));
        assert_eq!(p.factors, [Factor { name: "Group".into(), levels: vec![] }]);
        w.set_blind(true);
        w.add_level("Group", "A").unwrap();
        w.save().unwrap();
        let t = Workspace::open(&dir.path().join("study.rvoxproj")).unwrap();
        assert!(t.store().project().blind);
        assert_eq!(t.store().project().factors[0].levels, ["A"]);
        assert!(Workspace::open(&dir.path().join("nothing")).is_err());
        assert!(Workspace::create(&dir.path().join("free"), "f", None).unwrap().store().project().target.is_none());
    }

    #[test]
    fn add_scans_of_each_kind() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(&dir.path().join("p"), "p", Some(20.0)).unwrap();
        let folder = dir.path().join("Scan A");
        make_slices(&folder, "a_", 4, Some(2.5));
        let a = w.add_scan(&folder).unwrap();
        let d = w.store().dataset(&a).unwrap();
        assert_eq!((a.as_str(), d.dims, d.voxel_um), ("scan_a", Dims::new(6, 5, 4), [2.5; 3]));
        assert!(w.voxel_size_known(&a));

        let file = dir.path().join("block.nrrd");
        let v = Volume::from_u8(Dims::new(4, 4, 2), [5.0; 3], vec![1; 32]).unwrap();
        rvox_formats::write_nrrd(&file, &v).unwrap();
        let b = w.add_scan(&file).unwrap();
        assert_eq!(w.store().dataset(&b).unwrap().voxel_um, [5.0; 3]);
        assert_eq!(w.store().dataset_path(&b).unwrap(), file);

        let plain = dir.path().join("plain");
        make_slices(&plain, "p_", 2, None);
        let c = w.add_scan(&plain).unwrap();
        assert!(!w.voxel_size_known(&c));
        assert!(w.set_voxel_um(&c, [0.0, 1.0, 1.0]).is_err());
        assert!(w.set_voxel_um("nope", [1.0; 3]).is_err());
        w.set_voxel_um(&c, [3.0; 3]).unwrap();
        assert!(w.voxel_size_known(&c) && w.store().dataset(&c).unwrap().notes.is_empty());
        assert!(!w.voxel_size_known("nope"));

        let other = dir.path().join("notes.txt");
        std::fs::write(&other, "x").unwrap();
        let e = w.add_scan(&other).unwrap_err().to_string();
        assert!(e.contains("not a scan"), "{e}");
        assert!(w.add_scan(&dir.path().join("nope")).is_err());
        assert_eq!(w.store().project().datasets.len(), 3);
        w.save().unwrap();
    }

    #[test]
    fn editing_keeps_the_project_valid() {
        let (dir, mut w) = workspace(&["a", "b"]);
        w.set_level("a", "Group", "A").unwrap();
        w.add_level("Group", "B").unwrap();
        assert!(w.add_level("Group", "B").is_err());
        assert!(w.add_level("Group", " ").is_err());
        assert!(w.add_level("Nope", "x").is_err());
        assert_eq!(w.rename_level("Group", "A", "C").unwrap(), 1);
        assert!(w.set_target_diameter(Some(0.0)).is_err());
        w.set_target_diameter(Some(12.0)).unwrap();
        w.add_factor("Side", &["1"]).unwrap();
        assert!(w.store().validate().is_empty());

        // moved data
        let old = dir.path().join("scans").join("a");
        let new = dir.path().join("moved");
        std::fs::rename(&old, &new).unwrap();
        assert_eq!(w.relink_scan("a", &old).unwrap(), SourceStatus::Missing);
        let note = dir.path().join("note.txt");
        std::fs::write(&note, "x").unwrap();
        assert!(w.relink_scan("a", &note).is_err());
        // pointing at a slice works like pointing at the folder
        assert_eq!(w.relink_scan("a", &new.join("s_0001.png")).unwrap(), SourceStatus::Found);
        assert_eq!(w.store().dataset_path("a").unwrap(), new);
        w.remove_scan("b").unwrap();
        assert!(w.remove_scan("b").is_err());
        w.save().unwrap();
    }

    #[test]
    fn rename_and_delete_groups_keep_scans_and_results() {
        let (_d, mut w) = workspace(&["a", "b", "c"]);
        for (id, level) in [("a", "A"), ("b", "A"), ("c", "B")] {
            w.set_level(id, "Group", level).unwrap();
        }
        crate::testutil::add_result(&mut w, "a", None, Some(&crate::testutil::summary(4)));
        let before = w.store().project().results.clone();

        // a rename never joins two groups
        assert!(w.rename_level("Group", "A", "B").is_err());
        assert_eq!((w.level_size("Group", "A"), w.level_size("Group", "B")), (2, 1));
        assert_eq!(w.rename_level("Group", "A", "Control").unwrap(), 2);
        assert_eq!(w.rename_factor("Group", "Treatment").unwrap(), 3);
        assert_eq!(w.level_size("Treatment", "Control"), 2);
        let c = w.compare(crate::Metric::Count, "Treatment", &crate::CompareOptions { rules_text: "r".into(), ..Default::default() });
        assert_eq!((c.points.len(), c.stale, c.groups[0].name.as_str()), (1, 0, "Control"));

        assert!(w.remove_factor("Treatment").is_err(), "the last factor stays");
        w.add_factor("Side", &[]).unwrap();
        assert_eq!(w.remove_level("Treatment", "Control", Some("B")).unwrap(), 2);
        assert_eq!(w.level_size("Treatment", "B"), 3);
        assert_eq!(w.remove_level("Treatment", "B", None).unwrap(), 3);
        assert!(w.store().project().datasets.iter().all(|d| d.levels.is_empty()));
        assert_eq!(w.remove_factor("Treatment").unwrap(), 0);
        assert_eq!((w.store().project().datasets.len(), &w.store().project().results), (3, &before));
        w.save().unwrap();
    }

    #[test]
    fn blind_display_names() {
        let (_d, mut w) = workspace(&["a", "b"]);
        assert_eq!(w.display_name("a"), "a");
        w.set_blind(true);
        let names = [w.display_name("a"), w.display_name("b")];
        assert!(names.iter().all(|n| n.starts_with("Scan ")) && names[0] != names[1], "{names:?}");
        assert_eq!(w.display_name("nope"), "nope");
    }
}
