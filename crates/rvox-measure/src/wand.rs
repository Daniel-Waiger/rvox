//! Magic-wand region growing and contour tracing along pixel edges.

use crate::model::{MeasureOptions, SlicePoint, SliceRef};
use crate::slicedata::SliceData;
use crate::smooth::{MAX_WAND_SMOOTH, smooth_slice};
use rvox_core::{Error, Result, Volume};

/// Bit mask of selected pixels, row-major with 64-bit words per row.
#[derive(Clone, Debug)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    stride: usize,
    words: Vec<u64>,
}

impl Mask {
    fn new(width: u32, height: u32) -> Self {
        let stride = (width as usize).div_ceil(64);
        Self { width, height, stride, words: vec![0; stride * height as usize] }
    }
    /// True when pixel `(i, j)` is selected (false outside the slice).
    #[inline]
    pub fn get(&self, i: u32, j: u32) -> bool {
        if i >= self.width || j >= self.height {
            return false;
        }
        self.words[j as usize * self.stride + (i as usize >> 6)] >> (i & 63) & 1 == 1
    }
    fn row(&self, j: usize) -> &[u64] {
        &self.words[j * self.stride..(j + 1) * self.stride]
    }
    fn set_run(&mut self, y: usize, x0: usize, x1: usize) {
        // inclusive range
        let base = y * self.stride;
        let (w0, w1) = (x0 >> 6, x1 >> 6);
        for w in w0..=w1 {
            let lo = if w == w0 { x0 & 63 } else { 0 };
            let hi = if w == w1 { x1 & 63 } else { 63 };
            let bits = (u64::MAX >> (63 - (hi - lo))) << lo;
            self.words[base + w] |= bits;
        }
    }
}

/// A horizontal run of selected pixels: row `y`, columns `x0..=x1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub y: u32,
    pub x0: u32,
    pub x1: u32,
}

/// A grown magic-wand region (no intensity statistics).
#[derive(Clone, Debug)]
pub struct WandRegion {
    pub mask: Mask,
    /// Selected pixels as horizontal runs.
    pub spans: Vec<Span>,
    /// Number of selected pixels.
    pub pixels: u64,
    /// Seed pixel `(i, j)` and the value every pixel was compared with: the raw value of
    /// the seed pixel, or its smoothed value when `wand_smooth > 0`.
    pub seed_pixel: (u32, u32),
    pub seed_value: u32,
    /// Boundary loops running along pixel edges (slice coordinates, collinear points
    /// merged). Outer boundaries run clockwise on screen, hole boundaries counter-clockwise.
    pub contours: Vec<Vec<SlicePoint>>,
    /// Number of unit boundary edges running along `u` (horizontal) and along `v` (vertical).
    pub horizontal_edges: u64,
    pub vertical_edges: u64,
}

impl WandRegion {
    /// Total boundary length in micrometres: every unit edge between a selected pixel and
    /// a non-selected pixel (or the slice border) counted once, horizontal edges `pu` long,
    /// vertical edges `pv` long.
    pub fn perimeter_um(&self, pixel_size_um: (f64, f64)) -> f64 {
        self.horizontal_edges as f64 * pixel_size_um.0 + self.vertical_edges as f64 * pixel_size_um.1
    }
    /// Centroid of the region in slice coordinates (pixel centres averaged).
    pub fn centroid(&self) -> (f64, f64) {
        let (mut su, mut sv) = (0.0f64, 0.0f64);
        for s in &self.spans {
            let c = (s.x1 - s.x0 + 1) as f64;
            su += (s.x0 as f64 + s.x1 as f64 + 1.0) * 0.5 * c;
            sv += (s.y as f64 + 0.5) * c;
        }
        let n = self.pixels.max(1) as f64;
        (su / n, sv / n)
    }
}

/// Grow a region from `seed` (slice coordinates) in the slice of `volume`.
/// `Err` when the seed is not finite or lies outside the slice.
pub fn wand_preview(volume: &Volume, slice: SliceRef, seed: SlicePoint, opts: &MeasureOptions) -> Result<WandRegion> {
    let data = SliceData::new(volume, slice)?;
    wand_region(&data, seed, opts)
}

