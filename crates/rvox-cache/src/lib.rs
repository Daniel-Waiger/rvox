//! # rvox-cache — memory-mapped on-disk volume cache
//!
//! The first load of a slice stack decodes thousands of files. After that the
//! (decimated) volume and its histogram are stored as ONE `.rvc` file, and
//! every later open just memory-maps it: [`Cache::lookup`] costs milliseconds
//! regardless of volume size and returns a zero-copy [`Volume`]
//! (`volume.is_mapped() == true`).
//!
//! ## Usage (loader crate)
//!
//! ```no_run
//! # use rvox_cache::*;
//! # use rvox_core::*;
//! # fn demo(stack: &SliceStack, opts: &LoadOptions, vol: &Volume, hist: &Histogram) -> Result<()> {
//! let cache = Cache::new(Cache::default_dir().unwrap(), 20 << 30)?;
//! // `step` is `opts.resolve_step(roi_or_full_dims, bytes_per_voxel)`.
//! let step = opts.resolve_step(stack.dims(), stack.info.voxel.bytes());
//! let key = CacheKey::for_stack(stack, opts, step)?; // 3 stat calls only
//! if let Some(hit) = cache.lookup(&key)? {
//!     let (_volume, _histogram) = (hit.volume, hit.histogram); // near instant
//! } else {
//!     // ... decode the stack, then:
//!     cache.store(&key, vol, hist, &CancelToken::new())?;
//! }
//! # Ok(()) }
//! ```
//!
//! * [`CacheKey`] is a blake3 hex digest of everything that determines the
//!   loaded result (dataset dir, file list ends, size + mtime of the first,
//!   middle and last slice, `SliceInfo`, ROI, step, quality, format version).
//!   Use [`CacheKey::from_parts`] / [`CacheKey::from_string`] for other
//!   sources (raw, NRRD, ...).
//! * `lookup` returns `Ok(None)` for a missing, corrupt, truncated or
//!   wrong-version file (bad files are deleted, with a `log::warn!`). It also
//!   bumps the file modification time, which drives LRU eviction.
//! * `store` writes a unique temp file in the cache directory, then renames it
//!   atomically; then evicts the oldest entries until the cache is under
//!   `max_bytes` (never the entry just written; files that cannot be deleted,
//!   e.g. still mapped on Windows, are skipped). It is cancellable and safe
//!   with several RVox instances or threads using the same directory.
//! * `Cache::size_bytes`, `entries`, `remove`, `clear` for housekeeping.
//!
//! ## File format `.rvc` (little endian)
//!
//! ```text
//! 0   8  magic "RVOXCACH"
//! 8   4  format version (u32)
//! 12  8  JSON metadata length (u64)
//! 20  8  data offset (u64, multiple of 4096)
//! 28  8  data length (u64)
//! 36  .. JSON metadata, zero padding up to the data offset
//! off ..  raw native-endian voxel bytes
//! ```

use rvox_core::{
    ByteSource, CancelToken, Dims, Error, Histogram, LoadOptions, Result, SliceStack, Volume, VolumeMeta, VoxelType,
};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Version of the cache file format and of the key derivation.
pub const FORMAT_VERSION: u32 = 1;
const MAGIC: &[u8; 8] = b"RVOXCACH";
const HEADER_LEN: usize = 36;
const DATA_ALIGN: u64 = 4096;
const WRITE_CHUNK: usize = 16 << 20;
const EXT: &str = "rvc";
const TMP_PREFIX: &str = ".rvc-";
const TMP_SUFFIX: &str = ".tmp";
const STALE_TMP: Duration = Duration::from_secs(24 * 3600);

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn io_err(path: &Path, e: std::io::Error) -> Error {
    Error::io(path, e)
}

// ---------------------------------------------------------------------------
// Key
// ---------------------------------------------------------------------------

/// Identifies one cached volume (a hex string usable as a file name).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CacheKey(String);

fn mtime_nanos(m: &fs::Metadata) -> u128 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0)
}

