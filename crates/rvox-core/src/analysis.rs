//! Shared data types of the analysis tools: voxel boxes and blocks, image features,
//! the random-forest classifier, objects, and the analysis project.
//!
//! This module is DATA ONLY. The algorithms live in their own crates
//! (`rvox-features`, `rvox-features-gpu`, `rvox-forest`, `rvox-forest-gpu`, `rvox-labels`,
//! `rvox-objects`, `rvox-pick`, `rvox-project`, `rvox-stats`). Everything here is a contract
//! between those crates: the GPU and the CPU implementation of a step must give the same
//! numbers, so the definitions below are exact.
//!
//! ## Blocks and boxes
//! * A [`VoxelBox`] is a box of voxels of one volume: `origin` (lowest x, y, z) and `size`,
//!   in voxel indices of that volume.
//! * A [`Block`] holds one value per voxel of a box, in the volume layout
//!   `index = x + size.x * (y + size.y * z)`.
//! * Analysis runs on TILES: a core box plus a HALO of extra voxels on each side, so that
//!   a filter sees real neighbours at the tile border. Outside the VOLUME the nearest
//!   voxel is repeated (clamp to edge).
//!
//! ## Feature definitions (the CPU and the GPU must agree to 1e-3)
//! Input values are intensities normalised to `[0,1]`, then mapped through the
//! [`IntensityWindow`]: `v' = clamp((v - lo) / (hi - lo), 0, 1)`.
//! All sizes are in VOXELS of the analysed volume (voxels are taken as cubes).
//! With [`Neighbourhood::Slice2D`] every step uses x and y only, slice by slice.
//!
//! * **Gaussian `G(sigma)`**: separable; weights `exp(-i*i / (2*sigma*sigma))` for
//!   `i = -r..=r` with `r = ceil(3*sigma)`, divided by their sum.
//! * **First derivative**: `(f[i+1] - f[i-1]) / 2`. **Second derivative**:
//!   `f[i+1] - 2*f[i] + f[i-1]`. **Mixed derivative**:
//!   `(f[i+1,j+1] - f[i+1,j-1] - f[i-1,j+1] + f[i-1,j-1]) / 4`.
//! * [`FeatureKind::Smoothed`] = `G(sigma) * input`. 1 channel.
//! * [`FeatureKind::GradientMagnitude`] = length of the first-derivative vector of the
//!   smoothed input. 1 channel.
//! * [`FeatureKind::LaplacianOfGaussian`] = `sigma^2 *` (sum of the second derivatives of
//!   the smoothed input). 1 channel. A bright blob of radius `sigma * sqrt(dimensions)` gives
//!   the strongest NEGATIVE value.
//! * [`FeatureKind::HessianEigenvalues`] = eigenvalues of the matrix of second and mixed
//!   derivatives of the smoothed input, each multiplied by `sigma^2`, largest first.
//!   2 channels in 2-D, 3 in 3-D.
//! * [`FeatureKind::StructureTensorEigenvalues`] = eigenvalues, largest first, of the
//!   matrix `G(sigma) * (g_i * g_j)`, where `g` is the first-derivative vector of
//!   `G(max(sigma / 2, 0.5)) * input`. 2 channels in 2-D, 3 in 3-D.
//! * Channel order of a [`FeatureSet`]: the features in list order; inside one feature
//!   the eigenvalues largest first.
//! * The halo a feature needs is [`FeatureSpec::halo`].
//!
//! ## Large scales on a reduced copy ([`FeatureSet::version`] 1 and later)
//! A feature with `sigma > 4` voxels is computed on a smaller copy of the volume and then
//! enlarged again. With version 0 (every set that was stored before this rule) nothing is
//! reduced: an old classifier keeps the values it was trained on.
//! * Factor `f` = [`FeatureSpec::reduction`]: the smallest power of 2 with `sigma / f <= 4`,
//!   at most 16. It applies to x, y and z (x and y only in 2-D).
//! * Reduced copy: voxel `i` of an axis is the mean of the input values (after the window)
//!   of the voxels `f*i .. f*i + f` of that axis, a voxel past the volume taking the value
//!   of the last one. The copy has `ceil(n / f)` voxels per axis and clamps to its edge.
//! * The feature is computed on the copy, with the same definitions and
//!   `sigma_r = sqrt(sigma^2 - (f^2 - 1) / 12 - f^2 / 6) / f` in place of `sigma` (the block
//!   mean and the enlargement smooth a little themselves; this keeps the total width).
//! * Units are those of the full copy: gradient values are divided by `f`, structure-tensor
//!   values by `f^2`, and LoG and Hessian values use `sigma^2`, not `sigma_r^2`, per full
//!   voxel: they are multiplied by `sigma^2 / (sigma_r^2 f^2)`.
//! * Enlargement: at full voxel `x` the copy is read at `u = (x + 0.5) / f - 0.5`, linear
//!   between the two nearest copy voxels on each axis.
//!
//! ## Forest definition
//! A [`Forest`] is a list of binary decision trees stored in one node array. At a split
//! node go to `left` when `x[feature] <= threshold`, else to `right`. A leaf has
//! `feature == LEAF` and `left` = the index of its row in `leaf_probs` (row length
//! `num_classes`, sum 1). The forest answer for a voxel is the mean of the leaf rows of
//! all trees. The class of a voxel is the first class with the largest probability.
//!
//! ## Labels
//! A label value is a `u8`: [`LABEL_NONE`] (0) = no label, `k` = class index `k - 1`.

use crate::volume::Dims;
use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Label value for "no label". Class `c` is stored as `c + 1`.
pub const LABEL_NONE: u8 = 0;

/// A box of voxels: lowest corner and size, in voxel indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct VoxelBox {
    pub origin: [u32; 3],
    pub size: [u32; 3],
}