/// Like [`wand_preview`] on already extracted slice data.
pub fn wand_region(data: &SliceData, seed: SlicePoint, opts: &MeasureOptions) -> Result<WandRegion> {
    let (w, h) = (data.width, data.height);
    if !seed.u.is_finite() || !seed.v.is_finite() || seed.u < 0.0 || seed.v < 0.0 || seed.u >= w as f32 || seed.v >= h as f32 {
        return Err(Error::invalid(format!("wand seed ({}, {}) is outside the {w}x{h} slice", seed.u, seed.v)));
    }
    let (sx, sy) = (seed.u.floor() as usize, seed.v.floor() as usize);
    let mut mask = Mask::new(w, h);
    let mut spans = Vec::new();
    let eight = opts.wand_eight_connected;
    let (wu, hu) = (w as usize, h as usize);
    let tol = opts.wand_tolerance;
    let range = |v: u32| (v.saturating_sub(tol), v.saturating_add(tol));
    let radius = opts.wand_smooth.min(MAX_WAND_SMOOTH);
    let (seed_value, pixels) = if radius == 0 {
        let seed_value = data.get(sx, sy);
        let (lo, hi) = range(seed_value);
        let pixels = data.with_u8_u16(
            (&mut mask, &mut spans),
            |d, (m, s)| flood(d, wu, hu, sx, sy, lo, hi, eight, m, s),
            |d, (m, s)| flood(d, wu, hu, sx, sy, lo, hi, eight, m, s),
        );
        (seed_value, pixels)
    } else {
        // Noisy data: grow the region on a smoothed copy, so that single pixels outside
        // the tolerance do not leave holes and a ragged outline.
        let smooth = data.with_u8_u16((), |d, _| smooth_slice(d, wu, hu, radius), |d, _| smooth_slice(d, wu, hu, radius));
        let seed_value = smooth[sy * wu + sx] as u32;
        let (lo, hi) = range(seed_value);
        (seed_value, flood(&smooth, wu, hu, sx, sy, lo, hi, eight, &mut mask, &mut spans))
    };
    let (contours, horizontal_edges, vertical_edges) = trace_contours(&mask, opts.wand_eight_connected);
    Ok(WandRegion { mask, spans, pixels, seed_pixel: (sx as u32, sy as u32), seed_value, contours, horizontal_edges, vertical_edges })
}

#[allow(clippy::too_many_arguments)]
fn flood<T: Copy + Into<u32>>(
    data: &[T],
    w: usize,
    h: usize,
    sx: usize,
    sy: usize,
    lo: u32,
    hi: u32,
    eight: bool,
    mask: &mut Mask,
    spans: &mut Vec<Span>,
) -> u64 {
    let elig = |mask: &Mask, x: usize, y: usize| {
        let v: u32 = data[y * w + x].into();
        v >= lo && v <= hi && !mask.get(x as u32, y as u32)
    };
    let mut stack = vec![(sx, sy)];
    let mut count = 0u64;
    while let Some((x, y)) = stack.pop() {
        if !elig(mask, x, y) {
            continue;
        }
        let mut l = x;
        while l > 0 && elig(mask, l - 1, y) {
            l -= 1;
        }
        let mut r = x;
        while r + 1 < w && elig(mask, r + 1, y) {
            r += 1;
        }
        mask.set_run(y, l, r);
        spans.push(Span { y: y as u32, x0: l as u32, x1: r as u32 });
        count += (r - l + 1) as u64;
        let (a, b) = if eight { (l.saturating_sub(1), (r + 1).min(w - 1)) } else { (l, r) };
        for ny in [y.checked_sub(1), (y + 1 < h).then_some(y + 1)].into_iter().flatten() {
            let mut inrun = false;
            for xx in a..=b {
                let e = elig(mask, xx, ny);
                if e && !inrun {
                    stack.push((xx, ny));
                }
                inrun = e;
            }
        }
    }
    count
}

