//! # rvox-loader — progressive, parallel dataset loading
//!
//! PUBLIC API CONTRACT (frozen by the project design; the application crate
//! is written against exactly these items — implement them, do not rename).
//!
//! ```ignore
//! let handle = rvox_loader::start_load(LoadSource::Path(path), opts, cache);
//! // each UI frame:
//! while let Some(ev) = handle.try_recv() {
//!     match ev {
//!         LoadEvent::Started(info) => { /* show name, dims, step */ }
//!         LoadEvent::Preview { volume, histogram, .. } => { /* show coarse data now */ }
//!         LoadEvent::Finished(loaded) => { /* swap in full data */ }
//!         LoadEvent::Failed(msg) => { /* show error */ }
//!         LoadEvent::Cancelled => {}
//!     }
//! }
//! handle.progress().fraction(); handle.cancel();
//! ```

use rvox_core::{CancelToken, Dims, Error, Histogram, LoadOptions, Progress, Result, SliceStack, Volume, VoxelType};
mod pipeline;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// What to load.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // public API is frozen
pub enum LoadSource {
    /// A dataset folder, any slice file inside it, or a single volume file
    /// (raw/NRRD/MHD/multi-page TIFF via `rvox-formats`). Discovery runs on
    /// the loader thread, so the caller never blocks on a slow share.
    Path(PathBuf),
    /// An already discovered slice stack.
    Stack(SliceStack),
}

/// Sent once, as soon as the source has been inspected.
#[derive(Clone, Debug)]
pub struct LoadInfo {
    pub name: String,
    /// The discovered stack (`None` for single-file volumes).
    pub stack: Option<Arc<SliceStack>>,
    /// Full-resolution size of the source (after ROI, before decimation).
    pub source_dims: Dims,
    /// Size of the volume that will be delivered by `Finished`.
    pub target_dims: Dims,
    pub step: u32,
    pub voxel: VoxelType,
    /// True when the final volume comes from the on-disk cache.
    pub from_cache: bool,
}

/// Timing and throughput of a finished load.
#[derive(Clone, Debug, Default)]
pub struct LoadStats {
    pub elapsed: Duration,
    pub time_to_preview: Option<Duration>,
    pub files_read: u64,
    pub bytes_read: u64,
    pub threads: usize,
    pub step: u32,
    pub from_cache: bool,
    /// Source megabytes read per second (0 when served from cache).
    pub mb_per_s: f64,
}

/// A completely loaded volume.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub volume: Volume,
    pub histogram: Histogram,
    pub stats: LoadStats,
    pub info: LoadInfo,
}

/// Events delivered in order: `Started`, optional `Preview`, then exactly
/// one of `Finished` / `Failed` / `Cancelled`.
#[derive(Clone, Debug)]
pub enum LoadEvent {
    Started(LoadInfo),
    Preview { volume: Volume, histogram: Histogram, elapsed: Duration },
    Finished(Box<Loaded>),
    Failed(String),
    Cancelled,
}

/// Handle to a load running on background threads. Dropping it cancels.
pub struct LoadHandle {
    cancel: CancelToken,
    progress: Progress,
    rx: crossbeam_channel::Receiver<LoadEvent>,
}

impl LoadHandle {
    /// Next pending event without blocking.
    pub fn try_recv(&self) -> Option<LoadEvent> {
        self.rx.try_recv().ok()
    }
    /// Block until the next event (`None` once the load has ended and all
    /// events were consumed).
    pub fn recv(&self) -> Option<LoadEvent> {
        self.rx.recv().ok()
    }
    /// Progress of the current pass in source bytes (or slices).
    pub fn progress(&self) -> &Progress {
        &self.progress
    }
    pub fn cancel(&self) {
        self.cancel.cancel();
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

impl Drop for LoadHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Default worker count when `LoadOptions::threads == 0`.
/// See `pipeline::default_threads` for the measurements behind it.
pub fn default_threads() -> usize {
    pipeline::default_threads()
}

fn panic_message(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

fn write_cache(cache: &rvox_cache::Cache, pending: pipeline::Pending, cancel: &CancelToken) {
    match cache.store(&pending.key, &pending.volume, &pending.histogram, cancel) {
        Ok(p) => log::debug!("cached volume at {}", p.display()),
        Err(Error::Cancelled) => log::debug!("cache write cancelled"),
        Err(e) => log::warn!("could not write volume cache: {e}"),
    }
}

/// Start loading in the background and return immediately.
/// `cache` is used only when `opts.use_cache` is true.
pub fn start_load(source: LoadSource, opts: LoadOptions, cache: Option<Arc<rvox_cache::Cache>>) -> LoadHandle {
    let cancel = CancelToken::new();
    let progress = Progress::default();
    let (tx, rx) = crossbeam_channel::unbounded();
    let (c2, p2, tx2) = (cancel.clone(), progress.clone(), tx.clone());
    let spawned = std::thread::Builder::new().name("rvox-loader".into()).spawn(move || {
        let use_cache = if opts.use_cache { cache.as_deref() } else { None };
        let mut emit = |ev: pipeline::Ev<'_>| {
            let _ = match ev {
                pipeline::Ev::Started(i) => tx2.send(LoadEvent::Started(i.clone())),
                pipeline::Ev::Preview(v, h, elapsed) => {
                    tx2.send(LoadEvent::Preview { volume: v.clone(), histogram: h.clone(), elapsed })
                }
            };
        };
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            pipeline::run(&source, &opts, use_cache, &c2, &p2, &mut emit)
        }));
        match res {
            Ok(Ok((loaded, pending))) => {
                let _ = tx2.send(LoadEvent::Finished(Box::new(loaded)));
                // The user already has the data; persist it afterwards. A fresh
                // token lets the write finish even if the handle was dropped.
                if let (Some(p), Some(c)) = (pending, use_cache) {
                    write_cache(c, p, &CancelToken::new());
                }
            }
            Ok(Err(Error::Cancelled)) => {
                let _ = tx2.send(LoadEvent::Cancelled);
            }
            Ok(Err(e)) => {
                let _ = tx2.send(LoadEvent::Failed(e.to_string()));
            }
            Err(p) => {
                let _ = tx2.send(LoadEvent::Failed(format!("internal error while loading: {}", panic_message(&*p))));
            }
        }
    });
    if let Err(e) = spawned {
        let _ = tx.send(LoadEvent::Failed(format!("could not start loader thread: {e}")));
    }
    LoadHandle { cancel, progress, rx }
}

/// Load on the calling thread (command-line tools, tests, benchmarks).
/// `on_preview` is called with the coarse volume when `opts.preview` is set.
/// The cache entry (if any) is written before returning.
pub fn load_blocking(
    source: &LoadSource,
    opts: &LoadOptions,
    cache: Option<&rvox_cache::Cache>,
    cancel: &CancelToken,
    progress: &Progress,
    on_preview: &mut dyn FnMut(&Volume, &Histogram),
) -> Result<Loaded> {
    let use_cache = if opts.use_cache { cache } else { None };
    let mut emit = |ev: pipeline::Ev<'_>| {
        if let pipeline::Ev::Preview(v, h, _) = ev {
            on_preview(v, h);
        }
    };
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pipeline::run(source, opts, use_cache, cancel, progress, &mut emit)
    }));
    match res {
        Ok(Ok((loaded, pending))) => {
            if let (Some(p), Some(c)) = (pending, use_cache) {
                write_cache(c, p, cancel);
            }
            Ok(loaded)
        }
        Ok(Err(e)) => Err(e),
        Err(p) => Err(Error::other(format!("internal error while loading: {}", panic_message(&*p)))),
    }
}
