//! Per-process recovery journals. The application supplies serialized state and
//! calls this synchronous API from its recovery worker.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use blake3::Hash;

const SESSION_PREFIX: &str = "session-";
const SESSION_ID_LENGTH: usize = 16;
const OWNER_FILE: &str = "owner";
const OWNER_MAGIC: &[u8] = b"RVOX recovery session v1\n";
const RETIRED_FILE: &str = "retired";
const RETIRED_MAGIC: &[u8] = b"RVOX recovery retired v1\n";
const PENDING_FILE: &str = "pending.tmp";
const SLOTS: [&str; 3] = ["snapshot-0.bin", "snapshot-1.bin", "snapshot-2.bin"];
const MANIFEST_MAGIC: &[u8; 8] = b"RVREC001";
const MANIFEST_HEADER: usize = 32;
const HASH_LENGTH: usize = blake3::OUT_LEN;
const CHUNK_SIZE: usize = 256 * 1024;
/// Maximum size of one serialized recovery snapshot.
pub const MAX_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;
const MAX_CHUNKS: usize = MAX_PAYLOAD_BYTES / CHUNK_SIZE;
const MAX_MANIFEST_BYTES: usize = MANIFEST_HEADER + (MAX_CHUNKS + 1) * HASH_LENGTH;
const MAX_STORED_CHUNKS: usize = 5 * MAX_CHUNKS;
const MAX_SCANNED_ENTRIES: usize = 512;
const MAX_CANDIDATES: usize = 16;
const DISCOVERY_READ_LIMIT: usize = 4 * MAX_PAYLOAD_BYTES;

/// A directory reserved for application recovery files.
#[derive(Clone)]
pub struct RecoveryStore {
    root: PathBuf,
}

/// A live journal. Dropping it releases the OS lock and leaves its snapshots
/// available for recovery. Use [`Self::retire`] on an orderly shutdown.
pub struct RecoveryJournal {
    session: RecoveryClaim,
    generation: u64,
    manifests: [Option<Manifest>; SLOTS.len()],
    stored_chunks: HashSet<(u8, Hash)>,
    publishing: Option<Manifest>,
}

/// A snapshot verified by [`RecoveryStore::discover`].
#[derive(Clone)]
pub struct RecoveryCandidate {
    session_id: String,
    generation: u64,
    saved_at_unix_seconds: u64,
    used_fallback: bool,
    checksum: Hash,
    payload: Arc<[u8]>,
}

/// Recoverable snapshots and sessions whose recovery data could not be read.
#[derive(Default)]
pub struct RecoveryDiscovery {
    pub candidates: Vec<RecoveryCandidate>,
    pub unreadable_sessions: usize,
}

/// Exclusive access to an inactive recovery session. Dropping the claim makes
/// the session discoverable again, unless it has been explicitly retired.
pub struct RecoveryClaim {
    dir: PathBuf,
    lock: File,
}

impl RecoveryCandidate {
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn saved_at_unix_seconds(&self) -> u64 {
        self.saved_at_unix_seconds
    }

    /// Some published recovery data was unreadable when this snapshot was found.
    pub fn used_fallback(&self) -> bool {
        self.used_fallback
    }

    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

impl RecoveryStore {
    pub fn open(root: impl AsRef<Path>) -> io::Result<Self> {
        fs::create_dir_all(root.as_ref())?;
        Ok(Self {
            root: root.as_ref().canonicalize()?,
        })
    }

    pub fn create_session(&self) -> io::Result<RecoveryJournal> {
        let temp = tempfile::Builder::new()
            .prefix(SESSION_PREFIX)
            .rand_bytes(SESSION_ID_LENGTH)
            .tempdir_in(&self.root)?;
        let mut lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(temp.path().join(OWNER_FILE))?;
        lock.lock()?;
        lock.write_all(OWNER_MAGIC)?;
        lock.sync_all()?;
        sync_directory(temp.path())?;
        sync_directory(&self.root)?;
        Ok(RecoveryJournal {
            session: RecoveryClaim {
                dir: temp.keep(),
                lock,
            },
            generation: 0,
            manifests: Default::default(),
            stored_chunks: HashSet::new(),
            publishing: None,
        })
    }

