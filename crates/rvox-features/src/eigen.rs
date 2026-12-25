//! Eigenvalues of small symmetric matrices, in closed form (no iteration).
//!
//! A symmetric matrix built from derivatives describes the local shape. Its eigenvalues
//! are the strengths along the three (or two) natural directions of that shape, whatever
//! way the structure is turned in the volume.

/// Eigenvalues of a symmetric 2x2 matrix [[a, b], [b, c]], largest first.
///
/// Formula: `mean = (a + c) / 2`, `spread = sqrt(((a - c) / 2)^2 + b^2)`, and the two
/// values are `mean + spread` and `mean - spread`.
/// `mean` is the average of the diagonal; `spread` says how much the two directions
/// differ. Example: `a = 2, b = 1, c = 2` gives mean 2, spread 1, so 3 and 1.
///
/// Input that is not finite gives `[NaN, NaN]`.
pub fn eigenvalues_sym2(a: f32, b: f32, c: f32) -> [f32; 2] {
    if !(a.is_finite() && b.is_finite() && c.is_finite()) {
        return [f32::NAN; 2];
    }
    let mean = 0.5 * a + 0.5 * c;
    // `hypot(x, y)` is sqrt(x^2 + y^2) without overflow for large x or y.
    let spread = (0.5 * a - 0.5 * c).hypot(b);
    [mean + spread, mean - spread]
}

