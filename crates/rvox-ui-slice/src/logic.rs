//! Pure geometry of the slice viewer: no egui types, all screen coordinates are widget-local
//! (relative to the top-left corner of the view rectangle).

use crate::format::format_length_um;
use rvox_measure::{Measurement, SlicePoint, SliceRef};

/// Slice -> screen transform with anisotropic pixels:
/// `screen = origin + (u * sx, v * sy)` with `sx = zoom * ax`, `sy = zoom * ay`.
/// `zoom` is screen pixels per slice pixel along the finer axis; `(ax, ay)` is the pixel aspect
/// (physical pixel size normalised so that the smaller one is 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xform {
    pub origin: [f32; 2],
    pub zoom: f32,
    pub ax: f32,
    pub ay: f32,
}

impl Xform {
    pub fn sx(&self) -> f32 {
        self.zoom * self.ax
    }
    pub fn sy(&self) -> f32 {
        self.zoom * self.ay
    }
    pub fn to_screen(&self, u: f32, v: f32) -> [f32; 2] {
        [self.origin[0] + u * self.sx(), self.origin[1] + v * self.sy()]
    }
    /// Inverse of [`Xform::to_screen`] (`[0, 0]` for a degenerate transform).
    pub fn to_slice(&self, x: f32, y: f32) -> [f32; 2] {
        let (sx, sy) = (self.sx(), self.sy());
        if !(sx > 0.0 && sy > 0.0) {
            return [0.0, 0.0];
        }
        [(x - self.origin[0]) / sx, (y - self.origin[1]) / sy]
    }
    pub fn point_to_screen(&self, p: SlicePoint) -> [f32; 2] {
        self.to_screen(p.u, p.v)
    }
    /// Screen size of an `img` sized image.
    pub fn image_size(&self, img: [u32; 2]) -> [f32; 2] {
        [img[0] as f32 * self.sx(), img[1] as f32 * self.sy()]
    }
}

/// Normalised pixel aspect `(ax, ay)` from the physical pixel size (1, 1 when unusable).
pub fn pixel_aspect(pw: f64, ph: f64) -> (f32, f32) {
    if !(pw.is_finite() && ph.is_finite() && pw > 0.0 && ph > 0.0) {
        return (1.0, 1.0);
    }
    let m = pw.min(ph);
    ((pw / m) as f32, (ph / m) as f32)
}

/// Fit the whole image into a view of `view` pixels, centred, with `margin` around it.
pub fn fit_xform(view: [f32; 2], img: [u32; 2], aspect: (f32, f32), margin: f32) -> Xform {
    let (ax, ay) = aspect;
    let w = img[0].max(1) as f32 * ax;
    let h = img[1].max(1) as f32 * ay;
    let avail = [(view[0] - 2.0 * margin).max(1.0), (view[1] - 2.0 * margin).max(1.0)];
    let mut zoom = (avail[0] / w).min(avail[1] / h);
    if !(zoom.is_finite() && zoom > 0.0) {
        zoom = 1.0;
    }
    Xform { origin: [(view[0] - w * zoom) * 0.5, (view[1] - h * zoom) * 0.5], zoom, ax, ay }
}

/// Allowed zoom range for a given fit zoom.
pub fn zoom_limits(fit_zoom: f32) -> (f32, f32) {
    let fit = if fit_zoom.is_finite() && fit_zoom > 0.0 { fit_zoom } else { 1.0 };
    (fit * 0.25, (fit * 8.0).max(64.0))
}

/// Multiply the zoom by `factor` keeping the slice point under `cursor` fixed.
pub fn zoom_about(x: Xform, factor: f32, cursor: [f32; 2], limits: (f32, f32)) -> Xform {
    if !(factor.is_finite() && factor > 0.0) || x.zoom.is_nan() || x.zoom <= 0.0 {
        return x;
    }
    let z = (x.zoom * factor).clamp(limits.0.min(limits.1), limits.1.max(limits.0));
    let k = z / x.zoom;
    Xform { origin: [cursor[0] - (cursor[0] - x.origin[0]) * k, cursor[1] - (cursor[1] - x.origin[1]) * k], zoom: z, ..x }
}

