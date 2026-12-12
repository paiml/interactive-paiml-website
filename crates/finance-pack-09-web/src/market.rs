//! Seeded synthetic randomness: the same sample paths on every machine, with no market data.

/// Deterministic standard normal draws (SplitMix64 and Box-Muller).
pub fn normals(seed: u64, count: usize) -> Vec<f64> {
    let mut state = seed;
    let mut uniform = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 11) as f64 + 0.5) / (1_u64 << 53) as f64
    };
    (0..count)
        .map(|_| {
            let radius = (-2.0 * uniform().ln()).sqrt();
            radius * (2.0 * std::f64::consts::PI * uniform()).cos()
        })
        .collect()
}

/// `paths` rows of `len` draws. Odd rows mirror the row before, so every column averages zero.
pub fn mirrored_rows(seed: u64, paths: usize, len: usize) -> Vec<Vec<f64>> {
    let draws = normals(seed, paths.div_ceil(2) * len);
    (0..paths)
        .map(|i| {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            let start = i / 2 * len;
            draws[start..start + len].iter().map(|z| sign * z).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_are_repeatable_and_look_standard_normal() {
        let z = normals(7, 20_000);
        assert_eq!(z[..50], normals(7, 50)[..]);
        assert_ne!(z[..50], normals(8, 50)[..]);
        let n = z.len() as f64;
        let mean = z.iter().sum::<f64>() / n;
        let var = z.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
        assert!(mean.abs() < 0.03 && (var - 1.0).abs() < 0.04);
        let tail = z.iter().filter(|x| x.abs() > 1.96).count() as f64 / n;
        assert!((0.04..0.06).contains(&tail), "{tail}");
    }

    #[test]
    fn mirrored_rows_cancel() {
        let rows = mirrored_rows(3, 4, 5);
        assert_eq!(rows.len(), 4);
        for i in 0..5 {
            assert_eq!(rows[0][i], -rows[1][i]);
            assert_ne!(rows[0][i], rows[2][i]);
        }
    }

    #[test]
    fn odd_path_count_takes_one_more_pair() {
        let single = mirrored_rows(3, 1, 5);
        assert_eq!(single.len(), 1);
        assert_eq!(single[0], normals(3, 5));

        let rows = mirrored_rows(3, 3, 5);
        assert_eq!(rows.len(), 3);
        let draws = normals(3, 10);
        assert_eq!(rows[0], draws[0..5]);
        assert_eq!(rows[2], draws[5..10]);
        for i in 0..5 {
            assert_eq!(rows[1][i], -rows[0][i]);
        }
    }
}
