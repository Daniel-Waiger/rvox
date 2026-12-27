//! Feature rows of labelled voxels, their file, and the feature settings.

use rvox_core::{Error, FEATURE_VERSION, FeatureKind, FeatureSet, FeatureSpec, Neighbourhood, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Version of the samples file.
const FORMAT: u32 = 1;
/// Smallest useful scale in voxels: a smaller one does nothing.
const MIN_SIGMA_VOX: f32 = 0.3;

/// The labelled voxels of one scan as rows for training: class and feature values.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanSamples {
    /// Id of the scan the voxels come from.
    pub scan: String,
    /// [`features_key`] of the features (in physical size) that made the values.
    pub features_key: String,
    /// Number of classes when the rows were made.
    pub classes: usize,
    /// Feature values, row after row: `x[row * features + channel]`.
    pub x: Vec<f32>,
    /// Class index of each row.
    pub y: Vec<u8>,
}

/// The samples file (JSON).
#[derive(Serialize, Deserialize)]
struct File {
    format: u32,
    scan: String,
    features_key: String,
    classes: usize,
    /// Values per row.
    features: usize,
    x: Vec<f32>,
    y: Vec<u8>,
}

impl ScanSamples {
    /// Number of rows (labelled voxels).
    pub fn len(&self) -> usize {
        self.y.len()
    }

    /// True when there is no row.
    pub fn is_empty(&self) -> bool {
        self.y.is_empty()
    }

    /// Number of rows of each class.
    pub fn samples_per_class(&self) -> Vec<u64> {
        let mut out = vec![0u64; self.classes];
        for &c in &self.y {
            if let Some(n) = out.get_mut(usize::from(c)) {
                *n += 1;
            }
        }
        out
    }

    /// Values per row, when the lengths, the classes and the values are sound.
    pub(crate) fn check(&self) -> Result<usize> {
        let bad = |what: &str| Error::invalid(format!("samples of scan {}: {what}", self.scan));
        let rows = self.y.len();
        let features = self.x.len().checked_div(rows).unwrap_or(0);
        if features.checked_mul(rows) != Some(self.x.len()) {
            return Err(bad("the number of feature values does not fit the number of rows"));
        }
        if self.y.iter().any(|&c| usize::from(c) >= self.classes) {
            return Err(bad("a row has a class that does not exist"));
        }
        if self.x.iter().any(|v| !v.is_finite()) {
            return Err(bad("a feature value is not a finite number"));
        }
        Ok(features)
    }

    /// Write the file: first a temporary file next to `path`, then renamed, so that an old
    /// file is replaced only by a complete new one.
    pub fn save(&self, path: &Path) -> Result<()> {
        let file = File {
            format: FORMAT,
            scan: self.scan.clone(),
            features_key: self.features_key.clone(),
            classes: self.classes,
            features: self.check()?,
            x: self.x.clone(),
            y: self.y.clone(),
        };
        let bytes = serde_json::to_vec(&file).map_err(|e| Error::other(format!("cannot encode the samples: {e}")))?;
        write_then_rename(path, &bytes)
    }

    /// Read a file written by [`save`](Self::save). A file whose lengths do not fit or
    /// whose values are not finite is refused.
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        let bad = |what: String| Error::invalid(format!("samples file {}: {what}", path.display()));
        let f: File = serde_json::from_slice(&bytes).map_err(|e| bad(e.to_string()))?;
        if f.format != FORMAT {
            return Err(Error::unsupported(format!("samples file {}: format {}", path.display(), f.format)));
        }
        // All rows have the same number of values: values = rows * values per row.
        // Example: 200 rows of 12 features are 2400 values.
        if f.y.len().checked_mul(f.features) != Some(f.x.len()) {
            return Err(bad(format!("{} values do not fit {} rows of {}", f.x.len(), f.y.len(), f.features)));
        }
        let samples = Self { scan: f.scan, features_key: f.features_key, classes: f.classes, x: f.x, y: f.y };
        samples.check()?;
        Ok(samples)
    }
}

