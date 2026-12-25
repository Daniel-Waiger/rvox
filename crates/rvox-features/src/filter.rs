//! The Gaussian filter and the derivative stencils.

use crate::compute::MAX_SIGMA;
use rayon::prelude::*;
use rvox_core::{BlockF32, CancelToken, Result, gaussian_radius};

/// The normalised Gaussian weights for i = -r..=r, r = ceil(3*sigma).
///
/// Smoothing replaces each voxel by a weighted average of itself and its neighbours along
/// one axis. The weights follow the bell curve, so near neighbours count more than far
/// ones. A sigma that is not finite or not above 0 gives `[1.0]` (no smoothing); a sigma
/// above [`MAX_SIGMA`] is cut to it.
pub fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    if !(sigma.is_finite() && sigma > 0.0) {
        return vec![1.0];
    }
    let sigma = sigma.min(MAX_SIGMA);
    let r = gaussian_radius(sigma) as i64;
    let s = sigma as f64;
    // Weight of the neighbour at distance i:  w(i) = exp(-i*i / (2*sigma*sigma)) / sum
    //   i     = distance from the centre voxel, in voxels (-r..=r)
    //   sigma = width of the bell curve, in voxels
    //   r     = ceil(3 * sigma): further out the weights are almost 0 and are left out
    //   sum   = the sum of all the exp(...) values, so that the weights add up to 1 and
    //           an image of one grey value stays unchanged.
    // Example, sigma = 1: exp gives 1, 0.607, 0.135, 0.011 for i = 0, 1, 2, 3; the sum
    // over -3..=3 is 2.506; the weights are 0.399, 0.242, 0.054, 0.004.
    let raw: Vec<f64> = (-r..=r).map(|i| (-((i * i) as f64) / (2.0 * s * s)).exp()).collect();
    let sum: f64 = raw.iter().sum();
    raw.iter().map(|w| (w / sum) as f32).collect()
}

/// Weighted average along x. `src` and `dst` hold rows of `nx` voxels.
///
/// New value at position i = sum over k = -r..=r of `w[k] * old[i + k]`. A position
/// outside the row takes the value of the nearest end voxel (clamp to edge).
/// Example: weights 0.25, 0.5, 0.25 on the values 0, 4, 8 give 1, 4, 7.
fn smooth_x(src: &[f32], dst: &mut [f32], nx: usize, w: &[f32], cancel: &CancelToken) -> Result<()> {
    let r = w.len() / 2;
    dst.par_chunks_mut(nx).zip(src.par_chunks(nx)).try_for_each_init(Vec::new, |padded: &mut Vec<f32>, (out, row)| {
        cancel.check()?;
        // The row with `r` copies of its end values before and after it.
        padded.clear();
        padded.resize(r, row[0]);
        padded.extend_from_slice(row);
        padded.resize(nx + 2 * r, row[nx - 1]);
        out.fill(0.0);
        for (k, &wk) in w.iter().enumerate() {
            for (o, &v) in out.iter_mut().zip(&padded[k..]) {
                *o += wk * v;
            }
        }
        Ok(())
    })
}

/// The same weighted average along y (`axis` 1) or z (`axis` 2), a whole row at a time.
/// The sum is formed in the same order (k = -r first) as in [`smooth_x`].
fn smooth_rows(src: &[f32], dst: &mut [f32], size: [usize; 3], axis: usize, w: &[f32], cancel: &CancelToken) -> Result<()> {
    let r = w.len() / 2;
    let [nx, ny, _] = size;
    let stride = if axis == 1 { nx } else { nx * ny };
    let len = size[axis];
    dst.par_chunks_mut(nx).enumerate().try_for_each(|(row, out)| {
        cancel.check()?;
        let pos = if axis == 1 { row % ny } else { row / ny };
        // Index of the row with the same other coordinates and position 0 on this axis.
        let base = row * nx - pos * stride;
        out.fill(0.0);
        for (k, &wk) in w.iter().enumerate() {
            let q = (pos + k).saturating_sub(r).min(len - 1);
            let line = &src[base + q * stride..][..nx];
            for (o, &v) in out.iter_mut().zip(line) {
                *o += wk * v;
            }
        }
        Ok(())
    })
}

