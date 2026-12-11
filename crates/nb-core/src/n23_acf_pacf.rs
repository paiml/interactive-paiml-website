//! N23 (`arima-acf-pacf-stationarity`): sample ACF, PACF (Durbin-Levinson),
//! first differencing and the Ljung-Box Q statistic. Lags are 1-based: element `i`
//! of an ACF or PACF result is lag `i + 1`. Invalid input returns an [`AcfError`].

/// Failure of an ACF, PACF, differencing or Ljung-Box kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcfError {
    Empty,
    TooShort { need: usize, got: usize },
    ZeroLag,
    LagTooLarge { lag: usize, len: usize },
    NonFinite { index: usize },
    ConstantSeries,
    Singular,
    Overflow,
}

fn first_non_finite(x: &[f64]) -> Result<(), AcfError> {
    match x.iter().position(|v| !v.is_finite()) {
        Some(index) => Err(AcfError::NonFinite { index }),
        None => Ok(()),
    }
}

/// Validates `x` for `lag`; returns mean-deviations scaled to max magnitude 1 and their
/// sum of squares. Scaling cancels in the ACF ratios and avoids underflow.
fn centered(x: &[f64], lag: usize) -> Result<(Vec<f64>, f64), AcfError> {
    if lag == 0 {
        return Err(AcfError::ZeroLag);
    }
    if x.is_empty() {
        return Err(AcfError::Empty);
    }
    first_non_finite(x)?;
    if lag >= x.len() {
        return Err(AcfError::LagTooLarge { lag, len: x.len() });
    }
    if x.iter().all(|v| *v == x[0]) {
        return Err(AcfError::ConstantSeries);
    }
    let mean = x.iter().sum::<f64>() / x.len() as f64;
    let dev: Vec<f64> = x.iter().map(|v| v - mean).collect();
    if !mean.is_finite() || !dev.iter().all(|d| d.is_finite()) {
        return Err(AcfError::Overflow);
    }
    let scale = dev.iter().fold(0.0_f64, |m, d| m.max(d.abs()));
    let scaled: Vec<f64> = dev.iter().map(|d| d / scale).collect();
    let c0: f64 = scaled.iter().map(|d| d * d).sum();
    Ok((scaled, c0))
}

/// Sample autocorrelations `r_1..r_max_lag` of `x`.
pub fn autocorrelation(x: &[f64], max_lag: usize) -> Result<Vec<f64>, AcfError> {
    let (dev, c0) = centered(x, max_lag)?;
    let cov = |k: usize| -> f64 { dev[k..].iter().zip(&dev).map(|(a, b)| a * b).sum() };
    Ok((1..=max_lag).map(|k| cov(k) / c0).collect())
}