pub(crate) fn write_then_rename(path: &Path, bytes: &[u8]) -> Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut name = path
        .file_name()
        .ok_or_else(|| Error::invalid(format!("not a file path: {}", path.display())))?
        .to_owned();
    name.push(format!(".{}-{}.tmp", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    let temp: PathBuf = path.with_file_name(name);
    let written = (|| {
        let mut f = std::fs::File::create(&temp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&temp, path)
    })();
    written.map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        Error::io(path, e)
    })
}

/// Text that says which features the rows of a scan hold, in PHYSICAL size: the
/// neighbourhood and every feature with its scale in micrometres. Rows of two scans can be
/// used together only when their keys are equal.
///
/// Formula: `scale in um = sigma in voxels * voxel size`, written with 3 significant digits.
/// Example: sigma 4 voxels at 2.5 um voxels and sigma 2 voxels at 5 um voxels are both
/// 10 um, so two scans with different voxel sizes can share one classifier.
///
/// The intensity window is NOT in the key. The program gives every scan the same window
/// (the whole grey scale), so the scans of a project must have the same grey scale.
///
/// Example: `3d;smoothed@2.5um;edge@10um`.
pub fn features_key(set: &FeatureSet, voxel_um: f64) -> String {
    let mut key = format!("{}d", set.neighbourhood.dimensions());
    for f in &set.features {
        let kind = match f.kind {
            FeatureKind::Smoothed => "smoothed",
            FeatureKind::GradientMagnitude => "edge",
            FeatureKind::LaplacianOfGaussian => "blob",
            FeatureKind::HessianEigenvalues => "ridge",
            FeatureKind::StructureTensorEigenvalues => "texture",
        };
        key.push_str(&format!(";{kind}@{}um", three_digits(f.sigma_vox as f64 * voxel_um)));
        // A scale on a reduced copy gives other values: its rows do not mix with full ones.
        let factor = f.reduction(set.version);
        if factor > 1 {
            key.push_str(&format!("/{factor}"));
        }
    }
    key
}

/// A number with 3 significant digits, so that tiny rounding differences between scans do
/// not change the key. Example: 9.999999 gives "10", 2.4999 gives "2.5".
fn three_digits(v: f64) -> String {
    if !(v.is_finite() && v > 0.0) {
        return "0".into();
    }
    let digits = 2 - v.log10().floor() as i32;
    let scale = 10f64.powi(digits);
    let rounded = (v * scale).round() / scale;
    format!("{rounded}")
}

/// sigma in voxels = sigma in micrometres / voxel size, for each kind and scale that is on.
///
/// A scale below 0.3 voxel is raised to 0.3, and entries that are then equal are merged.
/// Scales that are negative or not a number are left out; a voxel size that is not above 0
/// gives a set without features.
pub fn feature_set_um(kinds_and_sigmas_um: &[(FeatureKind, f64)], voxel_um: f64, n: Neighbourhood) -> FeatureSet {
    let mut features: Vec<FeatureSpec> = Vec::new();
    if voxel_um.is_finite() && voxel_um > 0.0 {
        for &(kind, sigma_um) in kinds_and_sigmas_um {
            // Formula: sigma_vox = sigma_um / voxel_um. `sigma_um` is the width of the
            // smoothing that the user chose, `voxel_um` the edge of one voxel: the features
            // count in voxels. Example: 25 um at 2.5 um voxels = 10 voxels.
            let sigma_vox = (sigma_um / voxel_um) as f32;
            if !sigma_vox.is_finite() || sigma_vox < 0.0 {
                continue;
            }
            let spec = FeatureSpec { kind, sigma_vox: sigma_vox.max(MIN_SIGMA_VOX) };
            if !features.contains(&spec) {
                features.push(spec);
            }
        }
    }
    FeatureSet { version: FEATURE_VERSION, neighbourhood: n, features }
}
