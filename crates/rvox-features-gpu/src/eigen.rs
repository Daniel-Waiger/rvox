//! Rust twin of the eigenvalue functions in `derive.wgsl`, in `f32` like the shader.
//!
//! A shader cannot run in a unit test on a machine without a graphics card, so the same
//! steps are written here and tested against matrices with known answers. Change both
//! together. It is compiled for tests only.

/// Eigenvalues of the symmetric 2x2 matrix `[[a, b], [b, c]]`, largest first.
///
/// Formula: `m = (a + c) / 2` (mean of the diagonal), `d = sqrt(((a - c) / 2)^2 + b^2)`
/// (how much the two directions differ), answers `m + d` and `m - d`. They are the strengths
/// along the two main directions of the structure. Example: `a = 2, b = 1, c = 2` gives
/// `m = 2, d = 1`, so 3 and 1.
pub(crate) fn eigen2(a: f32, b: f32, c: f32) -> [f32; 2] {
    let m = 0.5 * (a + c);
    let h = 0.5 * (a - c);
    let d = (h * h + b * b).sqrt();
    [m + d, m - d]
}

/// Eigenvalues of the symmetric 3x3 matrix `[xx, yy, zz, xy, xz, yz]`, largest first.
///
/// Formula (trigonometric method, the steps of `rvox_features::eigenvalues_sym3`):
/// `q = (xx + yy + zz) / 3` is the mean of the diagonal; `p = sqrt(sum of the squares of all
/// nine entries of (A - q I) / 6)` is the spread around it; `B = (A - q I) / p`;
/// `phi = acos(det(B) / 2) / 3`; the answers are `q + 2 p cos(phi)`,
/// `q + 2 p cos(phi + 2 pi / 3)` (smallest) and `3 q` minus these two (middle).
/// Example: diagonal 1, 3, 2 gives `q = 2`, `p = 0.577`, `det(B) = 0`, so 3, 2, 1.
pub(crate) fn eigen3(m: [f32; 6]) -> [f32; 3] {
    let big = m.iter().fold(0.0f32, |s, v| s.max(v.abs()));
    if big < 1.2e-38 {
        return [0.0; 3];
    }
    let [xx, yy, zz, xy, xz, yz] = m.map(|v| v / big);
    let q = (xx + yy + zz) / 3.0;
    let (dx, dy, dz) = (xx - q, yy - q, zz - q);
    let p = ((dx * dx + dy * dy + dz * dz + 2.0 * (xy * xy + xz * xz + yz * yz)) / 6.0).sqrt();
    if p == 0.0 {
        return [q * big; 3];
    }
    let (bxx, byy, bzz) = (dx / p, dy / p, dz / p);
    let (bxy, bxz, byz) = (xy / p, xz / p, yz / p);
    let det = bxx * (byy * bzz - byz * byz) - bxy * (bxy * bzz - byz * bxz) + bxz * (bxy * byz - byy * bxz);
    let phi = (det / 2.0).clamp(-1.0, 1.0).acos() / 3.0;
    let l1 = q + 2.0 * p * phi.cos();
    let l3 = q + 2.0 * p * (phi + 2.094_395_1).cos();
    let l2 = (3.0 * q - l1 - l3).min(l1).max(l3);
    [l1 * big, l2 * big, l3 * big]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close<const N: usize>(got: [f32; N], want: [f32; N], tol: f32) {
        assert!((0..N).all(|i| (got[i] - want[i]).abs() <= tol), "got {got:?}, want {want:?}");
    }

    #[test]
    fn two_by_two() {
        close(eigen2(2.0, 1.0, 2.0), [3.0, 1.0], 1e-6);
        close(eigen2(-1.0, 0.0, 4.0), [4.0, -1.0], 1e-6);
        close(eigen2(0.0, -3.0, 0.0), [3.0, -3.0], 1e-6);
        close(eigen2(0.0, 0.0, 0.0), [0.0, 0.0], 0.0);
        close(eigen2(5.0, 0.0, 5.0), [5.0, 5.0], 0.0);
    }

    #[test]
    fn three_by_three_by_hand() {
        close(eigen3([1.0, 3.0, 2.0, 0.0, 0.0, 0.0]), [3.0, 2.0, 1.0], 1e-6);
        close(eigen3([-1.0, -3.0, -2.0, 0.0, 0.0, 0.0]), [-1.0, -2.0, -3.0], 1e-6);
        // A 2x2 block (values 3 and 1) plus one separate value, at each position.
        close(eigen3([2.0, 2.0, 5.0, 1.0, 0.0, 0.0]), [5.0, 3.0, 1.0], 1e-5);
        close(eigen3([2.0, 5.0, 2.0, 0.0, 1.0, 0.0]), [5.0, 3.0, 1.0], 1e-5);
        close(eigen3([5.0, 2.0, 2.0, 0.0, 0.0, 1.0]), [5.0, 3.0, 1.0], 1e-5);
    }

    #[test]
    fn zero_and_identity_matrices() {
        close(eigen3([0.0; 6]), [0.0; 3], 0.0);
        close(eigen3([1e-40; 6]), [0.0; 3], 0.0);
        close(eigen3([4.0, 4.0, 4.0, 0.0, 0.0, 0.0]), [4.0; 3], 0.0);
        close(eigen3([-0.1, -0.1, -0.1, 0.0, 0.0, 0.0]), [-0.1; 3], 1e-7);
    }

    #[test]
    fn repeated_eigenvalues_stay_accurate() {
        // In f32 two equal values can be off by some 1e-4 of the spread; the tolerance of
        // the contract is 1e-3.
        close(eigen3([1.0; 6]), [3.0, 0.0, 0.0], 2e-3);
        close(eigen3([3.0, 3.0, 3.0, 1.0, 1.0, 1.0]), [5.0, 2.0, 2.0], 2e-3);
        close(eigen3([3.0, 3.0, 3.0, -1.0, -1.0, -1.0]), [4.0, 4.0, 1.0], 2e-3);
        close(eigen3([2.0, 2.0, 1.0, 0.0, 0.0, 0.0]), [2.0, 2.0, 1.0], 2e-3);
    }

    /// Compare with the CPU reference (which works in f64) on many matrices, including
    /// rotated ones with two equal values, the hardest case for f32.
    #[test]
    fn agrees_with_the_cpu_reference() {
        let mut state = 12345u32;
        let mut next = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / (1u32 << 23) as f32 - 1.0
        };
        let mut worst = 0.0f32;
        let mut compare = |m: [f32; 6]| {
            let got = eigen3(m);
            assert!(got[0] >= got[1] && got[1] >= got[2], "{m:?} {got:?}");
            let want = rvox_features::eigenvalues_sym3(m);
            for i in 0..3 {
                worst = worst.max((got[i] - want[i]).abs());
            }
        };
        for _ in 0..5000 {
            compare([next(), next(), next(), next(), next(), next()]);
            // l1 * I + (l2 - l1) * v v^T has the value l1 twice, for any unit vector v.
            let v = [next(), next(), next()];
            let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-3);
            let v = [v[0] / n, v[1] / n, v[2] / n];
            let (l, d) = (next(), next());
            compare([
                l + d * v[0] * v[0],
                l + d * v[1] * v[1],
                l + d * v[2] * v[2],
                d * v[0] * v[1],
                d * v[0] * v[2],
                d * v[1] * v[2],
            ]);
        }
        assert!(worst < 1e-3, "largest difference {worst}");
    }
}
