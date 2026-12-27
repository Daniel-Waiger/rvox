//! The features panel: which image features the classifier looks at, at which scales.

use crate::common::{finite_or, hint, short, sideways};
use egui::{Ui, vec2};
use rvox_core::{FeatureKind, Neighbourhood};
use rvox_ui_help::{tip, tip_with};

/// Number of scales (columns of the grid).
pub const SCALE_COUNT: usize = 5;
/// Number of feature kinds (rows of the grid).
const KINDS: usize = FeatureKind::ALL.len();

/// The chosen features.
#[derive(Clone, Debug, PartialEq)]
pub struct FeaturesState {
    pub neighbourhood: Neighbourhood,
    /// Voxel size of the data in micrometres; the program sets it. It turns voxels into µm.
    pub voxel_um: f64,
    /// The scales (Gaussian sigma) in voxels.
    pub scales_vox: [f64; SCALE_COUNT],
    /// `on[kind][scale]`, the kinds in the order of [`FeatureKind::ALL`].
    pub on: [[bool; SCALE_COUNT]; KINDS],
}

impl Default for FeaturesState {
    fn default() -> Self {
        let mut on = [[false; SCALE_COUNT]; KINDS];
        on[0] = [true; SCALE_COUNT]; // smoothed: all scales
        on[1] = [true, true, true, false, false]; // edge strength
        on[2] = [false, true, true, false, false]; // blob
        on[3] = [false, true, true, false, false]; // ridge and plate
        on[4] = [false, false, true, true, false]; // texture
        Self { neighbourhood: Neighbourhood::Volume3D, voxel_um: 1.0, scales_vox: [1.0, 2.0, 4.0, 8.0, 16.0], on }
    }
}

impl FeaturesState {
    /// The default choice for data of this voxel size.
    pub fn new(voxel_um: f64) -> Self {
        Self { voxel_um, ..Default::default() }
    }

    /// The scales in micrometres: `sigma in µm = sigma in voxels * voxel size`.
    /// Example: 4 voxels of 2.5 µm are 10 µm.
    pub fn scales_um(&self) -> [f64; SCALE_COUNT] {
        let v = if self.voxel_um.is_finite() && self.voxel_um > 0.0 { self.voxel_um } else { 1.0 };
        self.scales_vox.map(|s| finite_or(s, 1.0) * v)
    }

    /// The features that are on, each with its scale in micrometres, kind by kind.
    pub fn selected_um(&self) -> Vec<(FeatureKind, f64)> {
        let um = self.scales_um();
        let mut out = Vec::new();
        for (kind, row) in FeatureKind::ALL.iter().zip(&self.on) {
            out.extend(row.iter().zip(um).filter(|(on, _)| **on).map(|(_, s)| (*kind, s)));
        }
        out
    }

    /// Number of check boxes that are on.
    pub fn count_on(&self) -> usize {
        self.on.iter().flatten().filter(|&&b| b).count()
    }
}

fn kind_topic(kind: FeatureKind) -> &'static str {
    match kind {
        FeatureKind::Smoothed => "train.feature.smoothed",
        FeatureKind::GradientMagnitude => "train.feature.edge",
        FeatureKind::LaplacianOfGaussian => "train.feature.blob",
        FeatureKind::HessianEigenvalues => "train.feature.ridge",
        FeatureKind::StructureTensorEigenvalues => "train.feature.texture",
    }
}

/// The features section. True when the user changed something.
pub fn features_panel(ui: &mut Ui, state: &mut FeaturesState) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        tip(ui.label("Neighbourhood"), "train.neighbourhood");
        for (n, name) in [(Neighbourhood::Slice2D, "2-D"), (Neighbourhood::Volume3D, "3-D")] {
            if tip(ui.selectable_label(state.neighbourhood == n, name), "train.neighbourhood").clicked() && state.neighbourhood != n {
                state.neighbourhood = n;
                changed = true;
            }
        }
    });
    tip(ui.label("Scale in µm"), "train.scale");
    let um = state.scales_um();
    sideways(ui, "rvox_features", |ui| {
        egui::Grid::new("rvox_feature_grid").spacing(vec2(8.0, 4.0)).min_col_width(26.0).show(ui, |ui| {
            ui.label("");
            for s in um {
                tip(ui.label(egui::RichText::new(short(s, if s < 10.0 { 2 } else { 1 })).small()), "train.scale");
            }
            ui.end_row();
            for (k, kind) in FeatureKind::ALL.into_iter().enumerate() {
                tip(ui.label(kind.label()), kind_topic(kind));
                for (s, scale_um) in um.into_iter().enumerate() {
                    let r = ui.checkbox(&mut state.on[k][s], "");
                    changed |= r.changed();
                    let vox = short(state.scales_vox[s], 2);
                    let word = if vox == "1" { "voxel" } else { "voxels" };
                    let extra = format!("{} at {} µm = {vox} {word}.", kind.label(), short(scale_um, 2));
                    tip_with(r, kind_topic(kind), &extra);
                }
                ui.end_row();
            }
        });
    });
    let on = state.count_on();
    tip(ui.label(format!("{on} of {} on", KINDS * SCALE_COUNT)), "train.features-on");
    if on == 0 {
        hint(ui, "Turn on at least one feature to train.");
    }
    changed
}

/// The line under the grid for a classifier whose large sizes are computed the older way.
pub fn older_version_note(ui: &mut Ui) {
    let text = "Made with an older version: large sizes are computed on the full volume, which is slower. \
                Change a feature to use the new way, then train again.";
    tip(ui.add(egui::Label::new(egui::RichText::new(text).weak().small()).wrap()), "train.features-old");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_follow_the_voxel_size() {
        let s = FeaturesState::new(2.5);
        assert_eq!(s.scales_um(), [2.5, 5.0, 10.0, 20.0, 40.0]);
        assert_eq!(s.count_on(), 14);
        let sel = s.selected_um();
        assert_eq!(sel.len(), 14);
        assert_eq!(sel[0], (FeatureKind::Smoothed, 2.5));
        assert_eq!(sel[13], (FeatureKind::StructureTensorEigenvalues, 20.0));
        assert_eq!(FeaturesState::new(f64::NAN).scales_um(), [1.0, 2.0, 4.0, 8.0, 16.0]);
    }
}
