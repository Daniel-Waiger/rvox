//! Small shared helpers: atomic writes, tolerant JSON merging, relative paths.

use rvox_core::{Error, Result};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

/// Write `bytes` to `path` atomically: temp file in the same folder, fsync, rename.
/// The temp file is removed on failure.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let name = path
        .file_name()
        .ok_or_else(|| Error::invalid(format!("not a file path: {}", path.display())))?
        .to_string_lossy()
        .into_owned();
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::io(path, e));
    }
    Ok(())
}

/// Deep-merge `over` onto `base`: objects merge key by key, everything else
/// in `over` replaces. A `null` in `over` never replaces a non-null default.
pub fn deep_merge(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(slot) => deep_merge(slot, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (slot, v) => {
            if !(v.is_null() && !slot.is_null()) {
                *slot = v.clone();
            }
        }
    }
}

/// Merge `stored` over `T::default()`. If the result does not deserialize,
/// retry field by field, dropping top-level fields that are invalid (logged).
pub fn merge_over_default<T: Serialize + DeserializeOwned + Default>(stored: &Value, what: &str) -> Result<T> {
    let default = serde_json::to_value(T::default()).map_err(|e| Error::other(e.to_string()))?;
    let mut merged = default.clone();
    deep_merge(&mut merged, stored);
    let first_err = match serde_json::from_value::<T>(merged) {
        Ok(v) => return Ok(v),
        Err(e) => e,
    };
    let Value::Object(stored_obj) = stored else {
        return Err(Error::invalid(format!("{what}: {first_err}")));
    };
    let mut acc = default;
    for (k, v) in stored_obj {
        let mut candidate = acc.clone();
        if let Value::Object(m) = &mut candidate {
            match m.get_mut(k) {
                Some(slot) => deep_merge(slot, v),
                None => {
                    m.insert(k.clone(), v.clone());
                }
            }
        }
        if serde_json::from_value::<T>(candidate.clone()).is_ok() {
            acc = candidate;
        } else {
            log::warn!("{what}: ignoring invalid field '{k}' (using default)");
        }
    }
    serde_json::from_value::<T>(acc).map_err(|e| Error::invalid(format!("{what}: {e}")))
}

fn norm_components(p: &Path) -> Vec<Component<'_>> {
    let mut out: Vec<Component> = Vec::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.last(), Some(Component::Normal(_))) => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

fn comp_eq(a: &Component, b: &Component) -> bool {
    if cfg!(windows) {
        a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Path of `target` relative to folder `base`, or `None` if impossible
/// (different drives / roots, or unresolvable paths).
pub fn relative_to(target: &Path, base: &Path) -> Option<PathBuf> {
    let t = std::path::absolute(target).ok()?;
    let b = std::path::absolute(base).ok()?;
    let tc = norm_components(&t);
    let bc = norm_components(&b);
    let common = tc.iter().zip(bc.iter()).take_while(|(x, y)| comp_eq(x, y)).count();
    if common == 0 {
        return None;
    }
    // A differing prefix/root component means different drives or shares.
    if matches!(tc[0], Component::Prefix(_)) && common < 2 {
        return None;
    }
    let mut out = PathBuf::new();
    for _ in common..bc.len() {
        out.push("..");
    }
    for c in &tc[common..] {
        out.push(c.as_os_str());
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn merge_basic() {
        let mut a = json!({"a":1,"b":{"c":2,"d":3},"e":[1,2]});
        deep_merge(&mut a, &json!({"b":{"c":9},"e":[7],"x":1,"a":null}));
        assert_eq!(a, json!({"a":1,"b":{"c":9,"d":3},"e":[7],"x":1}));
    }

    #[test]
    fn relative_paths() {
        let base = std::env::temp_dir().join("p").join("proj");
        let target = std::env::temp_dir().join("p").join("data").join("scan");
        let r = relative_to(&target, &base).unwrap();
        assert_eq!(r, PathBuf::from("..").join("data").join("scan"));
        let inner = base.join("scan");
        assert_eq!(relative_to(&inner, &base).unwrap(), PathBuf::from("scan"));
        assert_eq!(relative_to(&base, &base).unwrap(), PathBuf::from("."));
    }

    #[test]
    fn atomic_write_replaces() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("f.json");
        atomic_write(&p, b"one").unwrap();
        atomic_write(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }
}
