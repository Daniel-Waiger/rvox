//! The classic k-means: all rows, then all centres, until nothing changes. For comparison only.

use crate::{Rng, distance, nearest};
use rvox_core::{Error, Result};

/// The result of [`lloyd`].
#[derive(Clone, Debug, PartialEq)]
pub struct Lloyd {
    /// `k * d` values, centre after centre.
    pub centres: Vec<f32>,
    /// Passes over the rows, without those of the start.
    pub passes: usize,
}

/// The k-means++ start (Arthur and Vassilvitskii, 2007): each next centre is a row, drawn with a
/// chance that grows with its squared distance to the centres that are there.
fn plus_plus(x: &[f32], d: usize, k: usize, rng: &mut Rng) -> Vec<f32> {
    let row = |i: usize| &x[i * d..(i + 1) * d];
    let n = x.len() / d;
    let mut centres = row(rng.below(n as u64) as usize).to_vec();
    let mut far = vec![f32::INFINITY; n];
    while centres.len() < k * d {
        let newest = centres[centres.len() - d..].to_vec();
        let mut total = 0.0;
        for (f, r) in far.iter_mut().zip(x.chunks_exact(d)) {
            *f = f.min(distance(r, &newest));
            total += f64::from(*f);
        }
        let mut left = rng.unit() * total;
        let at = far.iter().position(|&f| {
            left -= f64::from(f);
            left < 0.0
        });
        centres.extend_from_slice(row(at.unwrap_or(n - 1)));
    }
    centres
}

/// k-means of Lloyd with a k-means++ start, at most `most` passes. It stops when no centre moves.
pub fn lloyd(x: &[f32], d: usize, k: usize, most: usize, seed: u64) -> Result<Lloyd> {
    let n = x.len().checked_div(d).unwrap_or(0);
    if d == 0 || n * d != x.len() || k == 0 || n < k {
        return Err(Error::invalid("the rows do not fit the number of groups"));
    }
    let mut centres = plus_plus(x, d, k, &mut Rng::new(seed));
    for pass in 1..=most {
        let (mut sums, mut counts) = (vec![0f64; k * d], vec![0f64; k]);
        for r in x.chunks_exact(d) {
            let j = nearest(r, &centres).0;
            sums[j * d..].iter_mut().zip(r).for_each(|(s, &v)| *s += f64::from(v));
            counts[j] += 1.0;
        }
        let before = centres.clone();
        for j in (0..k).filter(|&j| counts[j] > 0.0) {
            (0..d).for_each(|a| centres[j * d + a] = (sums[j * d + a] / counts[j]) as f32);
        }
        if centres == before {
            return Ok(Lloyd { centres, passes: pass });
        }
    }
    Ok(Lloyd { centres, passes: most })
}
