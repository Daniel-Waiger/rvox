//! Exact Euclidean distance transform (Felzenszwalb and Huttenlocher) and the shell rule.

use crate::{check_block, check_spacing};
use rayon::prelude::*;
use rvox_core::{Block, BlockF32, BlockU8, CancelToken, Error, Result};

/// Work buffers for one line of voxels.
#[derive(Default)]
struct Line {
    /// Squared distances of the line: input of a pass, replaced by its output.
    f: Vec<f32>,
    /// Parabolas of the lower envelope: (position um, height um^2, first position it wins).
    hull: Vec<(f64, f64, f64)>,
}

impl Line {
    /// One pass of the distance transform along one axis.
    ///
    /// Formula: `D(q) = min over p of ( f(p) + (s * (q - p))^2 )`.
    /// `q` and `p` are voxel numbers on the line, `s` is the voxel size along the line in
    /// micrometres, `f(p)` is the squared distance found by the earlier axes at voxel `p`
    /// (0 for a background voxel, infinite when nothing was found yet) and `D(q)` is the new
    /// squared distance. It is Pythagoras: first walk along the line to `p`, then continue
    /// with the distance already known from `p`. Example, `s = 2`: a background voxel 3
    /// steps away gives `0 + (2 * 3)^2 = 36`, so the distance is 6 um.
    ///
    /// Doing this once for x, once for y and once for z gives the exact straight-line
    /// (Euclidean) distance. Each term is a parabola over `q`; only the lowest parabolas
    /// matter, so they are collected first and then read off, in one sweep each.
    ///
    /// With `border`, one background voxel sits just before and one just after the line.
    fn transform(&mut self, s: f64, border: bool) {
        // All zero stays zero: the common case in empty space.
        if self.f.iter().all(|&v| v == 0.0) {
            return;
        }
        let n = self.f.len();
        self.hull.clear();
        let hull = &mut self.hull;
        let mut add = |x: f64, h: f64| {
            let mut from = f64::NEG_INFINITY;
            while let Some(&(px, ph, pfrom)) = hull.last() {
                // Position where the new parabola and the last one have the same value:
                // (x0 - px)^2 + ph = (x0 - x)^2 + h, solved for x0.
                let meet = ((h + x * x) - (ph + px * px)) / (2.0 * (x - px));
                if meet <= pfrom {
                    hull.pop();
                } else {
                    from = meet;
                    break;
                }
            }
            hull.push((x, h, from));
        };
        if border {
            add(-s, 0.0);
        }
        for (p, &v) in self.f.iter().enumerate() {
            if v.is_finite() {
                add(p as f64 * s, v as f64);
            }
        }
        if border {
            add(n as f64 * s, 0.0);
        }
        if hull.is_empty() {
            return;
        }
        let mut k = 0;
        for (q, out) in self.f.iter_mut().enumerate() {
            let x = q as f64 * s;
            while k + 1 < hull.len() && hull[k + 1].2 < x {
                k += 1;
            }
            let (px, ph, _) = hull[k];
            *out = ((x - px) * (x - px) + ph) as f32;
        }
    }
}

/// Squared distances (um^2) from every voxel where `inside` is true to the nearest voxel
/// where it is false. Infinite when there is none.
fn squared_distances(
    inside: impl Fn(usize) -> bool + Sync,
    size: [u32; 3],
    spacing_um: [f64; 3],
    border: bool,
    cancel: &CancelToken,
) -> Result<Vec<f32>> {
    let [nx, ny, nz] = size.map(|v| v as usize);
    let n = nx * ny * nz;
    cancel.check()?;
    if n == 0 {
        return Ok(Vec::new());
    }
    let mut d: Vec<f32> = (0..n).into_par_iter().map(|i| if inside(i) { f32::INFINITY } else { 0.0 }).collect();

    // x
    d.par_chunks_mut(nx).try_for_each_init(Line::default, |line, row| {
        cancel.check()?;
        line.f.clear();
        line.f.extend_from_slice(row);
        line.transform(spacing_um[0], border);
        row.copy_from_slice(&line.f);
        Ok::<(), Error>(())
    })?;
    // y
    d.par_chunks_mut(nx * ny).try_for_each_init(Line::default, |line, slice| {
        cancel.check()?;
        for x in 0..nx {
            line.f.clear();
            line.f.extend(slice.iter().skip(x).step_by(nx));
            line.transform(spacing_um[1], border);
            for (out, &v) in slice.iter_mut().skip(x).step_by(nx).zip(&line.f) {
                *out = v;
            }
        }
        Ok::<(), Error>(())
    })?;
    // z: collect, for every y, the row of that y from every slice.
    let mut planes: Vec<Vec<&mut [f32]>> = (0..ny).map(|_| Vec::with_capacity(nz)).collect();
    for (i, row) in d.chunks_mut(nx).enumerate() {
        planes[i % ny].push(row);
    }
    planes.par_iter_mut().try_for_each_init(Line::default, |line, rows| {
        cancel.check()?;
        for x in 0..nx {
            line.f.clear();
            line.f.extend(rows.iter().map(|r| r[x]));
            line.transform(spacing_um[2], border);
            for (r, &v) in rows.iter_mut().zip(&line.f) {
                r[x] = v;
            }
        }
        Ok::<(), Error>(())
    })?;
    Ok(d)
}