impl VoxelBox {
    pub fn new(origin: [u32; 3], size: [u32; 3]) -> Self {
        Self { origin, size }
    }
    /// The whole volume.
    pub fn of_dims(dims: Dims) -> Self {
        Self { origin: [0; 3], size: dims.as_array() }
    }
    /// Number of voxels.
    pub fn voxels(&self) -> usize {
        self.size[0] as usize * self.size[1] as usize * self.size[2] as usize
    }
    pub fn is_empty(&self) -> bool {
        self.size.contains(&0)
    }
    /// One past the highest corner.
    pub fn end(&self) -> [u32; 3] {
        [self.origin[0] + self.size[0], self.origin[1] + self.size[1], self.origin[2] + self.size[2]]
    }
    pub fn contains(&self, p: [u32; 3]) -> bool {
        let e = self.end();
        (0..3).all(|a| p[a] >= self.origin[a] && p[a] < e[a])
    }
    /// The part of both boxes; an empty box (size 0) when they do not meet.
    pub fn intersect(&self, other: &VoxelBox) -> VoxelBox {
        let (e0, e1) = (self.end(), other.end());
        let mut origin = [0u32; 3];
        let mut size = [0u32; 3];
        for a in 0..3 {
            origin[a] = self.origin[a].max(other.origin[a]);
            size[a] = e0[a].min(e1[a]).saturating_sub(origin[a]);
        }
        if size.contains(&0) { VoxelBox { origin, size: [0; 3] } } else { VoxelBox { origin, size } }
    }
    /// This box grown by `halo[a]` voxels on both sides of each axis, cut to the volume.
    pub fn expanded(&self, halo: [u32; 3], dims: Dims) -> VoxelBox {
        let d = dims.as_array();
        let e = self.end();
        let mut origin = [0u32; 3];
        let mut size = [0u32; 3];
        for a in 0..3 {
            origin[a] = self.origin[a].saturating_sub(halo[a]);
            size[a] = (e[a].saturating_add(halo[a])).min(d[a]).saturating_sub(origin[a]);
        }
        VoxelBox { origin, size }
    }
    /// Cut a volume into tiles of at most `tile` voxels per axis (the last tile of an
    /// axis can be smaller). Order: x fastest, then y, then z.
    pub fn tiles(dims: Dims, tile: [u32; 3]) -> Vec<VoxelBox> {
        let d = dims.as_array();
        let t = [tile[0].max(1), tile[1].max(1), tile[2].max(1)];
        let mut out = Vec::new();
        let mut z = 0;
        while z < d[2] {
            let mut y = 0;
            while y < d[1] {
                let mut x = 0;
                while x < d[0] {
                    out.push(VoxelBox { origin: [x, y, z], size: [t[0].min(d[0] - x), t[1].min(d[1] - y), t[2].min(d[2] - z)] });
                    x += t[0];
                }
                y += t[1];
            }
            z += t[2];
        }
        out
    }
}

/// One value per voxel of a box. Layout `index = x + size[0] * (y + size[1] * z)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Block<T> {
    pub size: [u32; 3],
    pub data: Vec<T>,
}

pub type BlockF32 = Block<f32>;
pub type BlockU8 = Block<u8>;
pub type BlockU32 = Block<u32>;

impl<T: Clone + Default> Block<T> {
    /// A block filled with the default value (0).
    pub fn new(size: [u32; 3]) -> Self {
        let n = size[0] as usize * size[1] as usize * size[2] as usize;
        Self { size, data: vec![T::default(); n] }
    }
}

impl<T> Block<T> {
    /// Wrap existing data; `None` when the length does not match the size.
    pub fn from_vec(size: [u32; 3], data: Vec<T>) -> Option<Self> {
        let n = size[0] as usize * size[1] as usize * size[2] as usize;
        (data.len() == n).then_some(Self { size, data })
    }
    #[inline]
    pub fn index(&self, x: u32, y: u32, z: u32) -> usize {
        x as usize + self.size[0] as usize * (y as usize + self.size[1] as usize * z as usize)
    }
    pub fn voxels(&self) -> usize {
        self.data.len()
    }
}

impl<T: Copy> Block<T> {
    #[inline]
    pub fn get(&self, x: u32, y: u32, z: u32) -> T {
        self.data[self.index(x, y, z)]
    }
    #[inline]
    pub fn set(&mut self, x: u32, y: u32, z: u32, v: T) {
        let i = self.index(x, y, z);
        self.data[i] = v;
    }
}

/// Maps normalised intensities before the features: `v' = clamp((v - lo) / (hi - lo), 0, 1)`.
/// It makes scans with different grey scales comparable (for example `lo`, `hi` = the 1st
/// and 99th percentile of each scan). The default (0, 1) changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct IntensityWindow {
    pub lo: f32,
    pub hi: f32,
}

impl Default for IntensityWindow {
    fn default() -> Self {
        Self { lo: 0.0, hi: 1.0 }
    }
}

impl IntensityWindow {
    /// Apply the window to one normalised value. A window with `hi <= lo` gives 0 or 1.
    #[inline]
    pub fn apply(&self, v: f32) -> f32 {
        let span = self.hi - self.lo;
        if span > 1e-12 { ((v - self.lo) / span).clamp(0.0, 1.0) } else if v > self.lo { 1.0 } else { 0.0 }
    }
}

/// Which neighbours a feature looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Neighbourhood {
    /// x and y only, slice by slice (z slices).
    Slice2D,
    /// x, y and z.
    #[default]
    Volume3D,
}

impl Neighbourhood {
    pub fn dimensions(self) -> usize {
        match self {
            Neighbourhood::Slice2D => 2,
            Neighbourhood::Volume3D => 3,
        }
    }
}

/// How a classifier uses the neighbours of a voxel when it gives it a class ("Use the
/// neighbours").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NeighbourUse {
    /// Each voxel on its own.
    #[default]
    Off,
    /// "Smooth the result": the votes of the trees are summed over a small neighbourhood.
    Smooth,
    /// "Second pass": a second forest looks at the votes of the first one around the voxel
    /// ([`SecondPass`](crate::SecondPass)).
    SecondPass,
    /// "Both": the second pass, and then its votes are summed as with
    /// [`Smooth`](Self::Smooth).
    Both,
}

