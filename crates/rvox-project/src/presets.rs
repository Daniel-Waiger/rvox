//! Versioned project presets stored as portable recipe documents.

use crate::files::{is_safe_id, safe_id};
use crate::store::ProjectStore;
use rvox_core::{Error, Result};
use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use tempfile::{NamedTempFile, TempPath};

const RECIPES: &str = "recipes";
const EXTENSION: &str = ".rvoxrecipe.json";
const MAX_BYTES: usize = 1024 * 1024;

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn require_directory(path: &Path, metadata: &Metadata) -> Result<()> {
    if !metadata.is_dir() || is_link(metadata) {
        return Err(Error::invalid(format!("not a plain project directory: {}", path.display())));
    }
    Ok(())
}

fn directory_exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            require_directory(path, &metadata)?;
            Ok(true)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::io(path, e)),
    }
}

fn check_size(bytes: u64) -> Result<()> {
    if bytes > MAX_BYTES as u64 {
        return Err(Error::invalid("recipe exceeds 1 MiB"));
    }
    Ok(())
}

impl ProjectStore {
    fn recipe_folder(&self) -> Result<PathBuf> {
        let root = self.folder();
        let metadata = fs::symlink_metadata(root).map_err(|e| Error::io(root, e))?;
        require_directory(root, &metadata)?;
        Ok(root.join(RECIPES))
    }

    /// List the sorted storage IDs of the regular recipe files in this project.
    pub fn list_recipe_presets(&self) -> Result<Vec<String>> {
        let folder = self.recipe_folder()?;
        if !directory_exists(&folder)? {
            return Ok(Vec::new());
        }
        let mut ids = Vec::new();
        for entry in fs::read_dir(&folder).map_err(|e| Error::io(&folder, e))? {
            let entry = entry.map_err(|e| Error::io(&folder, e))?;
            let name = entry.file_name();
            let Some(id) = name.to_str().and_then(|name| name.strip_suffix(EXTENSION)).filter(|id| is_safe_id(id)) else {
                continue;
            };
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).map_err(|e| Error::io(&path, e))?;
            if metadata.is_file() && !is_link(&metadata) {
                ids.push(id.to_string());
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    /// Read at most 1 MiB of portable recipe data by storage ID.
    pub fn read_recipe_preset(&self, id: &str) -> Result<Vec<u8>> {
        if !is_safe_id(id) {
            return Err(Error::invalid(format!("invalid recipe preset ID: {id:?}")));
        }
        let folder = self.recipe_folder()?;
        if !directory_exists(&folder)? {
            return Err(Error::NotFound(format!("no recipe preset {id:?} in the project")));
        }
        let path = folder.join(format!("{id}{EXTENSION}"));
        let metadata = fs::symlink_metadata(&path).map_err(|e| Error::io(&path, e))?;
        if !metadata.is_file() || is_link(&metadata) {
            return Err(Error::invalid(format!("not a plain recipe preset file: {}", path.display())));
        }
        check_size(metadata.len())?;
        let file = File::open(&path).map_err(|e| Error::io(&path, e))?;
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| Error::io(&path, e))?;
        check_size(bytes.len() as u64)?;
        Ok(bytes)
    }

    /// Save portable recipe data as a new preset and return its storage ID.
    ///
    /// Reusing a title allocates a suffix and preserves the earlier presets.
    pub fn save_recipe_preset(&self, title: &str, bytes: &[u8]) -> Result<String> {
        self.writable()?;
        check_size(bytes.len() as u64)?;
        let folder = self.recipe_folder()?;
        match fs::create_dir(&folder) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(Error::io(&folder, e)),
        }
        let metadata = fs::symlink_metadata(&folder).map_err(|e| Error::io(&folder, e))?;
        require_directory(&folder, &metadata)?;
        // Tempfile's Windows publication uses the path directly with Win32.
        #[cfg(windows)]
        let folder = fs::canonicalize(&folder).map_err(|e| Error::io(&folder, e))?;
        let mut temp = NamedTempFile::new_in(&folder).map_err(|e| Error::io(&folder, e))?;
        temp.write_all(bytes).map_err(|e| Error::io(temp.path(), e))?;
        temp.as_file().sync_all().map_err(|e| Error::io(temp.path(), e))?;
        publish_preset(&folder, temp.into_temp_path(), &safe_id(title))
    }
}