    /// Return recoverable, unlocked sessions ordered by the time they were saved.
    /// The number of inspected entries and total snapshot read size are bounded.
    pub fn discover(&self) -> io::Result<Vec<RecoveryCandidate>> {
        Ok(self.discover_with_report()?.candidates)
    }

    /// Discover snapshots and count inspected sessions with unreadable data and no usable fallback.
    pub fn discover_with_report(&self) -> io::Result<RecoveryDiscovery> {
        let mut report = RecoveryDiscovery::default();
        let mut sessions = Vec::new();
        for entry in fs::read_dir(&self.root)?.take(MAX_SCANNED_ENTRIES) {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|name| is_session_name(name)) else {
                continue;
            };
            let dir = entry.path();
            let _lock = match inactive_lock(&dir) {
                Ok(Some(lock)) => lock,
                Ok(None) => continue,
                Err(_) => {
                    report.unreadable_sessions += 1;
                    continue;
                }
            };
            let (manifests, damaged) = read_manifests(&dir);
            if let Some((latest, _)) = manifests.first() {
                sessions.push((latest.saved_at_unix_seconds, name.to_owned(), dir));
            } else if damaged {
                report.unreadable_sessions += 1;
            }
        }
        sessions.sort_unstable_by(|a, b| b.cmp(a));

        let mut remaining_bytes = DISCOVERY_READ_LIMIT;
        for (_, name, dir) in sessions {
            let _lock = match inactive_lock(&dir) {
                Ok(Some(lock)) => lock,
                Ok(None) => continue,
                Err(_) => {
                    report.unreadable_sessions += 1;
                    continue;
                }
            };
            match read_latest(&dir, name, &mut remaining_bytes) {
                Ok(Some(candidate)) => report.candidates.push(candidate),
                Ok(None) => {}
                Err(_) => report.unreadable_sessions += 1,
            }
            if report.candidates.len() == MAX_CANDIDATES || remaining_bytes == 0 {
                break;
            }
        }
        report.candidates.sort_unstable_by(|a, b| {
            b.saved_at_unix_seconds
                .cmp(&a.saved_at_unix_seconds)
                .then_with(|| b.generation.cmp(&a.generation))
                .then_with(|| a.session_id.cmp(&b.session_id))
        });
        Ok(report)
    }

    /// Lock the candidate if it is still the newest readable generation. Keep
    /// this claim until the recovered state is saved in a replacement journal.
    pub fn claim(&self, candidate: &RecoveryCandidate) -> io::Result<RecoveryClaim> {
        let dir = self.root.join(&candidate.session_id);
        let lock = acquire_session_lock(&dir)?;
        let Some(lock) = lock else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "recovery session no longer exists",
            ));
        };
        let mut remaining_bytes = SLOTS.len() * MAX_PAYLOAD_BYTES;
        let current = read_latest(&dir, candidate.session_id.clone(), &mut remaining_bytes)?;
        if !current.is_some_and(|current| {
            current.generation == candidate.generation && current.checksum == candidate.checksum
        }) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "recovery snapshot changed",
            ));
        }
        Ok(RecoveryClaim { dir, lock })
    }

    pub fn discard(&self, candidate: &RecoveryCandidate) -> io::Result<()> {
        self.claim(candidate)?.retire()
    }
}