/// The setting "Use the neighbours" of a classifier. A classifier that was stored without it
/// has [`NeighbourUse::Off`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Neighbours {
    pub mode: NeighbourUse,
    /// How far the smoothing reaches, in voxels, [`Neighbours::MIN_RADIUS`] to
    /// [`Neighbours::MAX_RADIUS`].
    pub radius: u8,
}

impl Default for Neighbours {
    fn default() -> Self {
        Self { mode: NeighbourUse::Off, radius: 1 }
    }
}

impl Neighbours {
    pub const MIN_RADIUS: u8 = 1;
    pub const MAX_RADIUS: u8 = 3;

    /// The radius of the smoothing in voxels; 0 when the result is not smoothed.
    pub fn smoothing(&self) -> u32 {
        match self.mode {
            NeighbourUse::Smooth | NeighbourUse::Both => u32::from(self.radius.clamp(Self::MIN_RADIUS, Self::MAX_RADIUS)),
            NeighbourUse::Off | NeighbourUse::SecondPass => 0,
        }
    }

    pub fn is_off(&self) -> bool {
        self.mode == NeighbourUse::Off
    }

    /// The setting asks for a second pass.
    pub fn second_pass(&self) -> bool {
        matches!(self.mode, NeighbourUse::SecondPass | NeighbourUse::Both)
    }

    /// The same setting without the second pass: what a classifier does whose second pass is not
    /// trained.
    pub fn first_pass_only(self) -> Self {
        let mode = match self.mode {
            NeighbourUse::SecondPass => NeighbourUse::Off,
            NeighbourUse::Both => NeighbourUse::Smooth,
            m => m,
        };
        Self { mode, ..self }
    }

    /// The setting in words, for the user.
    pub fn words(&self) -> String {
        neighbours_words(self.second_pass(), self.smoothing())
    }

    /// The reach of the smoothing on each axis: a classifier with the neighbourhood 2-D
    /// smooths within a slice only.
    pub fn reach(&self, neighbourhood: Neighbourhood) -> [u32; 3] {
        let r = self.smoothing();
        match neighbourhood {
            Neighbourhood::Slice2D => [r, r, 0],
            Neighbourhood::Volume3D => [r; 3],
        }
    }
}

/// The smoothing of a result in words, for a `radius` of [`Neighbours::smoothing`].
pub fn smoothing_words(radius: u32) -> String {
    match radius {
        0 => "not smoothed".to_string(),
        1 => "smoothed, radius 1 voxel".to_string(),
        r => format!("smoothed, radius {r} voxels"),
    }
}

/// How a result used the neighbours, in words: the second pass and the `radius` of the smoothing.
pub fn neighbours_words(second_pass: bool, radius: u32) -> String {
    match (second_pass, radius) {
        (false, r) => smoothing_words(r),
        (true, 0) => "with a second pass".to_string(),
        (true, r) => format!("with a second pass, then {}", smoothing_words(r)),
    }
}

/// The image features. Exact definitions: module documentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FeatureKind {
    Smoothed,
    GradientMagnitude,
    LaplacianOfGaussian,
    HessianEigenvalues,
    StructureTensorEigenvalues,
}

impl FeatureKind {
    pub const ALL: [FeatureKind; 5] = [
        FeatureKind::Smoothed,
        FeatureKind::GradientMagnitude,
        FeatureKind::LaplacianOfGaussian,
        FeatureKind::HessianEigenvalues,
        FeatureKind::StructureTensorEigenvalues,
    ];
    /// Name for the user interface.
    pub fn label(self) -> &'static str {
        match self {
            FeatureKind::Smoothed => "Smoothed",
            FeatureKind::GradientMagnitude => "Edge strength",
            FeatureKind::LaplacianOfGaussian => "Blob",
            FeatureKind::HessianEigenvalues => "Ridge and plate",
            FeatureKind::StructureTensorEigenvalues => "Texture",
        }
    }
    /// Number of output channels.
    pub fn channels(self, n: Neighbourhood) -> usize {
        match self {
            FeatureKind::Smoothed | FeatureKind::GradientMagnitude | FeatureKind::LaplacianOfGaussian => 1,
            FeatureKind::HessianEigenvalues | FeatureKind::StructureTensorEigenvalues => n.dimensions(),
        }
    }
}

/// Radius in voxels of the Gaussian `G(sigma)`: `ceil(3 * sigma)`.
pub fn gaussian_radius(sigma_vox: f32) -> u32 {
    (3.0 * sigma_vox.max(0.0)).ceil() as u32
}

/// The feature definitions of new feature sets (see "Large scales on a reduced copy").
pub const FEATURE_VERSION: u32 = 1;
/// Largest scale in voxels that is computed on the full copy (version 1 and later).
pub const REDUCE_ABOVE_SIGMA: f32 = 4.0;
/// Largest reduction factor.
pub const MAX_REDUCTION: u32 = 16;
/// Smallest useful scale in voxels: a smaller one does nothing.
pub const MIN_SIGMA_VOX: f32 = 0.3;

/// One feature at one scale. `sigma_vox` is in voxels of the analysed volume.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeatureSpec {
    pub kind: FeatureKind,
    pub sigma_vox: f32,
}

impl FeatureSpec {
    /// The factor of the reduced copy that this feature is computed on in a set of this
    /// version: 1 = the full copy. A sigma that is not a positive number gives 1.
    pub fn reduction(&self, version: u32) -> u32 {
        let mut f = 1;
        if version >= 1 && self.sigma_vox.is_finite() {
            while f < MAX_REDUCTION && self.sigma_vox / f as f32 > REDUCE_ABOVE_SIGMA {
                f *= 2;
            }
        }
        f
    }

