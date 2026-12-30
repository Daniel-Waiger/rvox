//! # rvox-cluster - groups of similar rows, without a teacher
//!
//! "Propose classes" looks for groups in the feature vectors of a scan. A group is a centre in the
//! space of the features; a row belongs to the nearest centre (squared distance). This crate finds
//! the centres. It knows nothing about scans.
//!
//! * [`emeans()`]: e-means, the way that the program uses.
//! * [`lloyd()`]: the classic k-means of Lloyd with a k-means++ start, to compare with.
//! * [`Rng`]: the random generator of both. The same seed gives the same result on every computer.
//!
//! Rows are `f32`, row after row: `x[row * d + column]`.
//!
//! ```
//! use rvox_cluster::{EMeans, emeans, nearest};
//! // Two heaps on a line, around 0 and around 10.
//! let x: Vec<f32> = (0..200).map(|i| (i % 2 * 10) as f32 + (i % 7) as f32 * 0.1).collect();
//! let found = emeans(&x, 1, &EMeans { k: 2, ..Default::default() }, None, &Default::default())?;
//! assert_ne!(nearest(&[0.2], &found.centres).0, nearest(&[10.2], &found.centres).0);
//! # Ok::<(), rvox_core::Error>(())
//! ```

mod emeans;
mod lloyd;
mod rng;

pub use emeans::{BatchLaw, EMeans, Found, Recipe, emeans, recipe};
pub use lloyd::{Lloyd, lloyd};
pub use rng::Rng;

/// Squared distance of two rows.
#[inline]
pub fn distance(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum()
}

/// The nearest centre of a row and its squared distance; the lower number at a tie.
#[inline]
pub fn nearest(row: &[f32], centres: &[f32]) -> (usize, f32) {
    let mut best = (0, f32::INFINITY);
    for (j, c) in centres.chunks_exact(row.len()).enumerate() {
        let d = distance(row, c);
        if d < best.1 {
            best = (j, d);
        }
    }
    best
}

/// Mean squared distance of the rows to their nearest centre: what k-means makes small.
pub fn loss(x: &[f32], d: usize, centres: &[f32]) -> f64 {
    let rows = x.len() / d.max(1);
    x.chunks_exact(d.max(1)).map(|r| f64::from(nearest(r, centres).1)).sum::<f64>() / rows.max(1) as f64
}
