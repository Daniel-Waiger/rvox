//! e-means against the exact k-means of Lloyd with a k-means++ start, on the same rows.

use rvox_cluster::{EMeans, Rng, emeans, lloyd, loss};

/// Five materials, each half as frequent as the one before, with noise, and rows between two of
/// them: what the voxels of a scan look like.
fn data(rows: usize, d: usize, seed: u64) -> Vec<f32> {
    let mut r = Rng::new(seed);
    let centres: Vec<f64> = (0..5 * d).map(|_| r.unit() * 4.0).collect();
    let mut x = Vec::with_capacity(rows * d);
    for _ in 0..rows {
        let pick = |r: &mut Rng| ((1.0 - r.unit()).log2().abs() as usize).min(4);
        let (a, b) = (pick(&mut r), pick(&mut r));
        let mix = if r.unit() < 0.15 { r.unit() } else { 0.0 };
        x.extend((0..d).map(|c| (centres[a * d + c] * (1.0 - mix) + centres[b * d + c] * mix + 0.25 * r.bell()) as f32));
    }
    x
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

#[test]
fn the_loss_is_that_of_lloyd_in_fewer_passes() {
    let d = 4;
    for k in [4, 6, 8] {
        let x = data(30_000, d, 100 + k as u64);
        let (mut ours, mut theirs, mut passes) = (Vec::new(), Vec::new(), Vec::new());
        for seed in 0..7 {
            let found = emeans(&x, d, &EMeans { k, seed, ..Default::default() }, None, &Default::default()).unwrap();
            ours.push(loss(&x, d, &found.centres));
            let exact = lloyd(&x, d, k, 300, seed).unwrap();
            theirs.push(loss(&x, d, &exact.centres));
            passes.push(exact.passes as f64);
        }
        let best = ours.iter().chain(&theirs).copied().fold(f64::INFINITY, f64::min);
        let best_of_ours = ours.iter().copied().fold(f64::INFINITY, f64::min);
        let (a, b, p) = (median(ours), median(theirs), median(passes));
        println!("k = {k}: e-means {a:.4} in 5 passes, Lloyd {b:.4} in {p}; best of all {best:.4}, best of e-means {best_of_ours:.4}");
        assert!(a < b * 1.03, "k = {k}: {a} for {b}");
        assert!(p > 5.0, "k = {k}: Lloyd needed {p} passes");
        // The program takes the best of several starts.
        assert!(best_of_ours < best * 1.01, "k = {k}: {best_of_ours} for {best}");
    }
}