    /// Derivative scale of the structure tensor: `max(sigma / 2, 0.5)`.
    pub fn inner_sigma(&self) -> f32 {
        (self.sigma_vox * 0.5).max(0.5)
    }
    /// Extra voxels needed on each side of a tile so that the result in the core is exact.
    /// A sigma that is huge or not finite gives a huge halo, never a panic; the feature
    /// crates refuse such a sigma.
    pub fn halo(&self) -> u32 {
        let r = gaussian_radius(self.sigma_vox);
        match self.kind {
            FeatureKind::Smoothed => r,
            FeatureKind::GradientMagnitude | FeatureKind::LaplacianOfGaussian | FeatureKind::HessianEigenvalues => {
                r.saturating_add(1)
            }
            FeatureKind::StructureTensorEigenvalues => {
                gaussian_radius(self.inner_sigma()).saturating_add(1).saturating_add(r)
            }
        }
    }
}

/// The features a classifier uses, in channel order.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct FeatureSet {
    pub neighbourhood: Neighbourhood,
    pub features: Vec<FeatureSpec>,
    /// Which definitions compute the values: 0 = every scale on the full volume (sets stored
    /// without this field), [`FEATURE_VERSION`] = large scales on a reduced copy.
    #[serde(default)]
    pub version: u32,
}

impl FeatureSet {
    /// Total number of channels.
    pub fn channels(&self) -> usize {
        self.features.iter().map(|f| f.kind.channels(self.neighbourhood)).sum()
    }
    /// True when a feature of the set is computed on a reduced copy.
    pub fn is_reduced(&self) -> bool {
        self.features.iter().any(|f| f.reduction(self.version) > 1)
    }

    /// The same PHYSICAL scales on data with voxels of `to_um` micrometres, for a set made for
    /// voxels of `from_um`. When the two differ by less than 1 percent, or one is not known,
    /// nothing changes.
    ///
    /// Formula: `sigma_to = sigma_from * from_um / to_um`, at least [`MIN_SIGMA_VOX`]. Why: the
    /// width in micrometres, sigma * voxel, must stay the same. Example: 2 voxels of 2.5 um are
    /// 5 um, which is 1 voxel of 5 um.
    pub fn at_voxel_size(&self, from_um: f64, to_um: f64) -> FeatureSet {
        let mut out = self.clone();
        let usable = |v: f64| v.is_finite() && v > 0.0;
        if usable(from_um) && usable(to_um) && (from_um / to_um - 1.0).abs() >= 0.01 {
            for f in &mut out.features {
                f.sigma_vox = ((f64::from(f.sigma_vox) * from_um / to_um) as f32).max(MIN_SIGMA_VOX);
            }
        }
        out
    }

    /// Halo in voxels per axis (x, y, z). The z halo is 0 for [`Neighbourhood::Slice2D`].
    /// For features on a reduced copy it is the reach on the full volume if they were not.
    pub fn halo(&self) -> [u32; 3] {
        let h = self.features.iter().map(|f| f.halo()).max().unwrap_or(0);
        match self.neighbourhood {
            Neighbourhood::Slice2D => [h, h, 0],
            Neighbourhood::Volume3D => [h, h, h],
        }
    }
}

/// `feature` value of a leaf node.
pub const LEAF: u32 = u32::MAX;

/// One node of a decision tree (16 bytes, uploaded to the GPU as it is).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable, Serialize, Deserialize)]
pub struct ForestNode {
    /// Feature channel to test, or [`LEAF`].
    pub feature: u32,
    /// Go to `left` when `x[feature] <= threshold`, else to `right`.
    pub threshold: f32,
    /// Split node: index of the left child in `Forest::nodes`. Leaf: row index in `leaf_probs`.
    pub left: u32,
    /// Split node: index of the right child. Leaf: 0.
    pub right: u32,
}

/// A random forest. Definition: module documentation.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Forest {
    pub num_classes: u32,
    pub num_features: u32,
    /// Index in `nodes` of the root of each tree.
    pub tree_roots: Vec<u32>,
    pub nodes: Vec<ForestNode>,
    /// `num_classes` values for each leaf (class probabilities, sum 1).
    pub leaf_probs: Vec<f32>,
}

impl Forest {
    /// The forest of the first `n` trees (at least one, at most all). Each tree is trained on its
    /// own, so this is an ordinary forest too. The nodes of the other trees stay in the arrays.
    pub fn first_trees(&self, n: u32) -> Forest {
        let mut out = self.clone();
        out.tree_roots.truncate(n.max(1) as usize);
        out
    }
}

/// One class of a classifier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClassDef {
    pub name: String,
    /// sRGB colour of the class in overlays.
    pub color: [u8; 3],
}

/// What a classifier was trained on.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct TrainingInfo {
    /// Number of labelled voxels of each class.
    pub samples_per_class: Vec<u64>,
    /// Ids of the datasets that gave labels.
    pub datasets: Vec<String>,
    /// Share of correct answers on labelled voxels that each tree did not see (0..1).
    pub oob_accuracy: Option<f32>,
    /// Training time in seconds.
    pub seconds: f32,
}

/// The second pass of a classifier ("auto-context"): a forest that sees the image features of a
/// voxel AND the votes of the first forest around it.
///
/// **Vote images.** The vote of class `c` at a voxel is one byte, `round(255 * share)`, the share
/// of the trees asked (`rvox-train`, module `smooth`) among the first [`SecondPass::first_trees`]
/// trees of the first forest. A part of the trees is enough to see what lies around a voxel, and
/// it takes less time. There is one image for each class; with two
/// classes only that of the first class, because the other one is its mirror
/// ([`SecondPass::images`]).
///
/// **Context features.** For each vote image, in this order: the vote of the voxel itself, then
/// the features of [`SecondPass::context`] computed on the image `vote / 255`, each rounded to
/// steps of `1 / 1024` (so that an even area gives the same number on every device). Voxels
/// outside the mask do not vote: with a mask a smoothed value is divided by the smoothed mask,
/// which makes it the mean over the voxels of the mask.
///
/// **Channels of the forest**: the channels of [`PixelClassifier::features`], then the context
/// features of the first image, of the second one, and so on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SecondPass {
    /// Trees of the first forest that give the votes.
    pub first_trees: u32,
    /// The features of the vote images. [`FeatureKind::Smoothed`] only.
    pub context: FeatureSet,
    pub forest: Forest,
    /// Share of correct answers on labelled voxels of strokes that neither forest had seen (0..1).
    pub held_out_accuracy: Option<f32>,
    /// Training time of the second pass in seconds.
    pub seconds: f32,
    /// Ids of the datasets whose labels trained it.
    pub datasets: Vec<String>,
}