impl RecoveryJournal {
    /// Publish a checksummed snapshot after all changed chunks are durable.
    pub fn save(&mut self, payload: &[u8]) -> io::Result<()> {
        if payload.len() > MAX_PAYLOAD_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "recovery snapshot exceeds size limit",
            ));
        }
        self.finish_publication()?;
        self.prune_chunks();
        let generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| io::Error::other("recovery journal generation exhausted"))?;
        let manifest = Manifest {
            generation,
            saved_at_unix_seconds: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            payload_len: payload.len(),
            chunks: payload.chunks(CHUNK_SIZE).map(blake3::hash).collect(),
        };
        let bank = manifest.bank();
        for (checksum, bytes) in manifest.chunks.iter().zip(payload.chunks(CHUNK_SIZE)) {
            if self.stored_chunks.contains(&(bank, *checksum)) {
                continue;
            }
            if self.stored_chunks.len() >= MAX_STORED_CHUNKS {
                return Err(io::Error::other(
                    "recovery journal could not remove unused chunks",
                ));
            }
            replace_file(&self.session.dir, &chunk_name(bank, checksum), bytes)?;
            self.stored_chunks.insert((bank, *checksum));
        }

        sync_directory(&self.session.dir)?;
        let slot = manifest.slot();
        replace_file(&self.session.dir, SLOTS[slot], &manifest.encode())?;
        self.publishing = Some(manifest);
        self.finish_publication()?;
        self.prune_chunks();
        Ok(())
    }

    fn finish_publication(&mut self) -> io::Result<()> {
        if self.publishing.is_some() {
            // If this fails, keep both versions' chunks until the rename can be synced.
            sync_directory(&self.session.dir)?;
            let manifest = self.publishing.take().unwrap();
            let slot = manifest.slot();
            self.generation = manifest.generation;
            self.manifests[slot] = Some(manifest);
        }
        Ok(())
    }

    fn prune_chunks(&mut self) {
        let retained: HashSet<_> = self
            .manifests
            .iter()
            .flatten()
            .flat_map(|manifest| manifest.chunks.iter().map(|hash| (manifest.bank(), *hash)))
            .collect();
        self.stored_chunks.retain(|(bank, checksum)| {
            if retained.contains(&(*bank, *checksum)) {
                return true;
            }
            match remove_owned_file(&self.session.dir.join(chunk_name(*bank, checksum))) {
                Ok(()) => false,
                Err(error) => {
                    log::warn!("Could not prune a recovery journal chunk: {error}");
                    true
                }
            }
        });
    }

    pub fn retire(self) -> io::Result<()> {
        self.session.retire()
    }
}

impl RecoveryClaim {
    /// Durably retire the session, then remove the files owned by its journal.
    pub fn retire(self) -> io::Result<()> {
        replace_file(&self.dir, RETIRED_FILE, RETIRED_MAGIC)?;
        sync_directory(&self.dir)?;
        let result = remove_retired_contents(&self.dir).and_then(|empty| {
            sync_directory(&self.dir)?;
            Ok(empty)
        });
        let Self { dir, lock } = self;
        drop(lock);
        match result {
            Ok(true) => {
                let cleanup = remove_owned_file(&dir.join(OWNER_FILE))
                    .and_then(|()| remove_owned_file(&dir.join(RETIRED_FILE)))
                    .and_then(|()| fs::remove_dir(dir));
                if let Err(error) = cleanup {
                    log::warn!("Could not remove a retired recovery journal: {error}");
                }
            }
            Ok(false) => {}
            Err(error) => log::warn!("Could not clean a retired recovery journal: {error}"),
        }
        Ok(())
    }
}

struct Manifest {
    generation: u64,
    saved_at_unix_seconds: u64,
    payload_len: usize,
    chunks: Vec<Hash>,
}

impl Manifest {
    fn slot(&self) -> usize {
        ((self.generation - 1) % SLOTS.len() as u64) as usize
    }

    fn bank(&self) -> u8 {
        // Neighboring snapshots use independent chunk files. A damaged chunk in
        // one snapshot cannot also damage its immediate predecessor.
        (self.generation % 2) as u8
    }

    fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(MANIFEST_HEADER + (self.chunks.len() + 1) * HASH_LENGTH);
        bytes.extend_from_slice(MANIFEST_MAGIC);
        bytes.extend_from_slice(&self.generation.to_le_bytes());
        bytes.extend_from_slice(&self.saved_at_unix_seconds.to_le_bytes());
        bytes.extend_from_slice(&(self.payload_len as u64).to_le_bytes());
        for hash in &self.chunks {
            bytes.extend_from_slice(hash.as_bytes());
        }
        let checksum = blake3::hash(&bytes);
        bytes.extend_from_slice(checksum.as_bytes());
        bytes
    }

    fn decode(bytes: &[u8], slot: usize) -> io::Result<(Self, Hash)> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid recovery manifest");
        if bytes.len() < MANIFEST_HEADER + HASH_LENGTH || &bytes[..8] != MANIFEST_MAGIC {
            return Err(invalid());
        }
        let (body, stored_checksum) = bytes.split_at(bytes.len() - HASH_LENGTH);
        let checksum = blake3::hash(body);
        if checksum.as_bytes() != stored_checksum {
            return Err(invalid());
        }
        let generation = u64::from_le_bytes(body[8..16].try_into().unwrap());
        let saved_at_unix_seconds = u64::from_le_bytes(body[16..24].try_into().unwrap());
        let payload_len = u64::from_le_bytes(body[24..32].try_into().unwrap());
        if generation == 0 || payload_len > MAX_PAYLOAD_BYTES as u64 {
            return Err(invalid());
        }
        let payload_len = payload_len as usize;
        let chunks = &body[MANIFEST_HEADER..];
        if chunks.len() != payload_len.div_ceil(CHUNK_SIZE) * HASH_LENGTH {
            return Err(invalid());
        }
        let manifest = Self {
            generation,
            saved_at_unix_seconds,
            payload_len,
            chunks: chunks
                .as_chunks::<HASH_LENGTH>()
                .0
                .iter()
                .copied()
                .map(Hash::from_bytes)
                .collect(),
        };
        if manifest.slot() != slot {
            return Err(invalid());
        }
        Ok((manifest, checksum))
    }

    fn read_payload(&self, dir: &Path) -> io::Result<Arc<[u8]>> {
        let mut payload = Vec::with_capacity(self.payload_len);
        for checksum in &self.chunks {
            let start = payload.len();
            let expected_len = CHUNK_SIZE.min(self.payload_len - start);
            let path = dir.join(chunk_name(self.bank(), checksum));
            let file = open_regular(&path)?;
            file.take((expected_len + 1) as u64)
                .read_to_end(&mut payload)?;
            let bytes = &payload[start..];
            if bytes.len() != expected_len || blake3::hash(bytes) != *checksum {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "damaged recovery chunk",
                ));
            }
        }
        Ok(payload.into())
    }
}

fn read_latest(
    dir: &Path,
    session_id: String,
    remaining_bytes: &mut usize,
) -> io::Result<Option<RecoveryCandidate>> {
    let (manifests, mut used_fallback) = read_manifests(dir);
    for (manifest, checksum) in manifests {
        if manifest.payload_len > *remaining_bytes {
            return Ok(None);
        }
        *remaining_bytes -= manifest.payload_len;
        match manifest.read_payload(dir) {
            Ok(payload) => {
                return Ok(Some(RecoveryCandidate {
                    session_id,
                    generation: manifest.generation,
                    saved_at_unix_seconds: manifest.saved_at_unix_seconds,
                    used_fallback,
                    checksum,
                    payload,
                }));
            }
            Err(_) => used_fallback = true,
        }
    }
    if used_fallback {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "no usable recovery generation",
        ));
    }
    Ok(None)
}

fn read_manifests(dir: &Path) -> (Vec<(Manifest, Hash)>, bool) {
    let mut damaged = false;
    let mut manifests = Vec::new();
    for (slot, name) in SLOTS.into_iter().enumerate() {
        match read_bounded(&dir.join(name), MAX_MANIFEST_BYTES)
            .and_then(|bytes| Manifest::decode(&bytes, slot))
        {
            Ok(manifest) => manifests.push(manifest),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => damaged = true,
        }
    }
    manifests.sort_unstable_by_key(|item| std::cmp::Reverse(item.0.generation));
    (manifests, damaged)
}

fn is_session_name(name: &str) -> bool {
    name.strip_prefix(SESSION_PREFIX).is_some_and(|id| {
        id.len() == SESSION_ID_LENGTH && id.bytes().all(|c| c.is_ascii_alphanumeric())
    })
}

fn inactive_lock(dir: &Path) -> io::Result<Option<File>> {
    match acquire_session_lock(dir) {
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
        lock => lock,
    }
}

fn acquire_session_lock(dir: &Path) -> io::Result<Option<File>> {
    match fs::symlink_metadata(dir) {
        Ok(metadata) if metadata.is_dir() && !is_redirect(&metadata) => {}
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    }
    let owner = dir.join(OWNER_FILE);
    let mut lock = match open_regular_with_write(&owner, true) {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
            ) =>
        {
            return Ok(None);
        }
        result => result?,
    };
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "recovery session is active",
            ));
        }
        Err(TryLockError::Error(error)) => return Err(error),
    }
    let mut signature = Vec::new();
    (&mut lock)
        .take((OWNER_MAGIC.len() + 1) as u64)
        .read_to_end(&mut signature)?;
    if signature != OWNER_MAGIC || has_retired_marker(dir)? {
        return Ok(None);
    }
    Ok(Some(lock))
}

