//! The measuring maths: lines, freehand paths, polygons, wand regions, and the cursor probe.

use crate::model::*;
use crate::slicedata::SliceData;
use crate::stats::Acc;
use crate::wand::wand_region;
use rvox_core::{Error, Result, Volume};
use rvox_proc::slice_dims;

type P = (f64, f64);

/// Intensity under the cursor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    /// Raw voxel value of the pixel containing the cursor.
    pub value: u32,
    /// 3-D position of the cursor point itself (not of the pixel centre).
    pub position: Position,
}

/// Value readout: `None` when `p` is NaN, outside the slice, or the slice index is invalid.
pub fn probe(volume: &Volume, slice: SliceRef, p: SlicePoint) -> Option<Probe> {
    if !p.u.is_finite() || !p.v.is_finite() {
        return None;
    }
    let data = SliceData::new(volume, slice).ok()?;
    let value = data.try_get(p.u.floor() as i64, p.v.floor() as i64)?;
    Some(Probe { value, position: VoxelFrame::from_volume(volume).position(slice, p) })
}

/// Measure a finished shape. See the crate docs for every definition. The returned
/// measurement has id 0; [`MeasureList::push`] assigns the real id.
pub fn measure(volume: &Volume, slice: SliceRef, draft: &Draft, opts: &MeasureOptions) -> Result<Measurement> {
    let data = SliceData::new(volume, slice)?;
    measure_with(volume, slice, &data, draft, opts)
}

/// Like [`measure`] on slice data you already hold (e.g. a [`crate::SliceBuf`] extraction).
pub fn measure_with(volume: &Volume, slice: SliceRef, data: &SliceData, draft: &Draft, opts: &MeasureOptions) -> Result<Measurement> {
    if slice_dims(volume, slice.axis) != (data.width, data.height) {
        return Err(Error::invalid("slice data does not match the volume slice"));
    }
    let frame = VoxelFrame::from_volume(volume);
    let ps = frame.pixel_size_um(slice.axis);
    match draft {
        Draft::Line { a, b } => line(&frame, slice, data, ps, *a, *b),
        Draft::Freehand { points } => freehand(&frame, slice, data, ps, points),
        Draft::Polygon { points } => polygon(&frame, slice, data, ps, points),
        Draft::Wand { seed } => wand(&frame, slice, data, ps, *seed, opts),
    }
}

fn clamp_pt(p: SlicePoint, w: u32, h: u32) -> Result<P> {
    if !p.u.is_finite() || !p.v.is_finite() {
        return Err(Error::invalid("shape contains a non-finite coordinate"));
    }
    Ok(((p.u as f64).clamp(0.0, w as f64), (p.v as f64).clamp(0.0, h as f64)))
}

fn sp(p: P) -> SlicePoint {
    SlicePoint::new(p.0 as f32, p.1 as f32)
}

fn blank(kind: Kind, slice: SliceRef, frame: &VoxelFrame, anchor: P) -> Measurement {
    Measurement {
        id: 0,
        label: String::new(),
        kind,
        slice,
        paths: Vec::new(),
        closed: false,
        length_um: None,
        area_um2: None,
        pixels: None,
        mean: None,
        sd: None,
        min: None,
        max: None,
        angle_deg: None,
        anchor: frame.position(slice, sp(anchor)),
        start: None,
        end: None,
    }
}

fn set_stats(m: &mut Measurement, acc: &Acc) {
    m.pixels = Some(acc.n);
    if let Some(s) = acc.finish() {
        m.mean = Some(s.mean);
        m.sd = Some(s.sd);
        m.min = Some(s.min);
        m.max = Some(s.max);
    }
}

fn phys_len(a: P, b: P, ps: (f64, f64)) -> f64 {
    ((b.0 - a.0) * ps.0).hypot((b.1 - a.1) * ps.1)
}

/// Nearest-neighbour samples from `a` to `b`: `ceil(length in pixels)` equal steps (so at
/// most one pixel per step), samples at both ends (the first only when `include_first`).
fn sample_segment(data: &SliceData, a: P, b: P, acc: &mut Acc, include_first: bool) {
    let n = ((b.0 - a.0).hypot(b.1 - a.1).ceil() as usize).max(1);
    let (w, h) = (data.width as usize, data.height as usize);
    for i in usize::from(!include_first)..=n {
        let t = i as f64 / n as f64;
        let px = (((a.0 + (b.0 - a.0) * t).floor().max(0.0)) as usize).min(w - 1);
        let py = (((a.1 + (b.1 - a.1) * t).floor().max(0.0)) as usize).min(h - 1);
        acc.add(data.get(px, py));
    }
}