impl SecondPass {
    /// [`first_trees`](Self::first_trees) of a new second pass.
    pub const FIRST_TREES: u32 = 32;
    /// Most trees of a new second forest.
    pub const TREES: u32 = 64;
    /// Scales of the context in voxels of the scan that is open during the training.
    pub const SCALES: [f32; 3] = [2.0, 4.0, 8.0];

    /// The context features of a new second pass.
    pub fn new_context(neighbourhood: Neighbourhood) -> FeatureSet {
        let features = Self::SCALES.map(|sigma_vox| FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox }).to_vec();
        FeatureSet { neighbourhood, features, version: FEATURE_VERSION }
    }

    /// Number of vote images for a classifier with that many classes.
    pub fn images(classes: usize) -> usize {
        if classes == 2 { 1 } else { classes }
    }

    /// Channels of the context: for each vote image the vote itself and the context features.
    pub fn context_channels(context: &FeatureSet, classes: usize) -> usize {
        Self::images(classes) * (1 + context.channels())
    }
}

/// A trained voxel classifier with everything needed to run it again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PixelClassifier {
    pub name: String,
    pub version: u32,
    pub classes: Vec<ClassDef>,
    pub features: FeatureSet,
    pub forest: Forest,
    /// Voxel size in micrometres of the data it was trained on (features are in voxels).
    pub trained_voxel_um: f64,
    pub training: TrainingInfo,
    /// "Use the neighbours".
    #[serde(default, skip_serializing_if = "Neighbours::is_off")]
    pub neighbours: Neighbours,
    /// The trained second pass. It is used when [`PixelClassifier::neighbours`] asks for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<SecondPass>,
}

impl PixelClassifier {
    /// The second pass when the setting asks for it and it is trained.
    pub fn second_in_use(&self) -> Option<&SecondPass> {
        self.second.as_ref().filter(|_| self.neighbours.second_pass())
    }

    /// Both classifiers give every voxel the same class: the same forests in use and the same
    /// smoothing. (The names and colours of the classes may differ, and the scales, which are in
    /// voxels of the open scan.)
    pub fn same_answers(&self, other: &PixelClassifier) -> bool {
        self.neighbours.smoothing() == other.neighbours.smoothing()
            && self.forest == other.forest
            && self.second_in_use().map(|s| &s.forest) == other.second_in_use().map(|s| &s.forest)
    }

    /// The same classifier for data with voxels of `voxel_um` micrometres: the scales of both
    /// passes keep their physical size ([`FeatureSet::at_voxel_size`]). The forests stay.
    pub fn at_voxel_size(&self, voxel_um: f64) -> PixelClassifier {
        let mut out = self.clone();
        let from = self.trained_voxel_um;
        out.features = self.features.at_voxel_size(from, voxel_um);
        if let Some(s) = &mut out.second {
            s.context = s.context.at_voxel_size(from, voxel_um);
        }
        let usable = |v: f64| v.is_finite() && v > 0.0;
        if usable(from) && usable(voxel_um) && (from / voxel_um - 1.0).abs() >= 0.01 {
            out.trained_voxel_um = voxel_um;
        }
        out
    }
}

/// What a program without the second pass (RVox 0.3.0 and older) shows when it opens a classifier
/// that has one.
const TWO_PASS_NOTE: &str = "This classifier has a second pass. It needs RVox 0.4.0 or newer";

/// The file of a classifier with a second pass. The order of the fields matters: an older program
/// reads `forest` first.
#[derive(Serialize)]
struct TwoPassFile<'a> {
    forest: &'a str,
    two_pass: &'a PixelClassifier,
}

/// The same file, to read it.
#[derive(Deserialize)]
struct StoredTwoPass {
    two_pass: PixelClassifier,
}

/// The text of a classifier file (JSON).
///
/// A classifier with a second pass is stored under the key `two_pass`, and the first key, `forest`,
/// holds a sentence in place of a forest. A program without the second pass stops at that key and
/// shows the sentence in its error message; it can never use the first forest alone and give other
/// classes without a word. A second pass that the setting does not use is left out.
pub fn classifier_json(c: &PixelClassifier) -> serde_json::Result<String> {
    if c.second_in_use().is_some() {
        serde_json::to_string(&TwoPassFile { forest: TWO_PASS_NOTE, two_pass: c })
    } else if c.second.is_some() {
        serde_json::to_string(&PixelClassifier { second: None, ..c.clone() })
    } else {
        serde_json::to_string(c)
    }
}

/// Read the text of [`classifier_json`], or of a classifier file of an older program.
pub fn classifier_from_json(text: &[u8]) -> serde_json::Result<PixelClassifier> {
    if text.starts_with(br#"{"forest":""#) {
        serde_json::from_slice::<StoredTwoPass>(text).map(|f| f.two_pass)
    } else {
        serde_json::from_slice(text)
    }
}

/// Class names that the object rules give (`ObjectRecord::class`).
pub const CLASS_PARTICLE: &str = "particle";
pub const CLASS_CLUMP: &str = "clump";
pub const CLASS_ELONGATED: &str = "elongated";
pub const CLASS_DEBRIS: &str = "debris";

/// Where an object came from and what the reviewer decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ObjectState {
    /// Found by the program, not looked at.
    #[default]
    Found,
    /// Picked by the user in the 3-D or slice view.
    Picked,
    /// The program is not sure; shown in the review queue.
    NeedsReview,
    Accepted,
    Rejected,
}

/// How an object relates to the blocks a large scan is cut into for the object step.
/// It lets a user check later whether the count near block borders is right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BorderNote {
    /// The object lies inside one block, away from its borders (or the scan was not cut).
    #[default]
    Inside,
    /// The object reaches over a block border. It was seen whole in the overlap of the
    /// blocks and counted once.
    NearBorder,
    /// The object was too large for the overlap. Its whole extent was found and it was
    /// processed again on its own.
    Reprocessed,
    /// A piece of an object that is too large to process whole. The pieces of one object
    /// do not overlap, so their volumes add up; the count of single objects in it comes
    /// from the volume.
    Piece,
}

