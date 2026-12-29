//! The file work that may take long, in one background thread, job after job: write the
//! samples of a scan and read the samples of the other scans of the project. One thread and
//! one queue, so that a read never overtakes the write before it.

use rvox_core::{CancelToken, ClassDef, FeatureSet, IntensityWindow, Volume};
use rvox_labels::LabelVolume;
use rvox_train::{ScanSamples, Session};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

/// The class list of a project: names and colours of the classes whose numbers the labels of
/// the scans hold. One file for all scans, next to their label files.
pub(super) fn classes_path(labels: &Path) -> PathBuf {
    labels.with_file_name("classes.json")
}

/// The stored class list; `None`: there is no file (a project of an older version).
pub(super) fn read_classes(path: &Path) -> Result<Option<Vec<ClassDef>>, String> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let classes: Vec<ClassDef> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok((!classes.is_empty() && classes.len() <= 255).then_some(classes))
}

pub(super) fn write_classes(path: &Path, classes: &[ClassDef]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(classes).map_err(|e| e.to_string())?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    rvox_session::atomic_write(path, &bytes).map_err(|e| e.to_string())
}

/// Everything needed to make the samples of one scan without its session.
pub(super) struct SampleJob {
    pub scan: String,
    pub volume: Volume,
    pub classes: Vec<ClassDef>,
    pub features: FeatureSet,
    pub window: IntensityWindow,
    pub labels: LabelVolume,
    /// The mask whose voxels train.
    pub inside: Option<std::sync::Arc<rvox_core::BitMask>>,
    pub path: PathBuf,
}

enum Job {
    Save(Box<SampleJob>),
    Load { generation: u64, files: Vec<(String, PathBuf)> },
}

/// What a job gave back.
pub(super) enum Done {
    /// `problems`: (scan id, why its file is not used). The ids are not shown as they are: a
    /// blind project has other names.
    Loaded { generation: u64, samples: Vec<ScanSamples>, problems: Vec<(String, String)> },
    SaveFailed { scan: String, error: String },
}

/// The thread and its queue. Dropping it waits until the queued work is done.
#[derive(Default)]
pub(super) struct Worker {
    send: Option<Sender<Job>>,
    done: Option<Receiver<Done>>,
    thread: Option<JoinHandle<()>>,
    /// Reads that have not answered yet.
    reading: usize,
}

fn save(job: SampleJob) -> Result<(), String> {
    // A session of its own computes the rows exactly as the open one does.
    let mut session = Session::new(&job.scan, job.volume, job.classes, job.features, job.window);
    *session.labels_mut() = job.labels;
    session.set_inside(job.inside).map_err(|e| e.to_string())?;
    let rows = session.samples(&CancelToken::new()).map_err(|e| e.to_string())?;
    rows.save(&job.path).map_err(|e| e.to_string())
}

fn run(jobs: Receiver<Job>, answers: Sender<Done>) {
    for job in jobs {
        let answer = match job {
            Job::Save(job) => {
                let scan = job.scan.clone();
                match save(*job) {
                    Ok(()) => continue,
                    Err(error) => Done::SaveFailed { scan, error },
                }
            }
            Job::Load { generation, files } => {
                let mut samples = Vec::new();
                let mut problems = Vec::new();
                for (scan, path) in files.into_iter().filter(|(_, p)| p.is_file()) {
                    match ScanSamples::load(&path) {
                        Ok(s) => samples.push(s),
                        Err(e) => problems.push((scan, e.to_string())),
                    }
                }
                Done::Loaded { generation, samples, problems }
            }
        };
        // Nobody listens any more when the program closes.
        let _ = answers.send(answer);
    }
}

impl Worker {
    fn push(&mut self, job: Job) -> bool {
        if self.send.is_none() {
            let (send, jobs) = channel();
            let (answers, done) = channel();
            match std::thread::Builder::new().name("rvox-train-files".into()).spawn(move || run(jobs, answers)) {
                Ok(thread) => {
                    self.send = Some(send);
                    self.done = Some(done);
                    self.thread = Some(thread);
                }
                Err(e) => {
                    log::warn!("the file thread of the training screen could not start: {e}");
                    return false;
                }
            }
        }
        self.send.as_ref().is_some_and(|s| s.send(job).is_ok())
    }

    pub fn save_samples(&mut self, job: SampleJob) {
        self.push(Job::Save(Box::new(job)));
    }

    /// Read the samples files of `files` (scan id, path); files that do not exist are left out.
    pub fn load_samples(&mut self, generation: u64, files: Vec<(String, PathBuf)>) {
        if self.push(Job::Load { generation, files }) {
            self.reading += 1;
        }
    }

    pub fn is_reading(&self) -> bool {
        self.reading > 0
    }

    pub fn poll(&mut self) -> Vec<Done> {
        let done: Vec<Done> = self.done.as_ref().map(|r| r.try_iter().collect()).unwrap_or_default();
        let read = done.iter().filter(|d| matches!(d, Done::Loaded { .. })).count();
        self.reading = self.reading.saturating_sub(read);
        done
    }

    /// Wait until all queued work is done. Gives the problems of the last writes.
    pub fn finish(&mut self) -> Vec<String> {
        self.send = None;
        if let Some(t) = self.thread.take()
            && t.join().is_err()
        {
            return vec!["The samples could not be saved (internal error).".into()];
        }
        self.reading = 0;
        let left = self.done.take().map(|r| r.try_iter().collect::<Vec<_>>()).unwrap_or_default();
        left.into_iter()
            .filter_map(|d| if let Done::SaveFailed { scan, error } = d { Some(format!("The samples of scan {scan} could not be saved: {error}")) } else { None })
            .collect()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        for problem in self.finish() {
            log::warn!("{problem}");
        }
    }
}
