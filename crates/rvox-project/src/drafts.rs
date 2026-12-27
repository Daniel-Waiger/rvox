//! Working counts that are not saved yet ("drafts"), and the count limits of the project.
//!
//! A draft holds the work on one scan so that closing the program or a crash does not lose it.
//! It is NOT a result: `project.json` does not list it, no result folder holds it, and the
//! comparison does not use it. The screens make and read the text; this module only keeps it:
//! `drafts/<dataset id>.json`, and `count-limits.json` for the limits that the user set.
//!
//! Every write is atomic (a reader sees the old or the new file, never a part) and is refused
//! for a read-only store and for one whose lock another program took.

use crate::files::{atomic_write, is_safe_id};
use crate::store::ProjectStore;
use rvox_core::{Error, Result};
use std::path::PathBuf;

const DRAFTS: &str = "drafts";
const LIMITS: &str = "count-limits.json";

fn read_optional_text(path: &PathBuf) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(path, e)),
    }
}

impl ProjectStore {
    fn draft_file(&self, dataset_id: &str) -> Result<PathBuf> {
        if !is_safe_id(dataset_id) {
            return Err(Error::NotFound(format!("no dataset {dataset_id:?} in the project")));
        }
        Ok(self.folder.join(DRAFTS).join(format!("{dataset_id}.json")))
    }

    /// Keep the working count of a scan. It replaces the draft of before.
    pub fn write_draft(&self, dataset_id: &str, text: &str) -> Result<()> {
        self.writable()?;
        if self.dataset(dataset_id).is_none() {
            return Err(Error::NotFound(format!("no dataset {dataset_id:?} in the project")));
        }
        let path = self.draft_file(dataset_id)?;
        let folder = self.folder.join(DRAFTS);
        std::fs::create_dir_all(&folder).map_err(|e| Error::io(&folder, e))?;
        atomic_write(&path, text.as_bytes())
    }

    /// The draft of a scan; `None` when it has none.
    pub fn read_draft(&self, dataset_id: &str) -> Result<Option<String>> {
        read_optional_text(&self.draft_file(dataset_id)?)
    }

    /// The count of the draft of a scan, for a list of scans; `None` without a draft or when
    /// it cannot be read.
    pub fn draft_count(&self, dataset_id: &str) -> Option<u32> {
        #[derive(serde::Deserialize)]
        struct Count {
            total: u32,
        }
        let text = self.read_draft(dataset_id).map_err(|e| log::warn!("{e}")).ok().flatten()?;
        serde_json::from_str::<Count>(&text).ok().map(|c| c.total)
    }

    /// Take the draft of a scan away. No draft is not an error.
    pub fn remove_draft(&self, dataset_id: &str) -> Result<()> {
        self.writable()?;
        let path = self.draft_file(dataset_id)?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(Error::io(&path, e)),
        }
    }

    /// Keep the limits of the counts of this project.
    pub fn write_count_limits(&self, text: &str) -> Result<()> {
        self.writable()?;
        atomic_write(&self.folder.join(LIMITS), text.as_bytes())
    }

    /// The limits that were kept; `None` when there are none or the file cannot be read.
    pub fn read_count_limits(&self) -> Option<String> {
        read_optional_text(&self.folder.join(LIMITS)).map_err(|e| log::warn!("{e}")).ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    #[test]
    fn a_draft_is_kept_until_it_is_taken_away() {
        let (_dir, mut store) = project_with(&["a"]);
        let id = "a".to_string();
        assert_eq!(store.read_draft(&id).unwrap(), None);
        assert_eq!(store.draft_count(&id), None);
        store.write_draft(&id, r#"{"total":7}"#).unwrap();
        store.write_draft(&id, r#"{"total":9,"more":1}"#).unwrap();
        assert_eq!(store.draft_count(&id), Some(9));
        // No result, no entry in the project file: a draft is not a result.
        assert!(store.newest_result(&id).is_none());
        store.save().unwrap();
        assert!(!std::fs::read_to_string(store.folder().join("project.json")).unwrap().contains("drafts"));
        // A read-only store reads and writes nothing.
        let reader = ProjectStore::open_read_only(store.folder()).unwrap();
        assert_eq!(reader.draft_count(&id), Some(9));
        assert!(reader.write_draft(&id, "{}").is_err() && reader.remove_draft(&id).is_err());
        assert!(reader.write_count_limits("{}").is_err());
        assert_eq!(reader.draft_count(&id), Some(9));
        store.remove_draft(&id).unwrap();
        store.remove_draft(&id).unwrap();
        assert_eq!(store.read_draft(&id).unwrap(), None);
        // Names that are not ids of the project.
        assert!(store.write_draft("../x", "{}").is_err() && store.write_draft("nobody", "{}").is_err());

        assert_eq!(store.read_count_limits(), None);
        store.write_count_limits("{\"a\":1}").unwrap();
        assert_eq!(store.read_count_limits().as_deref(), Some("{\"a\":1}"));

        // The draft goes with its scan.
        store.write_draft(&id, r#"{"total":1}"#).unwrap();
        store.remove_dataset(&id).unwrap();
        assert!(!store.folder().join("drafts").join(format!("{id}.json")).exists());
    }
}
