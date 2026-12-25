//! Start values of a new session, and the way between the feature grid of the panel and the
//! feature set of the classifier.
//!
//! [`feature_window`] and [`at_voxel_size`] decide what the classifier sees. A run over a
//! whole scan must use the same two, or its classes differ from those of the preview.

use rvox_core::{ClassDef, FeatureSet, FeatureSpec, IntensityWindow, PixelClassifier, Volume};
use rvox_train::feature_set_um;
use rvox_ui_analysis::{FeaturesState, SCALE_COUNT};

/// Name of the first classifier of a project.
pub(super) const DEFAULT_NAME: &str = "particles";

/// Smallest scale in voxels that still does something (the same limit as `feature_set_um`).
const MIN_SIGMA_VOX: f32 = 0.3;

/// Colours of the classes. The first three differ clearly in lightness (light yellow, middle
/// blue, dark purple), not only in hue, so that they can be told apart without colour vision.
const COLOURS: [[u8; 3]; 9] = [
    [255, 214, 64],
    [48, 140, 255],
    [150, 40, 130],
    [120, 230, 190],
    [220, 70, 40],
    [235, 235, 235],
    [20, 110, 50],
    [255, 150, 190],
    [110, 80, 40],
];

/// The classes of a new session.
pub(super) fn default_classes() -> Vec<ClassDef> {
    ["Particle", "Specimen", "Background"].iter().zip(COLOURS).map(|(name, color)| ClassDef { name: (*name).into(), color }).collect()
}

/// One more class: a free name and a colour that is not used yet.
pub(super) fn new_class(existing: &[ClassDef]) -> ClassDef {
    let name = (existing.len() + 1..).map(|n| format!("Class {n}")).find(|n| existing.iter().all(|c| &c.name != n)).unwrap_or_default();
    let color = COLOURS.iter().copied().find(|c| existing.iter().all(|e| e.color != *c)).unwrap_or(COLOURS[existing.len() % COLOURS.len()]);
    ClassDef { name, color }
}

/// The smallest voxel edge of a volume in micrometres. The feature scales count in voxels of
/// this size.
pub(super) fn voxel_um(volume: &Volume) -> f64 {
    let v = volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min);
    if v.is_finite() && v > 0.0 { v } else { 1.0 }
}

/// The features of a new session: Smoothed at 1 and 2 voxels, Edge strength at 1, Blob at 2,
/// in 3-D. The columns of the grid are 1, 2, 4, 8 and 16 voxels.
pub(super) fn default_features_state(voxel_um: f64) -> FeaturesState {
    let mut state = FeaturesState::new(voxel_um);
    state.on = Default::default();
    // Rows are the kinds in the order of `FeatureKind::ALL`, columns the scales.
    state.on[0][0] = true;
    state.on[0][1] = true;
    state.on[1][0] = true;
    state.on[2][1] = true;
    state
}

/// The feature set that the ticked boxes stand for.
pub(super) fn feature_set(state: &FeaturesState) -> FeatureSet {
    feature_set_um(&state.selected_um(), state.voxel_um, state.neighbourhood)
}

/// The grid that shows a feature set. The columns are the usual scales, except that each
/// scale of the set gets its own column (in place of the nearest usual one). A set with more
/// than five different scales cannot be shown completely; the classifier still uses all.
pub(super) fn features_state_of(set: &FeatureSet, voxel_um: f64) -> FeaturesState {
    let mut wanted: Vec<f64> = Vec::new();
    for f in &set.features {
        let s = f64::from(f.sigma_vox);
        if s.is_finite() && !wanted.iter().any(|w| (w - s).abs() < 1e-3) {
            wanted.push(s);
        }
    }
    let mut columns = FeaturesState::default().scales_vox;
    let mut taken = [false; SCALE_COUNT];
    for &s in wanted.iter().take(SCALE_COUNT) {
        let nearest = (0..SCALE_COUNT)
            .filter(|&i| !taken[i])
            // Distance on a ratio scale: from 1 to 2 voxels is as far as from 8 to 16.
            .min_by(|&a, &b| (columns[a] / s).ln().abs().total_cmp(&(columns[b] / s).ln().abs()));
        if let Some(i) = nearest {
            columns[i] = s;
            taken[i] = true;
        }
    }
    columns.sort_unstable_by(f64::total_cmp);
    let mut state = FeaturesState::new(voxel_um);
    state.neighbourhood = set.neighbourhood;
    state.scales_vox = columns;
    state.on = Default::default();
    for f in &set.features {
        let Some(kind) = rvox_core::FeatureKind::ALL.iter().position(|k| *k == f.kind) else { continue };
        if let Some(scale) = columns.iter().position(|c| (c - f64::from(f.sigma_vox)).abs() < 1e-3) {
            state.on[kind][scale] = true;
        }
    }
    state
}