/// Durbin-Levinson over `rho[i] = r_{i+1}`; returns `phi_{k,k}` for `k = 1..=h`.
fn durbin_levinson(rho: &[f64]) -> Result<Vec<f64>, AcfError> {
    let mut phi: Vec<f64> = Vec::with_capacity(rho.len());
    let mut pacf = Vec::with_capacity(rho.len());
    for k in 1..=rho.len() {
        let head: f64 = phi
            .iter()
            .zip(rho[..k - 1].iter().rev())
            .map(|(p, r)| p * r)
            .sum();
        let den = 1.0 - phi.iter().zip(rho).map(|(p, r)| p * r).sum::<f64>();
        let kk = (rho[k - 1] - head) / den;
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
    durbin_levinson(&autocorrelation(x, max_lag)?)
}

/// First differences `x[t] - x[t-1]`.
pub fn difference(x: &[f64]) -> Result<Vec<f64>, AcfError> {
    let got = x.len();
    if got < 2 {
        return Err(AcfError::TooShort { need: 2, got });
    }
    first_non_finite(x)?;
    let d: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect();
    if !d.iter().all(|v| v.is_finite()) {
        return Err(AcfError::Overflow);
    }
    Ok(d)
}

/// Ljung-Box Q = n(n+2) * sum_{k=1..h} r_k^2 / (n - k), with `h = lag`.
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
    use AcfError as E;

    fn close(got: &[f64], want: &[f64]) {
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-12, "got {got:?}, want {want:?}");
        }
    }

    #[test]
    fn hand_computed_values() {
        // mean 3, c0 = 10, cov1 = 4, cov2 = -1; phi_22 = (-0.1 - 0.16) / 0.84 = -13/42;
        // Q = 5 * 7 * (0.16 / 4 + 0.01 / 3) = 91/60.
        let x = [1.0, 2.0, 3.0, 4.0, 5.0];
        close(&autocorrelation(&x, 2).unwrap(), &[0.4, -0.1]);
        let p = partial_autocorrelation(&x, 2).unwrap();
        close(&p, &[0.4, -13.0 / 42.0]);
        assert!((ljung_box(&x, 2).unwrap() - 91.0 / 60.0).abs() < 1e-12);
    }

    #[test]
    fn tiny_scale_series_is_not_misclassified() {
        // Deviations are ~1e-170, so their squares underflow; scaling keeps the ratios.
        // Scaled deviations are [-1, 0, 1]: rho_1 = 0, rho_2 = -1/2.
        let x = [1e-170, 2e-170, 3e-170];
        close(&autocorrelation(&x, 2).unwrap(), &[0.0, -0.5]);
    }

    #[test]
    fn durbin_levinson_cutoffs_and_cross_terms() {
        // AR(1), phi = 0.5: PACF cuts off after lag 1 (exact in binary).
        let ar1 = durbin_levinson(&[0.5, 0.25, 0.125]);
        assert_eq!(ar1, Ok(vec![0.5, 0.0, 0.0]));
        // AR(2), phi1 = 0.5, phi2 = 0.2: phi_22 = 0.2 and lag-3 PACF is 0 (cross terms).
        let ar2 = durbin_levinson(&[0.625, 0.5125, 0.38125]).unwrap();
        close(&ar2, &[0.625, 0.2, 0.0]);
        assert_eq!(durbin_levinson(&[1.0, 1.0]), Err(E::Singular));
    }

    #[test]
    fn first_difference() {
        assert_eq!(difference(&[1.0, 2.0, 4.0, 8.0]), Ok(vec![1.0, 2.0, 4.0]));
        // Shortest valid input: one difference.
        assert_eq!(difference(&[1.0, 2.0]), Ok(vec![1.0]));
    }

    #[test]
    fn autocorrelation_at_len_minus_one() {
        // mean 2, deviations [-1, 0, 1], c0 = 2: r_1 = 0/2 = 0, r_2 = -1/2 = -0.5.
        assert_eq!(autocorrelation(&[1.0, 2.0, 3.0], 2), Ok(vec![0.0, -0.5]));
    }

    #[test]
    fn invalid_input_table() {
        let nan = E::NonFinite { index: 1 };
        let cases: Vec<(Vec<f64>, usize, E)> = vec![
            (vec![1.0, 2.0, 3.0], 0, E::ZeroLag),
            (vec![], 1, E::Empty),
            (vec![1.0, f64::NAN, 3.0], 1, nan),
            (vec![1.0, f64::INFINITY], 1, nan),
            (vec![1.0, 2.0, 3.0], 3, E::LagTooLarge { lag: 3, len: 3 }),
            (vec![2.0, 2.0, 2.0], 1, E::ConstantSeries),
            (vec![0.1, 0.1, 0.1], 1, E::ConstantSeries),
            (vec![1e308, 1.5e308], 1, E::Overflow),
            (vec![-1.7e308, 1.7e308, 1.7e308], 1, E::Overflow),
        ];
        for (x, lag, want) in cases {
            assert_eq!(autocorrelation(&x, lag), Err(want));
            assert_eq!(partial_autocorrelation(&x, lag), Err(want));
            assert_eq!(ljung_box(&x, lag), Err(want));
        }
    }

    #[test]
    fn difference_invalid_input_table() {
        let short = |got| E::TooShort { need: 2, got };
        let cases: Vec<(Vec<f64>, E)> = vec![
            (vec![], short(0)),
            (vec![1.0], short(1)),
            (vec![0.0, f64::NAN], E::NonFinite { index: 1 }),
            (vec![-1e308, 1e308], E::Overflow),
        ];
        for (x, want) in cases {
            assert_eq!(difference(&x), Err(want));
        }
    }
}
