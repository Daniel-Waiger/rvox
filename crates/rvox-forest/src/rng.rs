//! A small seeded random generator (SplitMix64).

/// SplitMix64: a counter that advances by a fixed step, followed by a bit mixer.
/// The same start value always gives the same numbers.
pub(crate) struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The generator of tree number `tree`. It depends only on `(seed, tree)`, never on
    /// which thread trains the tree or in which order.
    ///
    /// Formula: `start = first number of SplitMix64(seed), with the bits of `tree` flipped
    /// into it (XOR)`. In words: the seed is scrambled first, then the tree number is mixed
    /// in, so that neighbouring seeds and neighbouring trees give unrelated sequences.
    pub fn for_tree(seed: u64, tree: u32) -> Self {
        let key = Self::new(seed).next_u64();
        Self::new(key ^ u64::from(tree))
    }

    /// The next 64 random bits.
    ///
    /// Formula (the published SplitMix64 constants): `state += G`, then `z = state`,
    /// `z = (z ^ (z >> 30)) * A`, `z = (z ^ (z >> 27)) * B`, result `z ^ (z >> 31)`.
    /// `^` is bit-wise XOR, `>>` shifts the bits to the right, all sums and products wrap
    /// around at 2^64. In words: a counter moves by a fixed odd step `G`, and the counter
    /// value is scrambled so that the outputs look random.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A random whole number in `0..n` (`n` must be at least 1).
    ///
    /// Formula: `floor(r * n / 2^64)`, where `r` is a random number in `0..2^64`.
    /// In words: `r / 2^64` is a random fraction between 0 and 1; times `n` and cut to a
    /// whole number it picks one of `n` places. Example: fraction 0.5, `n = 10` gives 5.
    /// Some places are favoured by less than `n / 2^64`, which does not matter here.
    pub fn below(&mut self, n: usize) -> usize {
        debug_assert!(n > 0);
        ((u128::from(self.next_u64()) * n as u128) >> 64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_sequence_of_seed_zero() {
        let mut r = SplitMix64::new(0);
        assert_eq!(r.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(r.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    }

    #[test]
    fn below_stays_in_range_and_reaches_every_value() {
        let mut r = SplitMix64::new(7);
        let mut seen = [0u32; 5];
        for _ in 0..5000 {
            seen[r.below(5)] += 1;
        }
        assert!(seen.iter().all(|&c| (850..1150).contains(&c)), "{seen:?}");
        assert_eq!(r.below(1), 0);
    }

    #[test]
    fn trees_and_seeds_differ() {
        let first = |s, t| SplitMix64::for_tree(s, t).next_u64();
        assert_eq!(first(1, 0), first(1, 0));
        assert_ne!(first(1, 0), first(1, 1));
        assert_ne!(first(1, 0), first(2, 0));
        assert_ne!(first(1, 1), first(2, 1));
    }
}
