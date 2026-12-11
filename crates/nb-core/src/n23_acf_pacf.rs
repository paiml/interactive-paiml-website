//! N23 (`arima-acf-pacf-stationarity`): sample autocorrelation (ACF), partial
//! autocorrelation via Durbin-Levinson (PACF), first differencing and the Ljung-Box Q
//! statistic.
//!
//! Lags are 1-based: [`autocorrelation`] and [`partial_autocorrelation`] return
//! `max_lag` values where element `i` is the lag `i + 1` coefficient. Every invalid input
//! (empty, too short, non-finite, zero or oversized lag, constant series, singular
//! recursion, overflow) returns an [`AcfError`]; nothing panics.

/// Input or numeric failure of the ACF, PACF, differencing or Ljung-Box kernels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcfError {
    /// The series has no observations.
    Empty,
    /// The series has fewer observations than the operation needs.
    TooShort { need: usize, got: usize },
    /// A lag of zero was requested.
    ZeroLag,
    /// The requested lag is not smaller than the series length.
    LagTooLarge { lag: usize, len: usize },
    /// An observation is NaN or infinite.
    NonFinite { index: usize },
    /// The series has zero variance, so autocorrelations are undefined.
    ConstantSeries,
    /// The Durbin-Levinson recursion hit a zero or non-finite denominator.
    Singular,
    /// An intermediate or result value left the finite `f64` range.
    Overflow,
}

/// Validates `x` for a lag `lag` and returns its deviations from the mean and the
/// sum of squared deviations (`c0`).
fn centered(x: &[f64], lag: usize) -> Result<(Vec<f64>, f64), AcfError> {
    if lag == 0 {
        return Err(AcfError::ZeroLag);
    }
    if x.is_empty() {
        return Err(AcfError::Empty);
    }
    if let Some(index) = x.iter().position(|v| !v.is_finite()) {
        return Err(AcfError::NonFinite { index });
    }
    if lag >= x.len() {
        return Err(AcfError::LagTooLarge { lag, len: x.len() });
    }
    let mean = x.iter().sum::<f64>() / x.len() as f64;
    let dev: Vec<f64> = x.iter().map(|v| v - mean).collect();
    let c0: f64 = dev.iter().map(|d| d * d).sum();
    if !mean.is_finite() || !c0.is_finite() {
        return Err(AcfError::Overflow);
    }
    if c0 == 0.0 {
        return Err(AcfError::ConstantSeries);
    }
    Ok((dev, c0))
}

/// Sum of products of deviations at separation `k` (the unnormalised lag-`k` covariance).
fn lag_cov(dev: &[f64], k: usize) -> f64 {
    dev[k..].iter().zip(dev.iter()).map(|(a, b)| a * b).sum()
}

/// Sample autocorrelations `r_1..r_max_lag` of `x`.
pub fn autocorrelation(x: &[f64], max_lag: usize) -> Result<Vec<f64>, AcfError> {
    let (dev, c0) = centered(x, max_lag)?;
    Ok((1..=max_lag).map(|k| lag_cov(&dev, k) / c0).collect())
}

/// Durbin-Levinson recursion over autocorrelations `rho[0] = r_1, ..., rho[h-1] = r_h`.
/// Returns the partial autocorrelations `phi_{k,k}` for `k = 1..=h`.
fn durbin_levinson(rho: &[f64]) -> Result<Vec<f64>, AcfError> {
    let mut phi: Vec<f64> = Vec::with_capacity(rho.len());
    let mut pacf = Vec::with_capacity(rho.len());
    for k in 1..=rho.len() {
        let num = rho[k - 1]
            - phi
                .iter()
                .zip(rho[..k - 1].iter().rev())
                .map(|(p, r)| p * r)
                .sum::<f64>();
        let den = 1.0 - phi.iter().zip(rho.iter()).map(|(p, r)| p * r).sum::<f64>();
        let kk = num / den;
        if den == 0.0 || !kk.is_finite() {
            return Err(AcfError::Singular);
        }
        let mut next: Vec<f64> = phi
            .iter()
            .zip(phi.iter().rev())
            .map(|(p, q)| p - kk * q)
            .collect();
        next.push(kk);
        phi = next;
        pacf.push(kk);
    }
    Ok(pacf)
}

/// Partial autocorrelations `phi_{1,1}..phi_{h,h}` of `x` for `h = max_lag`.
pub fn partial_autocorrelation(x: &[f64], max_lag: usize) -> Result<Vec<f64>, AcfError> {
    let rho = autocorrelation(x, max_lag)?;
    durbin_levinson(&rho)
}

/// First differences `x[t] - x[t-1]`; the result has one element fewer than `x`.
pub fn difference(x: &[f64]) -> Result<Vec<f64>, AcfError> {
    if x.len() < 2 {
        return Err(AcfError::TooShort {
            need: 2,
            got: x.len(),
        });
    }
    if let Some(index) = x.iter().position(|v| !v.is_finite()) {
        return Err(AcfError::NonFinite { index });
    }
    let d: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect();
    if !d.iter().all(|v| v.is_finite()) {
        return Err(AcfError::Overflow);
    }
    Ok(d)
}