/// Exact Euclidean distance (micrometres) from every non-zero voxel to the nearest zero voxel;
/// 0 for zero voxels. Distances run from voxel centre to voxel centre, so a foreground voxel
/// next to a zero voxel along x gets `sx`.
///
/// Voxels outside the block count as background only if `border_is_background`. When there is
/// no background at all (a full block and `border_is_background = false`) the distance is
/// `f32::INFINITY`.
pub fn distance_transform(
    mask: &BlockU8,
    spacing_um: [f64; 3],
    border_is_background: bool,
    cancel: &CancelToken,
) -> Result<BlockF32> {
    check_block(mask, "mask")?;
    check_spacing(spacing_um)?;
    let mut data = squared_distances(|i| mask.data[i] != 0, mask.size, spacing_um, border_is_background, cancel)?;
    // distance = square root of the squared distance (the other passes work with squares
    // because squares of the three axes simply add up).
    data.par_iter_mut().for_each(|v| *v = v.sqrt());
    Ok(Block { size: mask.size, data })
}

/// Keep only the foreground voxels whose distance to `specimen` (non-zero voxels of a second mask of
/// the same size) is at most `max_distance_um`: the "surface shell" rule that removes debris far
/// from the specimen. Kept voxels keep their value; a foreground voxel inside the specimen has
/// distance 0 and is kept. An empty specimen mask keeps nothing.
///
/// Rule: keep voxel `p` when `min over specimen voxels b of |p - b| <= max_distance_um`, where
/// `|p - b|` is the straight-line distance between the two voxel centres in micrometres.
/// Example: voxel size 5 um, limit 20 um: voxels up to 4 steps straight out from the specimen stay.
pub fn keep_near(
    mask: &BlockU8,
    specimen: &BlockU8,
    spacing_um: [f64; 3],
    max_distance_um: f64,
    cancel: &CancelToken,
) -> Result<BlockU8> {
    check_block(mask, "mask")?;
    check_block(specimen, "specimen")?;
    check_spacing(spacing_um)?;
    if mask.size != specimen.size {
        return Err(Error::invalid(format!("mask size {:?} and specimen size {:?} differ", mask.size, specimen.size)));
    }
    if max_distance_um.is_nan() || max_distance_um < 0.0 {
        return Err(Error::invalid(format!("max distance must be 0 or more, got {max_distance_um}")));
    }
    // "Inside" here means "not specimen", so the result is the squared distance to the specimen.
    let d = squared_distances(|i| specimen.data[i] == 0, specimen.size, spacing_um, false, cancel)?;
    // The tiny extra share keeps voxels that lie exactly at the limit despite rounding.
    let limit = max_distance_um * (1.0 + 1e-6);
    let data = mask
        .data
        .par_iter()
        .zip(d.par_iter())
        .map(|(&m, &d2)| if d2.is_finite() && (d2 as f64).sqrt() <= limit { m } else { 0 })
        .collect();
    Ok(Block { size: mask.size, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brute(mask: &BlockU8, s: [f64; 3], border: bool) -> Vec<f64> {
        let [nx, ny, nz] = mask.size.map(|v| v as i64);
        let e = i64::from(border);
        let mut zeros = Vec::new();
        for z in -e..nz + e {
            for y in -e..ny + e {
                for x in -e..nx + e {
                    let outside = x < 0 || y < 0 || z < 0 || x >= nx || y >= ny || z >= nz;
                    if outside || mask.get(x as u32, y as u32, z as u32) == 0 {
                        zeros.push([x, y, z]);
                    }
                }
            }
        }
        let mut out = Vec::new();
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let best = zeros
                        .iter()
                        .map(|q| {
                            ((x - q[0]) as f64 * s[0]).powi(2)
                                + ((y - q[1]) as f64 * s[1]).powi(2)
                                + ((z - q[2]) as f64 * s[2]).powi(2)
                        })
                        .fold(f64::INFINITY, f64::min);
                    out.push(if mask.get(x as u32, y as u32, z as u32) == 0 { 0.0 } else { best.sqrt() });
                }
            }
        }
        out
    }

    fn noise(size: [u32; 3], percent: u64, seed: u64) -> BlockU8 {
        let mut state = seed;
        let n = (size[0] * size[1] * size[2]) as usize;
        let data = (0..n)
            .map(|_| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                u8::from((state >> 33) % 100 < percent)
            })
            .collect();
        Block { size, data }
    }

    #[test]
    fn matches_brute_force() {
        let s = [1.0, 2.5, 0.7];
        for (percent, seed) in [(50, 1), (90, 2), (99, 3)] {
            let mask = noise([9, 8, 7], percent, seed);
            for border in [false, true] {
                let got = distance_transform(&mask, s, border, &CancelToken::new()).unwrap();
                for (g, w) in got.data.iter().zip(brute(&mask, s, border)) {
                    assert!((*g as f64 - w).abs() < 1e-4, "{g} {w} border {border}");
                }
            }
        }
    }

    #[test]
    fn empty_full_and_single_voxel() {
        let cancel = CancelToken::new();
        let empty: BlockU8 = Block::new([5, 4, 3]);
        let d = distance_transform(&empty, [1.0; 3], true, &cancel).unwrap();
        assert!(d.data.iter().all(|&v| v == 0.0));
        let full = Block { size: [3, 3, 3], data: vec![1u8; 27] };
        let d = distance_transform(&full, [2.0, 3.0, 4.0], false, &cancel).unwrap();
        assert!(d.data.iter().all(|&v| v.is_infinite()));
        let d = distance_transform(&full, [2.0, 3.0, 4.0], true, &cancel).unwrap();
        assert_eq!(d.get(1, 1, 1), 4.0); // two steps along x: 2 * 2 um
        let one = Block { size: [1, 1, 1], data: vec![1u8] };
        assert_eq!(distance_transform(&one, [3.0, 2.0, 5.0], true, &cancel).unwrap().data, vec![2.0]);
        let none: BlockU8 = Block::new([0, 2, 2]);
        assert!(distance_transform(&none, [1.0; 3], true, &cancel).unwrap().data.is_empty());
    }

    #[test]
    fn keep_near_removes_far_voxels() {
        let cancel = CancelToken::new();
        let mut specimen: BlockU8 = Block::new([12, 3, 3]);
        specimen.set(0, 1, 1, 1);
        let mut mask: BlockU8 = Block::new([12, 3, 3]);
        for x in 0..12 {
            mask.set(x, 1, 1, 9);
        }
        let near = keep_near(&mask, &specimen, [5.0, 1.0, 1.0], 20.0, &cancel).unwrap();
        let kept: Vec<u32> = (0..12).filter(|&x| near.get(x, 1, 1) != 0).collect();
        assert_eq!(kept, vec![0, 1, 2, 3, 4]);
        assert_eq!(near.get(1, 1, 1), 9);
        assert_eq!(near.data.iter().filter(|&&v| v != 0).count(), 5);
        let empty: BlockU8 = Block::new([12, 3, 3]);
        let none = keep_near(&mask, &empty, [1.0; 3], f64::INFINITY, &cancel).unwrap();
        assert!(none.data.iter().all(|&v| v == 0));
        let all = keep_near(&mask, &specimen, [1.0; 3], f64::INFINITY, &cancel).unwrap();
        assert_eq!(all, mask);
    }

    #[test]
    fn errors() {
        let cancel = CancelToken::new();
        let a: BlockU8 = Block::new([4, 4, 4]);
        let b: BlockU8 = Block::new([4, 4, 5]);
        assert!(keep_near(&a, &b, [1.0; 3], 1.0, &cancel).is_err());
        assert!(keep_near(&a, &a, [1.0; 3], f64::NAN, &cancel).is_err());
        assert!(keep_near(&a, &a, [1.0; 3], -1.0, &cancel).is_err());
        assert!(distance_transform(&a, [0.0, 1.0, 1.0], true, &cancel).is_err());
        assert!(distance_transform(&a, [f64::NAN, 1.0, 1.0], true, &cancel).is_err());
        let bad = Block { size: [4, 4, 4], data: vec![0u8; 3] };
        assert!(distance_transform(&bad, [1.0; 3], true, &cancel).is_err());
        cancel.cancel();
        assert!(matches!(distance_transform(&a, [1.0; 3], true, &cancel), Err(Error::Cancelled)));
        assert!(matches!(keep_near(&a, &a, [1.0; 3], 1.0, &cancel), Err(Error::Cancelled)));
    }
}
