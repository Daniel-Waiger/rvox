//! The brush: what the viewer is told ([`Brush`]), what it reports ([`BrushEvent`]) and the
//! pure geometry of a stroke. Slice coordinates as in [`rvox_measure::SlicePoint`]: pixel
//! `i` covers `[i, i+1)`, so its centre is `i + 0.5`.

use crate::logic::Xform;
use rvox_measure::SlicePoint;

/// Narrowest spacing of stroke points, slice pixels (a finer brush still paints one pixel).
const MIN_SPACING: f32 = 0.5;
/// Smallest radius that is drawn as an outline, slice pixels: a brush below this paints the
/// one pixel under the pointer, and the outline should show about that pixel.
const MIN_OUTLINE_RADIUS: f32 = 0.5;
/// Corners of the outline polygon.
const OUTLINE_CORNERS: usize = 48;

/// The brush the viewer paints with. While one is given, the left button paints and the
/// measuring tools rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brush {
    /// Radius in slice pixels. Negative or not finite counts as 0 (one pixel).
    pub radius: f32,
    /// `true`: the stroke removes labels. The viewer only changes the colour of the outline.
    pub erase: bool,
}

/// One part of a brush stroke. A stroke is one `Begin`, any number of `Move` and one `End`;
/// all parts can arrive in one frame (a quick click) or spread over many frames.
#[derive(Clone, Debug, PartialEq)]
pub enum BrushEvent {
    /// The left button went down on the image.
    Begin(SlicePoint),
    /// The points since the last report, in order. The gap from the point before (also the
    /// last point of the earlier report) is never wider than half the brush radius (at
    /// least 0.5 pixel). Never empty.
    Move(Vec<SlicePoint>),
    /// The stroke is over: button released, window left without focus, or the slice, the
    /// image or the brush changed.
    End,
}

fn usable_radius(radius: f32) -> f32 {
    if radius.is_finite() { radius.max(0.0) } else { 0.0 }
}

/// Clamp a stroke point so that it lies INSIDE a pixel of the image: `0 <= u < width` and
/// `0 <= v < height`. (The far border itself belongs to no pixel, and a thin brush there
/// would paint nothing.) `p` is in slice coordinates; `image` must not be zero sized.
pub fn clamp_brush_point(p: [f32; 2], image: [u32; 2]) -> SlicePoint {
    let c = |v: f32, max: u32| if v.is_finite() { v.clamp(0.0, (max as f32).next_down().max(0.0)) } else { 0.0 };
    SlicePoint::new(c(p[0], image[0]), c(p[1], image[1]))
}

/// The points to report when the pointer went from `from` to `to`: after `from`, up to and
/// including `to`, equally spaced. Empty when the two points are the same.
///
/// Formula: `spacing = max(r / 2, 0.5)`, `n = ceil(distance / spacing)`, point `k` of `1..=n`
/// is `from + (to - from) * k / n`. `r` = brush radius in slice pixels. Why: discs of radius
/// `r` placed half a radius apart overlap so much that the painted band has no holes and
/// hardly any ripple. Example: r = 4 gives spacing 2; a jump of 9 pixels needs
/// n = ceil(4.5) = 5 points, 1.8 pixels apart.
pub fn stroke_points(from: SlicePoint, to: SlicePoint, radius: f32) -> Vec<SlicePoint> {
    let spacing = (usable_radius(radius) * 0.5).max(MIN_SPACING);
    let (du, dv) = (to.u - from.u, to.v - from.v);
    let distance = du.hypot(dv);
    if !distance.is_finite() || distance <= 0.0 {
        return Vec::new();
    }
    let n = (distance / spacing).ceil().max(1.0) as usize;
    let mut out: Vec<SlicePoint> = (1..n)
        .map(|k| {
            let t = k as f32 / n as f32;
            SlicePoint::new(from.u + du * t, from.v + dv * t)
        })
        .collect();
    out.push(to); // exactly, not through rounding
    out
}