/// `G(sigma) * block`: Gaussian smoothing, one pass per axis (x, then y, then z when
/// `three_d`). Three passes with a 1-D bell curve give the same result as one pass with a
/// 3-D bell curve, but with far less work. The block must not be empty.
pub(crate) fn smooth(mut block: BlockF32, sigma: f32, three_d: bool, cancel: &CancelToken) -> Result<BlockF32> {
    cancel.check()?;
    let w = gaussian_kernel(sigma);
    let size = block.size.map(|s| s as usize);
    let mut other = BlockF32::new(block.size);
    smooth_x(&block.data, &mut other.data, size[0], &w, cancel)?;
    smooth_rows(&other.data, &mut block.data, size, 1, &w, cancel)?;
    if !three_d {
        return Ok(block);
    }
    smooth_rows(&block.data, &mut other.data, size, 2, &w, cancel)?;
    Ok(other)
}

/// Read access to a block with the derivative stencils. A neighbour outside the block
/// takes the value of the edge voxel. In a tile with the full halo this never happens
/// for a voxel of the core.
#[derive(Clone, Copy)]
pub(crate) struct Field<'a> {
    data: &'a [f32],
    size: [usize; 3],
}

impl<'a> Field<'a> {
    pub(crate) fn new(block: &'a BlockF32) -> Self {
        Self { data: &block.data, size: block.size.map(|s| s as usize) }
    }

    #[inline]
    fn at(&self, p: [usize; 3]) -> f32 {
        self.data[p[0] + self.size[0] * (p[1] + self.size[1] * p[2])]
    }

    /// The position one voxel further along `axis`, not past the last voxel.
    #[inline]
    fn up(&self, mut p: [usize; 3], axis: usize) -> [usize; 3] {
        p[axis] = (p[axis] + 1).min(self.size[axis] - 1);
        p
    }

    /// The position one voxel back along `axis`, not before the first voxel.
    #[inline]
    fn down(&self, mut p: [usize; 3], axis: usize) -> [usize; 3] {
        p[axis] = p[axis].saturating_sub(1);
        p
    }

    /// First derivative along `axis`: `(f[i+1] - f[i-1]) / 2`.
    ///
    /// It says how fast the grey value changes per voxel at position i: the difference
    /// between the next and the previous voxel, divided by their distance of 2 voxels.
    /// It is large at an edge and 0 in a flat area.
    /// Example: the values 2, 5, 10 give (10 - 2) / 2 = 4.
    #[inline]
    pub(crate) fn first(&self, p: [usize; 3], axis: usize) -> f32 {
        (self.at(self.up(p, axis)) - self.at(self.down(p, axis))) / 2.0
    }

    /// Second derivative along `axis`: `f[i+1] - 2*f[i] + f[i-1]`.
    ///
    /// It says how much the slope changes at position i (the curvature). It is negative
    /// on top of a bright peak, positive in a dark dip and 0 on a straight ramp.
    /// Example: the values 2, 5, 10 give 10 - 2*5 + 2 = 2.
    #[inline]
    pub(crate) fn second(&self, p: [usize; 3], axis: usize) -> f32 {
        self.at(self.up(p, axis)) - 2.0 * self.at(p) + self.at(self.down(p, axis))
    }

