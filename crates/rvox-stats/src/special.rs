//! Special functions that turn a test statistic into a p-value.
//!
//! All are written here, in `f64`: no external mathematics library is used.

use std::f64::consts::{PI, SQRT_2};

/// Upper limit of the loops below. They normally stop after a few tens of steps.
const MAX_ITERATIONS: u32 = 1_000_000;

/// Natural logarithm of the gamma function, `ln Γ(x)`, for `x > 0`.
///
/// What it is: the gamma function is the factorial extended to all positive numbers,
/// `Γ(n) = (n - 1)!` for whole `n` (so `Γ(10) = 9! = 362880`). It is needed to compute the
/// chi-square probability. The logarithm is used because `Γ` itself soon becomes too large
/// for a computer number.
///
/// How it is computed, in two steps:
/// 1. Because `Γ(x + 1) = x * Γ(x)`, a small `x` is moved up to `y = x + k >= 10`, and the
///    factors are removed again: `ln Γ(x) = ln Γ(y) - ln(x * (x+1) * ... * (y-1))`.
/// 2. For a large `y` Stirling's series is very accurate:
///    `ln Γ(y) = (y - 1/2) ln y - y + ln(2π)/2 + 1/(12y) - 1/(360y³) + 1/(1260y⁵)
///    - 1/(1680y⁷) + 1/(1188y⁹) - ...`
///
/// Returns NaN for `x <= 0` or NaN, and infinity for infinity.
pub fn ln_gamma(x: f64) -> f64 {
    if x.is_nan() || x <= 0.0 {
        return f64::NAN;
    }
    if x.is_infinite() {
        return f64::INFINITY;
    }
    // Step 1: move up to y >= 10 and remember the product of the skipped factors.
    let mut y = x;
    let mut product = 1.0;
    while y < 10.0 {
        product *= y;
        y += 1.0;
    }
    // Step 2: Stirling's series. The first term left out is below 1e-13 for y >= 10.
    let r = 1.0 / y;
    let r2 = r * r;
    let tail = r * (1.0 / 12.0 + r2 * (-1.0 / 360.0 + r2 * (1.0 / 1260.0 + r2 * (-1.0 / 1680.0 + r2 / 1188.0))));
    (y - 0.5) * y.ln() - y + 0.5 * (2.0 * PI).ln() + tail - product.ln()
}

/// The regularised upper incomplete gamma function `Q(a, x)`, for `a > 0` and `x >= 0`.
///
/// What it is: take the bell-like curve `t^(a-1) * e^(-t)` from `t = 0` to infinity. `Q(a, x)`
/// is the share of its area that lies to the right of `x`: 1 at `x = 0`, falling to 0 for
/// large `x`. It is the building block of the chi-square p-value and of the error function.
/// Example: `Q(1, x) = e^(-x)`.
///
/// Two ways to compute it, each used where it converges quickly: a series when `x < a + 1`,
/// a continued fraction otherwise. Returns NaN for arguments outside the domain.
pub fn gamma_q(a: f64, x: f64) -> f64 {
    if a.is_nan() || x.is_nan() || a <= 0.0 || a.is_infinite() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return 1.0;
    }
    if x.is_infinite() {
        return 0.0;
    }
    let q = if x < a + 1.0 { 1.0 - gamma_p_series(a, x) } else { gamma_q_fraction(a, x) };
    q.clamp(0.0, 1.0)
}

/// The common factor `x^a * e^(-x) / Γ(a)` of the series and of the continued fraction.
/// It is computed through logarithms so that no intermediate number overflows.
fn gamma_factor(a: f64, x: f64) -> f64 {
    (a * x.ln() - x - ln_gamma(a)).exp()
}

/// The lower part `P(a, x) = 1 - Q(a, x)` (area to the LEFT of `x`) by its series:
/// `P = factor * (1/a + x/(a(a+1)) + x²/(a(a+1)(a+2)) + ...)`, `factor = x^a e^(-x) / Γ(a)`.
/// Each term is the previous one times `x / (a + n)`; when `x < a + 1` the terms shrink
/// quickly and the sum stops when a new term no longer changes it.
fn gamma_p_series(a: f64, x: f64) -> f64 {
    let mut term = 1.0 / a;
    let mut sum = term;
    let mut denominator = a;
    for _ in 0..MAX_ITERATIONS {
        denominator += 1.0;
        term *= x / denominator;
        sum += term;
        if term.abs() <= sum.abs() * 1e-17 {
            return sum * gamma_factor(a, x);
        }
    }
    log::warn!("incomplete gamma series did not converge (a = {a}, x = {x})");
    sum * gamma_factor(a, x)
}