/// One row of the object table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectRecord {
    /// Unique in one result, starts at 1 (the value in the object label volume).
    pub id: u32,
    /// Class name, for example "particle", "clump", "debris". Empty = not classified.
    pub class: String,
    pub state: ObjectState,
    /// Number of voxels.
    pub voxels: u64,
    /// Volume in cubic micrometres: `voxels * sx * sy * sz`.
    pub volume_um3: f64,
    /// Smallest box around the object, in voxels of the analysed volume.
    pub bbox: VoxelBox,
    /// Mean voxel-centre position, in voxels and in micrometres.
    pub centroid_vox: [f64; 3],
    pub centroid_um: [f64; 3],
    /// Diameter of the sphere with the same volume, micrometres.
    pub equiv_diameter_um: f64,
    /// 1 for a sphere, smaller for other shapes.
    pub sphericity: f64,
    /// Longest / shortest principal axis length (1 = round, large = long and thin).
    pub elongation: f64,
    /// Raw intensity statistics.
    pub mean: f64,
    pub min: u32,
    pub max: u32,
    /// How sure the program is of the class (0..1); 1 for objects the user picked.
    pub confidence: f32,
    /// Number of single objects this one stands for (more than 1 for a clump).
    pub count: u32,
    /// Name of the user-painted region the centroid is in; empty = none.
    pub region: String,
    /// Relation to the block borders of a tiled run.
    #[serde(default)]
    pub border: BorderNote,
}

/// The numbers of one stored result (file `summary.json` next to the object table), so that
/// the project screens can show counts without reading every object.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ResultSummary {
    /// Rows of the object table.
    pub objects: u32,
    /// Objects of class "particle" that are not rejected.
    pub particles: u32,
    /// Objects of class "clump" that are not rejected, and the single objects they stand for.
    pub clumps: u32,
    pub in_clumps: u32,
    /// The count: `particles + in_clumps`.
    pub total: u32,
    /// Objects that count as nothing ("elongated", "debris", or rejected by the user).
    pub rejected: u32,
    /// Objects that still wait for a look by the user.
    pub to_review: u32,
    /// Volume of one particle that the clump counts use.
    pub single_volume_um3: Option<f64>,
    /// Mean equivalent diameter of the particles, micrometres.
    pub mean_diameter_um: Option<f64>,
    /// Surface area of the specimen in square millimetres, when a specimen class was given.
    pub surface_mm2: Option<f64>,
    /// Objects near a block border, processed again, and pieces of too large objects.
    pub near_border: u32,
    pub reprocessed: u32,
    pub pieces: u32,
    /// How the result was made, for the user: for example "classifier particles v3" or "picks".
    pub method: String,
    /// The name of the class whose voxels were counted. Empty for picked objects and for
    /// results of a program version that did not record it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub counted_class: String,
    /// Radius in voxels of "Smooth the result" when the classes were made; 0: not smoothed.
    #[serde(skip_serializing_if = "is_zero")]
    pub smoothing: u32,
    /// The classes were made with a second pass.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub second_pass: bool,
    /// Share (0 to 1) of the voxels whose class "Use the neighbours" changed, against the first pass
    /// alone. `None`: not used, or not recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<f64>,
    /// The largest of these changes in words, for example "Background to Hair 27 %"; empty without
    /// one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub changed_most: String,
    /// A person looked at the count as a whole and said that it is right. This is how a
    /// count without any doubtful object becomes "reviewed".
    pub checked: bool,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// Name of the file that holds a [`ResultSummary`].
pub const RESULT_SUMMARY_FILE: &str = "summary.json";

/// How well a voxel size resolves an object. Rule of thumb, see [`resolution_check`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResolutionLevel {
    /// Counting, splitting touching objects and size measurement are possible.
    Good,
    /// Counting is possible; touching objects and sizes are not reliable.
    CountOnly,
    /// Objects cannot be told from noise.
    TooCoarse,
}

/// Result of [`resolution_check`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResolutionCheck {
    /// Voxel size after decimation, micrometres.
    pub effective_voxel_um: f64,
    /// Object diameter divided by the effective voxel size.
    pub voxels_across: f64,
    pub level: ResolutionLevel,
}

/// Voxels across an object at or above which the level is [`ResolutionLevel::Good`].
pub const VOXELS_ACROSS_GOOD: f64 = 8.0;
/// Voxels across an object below which the level is [`ResolutionLevel::TooCoarse`].
pub const VOXELS_ACROSS_MIN: f64 = 4.0;

/// The resolution calculator of a new analysis project.
///
/// The formula: `voxels_across = object_diameter_um / (voxel_um * decimation)`.
/// In words: the scan stores one grey value per voxel. Decimation on load keeps only each
/// `decimation`-th voxel, so one stored voxel then covers `voxel_um * decimation`
/// micrometres. Dividing the diameter of the smallest object by that length says how many
/// voxels lie side by side across the object. Example: a 25 um object, 2.5 um voxels,
/// decimation 2: `25 / (2.5 * 2) = 5` voxels across.
///
/// The levels are a rule of thumb, not a physical limit: 8 or more voxels across is
/// [`ResolutionLevel::Good`], 4 to 8 is [`ResolutionLevel::CountOnly`], fewer than 4 is
/// [`ResolutionLevel::TooCoarse`]. Non-finite or non-positive input gives `TooCoarse`
/// with 0 voxels across.
pub fn resolution_check(object_diameter_um: f64, voxel_um: f64, decimation: u32) -> ResolutionCheck {
    let effective = voxel_um * decimation.max(1) as f64;
    let ok = object_diameter_um.is_finite() && effective.is_finite() && object_diameter_um > 0.0 && effective > 0.0;
    let across = if ok { object_diameter_um / effective } else { 0.0 };
    let level = if across >= VOXELS_ACROSS_GOOD {
        ResolutionLevel::Good
    } else if across >= VOXELS_ACROSS_MIN {
        ResolutionLevel::CountOnly
    } else {
        ResolutionLevel::TooCoarse
    };
    ResolutionCheck { effective_voxel_um: if ok { effective } else { 0.0 }, voxels_across: across, level }
}