fn line(frame: &VoxelFrame, slice: SliceRef, data: &SliceData, ps: (f64, f64), a: SlicePoint, b: SlicePoint) -> Result<Measurement> {
    let (a, b) = (clamp_pt(a, data.width, data.height)?, clamp_pt(b, data.width, data.height)?);
    let len = phys_len(a, b, ps);
    if len <= 0.0 {
        return Err(Error::invalid("zero-length line"));
    }
    let mid = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
    let mut m = blank(Kind::Line, slice, frame, mid);
    let mut acc = Acc::default();
    sample_segment(data, a, b, &mut acc, true);
    set_stats(&mut m, &acc);
    let mut ang = (-(b.1 - a.1) * ps.1).atan2((b.0 - a.0) * ps.0).to_degrees();
    if ang <= -180.0 {
        ang += 360.0;
    }
    m.angle_deg = Some(ang);
    m.length_um = Some(len);
    m.paths = vec![vec![sp(a), sp(b)]];
    m.start = Some(frame.position(slice, sp(a)));
    m.end = Some(frame.position(slice, sp(b)));
    Ok(m)
}

fn freehand(frame: &VoxelFrame, slice: SliceRef, data: &SliceData, ps: (f64, f64), points: &[SlicePoint]) -> Result<Measurement> {
    let mut pts: Vec<P> = Vec::with_capacity(points.len());
    for &p in points {
        let q = clamp_pt(p, data.width, data.height)?;
        if pts.last() != Some(&q) {
            pts.push(q);
        }
    }
    if pts.len() < 2 {
        return Err(Error::invalid("freehand path needs at least two distinct points"));
    }
    // Measure on the full-resolution path first; simplify only the stored copy.
    let mut total = 0.0;
    let mut acc = Acc::default();
    for (i, w) in pts.windows(2).enumerate() {
        total += phys_len(w[0], w[1], ps);
        sample_segment(data, w[0], w[1], &mut acc, i == 0);
    }
    // Anchor: point half-way along the (physical) path length.
    let half = total * 0.5;
    let mut run = 0.0;
    let mut anchor = pts[0];
    for w in pts.windows(2) {
        let l = phys_len(w[0], w[1], ps);
        if run + l >= half && l > 0.0 {
            let t = (half - run) / l;
            anchor = (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t);
            break;
        }
        run += l;
    }
    let mut m = blank(Kind::Freehand, slice, frame, anchor);
    set_stats(&mut m, &acc);
    m.length_um = Some(total);
    m.paths = vec![simplify(&pts)];
    m.start = Some(frame.position(slice, sp(pts[0])));
    m.end = Some(frame.position(slice, sp(pts[pts.len() - 1])));
    Ok(m)
}

/// Stored-path simplification: drop points closer than 0.25 px to the last kept point,
/// then Ramer-Douglas-Peucker with 0.1 px tolerance (distances in pixels). First and last
/// points are always kept.
fn simplify(pts: &[P]) -> Vec<SlicePoint> {
    let mut kept: Vec<P> = vec![pts[0]];
    for &p in &pts[1..] {
        let l = *kept.last().expect("non-empty");
        if (p.0 - l.0).hypot(p.1 - l.1) >= 0.25 {
            kept.push(p);
        }
    }
    let last = pts[pts.len() - 1];
    if *kept.last().expect("non-empty") != last {
        if kept.len() > 1 {
            *kept.last_mut().expect("non-empty") = last;
        } else {
            kept.push(last);
        }
    }
    let n = kept.len();
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    const TOL: f64 = 0.1;
    while let Some((i, j)) = stack.pop() {
        if j <= i + 1 {
            continue;
        }
        let (mut far, mut fd) = (i, 0.0);
        for k in i + 1..j {
            let d = seg_dist(kept[k], kept[i], kept[j]);
            if d > fd {
                fd = d;
                far = k;
            }
        }
        if fd > TOL {
            keep[far] = true;
            stack.push((i, far));
            stack.push((far, j));
        }
    }
    kept.iter().zip(&keep).filter(|(_, k)| **k).map(|(p, _)| sp(*p)).collect()
}

