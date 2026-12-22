//! Mean smoothing of one slice, used by the magic wand on noisy data.
//!
//! The wand compares every pixel with one value. On a noisy slice single pixels fall
//! outside the tolerance and the region comes out speckled, with a ragged outline. With
//! smoothing radius `r > 0` the wand grows the region on a smoothed copy of the slice:
//! each pixel is replaced by the mean of the `(2r + 1) x (2r + 1)` square around it, and
//! this is done [`SMOOTH_PASSES`] times (a tent-shaped weight, close to a Gaussian).
//! Pixels past the slice border repeat the border pixel. Only the comparison uses the
//! smoothed copy: statistics of a measurement always come from the original pixels.

/// Largest smoothing radius the magic wand accepts, in pixels.
pub const MAX_WAND_SMOOTH: u32 = 10;

/// Number of box-mean passes.
pub const SMOOTH_PASSES: usize = 2;

/// Smoothed copy of a row-major `w x h` slice. Radius 0 gives an unchanged copy.
/// Values above 65535 are clamped (slices are 8- or 16-bit).
pub fn smooth_slice<T: Copy + Into<u32>>(data: &[T], w: usize, h: usize, radius: u32) -> Vec<u16> {
    assert_eq!(data.len(), w * h, "slice size");
    let mut a: Vec<u16> = data.iter().map(|&v| Into::<u32>::into(v).min(u16::MAX as u32) as u16).collect();
    let r = radius.min(MAX_WAND_SMOOTH) as usize;
    if r == 0 || w == 0 || h == 0 {
        return a;
    }
    let mut b = vec![0u16; a.len()];
    let mut sums = vec![0u32; w];
    for _ in 0..SMOOTH_PASSES {
        box_rows(&a, &mut b, w, r);
        box_cols(&b, &mut a, w, h, r, &mut sums);
    }
    a
}

/// Horizontal box mean, window `2r + 1`, border pixel repeated.
fn box_rows(src: &[u16], dst: &mut [u16], w: usize, r: usize) {
    let win = (2 * r + 1) as u32;
    let half = win / 2;
    for (row, out) in src.chunks_exact(w).zip(dst.chunks_exact_mut(w)) {
        let at = |x: isize| row[x.clamp(0, w as isize - 1) as usize] as u32;
        let mut sum: u32 = (-(r as isize)..=r as isize).map(at).sum();
        for (x, o) in out.iter_mut().enumerate() {
            *o = ((sum + half) / win) as u16;
            let x = x as isize;
            sum = sum + at(x + r as isize + 1) - at(x - r as isize);
        }
    }
}

/// Vertical box mean, window `2r + 1`, border row repeated. Works row by row on a line
/// of running column sums, so memory is read in order.
fn box_cols(src: &[u16], dst: &mut [u16], w: usize, h: usize, r: usize, sums: &mut [u32]) {
    let win = (2 * r + 1) as u32;
    let half = win / 2;
    let row = |y: isize| {
        let y = y.clamp(0, h as isize - 1) as usize;
        &src[y * w..(y + 1) * w]
    };
    sums.fill(0);
    for y in -(r as isize)..=r as isize {
        for (s, &v) in sums.iter_mut().zip(row(y)) {
            *s += v as u32;
        }
    }
    for y in 0..h {
        for (o, &s) in dst[y * w..(y + 1) * w].iter_mut().zip(sums.iter()) {
            *o = ((s + half) / win) as u16;
        }
        let (add, sub) = (row(y as isize + r as isize + 1), row(y as isize - r as isize));
        for ((s, &a), &b) in sums.iter_mut().zip(add).zip(sub) {
            *s = *s + a as u32 - b as u32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radius_zero_and_flat_slices_do_not_change() {
        let d: Vec<u16> = (0..35).map(|i| (i * 37 % 101) as u16).collect();
        assert_eq!(smooth_slice(&d, 7, 5, 0), d);
        let flat = vec![777u16; 35];
        for r in 1..=MAX_WAND_SMOOTH {
            assert_eq!(smooth_slice(&flat, 7, 5, r), flat, "radius {r}");
        }
        // 8-bit data, a radius larger than the slice, a one-pixel slice
        assert_eq!(smooth_slice(&[9u8; 6], 3, 2, 10), vec![9u16; 6]);
        assert_eq!(smooth_slice(&[200u8], 1, 1, 3), vec![200u16]);
        assert!(smooth_slice::<u16>(&[], 0, 0, 3).is_empty());
    }

    #[test]
    fn a_single_bright_pixel_spreads_evenly_and_keeps_its_sum() {
        let (w, h) = (41usize, 41usize);
        let mut d = vec![0u16; w * h];
        d[20 * w + 20] = 62_500; // = 25 * 25 * 100: exact means for radius 2
        let s = smooth_slice(&d, w, h, 2);
        let at = |x: usize, y: usize| s[y * w + x] as i64;
        // tent weights (1 2 3 4 5 4 3 2 1) / 25 on each axis
        assert_eq!(at(20, 20), 100 * 25);
        assert_eq!(at(21, 20), 100 * 20);
        assert_eq!(at(24, 24), 100);
        assert_eq!(at(25, 20), 0, "support is 2 * passes * radius");
        for (dx, dy) in [(1, 0), (2, 3), (4, 1)] {
            assert_eq!(at(20 + dx, 20 + dy), at(20 - dx, 20 - dy), "symmetry");
            assert_eq!(at(20 + dx, 20 + dy), at(20 + dy, 20 + dx), "same on both axes");
        }
        assert_eq!(s.iter().map(|&v| v as u64).sum::<u64>(), 62_500);
    }

    #[test]
    fn an_edge_stays_in_place_and_noise_goes_down() {
        // left half about 100, right half about 200, noise +-40 from a fixed generator
        let (w, h) = (64usize, 48usize);
        let mut seed = 12345u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) as i32 % 81 - 40
        };
        let d: Vec<u8> = (0..w * h).map(|i| ((if i % w < 32 { 100 } else { 200 }) + noise()) as u8).collect();
        let s = smooth_slice(&d, w, h, 2);
        let spread = |x0: usize, x1: usize, v: &dyn Fn(usize) -> i32, mid: i32| (0..h).flat_map(|y| (x0..x1).map(move |x| y * w + x)).map(|i| (v(i) - mid).abs()).max().unwrap();
        let raw = |i: usize| d[i] as i32;
        let sm = |i: usize| s[i] as i32;
        assert!(spread(0, 24, &raw, 100) >= 35);
        assert!(spread(0, 24, &sm, 100) <= 14, "left side noise after smoothing: {}", spread(0, 24, &sm, 100));
        assert!(spread(40, 64, &sm, 200) <= 14);
        // the 150 crossing stays at the edge between columns 31 and 32
        for y in 0..h {
            assert!(s[y * w + 29] < 150 && s[y * w + 34] > 150, "row {y}");
        }
    }
}
