//! Cut a crop region out of a volume, slice by slice.
//!
//! A [`CutPlan`] says how large the substack is and how its voxels are found: copied, or
//! resampled in the frame of the region. [`cut`] makes the slices with several threads and gives
//! each one to a writer once.

use rvox_core::crop::{Permutation, Solid};
use rvox_core::glam::DVec3;
use rvox_core::{CancelToken, CropRegion, CropShape, Dims, Error, Progress, Result, Roi, Volume};
use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Most threads that a cut uses.
pub const MAX_CUT_THREADS: usize = 8;
/// Most voxels along one edge of a substack.
const MAX_EDGE: f64 = 100_000.0;
/// A folder with one slice is not read as a scan.
const MIN_EDGE: f64 = 2.0;

/// Which voxels a substack has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CutVoxels {
    /// The axes of the substack are those of the region. A region that is turned (but not by
    /// right angles) is resampled.
    #[default]
    Turned,
    /// The smallest upright box around the region, always copied.
    Original,
}

#[derive(Clone, Debug)]
enum How {
    /// `first`: the lowest voxel of the box in the source; it can be outside of the volume.
    Copy { first: [i64; 3], order: Permutation },
    /// `corner`: the corner of voxel (0, 0, 0) of the substack in the frame of the region.
    Resample { corner: DVec3 },
}

/// How a region is cut out of a volume with the given size and voxel size.
#[derive(Clone, Debug)]
pub struct CutPlan {
    solid: Solid,
    /// Every voxel of the substack is in the region: no test is necessary.
    whole: bool,
    source: Dims,
    source_um: DVec3,
    dims: Dims,
    spacing_um: [f64; 3],
    how: How,
}

