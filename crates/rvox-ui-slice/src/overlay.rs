//! Pictures drawn over the slice (class labels, predicted classes, picked objects).

use crate::brush::Brush;
use egui::{Color32, ColorImage, TextureHandle};

/// One picture drawn over the slice, at the same place, zoom and pan.
#[derive(Clone, Copy)]
pub struct OverlayLayer<'a> {
    /// An RGBA texture of exactly the slice size, transparent where there is nothing. A
    /// texture of another size is NOT drawn (it belongs to another slice plane). Load it
    /// with [`crate::SLICE_TEXTURE_OPTIONS`] so that its pixels stay sharp when zoomed.
    pub texture: &'a TextureHandle,
    /// 0 = invisible, 1 = the colours of the texture as they are.
    pub opacity: f32,
}

/// The painting additions of [`crate::SliceViewer::show_painted`]. The default adds nothing.
#[derive(Clone, Copy, Default)]
pub struct SlicePaint<'a> {
    /// Drawn first, directly over the slice (for example the predicted classes).
    pub below: Option<OverlayLayer<'a>>,
    /// Drawn over `below` (for example the painted labels).
    pub above: Option<OverlayLayer<'a>>,
    /// `Some`: the left button paints (see [`crate::BrushEvent`]).
    pub brush: Option<Brush>,
}

/// Build the picture of a label image: one label per pixel, row by row, `size` = (width,
/// height). Label 0 is transparent; label `k` has the colour `palette[k - 1]` (RGBA, alpha
/// not multiplied); a label without a palette entry is transparent. Pixels for which
/// `labels` is too short are transparent; extra labels are ignored. A size that cannot be
/// held in memory gives an empty image.
pub fn overlay_image(labels: &[u8], size: [usize; 2], palette: &[[u8; 4]]) -> ColorImage {
    let mut pixels: Vec<Color32> = Vec::new();
    let Some(n) = size[0].checked_mul(size[1]).filter(|n| pixels.try_reserve_exact(*n).is_ok()) else {
        return ColorImage::new([0, 0], Vec::new());
    };
    let mut table = [Color32::TRANSPARENT; 256];
    for (entry, c) in table.iter_mut().skip(1).zip(palette) {
        *entry = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
    }
    pixels.extend(labels.iter().take(n).map(|l| table[*l as usize]));
    pixels.resize(n, Color32::TRANSPARENT);
    ColorImage::new(size, pixels)
}

/// The tint that draws a texture with `opacity`, `None` when nothing would be seen.
///
/// Formula (done by the graphics card, per pixel and colour channel):
/// `seen = overlay * a + under * (1 - a)` with `a = alpha of the overlay pixel * opacity`.
/// The tint only supplies the factor `opacity`. Example: a red pixel (255) with alpha 1,
/// opacity 0.5, over grey 100: red = 255 * 0.5 + 100 * 0.5 = 178.
pub(crate) fn opacity_tint(opacity: f32) -> Option<Color32> {
    // NaN fails the comparison too.
    let a = (opacity.clamp(0.0, 1.0) * 255.0).round();
    (a >= 1.0).then(|| Color32::from_white_alpha(a as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_become_palette_colours() {
        let pal = [[255, 0, 0, 255], [0, 255, 0, 128]];
        let img = overlay_image(&[0, 1, 2, 3, 255, 1], [3, 2], &pal);
        assert_eq!(img.resolution(), [3, 2]);
        let t = Color32::TRANSPARENT;
        let red = Color32::from_rgba_unmultiplied(255, 0, 0, 255);
        let green = Color32::from_rgba_unmultiplied(0, 255, 0, 128);
        assert_eq!(img.pixels(), [t, red, green, t, t, red]);
    }

    #[test]
    fn wrong_sizes_do_not_panic() {
        let pal = [[9, 9, 9, 255]; 300]; // more entries than a label can name
        let short = overlay_image(&[1], [2, 2], &pal);
        assert_eq!(short.pixels().len(), 4);
        assert_eq!(short.pixels()[1..], [Color32::TRANSPARENT; 3]);
        assert_eq!(overlay_image(&[1; 9], [2, 2], &pal).pixels().len(), 4);
        assert_eq!(overlay_image(&[], [0, 7], &pal).resolution(), [0, 7]);
        assert_eq!(overlay_image(&[1], [usize::MAX, 2], &pal).resolution(), [0, 0]);
        assert_eq!(overlay_image(&[1], [usize::MAX / 2, 1], &pal).resolution(), [0, 0]);
    }

    #[test]
    fn opacity_to_tint() {
        assert_eq!(opacity_tint(1.0), Some(Color32::WHITE));
        assert_eq!(opacity_tint(7.0), Some(Color32::WHITE));
        assert_eq!(opacity_tint(0.5), Some(Color32::from_white_alpha(128)));
        for o in [0.0, -1.0, 0.001, f32::NAN] {
            assert_eq!(opacity_tint(o), None, "{o}");
        }
    }
}