/// Keep at least `keep` screen pixels (or the whole image if smaller) of the image inside the view.
pub fn clamp_pan(mut x: Xform, view: [f32; 2], img: [u32; 2], keep: f32) -> Xform {
    let size = x.image_size(img);
    for k in 0..2 {
        let keep_k = keep.min(size[k]).min(view[k]).max(0.0);
        let lo = keep_k - size[k]; // image's far edge must stay >= keep
        let hi = view[k] - keep_k; // image's near edge must stay <= view - keep
        if lo <= hi {
            x.origin[k] = x.origin[k].clamp(lo, hi);
        }
    }
    x
}

pub fn dist_point_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (qx, qy) = (a[0] + t * dx, a[1] + t * dy);
    ((p[0] - qx).powi(2) + (p[1] - qy).powi(2)).sqrt()
}

/// Distance from `p` to a polyline (`closed`: also the segment from last back to first).
pub fn dist_point_polyline(p: [f32; 2], pts: &[[f32; 2]], closed: bool) -> f32 {
    match pts.len() {
        0 => f32::INFINITY,
        1 => ((p[0] - pts[0][0]).powi(2) + (p[1] - pts[0][1]).powi(2)).sqrt(),
        n => {
            let mut best = f32::INFINITY;
            for i in 0..n - 1 {
                best = best.min(dist_point_segment(p, pts[i], pts[i + 1]));
            }
            if closed {
                best = best.min(dist_point_segment(p, pts[n - 1], pts[0]));
            }
            best
        }
    }
}