/// Version of the analysis project file format.
pub const ANALYSIS_PROJECT_VERSION: u32 = 1;

/// A way to group datasets, for example "Group" with the levels "A", "B", "C".
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Factor {
    pub name: String,
    pub levels: Vec<String>,
}

/// One scan of an analysis project. The scan data stays where it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatasetEntry {
    /// Unique in the project; used in file names of labels and results.
    pub id: String,
    /// Dataset folder or volume file. Relative to the project folder when it is inside
    /// or next to it, else absolute.
    pub path: PathBuf,
    /// Fingerprint of the source files, to notice moved or changed data. Empty = not made.
    pub fingerprint: String,
    /// Full-resolution size and voxel size.
    pub dims: Dims,
    pub voxel_um: [f64; 3],
    /// User-entered spatial resolution. Independent of voxel spacing and the project-wide rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_resolution_um: Option<f64>,
    /// Factor name -> level of this dataset.
    pub levels: BTreeMap<String, String>,
    pub notes: String,
}

/// A stored classifier version.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClassifierRef {
    pub name: String,
    pub version: u32,
    /// File inside the project folder.
    pub file: PathBuf,
    /// Hash of the file content.
    pub hash: String,
    /// Time of creation, RFC 3339 UTC.
    pub created: String,
}

/// How far the review of one result is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReviewStatus {
    #[default]
    NotStarted,
    InReview,
    Reviewed,
}

/// A stored result (segmentation and object table) of one dataset, with its origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultRef {
    pub dataset_id: String,
    pub classifier_name: String,
    pub classifier_version: u32,
    /// Hash of the classifier file that made the result.
    pub classifier_hash: String,
    /// Hash of the object rules (size limits, shell distance, ...) that made the result.
    pub rules_hash: String,
    /// The rule of the mask that the result was made with
    /// ([`ThresholdRule::text`](crate::ThresholdRule::text)); empty without a mask.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mask: String,
    /// Full-resolution project voxel spacing when the physical mask was made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_source_voxel_um: Option<[f64; 3]>,
    /// Files inside the project folder.
    pub labels_file: PathBuf,
    pub objects_file: PathBuf,
    pub review: ReviewStatus,
    /// Program version that made the result.
    pub app_version: String,
    /// Time of creation, RFC 3339 UTC.
    pub created: String,
}

impl ResultRef {
    /// Whether the source calibration still agrees with this physical mask.
    pub fn calibration_matches(&self, voxel_um: [f64; 3]) -> bool {
        self.mask_source_voxel_um.is_none_or(|used| used == voxel_um)
    }
}

/// The smallest object the project looks for; feeds the resolution calculator.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TargetObject {
    pub diameter_um: f64,
}

/// The content of `project.json` in an analysis project folder.
///
/// `version` and `name` must be in the file. Every other field takes its default value
/// when it is missing, so a later version of the program can add fields (with a default)
/// and still read older project files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnalysisProject {
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub factors: Vec<Factor>,
    #[serde(default)]
    pub datasets: Vec<DatasetEntry>,
    #[serde(default)]
    pub classifiers: Vec<ClassifierRef>,
    #[serde(default)]
    pub results: Vec<ResultRef>,
    #[serde(default)]
    pub target: Option<TargetObject>,
    /// Hide the factor levels while the user labels and reviews.
    #[serde(default)]
    pub blind: bool,
    /// The class that is counted, for each classifier name (all its versions): classifier
    /// name -> class name. A classifier without an entry uses the default class of the program.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub count_classes: BTreeMap<String, String>,
    /// The rule of the mask that every scan gets. The voxels of a mask are not stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<crate::MaskRule>,
}