/// `Q(a, x)` by the continued fraction (a fraction whose denominator holds another fraction,
/// and so on):
/// `Q = factor / (x+1-a - 1(1-a) / (x+3-a - 2(2-a) / (x+5-a - ...)))`,
/// `factor = x^a e^(-x) / Γ(a)`.
/// It is evaluated from the top down with Lentz's method: every step multiplies the result
/// by a correction `delta`; the loop stops when `delta` is 1 to computer precision.
fn gamma_q_fraction(a: f64, x: f64) -> f64 {
    // A number that stands for zero and can still be divided by.
    const TINY: f64 = 1e-300;
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / TINY;
    let mut d = 1.0 / if b.abs() < TINY { TINY } else { b };
    let mut h = d;
    for i in 1..MAX_ITERATIONS {
        let n = f64::from(i);
        let numerator = -n * (n - a);
        b += 2.0;
        d = numerator * d + b;
        if d.abs() < TINY {
            d = TINY;
        }
        c = b + numerator / c;
        if c.abs() < TINY {
            c = TINY;
        }
        d = 1.0 / d;
        let delta = d * c;
        h *= delta;
        if (delta - 1.0).abs() <= 2.0 * f64::EPSILON {
            return h * gamma_factor(a, x);
        }
    }
    log::warn!("incomplete gamma fraction did not converge (a = {a}, x = {x})");
    h * gamma_factor(a, x)
}

/// Chance that a chi-square variable with `df` degrees of freedom is larger than `x`:
/// `P(X > x) = Q(df/2, x/2)` with [`gamma_q`].
///
/// Why: the Kruskal-Wallis statistic H behaves, when the groups do not really differ, roughly
/// like a chi-square variable with "number of groups - 1" degrees of freedom. The result is
/// then the p-value. Example: with 2 degrees of freedom it is `e^(-x/2)`, so `x = 9.85` gives
/// about 0.0073. `x <= 0` gives 1. NaN `x` or `df <= 0` gives NaN.
pub fn chi_square_sf(x: f64, df: f64) -> f64 {
    if x.is_nan() || df.is_nan() || df <= 0.0 || df.is_infinite() {
        return f64::NAN;
    }
    if x <= 0.0 {
        return 1.0;
    }
    gamma_q(df / 2.0, x / 2.0)
}

/// The complementary error function `erfc(x) = 2/√π * (area under e^(-t²) right of x)`.
///
/// It is computed from the incomplete gamma function: for `x >= 0`, `erfc(x) = Q(1/2, x²)`;
/// for negative `x` the curve is symmetric, so `erfc(x) = 2 - erfc(-x)`. Computing the right
/// tail directly (not as `1 - something`) keeps very small values exact, for example
/// `erfc(5.66) = 1.2e-15` does not become 0.
pub fn erfc(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x < 0.0 { 2.0 - gamma_q(0.5, x * x) } else { gamma_q(0.5, x * x) }
}

