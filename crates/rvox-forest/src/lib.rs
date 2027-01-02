//! # rvox-forest - random-forest voxel classifier on the CPU
//!
//! A random forest answers "which class is this voxel?" from the feature values of the
//! voxel. This crate trains a forest on labelled samples, applies it to blocks of feature
//! values and stores it in a file. The memory layout of the forest is the contract in
//! `rvox_core::analysis` ("Forest definition"): a GPU implementation uploads
//! `Forest::nodes` and `Forest::leaf_probs` as they are.
//!
//! ```ignore
//! // one row of feature values per labelled voxel, class index 0, 1, ... in `y`
//! let set = TrainingSet { num_features: 12, num_classes: 3, x, y };
//! let trained = train(&set, &TrainOptions::default(), &cancel)?;
//! println!("{:?} {:?}", trained.oob_accuracy, trained.feature_importance);
//! // `features`: one block per channel, all the same size
//! let (labels, uncertainty) = classify_blocks(&trained.forest, &features, &cancel)?;
//! save_classifier(path, &classifier)?; // classifier.forest = trained.forest
//! ```
//!
//! ## API
//! * [`train`] - [`TrainingSet`] + [`TrainOptions`] -> [`TrainedForest`].
//! * [`predict_row`] - class probabilities of one feature row.
//! * [`predict_blocks`] - one probability block per class.
//! * [`classify_blocks`] - labels (class index + 1) and uncertainty per voxel.
//! * [`validate`] - check a forest that came from outside.
//! * [`save_classifier`] / [`load_classifier`] - JSON file of a `PixelClassifier`.
//!
//! ## Training method
//! * Each tree draws its own random set of samples, with repetition (see
//!   [`TrainOptions::balance_classes`] for how many of each class).
//! * The tree is grown by cutting the samples in two, again and again. At each cut a few
//!   random features are tried and the threshold that separates the classes best (largest
//!   decrease of Gini impurity) is taken. A feature that has only one value among the samples
//!   of the node cannot cut them and does not count as one of the tried features.
//! * Trees are trained in parallel. Tree `t` has its own random generator seeded from
//!   `(seed, t)`, so the result does not depend on the number of threads.
//!
//! ## Note on the out-of-bag accuracy
//! Labelled voxels that lie next to each other look almost the same. A voxel that a tree did
//! not see usually has a neighbour that it did see, so the out-of-bag accuracy is higher
//! than the accuracy on a scan that gave no labels. Use it to compare classifiers, not as
//! the error rate on new data.

mod io;
mod predict;
mod rng;
mod train;
mod validate;

pub use io::{load_classifier, save_classifier, validate_classifier};
pub use predict::{classify_blocks, predict_blocks, predict_row};
pub use train::{MAX_CLASSES, MAX_SAMPLES, TrainOptions, TrainedForest, TrainingSet, train};
pub use validate::{LEAF_SUM_TOLERANCE, validate};
