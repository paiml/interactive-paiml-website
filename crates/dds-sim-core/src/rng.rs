//! Deterministic `SplitMix64` PRNG and Knuth Poisson sampler for CC0 synthetic soccer generation.

/// Fast, deterministic `SplitMix64` generator (zero external dependencies).
#[derive(Clone, Debug)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Construct a generator from any 64-bit seed (maps `0` to a fixed non-zero constant).
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    /// Next uniformly distributed `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform `f64` in `[0.0, 1.0)`.
    pub fn next_f64(&mut self) -> f64 {
        let bits = self.next_u64() >> 11;
        (bits as f64) * (1.0 / 9_007_199_254_740_992.0)
    }

    /// Convert a raw `u64` into a uniform `f32` strictly in `[0.0, 1.0)` using the top 24 bits.
    #[inline]
    fn u64_to_unit_f32(raw: u64) -> f32 {
        ((raw >> 40) as f32) * (1.0_f32 / 16_777_216.0_f32)
    }

    /// Uniform `f32` in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        Self::u64_to_unit_f32(self.next_u64())
    }

    /// Uniform integer in `[0, bound)` (returns `0` if `bound == 0`).
    /// Computes the modulo in `u64` before narrowing so 32-bit (`wasm32`) and 64-bit hosts
    /// produce identical values regardless of high-32-bit entropy.
    pub fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        (self.next_u64() % (bound as u64)) as usize
    }

    /// Knuth Poisson sample for mean `lambda` clamped to `[0.05, 8.0]`, capped at `9` goals.
    pub fn next_poisson(&mut self, lambda: f64) -> u8 {
        let clamped = lambda.clamp(0.05, 8.0);
        let limit = (-clamped).exp();
        let mut k: u8 = 0;
        let mut prod = 1.0_f64;
        while k < 9 {
            let u = self.next_f64().max(1e-12);
            prod *= u;
            if prod <= limit {
                break;
            }
            k += 1;
        }
        k
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_sequences_and_bounds() {
        let mut a = SplitMix64::new(1208);
        let mut b = SplitMix64::new(1208);
        for _ in 0..32 {
            assert_eq!(a.next_u64(), b.next_u64());
        }

        let mut zero_seed = SplitMix64::new(0);
        for _ in 0..256 {
            let v = zero_seed.next_f32();
            assert!((0.0_f32..1.0_f32).contains(&v));
            assert!(v < 1.0_f32);
        }
        assert!((SplitMix64::u64_to_unit_f32(0) - 0.0_f32).abs() < f32::EPSILON);
        let max_f32 = SplitMix64::u64_to_unit_f32(u64::MAX);
        assert!((0.0_f32..1.0_f32).contains(&max_f32));
        assert!(max_f32 < 1.0_f32);
        assert_eq!(zero_seed.next_usize(0), 0);
        assert!(zero_seed.next_usize(11) < 11);

        let mut p_rng = SplitMix64::new(42);
        let mut sum = 0u32;
        for _ in 0..400 {
            let g = p_rng.next_poisson(1.54);
            assert!(g <= 9);
            sum += u32::from(g);
        }
        let mean = f64::from(sum) / 400.0;
        assert!((1.1..2.0).contains(&mean));

        // High lambda input (25.0) exercises the lambda.clamp(0.05, 8.0) cap and k == 9 upper bound.
        let mut hi = SplitMix64::new(7);
        let mut saw_cap_9 = false;
        for _ in 0..64 {
            let v = hi.next_poisson(25.0);
            assert!(v <= 9);
            if v == 9 {
                saw_cap_9 = true;
            }
        }
        assert!(saw_cap_9);
    }

    #[test]
    fn next_usize_matches_full_u64_modulo_across_32_and_64_bit() {
        let mut raw_rng = SplitMix64::new(1208);
        let raw = raw_rng.next_u64();
        assert_eq!(raw, 0x8799_1264_07A9_B0AA);
        assert!(raw > u64::from(u32::MAX));
        let truncated_32 = ((raw as u32) as usize) % 15;
        assert_eq!(truncated_32, 12);

        let mut usize_rng = SplitMix64::new(1208);
        assert_eq!(usize_rng.next_usize(15), 13);
    }

    #[test]
    fn zero_seed_maps_to_golden_constant() {
        let mut zero = SplitMix64::new(0);
        let mut golden = SplitMix64::new(0x9E37_79B9_7F4A_7C15);
        assert_eq!(zero.next_u64(), golden.next_u64());
    }

    #[test]
    fn next_f64_stays_in_half_open_unit_range() {
        let mut rng = SplitMix64::new(1208);
        for _ in 0..256 {
            let v = rng.next_f64();
            assert!((0.0..1.0).contains(&v));
        }
    }

    #[test]
    fn poisson_lower_clamp_matches_floor_lambda() {
        let mut below = SplitMix64::new(99);
        let mut floor = SplitMix64::new(99);
        for _ in 0..64 {
            assert_eq!(below.next_poisson(-5.0), floor.next_poisson(0.05));
        }
    }
}
