//! Statistical transforms (`Identity`, `Bin`, `Boxplot`, `Summary`) and OLS regression.

/// Four supported grammar-of-graphics statistical transforms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatKind {
    Identity,
    Bin { bins: usize },
    Boxplot,
    Summary,
}

/// Histogram bin output from `StatKind::Bin`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BinBucket {
    pub x0: f64,
    pub x1: f64,
    pub count: usize,
}

/// Five-number Tukey boxplot statistics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxStats {
    pub min: f64,
    pub q1: f64,
    pub median: f64,
    pub q3: f64,
    pub max: f64,
}

/// Basic sample summary (`n`, `mean`, `std_dev`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SummaryStats {
    pub n: usize,
    pub mean: f64,
    pub std_dev: f64,
}

/// Ordinary least squares linear fit `y = intercept + slope * x` with Pearson `r` and `r2`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OlsFit {
    pub intercept: f64,
    pub slope: f64,
    pub r: f64,
    pub r2: f64,
}

/// Compute equal-width histogram bins over finite values.
pub fn compute_bins(values: &[f64], bins: usize) -> Vec<BinBucket> {
    let k = bins.max(1);
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() {
        return Vec::new();
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in &finite {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let span = if hi > lo { hi - lo } else { 1.0 };
    let width = span / (k as f64);
    let mut counts = vec![0usize; k];
    for v in finite {
        let idx = (((v - lo) / width).floor() as usize).min(k - 1);
        counts[idx] += 1;
    }
    counts
        .into_iter()
        .enumerate()
        .map(|(i, count)| BinBucket {
            x0: lo + (i as f64) * width,
            x1: lo + ((i + 1) as f64) * width,
            count,
        })
        .collect()
}

/// Clamp `v` into `[lo, hi]` without pulling `core::fmt::float` panic-formatting tables.
pub fn clamp_f64(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Sort finite `f64` values ascending via compact insertion sort (avoids std quicksort bloat in WASM).
pub fn sort_f64_asc(vals: &mut [f64]) {
    for i in 1..vals.len() {
        let key = vals[i];
        let mut j = i;
        while j > 0 && vals[j - 1] > key {
            vals[j] = vals[j - 1];
            j -= 1;
        }
        vals[j] = key;
    }
}

fn quantile_sorted(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    if n == 1 {
        return sorted[0];
    }
    let pos = clamp_f64(p, 0.0, 1.0) * ((n - 1) as f64);
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(n - 1);
    let frac = pos - (lo as f64);
    sorted[lo] + frac * (sorted[hi] - sorted[lo])
}

/// Compute Tukey 5-number boxplot summary over finite values.
pub fn compute_boxplot(values: &[f64]) -> Option<BoxStats> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sort_f64_asc(&mut sorted);
    Some(BoxStats {
        min: sorted[0],
        q1: quantile_sorted(&sorted, 0.25),
        median: quantile_sorted(&sorted, 0.50),
        q3: quantile_sorted(&sorted, 0.75),
        max: sorted[sorted.len() - 1],
    })
}

/// Compute sample count, mean, and unbiased standard deviation (`n - 1` denominator).
pub fn compute_summary(values: &[f64]) -> SummaryStats {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let n = finite.len();
    if n == 0 {
        return SummaryStats {
            n: 0,
            mean: 0.0,
            std_dev: 0.0,
        };
    }
    let mean = finite.iter().sum::<f64>() / (n as f64);
    if n == 1 {
        return SummaryStats {
            n: 1,
            mean,
            std_dev: 0.0,
        };
    }
    let ss: f64 = finite.iter().map(|v| (v - mean) * (v - mean)).sum();
    SummaryStats {
        n,
        mean,
        std_dev: (ss / ((n - 1) as f64)).sqrt(),
    }
}

/// Compute OLS regression `y = intercept + slope * x` and Pearson correlation `r`.
pub fn compute_ols(xs: &[f64], ys: &[f64]) -> Option<OlsFit> {
    let n = xs.len().min(ys.len());
    if n < 2 {
        return None;
    }
    let nf = n as f64;
    let mx = xs[..n].iter().sum::<f64>() / nf;
    let my = ys[..n].iter().sum::<f64>() / nf;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    let mut sxy = 0.0;
    for i in 0..n {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
    }
    if sxx <= 1e-15 {
        return None;
    }
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let r = if syy > 1e-15 {
        clamp_f64(sxy / (sxx * syy).sqrt(), -1.0, 1.0)
    } else {
        0.0
    };
    Some(OlsFit {
        intercept,
        slope,
        r,
        r2: r * r,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bin_boxplot_summary_and_ols_work() {
        assert!(compute_bins(&[], 4).is_empty());
        let flat = compute_bins(&[5.0, 5.0], 2);
        assert_eq!(flat[0].count, 2);
        let bins = compute_bins(&[0.0, 1.0, 2.0, 3.0, 4.0], 2);
        assert_eq!(bins.len(), 2);
        assert_eq!((bins[0].count, bins[1].count), (2, 3));
        let edge = compute_bins(&[0.0, 4.0], 2);
        assert_eq!((edge[0].count, edge[1].count), (1, 1));
        assert!(compute_bins(&[f64::NAN], 3).is_empty());
        let one = compute_bins(&[0.0, 2.0], 0);
        assert_eq!(one.len(), 1);
        assert!(one[0].x0.abs() < 1e-9);
        assert!((one[0].x1 - 2.0).abs() < 1e-9);
        assert_eq!(one[0].count, 2);

        assert!(compute_boxplot(&[]).is_none());
        assert!(compute_boxplot(&[f64::NAN]).is_none());
        let single = compute_boxplot(&[7.0]).expect("single");
        assert!((single.median - 7.0).abs() < 1e-9);
        let bx = compute_boxplot(&[5.0, 1.0, 4.0, 2.0, 3.0]).expect("box");
        assert!((bx.q1 - 2.0).abs() < 1e-9);
        assert!((bx.median - 3.0).abs() < 1e-9);
        assert!((bx.q3 - 4.0).abs() < 1e-9);
        assert_eq!(clamp_f64(-1.0, 0.0, 1.0), 0.0);
        assert_eq!(clamp_f64(2.0, 0.0, 1.0), 1.0);

        assert_eq!(compute_summary(&[]).n, 0);
        assert!((compute_summary(&[4.0]).std_dev).abs() < 1e-9);
        let sm = compute_summary(&[2.0, 4.0, 6.0]);
        assert!((sm.mean - 4.0).abs() < 1e-9);
        assert!((sm.std_dev - 2.0).abs() < 1e-9);

        assert!(compute_ols(&[1.0], &[2.0]).is_none());
        assert!(compute_ols(&[1.0, 1.0], &[2.0, 3.0]).is_none());
        let short = compute_ols(&[1.0, 2.0, 3.0], &[3.0, 5.0]).expect("short");
        assert!((short.intercept - 1.0).abs() < 1e-9);
        assert!((short.slope - 2.0).abs() < 1e-9);
        let flat_y = compute_ols(&[1.0, 2.0], &[5.0, 5.0]).expect("flat y");
        assert!((flat_y.r).abs() < 1e-9);
        let fit = compute_ols(&[1.0, 2.0, 3.0], &[3.0, 5.0, 7.0]).expect("fit");
        assert!((fit.intercept - 1.0).abs() < 1e-9);
        assert!((fit.slope - 2.0).abs() < 1e-9);
        assert!((fit.r - 1.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod ipw_499_stats_pins {
    use super::*;

    #[test]
    fn ols_boxplot_and_bin_edges_pinned_by_hand() {
        let ols = compute_ols(&[1.0, 2.0, 3.0], &[3.0, 1.0, 2.0]).expect("ols");
        assert!((ols.intercept - 3.0).abs() < 1e-9);
        assert!((ols.slope + 0.5).abs() < 1e-9);
        assert!((ols.r + 0.5).abs() < 1e-9);
        assert!((ols.r2 - 0.25).abs() < 1e-9);
        let bx = compute_boxplot(&[4.0, 1.0, 3.0, 2.0]).expect("box");
        assert!((bx.min - 1.0).abs() < 1e-9);
        assert!((bx.q1 - 1.75).abs() < 1e-9);
        assert!((bx.median - 2.5).abs() < 1e-9);
        assert!((bx.q3 - 3.25).abs() < 1e-9);
        assert!((bx.max - 4.0).abs() < 1e-9);
        let bins = compute_bins(&[0.0, 3.3, 3.4, 5.1, 10.0], 3);
        assert_eq!(bins.len(), 3);
        assert_eq!((bins[0].count, bins[1].count, bins[2].count), (2, 2, 1));
        assert!((bins[0].x1 - 10.0 / 3.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod ipw_890_ols_guards {
    use super::*;

    #[test]
    fn ols_sxx_guard_4_4e_minus_8_none_4_58e_minus_8_fit() {
        // xs [0, d] gives sxx = d^2 / 2: d = 4.4e-8 gives 9.68e-16 (below 1e-15), d = 4.58e-8 gives 1.04882e-15 (above).
        assert!(compute_ols(&[0.0, 4.4e-8], &[0.0, 1.0]).is_none());
        let above = compute_ols(&[0.0, 4.58e-8], &[0.0, 1.0]).expect("sxx above 1e-15");
        // slope = 1 / d, about 2.18e7; r = 1 because ys is collinear with xs.
        assert!((above.slope * 4.58e-8 - 1.0).abs() < 1e-9);
        assert!((above.r - 1.0).abs() < 1e-9);
    }

    #[test]
    fn ols_syy_guard_4_4e_minus_8_r_zero_4_58e_minus_8_r_one() {
        // xs [1, 2] with ys [0, d] gives syy = d^2 / 2: d = 4.4e-8 gives 9.68e-16 (below 1e-15), d = 4.58e-8 gives 1.04882e-15 (above).
        let flat = compute_ols(&[1.0, 2.0], &[0.0, 4.4e-8]).expect("syy below 1e-15");
        assert!(flat.r.abs() < 1e-9);
        let tilt = compute_ols(&[1.0, 2.0], &[0.0, 4.58e-8]).expect("syy above 1e-15");
        assert!((tilt.r - 1.0).abs() < 1e-9);
    }
}