fn seg_dist(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

/// Scanline rasterisation, even-odd rule on pixel centres. Calls `f(y, x0, x1)` with the
/// half-open column run `x0..x1` of row `y` for every run of inside pixels.
pub(crate) fn raster_polygon(pts: &[P], w: usize, h: usize, mut f: impl FnMut(usize, usize, usize)) {
    let mut xs: Vec<(u32, f64)> = Vec::new();
    let n = pts.len();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (ymin, ymax) = (a.1.min(b.1), a.1.max(b.1));
        if ymin == ymax {
            continue;
        }
        let j0 = ((ymin - 0.5).ceil().max(0.0)) as usize;
        let j1 = (((ymax - 0.5).ceil()) as i64 - 1).min(h as i64 - 1);
        if j1 < 0 {
            continue;
        }
        for j in j0..=(j1 as usize) {
            let yc = j as f64 + 0.5;
            xs.push((j as u32, a.0 + (yc - a.1) * (b.0 - a.0) / (b.1 - a.1)));
        }
    }
    xs.sort_unstable_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
    let mut i = 0;
    while i < xs.len() {
        let row = xs[i].0;
        let mut j = i;
        while j < xs.len() && xs[j].0 == row {
            j += 1;
        }
        for pair in xs[i..j].as_chunks::<2>().0 {
            let x0 = ((pair[0].1 - 0.5).ceil().max(0.0)) as usize;
            let x1 = (((pair[1].1 - 0.5).ceil()).max(0.0) as usize).min(w);
            if x1 > x0 {
                f(row as usize, x0, x1);
            }
        }
        i = j;
    }
}

fn polygon(frame: &VoxelFrame, slice: SliceRef, data: &SliceData, ps: (f64, f64), points: &[SlicePoint]) -> Result<Measurement> {
    if points.len() < 3 {
        return Err(Error::invalid("polygon needs at least three points"));
    }
    let pts: Vec<P> = points.iter().map(|&p| clamp_pt(p, data.width, data.height)).collect::<Result<_>>()?;
    let n = pts.len();
    let (mut a2, mut cx, mut cy, mut perim) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let cr = p.0 * q.1 - q.0 * p.1;
        a2 += cr;
        cx += (p.0 + q.0) * cr;
        cy += (p.1 + q.1) * cr;
        perim += phys_len(p, q, ps);
    }
    let anchor = if a2.abs() > 1e-9 {
        (cx / (3.0 * a2), cy / (3.0 * a2))
    } else {
        (pts.iter().map(|p| p.0).sum::<f64>() / n as f64, pts.iter().map(|p| p.1).sum::<f64>() / n as f64)
    };
    let mut m = blank(Kind::Polygon, slice, frame, anchor);
    let mut acc = Acc::default();
    raster_polygon(&pts, data.width as usize, data.height as usize, |y, x0, x1| data.accumulate(y, x0, x1, &mut acc));
    set_stats(&mut m, &acc);
    m.area_um2 = Some(a2.abs() * 0.5 * ps.0 * ps.1);
    m.length_um = Some(perim);
    m.paths = vec![pts.iter().map(|&p| sp(p)).collect()];
    m.closed = true;
    Ok(m)
}

/// Most outline points kept for drawing one wand region.
pub const WAND_DISPLAY_VERTICES: usize = 20_000;

/// Outline of a wand region as stored for display. On noisy data a region can
/// have tens of thousands of speckle holes; drawing them all every frame would
/// stall the viewer, so only the longest loops are kept, up to
/// [`WAND_DISPLAY_VERTICES`] points (the longest loop is always kept). Area,
/// perimeter and statistics are computed from the full region, never from this.
fn display_contours(mut contours: Vec<Vec<SlicePoint>>) -> Vec<Vec<SlicePoint>> {
    let total: usize = contours.iter().map(Vec::len).sum();
    if total <= WAND_DISPLAY_VERTICES {
        return contours;
    }
    contours.sort_by_key(|c| std::cmp::Reverse(c.len()));
    let mut used = 0usize;
    let mut keep = 0usize;
    for c in &contours {
        if keep > 0 && used + c.len() > WAND_DISPLAY_VERTICES {
            break;
        }
        used += c.len();
        keep += 1;
    }
    contours.truncate(keep);
    contours
}

fn wand(frame: &VoxelFrame, slice: SliceRef, data: &SliceData, ps: (f64, f64), seed: SlicePoint, opts: &MeasureOptions) -> Result<Measurement> {
    let region = wand_region(data, seed, opts)?;
    let (cu, cv) = region.centroid();
    let mut m = blank(Kind::Wand, slice, frame, (cu, cv));
    let mut acc = Acc::default();
    for s in &region.spans {
        data.accumulate(s.y as usize, s.x0 as usize, s.x1 as usize + 1, &mut acc);
    }
    set_stats(&mut m, &acc);
    m.area_um2 = Some(region.pixels as f64 * ps.0 * ps.1);
    m.length_um = Some(region.perimeter_um(ps));
    m.paths = display_contours(region.contours);
    m.closed = true;
    Ok(m)
}