impl Default for AnalysisProject {
    fn default() -> Self {
        Self {
            version: ANALYSIS_PROJECT_VERSION,
            name: String::new(),
            factors: Vec::new(),
            datasets: Vec::new(),
            classifiers: Vec::new(),
            results: Vec::new(),
            target: None,
            blind: false,
            count_classes: BTreeMap::new(),
            mask: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_helpers() {
        let d = Dims::new(10, 8, 6);
        let b = VoxelBox::new([2, 2, 2], [4, 4, 4]);
        assert_eq!(b.voxels(), 64);
        assert_eq!(b.end(), [6, 6, 6]);
        assert!(b.contains([5, 5, 5]) && !b.contains([6, 5, 5]));
        assert_eq!(b.expanded([3, 3, 3], d), VoxelBox::new([0, 0, 0], [9, 8, 6]));
        assert_eq!(b.intersect(&VoxelBox::new([4, 0, 0], [10, 3, 10])), VoxelBox::new([4, 2, 2], [2, 1, 4]));
        assert!(b.intersect(&VoxelBox::new([6, 0, 0], [1, 1, 1])).is_empty());
    }

    #[test]
    fn tiles_cover_the_volume_once() {
        let d = Dims::new(10, 7, 5);
        let tiles = VoxelBox::tiles(d, [4, 4, 4]);
        assert_eq!(tiles.len(), 3 * 2 * 2);
        assert_eq!(tiles.iter().map(|t| t.voxels()).sum::<usize>(), d.voxels());
        assert_eq!(tiles[0], VoxelBox::new([0, 0, 0], [4, 4, 4]));
        assert_eq!(*tiles.last().unwrap(), VoxelBox::new([8, 4, 4], [2, 3, 1]));
    }

    #[test]
    fn block_layout() {
        let mut b: BlockF32 = Block::new([3, 2, 2]);
        b.set(2, 1, 1, 5.0);
        assert_eq!(b.index(2, 1, 1), 2 + 3 * (1 + 2));
        assert_eq!(b.get(2, 1, 1), 5.0);
        assert!(Block::from_vec([2, 2, 2], vec![0u8; 7]).is_none());
    }

    #[test]
    fn feature_channels_and_halo() {
        let set = FeatureSet {
            version: 0,
            neighbourhood: Neighbourhood::Volume3D,
            features: vec![
                FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.0 },
                FeatureSpec { kind: FeatureKind::HessianEigenvalues, sigma_vox: 2.0 },
                FeatureSpec { kind: FeatureKind::StructureTensorEigenvalues, sigma_vox: 2.0 },
            ],
        };
        assert_eq!(set.channels(), 1 + 3 + 3);
        // structure tensor: ceil(3 * 1.0) + 1 + ceil(3 * 2.0) = 10
        assert_eq!(set.halo(), [10, 10, 10]);
        let flat = FeatureSet { version: 0, neighbourhood: Neighbourhood::Slice2D, ..set };
        assert_eq!(flat.channels(), 1 + 2 + 2);
        assert_eq!(flat.halo(), [10, 10, 0]);
        // A sigma that is not usable must not overflow.
        for kind in FeatureKind::ALL {
            let _ = FeatureSpec { kind, sigma_vox: f32::INFINITY }.halo();
            let _ = FeatureSpec { kind, sigma_vox: 1e30 }.halo();
        }
    }

    #[test]
    fn neighbours_in_words_and_without_the_second_pass() {
        let n = |mode| Neighbours { mode, radius: 2 };
        assert_eq!(n(NeighbourUse::Off).words(), "not smoothed");
        assert_eq!(n(NeighbourUse::SecondPass).words(), "with a second pass");
        assert_eq!(n(NeighbourUse::Both).words(), "with a second pass, then smoothed, radius 2 voxels");
        assert_eq!(n(NeighbourUse::Both).first_pass_only(), n(NeighbourUse::Smooth));
        assert_eq!(n(NeighbourUse::SecondPass).first_pass_only(), n(NeighbourUse::Off));
        assert_eq!((SecondPass::images(2), SecondPass::images(3)), (1, 3));
        let context = SecondPass::new_context(Neighbourhood::Volume3D);
        assert_eq!(SecondPass::context_channels(&context, 3), 3 * 4);
        // The physical size stays: 2, 4 and 8 voxels of 5 um are 4, 8 and 16 of 2.5 um.
        let fine: Vec<f32> = context.at_voxel_size(5.0, 2.5).features.iter().map(|f| f.sigma_vox).collect();
        assert_eq!(fine, [4.0, 8.0, 16.0]);
        assert_eq!(context.at_voxel_size(f64::NAN, 2.5), context);
    }

    #[test]
    fn project_file_without_newer_fields_still_reads() {
        let p: AnalysisProject = serde_json::from_str(r#"{"version":1,"name":"old"}"#).unwrap();
        assert_eq!(p, AnalysisProject { name: "old".into(), ..Default::default() });
        // But a file without the two fixed fields is not a project.
        assert!(serde_json::from_str::<AnalysisProject>("{}").is_err());
        assert!(serde_json::from_str::<AnalysisProject>(r#"{"name":"x"}"#).is_err());
    }

    #[test]
    fn window_maps_and_clamps() {
        let w = IntensityWindow { lo: 0.2, hi: 0.6 };
        assert!((w.apply(0.4) - 0.5).abs() < 1e-6);
        assert_eq!(w.apply(0.0), 0.0);
        assert_eq!(w.apply(1.0), 1.0);
        assert_eq!(IntensityWindow::default().apply(0.3), 0.3);
    }

    #[test]
    fn resolution_levels() {
        let c = resolution_check(25.0, 2.5, 1);
        assert_eq!((c.voxels_across, c.level), (10.0, ResolutionLevel::Good));
        let c = resolution_check(25.0, 2.5, 2);
        assert_eq!((c.voxels_across, c.level), (5.0, ResolutionLevel::CountOnly));
        let c = resolution_check(25.0, 7.08, 1);
        assert!(c.voxels_across < 4.0 && c.level == ResolutionLevel::TooCoarse);
        assert_eq!(resolution_check(f64::NAN, 2.5, 1).level, ResolutionLevel::TooCoarse);
        assert_eq!(resolution_check(25.0, 0.0, 1).voxels_across, 0.0);
    }

    #[test]
    fn project_and_classifier_json_roundtrip() {
        let mut p = AnalysisProject { name: "demo".into(), ..Default::default() };
        p.factors.push(Factor { name: "Group".into(), levels: vec!["A".into(), "B".into()] });
        p.datasets.push(DatasetEntry {
            id: "scan_01".into(),
            path: PathBuf::from("../scans/scan_01"),
            fingerprint: String::new(),
            dims: Dims::new(4, 5, 6),
            voxel_um: [2.5; 3],
            user_resolution_um: Some(8.0),
            levels: BTreeMap::from([("Group".to_string(), "A".to_string())]),
            notes: String::new(),
        });
        let s = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<AnalysisProject>(&s).unwrap(), p);

        p.datasets[0].user_resolution_um = None;
        let legacy = serde_json::to_string(&p).unwrap();
        assert!(!legacy.contains("user_resolution_um"));
        assert_eq!(serde_json::from_str::<AnalysisProject>(&legacy).unwrap(), p);

        let c = PixelClassifier {
            name: "c".into(),
            version: 1,
            classes: vec![ClassDef { name: "a".into(), color: [1, 2, 3] }],
            features: FeatureSet::default(),
            forest: Forest {
                num_classes: 1,
                num_features: 1,
                tree_roots: vec![0],
                nodes: vec![ForestNode { feature: LEAF, threshold: 0.0, left: 0, right: 0 }],
                leaf_probs: vec![1.0],
            },
            trained_voxel_um: 2.5,
            training: TrainingInfo::default(),
            neighbours: Default::default(),
            second: None,
        };
        let s = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<PixelClassifier>(&s).unwrap(), c);
        assert_eq!(std::mem::size_of::<ForestNode>(), 16);
    }
}
