//! Publish analysis CSV exports outside project folders.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub(super) fn write(path: &Path, project_folder: Option<&Path>, bytes: &[u8]) -> io::Result<()> {
    let destination = destination(path, project_folder)?;
    publish(&destination, |file| file.write_all(bytes))
}

fn destination(path: &Path, project_folder: Option<&Path>) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let name = path.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Choose a file to export."))?;
    let parent = path.parent().expect("an absolute path with a file name has a parent");
    check_folder(parent, project_folder)?;

    // Check both the chosen directory and its resolved location. A symlink or junction
    // can enter or leave a project folder, and the destination itself can be a link.
    let project_folder = project_folder.map(fs::canonicalize).transpose()?;
    let canonical_parent = fs::canonicalize(parent)?;
    check_resolved_folder(&canonical_parent, project_folder.as_deref())?;
    match fs::symlink_metadata(&path) {
        Ok(_) => {
            let resolved = fs::canonicalize(&path)?;
            if let Some(parent) = resolved.parent().filter(|parent| *parent != canonical_parent.as_path()) {
                check_resolved_folder(parent, project_folder.as_deref())?;
            }
            if !fs::metadata(&resolved)?.is_file() {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "Choose a regular file to export."));
            }
            Ok(resolved)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(canonical_parent.join(name)),
        Err(e) => Err(e),
    }
}

fn check_folder(folder: &Path, project_folder: Option<&Path>) -> io::Result<()> {
    if folder.ancestors().any(|ancestor| {
        ancestor.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("rvoxproj"))
            || project_folder.is_some_and(|project| same_folder(ancestor, project))
    }) {
        return Err(project_destination_error());
    }
    Ok(())
}

fn check_resolved_folder(folder: &Path, project_folder: Option<&Path>) -> io::Result<()> {
    check_folder(folder, project_folder)?;
    // A copied or renamed project can be opened without the usual extension. Check the
    // managed layout without reading the manifest, including while its backup is in use.
    if folder.ancestors().any(|ancestor| {
        ancestor.join("results").is_dir() && (ancestor.join("project.json").is_file() || ancestor.join("project.json.bak").is_file())
    }) {
        return Err(project_destination_error());
    }
    Ok(())
}

fn project_destination_error() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "Choose a location outside RVox project folders.")
}

fn same_folder(left: &Path, right: &Path) -> bool {
    #[cfg(windows)]
    {
        let mut right = right.components();
        left.components().all(|part| right.next().is_some_and(|p| part.as_os_str().eq_ignore_ascii_case(p.as_os_str())))
            && right.next().is_none()
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn publish(destination: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let parent = destination.parent().expect("an export destination has a parent");
    let mut temp = NamedTempFile::new_in(parent)?;
    write(temp.as_file_mut())?;
    temp.as_file().sync_all()?;
    temp.into_temp_path().persist(destination).map_err(|e| e.error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_exports_create_and_replace_csv() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("active.rvoxproj");
        fs::create_dir(&project).unwrap();
        let destination = dir.path().join("comparison.csv");
        write(&destination, Some(&project), b"before\n").unwrap();
        write(&destination, None, b"after\n").unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"after\n");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn project_files_are_protected_even_without_an_open_project() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("other.RvOxPrOj");
        let results = project.join("results/scan/saved-run");
        fs::create_dir_all(&results).unwrap();
        for path in [results.join("objects.csv"), project.join("project.json")] {
            fs::write(&path, b"reviewed").unwrap();
            assert_eq!(write(&path, None, b"export").unwrap_err().kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(fs::read(&path).unwrap(), b"reviewed");
        }
        let new = results.join("comparison.csv");
        assert_eq!(write(&new, None, b"export").unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert!(!new.exists());
    }

    #[test]
    fn an_open_project_without_an_extension_is_protected() {
        let dir = tempfile::tempdir().unwrap();
        let active = dir.path().join("active");
        let sibling = dir.path().join("active-export");
        fs::create_dir(&active).unwrap();
        fs::create_dir(&sibling).unwrap();
        let destination = active.join("comparison.csv");
        assert_eq!(write(&destination, Some(&active), b"export").unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert!(!destination.exists());
        write(&sibling.join("comparison.csv"), Some(&active), b"export").unwrap();
    }

    #[test]
    fn an_inactive_project_without_an_extension_is_protected() {
        let dir = tempfile::tempdir().unwrap();
        let active = dir.path().join("active.rvoxproj");
        fs::create_dir(&active).unwrap();
        let project = dir.path().join("archive");
        let results = project.join("results/scan/saved-run");
        fs::create_dir_all(&results).unwrap();
        let stored = results.join("objects.csv");
        fs::write(&stored, b"reviewed").unwrap();

        let manifest = project.join("project.json");
        let backup = project.join("project.json.bak");
        fs::write(&manifest, b"manifest").unwrap();
        for open_project in [None, Some(active.as_path())] {
            for destination in [&stored, &manifest] {
                assert_eq!(write(destination, open_project, b"export").unwrap_err().kind(), io::ErrorKind::PermissionDenied);
            }
        }
        assert_eq!(fs::read(&manifest).unwrap(), b"manifest");

        fs::rename(&manifest, &backup).unwrap();
        for destination in [&stored, &manifest, &backup] {
            assert_eq!(write(destination, None, b"export").unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
        assert!(!manifest.exists());
        assert_eq!(fs::read(&backup).unwrap(), b"manifest");
        assert_eq!(fs::read(&stored).unwrap(), b"reviewed");
    }

    #[test]
    fn an_unrelated_project_manifest_does_not_block_exports() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("project.json");
        fs::write(&manifest, br#"{"name":"application","version":"1.0.0"}"#).unwrap();
        let destination = dir.path().join("comparison.csv");
        write(&destination, None, b"export").unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"export");
    }

    #[test]
    fn interrupted_write_preserves_the_existing_export() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("comparison.csv");
        fs::write(&destination, b"old\n").unwrap();

        let error = publish(&destination, |file| {
            file.write_all(b"partial")?;
            Err(io::Error::new(io::ErrorKind::Interrupted, "interrupted export"))
        })
        .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert_eq!(fs::read(&destination).unwrap(), b"old\n");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn directory_and_file_aliases_into_a_project_are_protected() {
        #[cfg(unix)]
        use std::os::unix::fs::{symlink as symlink_dir, symlink as symlink_file};
        #[cfg(windows)]
        use std::os::windows::fs::{symlink_dir, symlink_file};

        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("archive");
        let results = project.join("results");
        fs::create_dir_all(&results).unwrap();
        fs::write(project.join("project.json"), b"manifest").unwrap();
        let stored = results.join("objects.csv");
        fs::write(&stored, b"reviewed").unwrap();
        let dir_alias = dir.path().join("alias");
        if let Err(e) = symlink_dir(&results, &dir_alias) {
            // Windows may require extra privileges to create symbolic links.
            if cfg!(windows) && e.raw_os_error() == Some(1314) {
                return;
            }
            panic!("creating the directory symlink: {e}");
        }
        let file_alias = dir.path().join("objects.csv");
        symlink_file(&stored, &file_alias).unwrap();
        for path in [dir_alias.join("objects.csv"), dir_alias.join("new.csv"), file_alias] {
            assert_eq!(write(&path, None, b"export").unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
        assert_eq!(fs::read(&stored).unwrap(), b"reviewed");
        assert!(!results.join("new.csv").exists());
    }
}
