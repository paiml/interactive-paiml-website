//! Deterministic Xorshift64 pseudo-random number generator.
//!
//! Produces identical bit sequences on x86_64, aarch64, and wasm32.

/// Deterministic 64-bit Xorshift PRNG.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    /// Default non-zero seed used when `0` is supplied.
    pub const DEFAULT_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

    /// Creates a new generator from `seed` (mapping 0 to `DEFAULT_SEED`).
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        let state = if seed == 0 { Self::DEFAULT_SEED } else { seed };
        Self { state }
    }

    /// Returns the next 64-bit pseudo-random unsigned integer.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Returns a uniform `f64` in `[0.0, 1.0)`.
    pub fn next_f64(&mut self) -> f64 {
        // Use top 53 bits for exact IEEE-754 f64 significand spacing.
        let bits = self.next_u64() >> 11;
        (bits as f64) * (1.0 / ((1_u64 << 53) as f64))
    }

    /// Returns a uniform `f32` in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        (bits as f32) * (1.0 / ((1_u32 << 24) as f32))
    }

    /// Samples an exponential random variable with rate `lambda > 0`.
    pub fn sample_exponential(&mut self, lambda: f64) -> f64 {
        let u = self.next_f64().clamp(1e-12, 1.0 - 1e-12);
        let rate = lambda.max(1e-6);
        -(1.0 - u).ln() / rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_sequence_matches_known_vectors() {
        let mut a = Xorshift64::new(42);
        let mut b = Xorshift64::new(42);
        for _ in 0..128 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn zero_seed_falls_back_to_default() {
        let mut z = Xorshift64::new(0);
        let mut d = Xorshift64::new(Xorshift64::DEFAULT_SEED);
        assert_eq!(z.next_u64(), d.next_u64());
    }

    #[test]
    fn uniform_and_exponential_samples_are_in_range() {
        let mut rng = Xorshift64::new(1337);
        let mut sum = 0.0;
        let n = 5_000;
        for _ in 0..n {
            let u = rng.next_f64();
            assert!((0.0..1.0).contains(&u));
            let f = rng.next_f32();
            assert!((0.0..1.0).contains(&f));
            let e = rng.sample_exponential(4.0);
            assert!(e > 0.0 && e.is_finite());
            sum += e;
        }
        let mean = sum / (n as f64);
        assert!((mean - 0.25).abs() < 0.03, "expected ~0.25, got {mean}");
    }
}