/// One finished slice.
#[derive(Clone, Copy, Debug)]
pub enum Pixels<'a> {
    U8(&'a [u8]),
    U16(&'a [u16]),
}

impl CutPlan {
    pub fn new(region: &CropRegion, source: Dims, source_um: [f64; 3], voxels: CutVoxels) -> Result<Self> {
        if !region.is_valid(0.0) || source.voxels() == 0 || !source_um.iter().all(|s| s.is_finite() && *s > 0.0) {
            return Err(Error::invalid("the region has a size or a position that cannot be used"));
        }
        let solid = region.solid();
        let is_box = region.shape == CropShape::Box;
        let um = DVec3::from(source_um);
        let (lo, hi) = solid.volume_bounds();
        let (lo, hi) = (lo / um, hi / um);
        let identity = Permutation { axes: [0, 1, 2], flip: [false; 3] };
        let (n, spacing_um, how, whole) = match (region.permutation(), voxels) {
            // The region lies along the axes of the volume: its edges go to voxel borders.
            (Some(p), _) => {
                let n = (hi - lo).round().max(DVec3::splat(MIN_EDGE));
                let first = ((lo + hi - n) * 0.5).round();
                let order = if voxels == CutVoxels::Original { identity } else { p };
                let along = |v: DVec3| DVec3::from(order.axes.map(|a| v[a]));
                (along(n), along(um).into(), How::Copy { first: [first.x as i64, first.y as i64, first.z as i64], order }, is_box)
            }
            // The voxels whose centre can be in the region.
            (None, CutVoxels::Original) => {
                let first = (lo - 0.5).ceil();
                let n = ((hi - 0.5).floor() + 1.0 - first).max(DVec3::splat(MIN_EDGE));
                (n, source_um, How::Copy { first: [first.x as i64, first.y as i64, first.z as i64], order: identity }, false)
            }
            (None, CutVoxels::Turned) => {
                let edge = um.min_element();
                let (lo, hi) = solid.frame_bounds();
                let n = ((hi - lo) / edge).round().max(DVec3::splat(MIN_EDGE));
                (n, [edge; 3], How::Resample { corner: (lo + hi - n * edge) * 0.5 }, is_box)
            }
        };
        if !n.is_finite() || n.max_element() > MAX_EDGE {
            return Err(Error::invalid("the region is too large"));
        }
        let plan = Self { solid, whole, source, source_um: um, dims: Dims::new(n.x as u32, n.y as u32, n.z as u32), spacing_um, how };
        if plan.source_box().is_none() {
            return Err(Error::invalid("the region is outside of the volume"));
        }
        Ok(plan)
    }

    /// Size of the substack in voxels.
    pub fn dims(&self) -> Dims {
        self.dims
    }
    /// Voxel size of the substack.
    pub fn spacing_um(&self) -> [f64; 3] {
        self.spacing_um
    }
    /// Voxels are copied, without interpolation.
    pub fn is_copy(&self) -> bool {
        matches!(self.how, How::Copy { .. })
    }
    /// For a copy with the axes of the volume: the source voxel at (0, 0, 0) of the substack. It
    /// can be outside of the volume.
    pub fn first_voxel(&self) -> Option<[i64; 3]> {
        match &self.how {
            How::Copy { first, order } if order.is_identity() => Some(*first),
            _ => None,
        }
    }

    /// The voxels of the source that the cut reads; `None` when there are none.
    pub fn source_box(&self) -> Option<Roi> {
        let (lo, hi) = match &self.how {
            How::Copy { first, order } => {
                let mut size = [0; 3];
                for i in 0..3 {
                    size[order.axes[i]] = i64::from(self.dims.as_array()[i]);
                }
                (*first, std::array::from_fn(|a| first[a] + size[a]))
            }
            How::Resample { corner } => {
                // The corners of the substack, and one more voxel for the interpolation.
                let far = *corner + DVec3::from(self.dims.as_array().map(f64::from)) * self.spacing_um[0];
                let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
                for i in 0..8 {
                    let q = DVec3::from([0, 1, 2].map(|a| if i >> a & 1 == 0 { corner[a] } else { far[a] }));
                    let p = self.solid.to_volume(q) / self.source_um;
                    (lo, hi) = (lo.min(p), hi.max(p));
                }
                let (lo, hi) = ((lo - 0.5).floor(), (hi - 0.5).floor() + 2.0);
                ([lo.x as i64, lo.y as i64, lo.z as i64], [hi.x as i64, hi.y as i64, hi.z as i64])
            }
        };
        Self::clamped(lo, hi, self.source)
    }

    fn clamped(lo: [i64; 3], hi: [i64; 3], dims: Dims) -> Option<Roi> {
        let d = dims.as_array();
        let at = |v: [i64; 3], a: usize| v[a].clamp(0, i64::from(d[a])) as u32;
        Roi { x0: at(lo, 0), y0: at(lo, 1), z0: at(lo, 2), x1: at(hi, 0), y1: at(hi, 1), z1: at(hi, 2) }.clamped(dims)
    }

    /// For a copy with the axes of the volume: the source voxels of some slices of the substack,
    /// `None` when these slices are outside of the volume. So a large box can be read in parts.
    pub fn source_box_of(&self, slices: Range<u32>) -> Option<Roi> {
        let all = self.source_box()?;
        let z = self.first_voxel()?[2];
        let at = |k: u32| (z + i64::from(k)).clamp(i64::from(all.z0), i64::from(all.z1)) as u32;
        Roi { z0: at(slices.start), z1: at(slices.end), ..all }.clamped(self.source)
    }

    /// Make slice `k` of the substack. `data`: the voxels of `window` of the source.
    fn slice<T: Voxel>(&self, data: &[T], window: Roi, k: u32, out: &mut [T], spans: &mut Vec<Range<usize>>) {
        let d = window.dims();
        let (lo, size) = ([window.x0, window.y0, window.z0].map(i64::from), d.as_array().map(i64::from));
        let stride = [1i64, i64::from(d.x), i64::from(d.x) * i64::from(d.y)];
        let nx = self.dims.x as usize;
        out.fill(T::default());
        for (j, row) in out.chunks_exact_mut(nx).enumerate() {
            let cell = [0i64, j as i64, i64::from(k)];
            match &self.how {
                How::Copy { first, order } => {
                    // Source voxel of the first voxel of the row, and its neighbour in the row.
                    let mut at = *first;
                    for i in 0..3 {
                        let n = i64::from(self.dims.as_array()[i]);
                        at[order.axes[i]] += if order.flip[i] { n - 1 - cell[i] } else { cell[i] };
                    }
                    let (a, sign) = (order.axes[0], if order.flip[0] { -1i64 } else { 1 });
                    let at = [0, 1, 2].map(|a| at[a] - lo[a]);
                    if (0..3).any(|b| b != a && !(0..size[b]).contains(&at[b])) {
                        continue;
                    }
                    // The part of the row that is in the window.
                    let (from, to) = if sign > 0 { (-at[a], size[a] - at[a]) } else { (at[a] - size[a] + 1, at[a] + 1) };
                    let present = from.clamp(0, nx as i64) as usize..to.clamp(0, nx as i64) as usize;
                    if self.whole {
                        spans.clear();
                        spans.push(0..nx);
                    } else {
                        let centre = DVec3::from([0, 1, 2].map(|b| (at[b] + lo[b]) as f64 + 0.5)) * self.source_um;
                        let mut step = DVec3::ZERO;
                        step[a] = sign as f64 * self.source_um[a];
                        self.solid.spans(centre, step, nx, spans);
                    }
                    let base: i64 = (0..3).map(|b| at[b] * stride[b]).sum();
                    for s in spans.iter() {
                        let s = s.start.max(present.start)..s.end.min(present.end);
                        if s.is_empty() {
                            continue;
                        }
                        let begin = base + s.start as i64 * sign * stride[a];
                        if a == 0 && sign > 0 {
                            let begin = begin as usize;
                            row[s.clone()].copy_from_slice(&data[begin..begin + s.len()]);
                        } else {
                            for (i, v) in row[s].iter_mut().enumerate() {
                                *v = data[(begin + i as i64 * sign * stride[a]) as usize];
                            }
                        }
                    }
                }
                How::Resample { corner } => {
                    let edge = self.spacing_um[0];
                    let start = self.solid.to_volume(*corner + DVec3::new(0.5, j as f64 + 0.5, f64::from(k) + 0.5) * edge);
                    let step = self.solid.to_volume(DVec3::X * edge) - self.solid.to_volume(DVec3::ZERO);
                    if self.whole {
                        spans.clear();
                        spans.push(0..nx);
                    } else {
                        self.solid.spans(start, step, nx, spans);
                    }
                    let (g, dg) = (start / self.source_um, step / self.source_um);
                    let source = DVec3::from(self.source.as_array().map(f64::from));
                    // The part of the row that is in the volume.
                    let (mut from, mut to) = (0.0f64, nx as f64 - 1.0);
                    for a in 0..3 {
                        if dg[a].abs() < 1e-12 {
                            if g[a] < 0.0 || g[a] > source[a] {
                                to = -1.0;
                            }
                        } else {
                            let (p, q) = (-g[a] / dg[a], (source[a] - g[a]) / dg[a]);
                            from = from.max(p.min(q));
                            to = to.min(p.max(q));
                        }
                    }
                    if from > to {
                        continue;
                    }
                    let present = from.ceil() as usize..to.floor() as usize + 1;
                    let last = self.source.as_array().map(|n| i64::from(n) - 1);
                    for s in spans.iter() {
                        for (i, out) in row.iter_mut().enumerate().take(s.end.min(present.end)).skip(s.start.max(present.start)) {
                            let f = g + dg * i as f64 - 0.5;
                            let cell = f.floor();
                            let w = (f - cell).as_vec3();
                            // The two neighbours along each axis; at the border twice the same.
                            let mut near = [0usize; 3];
                            let mut far = [0usize; 3];
                            for a in 0..3 {
                                let c = cell[a] as i64;
                                near[a] = ((c.clamp(0, last[a]) - lo[a]) * stride[a]) as usize;
                                far[a] = (((c + 1).clamp(0, last[a]) - lo[a]) * stride[a]) as usize;
                            }
                            let v = |x: usize, y: usize, z: usize| data[x + y + z].to_f32();
                            let line = |y: usize, z: usize| {
                                let p = v(near[0], y, z);
                                p + (v(far[0], y, z) - p) * w.x
                            };
                            let plane = |z: usize| {
                                let p = line(near[1], z);
                                p + (line(far[1], z) - p) * w.y
                            };
                            let p = plane(near[2]);
                            *out = T::from_f32(p + (plane(far[2]) - p) * w.z);
                        }
                    }
                }
            }
        }
    }
}

trait Voxel: Copy + Default + Send + Sync {
    fn to_f32(self) -> f32;
    /// Rounded to the nearest whole number.
    fn from_f32(v: f32) -> Self;
    fn pixels(slice: &[Self]) -> Pixels<'_>;
}
impl Voxel for u8 {
    fn to_f32(self) -> f32 {
        f32::from(self)
    }
    fn from_f32(v: f32) -> Self {
        (v + 0.5) as u8
    }
    fn pixels(slice: &[Self]) -> Pixels<'_> {
        Pixels::U8(slice)
    }
}
impl Voxel for u16 {
    fn to_f32(self) -> f32 {
        f32::from(self)
    }
    fn from_f32(v: f32) -> Self {
        (v + 0.5) as u16
    }
    fn pixels(slice: &[Self]) -> Pixels<'_> {
        Pixels::U16(slice)
    }
}

