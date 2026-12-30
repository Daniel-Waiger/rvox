//! A small random generator with a seed.

/// SplitMix64: a counter with a bit mixer behind it.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// The next 64 random bits (the published constants of SplitMix64).
    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = self.0;
        let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number from 0 to `n - 1` (0 for `n = 0`).
    #[inline]
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    /// A number from 0 up to, but not, 1.
    #[inline]
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Nearly a normal distribution with mean 0 and standard deviation 1: the sum of 12 numbers
    /// of [`unit`](Self::unit), less 6. (Without functions that differ in the last bit between
    /// systems.)
    pub fn bell(&mut self) -> f64 {
        (0..12).map(|_| self.unit()).sum::<f64>() - 6.0
    }

    /// The numbers 0 to `n - 1` in a random order (Fisher and Yates).
    pub fn permutation(&mut self, n: usize) -> Vec<u32> {
        let mut order: Vec<u32> = (0..n as u32).collect();
        for i in (1..n).rev() {
            order.swap(i, self.below(i as u64 + 1) as usize);
        }
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn published_numbers_and_a_permutation() {
        assert_eq!(Rng::new(0).next(), 0xE220_A839_7B1D_CDAF);
        let mut order = Rng::new(5).permutation(100);
        assert_ne!(order[..10], [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        order.sort_unstable();
        assert_eq!(order, (0..100).collect::<Vec<u32>>());
        let mut r = Rng::new(1);
        let v: Vec<f64> = (0..20_000).map(|_| r.bell()).collect();
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        let variance = v.iter().map(|a| (a - mean) * (a - mean)).sum::<f64>() / v.len() as f64;
        assert!(mean.abs() < 0.03 && (variance - 1.0).abs() < 0.03);
    }
}