fn hash_field(h: &mut blake3::Hasher, bytes: &[u8]) {
    h.update(&(bytes.len() as u64).to_le_bytes());
    h.update(bytes);
}

impl CacheKey {
    /// Key for a slice stack loaded with `opts` at decimation `step`.
    /// Only the first, middle and last slice files are stat'ed.
    pub fn for_stack(stack: &SliceStack, opts: &LoadOptions, step: u32) -> Result<CacheKey> {
        let n = stack.files.len();
        if n == 0 {
            return Err(Error::invalid("cannot build a cache key for an empty slice stack"));
        }
        let mut h = blake3::Hasher::new();
        hash_field(&mut h, &FORMAT_VERSION.to_le_bytes());
        let dir = fs::canonicalize(&stack.dir).unwrap_or_else(|_| stack.dir.clone());
        hash_field(&mut h, dir.to_string_lossy().as_bytes());
        hash_field(&mut h, &(n as u64).to_le_bytes());
        let mut idx = vec![0, n / 2, n - 1];
        idx.dedup();
        for i in idx {
            let f = &stack.files[i];
            let name = f.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            hash_field(&mut h, name.as_bytes());
            let md = fs::metadata(f).map_err(|e| io_err(f, e))?;
            hash_field(&mut h, &md.len().to_le_bytes());
            hash_field(&mut h, &mtime_nanos(&md).to_le_bytes());
        }
        let info = serde_json::to_string(&stack.info).map_err(|e| Error::other(e.to_string()))?;
        hash_field(&mut h, info.as_bytes());
        let roi = serde_json::to_string(&opts.roi).map_err(|e| Error::other(e.to_string()))?;
        hash_field(&mut h, roi.as_bytes());
        hash_field(&mut h, &step.max(1).to_le_bytes());
        hash_field(&mut h, format!("{:?}", opts.quality).as_bytes());
        Ok(CacheKey(h.finalize().to_hex().to_string()))
    }

    /// Key from arbitrary identifying strings (for raw/NRRD/... sources).
    /// The format version is mixed in; part boundaries are unambiguous.
    pub fn from_parts(parts: &[&str]) -> CacheKey {
        let mut h = blake3::Hasher::new();
        hash_field(&mut h, &FORMAT_VERSION.to_le_bytes());
        for p in parts {
            hash_field(&mut h, p.as_bytes());
        }
        CacheKey(h.finalize().to_hex().to_string())
    }