/// A classifier that looks at the same PHYSICAL sizes on data with voxels of `voxel_um`
/// micrometres as it did on the data it was trained on. The forest is not changed. When the
/// two voxel sizes differ by less than 1 percent, or one is not known, nothing changes.
pub(in crate::app) fn at_voxel_size(classifier: &PixelClassifier, voxel_um: f64) -> PixelClassifier {
    let mut out = classifier.clone();
    let trained = classifier.trained_voxel_um;
    let usable = |v: f64| v.is_finite() && v > 0.0;
    if !usable(trained) || !usable(voxel_um) || (trained / voxel_um - 1.0).abs() < 0.01 {
        return out;
    }
    for f in &mut out.features.features {
        // Formula: sigma_here = sigma_trained * voxel_trained / voxel_here. `sigma` is the
        // width of the smoothing in voxels. Why: the width in micrometres, sigma * voxel,
        // must stay the same. Example: 2 voxels of 2.5 um are 5 um, which is 1 voxel of 5 um.
        let here = (f64::from(f.sigma_vox) * trained / voxel_um) as f32;
        *f = FeatureSpec { kind: f.kind, sigma_vox: here.max(MIN_SIGMA_VOX) };
    }
    out.trained_voxel_um = voxel_um;
    out
}

/// The grey-value window of the features of a scan: from the grey value below which 0.1
/// percent of ALL voxels lie to the one below which 99.9 percent lie. It only cuts single
/// outliers. The display window is not used: it often hides the air and the weakest
/// material, and two materials that the window makes equal cannot be told apart any more.
///
/// Formula: `lo = P(0.1) / max`, `hi = P(99.9) / max`, with `P(p)` the grey value that `p`
/// percent of the voxels do not exceed and `max` the largest value of the data type.
/// Example: 8-bit data with air 0 and brightest material 250 gives lo = 0, hi = 0.98.
pub(in crate::app) fn feature_window(volume: &Volume, histogram: Option<&rvox_core::Histogram>) -> IntensityWindow {
    let computed;
    let h = match histogram {
        Some(h) => h,
        None => {
            computed = rvox_proc::histogram(volume);
            &computed
        }
    };
    let max = h.voxel.max_value() as f32;
    let (lo, hi) = (rvox_proc::percentile(h, 0.1) as f32 / max, rvox_proc::percentile(h, 99.9) as f32 / max);
    if hi > lo { IntensityWindow { lo, hi } } else { IntensityWindow::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{FeatureKind, Neighbourhood};

    #[test]
    fn default_features_are_the_four_of_the_brief() {
        let set = feature_set(&default_features_state(10.0));
        assert_eq!(set.neighbourhood, Neighbourhood::Volume3D);
        let got: Vec<(FeatureKind, f32)> = set.features.iter().map(|f| (f.kind, f.sigma_vox)).collect();
        assert_eq!(
            got,
            [(FeatureKind::Smoothed, 1.0), (FeatureKind::Smoothed, 2.0), (FeatureKind::GradientMagnitude, 1.0), (FeatureKind::LaplacianOfGaussian, 2.0)]
        );
    }

    #[test]
    fn a_set_is_shown_in_the_grid_and_comes_back_the_same() {
        let set = FeatureSet {
            neighbourhood: Neighbourhood::Slice2D,
            features: vec![
                FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.0 },
                FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 2.5 },
                FeatureSpec { kind: FeatureKind::HessianEigenvalues, sigma_vox: 2.5 },
            ],
        };
        let state = features_state_of(&set, 4.0);
        assert!(state.scales_vox.contains(&2.5));
        assert_eq!(feature_set(&state), set);
    }

    #[test]
    fn scales_follow_the_voxel_size_of_the_scan() {
        let set = feature_set(&default_features_state(2.5));
        let classifier = PixelClassifier {
            name: "x".into(),
            version: 1,
            classes: default_classes(),
            features: set.clone(),
            forest: rvox_core::Forest { num_classes: 3, num_features: 4, tree_roots: Vec::new(), nodes: Vec::new(), leaf_probs: Vec::new() },
            trained_voxel_um: 2.5,
            training: Default::default(),
        };
        assert_eq!(at_voxel_size(&classifier, 2.51).features, set, "within 1 percent nothing changes");
        let coarse = at_voxel_size(&classifier, 5.0);
        let sigmas: Vec<f32> = coarse.features.features.iter().map(|f| f.sigma_vox).collect();
        assert_eq!(sigmas, [0.5, 1.0, 0.5, 1.0]);
        assert_eq!(coarse.trained_voxel_um, 5.0);
    }

    #[test]
    fn the_window_keeps_air_and_weak_material_apart() {
        let volume = rvox_core::phantom::cube(32);
        let w = feature_window(&volume, None);
        // Air (0) and the body (60) of the phantom must not become the same value.
        assert_eq!((w.apply(0.0), w.apply(250.0 / 255.0)), (0.0, 1.0));
        assert!(w.apply(60.0 / 255.0) > 0.2);
    }

    #[test]
    fn new_classes_have_their_own_names_and_colours() {
        let mut classes = default_classes();
        for _ in 0..3 {
            let c = new_class(&classes);
            assert!(classes.iter().all(|e| e.name != c.name && e.color != c.color), "{c:?}");
            classes.push(c);
        }
        assert_eq!(classes[3].name, "Class 4");
    }
}