    /// Mixed derivative of the axes `a` and `b`:
    /// `(f[+1,+1] - f[+1,-1] - f[-1,+1] + f[-1,-1]) / 4`, where the first sign is the step
    /// along `a` and the second the step along `b`.
    ///
    /// It says how the slope along `a` changes when one moves along `b`; it finds
    /// structures that run diagonally. It uses the four diagonal neighbours.
    /// Example: for f = x*y these four are 1, -1, -1, 1, so (1 + 1 + 1 + 1) / 4 = 1.
    #[inline]
    pub(crate) fn mixed(&self, p: [usize; 3], a: usize, b: usize) -> f32 {
        let (hi, lo) = (self.up(p, a), self.down(p, a));
        (self.at(self.up(hi, b)) - self.at(self.down(hi, b)) - self.at(self.up(lo, b)) + self.at(self.down(lo, b))) / 4.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_sums_to_one_and_is_symmetric() {
        for sigma in [1e-30f32, 0.3, 0.5, 1.0, 1.6, 4.0, 10.0] {
            let k = gaussian_kernel(sigma);
            assert_eq!(k.len(), 2 * gaussian_radius(sigma) as usize + 1, "sigma {sigma}");
            assert!((k.iter().sum::<f32>() - 1.0).abs() < 1e-5);
            assert!((0..k.len()).all(|i| k[i] == k[k.len() - 1 - i] && k[i].is_finite()));
        }
        let k = gaussian_kernel(1.0);
        for (got, want) in k.iter().zip([0.004433, 0.054006, 0.242036, 0.399050]) {
            assert!((got - want).abs() < 1e-5, "{got} {want}");
        }
    }

    #[test]
    fn kernel_of_a_bad_sigma() {
        for bad in [0.0, -2.0, f32::NAN, f32::INFINITY] {
            assert_eq!(gaussian_kernel(bad), vec![1.0]);
        }
        assert_eq!(gaussian_kernel(1e30).len(), gaussian_kernel(MAX_SIGMA).len());
    }

    #[test]
    fn smoothing_spreads_an_impulse_by_the_kernel() {
        let mut b = BlockF32::new([9, 9, 9]);
        b.set(4, 4, 4, 1.0);
        let k = gaussian_kernel(1.0);
        let s = smooth(b.clone(), 1.0, true, &CancelToken::new()).unwrap();
        for (x, y, z) in [(4u32, 4u32, 4u32), (3, 4, 4), (5, 6, 1), (7, 7, 7)] {
            let want = k[x as usize - 1] * k[y as usize - 1] * k[z as usize - 1];
            assert!((s.get(x, y, z) - want).abs() < 1e-7);
        }
        // In 2-D the other slices stay empty.
        let flat = smooth(b, 1.0, false, &CancelToken::new()).unwrap();
        assert!((flat.get(4, 4, 4) - k[3] * k[3]).abs() < 1e-7);
        assert_eq!(flat.get(4, 4, 3), 0.0);
    }

    #[test]
    fn smoothing_repeats_the_edge_value() {
        // A block of one voxel: every neighbour is that voxel.
        let b = BlockF32 { size: [1, 1, 1], data: vec![0.7] };
        let s = smooth(b, 2.0, true, &CancelToken::new()).unwrap();
        assert!((s.data[0] - 0.7).abs() < 1e-6);
    }

    #[test]
    fn smoothing_stops_when_cancelled() {
        let c = CancelToken::new();
        c.cancel();
        assert!(matches!(smooth(BlockF32::new([4, 4, 4]), 1.0, true, &c), Err(rvox_core::Error::Cancelled)));
    }

    #[test]
    fn stencils_by_hand() {
        let line = BlockF32 { size: [3, 1, 1], data: vec![2.0, 5.0, 10.0] };
        let f = Field::new(&line);
        assert_eq!(f.first([1, 0, 0], 0), 4.0);
        assert_eq!(f.second([1, 0, 0], 0), 2.0);
        // At the border the missing neighbour is the edge voxel itself.
        assert_eq!(f.first([0, 0, 0], 0), 1.5);
        assert_eq!(f.second([2, 0, 0], 0), -5.0);
        assert_eq!(f.first([1, 0, 0], 1), 0.0);
        // f = x * y on the positions -1, 0, 1.
        let data = vec![1.0, 0.0, -1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0];
        let b = BlockF32 { size: [3, 3, 1], data };
        assert_eq!(Field::new(&b).mixed([1, 1, 0], 0, 1), 1.0);
        assert_eq!(Field::new(&b).mixed([1, 1, 0], 1, 0), 1.0);
    }
}
