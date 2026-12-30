//! # rvox-core — shared data model for the RVox volume viewer
//!
//! This crate is the **frozen contract** between all other crates. It holds
//! plain data types plus a few tiny helpers; no I/O, no GPU, no UI.
//!
//! ## Conventions (every crate relies on these)
//!
//! * **Voxel layout**: `index = x + dims.x * (y + dims.y * z)`. `z` is the
//!   slice (file) index, `y` is the image row (row 0 = top row of the slice
//!   image), `x` is the image column.
//! * **Volume coordinates (`uvw`)**: normalised `[0,1]^3`, `u` along x, `v`
//!   along y, `w` along z. Voxel centres sit at `(i + 0.5) / n`.
//! * **World space**: right-handed. The volume is centred on the origin and
//!   scaled so that its longest *physical* edge has length 1.0
//!   (see [`Volume::world_size`]). `world = (uvw - 0.5) * world_size`.
//! * **Camera**: looks down -Z in view space, +Y up, depth range 0..1 (wgpu).
//! * **Intensity**: normalised to `[0,1]` (`value / VoxelType::max_value()`).
//! * **Colour**: transfer-function output is straight (non-premultiplied)
//!   linear RGBA in `[0,1]`. Frames handed to export are 8-bit sRGB RGBA.

pub mod analysis;
pub mod anim;
pub mod camera;
pub mod crop;
pub mod dataset;
pub mod error;
pub mod frame;
pub mod histogram;
pub mod load;
pub mod mask;
pub mod phantom;
pub mod progress;
pub mod project;
pub mod reduce;
pub mod render;
pub mod tf;
pub mod threshold;
pub mod volume;

pub use analysis::{
    MIN_SIGMA_VOX, NeighbourUse, Neighbours, SecondPass, classifier_from_json, classifier_json, neighbours_words, smoothing_words,
    ANALYSIS_PROJECT_VERSION, AnalysisProject, Block, BlockF32, BlockU8, BlockU32, BorderNote, CLASS_CLUMP, CLASS_DEBRIS, CLASS_ELONGATED,
    CLASS_PARTICLE, ClassDef, ClassifierRef, DatasetEntry,
    FEATURE_VERSION, Factor, FeatureKind, FeatureSet, FeatureSpec, Forest, ForestNode, IntensityWindow, LABEL_NONE, LEAF,
    MAX_REDUCTION, Neighbourhood, REDUCE_ABOVE_SIGMA,
    ObjectRecord, ObjectState, PixelClassifier, RESULT_SUMMARY_FILE, ResolutionCheck, ResolutionLevel, ResultRef, ResultSummary,
    ReviewStatus, TargetObject,
    TrainingInfo, VoxelBox, gaussian_radius, resolution_check,
};
pub use anim::{Animation, Easing, Keyframe};
pub use camera::{CameraState, Projection};
pub use crop::{CropRegion, CropShape, Outline};
pub use dataset::{Roi, ScanInfo, SliceFormat, SliceInfo, SliceStack};
pub use error::{Error, Result};
pub use frame::Frame;
pub use histogram::Histogram;
pub use mask::BitMask;
pub use load::{Decimation, LoadOptions, LoadQuality};
pub use progress::{CancelToken, Progress};
pub use reduce::LabelReduction;
pub use project::{DatasetRef, PROJECT_VERSION, Project};
pub use render::{Background, ClipBox, ClipPlane, LightSpace, Lighting, RenderMode, RenderSettings, Sampling};
pub use tf::{Curve, CurveInterp, CurvePoint, TfLut, TransferFunction};
pub use threshold::{ExtentMinimum, ForEachScan, Keep, KeptRange, MaskRule, PhysicalMinimum, THRESHOLD_RULE_VERSION, ThresholdMethod, ThresholdRule, ThresholdSource};
pub use volume::{ByteSource, Dims, Volume, VolumeMeta, VoxelType};

pub use glam;
