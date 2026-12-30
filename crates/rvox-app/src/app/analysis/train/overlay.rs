//! The pictures over the slice: the painted labels and the predicted classes, one pair for
//! each of the three planes (the single view uses the pair of its plane).

use rvox_core::ClassDef;
use rvox_labels::LabelVolume;
use rvox_measure::SliceRef;
use rvox_train::Prediction;
use rvox_ui_slice::{SLICE_TEXTURE_OPTIONS, overlay_image};

use super::brush::slice_axis;

/// A prediction of one slice.
pub(super) struct Stored {
    pub slice: SliceRef,
    /// Which classifier made it.
    pub model_rev: u64,
    /// The classes of the first pass of a classifier that has two: a better picture follows.
    pub first_only: bool,
    /// A new number for every prediction, so that the picture is made again.
    pub serial: u64,
    pub prediction: Prediction,
}

/// What a label picture was made from.
type LabelKey = (SliceRef, u64, u64);
/// What a prediction picture was made from: slice, prediction, uncertainty, colours.
type PredictionKey = (SliceRef, u64, bool, u64);

/// The pictures of one plane.
#[derive(Default)]
pub(super) struct Pane {
    pub stored: Option<Stored>,
    labels: Option<(LabelKey, Option<egui::TextureHandle>)>,
    prediction: Option<(PredictionKey, Option<egui::TextureHandle>)>,
}

/// The colours of the classes for [`overlay_image`]: label k has the colour of class k - 1.
fn palette(classes: &[ClassDef]) -> Vec<[u8; 4]> {
    classes.iter().map(|c| [c.color[0], c.color[1], c.color[2], 255]).collect()
}

/// The colour of one voxel in the uncertainty picture: grey when the answer is clear,
/// yellow when two classes are equally likely.
///
/// Formula: `colour = grey + u * (yellow - grey)` for each channel, with `u` the uncertainty
/// from 0 to 1, grey = (110, 110, 110) and yellow = (255, 225, 0). Example: u = 0.5 gives
/// (183, 168, 55), half way between.
fn uncertainty_colour(u: f32) -> egui::Color32 {
    let u = if u.is_finite() { u.clamp(0.0, 1.0) } else { 0.0 };
    let mix = |from: f32, to: f32| (from + u * (to - from)).round() as u8;
    egui::Color32::from_rgb(mix(110.0, 255.0), mix(110.0, 225.0), mix(110.0, 0.0))
}

pub(super) fn put(ctx: &egui::Context, slot: &mut Option<egui::TextureHandle>, name: &str, image: Option<egui::ColorImage>) {
    match (image, slot.as_mut()) {
        (Some(image), Some(t)) => t.set(image, SLICE_TEXTURE_OPTIONS),
        (Some(image), None) => *slot = Some(ctx.load_texture(name, image, SLICE_TEXTURE_OPTIONS)),
        (None, _) => *slot = None,
    }
}

impl Pane {
    /// Make the label picture of `slice` when the slice, the labels or the colours changed.
    pub fn refresh_labels(&mut self, ctx: &egui::Context, plane: usize, slice: SliceRef, labels: &LabelVolume, classes: &[ClassDef], revs: (u64, u64)) {
        let key = (slice, revs.0, revs.1);
        if self.labels.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let image = labels.slice(slice_axis(slice.axis), slice.index);
        let size = [image.size[0] as usize, image.size[1] as usize];
        let fits = size[0].max(size[1]) <= ctx.input(|i| i.max_texture_side);
        let picture = (fits && image.data.iter().any(|&l| l != 0)).then(|| overlay_image(&image.data, size, &palette(classes)));
        let mut texture = self.labels.take().and_then(|(_, t)| t);
        put(ctx, &mut texture, &format!("train_labels_{plane}"), picture);
        self.labels = Some((key, texture));
    }

    /// Make the prediction picture of `slice` from the stored prediction, if that is of this
    /// slice. `uncertainty`: show how unsure each answer is in place of the class.
    pub fn refresh_prediction(&mut self, ctx: &egui::Context, plane: usize, slice: SliceRef, classes: &[ClassDef], uncertainty: bool, colour_rev: u64) {
        let Some(stored) = self.stored.as_ref().filter(|s| s.slice == slice) else {
            self.prediction = None;
            return;
        };
        let key = (slice, stored.serial, uncertainty, colour_rev);
        if self.prediction.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        // The block is one voxel thick on the axis across the slice: its other two sides are
        // the width and the height of the picture, and its data is already row by row.
        let s = stored.prediction.labels.size;
        let size = match slice.axis {
            rvox_proc::Axis::X => [s[1] as usize, s[2] as usize],
            rvox_proc::Axis::Y => [s[0] as usize, s[2] as usize],
            rvox_proc::Axis::Z => [s[0] as usize, s[1] as usize],
        };
        let fits = size[0].max(size[1]) <= ctx.input(|i| i.max_texture_side);
        let picture = fits.then(|| match &stored.prediction.uncertainty {
            Some(u) if uncertainty && u.data.len() == size[0] * size[1] => {
                // A voxel outside the mask has no class, so it has no uncertainty.
                let labels = stored.prediction.labels.data.iter();
                egui::ColorImage::new(size, u.data.iter().zip(labels).map(|(&v, &l)| if l == 0 { egui::Color32::TRANSPARENT } else { uncertainty_colour(v) }).collect())
            }
            _ => overlay_image(&stored.prediction.labels.data, size, &palette(classes)),
        });
        let mut texture = self.prediction.take().and_then(|(_, t)| t);
        put(ctx, &mut texture, &format!("train_prediction_{plane}"), picture);
        self.prediction = Some((key, texture));
    }

    /// The label picture, when it is of this slice.
    pub fn labels_texture(&self, slice: SliceRef) -> Option<&egui::TextureHandle> {
        self.labels.as_ref().filter(|(k, _)| k.0 == slice).and_then(|(_, t)| t.as_ref())
    }

    /// The prediction picture, when it is of this slice.
    pub fn prediction_texture(&self, slice: SliceRef) -> Option<&egui::TextureHandle> {
        self.prediction.as_ref().filter(|(k, _)| k.0 == slice).and_then(|(_, t)| t.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uncertainty_goes_from_grey_to_yellow() {
        assert_eq!(uncertainty_colour(0.0), egui::Color32::from_rgb(110, 110, 110));
        assert_eq!(uncertainty_colour(1.0), egui::Color32::from_rgb(255, 225, 0));
        assert_eq!(uncertainty_colour(0.5), egui::Color32::from_rgb(183, 168, 55));
        assert_eq!(uncertainty_colour(f32::NAN), uncertainty_colour(0.0));
    }
}