fn publish_preset(folder: &Path, mut temp: TempPath, base: &str) -> Result<String> {
    for revision in 1..=u64::MAX {
        let id = if revision == 1 { base.to_string() } else { format!("{base}-{revision}") };
        let path = folder.join(format!("{id}{EXTENSION}"));
        match fs::symlink_metadata(&path) {
            Ok(_) => continue,
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(Error::io(&path, e)),
        }
        // Publish the fully written file. Another writer may have claimed this
        // name since the existence check.
        match temp.persist_noclobber(&path) {
            Ok(()) => return Ok(id),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => temp = e.path,
            Err(e) => return Err(Error::io(&path, e.error)),
        }
    }
    Err(Error::other("no available recipe preset ID"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::project_with;

    #[test]
    fn presets_are_versioned_without_changing_project_json() {
        let (_dir, store) = project_with(&[]);
        let project_file = store.folder().join("project.json");
        let original = fs::read(&project_file).unwrap();
        assert!(store.list_recipe_presets().unwrap().is_empty());
        let first = store.save_recipe_preset("My Count", br#"{"version":1}"#).unwrap();
        let second = store.save_recipe_preset("My Count", br#"{"version":1,"title":"Second"}"#).unwrap();
        assert_eq!(first, "my_count");
        assert_eq!(second, "my_count-2");
        let reader = ProjectStore::open_read_only(store.folder()).unwrap();
        assert_eq!(reader.list_recipe_presets().unwrap(), ["my_count", "my_count-2"]);
        assert_eq!(reader.read_recipe_preset(&first).unwrap(), br#"{"version":1}"#);
        assert_eq!(reader.read_recipe_preset(&second).unwrap(), br#"{"version":1,"title":"Second"}"#);
        assert!(reader.save_recipe_preset("My Count", b"{}").is_err());
        assert_eq!(fs::read_dir(store.folder().join(RECIPES)).unwrap().count(), 2);
        assert_eq!(fs::read(project_file).unwrap(), original);
    }

    #[test]
    fn presets_are_bounded_immediate_regular_files() {
        let (_dir, store) = project_with(&[]);
        let mut bytes = vec![b' '; MAX_BYTES];
        let id = store.save_recipe_preset("Largest", &bytes).unwrap();
        assert_eq!(store.read_recipe_preset(&id).unwrap(), bytes);
        bytes.push(b' ');
        assert!(store.save_recipe_preset("Too big", &bytes).is_err());
        assert!(store.read_recipe_preset("../largest").is_err());
        let folder = store.folder().join(RECIPES);
        fs::write(folder.join("largest.rvoxrecipe.json"), bytes).unwrap();
        fs::create_dir(folder.join("nested.rvoxrecipe.json")).unwrap();
        fs::write(folder.join("nested.rvoxrecipe.json/another.rvoxrecipe.json"), b"{}").unwrap();
        fs::write(folder.join("ignored.json"), b"{}").unwrap();
        assert_eq!(store.list_recipe_presets().unwrap(), ["largest"]);
        assert!(store.read_recipe_preset("largest").is_err());
        assert!(store.read_recipe_preset("nested").is_err());
        assert_eq!(store.save_recipe_preset("Nested", b"{}").unwrap(), "nested-2");
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn presets_do_not_follow_symbolic_links() {
        #[cfg(unix)]
        use std::os::unix::fs::{symlink as symlink_dir, symlink as symlink_file};
        #[cfg(windows)]
        use std::os::windows::fs::{symlink_dir, symlink_file};

        let (dir, store) = project_with(&[]);
        let outside = dir.path().join("outside");
        fs::create_dir(&outside).unwrap();
        let original = outside.join("original.rvoxrecipe.json");
        fs::write(&original, b"original").unwrap();
        let folder = store.folder().join(RECIPES);
        if let Err(e) = symlink_dir(&outside, &folder) {
            // Windows can restrict symlink creation to administrators.
            if cfg!(windows) && e.raw_os_error() == Some(1314) {
                return;
            }
            panic!("creating the recipe folder symlink: {e}");
        }
        assert!(store.list_recipe_presets().is_err());
        assert!(store.read_recipe_preset("original").is_err());
        assert!(store.save_recipe_preset("Original", b"{}").is_err());
        #[cfg(unix)]
        fs::remove_file(&folder).unwrap();
        #[cfg(windows)]
        fs::remove_dir(&folder).unwrap();
        fs::create_dir(&folder).unwrap();
        symlink_file(&original, folder.join("original.rvoxrecipe.json")).unwrap();
        assert!(store.list_recipe_presets().unwrap().is_empty());
        assert!(store.read_recipe_preset("original").is_err());
        assert_eq!(store.save_recipe_preset("Original", b"{}").unwrap(), "original-2");
        assert_eq!(fs::read(original).unwrap(), b"original");
    }

    #[test]
    fn simultaneous_saves_get_separate_ids() {
        let (_dir, store) = project_with(&[]);
        let folder = store.folder();
        let second = ProjectStore::open(folder).unwrap();
        let (first_id, second_id) = std::thread::scope(|scope| {
            let other = scope.spawn(move || second.save_recipe_preset("Same title", b"second").unwrap());
            let first_id = store.save_recipe_preset("Same title", b"first").unwrap();
            (first_id, other.join().unwrap())
        });
        assert_ne!(first_id, second_id);
        assert_eq!(store.read_recipe_preset(&first_id).unwrap(), b"first");
        assert_eq!(store.read_recipe_preset(&second_id).unwrap(), b"second");
    }
}