/// The pixels `[u, v]` of an image that one dab of the brush at `centre` covers, row by row.
/// Same rule as the painting of `rvox-labels`.
///
/// Formula: pixel `(i, j)` is covered when `(i + 0.5 - u)^2 + (j + 0.5 - v)^2 <= r^2`, that is,
/// its centre is at most the radius `r` from the brush centre `(u, v)`; the pixel that holds
/// `(u, v)` is always covered. Example: centre (5.5, 5.5), r = 1: that pixel and its 4 edge
/// neighbours (distance 1) are covered, the 4 corner neighbours (distance 1.41) are not.
pub fn brush_pixels(centre: SlicePoint, radius: f32, image: [u32; 2]) -> Vec<[u32; 2]> {
    if !(centre.u.is_finite() && centre.v.is_finite()) {
        return Vec::new();
    }
    let r = usable_radius(radius) as f64;
    let (cu, cv) = (centre.u as f64, centre.v as f64);
    let range = |c: f64, n: u32| {
        let lo = (c - r - 1.0).floor().clamp(0.0, n as f64) as u32;
        let hi = (c + r + 1.0).ceil().clamp(0.0, n as f64) as u32;
        lo..hi
    };
    let mut out = Vec::new();
    for j in range(cv, image[1]) {
        for i in range(cu, image[0]) {
            let (du, dv) = (i as f64 + 0.5 - cu, j as f64 + 0.5 - cv);
            let holds_centre = cu.floor() == i as f64 && cv.floor() == j as f64;
            if holds_centre || du * du + dv * dv <= r * r {
                out.push([i, j]);
            }
        }
    }
    out
}

/// The brush outline on screen (widget-local, as [`Xform`]): a closed polygon around `centre`.
///
/// Formula: corner `k` = `screen(centre) + (R * sx * cos a, R * sy * sin a)` with
/// `a = 2 pi k / 48`, `R` = brush radius in slice pixels (at least 0.5), `sx`, `sy` = screen
/// pixels per slice pixel along u and v. With square pixels `sx = sy`: a circle. With pixels
/// that are not square the brush is round in PIXELS, so on screen it is an ellipse, the same
/// shape that is painted. Example: R = 5, zoom 4, pixels twice as tall as wide: 20 screen
/// pixels to the side, 40 up and down.
pub fn brush_outline(xf: &Xform, centre: SlicePoint, radius: f32) -> Vec<[f32; 2]> {
    let r = usable_radius(radius).max(MIN_OUTLINE_RADIUS);
    let c = xf.point_to_screen(centre);
    let (rx, ry) = (r * xf.sx(), r * xf.sy());
    (0..OUTLINE_CORNERS)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / OUTLINE_CORNERS as f32;
            [c[0] + rx * a.cos(), c[1] + ry * a.sin()]
        })
        .collect()
}