fn has_retired_marker(dir: &Path) -> io::Result<bool> {
    match read_bounded(&dir.join(RETIRED_FILE), RETIRED_MAGIC.len()) {
        Ok(bytes) => Ok(bytes == RETIRED_MAGIC),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

fn chunk_name(bank: u8, checksum: &Hash) -> String {
    format!("chunk-{bank}-{}", checksum.to_hex())
}

fn is_chunk_name(name: &str) -> bool {
    name.strip_prefix("chunk-0-")
        .or_else(|| name.strip_prefix("chunk-1-"))
        .is_some_and(|hash| {
            hash.len() == 2 * HASH_LENGTH
                && hash
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        })
}

fn remove_retired_contents(dir: &Path) -> io::Result<bool> {
    let mut empty_except_markers = true;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        match name.to_str() {
            Some(OWNER_FILE | RETIRED_FILE) => {}
            Some(name) if name == PENDING_FILE || SLOTS.contains(&name) || is_chunk_name(name) => {
                remove_owned_file(&entry.path())?;
            }
            _ => empty_except_markers = false,
        }
    }
    Ok(empty_except_markers)
}

fn is_redirect(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

fn require_regular(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || is_redirect(&metadata) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unexpected recovery file type",
        ));
    }
    Ok(())
}

fn open_regular_with_write(path: &Path, write: bool) -> io::Result<File> {
    require_regular(path)?;
    OpenOptions::new().read(true).write(write).open(path)
}

fn open_regular(path: &Path) -> io::Result<File> {
    open_regular_with_write(path, false)
}

fn read_bounded(path: &Path, max: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open_regular(path)?
        .take((max + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "oversized recovery file",
        ));
    }
    Ok(bytes)
}

