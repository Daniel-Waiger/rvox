//! Atomic writes, hashes, safe names and the check of stored file paths.

use crate::time::unix_now;
use rvox_core::{Error, Result};
use std::fs::{self, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Longest id that [`safe_id`] makes, before a `_2` style suffix.
const MAX_ID: usize = 64;

pub(crate) fn is_link(metadata: &Metadata) -> bool {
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

pub(crate) fn require_directory(path: &Path, metadata: &Metadata) -> Result<()> {
    if !metadata.is_dir() || is_link(metadata) {
        return Err(Error::invalid(format!("not a plain project directory: {}", path.display())));
    }
    Ok(())
}

pub(crate) fn directory_exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            require_directory(path, &metadata)?;
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::io(path, e)),
    }
}

/// A text that no other call in this or another running process gives.
pub(crate) fn unique_token() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    format!("{}-{}-{nanos}-{}", std::process::id(), unix_now(), COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// Write `bytes` to `path` atomically: temporary file in the same folder, flush to disk,
/// rename over the target. A reader sees the old or the new content, never a part.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(Error::invalid(format!("not a file path: {}", path.display())));
    };
    let tmp = dir.join(format!(".{}.{}.tmp", name.to_string_lossy(), unique_token()));
    let result = (|| {
        let mut f = std::fs::File::create_new(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    result.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(path, e)
    })
}

/// BLAKE3 hash of a text as 64 hex characters; used for rules and classifier files.
pub fn hash_text(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

/// Stream raw bytes into a BLAKE3 hash, returned as 64 hex characters.
pub fn hash_reader(reader: impl Read) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(reader)?;
    Ok(hasher.finalize().to_hex().to_string())
}

/// Names that Windows treats as devices, not as files, with or without an extension.
fn is_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
    match stem.as_str() {
        "con" | "prn" | "aux" | "nul" => true,
        s => {
            let b = s.as_bytes();
            b.len() == 4 && (s.starts_with("com") || s.starts_with("lpt")) && b[3].is_ascii_digit()
        }
    }
}

/// Make a name usable as a file name on every system: only `a-z`, `0-9`, `_` and `-`
/// remain (upper case becomes lower case, every run of other characters becomes one `_`),
/// at most 64 characters, never empty (`unnamed`) and never a Windows device name.
///
/// Example: `"My Scan (2)"` gives `my_scan_2`.
pub fn safe_id(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
        if out.len() >= MAX_ID {
            break;
        }
    }
    let mut out = out.trim_matches('_').to_string();
    if out.is_empty() {
        out.push_str("unnamed");
    }
    if is_reserved_name(&out) {
        out.push('_');
    }
    out
}

/// True when `id` can be used as a file name: the characters of [`safe_id`] only.
/// Ids from a project file are checked with this before they become part of a path.
pub(crate) fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 2 * MAX_ID
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        && !is_reserved_name(id)
}

/// The parts of a stored file path, or `None` when the path is not a plain relative path
/// with `/` separators (absolute, drive letter, backslash, `.`, `..`, empty part,
/// part ending in a dot or space (Windows drops those), device name).
pub(crate) fn plain_parts(path: &Path) -> Option<Vec<&str>> {
    let text = path.to_str()?;
    if text.contains(['\\', ':']) || text.chars().any(char::is_control) {
        return None;
    }
    let parts: Vec<&str> = text.split('/').collect();
    let good = |p: &&str| !p.is_empty() && !p.ends_with(['.', ' ']) && !is_reserved_name(p);
    parts.iter().all(good).then_some(parts)
}

/// Absolute path of a classifier file (`classifiers/<file>`), or an error.
pub(crate) fn classifier_path(folder: &Path, stored: &Path) -> Result<PathBuf> {
    match plain_parts(stored).as_deref() {
        Some(["classifiers", file]) => Ok(folder.join("classifiers").join(file)),
        _ => Err(Error::invalid(format!("unsafe classifier file path in the project: {:?}", stored))),
    }
}

/// Absolute path of a result file (`results/<dataset id>/<run>/<file>`), or an error.
pub(crate) fn result_path(folder: &Path, stored: &Path, dataset_id: &str) -> Result<PathBuf> {
    match plain_parts(stored).as_deref() {
        Some(["results", id, run, file]) if *id == dataset_id && is_safe_id(id) => {
            Ok(folder.join("results").join(id).join(run).join(file))
        }
        _ => Err(Error::invalid(format!("unsafe result file path in the project: {:?}", stored))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_ids() {
        assert_eq!(safe_id("My Scan (2)"), "my_scan_2");
        assert_eq!(safe_id("a-b_c"), "a-b_c");
        assert_eq!(safe_id("../x"), "x");
        assert_eq!(safe_id(""), "unnamed");
        assert_eq!(safe_id("   "), "unnamed");
        assert_eq!(safe_id("\u{e9}\u{4e2d}"), "unnamed");
        assert_eq!(safe_id("CON"), "con_");
        assert_eq!(safe_id("com3"), "com3_");
        assert_eq!(safe_id(&"a".repeat(500)).len(), MAX_ID);
        for name in ["My Scan (2)", "../x", "", "nul", "c:\\a"] {
            assert!(is_safe_id(&safe_id(name)), "{name}");
        }
        for bad in ["", "../x", "a/b", "a\\b", "A", "a.b", "nul", "c:"] {
            assert!(!is_safe_id(bad), "{bad}");
        }
    }

    #[test]
    fn stored_paths() {
        let f = Path::new("p");
        assert_eq!(classifier_path(f, Path::new("classifiers/a-v1.json")).unwrap(), f.join("classifiers").join("a-v1.json"));
        for bad in [
            "/abs/x",
            "classifiers/../x",
            "../classifiers/x",
            "classifiers\\x",
            "C:/classifiers/x",
            "classifiers//x",
            "classifiers/.. ",
            "classifiers/con.json",
            "results/x",
            "classifiers",
            "",
        ] {
            assert!(classifier_path(f, Path::new(bad)).is_err(), "{bad}");
        }
        assert!(result_path(f, Path::new("results/a/c-v1/labels.rvseg"), "a").is_ok());
        assert!(result_path(f, Path::new("results/b/c-v1/labels.rvseg"), "a").is_err());
        assert!(result_path(f, Path::new("results/a/../labels.rvseg"), "a").is_err());
        assert!(result_path(f, Path::new("results/a/labels.rvseg"), "a").is_err());
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("f.json");
        atomic_write(&p, b"one").unwrap();
        atomic_write(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
        // the target is a folder: error, and the temporary file is removed
        let sub = d.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        assert!(atomic_write(&sub, b"x").is_err());
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2);
    }

    #[test]
    fn text_hash() {
        assert_eq!(hash_text(""), "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262");
        assert_ne!(hash_text("a"), hash_text("b"));
        assert_ne!(unique_token(), unique_token());
    }

    #[test]
    fn byte_stream_hash() {
        assert_eq!(hash_reader(&b"recipe bytes"[..]).unwrap(), hash_text("recipe bytes"));
    }
}
