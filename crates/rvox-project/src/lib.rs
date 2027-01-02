//! # rvox-project — the analysis project folder
//!
//! An analysis project groups many scans (datasets), their group factors, the training
//! labels, the classifier versions and the results, so that one classifier can be trained
//! on several scans and groups can be compared. The data types are in
//! `rvox_core::analysis`; this crate keeps them on disk.
//!
//! The scan data **stays where it is**. The project stores a path and a [`fingerprint`],
//! never a copy.
//!
//! ```text
//! <name>.rvoxproj/
//!   project.json                     the AnalysisProject
//!   project.json.bak                 the version before the last save
//!   lock                             who has the project open
//!   lock.alive-<token>               held open by that program (see `ProjectStore::lock`)
//!   labels/<dataset id>.rvlbl        training labels (written elsewhere; path only)
//!   classifiers/<name>-v<version>.json
//!   recipes/<name>.rvoxrecipe.json    named recipe presets
//!   results/<dataset id>/saved-<token>/objects.csv, summary.json, provenance.json
//!   results/<dataset id>/saved-<token>/labels.rvseg (when written by this result)
//! ```
//!
//! ## Usage
//!
//! ```no_run
//! use rvox_core::Dims;
//! use rvox_project::{ProjectStore, SourceStatus};
//! use std::path::Path;
//!
//! # fn main() -> rvox_core::Result<()> {
//! let mut store = ProjectStore::create(Path::new("study"), "Study")?;
//! store.lock("user", 12.0)?;
//! let id = store.add_dataset(Path::new("scans/scan 1"), Dims::new(100, 100, 100), [2.5; 3])?;
//! store.add_factor("Group", &["A", "B"])?;
//! store.set_level(&id, "Group", "A")?;
//! assert_eq!(store.check_source(&id)?, SourceStatus::Found);
//! store.save()?;
//! // Training: labels go to `store.labels_path(&id)`, the classifier to
//! // `store.add_classifier(&c)`. Results:
//! //   let mut pending = store.stage_result(&id)?;
//! //   write labels.rvseg, objects.csv and summary.json into its staging directory;
//! //   store.publish_result(&mut pending, source, rules, review, labels)?;
//! # Ok(()) }
//! ```
//!
//! Legacy projects can also refer to `results/<dataset id>/<name>-v<version>/`,
//! `results/<dataset id>/picks/` and `results/<dataset id>/mask/`.
//!
//! ## Rules
//! * [`ProjectStore::publish_result`] saves the project after its result files are complete.
//!   Call [`ProjectStore::save`] to persist other edits. Classifier files are written at once.
//! * File updates are atomic. Presets are published with a new name for every save.
//! * A project file can come from someone else. Dataset ids and stored file paths that
//!   could leave the project folder make [`ProjectStore::open`] refuse the file.
//!   Dataset *source* paths may point anywhere: they are only read.
//! * `project.json` of a newer format version is refused. Unknown fields are ignored on
//!   read (and are not kept by the next save).
//! * The lock is advisory, see [`ProjectStore::lock`]. Independent of it,
//!   [`ProjectStore::save`] refuses to overwrite a `project.json` that another program
//!   wrote in the meantime.

mod datasets;
mod drafts;
mod files;
mod fingerprint;
mod lock;
mod presets;
mod results;
mod store;
mod time;

pub use datasets::SourceStatus;
pub use files::{hash_reader, hash_text, safe_id};
pub use fingerprint::fingerprint;
pub use lock::LockInfo;
pub use results::{MASK_NAME, PICKS_NAME, PendingResult, ResultLabels, ResultSource, ResultStatus, StaleReason, with_mask};
pub use store::ProjectStore;
pub use time::{now_rfc3339, rfc3339_from_unix};

#[cfg(test)]
mod testutil;