/// Chance that a standard normal variable (bell curve with mean 0 and width 1) is larger
/// than `z`: `P(Z > z) = erfc(z / √2) / 2`.
///
/// Why: the Mann-Whitney test with tied values turns its statistic into such a `z` value.
/// Examples: `z = 0` gives 0.5; `z = 1.96` gives 0.025.
pub fn normal_sf(z: f64) -> f64 {
    0.5 * erfc(z / SQRT_2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close_rel(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol * b.abs(), "{a} is not {b}");
    }

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} is not {b}");
    }

    #[test]
    fn ln_gamma_known_values() {
        close(ln_gamma(0.5), PI.sqrt().ln(), 1e-13);
        close(ln_gamma(1.0), 0.0, 1e-13);
        close(ln_gamma(2.0), 0.0, 1e-13);
        close(ln_gamma(1.5), -0.12078223763524543, 1e-13);
        close(ln_gamma(10.0), 362880f64.ln(), 1e-12);
        close(ln_gamma(33.3), 82.60372358165495, 1e-11);
        close(ln_gamma(100.0), 359.1342053695754, 1e-11);
        close(ln_gamma(170.0), 701.437263808737, 1e-10);
        // Every whole and half number of the required range, against the recurrence.
        let mut x = 0.5;
        while x < 169.0 {
            close(ln_gamma(x + 1.0) - ln_gamma(x), x.ln(), 1e-10);
            x += 0.5;
        }
        assert!(ln_gamma(0.0).is_nan() && ln_gamma(-1.0).is_nan() && ln_gamma(f64::NAN).is_nan());
        assert_eq!(ln_gamma(f64::INFINITY), f64::INFINITY);
        assert!(ln_gamma(5e-324).is_finite());
    }

    #[test]
    fn gamma_q_known_values() {
        for x in [0.1, 0.5, 1.0, 1.9, 2.0, 2.1, 5.0, 20.0, 100.0] {
            // Q(1, x) = e^-x and Q(2, x) = (1 + x) e^-x.
            close_rel(gamma_q(1.0, x), (-x).exp(), 1e-12);
            close_rel(gamma_q(2.0, x), (1.0 + x) * (-x).exp(), 1e-12);
        }
        // The two methods meet at x = a + 1.
        for a in [0.5, 1.0, 2.5, 10.0, 50.0] {
            close(1.0 - gamma_p_series(a, a + 1.0), gamma_q_fraction(a, a + 1.0), 1e-11);
        }
        assert_eq!(gamma_q(2.0, 0.0), 1.0);
        assert_eq!(gamma_q(2.0, f64::INFINITY), 0.0);
        assert!(gamma_q(0.0, 1.0).is_nan() && gamma_q(1.0, -1.0).is_nan() && gamma_q(f64::NAN, 1.0).is_nan());
        assert!(gamma_q(f64::INFINITY, 1.0).is_nan() && gamma_q(1.0, f64::NAN).is_nan());
    }

    #[test]
    fn chi_square_known_values() {
        close(chi_square_sf(3.841458820694124, 1.0), 0.05, 1e-12);
        close(chi_square_sf(5.991464547107979, 2.0), 0.05, 1e-12);
        for x in [0.01, 0.5, 2.0, 9.846153846153847, 30.0, 200.0] {
            close_rel(chi_square_sf(x, 2.0), (-x / 2.0).exp(), 1e-12);
        }
        close_rel(chi_square_sf(0.5, 3.0), 0.9188914116546758, 1e-12);
        close_rel(chi_square_sf(30.0, 3.0), 1.3800570312932547e-06, 1e-11);
        close_rel(chi_square_sf(30.0, 4.0), 4.8944371280292126e-06, 1e-11);
        close(chi_square_sf(11.0705, 5.0), 0.04999995542804365, 1e-11);
        assert_eq!(chi_square_sf(0.0, 3.0), 1.0);
        assert_eq!(chi_square_sf(-1.0, 3.0), 1.0);
        assert_eq!(chi_square_sf(f64::INFINITY, 3.0), 0.0);
        assert!(chi_square_sf(1.0, 0.0).is_nan() && chi_square_sf(f64::NAN, 2.0).is_nan());
    }

    #[test]
    fn erfc_against_reference_values() {
        // Reference values from the C library of the system.
        let table = [
            (0.1, 0.8875370839817152),
            (0.5, 0.4795001221869535),
            (1.0, 0.15729920705028513),
            (1.2, 0.08968602177036465),
            (1.25, 0.07709987174354177),
            (2.0, 0.004677734981047265),
            (3.0, 2.2090496998585438e-05),
            (5.0, 1.5374597944280351e-12),
            (10.0, 2.088487583762545e-45),
            (20.0, 5.3958656116079005e-176),
            (-1.0, 1.842700792949715),
            (-3.0, 1.9999779095030015),
        ];
        for (x, want) in table {
            close_rel(erfc(x), want, 1e-12);
        }
        assert_eq!(erfc(0.0), 1.0);
        assert_eq!(erfc(1e-200), 1.0);
        assert_eq!(erfc(f64::INFINITY), 0.0);
        assert_eq!(erfc(f64::NEG_INFINITY), 2.0);
        assert!(erfc(f64::NAN).is_nan());
    }

    #[test]
    fn normal_tail() {
        close(normal_sf(1.959963984540054), 0.025, 1e-12);
        assert_eq!(normal_sf(0.0), 0.5);
        close(normal_sf(1.0), 0.15865525393145707, 1e-13);
        close(normal_sf(-2.0), 0.9772498680518208, 1e-13);
        close_rel(normal_sf(8.0), 6.220960574271819e-16, 1e-12);
        close_rel(normal_sf(30.0), 4.906713927148764e-198, 1e-11);
        assert!(normal_sf(f64::NAN).is_nan());
    }
}