/// Turn wheel movement into whole steps: add `delta` to `rest` and take out every full
/// `per_step`. A high-resolution wheel sends fractions, which add up. The sign follows
/// the movement. `per_step` must be positive.
pub(crate) fn wheel_steps(rest: &mut f32, delta: f32, per_step: f32) -> i32 {
    if !delta.is_finite() {
        return 0;
    }
    *rest += delta;
    let steps = (*rest / per_step).trunc();
    *rest -= steps * per_step;
    steps as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(u: f32, v: f32) -> SlicePoint {
        SlicePoint::new(u, v)
    }

    #[test]
    fn brush_points_stay_inside_a_pixel() {
        let img = [100, 50];
        let c = clamp_brush_point([-3.0, 700.0], img);
        assert_eq!((c.u, c.v.floor()), (0.0, 49.0));
        let d = clamp_brush_point([100.0, 50.0], img);
        assert_eq!((d.u.floor(), d.v.floor()), (99.0, 49.0));
        assert!(d.u > 99.9 && d.v > 49.9);
        assert_eq!(clamp_brush_point([f32::NAN, 2.5], img), p(0.0, 2.5));
        assert_eq!(clamp_brush_point([5.0, 5.0], [0, 0]), p(0.0, 0.0));
    }

    #[test]
    fn fast_moves_are_split_without_wide_gaps() {
        for radius in [0.0, 1.0, 4.0, 7.5, 40.0] {
            let (a, b) = (p(1.0, 2.0), p(63.0, 39.0));
            let pts = stroke_points(a, b, radius);
            assert_eq!(*pts.last().unwrap(), b);
            let limit = (radius * 0.5).max(0.5) + 1e-3;
            let mut last = a;
            for q in &pts {
                let gap = (q.u - last.u).hypot(q.v - last.v);
                assert!(gap <= limit && gap > 0.0, "radius {radius}: gap {gap}");
                last = *q;
            }
        }
        // 9 pixels with radius 4: spacing at most 2, so 5 points.
        assert_eq!(stroke_points(p(0.0, 0.0), p(9.0, 0.0), 4.0).len(), 5);
        assert_eq!(stroke_points(p(0.0, 0.0), p(0.1, 0.0), 4.0), [p(0.1, 0.0)]);
        assert!(stroke_points(p(3.0, 3.0), p(3.0, 3.0), 4.0).is_empty());
        assert!(stroke_points(p(3.0, 3.0), p(f32::NAN, 3.0), 4.0).is_empty());
        assert_eq!(stroke_points(p(0.0, 0.0), p(2.0, 0.0), f32::NAN).len(), 4);
    }

    #[test]
    fn covered_pixels_match_the_painting_rule() {
        let img = [20, 20];
        let cross = brush_pixels(p(5.5, 5.5), 1.0, img);
        assert_eq!(cross, [[5, 4], [4, 5], [5, 5], [6, 5], [5, 6]]);
        assert_eq!(brush_pixels(p(5.9, 5.1), 0.0, img), [[5, 5]]);
        // Radius 5 around the centre of a pixel: 81 pixel centres.
        assert_eq!(brush_pixels(p(10.5, 10.5), 5.0, img).len(), 81);
        // Cut at the border; far outside nothing.
        assert_eq!(brush_pixels(p(0.5, 0.5), 1.0, img), [[0, 0], [1, 0], [0, 1]]);
        assert!(brush_pixels(p(200.0, 5.0), 3.0, img).is_empty());
        assert!(brush_pixels(p(f32::NAN, 5.0), 3.0, img).is_empty());
        assert!(brush_pixels(p(1.0, 1.0), 3.0, [0, 0]).is_empty());
        assert_eq!(brush_pixels(p(1.0, 1.0), 1e9, [4, 3]).len(), 12);
    }

    #[test]
    fn outline_follows_zoom_and_pixel_shape() {
        let xf = Xform {
            origin: [10.0, 20.0],
            zoom: 4.0,
            ax: 1.0,
            ay: 2.0,
        };
        let o = brush_outline(&xf, p(3.0, 3.0), 5.0);
        assert_eq!(o.len(), OUTLINE_CORNERS);
        let bounds = |k: usize| o.iter().fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(q[k]), b.max(q[k])));
        let (x0, x1) = bounds(0);
        let (y0, y1) = bounds(1);
        // Centre at screen (22, 44), radii 20 and 40.
        for (got, want) in [(x0, 2.0), (x1, 42.0), (y0, 4.0), (y1, 84.0)] {
            assert!((got - want).abs() < 1e-3, "{got} {want}");
        }
        // A tiny brush is drawn half a pixel wide.
        let t = brush_outline(&xf, p(0.0, 0.0), 0.0);
        assert!((t[0][0] - (10.0 + 2.0)).abs() < 1e-3);
    }

    #[test]
    fn wheel_fractions_add_up_in_both_directions() {
        let mut rest = 0.0;
        assert_eq!(wheel_steps(&mut rest, 0.4, 1.0), 0);
        assert_eq!(wheel_steps(&mut rest, 0.7, 1.0), 1);
        assert_eq!(wheel_steps(&mut rest, -3.0, 1.0), -2);
        assert_eq!(wheel_steps(&mut rest, f32::NAN, 1.0), 0);
        assert!(rest.is_finite());
    }
}
