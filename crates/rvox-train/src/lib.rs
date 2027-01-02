//! # rvox-train - train and run the voxel classifier of one open scan
//!
//! The "Train a classifier" screen works like this: the user paints a few brush strokes
//! for each class on slices. After a stroke the program trains a random forest on the
//! labelled voxels (of this scan and, as stored rows, of other scans of the project) and
//! shows the classes of the visible slice. Later the whole scan is classified into a label
//! file. This crate does all of that without any user interface.
//!
//! * [`Session`]: one open scan with its labels and classes. Training and the preview
//!   prediction run in background threads; [`Session::poll`] collects the results.
//! * [`Predictor`]: a classifier ready to run on a region, on the graphics card when
//!   possible, else on the processor. Both give the same classes.
//! * [`classify_volume`]: the whole scan, tile by tile, into a label file.
//! * [`classify_scan`]: the same or a box of it, also straight into the 3-D picture.
//! * [`ScanSamples`]: the labelled voxels of one scan as feature rows, stored in the
//!   project so that other scans can be trained with them.
//! * [`Score`]: honest scores of a classifier, on held-out strokes of the open scan
//!   ([`Session::check_strokes`]) or on the painted voxels of another scan
//!   ([`Session::score_scan`]).
//! * [`Session::train_second`]: the second pass of "Use the neighbours" (`rvox_core::SecondPass`),
//!   trained with votes of forests that did not see the voxel ([`train_second`]).
//! * [`propose`]: "Propose classes", groups of voxels that look alike without any painting; a
//!   [`Proposal`] holds them, and [`Predictor::of_groups`] gives each voxel its group.
//! * [`GreyProfile`]: the grey levels of a scan, to notice scans with another grey scale.
//!
//! ```no_run
//! # fn demo(volume: rvox_core::Volume) -> rvox_core::Result<()> {
//! use rvox_core::{ClassDef, FeatureKind, IntensityWindow, Neighbourhood, VoxelBox};
//! use rvox_train::{Compute, Session, feature_set_um};
//!
//! let classes = vec![
//!     ClassDef { name: "object".into(), color: [255, 0, 0] },
//!     ClassDef { name: "other".into(), color: [0, 0, 255] },
//! ];
//! let voxel_um = volume.spacing_um()[0];
//! let set = feature_set_um(&[(FeatureKind::Smoothed, 2.5)], voxel_um, Neighbourhood::Volume3D);
//! let mut session = Session::new("scan_01", volume, classes, set, IntensityWindow::default());
//! session.labels_mut().paint_ball([10.0, 10.0, 10.0], 3.0, 1);
//! session.labels_mut().paint_ball([20.0, 10.0, 10.0], 3.0, 2);
//! session.train(Vec::new(), Default::default());
//! loop {
//!     for _event in session.poll() { /* show the report, ask for a prediction */ }
//!     if !session.is_busy() {
//!         break;
//!     }
//! }
//! session.predict(VoxelBox::new([0, 0, 10], [64, 64, 1]), &Compute::cpu());
//! # Ok(()) }
//! ```

// The synthetic scans of the examples, which the tests of `scan/forest.rs` use too, name this crate.
#[cfg(test)]
extern crate self as rvox_train;

#[cfg(test)]
#[path = "../examples/common/mod.rs"]
mod synthetic;

mod changes;
mod check;
mod compute;
mod context;
mod coverage;
mod grey;
mod groups;
mod predictor;
mod propose;
mod run;
mod samples;
mod scan;
mod second;
mod session;
mod smooth;

pub use changes::{Changes, Move, not_checked};
pub use check::{Confusion, FEW_STROKES, FEW_VOXELS, MAX_FOLDS, Score, plan_folds, stroke_groups};
pub use compute::{Compute, TILES};
pub use grey::{GREY_LIMIT, GreyDifference, GreyProfile, grey_difference, grey_profile};
pub use groups::{Centres, GROUPS, Group, Proposal, clearness};
pub use predictor::{Prediction, Predictor};
pub use propose::{ProposeRequest, ProposeTimes, SAMPLES, SEED, SPOTS, propose, seed_voxels};
pub use run::{classify_volume, classify_volume_inside};
pub use scan::{Focus, Inside, TileEstimate, ScanRequest, ScanRun, Show, classify_scan, classify_scan_inside, classify_scan_reduced};
pub use samples::{ScanSamples, feature_set_um, features_key};
pub use second::{FOLDS, SecondSource, SecondTrained, VotesFrom, train_second};
pub use session::{CheckKind, CheckReport, LoadScan, OtherScan, Retrain, ScanCheck, SecondReport, Session, SessionEvent, TrainReport};