/// Even-odd point-in-polygon test.
pub fn point_in_polygon(p: [f32; 2], pts: &[[f32; 2]]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (pts[i], pts[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Id of the measurement on `slice` closest to the screen point `p` within `tol` pixels.
/// An outline within `tol` beats a click inside a closed shape; ties go to the newer one.
pub fn hit_test<'a>(items: impl Iterator<Item = &'a Measurement>, slice: SliceRef, xf: &Xform, p: [f32; 2], tol: f32) -> Option<u32> {
    let mut best: Option<(f32, u32)> = None;
    for m in items.filter(|m| m.slice == slice) {
        let mut score = f32::INFINITY;
        for path in &m.paths {
            let pts: Vec<[f32; 2]> = path.iter().map(|q| xf.point_to_screen(*q)).collect();
            let d = dist_point_polyline(p, &pts, m.closed);
            if d <= tol {
                score = score.min(d);
            } else if m.closed && point_in_polygon(p, &pts) {
                score = score.min(tol);
            }
        }
        if score.is_finite() && best.is_none_or(|(b, _)| score <= b) {
            best = Some((score, m.id));
        }
    }
    best.map(|(_, id)| id)
}

/// True when a click at `p` should close a polygon that has `corners` corners starting at `first`.
pub fn should_close_polygon(corners: usize, first: [f32; 2], p: [f32; 2], tol: f32) -> bool {
    corners >= 3 && ((p[0] - first[0]).powi(2) + (p[1] - first[1]).powi(2)).sqrt() <= tol
}

/// True when the two screen points are at least `min` apart.
pub fn far_enough(a: [f32; 2], b: [f32; 2], min: f32) -> bool {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt() >= min
}

/// Physical length of a slice-coordinate path in micrometres.
pub fn path_length_um(pts: &[SlicePoint], pw: f64, ph: f64, closed: bool) -> f64 {
    let seg = |a: SlicePoint, b: SlicePoint| {
        let du = (b.u - a.u) as f64 * pw;
        let dv = (b.v - a.v) as f64 * ph;
        (du * du + dv * dv).sqrt()
    };
    let mut l: f64 = pts.windows(2).map(|w| seg(w[0], w[1])).sum();
    if closed && pts.len() > 2 {
        l += seg(pts[pts.len() - 1], pts[0]);
    }
    if l.is_finite() { l } else { 0.0 }
}

/// Clamp a slice point to the image.
pub fn clamp_point(p: [f32; 2], img: [u32; 2]) -> SlicePoint {
    let c = |v: f32, max: u32| if v.is_finite() { v.clamp(0.0, max as f32) } else { 0.0 };
    SlicePoint::new(c(p[0], img[0]), c(p[1], img[1]))
}

/// Scale bar: a 1-2-5 x 10^n length (micrometres) of about `target_px` screen pixels, and its label.
pub fn scale_bar(um_per_px: f64, target_px: f64) -> Option<(f64, String)> {
    if !(um_per_px.is_finite() && um_per_px > 0.0 && target_px.is_finite() && target_px > 0.0) {
        return None;
    }
    let target = target_px * um_per_px;
    let exp = target.log10().floor();
    let base = 10f64.powf(exp);
    let m = target / base;
    let nice = if m >= 5.0 {
        5.0
    } else if m >= 2.0 {
        2.0
    } else {
        1.0
    };
    let len = nice * base;
    Some((len, format_length_um(len)))
}

/// The line segments (widget-local screen coordinates) of a linked crosshair.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CrossSegments {
    /// Pieces of the vertical line (at slice coordinate `u`).
    pub vertical: Vec<[[f32; 2]; 2]>,
    /// Pieces of the horizontal line (at slice coordinate `v`).
    pub horizontal: Vec<[[f32; 2]; 2]>,
}

/// Crosshair lines through slice point `(u, v)`, clipped to the image, each split in two with a
/// `gap` (screen pixels, each side) around the intersection so the pixels there stay visible.
/// A line whose coordinate is NaN or outside the image is left out; when only one line remains
/// it is drawn whole.
pub fn crosshair_segments(xf: &Xform, img: [u32; 2], u: f32, v: f32, gap: f32) -> CrossSegments {
    let mut out = CrossSegments::default();
    let size = xf.image_size(img);
    if !(size[0].is_finite() && size[1].is_finite() && xf.origin[0].is_finite() && xf.origin[1].is_finite()) {
        return out;
    }
    let (x0, y0) = (xf.origin[0], xf.origin[1]);
    let (x1, y1) = (x0 + size[0], y0 + size[1]);
    let u_ok = u.is_finite() && u >= 0.0 && u <= img[0] as f32;
    let v_ok = v.is_finite() && v >= 0.0 && v <= img[1] as f32;
    let gap = if gap.is_finite() { gap.max(0.0) } else { 0.0 };
    let (cx, cy) = (xf.to_screen(u, 0.0)[0], xf.to_screen(0.0, v)[1]);
    let split = |a: f32, b: f32, mid: Option<f32>, make: &dyn Fn(f32, f32) -> [[f32; 2]; 2], list: &mut Vec<[[f32; 2]; 2]>| match mid {
        Some(m) => {
            if m - gap > a {
                list.push(make(a, m - gap));
            }
            if b > m + gap {
                list.push(make(m + gap, b));
            }
        }
        None => list.push(make(a, b)),
    };
    if u_ok {
        split(y0, y1, v_ok.then_some(cy), &|a, b| [[cx, a], [cx, b]], &mut out.vertical);
    }
    if v_ok {
        split(x0, x1, u_ok.then_some(cx), &|a, b| [[a, cy], [b, cy]], &mut out.horizontal);
    }
    out
}

/// Where to put the id label of a measurement.
pub fn label_anchor(m: &Measurement) -> Option<SlicePoint> {
    let path = m.paths.iter().max_by_key(|p| p.len())?;
    if path.is_empty() {
        return None;
    }
    if m.closed {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in path {
            x0 = x0.min(p.u);
            y0 = y0.min(p.v);
            x1 = x1.max(p.u);
            y1 = y1.max(p.v);
        }
        Some(SlicePoint::new((x0 + x1) * 0.5, (y0 + y1) * 0.5))
    } else if path.len() == 2 {
        Some(SlicePoint::new((path[0].u + path[1].u) * 0.5, (path[0].v + path[1].v) * 0.5))
    } else {
        Some(path[path.len() / 2])
    }
}

/// Text drawn next to a measurement on the slice: its id, plus its label when it has one
/// (long labels are shortened so they do not cover the image).
pub fn overlay_text(id: u32, label: &str) -> String {
    const MAX: usize = 28;
    let label = label.trim();
    if label.is_empty() {
        return id.to_string();
    }
    if label.chars().count() > MAX {
        let short: String = label.chars().take(MAX - 1).collect();
        format!("{id}  {}\u{2026}", short.trim_end())
    } else {
        format!("{id}  {label}")
    }
}

/// Corner tag of the slice image. Slices are numbered from 0 like the slice files, so the
/// tag shows the current index and the LAST index (`count - 1`): "XY  slice 64 / 127".
/// The same numbering is used by the slice slider in the application.
pub fn slice_tag(plane: &str, index: u32, count: u32) -> String {
    let last = count.saturating_sub(1).max(index);
    format!("{plane}  slice {index} / {last}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crosshair_lines_have_a_gap_and_are_clipped() {
        let x = Xform { origin: [10.0, 20.0], zoom: 2.0, ax: 1.0, ay: 1.0 };
        let img = [100, 50]; // screen rect x 10..210, y 20..120
        let c = crosshair_segments(&x, img, 30.5, 10.5, 7.0); // screen (71, 41)
        assert_eq!(c.vertical, vec![[[71.0, 20.0], [71.0, 34.0]], [[71.0, 48.0], [71.0, 120.0]]]);
        assert_eq!(c.horizontal, vec![[[10.0, 41.0], [64.0, 41.0]], [[78.0, 41.0], [210.0, 41.0]]]);
        // Lines never leave the image and the gap never overlaps them.
        for s in c.vertical.iter().chain(c.horizontal.iter()) {
            for p in s {
                assert!(p[0] >= 10.0 && p[0] <= 210.0 && p[1] >= 20.0 && p[1] <= 120.0);
            }
        }
        // On the edge: the short piece vanishes instead of going backwards.
        let e = crosshair_segments(&x, img, 0.0, 0.0, 7.0);
        assert_eq!(e.vertical, vec![[[10.0, 27.0], [10.0, 120.0]]]);
        assert_eq!(e.horizontal, vec![[[17.0, 20.0], [210.0, 20.0]]]);
        // Outside or NaN: that line is missing, the other one is whole (no gap).
        let o = crosshair_segments(&x, img, 500.0, 10.5, 7.0);
        assert!(o.vertical.is_empty());
        assert_eq!(o.horizontal, vec![[[10.0, 41.0], [210.0, 41.0]]]);
        let n = crosshair_segments(&x, img, f32::NAN, f32::NAN, 7.0);
        assert!(n.vertical.is_empty() && n.horizontal.is_empty());
        let d = crosshair_segments(&Xform { origin: [f32::NAN, 0.0], ..x }, img, 1.0, 1.0, 7.0);
        assert_eq!(d, CrossSegments::default());
        // Zero gap gives two touching pieces; a huge gap only removes pieces.
        assert_eq!(crosshair_segments(&x, img, 30.5, 10.5, 0.0).vertical.len(), 2);
        assert!(crosshair_segments(&x, img, 30.5, 10.5, 1e6).vertical.is_empty());
    }

    #[test]
    fn overlay_text_and_slice_tag() {
        assert_eq!(overlay_text(4, ""), "4");
        assert_eq!(overlay_text(4, "  femur width "), "4  femur width");
        let long = overlay_text(12, &"x".repeat(80));
        assert!(long.starts_with("12  xxx") && long.ends_with('\u{2026}') && long.chars().count() <= 33, "{long}");
        assert_eq!(slice_tag("XY", 64, 128), "XY  slice 64 / 127");
        assert_eq!(slice_tag("XZ", 0, 1), "XZ  slice 0 / 0");
        assert_eq!(slice_tag("YZ", 5, 0), "YZ  slice 5 / 5");
    }
    use rvox_measure::{Kind, MeasureList, VoxelFrame};
    use rvox_proc::Axis;

    fn xf() -> Xform {
        let a = pixel_aspect(2.0, 5.0);
        Xform { origin: [13.0, -7.0], zoom: 3.0, ax: a.0, ay: a.1 }
    }

    #[test]
    fn aspect_is_normalised() {
        assert_eq!(pixel_aspect(2.0, 5.0), (1.0, 2.5));
        assert_eq!(pixel_aspect(0.0, 5.0), (1.0, 1.0));
        assert_eq!(pixel_aspect(f64::NAN, 1.0), (1.0, 1.0));
    }

    #[test]
    fn transform_round_trip_with_anisotropic_pixels() {
        let x = xf();
        assert!((x.sy() / x.sx() - 2.5).abs() < 1e-6);
        for (u, v) in [(0.0, 0.0), (10.5, 3.25), (-4.0, 99.0)] {
            let s = x.to_screen(u, v);
            let b = x.to_slice(s[0], s[1]);
            assert!((b[0] - u).abs() < 1e-4 && (b[1] - v).abs() < 1e-4);
        }
        let d = Xform { zoom: 0.0, ..x };
        assert_eq!(d.to_slice(5.0, 5.0), [0.0, 0.0]);
    }

    #[test]
    fn fit_centres_and_respects_aspect() {
        let f = fit_xform([400.0, 300.0], [100, 100], (1.0, 1.0), 10.0);
        assert!((f.zoom - 2.8).abs() < 1e-5);
        assert!((f.origin[0] - 60.0).abs() < 1e-3 && (f.origin[1] - 10.0).abs() < 1e-3);
        // Pixels twice as tall: the image is 100 x 200 physical, so the height limits.
        let g = fit_xform([400.0, 300.0], [100, 100], (1.0, 2.0), 0.0);
        assert!((g.zoom - 1.5).abs() < 1e-5 && (g.image_size([100, 100])[1] - 300.0).abs() < 1e-3);
        // Degenerate inputs never panic or produce NaN.
        for f in [fit_xform([0.0, 0.0], [0, 0], (1.0, 1.0), 5.0), fit_xform([f32::NAN, 10.0], [4, 4], (1.0, 1.0), 0.0)] {
            assert!(f.zoom.is_finite() && f.zoom > 0.0 || f.zoom == 1.0);
        }
    }

    #[test]
    fn zoom_keeps_cursor_point_fixed_and_clamps() {
        let x = xf();
        let c = [120.0, 80.0];
        let before = x.to_slice(c[0], c[1]);
        let z = zoom_about(x, 1.7, c, (0.1, 100.0));
        let after = z.to_slice(c[0], c[1]);
        assert!((before[0] - after[0]).abs() < 1e-3 && (before[1] - after[1]).abs() < 1e-3);
        assert!((z.zoom - 5.1).abs() < 1e-4);
        assert_eq!(zoom_about(x, 1000.0, c, (0.1, 10.0)).zoom, 10.0);
        assert_eq!(zoom_about(x, 0.0001, c, (1.0, 10.0)).zoom, 1.0);
        assert_eq!(zoom_about(x, f32::NAN, c, (1.0, 10.0)), x);
    }

    #[test]
    fn pan_clamp_keeps_part_of_the_image_visible() {
        let x = Xform { origin: [-5000.0, 9000.0], zoom: 1.0, ax: 1.0, ay: 1.0 };
        let c = clamp_pan(x, [400.0, 300.0], [200, 200], 50.0);
        assert_eq!(c.origin, [-150.0, 250.0]);
        // Image smaller than `keep` stays fully inside.
        let s = clamp_pan(Xform { origin: [-100.0, 0.0], zoom: 1.0, ax: 1.0, ay: 1.0 }, [400.0, 300.0], [10, 10], 50.0);
        assert_eq!(s.origin[0], 0.0);
        // Already fine: untouched.
        let ok = Xform { origin: [20.0, 30.0], zoom: 1.0, ax: 1.0, ay: 1.0 };
        assert_eq!(clamp_pan(ok, [400.0, 300.0], [200, 200], 50.0), ok);
    }

    #[test]
    fn point_to_segment_and_polyline_distance() {
        assert_eq!(dist_point_segment([5.0, 3.0], [0.0, 0.0], [10.0, 0.0]), 3.0);
        assert_eq!(dist_point_segment([-4.0, 3.0], [0.0, 0.0], [10.0, 0.0]), 5.0);
        assert_eq!(dist_point_segment([1.0, 1.0], [2.0, 2.0], [2.0, 2.0]), 2f32.sqrt());
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!(dist_point_polyline([0.0, 5.0], &sq, true), 0.0);
        assert_eq!(dist_point_polyline([0.0, 5.0], &sq, false), 5.0);
        assert!(dist_point_polyline([0.0, 0.0], &[], false).is_infinite());
        assert!(point_in_polygon([5.0, 5.0], &sq) && !point_in_polygon([15.0, 5.0], &sq));
        assert!(!point_in_polygon([5.0, 5.0], &sq[..2]));
    }

    fn meas(kind: Kind, closed: bool, paths: Vec<Vec<SlicePoint>>, slice: SliceRef) -> Measurement {
        let f = VoxelFrame { spacing_um: [1.0; 3], decimation: 1, roi_origin: [0; 3] };
        Measurement {
            id: 0,
            label: String::new(),
            kind,
            slice,
            paths,
            closed,
            length_um: None,
            area_um2: None,
            pixels: None,
            mean: None,
            sd: None,
            min: None,
            max: None,
            angle_deg: None,
            anchor: f.position(slice, SlicePoint::new(0.5, 0.5)),
            start: None,
            end: None,
        }
    }

    #[test]
    fn hit_testing_picks_outline_then_interior_and_ignores_other_slices() {
        let s = SliceRef { axis: Axis::Z, index: 3 };
        let other = SliceRef { axis: Axis::Z, index: 4 };
        let p = |u, v| SlicePoint::new(u, v);
        let mut l = MeasureList::new();
        let line = l.push(meas(Kind::Line, false, vec![vec![p(0.0, 0.0), p(10.0, 0.0)]], s));
        let poly = l.push(meas(Kind::Polygon, true, vec![vec![p(0.0, 5.0), p(20.0, 5.0), p(20.0, 20.0), p(0.0, 20.0)]], s));
        let _far = l.push(meas(Kind::Line, false, vec![vec![p(0.0, 0.0), p(10.0, 0.0)]], other));
        let x = Xform { origin: [0.0, 0.0], zoom: 1.0, ax: 1.0, ay: 1.0 };
        assert_eq!(hit_test(l.items.iter(), s, &x, [5.0, 1.0], 4.0), Some(line));
        assert_eq!(hit_test(l.items.iter(), s, &x, [10.0, 12.0], 4.0), Some(poly)); // inside
        assert_eq!(hit_test(l.items.iter(), s, &x, [50.0, 50.0], 4.0), None);
        assert_eq!(hit_test(l.items.iter(), other, &x, [5.0, 1.0], 4.0), Some(3));
    }

    #[test]
    fn polygon_closing_rule() {
        assert!(should_close_polygon(3, [10.0, 10.0], [13.0, 14.0], 6.0));
        assert!(!should_close_polygon(2, [10.0, 10.0], [10.0, 10.0], 6.0));
        assert!(!should_close_polygon(5, [10.0, 10.0], [30.0, 10.0], 6.0));
        assert!(far_enough([0.0, 0.0], [3.0, 4.0], 5.0) && !far_enough([0.0, 0.0], [1.0, 1.0], 2.0));
    }

    #[test]
    fn physical_path_length() {
        let pts = [SlicePoint::new(0.0, 0.0), SlicePoint::new(3.0, 0.0), SlicePoint::new(3.0, 4.0)];
        assert!((path_length_um(&pts, 1.0, 1.0, false) - 7.0).abs() < 1e-9);
        assert!((path_length_um(&pts, 1.0, 1.0, true) - 12.0).abs() < 1e-9);
        assert!((path_length_um(&pts[..2], 2.0, 9.0, false) - 6.0).abs() < 1e-9);
        assert_eq!(path_length_um(&[], 1.0, 1.0, true), 0.0);
    }

    #[test]
    fn scale_bar_numbers() {
        // 0.5 um/px, 100 px target -> 50 um target -> 50 um.
        let (l, t) = scale_bar(0.5, 100.0).unwrap();
        assert_eq!((l, t.as_str()), (50.0, "50 \u{b5}m"));
        assert_eq!(scale_bar(1.0, 130.0).unwrap().0, 100.0);
        assert_eq!(scale_bar(1.0, 250.0).unwrap().0, 200.0);
        assert_eq!(scale_bar(1.0, 900.0).unwrap().0, 500.0);
        assert_eq!(scale_bar(0.001, 100.0).unwrap().1, "100 nm");
        assert_eq!(scale_bar(10.0, 100.0).unwrap().1, "1 mm");
        assert!(scale_bar(0.0, 100.0).is_none() && scale_bar(f64::NAN, 1.0).is_none());
    }

    #[test]
    fn clamp_point_stays_inside() {
        assert_eq!(clamp_point([-5.0, 500.0], [100, 50]), SlicePoint::new(0.0, 50.0));
        assert_eq!(clamp_point([f32::NAN, 3.0], [10, 10]), SlicePoint::new(0.0, 3.0));
    }

    #[test]
    fn label_anchor_cases() {
        let s = SliceRef { axis: Axis::Z, index: 0 };
        let p = |u, v| SlicePoint::new(u, v);
        let line = meas(Kind::Line, false, vec![vec![p(0.0, 0.0), p(10.0, 4.0)]], s);
        assert_eq!(label_anchor(&line), Some(p(5.0, 2.0)));
        let poly = meas(Kind::Polygon, true, vec![vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 6.0)]], s);
        assert_eq!(label_anchor(&poly), Some(p(5.0, 3.0)));
        assert_eq!(label_anchor(&meas(Kind::Wand, true, vec![], s)), None);
    }
}