/// Writes one slice: its number in the substack and its voxels, row by row.
pub type SliceWriter<'a> = dyn Fn(u32, Pixels<'_>) -> Result<()> + Sync + 'a;

/// Make the slices `slices` of the substack and give each one to `write`, once, from several
/// threads (at most [`MAX_CUT_THREADS`]) in no fixed order. `part` holds the voxels `window` of the source: all that
/// [`CutPlan::source_box`] (or [`CutPlan::source_box_of`] for these slices) names. The progress
/// counts voxels of the substack.
pub fn cut(
    part: &Volume,
    window: Roi,
    plan: &CutPlan,
    slices: Range<u32>,
    cancel: &CancelToken,
    progress: &Progress,
    write: &SliceWriter<'_>,
) -> Result<()> {
    if part.dims() != window.dims() {
        return Err(Error::invalid("the voxels that were read do not have the size of the region"));
    }
    let slices = slices.start..slices.end.min(plan.dims.z);
    match (part.as_u8(), part.as_u16()) {
        (Some(data), _) => run(data, window, plan, slices, cancel, progress, write),
        (_, Some(data)) => run(data, window, plan, slices, cancel, progress, write),
        _ => Err(Error::other("the volume has no voxels")),
    }
}

fn run<T: Voxel>(
    data: &[T],
    window: Roi,
    plan: &CutPlan,
    slices: Range<u32>,
    cancel: &CancelToken,
    progress: &Progress,
    write: &SliceWriter<'_>,
) -> Result<()> {
    let (next, stop, failed) = (AtomicU32::new(slices.start), AtomicBool::new(false), Mutex::new(None));
    let work = || -> Result<()> {
        let mut out = vec![T::default(); plan.dims.slice_len()];
        let mut spans = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            cancel.check()?;
            let k = next.fetch_add(1, Ordering::Relaxed);
            if k >= slices.end {
                break;
            }
            plan.slice(data, window, k, &mut out, &mut spans);
            cancel.check()?;
            write(k, T::pixels(&out))?;
            progress.add(out.len() as u64);
        }
        Ok(())
    };
    let threads = MAX_CUT_THREADS.min(slices.len()).max(1);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    if let Err(e) = work() {
                        stop.store(true, Ordering::Relaxed);
                        failed.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert(e);
                    }
                })
            })
            .collect();
        for w in workers {
            if w.join().is_err() {
                stop.store(true, Ordering::Relaxed);
                failed.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert(Error::other("a thread of the cut stopped with an internal error"));
            }
        }
    });
    failed.into_inner().unwrap_or_else(|p| p.into_inner()).map_or(Ok(()), Err)
}

