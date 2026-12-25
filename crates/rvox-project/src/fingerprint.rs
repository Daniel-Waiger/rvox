//! A cheap check that a scan on disk is still the same data.

use rvox_core::{Error, Result};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Bytes read from the start and from the end of each sampled file.
const EDGE: u64 = 64 * 1024;

struct Item {
    name: String,
    size: u64,
    path: PathBuf,
}

/// Files that the operating system adds to folders on its own; they are not scan data.
fn is_system_file(name: &str) -> bool {
    name.starts_with('.') || name.eq_ignore_ascii_case("thumbs.db") || name.eq_ignore_ascii_case("desktop.ini")
}

fn missing_or_io(path: &Path, e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::NotFound {
        Error::NotFound(format!("{} does not exist", path.display()))
    } else {
        Error::io(path, e)
    }
}

/// The files of a scan, sorted by name.
fn list(source: &Path) -> Result<Vec<Item>> {
    let md = fs::metadata(source).map_err(|e| missing_or_io(source, e))?;
    if !md.is_dir() {
        // One volume file: its own name is left out, so a renamed copy still matches.
        return Ok(vec![Item { name: String::new(), size: md.len(), path: source.to_path_buf() }]);
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(source).map_err(|e| Error::io(source, e))? {
        let entry = entry.map_err(|e| Error::io(source, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_system_file(&name) {
            continue;
        }
        let path = entry.path();
        // On Windows the size comes with the folder listing (no extra request per file).
        let mut md = entry.metadata().map_err(|e| Error::io(&path, e))?;
        if md.file_type().is_symlink() {
            md = fs::metadata(&path).map_err(|e| Error::io(&path, e))?;
        }
        if md.is_file() {
            items.push(Item { name, size: md.len(), path });
        }
    }
    items.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(items)
}

/// Add up to `EDGE` bytes that start at `offset` to the hash, with their count first.
fn hash_part(hasher: &mut blake3::Hasher, file: &mut fs::File, offset: u64) -> std::io::Result<()> {
    file.seek(SeekFrom::Start(offset))?;
    let mut buffer = Vec::new();
    file.take(EDGE).read_to_end(&mut buffer)?;
    hasher.update(&(buffer.len() as u64).to_le_bytes());
    hasher.update(&buffer);
    Ok(())
}

/// Fingerprint of a scan folder or volume file that is fast on a network share. It does
/// not read the whole data.
///
/// What goes into the hash (BLAKE3):
/// 1. the number of files,
/// 2. the name and the size in bytes of every file, in name order,
/// 3. the first 64 KiB and the last 64 KiB of three files: the first, the middle and the
///    last one by name. With `n` files (counted from 0) these are the files number `0`,
///    `n / 2` (fraction dropped) and `n - 1`. Example: 5 files: numbers 0, 2 and 4.
///    Offsets: the start part begins at byte 0, the end part at byte `size - 65536`
///    (byte 0 for a smaller file, then both parts are the whole file).
///
/// So a file that is added, removed, renamed or has another size is always noticed. A
/// change of the content that keeps the size is noticed only inside the sampled parts.
///
/// For a folder only the files directly in it count (a scan is a flat folder of slices
/// and a log). Hidden files (name starts with a dot), `Thumbs.db` and `desktop.ini` are
/// ignored. For a single file the name does not count.
///
/// Errors: [`Error::NotFound`] when `source` does not exist, [`Error::Invalid`] for a
/// folder without files, [`Error::Io`] when it cannot be read.
pub fn fingerprint(source: &Path) -> Result<String> {
    let items = list(source)?;
    if items.is_empty() {
        return Err(Error::invalid(format!("{}: the folder has no files", source.display())));
    }
    let mut h = blake3::Hasher::new();
    h.update(b"rvox-scan-1\0");
    h.update(&(items.len() as u64).to_le_bytes());
    for item in &items {
        // The length before the name keeps ("ab", "c") different from ("a", "bc").
        h.update(&(item.name.len() as u64).to_le_bytes());
        h.update(item.name.as_bytes());
        h.update(&item.size.to_le_bytes());
    }
    let mut picks = vec![0, items.len() / 2, items.len() - 1];
    picks.dedup();
    for i in picks {
        let item = &items[i];
        let mut file = fs::File::open(&item.path).map_err(|e| Error::io(&item.path, e))?;
        h.update(&(i as u64).to_le_bytes());
        for offset in [0, item.size.saturating_sub(EDGE)] {
            hash_part(&mut h, &mut file, offset).map_err(|e| Error::io(&item.path, e))?;
        }
    }
    Ok(h.finalize().to_hex().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{copy_scan, make_scan};

    #[test]
    fn same_data_same_fingerprint() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        let b = d.path().join("b");
        make_scan(&a, 5);
        copy_scan(&a, &b);
        let base = fingerprint(&a).unwrap();
        assert_eq!(base.len(), 64);
        assert_eq!(fingerprint(&b).unwrap(), base);
        // system files do not count
        fs::write(b.join("Thumbs.db"), "x").unwrap();
        fs::write(b.join(".hidden"), "x").unwrap();
        fs::create_dir(b.join("sub")).unwrap();
        assert_eq!(fingerprint(&b).unwrap(), base);
    }

    #[test]
    fn added_removed_resized_renamed_or_edited_files_change_it() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        make_scan(&a, 5);
        let base = fingerprint(&a).unwrap();
        let changed = |edit: &dyn Fn(&Path)| {
            let b = d.path().join("b");
            let _ = fs::remove_dir_all(&b);
            copy_scan(&a, &b);
            edit(&b);
            fingerprint(&b).unwrap() != base
        };
        assert!(changed(&|b| fs::write(b.join("slice_0005.raw"), [0u8; 10]).unwrap()));
        assert!(changed(&|b| fs::remove_file(b.join("slice_0001.raw")).unwrap()));
        assert!(changed(&|b| fs::write(b.join("slice_0001.raw"), [0u8; 999]).unwrap()));
        assert!(changed(&|b| fs::rename(b.join("slice_0001.raw"), b.join("slice_0009.raw")).unwrap()));
        // same size, other content, in the middle file
        assert!(changed(&|b| fs::write(b.join("slice_0002.raw"), [9u8; 100]).unwrap()));
    }

    #[test]
    fn large_file_start_and_end_are_sampled() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("v.raw");
        let mut data = vec![0u8; 200_000];
        fs::write(&f, &data).unwrap();
        let base = fingerprint(&f).unwrap();
        for at in [0, 199_999] {
            data[at] = 1;
            fs::write(&f, &data).unwrap();
            assert_ne!(fingerprint(&f).unwrap(), base, "byte {at}");
            data[at] = 0;
        }
        // the middle of a large file is not read
        data[100_000] = 1;
        fs::write(&f, &data).unwrap();
        assert_eq!(fingerprint(&f).unwrap(), base);
        // a renamed single file keeps its fingerprint
        let g = d.path().join("w.raw");
        fs::rename(&f, &g).unwrap();
        assert_eq!(fingerprint(&g).unwrap(), base);
    }

    #[test]
    fn edge_cases() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(fingerprint(&d.path().join("nope")), Err(Error::NotFound(_))));
        assert!(matches!(fingerprint(d.path()), Err(Error::Invalid(_))));
        fs::write(d.path().join("empty"), []).unwrap();
        assert!(fingerprint(d.path()).is_ok());
    }
}
