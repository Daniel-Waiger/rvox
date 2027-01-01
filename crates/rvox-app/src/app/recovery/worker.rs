use super::snapshot::{RestoreInputs, Snapshot, SourceCache, SourceProbe, VerificationProbe};
use egui::Context;
use rvox_session::recovery::{MAX_PAYLOAD_BYTES, RecoveryCandidate, RecoveryClaim, RecoveryJournal, RecoveryStore};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

pub(super) struct Entry {
    pub id: String,
    pub saved_at: u64,
    pub generation: u64,
    pub fallback: bool,
    pub summary: Result<&'static str, String>,
    pub details: Vec<&'static str>,
}

pub(super) struct Discovery {
    pub entries: Vec<Entry>,
    pub unreadable: usize,
}

pub(super) struct PreparedRestore {
    pub snapshot: Box<Snapshot>,
    pub inputs: Box<RestoreInputs>,
    pub used_fallback: bool,
}

pub(super) enum Request {
    Discover,
    Probe(SourceProbe),
    Save(Box<Snapshot>, bool),
    Restore(String),
    Recheck(VerificationProbe),
    Release,
    Discard(String),
    Retire,
}

pub(super) enum Event {
    Discovered(Result<Discovery, String>),
    ProbeFailed(String),
    Saved(Result<Option<String>, SaveError>),
    RestorePrepared(Result<PreparedRestore, String>),
    Rechecked(Result<(), String>),
    Discarded(Result<String, String>),
    Retired(Result<(), String>),
}

pub(super) struct SaveError {
    pub message: String,
    pub retryable: bool,
}

impl From<io::Error> for SaveError {
    fn from(error: io::Error) -> Self {
        let retryable = !matches!(error.kind(), io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData | io::ErrorKind::Unsupported);
        Self { message: error.to_string(), retryable }
    }
}

impl From<String> for SaveError {
    fn from(message: String) -> Self {
        Self { message, retryable: false }
    }
}

pub(super) struct Worker {
    pub tx: Sender<Request>,
    pub rx: Receiver<Event>,
}

impl Worker {
    pub(super) fn start(root: PathBuf, ctx: Context) -> std::io::Result<Self> {
        let (tx, requests) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        std::thread::Builder::new().name("RVox recovery".into()).spawn(move || {
            let mut io = RecoveryIo { root, ..Default::default() };
            while let Ok(request) = requests.recv() {
                if let Some(event) = io.handle(request) {
                    if events.send(event).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            }
        })?;
        Ok(Self { tx, rx })
    }
}

#[derive(Default)]
struct RecoveryIo {
    root: PathBuf,
    store: Option<RecoveryStore>,
    journal: Option<RecoveryJournal>,
    candidates: Vec<RecoveryCandidate>,
    claim: Option<RestoreClaim>,
    sources: SourceCache,
    save_failed: bool,
}

struct RestoreClaim {
    lock: RecoveryClaim,
    used_fallback: bool,
}

impl RecoveryIo {
    fn store(&mut self) -> io::Result<RecoveryStore> {
        if self.store.is_none() {
            self.store = Some(RecoveryStore::open(&self.root)?);
        }
        Ok(self.store.as_ref().expect("store opened").clone())
    }

    fn candidate(&self, id: &str) -> Result<&RecoveryCandidate, String> {
        self.candidates.iter().find(|candidate| candidate.session_id() == id)
            .ok_or_else(|| "The selected recovery entry is no longer available.".into())
    }

    fn discover(&mut self) -> Result<Discovery, String> {
        let report = self.store().and_then(|store| store.discover_with_report()).map_err(|e| e.to_string())?;
        self.candidates = report.candidates;
        let entries = self.candidates.iter().map(|candidate| {
            let snapshot = decode(candidate);
            let details = snapshot.as_ref().map(Snapshot::details).unwrap_or_default();
            Entry {
                id: candidate.session_id().into(),
                saved_at: candidate.saved_at_unix_seconds(),
                generation: candidate.generation(),
                fallback: candidate.used_fallback(),
                summary: snapshot.map(|snapshot| snapshot.summary()),
                details,
            }
        }).collect();
        Ok(Discovery { entries, unreadable: report.unreadable_sessions })
    }

    fn prepare_restore(&mut self, id: &str) -> Result<PreparedRestore, String> {
        let store = self.store().map_err(|e| e.to_string())?;
        let candidate = self.candidate(id)?;
        let lock = store.claim(candidate).map_err(|e| e.to_string())?;
        let used_fallback = candidate.used_fallback();
        let snapshot = decode(candidate)?;
        let inputs = snapshot.prepare_restore();
        self.claim = Some(RestoreClaim { lock, used_fallback });
        Ok(PreparedRestore { snapshot: Box::new(snapshot), inputs: Box::new(inputs), used_fallback })
    }

    fn save(&mut self, mut snapshot: Box<Snapshot>, complete_restore: bool) -> Result<Option<String>, SaveError> {
        let result = (|| {
            snapshot.prepare_save(&mut self.sources)?;
            let mut bytes = SnapshotBuffer::default();
            serde_json::to_writer(&mut bytes, &snapshot).map_err(|e| e.to_string())?;
            self.write_snapshot(&bytes.0)
        })();
        self.finish_save(result, complete_restore)
    }

