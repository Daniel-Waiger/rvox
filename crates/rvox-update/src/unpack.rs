//! Unpack a downloaded zip into the staging folder, and refuse anything unusual.

use crate::EXE_NAME;
use crate::names;
use rvox_core::{CancelToken, Error, Result};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::Path;

/// How much a download may hold.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub entries: usize,
    /// Bytes after unpacking, all files together.
    pub bytes: u64,
}

/// The limits for a real download.
pub const LIMITS: Limits = Limits { entries: 10_000, bytes: 2 * 1024 * 1024 * 1024 };
/// Most folder levels of one file.
const MAX_DEPTH: usize = 16;

fn refuse(why: impl std::fmt::Display) -> Error {
    Error::other(format!("the download is not accepted: {why}"))
}

struct Entry {
    index: usize,
    path: Vec<String>,
    is_dir: bool,
}

/// Unpack `zip_path` into the new folder `dest` and return the names of the files and
/// folders directly in it, sorted. `rvox.exe` must be one of them. When every entry is
/// inside a folder named `folder` (the name of the download), that folder is left out.
///
/// Refused: absolute paths, `..`, links, encrypted entries, names that Windows does not
/// allow, the names `versions` and `no-updates.txt` at the top, the same file twice, and
/// more entries or bytes than `limits` allows.
pub fn unpack(zip_path: &Path, dest: &Path, folder: &str, limits: Limits, cancel: &CancelToken) -> Result<Vec<String>> {
    let file = std::fs::File::open(zip_path).map_err(|e| Error::io(zip_path, e))?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(|e| refuse(format!("it is not a good zip file ({e})")))?;
    if zip.len() > limits.entries {
        return Err(refuse(format!("it has {} entries", zip.len())));
    }
    // First look at every name, then write: a bad entry stops everything before the first file.
    let mut names_in_zip = Vec::with_capacity(zip.len());
    let mut declared = 0u64;
    for index in 0..zip.len() {
        cancel.check()?;
        let entry = zip.by_index(index).map_err(|e| refuse(format!("entry {index}: {e}")))?;
        let name = entry.name().map_err(|e| refuse(format!("entry {index}: {e}")))?.into_owned();
        if entry.is_symlink() {
            return Err(refuse(format!("{name:?} is a link")));
        }
        if entry.encrypted() {
            return Err(refuse(format!("{name:?} is encrypted")));
        }
        declared = declared.saturating_add(entry.size());
        names_in_zip.push((index, name, entry.is_dir()));
    }
    if declared > limits.bytes {
        return Err(refuse(format!("it unpacks to {declared} bytes")));
    }
    let prefix = format!("{folder}/");
    let inside = names_in_zip.iter().all(|(_, n, _)| n.starts_with(&prefix));

    let mut entries = Vec::new();
    let mut files_seen = HashSet::new();
    let mut top = Vec::new();
    let mut has_exe = false;
    for (index, name, is_dir) in names_in_zip {
        let rest = if inside { &name[prefix.len()..] } else { name.as_str() };
        let rest = if is_dir { rest.strip_suffix('/').unwrap_or(rest) } else { rest };
        if rest.is_empty() && is_dir && inside {
            continue;
        }
        // An absolute path starts with an empty part, so it is refused here too.
        let path: Vec<String> = rest.split('/').map(str::to_string).collect();
        if path.len() > MAX_DEPTH || !path.iter().all(|p| names::is_safe(p)) || !names::is_safe_top(&path[0]) {
            return Err(refuse(format!("the path {name:?} is not allowed")));
        }
        if !is_dir && !files_seen.insert(rest.to_lowercase()) {
            return Err(refuse(format!("{name:?} is in it two times")));
        }
        has_exe |= !is_dir && rest == EXE_NAME;
        top.push(path[0].clone());
        entries.push(Entry { index, path, is_dir });
    }
    if !has_exe {
        return Err(refuse(format!("there is no {EXE_NAME} at the top")));
    }
    top.sort();
    top.dedup();

    std::fs::create_dir(dest).map_err(|e| Error::io(dest, e))?;
    let mut written = 0u64;
    let mut block = vec![0u8; 64 * 1024];
    for e in entries {
        cancel.check()?;
        let target = e.path.iter().fold(dest.to_path_buf(), |p, part| p.join(part));
        if e.is_dir {
            std::fs::create_dir_all(&target).map_err(|err| Error::io(&target, err))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|err| Error::io(parent, err))?;
        }
        let mut from = zip.by_index(e.index).map_err(|err| refuse(format!("entry {}: {err}", e.index)))?;
        let mut to = std::fs::File::options().write(true).create_new(true).open(&target).map_err(|err| Error::io(&target, err))?;
        loop {
            cancel.check()?;
            // The checksum of each entry is tested by the zip reader at its end.
            let n = from.read(&mut block).map_err(|err| refuse(format!("{} is damaged ({err})", e.path.join("/"))))?;
            if n == 0 {
                break;
            }
            written += n as u64;
            // The sizes written in the zip can be false, so the real bytes are counted too.
            if written > limits.bytes {
                return Err(refuse("it unpacks to more bytes than allowed"));
            }
            to.write_all(&block[..n]).map_err(|err| Error::io(&target, err))?;
        }
    }
    Ok(top)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;
    use zip::write::SimpleFileOptions;

    /// A zip in memory. A name that ends in "/" is a folder.
    pub(crate) fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            let o = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            if let Some(dir) = name.strip_suffix('/') {
                w.add_directory(dir, o).unwrap();
            } else {
                w.start_file(*name, o).unwrap();
                w.write_all(data).unwrap();
            }
        }
        w.finish().unwrap().into_inner()
    }

    fn run(files: &[(&str, &[u8])], limits: Limits) -> (Result<Vec<String>>, tempfile::TempDir) {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("a.zip");
        std::fs::write(&zip, zip_of(files)).unwrap();
        (unpack(&zip, &d.path().join("out"), "rvox-1.0.0-windows-x64", limits, &CancelToken::new()), d)
    }

    #[test]
    fn the_layout_of_a_real_download() {
        let p = "rvox-1.0.0-windows-x64";
        let names = [format!("{p}/"), format!("{p}/rvox.exe"), format!("{p}/manual/index.html"), format!("{p}/manual/img/a.png"), format!("{p}/LICENSE.txt")];
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), b"x".as_slice())).collect();
        let (r, d) = run(&files, LIMITS);
        assert_eq!(r.unwrap(), ["LICENSE.txt", "manual", "rvox.exe"]);
        assert!(d.path().join("out/manual/img/a.png").is_file());
        // The same without the folder around it.
        let (r, _d) = run(&[("rvox.exe", b"x"), ("manual/", b""), ("manual/i.html", b"y")], LIMITS);
        assert_eq!(r.unwrap(), ["manual", "rvox.exe"]);
    }

    #[test]
    fn refusals() {
        let ok: (&str, &[u8]) = ("rvox.exe", b"x");
        for bad in [
            "../evil", "a/../../evil", "/abs", "C:/x", "a\\b", "versions/previous/rvox.exe", "Versions/x", "no-updates.txt", "nul", "a//b", "./x", "x./y",
        ] {
            let (r, d) = run(&[ok, (bad, b"y")], LIMITS);
            let e = r.expect_err(bad).to_string();
            assert!(e.contains("not accepted"), "{bad}: {e}");
            assert!(!d.path().join("out").exists(), "{bad}: nothing is written");
            assert!(!d.path().join("evil").exists());
        }
        // No rvox.exe at the top.
        for files in [&[("manual/rvox.exe", b"x".as_slice())][..], &[("other-folder/rvox.exe", b"x".as_slice())][..], &[("RVOX.txt", b"x".as_slice())][..]] {
            assert!(run(files, LIMITS).0.is_err());
        }
        // The same file twice, in different letters.
        assert!(run(&[ok, ("A.txt", b"1"), ("a.TXT", b"2")], LIMITS).0.is_err());
        // Too many entries, too many bytes.
        assert!(run(&[ok, ("b", b"1")], Limits { entries: 1, bytes: 100 }).0.is_err());
        assert!(run(&[("rvox.exe", &[0u8; 200])], Limits { entries: 5, bytes: 100 }).0.is_err());
        assert!(run(&[("rvox.exe", &[0u8; 100])], Limits { entries: 5, bytes: 100 }).0.is_ok());
    }

    #[test]
    fn links_damage_and_cancel() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("a.zip");
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        w.start_file("rvox.exe", SimpleFileOptions::default()).unwrap();
        w.write_all(b"x").unwrap();
        w.add_symlink("link", "/etc", SimpleFileOptions::default()).unwrap();
        std::fs::write(&zip, w.finish().unwrap().into_inner()).unwrap();
        let e = unpack(&zip, &d.path().join("out"), "f", LIMITS, &CancelToken::new()).unwrap_err().to_string();
        assert!(e.contains("link"), "{e}");

        std::fs::write(&zip, b"this is not a zip").unwrap();
        assert!(unpack(&zip, &d.path().join("out"), "f", LIMITS, &CancelToken::new()).is_err());
        assert!(unpack(&d.path().join("none.zip"), &d.path().join("out"), "f", LIMITS, &CancelToken::new()).is_err());

        std::fs::write(&zip, zip_of(&[("rvox.exe", b"x")])).unwrap();
        let c = CancelToken::new();
        c.cancel();
        assert!(matches!(unpack(&zip, &d.path().join("out"), "f", LIMITS, &c), Err(Error::Cancelled)));
        // The destination must be new.
        std::fs::create_dir(d.path().join("out")).unwrap();
        assert!(unpack(&zip, &d.path().join("out"), "f", LIMITS, &CancelToken::new()).is_err());
    }
}