fn remove_owned_file(path: &Path) -> io::Result<()> {
    match require_regular(path) {
        Ok(()) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn replace_file(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let pending = dir.join(PENDING_FILE);
    let destination = dir.join(name);
    remove_owned_file(&pending)?;
    match require_regular(&destination) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&pending)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    rename_durable(&pending, &destination)
}

#[cfg(not(windows))]
fn rename_durable(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
}

#[cfg(windows)]
fn rename_durable(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, replacement: *const u16, flags: u32) -> i32;
    }

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
    let from: Vec<_> = from.as_os_str().encode_wide().chain([0]).collect();
    let to: Vec<_> = to.as_os_str().encode_wide().chain([0]).collect();
    // Both names are NUL-terminated and on the same filesystem. No copy fallback.
    let result = unsafe {
        MoveFileExW(
            from.as_ptr(),
            to.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
fn sync_directory(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_directory(_dir: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_releases_the_lock_and_recovers_the_last_publication() {
        const CHILD_ROOT: &str = "RVOX_TEST_RECOVERY_CRASH_ROOT";
        if let Some(root) = std::env::var_os(CHILD_ROOT) {
            let store = RecoveryStore::open(root).unwrap();
            let mut journal = store.create_session().unwrap();
            journal.save(b"first").unwrap();
            journal.save(b"second").unwrap();
            fs::write(journal.session.dir.join(PENDING_FILE), b"interrupted").unwrap();
            // Skip Rust destructors and leave the in-progress temporary file behind.
            std::process::exit(37);
        }

        let temp = tempfile::tempdir().unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "recovery::tests::crash_releases_the_lock_and_recovers_the_last_publication",
                "--exact",
            ])
            .env(CHILD_ROOT, temp.path())
            .status()
            .unwrap();
        assert_eq!(child.code(), Some(37));
        let store = RecoveryStore::open(temp.path()).unwrap();
        let candidates = store.discover().unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].generation(), 2);
        assert_eq!(candidates[0].payload(), b"second");
        assert!(!candidates[0].used_fallback());
    }

    #[test]
    fn an_active_journal_and_claim_are_exclusive() {
        let temp = tempfile::tempdir().unwrap();
        let store = RecoveryStore::open(temp.path()).unwrap();
        let other_store = RecoveryStore::open(temp.path()).unwrap();
        let mut active = store.create_session().unwrap();
        let mut abandoned = store.create_session().unwrap();
        active.save(b"active").unwrap();
        abandoned.save(b"abandoned").unwrap();
        assert!(other_store.discover().unwrap().is_empty());

        drop(abandoned);
        let candidates = other_store.discover().unwrap();
        assert_eq!(candidates.len(), 1);
        let candidate = &candidates[0];
        assert_eq!(candidate.payload(), b"abandoned");
        let claim = store.claim(candidate).unwrap();
        assert!(other_store.discover().unwrap().is_empty());
        assert_eq!(
            other_store.discard(candidate).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );

        drop(claim);
        active.retire().unwrap();
        assert_eq!(other_store.discover().unwrap()[0].payload(), b"abandoned");
    }

    #[test]
    fn damaged_manifest_and_chunk_fall_back_to_an_older_generation() {
        let temp = tempfile::tempdir().unwrap();
        let store = RecoveryStore::open(temp.path()).unwrap();
        let mut journal = store.create_session().unwrap();
        journal.save(b"first").unwrap();
        journal.save(b"second").unwrap();
        journal.save(b"third").unwrap();
        let dir = journal.session.dir.clone();
        drop(journal);

        fs::write(dir.join(SLOTS[2]), b"truncated").unwrap();
        let candidate = store.discover().unwrap().pop().unwrap();
        assert_eq!(candidate.generation(), 2);
        assert_eq!(candidate.payload(), b"second");
        assert!(candidate.used_fallback());

        fs::write(dir.join(chunk_name(0, &blake3::hash(b"second"))), b"damage").unwrap();
        let candidate = store.discover().unwrap().pop().unwrap();
        assert_eq!(candidate.generation(), 1);
        assert_eq!(candidate.payload(), b"first");
        assert!(candidate.used_fallback());
    }

    #[cfg(windows)]
    #[test]
    fn transient_read_failures_allow_fallback_and_reject_stale_discard() {
        use std::os::windows::fs::OpenOptionsExt;

        let temp = tempfile::tempdir().unwrap();
        let store = RecoveryStore::open(temp.path()).unwrap();
        let mut journal = store.create_session().unwrap();
        journal.save(b"first").unwrap();
        journal.save(b"second").unwrap();
        let dir = journal.session.dir.clone();
        drop(journal);

        let latest_manifest = dir.join(SLOTS[1]);
        let latest_chunk = dir.join(chunk_name(0, &blake3::hash(b"second")));
        let previous_chunk = dir.join(chunk_name(1, &blake3::hash(b"first")));
        let deny_reads = |path: &Path| {
            // An exclusive handle triggers a sharing violation without changing permissions.
            let handle = OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(path)
                .unwrap();
            let error = open_regular(path).unwrap_err();
            assert_eq!(error.raw_os_error(), Some(32)); // ERROR_SHARING_VIOLATION
            handle
        };

        for path in [latest_manifest, latest_chunk] {
            let latest_guard = deny_reads(&path);
            let mut report = store.discover_with_report().unwrap();
            assert_eq!(report.unreadable_sessions, 0);
            let fallback = report.candidates.pop().unwrap();
            assert_eq!(fallback.generation(), 1);
            assert_eq!(fallback.payload(), b"first");
            assert!(fallback.used_fallback());

            let previous_guard = deny_reads(&previous_chunk);
            let report = store.discover_with_report().unwrap();
            assert_eq!(report.unreadable_sessions, 1);
            assert!(report.candidates.is_empty());
            drop(previous_guard);
            drop(latest_guard);

            let stale = store.discard(&fallback).unwrap_err();
            assert_eq!(stale.kind(), io::ErrorKind::InvalidData);
            let restored = store.discover().unwrap().pop().unwrap();
            assert_eq!(restored.generation(), 2);
            assert_eq!(restored.payload(), b"second");
        }
    }

    #[test]
    fn unreadable_sessions_are_reported_alongside_recoverable_sessions() {
        let temp = tempfile::tempdir().unwrap();
        let store = RecoveryStore::open(temp.path()).unwrap();
        let mut valid = store.create_session().unwrap();
        let mut damaged_manifest = store.create_session().unwrap();
        let mut damaged_payload = store.create_session().unwrap();
        valid.save(b"valid").unwrap();
        damaged_manifest.save(b"manifest").unwrap();
        damaged_payload.save(b"payload").unwrap();
        fs::write(damaged_manifest.session.dir.join(SLOTS[0]), b"truncated").unwrap();
        fs::remove_file(
            damaged_payload
                .session
                .dir
                .join(chunk_name(1, &blake3::hash(b"payload"))),
        )
        .unwrap();
        drop((valid, damaged_manifest, damaged_payload));

        let report = store.discover_with_report().unwrap();
        assert_eq!(report.unreadable_sessions, 2);
        assert_eq!(report.candidates.len(), 1);
        assert_eq!(report.candidates[0].payload(), b"valid");
    }

    #[test]
    fn three_generations_share_unchanged_chunks_without_sharing_adjacent_chunks() {
        let temp = tempfile::tempdir().unwrap();
        let store = RecoveryStore::open(temp.path()).unwrap();
        let mut journal = store.create_session().unwrap();
        let mut payload = vec![1; 3 * CHUNK_SIZE];
        payload[CHUNK_SIZE..2 * CHUNK_SIZE].fill(2);
        for revision in 1..=7 {
            payload[2 * CHUNK_SIZE..].fill(revision + 2);
            journal.save(&payload).unwrap();
        }
        let dir = journal.session.dir.clone();
        drop(journal);

        let (manifests, damaged) = read_manifests(&dir);
        assert!(!damaged);
        let generations: Vec<_> = manifests
            .iter()
            .map(|(manifest, _)| manifest.generation)
            .collect();
        assert_eq!(generations, [7, 6, 5]);
        let chunk_files = fs::read_dir(&dir)
            .unwrap()
            .filter(|entry| is_chunk_name(entry.as_ref().unwrap().file_name().to_str().unwrap()))
            .count();
        assert_eq!(chunk_files, 7);

        // This unchanged chunk was shared by generations seven and five. Six has its own copy.
        let newest = &manifests[0].0;
        fs::write(dir.join(chunk_name(newest.bank(), &newest.chunks[0])), b"x").unwrap();
        let candidate = store.discover().unwrap().pop().unwrap();
        assert_eq!(candidate.generation(), 6);
        assert!(candidate.used_fallback());
    }

    #[test]
    fn discarding_is_generation_checked_and_preserves_unrelated_files() {
        let temp = tempfile::tempdir().unwrap();
        let store = RecoveryStore::open(temp.path()).unwrap();
        let mut journal = store.create_session().unwrap();
        journal.save(b"one").unwrap();
        let dir = journal.session.dir.clone();
        drop(journal);
        let old = store.discover().unwrap().pop().unwrap();

        let mut continued = RecoveryJournal {
            session: store.claim(&old).unwrap(),
            generation: old.generation(),
            manifests: [Some(read_manifests(&dir).0.remove(0).0), None, None],
            stored_chunks: [(1, blake3::hash(b"one"))].into_iter().collect(),
            publishing: None,
        };
        continued.save(b"two").unwrap();
        drop(continued);
        assert_eq!(
            store.discard(&old).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );

        let unrelated = dir.join("unrelated.txt");
        fs::write(&unrelated, b"preserve").unwrap();
        let other_dir = store.root.join("session-AAAAAAAAAAAAAAAA");
        fs::create_dir(&other_dir).unwrap();
        let other_file = other_dir.join(SLOTS[0]);
        fs::write(&other_file, b"also preserve").unwrap();

        let candidate = store.discover().unwrap().pop().unwrap();
        assert_eq!(candidate.payload(), b"two");
        store.discard(&candidate).unwrap();
        assert!(store.discover().unwrap().is_empty());
        assert_eq!(fs::read(unrelated).unwrap(), b"preserve");
        assert_eq!(fs::read(other_file).unwrap(), b"also preserve");
        assert!(!dir.join(SLOTS[0]).exists());
        assert!(!dir.join(SLOTS[1]).exists());
    }

    #[test]
    fn a_failed_publication_preserves_the_previous_generation() {
        let temp = tempfile::tempdir().unwrap();
        let store = RecoveryStore::open(temp.path()).unwrap();
        let mut journal = store.create_session().unwrap();
        journal.save(b"one").unwrap();
        let blocked_manifest = journal.session.dir.join(SLOTS[1]);
        fs::create_dir(&blocked_manifest).unwrap();
        assert!(journal.save(b"two").is_err());
        drop(journal);

        let candidate = store.discover().unwrap().pop().unwrap();
        assert_eq!(candidate.generation(), 1);
        assert_eq!(candidate.payload(), b"one");
        assert!(blocked_manifest.is_dir());
    }
}