#[derive(Clone, Copy)]
struct Edge {
    key: u64, // start vertex: y << 32 | x
    dir: u8,  // 0 = +x, 1 = +y (down), 2 = -x, 3 = -y; region lies to the right of travel (on screen)
}

fn vkey(x: u32, y: u32) -> u64 {
    (y as u64) << 32 | x as u64
}

fn trace_contours(mask: &Mask, eight: bool) -> (Vec<Vec<SlicePoint>>, u64, u64) {
    let (h, stride) = (mask.height as usize, mask.stride);
    let mut edges: Vec<Edge> = Vec::new();
    let zeros = vec![0u64; stride];
    let (mut he, mut ve) = (0u64, 0u64);
    for y in 0..h {
        let row = mask.row(y);
        let above = if y > 0 { mask.row(y - 1) } else { &zeros[..] };
        let below = if y + 1 < h { mask.row(y + 1) } else { &zeros[..] };
        for k in 0..stride {
            let cur = row[k];
            if cur == 0 {
                continue;
            }
            let prev = if k > 0 { row[k - 1] } else { 0 };
            let next = if k + 1 < stride { row[k + 1] } else { 0 };
            let leftn = (cur << 1) | (prev >> 63);
            let rightn = (cur >> 1) | (next << 63);
            let sides = [cur & !above[k], cur & !rightn, cur & !below[k], cur & !leftn];
            for (dir, mut bits) in sides.into_iter().enumerate() {
                while bits != 0 {
                    let x = (k * 64) as u32 + bits.trailing_zeros();
                    bits &= bits - 1;
                    let yy = y as u32;
                    let (sx, sy) = match dir {
                        0 => (x, yy),
                        1 => (x + 1, yy),
                        2 => (x + 1, yy + 1),
                        _ => (x, yy + 1),
                    };
                    edges.push(Edge { key: vkey(sx, sy), dir: dir as u8 });
                    if dir % 2 == 0 {
                        he += 1;
                    } else {
                        ve += 1;
                    }
                }
            }
        }
    }
    edges.sort_unstable_by_key(|e| e.key);
    let n = edges.len();
    let mut used = vec![false; n];
    let order: [u8; 3] = if eight { [3, 0, 1] } else { [1, 0, 3] };
    let mut contours = Vec::new();
    for e0 in 0..n {
        if used[e0] {
            continue;
        }
        used[e0] = true;
        let mut verts: Vec<(u32, u32)> = Vec::new();
        let mut dirs: Vec<u8> = Vec::new();
        let mut cur = e0;
        loop {
            let e = edges[cur];
            let (x, y) = ((e.key & 0xffff_ffff) as u32, (e.key >> 32) as u32);
            verts.push((x, y));
            dirs.push(e.dir);
            let (ex, ey) = match e.dir {
                0 => (x + 1, y),
                1 => (x, y + 1),
                2 => (x - 1, y),
                _ => (x, y - 1),
            };
            let ek = vkey(ex, ey);
            let mut i = edges.partition_point(|c| c.key < ek);
            let mut best: Option<(usize, usize)> = None;
            while i < n && edges[i].key == ek {
                if !used[i] || i == e0 {
                    let rel = (edges[i].dir + 4 - e.dir) % 4;
                    if let Some(rank) = order.iter().position(|&r| r == rel)
                        && best.is_none_or(|(_, br)| rank < br)
                    {
                        best = Some((i, rank));
                    }
                }
                i += 1;
            }
            match best {
                Some((c, _)) if c != e0 => {
                    used[c] = true;
                    cur = c;
                }
                _ => break,
            }
        }
        let m = verts.len();
        let pts: Vec<SlicePoint> = (0..m)
            .filter(|&i| dirs[i] != dirs[(i + m - 1) % m])
            .map(|i| SlicePoint::new(verts[i].0 as f32, verts[i].1 as f32))
            .collect();
        if pts.len() >= 3 {
            contours.push(pts);
        }
    }
    (contours, he, ve)
}
