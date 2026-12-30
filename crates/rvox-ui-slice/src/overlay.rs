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
    /// Drawn over `below`, not cut by the wipe line (for example voxels to look at).
    pub marks: Option<OverlayLayer<'a>>,
    /// Drawn over `marks` (for example the painted labels).
    pub above: Option<OverlayLayer<'a>>,
    /// `Some`: the left button paints (see [`crate::BrushEvent`]).
    pub brush: Option<Brush>,
    /// `Some(f)`: a wipe line. `below` is drawn only to the right of it, so that the plain
    /// slice shows on the left. `f` is the place of the line across the VIEW (0 = its left
    /// edge, 1 = its right edge), so that the line stays on screen at any zoom and pan. The
    /// line has a round handle that the left button drags (see
    /// [`crate::SliceViewOutput::wipe`]); `above` is not cut.
    pub wipe: Option<f32>,
    /// A short text in the top left corner of the view, for example that a better picture is on
    /// its way.
    pub note: Option<&'a str>,
}

/// Radius in points of the drawn handle of the wipe line.
pub(crate) const WIPE_HANDLE_RADIUS: f32 = 11.0;
/// A press this near to the centre of the handle (points) takes the line.
pub(crate) const WIPE_GRAB_RADIUS: f32 = 16.0;
/// Distance of the handle centre from the bottom of the view (points): above the scale bar.
const WIPE_HANDLE_FROM_BOTTOM: f32 = 56.0;

/// The fraction of a wipe position that can be used: 0 to 1, the middle when not a number.
pub(crate) fn wipe_fraction_ok(f: f32) -> f32 {
    if f.is_finite() { f.clamp(0.0, 1.0) } else { 0.5 }
}

/// Where the wipe line at fraction `f` is in the view `rect`: the x of the line and the
/// centre of its handle. The handle stays inside the view when the line is at an edge.
///
/// Formula: `x = left + f * width`. Example: a view from x = 100 to x = 500 with f = 0.25
/// has its line at x = 200.
pub fn wipe_geometry(rect: egui::Rect, f: f32) -> (f32, egui::Pos2) {
    let x = rect.left() + wipe_fraction_ok(f) * rect.width();
    let inset = WIPE_HANDLE_RADIUS + 1.0;
    // In a view narrower or lower than the handle, the centre of the view.
    let hx = if rect.width() > 2.0 * inset { x.clamp(rect.left() + inset, rect.right() - inset) } else { rect.center().x };
    let hy = if rect.height() > WIPE_HANDLE_FROM_BOTTOM + inset { rect.bottom() - WIPE_HANDLE_FROM_BOTTOM } else { rect.center().y };
    (x, egui::pos2(hx, hy))
}

/// The fraction for a pointer at `x` in the view `rect` (the reverse of [`wipe_geometry`]).
pub(crate) fn wipe_fraction_at(rect: egui::Rect, x: f32) -> f32 {
    wipe_fraction_ok((x - rect.left()) / rect.width().max(1.0))
}

/// Draw the wipe line and its handle. `held`: the pointer is on the handle or drags it.
pub(crate) fn paint_wipe(painter: &egui::Painter, rect: egui::Rect, f: f32, held: bool) {
    use egui::{Stroke, pos2, vec2};
    let (x, centre) = wipe_geometry(rect, f);
    let (top, bottom) = (pos2(x, rect.top()), pos2(x, rect.bottom()));
    painter.line_segment([top, bottom], Stroke::new(3.5, Color32::from_black_alpha(160)));
    painter.line_segment([top, bottom], Stroke::new(1.5, Color32::WHITE));
    let fill = if held { Color32::from_rgb(40, 110, 200) } else { Color32::from_black_alpha(210) };
    painter.circle(centre, WIPE_HANDLE_RADIUS, fill, Stroke::new(2.0, Color32::WHITE));
    // Two small arrow heads, pointing left and right.
    for side in [-1.0f32, 1.0] {
        let tip = centre + vec2(side * 8.0, 0.0);
        let back = centre + vec2(side * 3.0, 0.0);
        painter.add(egui::Shape::convex_polygon(vec![tip, back + vec2(0.0, -4.0), back + vec2(0.0, 4.0)], Color32::WHITE, Stroke::NONE));
    }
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
    fn wipe_line_and_handle() {
        use egui::{Rect, pos2};
        let rect = Rect::from_min_max(pos2(100.0, 50.0), pos2(500.0, 450.0));
        assert_eq!(wipe_geometry(rect, 0.25), (200.0, pos2(200.0, 394.0)));
        // At the edges the line is at the edge and the handle stays inside.
        assert_eq!(wipe_geometry(rect, 0.0), (100.0, pos2(112.0, 394.0)));
        assert_eq!(wipe_geometry(rect, 2.0), (500.0, pos2(488.0, 394.0)));
        assert_eq!(wipe_geometry(rect, f32::NAN).0, 300.0);
        assert_eq!(wipe_fraction_at(rect, 200.0), 0.25);
        assert_eq!(wipe_fraction_at(rect, -10.0), 0.0);
        // A view smaller than the handle still has a handle inside it.
        let tiny = Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0));
        assert_eq!(wipe_geometry(tiny, 0.9).1, pos2(5.0, 5.0));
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