/// Cut a region out of a volume in memory and keep the substack in memory.
pub fn cut_volume(volume: &Volume, region: &CropRegion, voxels: CutVoxels, cancel: &CancelToken) -> Result<Volume> {
    let plan = CutPlan::new(region, volume.dims(), volume.spacing_um(), voxels)?;
    let d = plan.dims();
    let (small, large) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
    let write = |k: u32, p: Pixels<'_>| {
        let begin = k as usize * d.slice_len();
        let lock = || Error::other("a thread of the cut stopped");
        match p {
            Pixels::U8(s) => {
                let mut all = small.lock().map_err(|_| lock())?;
                all.resize(d.voxels(), 0u8);
                all[begin..begin + s.len()].copy_from_slice(s);
            }
            Pixels::U16(s) => {
                let mut all = large.lock().map_err(|_| lock())?;
                all.resize(d.voxels(), 0u16);
                all[begin..begin + s.len()].copy_from_slice(s);
            }
        }
        Ok(())
    };
    cut(volume, Roi::full(volume.dims()), &plan, 0..d.z, cancel, &Progress::default(), &write)?;
    let gone = |_| Error::other("a thread of the cut stopped");
    match volume.as_u8() {
        Some(_) => Volume::from_u8(d, plan.spacing_um(), small.into_inner().map_err(gone)?),
        None => Volume::from_u16(d, plan.spacing_um(), large.into_inner().map_err(|_| Error::other("a thread of the cut stopped"))?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Outline;

    const UM: f64 = 2.5;

    fn region(shape: CropShape, centre: [f64; 3], size: [f64; 3], angles_deg: [f64; 3]) -> CropRegion {
        CropRegion { name: "r".into(), shape, centre_um: centre.map(|v| v * UM), size_um: size.map(|v| v * UM), angles_deg }
    }
    /// A volume in which every voxel has another value (8 bit: nearly).
    fn volume(bits: u8) -> Volume {
        let d = Dims::new(23, 17, 13);
        if bits == 8 {
            Volume::from_u8(d, [UM; 3], (0..d.voxels()).map(|i| (i * 7 % 251) as u8 + 1).collect()).unwrap()
        } else {
            Volume::from_u16(d, [UM; 3], (0..d.voxels()).map(|i| i as u16 * 11 + 1).collect()).unwrap()
        }
    }
    fn cut_it(v: &Volume, r: &CropRegion, how: CutVoxels) -> Volume {
        cut_volume(v, r, how, &CancelToken::new()).unwrap()
    }
    fn at(v: &Volume, x: i64, y: i64, z: i64) -> u32 {
        let d = v.dims();
        let inside = (0..i64::from(d.x)).contains(&x) && (0..i64::from(d.y)).contains(&y) && (0..i64::from(d.z)).contains(&z);
        if inside { v.get(x as u32, y as u32, z as u32) } else { 0 }
    }
    fn each(d: Dims) -> impl Iterator<Item = (u32, u32, u32)> {
        (0..d.z).flat_map(move |z| (0..d.y).flat_map(move |y| (0..d.x).map(move |x| (x, y, z))))
    }

    #[test]
    fn a_box_without_a_turn_is_copied_bit_for_bit() {
        for bits in [8, 16] {
            let v = volume(bits);
            // Voxels 4..11, 3..8 and 2..12.
            let r = region(CropShape::Box, [7.5, 5.5, 7.0], [7.0, 5.0, 10.0], [0.0; 3]);
            for how in [CutVoxels::Turned, CutVoxels::Original] {
                let c = cut_it(&v, &r, how);
                let same = crate::crop(&v, Roi { x0: 4, y0: 3, z0: 2, x1: 11, y1: 8, z1: 12 }).unwrap();
                assert_eq!((c.dims(), c.spacing_um(), c.voxel_type()), (same.dims(), [UM; 3], v.voxel_type()));
                assert_eq!(c.as_bytes(), same.as_bytes());
            }
            let all = region(CropShape::Box, [11.5, 8.5, 6.5], [23.0, 17.0, 13.0], [0.0; 3]);
            assert_eq!(cut_it(&v, &all, CutVoxels::Turned).as_bytes(), v.as_bytes());
        }
    }

    #[test]
    fn edges_between_voxels_go_to_the_nearest_border() {
        let v = volume(16);
        let r = region(CropShape::Box, [7.4, 5.6, 6.9], [7.3, 4.8, 10.2], [0.0; 3]);
        let plan = CutPlan::new(&r, v.dims(), v.spacing_um(), CutVoxels::Turned).unwrap();
        assert_eq!((plan.dims(), plan.first_voxel()), (Dims::new(7, 5, 10), Some([4, 3, 2])));
        assert_eq!(plan.source_box(), Some(Roi { x0: 4, y0: 3, z0: 2, x1: 11, y1: 8, z1: 12 }));
        assert_eq!(plan.source_box_of(3..5), Some(Roi { x0: 4, y0: 3, z0: 5, x1: 11, y1: 8, z1: 7 }));
    }

    #[test]
    fn a_turn_by_90_degrees_gives_the_same_voxels_in_another_order() {
        for bits in [8, 16] {
            let v = volume(bits);
            let (centre, size) = ([8.0, 7.0, 6.0], [10.0, 6.0, 4.0]);
            // About Z: x of the region is y of the volume, y of the region is -x.
            let c = cut_it(&v, &region(CropShape::Box, centre, size, [0.0, 0.0, 90.0]), CutVoxels::Turned);
            assert_eq!(c.dims(), Dims::new(10, 6, 4));
            for (x, y, z) in each(c.dims()) {
                assert_eq!(c.get(x, y, z), v.get(8 + 2 - y, 7 - 5 + x, 4 + z));
            }
            // About X: y of the region is z of the volume, z of the region is -y.
            let c = cut_it(&v, &region(CropShape::Box, centre, size, [90.0, 0.0, 0.0]), CutVoxels::Turned);
            for (x, y, z) in each(c.dims()) {
                assert_eq!(c.get(x, y, z), v.get(3 + x, 8 - z, 3 + y));
            }
            // Edges that are not whole numbers of voxels: still a copy, never a mean.
            let r = region(CropShape::Box, [8.3, 7.1, 6.4], [9.0, 6.0, 5.0], [0.0, 90.0, 0.0]);
            let c = cut_it(&v, &r, CutVoxels::Turned);
            let mut found: Vec<u32> = each(c.dims()).map(|(x, y, z)| c.get(x, y, z)).collect();
            let up = cut_it(&v, &r, CutVoxels::Original);
            assert_eq!((c.dims(), up.dims()), (Dims::new(9, 6, 5), Dims::new(5, 6, 9)));
            let mut wanted: Vec<u32> = each(up.dims()).map(|(x, y, z)| up.get(x, y, z)).collect();
            found.sort();
            wanted.sort();
            assert_eq!(found, wanted);
        }
    }

    #[test]
    fn a_ramp_stays_a_ramp() {
        let d = Dims::new(40, 40, 40);
        // 100 x + 200 y + 300 z at the centre of a voxel, a straight line in every direction.
        let ramp = |p: DVec3| 100.0 * p.x + 200.0 * p.y + 300.0 * p.z;
        let v = Volume::from_u16(d, [UM; 3], each(d).map(|(x, y, z)| ramp(DVec3::new(x as f64, y as f64, z as f64)) as u16).collect()).unwrap();
        for angles in [[0.0, 0.0, 30.0], [12.5, -40.0, 100.0], [0.0, 0.0, 90.01]] {
            let r = region(CropShape::Box, [20.0, 20.3, 19.6], [15.0, 11.0, 8.0], angles);
            let c = cut_it(&v, &r, CutVoxels::Turned);
            assert_eq!(c.dims(), Dims::new(15, 11, 8));
            for (x, y, z) in each(c.dims()) {
                let q = DVec3::new(x as f64 + 0.5 - 7.5, y as f64 + 0.5 - 5.5, z as f64 + 0.5 - 4.0);
                let p = DVec3::new(20.0, 20.3, 19.6) + r.axes() * q - 0.5;
                assert!((f64::from(c.get(x, y, z)) - ramp(p)).abs() < 0.6, "{x} {y} {z}: {} {}", c.get(x, y, z), ramp(p));
            }
        }
        // 8 bit, one grey value per voxel along x.
        let v = Volume::from_u8(d, [UM; 3], each(d).map(|(x, _, _)| 10 + x as u8 * 4).collect()).unwrap();
        let r = region(CropShape::Box, [20.0, 20.0, 20.0], [10.0, 10.0, 10.0], [0.0, 0.0, 45.0]);
        let c = cut_it(&v, &r, CutVoxels::Turned);
        for (x, y, z) in each(c.dims()) {
            let p = 20.0 + ((x as f64 - 4.5) - (y as f64 - 4.5)) * 0.5f64.sqrt() - 0.5;
            assert!((f64::from(c.get(x, y, z)) - (10.0 + 4.0 * p)).abs() <= 0.51);
        }
    }

    #[test]
    fn voxels_outside_of_the_volume_are_0() {
        for bits in [8, 16] {
            let v = volume(bits);
            // Voxels -3..5, 12..20 and 6..16.
            let r = region(CropShape::Box, [1.0, 16.0, 11.0], [8.0, 8.0, 10.0], [0.0; 3]);
            for how in [CutVoxels::Turned, CutVoxels::Original] {
                let c = cut_it(&v, &r, how);
                for (x, y, z) in each(c.dims()) {
                    assert_eq!(c.get(x, y, z), at(&v, i64::from(x) - 3, i64::from(y) + 12, i64::from(z) + 6));
                }
            }
            // Turned: half of the region is outside.
            let r = region(CropShape::Box, [0.0, 8.0, 6.0], [10.0, 6.0, 6.0], [0.0, 0.0, 30.0]);
            let c = cut_it(&v, &r, CutVoxels::Turned);
            for (x, y, z) in each(c.dims()) {
                let p = DVec3::new(0.0, 8.0, 6.0) + r.axes() * DVec3::new(x as f64 - 4.5, y as f64 - 2.5, z as f64 - 2.5);
                assert_eq!(c.get(x, y, z) == 0, p.x < 0.0, "{p}");
            }
            // Turned the other way round, copied: 180 degrees about Z.
            let r = region(CropShape::Box, [1.0, 16.0, 11.0], [8.0, 8.0, 10.0], [0.0, 0.0, 180.0]);
            let c = cut_it(&v, &r, CutVoxels::Turned);
            for (x, y, z) in each(c.dims()) {
                assert_eq!(c.get(x, y, z), at(&v, 4 - i64::from(x), 19 - i64::from(y), i64::from(z) + 6));
            }
        }
        let gone = region(CropShape::Box, [-50.0, 5.0, 5.0], [8.0; 3], [0.0; 3]);
        assert!(cut_volume(&volume(8), &gone, CutVoxels::Turned, &CancelToken::new()).unwrap_err().to_string().contains("outside"));
    }

    #[test]
    fn voxels_outside_of_the_shape_are_0_and_the_others_are_copied() {
        let outline = Outline { points: vec![[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0]], eye: Some([1.0 * UM, 2.0 * UM, -30.0 * UM]) };
        for shape in [CropShape::Box, CropShape::Cylinder, CropShape::Freeform(outline)] {
            for angles in [[0.0; 3], [0.0, 90.0, 0.0], [25.0, 10.0, -35.0]] {
                let v = volume(16);
                let r = region(shape.clone(), [11.2, 8.1, 6.3], [12.0, 9.0, 8.0], angles);
                let s = r.solid();
                let plan = CutPlan::new(&r, v.dims(), v.spacing_um(), CutVoxels::Original).unwrap();
                let first = plan.first_voxel().unwrap();
                let c = cut_it(&v, &r, CutVoxels::Original);
                let snapped = shape == CropShape::Box && r.permutation().is_some();
                let mut kept = 0;
                for (x, y, z) in each(c.dims()) {
                    let p = [first[0] + i64::from(x), first[1] + i64::from(y), first[2] + i64::from(z)];
                    let inside = snapped || s.contains(DVec3::from(p.map(|a| (a as f64 + 0.5) * UM)));
                    assert_eq!(c.get(x, y, z), if inside { at(&v, p[0], p[1], p[2]) } else { 0 }, "{shape:?} {angles:?} {p:?}");
                    kept += u32::from(inside);
                }
                // No voxel of the region is missed: count them in the whole volume.
                let all = each(v.dims()).filter(|&(x, y, z)| s.contains((DVec3::new(x as f64, y as f64, z as f64) + 0.5) * UM)).count();
                assert!(snapped || kept as usize >= all && all > 100, "{kept} {all}");
            }
        }
        // Resampled: the corners of the box around a cylinder are 0.
        let d = Dims::new(40, 40, 40);
        let v = Volume::from_u8(d, [UM; 3], vec![200; d.voxels()]).unwrap();
        let c = cut_it(&v, &region(CropShape::Cylinder, [20.0; 3], [16.0, 16.0, 10.0], [0.0, 30.0, 10.0]), CutVoxels::Turned);
        assert_eq!(c.dims(), Dims::new(16, 16, 10));
        for (x, y, z) in each(c.dims()) {
            let r2 = (x as f64 - 7.5).powi(2) + (y as f64 - 7.5).powi(2);
            assert_eq!(c.get(x, y, z), if r2 <= 64.0 { 200 } else { 0 });
        }
    }

    #[test]
    fn a_part_of_the_source_is_enough() {
        // The plan names the voxels that it needs; the result is that of the whole volume.
        let v = volume(16);
        for (angles, how) in [([20.0, 30.0, 40.0], CutVoxels::Turned), ([20.0, 30.0, 40.0], CutVoxels::Original), ([0.0; 3], CutVoxels::Turned)] {
            let r = region(CropShape::Cylinder, [9.0, 7.0, 9.0], [7.0, 9.0, 11.0], angles);
            let plan = CutPlan::new(&r, v.dims(), v.spacing_um(), how).unwrap();
            let whole = cut_it(&v, &r, how);
            let cuts = if plan.first_voxel().is_some() { vec![0, 4, 5, plan.dims().z] } else { vec![0, plan.dims().z] };
            for s in cuts.windows(2).map(|w| w[0]..w[1]) {
                let window = if plan.first_voxel().is_some() { plan.source_box_of(s.clone()) } else { plan.source_box() };
                let Some(window) = window else { continue };
                let part = crate::crop(&v, window).unwrap();
                let seen = Mutex::new(0);
                cut(&part, window, &plan, s.clone(), &CancelToken::new(), &Progress::default(), &|k, p| {
                    let Pixels::U16(p) = p else { panic!() };
                    let n = plan.dims().slice_len();
                    assert_eq!(p, &whole.as_u16().unwrap()[k as usize * n..(k as usize + 1) * n]);
                    *seen.lock().unwrap() += 1;
                    Ok(())
                })
                .unwrap();
                assert_eq!(*seen.lock().unwrap(), s.len());
            }
        }
    }

    #[test]
    fn voxels_with_three_edge_lengths() {
        let d = Dims::new(20, 20, 20);
        let v = Volume::from_u16(d, [1.0, 2.0, 4.0], (0..d.voxels()).map(|i| i as u16).collect()).unwrap();
        let r = CropRegion { name: "r".into(), shape: CropShape::Box, centre_um: [10.0, 20.0, 40.0], size_um: [8.0, 8.0, 16.0], angles_deg: [0.0; 3] };
        let c = cut_it(&v, &r, CutVoxels::Turned);
        assert_eq!((c.dims(), c.spacing_um()), (Dims::new(8, 4, 4), [1.0, 2.0, 4.0]));
        assert_eq!(c.get(0, 0, 0), v.get(6, 8, 8));
        let c = cut_it(&v, &CropRegion { angles_deg: [90.0, 0.0, 0.0], size_um: [8.0, 16.0, 8.0], ..r.clone() }, CutVoxels::Turned);
        assert_eq!((c.dims(), c.spacing_um()), (Dims::new(8, 4, 4), [1.0, 4.0, 2.0]));
        // Resampled: the smallest edge on all axes.
        let c = cut_it(&v, &CropRegion { angles_deg: [30.0, 0.0, 0.0], ..r }, CutVoxels::Turned);
        assert_eq!((c.dims(), c.spacing_um()), (Dims::new(8, 8, 16), [1.0; 3]));
    }

    #[test]
    fn cancel_and_errors_stop_the_cut() {
        let v = volume(8);
        let r = region(CropShape::Box, [7.5, 5.5, 7.0], [7.0, 5.0, 10.0], [0.0; 3]);
        let plan = CutPlan::new(&r, v.dims(), v.spacing_um(), CutVoxels::Turned).unwrap();
        let cancel = CancelToken::new();
        let window = Roi::full(v.dims());
        let e = cut(&v, window, &plan, 0..10, &cancel, &Progress::default(), &|_, _| {
            cancel.cancel();
            Ok(())
        });
        assert!(matches!(e, Err(Error::Cancelled)));
        let e = cut(&v, window, &plan, 0..10, &CancelToken::new(), &Progress::default(), &|_, _| Err(Error::other("disk full")));
        assert!(e.unwrap_err().to_string().contains("disk full"));
        assert!(CutPlan::new(&CropRegion { size_um: [1e9; 3], ..r.clone() }, v.dims(), v.spacing_um(), CutVoxels::Turned).is_err());
        assert!(CutPlan::new(&CropRegion { size_um: [-1.0; 3], ..r }, v.dims(), v.spacing_um(), CutVoxels::Turned).is_err());
    }
}