/// Ljung-Box Q statistic `n (n + 2) * sum_{k=1..h} r_k^2 / (n - k)` for `h = lag`.
pub fn ljung_box(x: &[f64], lag: usize) -> Result<f64, AcfError> {
    let rho = autocorrelation(x, lag)?;
    let n = x.len() as f64;
    let tail: f64 = rho
        .iter()
        .enumerate()
        .map(|(i, r)| r * r / (n - (i + 1) as f64))
        .sum();
    Ok(n * (n + 2.0) * tail)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: f64 = 1e-12;

    fn assert_close(got: &[f64], want: &[f64]) {
        assert_eq!(got.len(), want.len(), "length: {got:?}");
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < TOL, "got {got:?}, want {want:?}");
        }
    }

    #[test]
    fn acf_matches_hand_computed_values() {
        // mean 3, deviations [-2,-1,0,1,2], c0 = 10, cov1 = 4, cov2 = -1.
        let r = autocorrelation(&[1.0, 2.0, 3.0, 4.0, 5.0], 2).unwrap();
        assert_close(&r, &[0.4, -0.1]);
    }

    #[test]
    fn pacf_matches_hand_computed_values() {
        // phi_22 = (r2 - r1^2) / (1 - r1^2) = (-0.1 - 0.16) / 0.84 = -13/42.
        let p = partial_autocorrelation(&[1.0, 2.0, 3.0, 4.0, 5.0], 2).unwrap();
        assert_close(&p, &[0.4, -13.0 / 42.0]);
    }

    #[test]
    fn durbin_levinson_ar1_cuts_off_after_lag_one() {
        // rho_k = 0.5^k is an AR(1) with phi = 0.5: the PACF is exactly zero after lag 1.
        let p = durbin_levinson(&[0.5, 0.25, 0.125]).unwrap();
        assert_eq!(p, vec![0.5, 0.0, 0.0]);
    }

    #[test]
    fn durbin_levinson_ar2_cross_terms_vanish_at_lag_three() {
        // AR(2) with phi1 = 0.5, phi2 = 0.2: rho = [0.625, 0.5125, 0.38125].
        // phi_22 = 0.2 and the lag-3 PACF is zero, which checks the cross terms.
        let p = durbin_levinson(&[0.625, 0.5125, 0.38125]).unwrap();
        assert_close(&p, &[0.625, 0.2, 0.0]);
    }

    #[test]
    fn durbin_levinson_refuses_a_perfectly_correlated_pair() {
        assert_eq!(durbin_levinson(&[1.0, 1.0]), Err(AcfError::Singular));
    }

    #[test]
    fn ljung_box_matches_hand_computed_value() {
        // Q = 5 * 7 * (0.4^2 / 4 + 0.1^2 / 3) = 91/60.
        let q = ljung_box(&[1.0, 2.0, 3.0, 4.0, 5.0], 2).unwrap();
        assert!((q - 91.0 / 60.0).abs() < TOL, "{q}");
    }

    #[test]
    fn difference_is_first_order() {
        assert_eq!(difference(&[1.0, 2.0, 4.0, 8.0]), Ok(vec![1.0, 2.0, 4.0]));
    }

    #[test]
    fn difference_rejects_short_and_non_finite_input() {
        assert_eq!(difference(&[]), Err(AcfError::TooShort { need: 2, got: 0 }));
        assert_eq!(
            difference(&[1.0]),
            Err(AcfError::TooShort { need: 2, got: 1 })
        );
        assert_eq!(
            difference(&[0.0, f64::NAN]),
            Err(AcfError::NonFinite { index: 1 })
        );
        assert_eq!(difference(&[-1e308, 1e308]), Err(AcfError::Overflow));
    }

    #[test]
    fn zero_lag_is_refused_everywhere() {
        let x = [1.0, 2.0, 3.0];
        assert_eq!(autocorrelation(&x, 0), Err(AcfError::ZeroLag));
        assert_eq!(partial_autocorrelation(&x, 0), Err(AcfError::ZeroLag));
        assert_eq!(ljung_box(&x, 0), Err(AcfError::ZeroLag));
    }

    #[test]
    fn empty_series_is_refused() {
        assert_eq!(autocorrelation(&[], 1), Err(AcfError::Empty));
        assert_eq!(ljung_box(&[], 1), Err(AcfError::Empty));
    }

    #[test]
    fn lag_at_or_beyond_length_is_refused() {
        assert_eq!(
            autocorrelation(&[1.0, 2.0, 3.0], 3),
            Err(AcfError::LagTooLarge { lag: 3, len: 3 })
        );
        assert_eq!(
            ljung_box(&[1.0, 2.0, 3.0], usize::MAX),
            Err(AcfError::LagTooLarge {
                lag: usize::MAX,
                len: 3
            })
        );
    }

    #[test]
    fn nan_and_infinity_are_refused_with_their_index() {
        assert_eq!(
            autocorrelation(&[1.0, f64::NAN, 3.0], 1),
            Err(AcfError::NonFinite { index: 1 })
        );
        assert_eq!(
            partial_autocorrelation(&[1.0, f64::INFINITY], 1),
            Err(AcfError::NonFinite { index: 1 })
        );
    }

    #[test]
    fn constant_series_has_no_autocorrelation() {
        assert_eq!(
            autocorrelation(&[2.0, 2.0, 2.0], 1),
            Err(AcfError::ConstantSeries)
        );
        assert_eq!(
            ljung_box(&[2.0, 2.0, 2.0], 1),
            Err(AcfError::ConstantSeries)
        );
    }

    #[test]
    fn overflowing_mean_and_sum_of_squares_are_refused() {
        assert_eq!(autocorrelation(&[1e308, 1e308], 1), Err(AcfError::Overflow));
        assert_eq!(
            autocorrelation(&[1e200, -1e200, 1e200], 1),
            Err(AcfError::Overflow)
        );
    }
}