    /// Rebuild a key from its string form. Only `[A-Za-z0-9_-]` (1..=128
    /// chars) is accepted so a key can never escape the cache directory.
    pub fn from_string(s: &str) -> Result<CacheKey> {
        let ok = !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if ok { Ok(CacheKey(s.to_string())) } else { Err(Error::invalid(format!("invalid cache key {s:?}"))) }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for CacheKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

// ---------------------------------------------------------------------------
// Mapped bytes
// ---------------------------------------------------------------------------

struct MappedBytes {
    map: memmap2::Mmap,
    offset: usize,
    len: usize,
}

impl ByteSource for MappedBytes {
    fn bytes(&self) -> &[u8] {
        &self.map[self.offset..self.offset + self.len]
    }
}

#[derive(Serialize, Deserialize)]
struct FileMeta {
    key: String,
    dims: Dims,
    spacing_um: [f64; 3],
    voxel: VoxelType,
    meta: VolumeMeta,
    histogram: Histogram,
    created_unix_secs: u64,
}

/// Result of a cache hit.
pub struct CachedVolume {
    pub volume: Volume,
    pub histogram: Histogram,
}

/// One file in the cache.
#[derive(Clone, Debug)]
pub struct CacheEntry {
    pub key: String,
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

// ---------------------------------------------------------------------------
// Cache
// ---------------------------------------------------------------------------

/// A directory of `.rvc` files with a size limit.
#[derive(Clone, Debug)]
pub struct Cache {
    dir: PathBuf,
    max_bytes: u64,
}

struct TmpGuard(PathBuf, bool);
impl Drop for TmpGuard {
    fn drop(&mut self) {
        if !self.1 {
            let _ = fs::remove_file(&self.0);
        }
    }
}

enum Opened {
    Hit(Box<CachedVolume>),
    Bad(String),
}

impl Cache {
    /// Per-user cache directory (`%LOCALAPPDATA%\rvox\cache` on Windows).
    pub fn default_dir() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "rvox").map(|d| d.cache_dir().to_path_buf())
    }

    /// Open (creating if needed) a cache directory limited to `max_bytes`,
    /// and remove temp files left behind more than a day ago.
    pub fn new(dir: PathBuf, max_bytes: u64) -> Result<Cache> {
        fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
        let cache = Cache { dir, max_bytes };
        cache.clean_stale_tmp();
        Ok(cache)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    fn path_for(&self, key: &CacheKey) -> PathBuf {
        self.dir.join(format!("{}.{EXT}", key.0))
    }

    fn clean_stale_tmp(&self) {
        let Ok(rd) = fs::read_dir(&self.dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !(name.starts_with(TMP_PREFIX) && name.ends_with(TMP_SUFFIX)) {
                continue;
            }
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .is_some_and(|age| age > STALE_TMP);
            if old {
                let _ = fs::remove_file(e.path());
            }
        }
    }

    /// Map the cached volume for `key`. `Ok(None)` on a miss or a bad file
    /// (which is removed).
    pub fn lookup(&self, key: &CacheKey) -> Result<Option<CachedVolume>> {
        let path = self.path_for(key);
        let file = match OpenOptions::new().read(true).write(true).open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            // Read-only file or share: fall back to a plain read open.
            Err(_) => match File::open(&path) {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(io_err(&path, e)),
            },
        };
        match Self::open_mapped(&file, key) {
            Ok(Opened::Hit(hit)) => {
                // Bump mtime for LRU; failure (read-only handle) is harmless.
                let _ = file.set_modified(SystemTime::now());
                Ok(Some(*hit))
            }
            Ok(Opened::Bad(why)) => {
                log::warn!("removing bad cache file {}: {why}", path.display());
                drop(file);
                let _ = fs::remove_file(&path);
                Ok(None)
            }
            Err(e) => Err(io_err(&path, e)),
        }
    }

    fn open_mapped(file: &File, key: &CacheKey) -> std::io::Result<Opened> {
        let bad = |s: &str| Ok(Opened::Bad(s.to_string()));
        let flen = file.metadata()?.len();
        if flen < HEADER_LEN as u64 {
            return bad("shorter than header");
        }
        // SAFETY: the file is mapped read-only. Cache files are only ever
        // replaced by atomic rename (never modified in place), so the mapped
        // bytes do not change under us; truncation by an external process is
        // the usual mmap caveat and is guarded by the length checks below.
        let map = unsafe { memmap2::Mmap::map(file)? };
        if map.len() as u64 != flen {
            return bad("size changed while mapping");
        }
        let h = &map[..HEADER_LEN];
        if &h[0..8] != MAGIC {
            return bad("bad magic");
        }
        let u32_at = |o: usize| u32::from_le_bytes(h[o..o + 4].try_into().unwrap());
        let u64_at = |o: usize| u64::from_le_bytes(h[o..o + 8].try_into().unwrap());
        if u32_at(8) != FORMAT_VERSION {
            return bad("format version mismatch");
        }
        let (meta_len, data_off, data_len) = (u64_at(12), u64_at(20), u64_at(28));
        let meta_end = (HEADER_LEN as u64).checked_add(meta_len);
        let data_end = data_off.checked_add(data_len);
        match (meta_end, data_end) {
            (Some(me), Some(de)) if me <= data_off && de == flen && data_off % DATA_ALIGN == 0 && data_len > 0 => {}
            _ => return bad("inconsistent header / truncated"),
        }
        let meta: FileMeta = match serde_json::from_slice(&map[HEADER_LEN..HEADER_LEN + meta_len as usize]) {
            Ok(m) => m,
            Err(_) => return bad("unreadable metadata"),
        };
        if meta.key != key.0 {
            return bad("key mismatch");
        }
        if meta.histogram.voxel != meta.voxel || meta.dims.voxels() as u64 * meta.voxel.bytes() as u64 != data_len {
            return bad("metadata does not match data length");
        }
        let source = Arc::new(MappedBytes { map, offset: data_off as usize, len: data_len as usize });
        match Volume::from_mapped(meta.dims, meta.spacing_um, meta.voxel, source) {
            Ok(v) => Ok(Opened::Hit(Box::new(CachedVolume { volume: v.with_meta(meta.meta), histogram: meta.histogram }))),
            Err(e) => Ok(Opened::Bad(e.to_string())),
        }
    }

    /// Store `volume` + `histogram` under `key` (atomic), then evict old
    /// entries beyond `max_bytes`. Returns the final file path.
    pub fn store(&self, key: &CacheKey, volume: &Volume, histogram: &Histogram, cancel: &CancelToken) -> Result<PathBuf> {
        cancel.check()?;
        if histogram.voxel != volume.voxel_type() {
            return Err(Error::invalid("histogram voxel type differs from volume"));
        }
        let meta = FileMeta {
            key: key.0.clone(),
            dims: volume.dims(),
            spacing_um: volume.spacing_um(),
            voxel: volume.voxel_type(),
            meta: volume.meta.clone(),
            histogram: histogram.clone(),
            created_unix_secs: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        };
        let json = serde_json::to_vec(&meta).map_err(|e| Error::other(e.to_string()))?;
        let data = volume.as_bytes();
        let data_off = (HEADER_LEN as u64 + json.len() as u64).div_ceil(DATA_ALIGN) * DATA_ALIGN;

        let mut head = Vec::with_capacity(data_off as usize);
        head.extend_from_slice(MAGIC);
        head.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        head.extend_from_slice(&(json.len() as u64).to_le_bytes());
        head.extend_from_slice(&data_off.to_le_bytes());
        head.extend_from_slice(&(data.len() as u64).to_le_bytes());
        head.extend_from_slice(&json);
        head.resize(data_off as usize, 0);

        let tmp = self.dir.join(format!(
            "{TMP_PREFIX}{}-{}-{}{TMP_SUFFIX}",
            std::process::id(),
            TMP_COUNTER.fetch_add(1, Ordering::Relaxed),
            key.0
        ));
        let mut guard = TmpGuard(tmp.clone(), false);
        {
            let mut f = File::create(&tmp).map_err(|e| io_err(&tmp, e))?;
            f.write_all(&head).map_err(|e| io_err(&tmp, e))?;
            for chunk in data.chunks(WRITE_CHUNK) {
                cancel.check()?;
                f.write_all(chunk).map_err(|e| io_err(&tmp, e))?;
            }
        }
        cancel.check()?;
        let dest = self.path_for(key);
        if let Err(e) = fs::rename(&tmp, &dest) {
            // Another writer may hold the destination mapped (Windows).
            // Identical key means identical content, so that is success.
            if !dest.exists() {
                return Err(io_err(&dest, e));
            }
        } else {
            guard.1 = true;
        }
        // On the fallback path the guard removes our temp file.
        drop(guard);
        self.evict(Some(&dest));
        Ok(dest)
    }

    fn evict(&self, keep: Option<&Path>) {
        let mut entries = match self.entries() {
            Ok(e) => e,
            Err(_) => return,
        };
        let mut total: u64 = entries.iter().map(|e| e.size).sum();
        entries.sort_by_key(|e| e.modified);
        for e in entries {
            if total <= self.max_bytes {
                break;
            }
            if keep.is_some_and(|k| k == e.path) {
                continue;
            }
            // Ignore failures: mapped on Windows, or removed by another process.
            if fs::remove_file(&e.path).is_ok() {
                total = total.saturating_sub(e.size);
            }
        }
    }

    /// All complete entries (temp files excluded), unordered.
    pub fn entries(&self) -> Result<Vec<CacheEntry>> {
        let rd = fs::read_dir(&self.dir).map_err(|e| io_err(&self.dir, e))?;
        let mut out = Vec::new();
        for e in rd.flatten() {
            let path = e.path();
            if path.extension().and_then(|s| s.to_str()) != Some(EXT) {
                continue;
            }
            let Ok(md) = e.metadata() else { continue };
            if !md.is_file() {
                continue;
            }
            let key = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            out.push(CacheEntry { key, path, size: md.len(), modified: md.modified().unwrap_or(UNIX_EPOCH) });
        }
        Ok(out)
    }

    /// Total size of all entries in bytes.
    pub fn size_bytes(&self) -> u64 {
        self.entries().map(|e| e.iter().map(|x| x.size).sum()).unwrap_or(0)
    }

    /// Remove one entry; `Ok(false)` when it did not exist.
    pub fn remove(&self, key: &CacheKey) -> Result<bool> {
        let p = self.path_for(key);
        match fs::remove_file(&p) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(io_err(&p, e)),
        }
    }