/// Eigenvalues of a symmetric 3x3 matrix (xx, yy, zz, xy, xz, yz), largest first.
///
/// This is the closed-form trigonometric method. The matrix is
/// `A = [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]]`.
///
/// Steps (another implementation, for example in a shader, should do exactly these):
/// 1. `scale` = largest absolute value of the six numbers. If `scale == 0`, all three
///    eigenvalues are 0. Else divide the six numbers by `scale` (keeps the squares in a
///    safe range).
/// 2. `q = (xx + yy + zz) / 3` (mean of the diagonal, also the mean of the eigenvalues).
/// 3. `dx = xx - q`, `dy = yy - q`, `dz = zz - q`.
/// 4. `p = sqrt((dx^2 + dy^2 + dz^2 + 2*(xy^2 + xz^2 + yz^2)) / 6)` (how far the
///    eigenvalues are spread around q). If `p == 0`, all three are `q * scale`.
/// 5. `B = (A - q*I) / p`: diagonal `dx/p, dy/p, dz/p`, off-diagonal `xy/p, xz/p, yz/p`.
/// 6. `r = det(B) / 2`, clamped to `[-1, 1]` (rounding can push it just outside), with
///    `det(B) = bxx*(byy*bzz - byz^2) - bxy*(bxy*bzz - byz*bxz) + bxz*(bxy*byz - byy*bxz)`.
/// 7. `phi = acos(r) / 3`, which lies in `[0, pi/3]`.
/// 8. `l1 = q + 2*p*cos(phi)` (largest), `l3 = q + 2*p*cos(phi + 2*pi/3)` (smallest),
///    `l2 = 3*q - l1 - l3` (middle), limited to `[l3, l1]` against rounding.
/// 9. Multiply `l1, l2, l3` by `scale`.
///
/// Why: subtracting q and dividing by p turns every matrix into one whose eigenvalues are
/// `2*cos(angle)` for three angles 120 degrees apart, so only one angle must be found.
/// Example: diagonal 1, 3, 2: q = 2, p = 0.577, det(B) = 0, phi = 30 degrees, so
/// l1 = 2 + 1.155*cos(30) = 3, l3 = 2 + 1.155*cos(150) = 1, l2 = 6 - 3 - 1 = 2.
///
/// The CPU does these steps in f64: when two eigenvalues are (almost) equal, `acos` near
/// +-1 magnifies rounding errors, and in f32 the two equal values can be wrong by a few
/// parts in 10 000 of `p * scale`.
///
/// Input that is not finite gives `[NaN, NaN, NaN]`.
pub fn eigenvalues_sym3(m: [f32; 6]) -> [f32; 3] {
    if !m.iter().all(|v| v.is_finite()) {
        return [f32::NAN; 3];
    }
    let scale = m.iter().fold(0.0f64, |s, &v| s.max((v as f64).abs()));
    if scale == 0.0 {
        return [0.0; 3];
    }
    let [xx, yy, zz, xy, xz, yz] = m.map(|v| v as f64 / scale);
    let q = (xx + yy + zz) / 3.0;
    let (dx, dy, dz) = (xx - q, yy - q, zz - q);
    // p^2 = (sum of the squares of all nine entries of A - q*I) / 6
    let p = ((dx * dx + dy * dy + dz * dz + 2.0 * (xy * xy + xz * xz + yz * yz)) / 6.0).sqrt();
    if p == 0.0 {
        return [(q * scale) as f32; 3];
    }
    let (bxx, byy, bzz) = (dx / p, dy / p, dz / p);
    let (bxy, bxz, byz) = (xy / p, xz / p, yz / p);
    // Determinant of B (rule for 3x3 matrices, first row expansion).
    let det = bxx * (byy * bzz - byz * byz) - bxy * (bxy * bzz - byz * bxz) + bxz * (bxy * byz - byy * bxz);
    let phi = (det / 2.0).clamp(-1.0, 1.0).acos() / 3.0;
    let l1 = q + 2.0 * p * phi.cos();
    let l3 = q + 2.0 * p * (phi + 2.0 * std::f64::consts::FRAC_PI_3).cos();
    // The three eigenvalues add up to the trace of A, which is 3*q.
    let l2 = (3.0 * q - l1 - l3).max(l3).min(l1);
    [(l1 * scale) as f32, (l2 * scale) as f32, (l3 * scale) as f32]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close<const N: usize>(got: [f32; N], want: [f32; N], tol: f32) {
        assert!((0..N).all(|i| (got[i] - want[i]).abs() <= tol), "got {got:?}, want {want:?}");
    }

    #[test]
    fn two_by_two() {
        close(eigenvalues_sym2(2.0, 1.0, 2.0), [3.0, 1.0], 1e-6);
        close(eigenvalues_sym2(-1.0, 0.0, 4.0), [4.0, -1.0], 1e-6);
        close(eigenvalues_sym2(5.0, 0.0, 5.0), [5.0, 5.0], 0.0);
        close(eigenvalues_sym2(0.0, 0.0, 0.0), [0.0, 0.0], 0.0);
        close(eigenvalues_sym2(0.0, -3.0, 0.0), [3.0, -3.0], 1e-6);
        assert!(eigenvalues_sym2(f32::NAN, 0.0, 1.0)[0].is_nan());
        assert!(eigenvalues_sym2(1.0, f32::INFINITY, 1.0)[1].is_nan());
    }

    #[test]
    fn three_by_three_by_hand() {
        // diagonal
        close(eigenvalues_sym3([1.0, 3.0, 2.0, 0.0, 0.0, 0.0]), [3.0, 2.0, 1.0], 1e-6);
        close(eigenvalues_sym3([-1.0, -3.0, -2.0, 0.0, 0.0, 0.0]), [-1.0, -2.0, -3.0], 1e-6);
        // 2x2 block plus one value
        close(eigenvalues_sym3([2.0, 2.0, 5.0, 1.0, 0.0, 0.0]), [5.0, 3.0, 1.0], 1e-6);
        close(eigenvalues_sym3([5.0, 2.0, 2.0, 0.0, 0.0, 1.0]), [5.0, 3.0, 1.0], 1e-6);
        // zero and identity
        close(eigenvalues_sym3([0.0; 6]), [0.0; 3], 0.0);
        close(eigenvalues_sym3([4.0, 4.0, 4.0, 0.0, 0.0, 0.0]), [4.0; 3], 0.0);
        close(eigenvalues_sym3([0.1, 0.1, 0.1, 0.0, 0.0, 0.0]), [0.1; 3], 1e-7);
    }

    #[test]
    fn repeated_eigenvalues() {
        // all ones: 3, 0, 0
        close(eigenvalues_sym3([1.0; 6]), [3.0, 0.0, 0.0], 1e-6);
        close(eigenvalues_sym3([3.0, 3.0, 3.0, 1.0, 1.0, 1.0]), [5.0, 2.0, 2.0], 1e-6);
        close(eigenvalues_sym3([3.0, 3.0, 3.0, -1.0, -1.0, -1.0]), [4.0, 4.0, 1.0], 1e-6);
        close(eigenvalues_sym3([2.0, 2.0, 1.0, 0.0, 0.0, 0.0]), [2.0, 2.0, 1.0], 1e-6);
    }

    #[test]
    fn very_small_very_large_and_not_finite() {
        let small = eigenvalues_sym3([1e-30, 3e-30, 2e-30, 0.0, 0.0, 0.0]);
        close(small.map(|v| v * 1e30), [3.0, 2.0, 1.0], 1e-5);
        let large = eigenvalues_sym3([1e30, 3e30, 2e30, 0.0, 0.0, 0.0]);
        close(large.map(|v| v * 1e-30), [3.0, 2.0, 1.0], 1e-5);
        assert!(eigenvalues_sym3([0.0, f32::NAN, 0.0, 0.0, 0.0, 0.0]).iter().all(|v| v.is_nan()));
    }

    /// For many mixed matrices: the order is right, and the sum and the sum of squares of
    /// the eigenvalues match the matrix (two numbers that do not change with rotation).
    #[test]
    fn invariants_hold() {
        let mut state = 12345u32;
        let mut next = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / (1u32 << 23) as f32 - 1.0
        };
        for _ in 0..2000 {
            let m = [next(), next(), next(), next(), next(), next()];
            let e = eigenvalues_sym3(m);
            assert!(e[0] >= e[1] && e[1] >= e[2], "{e:?}");
            let trace = m[0] + m[1] + m[2];
            let squares = m[0] * m[0] + m[1] * m[1] + m[2] * m[2] + 2.0 * (m[3] * m[3] + m[4] * m[4] + m[5] * m[5]);
            assert!((e.iter().sum::<f32>() - trace).abs() < 1e-5);
            assert!((e.iter().map(|v| v * v).sum::<f32>() - squares).abs() < 1e-4);
        }
    }
}