    fn write_snapshot(&mut self, bytes: &[u8]) -> Result<(), SaveError> {
        if bytes.len() > MAX_PAYLOAD_BYTES {
            return Err("Recovery snapshot exceeds the size limit.".to_string().into());
        }
        // JSON can encode some invalid floats as null even when the destination field requires a number.
        // Publish and retire the original only if the exact encoded payload can be read back.
        serde_json::from_slice::<Snapshot>(bytes).map_err(|e| format!("The recovery snapshot could not be read back: {e}"))?;
        self.write(bytes)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), SaveError> {
        if self.journal.is_none() {
            self.journal = Some(self.store()?.create_session()?);
        }
        self.journal.as_mut().expect("journal created").save(bytes)?;
        Ok(())
    }

    fn finish_save(&mut self, result: Result<(), SaveError>, complete_restore: bool) -> Result<Option<String>, SaveError> {
        self.save_failed = result.is_err();
        let claim = if complete_restore { self.claim.take() } else { None };
        result?;
        // Unreadable generations may become available again, so release a fallback claim intact.
        Ok(claim.filter(|claim| !claim.used_fallback).and_then(|claim| claim.lock.retire().err()).map(|e| e.to_string()))
    }

    fn discard(&mut self, id: String) -> Result<String, String> {
        self.store().map_err(|e| e.to_string())?.discard(self.candidate(&id)?).map_err(|e| e.to_string())?;
        self.candidates.retain(|candidate| candidate.session_id() != id);
        Ok(id)
    }

    fn retire(&mut self) -> Result<(), String> {
        if self.save_failed {
            return Err("The latest recovery save failed. Any earlier recovery copy has been kept.".into());
        }
        if let Some(journal) = self.journal.take() {
            journal.retire().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn handle(&mut self, request: Request) -> Option<Event> {
        Some(match request {
            Request::Discover => Event::Discovered(self.discover()),
            Request::Probe(source) => return self.sources.probe(source).err().map(Event::ProbeFailed),
            Request::Save(snapshot, complete_restore) => Event::Saved(self.save(snapshot, complete_restore)),
            Request::Restore(id) => Event::RestorePrepared(self.prepare_restore(&id)),
            Request::Recheck(probe) => Event::Rechecked(probe.verify()),
            Request::Release => {
                self.claim = None;
                return None;
            }
            Request::Discard(id) => Event::Discarded(self.discard(id)),
            Request::Retire => Event::Retired(self.retire()),
        })
    }
}

#[derive(Default)]
struct SnapshotBuffer(Vec<u8>);

impl Write for SnapshotBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_PAYLOAD_BYTES - self.0.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Recovery snapshot exceeds the size limit."));
        }
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn decode(candidate: &RecoveryCandidate) -> Result<Snapshot, String> {
    serde_json::from_slice(candidate.payload()).map_err(|e| format!("Invalid recovery data at line {}, column {}.", e.line(), e.column()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn original(root: &std::path::Path) -> (RecoveryStore, RecoveryCandidate, RestoreClaim) {
        let store = RecoveryStore::open(root).unwrap();
        let mut journal = store.create_session().unwrap();
        journal.save(b"original recovery state").unwrap();
        drop(journal);
        let candidate = store.discover().unwrap().pop().unwrap();
        let claim = RestoreClaim { lock: store.claim(&candidate).unwrap(), used_fallback: candidate.used_fallback() };
        (store, candidate, claim)
    }

    #[test]
    fn releasing_an_incomplete_restore_preserves_the_original() {
        let temp = tempfile::tempdir().unwrap();
        let (store, candidate, claim) = original(temp.path());
        assert!(store.discover().unwrap().is_empty());
        let mut worker = RecoveryIo { claim: Some(claim), ..Default::default() };
        assert!(worker.handle(Request::Release).is_none());
        let after = store.discover().unwrap().pop().unwrap();
        assert_eq!(after.session_id(), candidate.session_id());
        assert_eq!(after.payload(), b"original recovery state");
    }

    #[test]
    fn replacement_write_failure_releases_claim_and_keeps_recovery() {
        let temp = tempfile::tempdir().unwrap();
        let (store, candidate, claim) = original(&temp.path().join("original"));
        let unavailable = temp.path().join("unavailable");
        std::fs::write(&unavailable, b"this is a file").unwrap();
        let mut worker = RecoveryIo { root: unavailable, claim: Some(claim), ..Default::default() };
        let result = worker.write(b"replacement recovery state");
        assert!(worker.finish_save(result, true).is_err());
        assert!(worker.claim.is_none());
        let after = store.discover().unwrap().pop().unwrap();
        assert_eq!(after.session_id(), candidate.session_id());
        assert_eq!(after.payload(), b"original recovery state");
    }

    #[test]
    fn fallback_original_remains_discoverable_after_replacement_and_clean_quit() {
        let temp = tempfile::tempdir().unwrap();
        let (store, candidate, mut claim) = original(temp.path());
        claim.used_fallback = true;
        let mut worker = RecoveryIo { root: temp.path().to_owned(), claim: Some(claim), ..Default::default() };
        let result = worker.write(b"replacement recovery state");
        assert!(matches!(worker.finish_save(result, true), Ok(None)));
        assert!(worker.claim.is_none());
        worker.retire().unwrap();

        let after = store.discover().unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].session_id(), candidate.session_id());
        assert_eq!(after[0].payload(), candidate.payload());
        store.discard(&after[0]).unwrap();
        assert!(store.discover().unwrap().is_empty());
    }

    #[test]
    fn undecodable_replacement_is_never_published() {
        let temp = tempfile::tempdir().unwrap();
        let (store, candidate, claim) = original(temp.path());
        let mut worker = RecoveryIo { root: temp.path().to_owned(), claim: Some(claim), ..Default::default() };
        let result = worker.write_snapshot(b"null");
        assert!(worker.finish_save(result, true).is_err());
        assert!(worker.journal.is_none());
        let after = store.discover().unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].session_id(), candidate.session_id());
    }
}