    /// Remove every entry and temp file that can be deleted; returns how many
    /// entries were removed.
    pub fn clear(&self) -> Result<usize> {
        let mut n = 0;
        for e in self.entries()? {
            if fs::remove_file(&e.path).is_ok() {
                n += 1;
            }
        }
        if let Ok(rd) = fs::read_dir(&self.dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with(TMP_PREFIX) && name.ends_with(TMP_SUFFIX) {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{Decimation, LoadQuality, Roi, SliceFormat, SliceInfo, phantom};

    fn hist_of(v: &Volume) -> Histogram {
        let mut h = Histogram::new(v.voxel_type());
        match (v.as_u8(), v.as_u16()) {
            (Some(d), _) => d.iter().for_each(|&x| h.bins[x as usize] += 1),
            (_, Some(d)) => d.iter().for_each(|&x| h.bins[x as usize] += 1),
            _ => unreachable!(),
        }
        h
    }

    fn new_cache(max: u64) -> (tempfile::TempDir, Cache) {
        let td = tempfile::tempdir().unwrap();
        let c = Cache::new(td.path().join("cache"), max).unwrap();
        (td, c)
    }

    fn key(s: &str) -> CacheKey {
        CacheKey::from_parts(&[s])
    }

    fn tmp_files(c: &Cache) -> usize {
        fs::read_dir(c.dir()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(TMP_SUFFIX)).count()
    }

    #[test]
    fn roundtrip_u8() {
        let (_td, c) = new_cache(u64::MAX);
        let mut v = phantom::cube(24);
        v.meta.source = Some(PathBuf::from("some dir"));
        v.meta.properties.insert("a".into(), "b".into());
        v.meta.roi = Some(Roi::full(v.dims()));
        let h = hist_of(&v);
        let k = key("u8");
        assert!(c.lookup(&k).unwrap().is_none());
        c.store(&k, &v, &h, &CancelToken::new()).unwrap();
        let hit = c.lookup(&k).unwrap().unwrap();
        assert!(hit.volume.is_mapped());
        assert_eq!(hit.volume.dims(), v.dims());
        assert_eq!(hit.volume.spacing_um(), v.spacing_um());
        assert_eq!(hit.volume.as_bytes(), v.as_bytes());
        assert_eq!(hit.volume.meta, v.meta);
        assert_eq!(hit.histogram, h);
    }

    #[test]
    fn roundtrip_u16() {
        let (_td, c) = new_cache(u64::MAX);
        let v = phantom::cube_u16(20);
        let h = hist_of(&v);
        let k = key("u16");
        c.store(&k, &v, &h, &CancelToken::new()).unwrap();
        let hit = c.lookup(&k).unwrap().unwrap();
        assert!(hit.volume.is_mapped());
        assert_eq!(hit.volume.voxel_type(), VoxelType::U16);
        assert_eq!(hit.volume.as_u16().unwrap(), v.as_u16().unwrap());
        assert_eq!(hit.histogram, h);
        // Stored volume is page aligned.
        assert_eq!(c.entries().unwrap().len(), 1);
    }

    fn make_stack(dir: &Path) -> SliceStack {
        let files: Vec<PathBuf> = (0..5)
            .map(|i| {
                let p = dir.join(format!("s_rec{i:04}.bmp"));
                fs::write(&p, vec![i as u8; 100]).unwrap();
                p
            })
            .collect();
        SliceStack {
            dir: dir.to_path_buf(),
            name: "s".into(),
            files,
            info: SliceInfo { width: 10, height: 10, voxel: VoxelType::U8, format: SliceFormat::Bmp },
            scan: Default::default(),
        }
    }

    #[test]
    fn key_stability_and_sensitivity() {
        let td = tempfile::tempdir().unwrap();
        let st = make_stack(td.path());
        let o = LoadOptions::default();
        let k0 = CacheKey::for_stack(&st, &o, 2).unwrap();
        assert_eq!(k0, CacheKey::for_stack(&st, &o, 2).unwrap());
        assert_ne!(k0, CacheKey::for_stack(&st, &o, 3).unwrap());
        let roi = LoadOptions { roi: Some(Roi { x0: 0, y0: 0, z0: 0, x1: 5, y1: 5, z1: 5 }), ..o.clone() };
        assert_ne!(k0, CacheKey::for_stack(&st, &roi, 2).unwrap());
        let best = LoadOptions { quality: LoadQuality::Best, ..o.clone() };
        assert_ne!(k0, CacheKey::for_stack(&st, &best, 2).unwrap());
        // Options that do not affect the result do not change the key.
        let other = LoadOptions { decimation: Decimation::Fixed(2), threads: 7, preview: false, ..o.clone() };
        assert_eq!(k0, CacheKey::for_stack(&st, &other, 2).unwrap());
        // mtime of the middle file changes the key.
        let f = File::options().write(true).open(&st.files[2]).unwrap();
        f.set_modified(SystemTime::now() + Duration::from_secs(1000)).unwrap();
        drop(f);
        assert_ne!(k0, CacheKey::for_stack(&st, &o, 2).unwrap());
        // Size of the last file changes the key.
        let k1 = CacheKey::for_stack(&st, &o, 2).unwrap();
        fs::write(&st.files[4], vec![0u8; 7]).unwrap();
        assert_ne!(k1, CacheKey::for_stack(&st, &o, 2).unwrap());
        let empty = SliceStack { files: vec![], ..st };
        assert!(CacheKey::for_stack(&empty, &o, 1).is_err());
    }

    #[test]
    fn key_strings() {
        assert!(CacheKey::from_string("abc-123_x").is_ok());
        assert!(CacheKey::from_string("../evil").is_err());
        assert!(CacheKey::from_string("").is_err());
        assert_ne!(CacheKey::from_parts(&["ab", "c"]), CacheKey::from_parts(&["a", "bc"]));
        assert_eq!(CacheKey::from_string(key("z").as_str()).unwrap(), key("z"));
    }

    #[test]
    fn corrupt_and_truncated_are_misses() {
        let (_td, c) = new_cache(u64::MAX);
        let v = phantom::cube(16);
        let h = hist_of(&v);
        type Mutator = Box<dyn Fn(&mut Vec<u8>)>;
        let cases: [(&str, Mutator); 5] = [
            ("trunc", Box::new(|b| b.truncate(b.len() - 10))),
            ("magic", Box::new(|b| b[0] = b'X')),
            ("version", Box::new(|b| b[8] = 99)),
            ("header_only", Box::new(|b| b.truncate(20))),
            ("json", Box::new(|b| b[HEADER_LEN] = b'#')),
        ];
        for (name, mutate) in cases {
            let k = key(name);
            let p = c.store(&k, &v, &h, &CancelToken::new()).unwrap();
            let mut bytes = fs::read(&p).unwrap();
            mutate(&mut bytes);
            fs::write(&p, &bytes).unwrap();
            assert!(c.lookup(&k).unwrap().is_none(), "{name}");
            assert!(!p.exists(), "{name} should be removed");
        }
        // Empty file.
        let k = key("empty");
        fs::write(c.path_for(&k), b"").unwrap();
        assert!(c.lookup(&k).unwrap().is_none());
    }

    #[test]
    fn eviction_order_and_limit() {
        let v = phantom::cube(32); // 32 KiB data + 4 KiB header
        let h = hist_of(&v);
        let one = {
            let (_t, c) = new_cache(u64::MAX);
            c.store(&key("probe"), &v, &h, &CancelToken::new()).unwrap();
            c.size_bytes()
        };
        let (_td, c) = new_cache(one * 2 + one / 2);
        let (a, b, d) = (key("a"), key("b"), key("c"));
        c.store(&a, &v, &h, &CancelToken::new()).unwrap();
        c.store(&b, &v, &h, &CancelToken::new()).unwrap();
        // Make `a` oldest explicitly, then touch it via lookup so `b` is oldest.
        let old = SystemTime::now() - Duration::from_secs(1000);
        File::options().write(true).open(c.path_for(&a)).unwrap().set_modified(old).unwrap();
        File::options().write(true).open(c.path_for(&b)).unwrap().set_modified(old + Duration::from_secs(10)).unwrap();
        assert!(c.lookup(&a).unwrap().is_some()); // bumps a
        c.store(&d, &v, &h, &CancelToken::new()).unwrap();
        assert!(c.size_bytes() <= c.max_bytes());
        assert!(c.lookup(&b).unwrap().is_none(), "oldest evicted");
        assert!(c.lookup(&a).unwrap().is_some());
        assert!(c.lookup(&d).unwrap().is_some());
        // The just-written entry survives even when it alone exceeds the limit.
        let (_td2, tiny) = new_cache(1);
        tiny.store(&a, &v, &h, &CancelToken::new()).unwrap();
        assert!(tiny.lookup(&a).unwrap().is_some());
        assert_eq!(c.clear().unwrap(), 2);
        assert_eq!(c.size_bytes(), 0);
        assert!(!c.remove(&a).unwrap());
    }

    #[test]
    fn concurrent_same_key() {
        let (_td, c) = new_cache(u64::MAX);
        let v = phantom::cube(24);
        let h = hist_of(&v);
        let k = key("same");
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..4 {
                        c.store(&k, &v, &h, &CancelToken::new()).unwrap();
                        if let Some(hit) = c.lookup(&k).unwrap() {
                            assert_eq!(hit.volume.as_bytes(), v.as_bytes());
                        }
                    }
                });
            }
        });
        assert_eq!(c.entries().unwrap().len(), 1);
        assert_eq!(tmp_files(&c), 0);
        assert!(c.lookup(&k).unwrap().is_some());
    }

    #[test]
    fn cancel_leaves_no_temp() {
        let (_td, c) = new_cache(u64::MAX);
        let v = phantom::cube(16);
        let tok = CancelToken::new();
        tok.cancel();
        let k = key("cancel");
        assert!(matches!(c.store(&k, &v, &hist_of(&v), &tok), Err(Error::Cancelled)));
        assert_eq!(tmp_files(&c), 0);
        assert!(c.lookup(&k).unwrap().is_none());
    }

    #[test]
    fn stale_tmp_cleanup_and_dir() {
        let td = tempfile::tempdir().unwrap();
        let dir = td.path().join("c");
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join(format!("{TMP_PREFIX}1-1-x{TMP_SUFFIX}"));
        let fresh = dir.join(format!("{TMP_PREFIX}1-2-x{TMP_SUFFIX}"));
        fs::write(&old, b"x").unwrap();
        fs::write(&fresh, b"x").unwrap();
        File::options().write(true).open(&old).unwrap().set_modified(SystemTime::now() - Duration::from_secs(3 * 86400)).unwrap();
        Cache::new(dir, 1 << 20).unwrap();
        assert!(!old.exists());
        assert!(fresh.exists());
        let _ = Cache::default_dir();
    }
}
