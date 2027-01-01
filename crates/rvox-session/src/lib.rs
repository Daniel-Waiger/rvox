//! # rvox-session — project files, settings, logging, diagnostics
//!
//! Everything here exists to make problems diagnosable. Typical app start-up:
//!
//! ```no_run
//! use rvox_session::*;
//! // 1. Logging first, so everything after is recorded (file + stderr).
//! let log_file = init_logging(None, log::LevelFilter::Info).unwrap();
//! install_panic_hook();
//! // 2. Settings (never fails; corrupt file -> settings.bad.json + defaults).
//! let mut settings = Settings::load();
//! // 3. Open a dataset / project.
//! settings.add_recent("D:/scans/sample01");
//! let _ = settings.save();
//! // 4. Project files (`*.rvox.json`).
//! let project = load_project(std::path::Path::new("a.rvox.json")).unwrap_or_default();
//! save_project(std::path::Path::new("a.rvox.json"), &project).unwrap();
//! // 5. Support report; the app fills adapters from wgpu.
//! let report = Diagnostics::collect(vec![], settings.cache_dir.as_deref(), Some(&log_file));
//! println!("{}", report.to_text());
//! // In-app log viewer:
//! let _tail: Vec<String> = recent_log_lines(200);
//! ```
//!
//! ## Project files
//! [`save_project`] writes pretty JSON atomically, storing the dataset path as
//! given plus `dataset_relative_path` (relative to the project file) when
//! possible. [`load_project`] merges the stored JSON over `Project::default()`
//! (missing fields -> defaults, unknown ignored, invalid top-level fields ->
//! defaults with a warning), accepts newer versions with a warning, and falls
//! back to the relative path if the stored dataset path no longer exists.
//!
//! ## Settings
//! [`Settings`] has `load()/save()` (per-user config dir) and
//! `load_from(dir)/save_to(dir)`. `add_recent` keeps most-recent-first, capped
//! at [`MAX_RECENT`], de-duplicated case-insensitively on Windows.
//! `cache_limit_bytes` defaults to 50 GB; `gpu_backend` is [`GpuBackend`]
//! (`"auto"|"vulkan"|"dx12"` in JSON).
//!
//! ## Logging
//! [`init_logging`] (idempotent) starts the run log: one file for each run (local time), also to
//! stderr. [`runlog`] says what is kept and for how long; [`install_panic_hook`] records
//! panics; [`Job`] marks background work; [`recent_log_lines`] returns the in-memory tail.
//!
//! ## Diagnostics
//! [`Diagnostics::collect`] + [`Diagnostics::to_text`]; `notes` warn about
//! software-only GPUs and Remote Desktop sessions ([`is_remote_session`]).
//! Total memory is known on Windows and Linux.

mod diagnostics;
mod logging;
mod os;
mod project;
mod settings;
mod util;

pub mod redact;
pub mod recovery;
pub mod runlog;

pub use diagnostics::{AdapterSummary, Diagnostics, compute_notes, dir_size, is_remote_session};
pub use os::end_process;
pub use logging::{error_lines, 
    JOB, Job, STEP, civil_from_days, default_log_dir, end_log, format_line, format_timestamp, init_logging,
    install_panic_hook, local_stamp, log_header, log_path, recent_log_lines,
};
pub use project::{RELATIVE_FIELD, load_project, save_project};
pub use settings::{ENV_CACHE_DIR, ENV_DIR as ENV_SETTINGS_DIR, GpuBackend, MAX_RECENT, SETTINGS_BAD_FILE, SETTINGS_FILE, Settings, WindowState};
pub use util::{atomic_write, deep_merge, relative_to};
