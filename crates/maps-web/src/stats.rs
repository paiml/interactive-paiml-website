//! Zero-allocation `[u64; 76]` bitset brushing, numerator/denominator ratio aggregation,
//! Freedman-Diaconis fixed-edge histograms, `SummaryStats`, and Pearson r / Spearman rho.

/// Maximum number of hex cells supported by the `[u64; 76]` bitset (`76 * 64 = 4864 >= 4807`).
pub const BITSET_WORDS: usize = 76;
pub const BITSET_CAPACITY: usize = BITSET_WORDS * 64;

/// Fixed-size zero-allocation cell selection bitset (`608` bytes on stack).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrushBitset {
    words: [u64; BITSET_WORDS],
}

impl Default for BrushBitset {
    fn default() -> Self {
        Self::new()
    }
}

impl BrushBitset {
    pub const fn new() -> Self {
        Self {
            words: [0u64; BITSET_WORDS],
        }
    }

    pub fn set(&mut self, idx: usize) {
        if idx < BITSET_CAPACITY {
            self.words[idx >> 6] |= 1u64 << (idx & 63);
        }
    }

    pub fn clear(&mut self, idx: usize) {
        if idx < BITSET_CAPACITY {
            self.words[idx >> 6] &= !(1u64 << (idx & 63));
        }
    }

    pub fn toggle(&mut self, idx: usize) {
        if idx < BITSET_CAPACITY {
            self.words[idx >> 6] ^= 1u64 << (idx & 63);
        }
    }

    pub fn contains(&self, idx: usize) -> bool {
        idx < BITSET_CAPACITY && (self.words[idx >> 6] & (1u64 << (idx & 63))) != 0
    }

    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    pub fn clear_all(&mut self) {
        self.words = [0u64; BITSET_WORDS];
    }
}

/// Exact numerator/denominator ratio aggregation (`sum(num) / sum(den)`),
/// skipping entries where either value is non-finite or `den <= 0.0` (or unselected when brush active).
pub fn aggregate_ratio(
    numerators: &[f32],
    denominators: &[f32],
    brush: Option<&BrushBitset>,
) -> f32 {
    let n = numerators.len().min(denominators.len());
    let mut sum_num = 0.0_f64;
    let mut sum_den = 0.0_f64;
    for i in 0..n {
        if let Some(b) = brush {
            if !b.is_empty() && !b.contains(i) {
                continue;
            }
        }
        let num = numerators[i];
        let den = denominators[i];
        if num.is_finite() && den.is_finite() && den > 0.0 {
            sum_num += f64::from(num);
            sum_den += f64::from(den);
        }
    }
    if sum_den > 0.0 {
        (sum_num / sum_den) as f32
    } else {
        f32::NAN
    }
}

/// Summary statistics over a lens slice (optionally filtered by a `BrushBitset`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SummaryStats {
    pub n_valid: usize,
    pub n_missing: usize,
    pub weighted_mean: f32,
    pub median: f32,
    pub q25: f32,
    pub q75: f32,
    pub iqr: f32,
    pub national_ref: f32,
}

/// Compute `SummaryStats` over `values` with optional `weights`, `brush`, and `national_ref`.
pub fn compute_summary(
    values: &[f32],
    weights: Option<&[f32]>,
    brush: Option<&BrushBitset>,
    national_ref: f32,
) -> SummaryStats {
    let mut valid = Vec::with_capacity(values.len());
    let mut n_missing = 0usize;
    let mut w_sum = 0.0_f64;
    let mut vw_sum = 0.0_f64;

    for (i, &v) in values.iter().enumerate() {
        if let Some(b) = brush {
            if !b.is_empty() && !b.contains(i) {
                continue;
            }
        }
        if v.is_finite() {
            valid.push(v);
            let w = weights
                .and_then(|ws| ws.get(i).copied())
                .filter(|w| w.is_finite() && *w > 0.0)
                .unwrap_or(1.0);
            w_sum += f64::from(w);
            vw_sum += f64::from(v) * f64::from(w);
        } else {
            n_missing += 1;
        }
    }

    if valid.is_empty() {
        return SummaryStats {
            n_valid: 0,
            n_missing,
            weighted_mean: f32::NAN,
            median: f32::NAN,
            q25: f32::NAN,
            q75: f32::NAN,
            iqr: f32::NAN,
            national_ref,
        };
    }

    valid.sort_by(f32::total_cmp);
    let q25 = quantile_sorted(&valid, 0.25);
    let median = quantile_sorted(&valid, 0.50);
    let q75 = quantile_sorted(&valid, 0.75);
    SummaryStats {
        n_valid: valid.len(),
        n_missing,
        weighted_mean: (vw_sum / w_sum) as f32,
        median,
        q25,
        q75,
        iqr: q75 - q25,
        national_ref,
    }
}

fn quantile_sorted(sorted: &[f32], q: f64) -> f32 {
    let n = sorted.len();
    if n == 1 {
        return sorted[0];
    }
    let pos = q.clamp(0.0, 1.0) * (n - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = (pos - lo as f64) as f32;
    sorted[lo] + (sorted[hi] - sorted[lo]) * frac
}

/// Fixed-edge histogram sized by the Freedman-Diaconis rule (`h = 2 * IQR * n^(-1/3)`).
#[derive(Debug, Clone, PartialEq)]
pub struct Histogram {
    pub edges: Vec<f32>,
    pub counts: Vec<u32>,
    pub n_missing: u32,
}

impl Histogram {
    /// Compute fixed bin edges across a multi-year pooled domain using Freedman-Diaconis.
    pub fn fixed_edges(domain_values: &[f32]) -> Vec<f32> {
        let mut valid: Vec<f32> = domain_values
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect();
        if valid.is_empty() {
            return vec![0.0, 1.0];
        }
        valid.sort_by(f32::total_cmp);
        let lo = valid[0];
        let hi = valid[valid.len() - 1];
        let span = hi - lo;
        if span <= 1e-9 {
            return vec![lo, lo + 1.0];
        }
        let iqr = quantile_sorted(&valid, 0.75) - quantile_sorted(&valid, 0.25);
        let n_bins = if iqr > 1e-9 {
            let h = 2.0 * f64::from(iqr) * (valid.len() as f64).powf(-1.0 / 3.0);
            ((f64::from(span) / h).ceil() as usize).clamp(4, 24)
        } else {
            ((valid.len() as f64).log2().ceil() as usize + 1).clamp(4, 24)
        };
        let mut edges = Vec::with_capacity(n_bins + 1);
        for i in 0..=n_bins {
            edges.push(lo + span * (i as f32 / n_bins as f32));
        }
        edges
    }

    /// Bin `values` into precomputed fixed `edges`, optionally filtered by `brush`.
    pub fn from_fixed_edges(edges: Vec<f32>, values: &[f32], brush: Option<&BrushBitset>) -> Self {
        let n_bins = edges.len().saturating_sub(1).max(1);
        let mut counts = vec![0u32; n_bins];
        let mut n_missing = 0u32;
        let lo = edges[0];
        let hi = edges[edges.len() - 1];
        let span = (hi - lo).max(1e-9);

        for (i, &v) in values.iter().enumerate() {
            if let Some(b) = brush {
                if !b.is_empty() && !b.contains(i) {
                    continue;
                }
            }
            if !v.is_finite() {
                n_missing += 1;
                continue;
            }
            let frac = ((v - lo) / span).clamp(0.0, 1.0);
            let idx = ((frac * n_bins as f32).floor() as usize).min(n_bins - 1);
            counts[idx] += 1;
        }
        Self {
            edges,
            counts,
            n_missing,
        }
    }
}

/// Pairwise correlation summary at the coarsest common spatial unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Correlation {
    pub n_pairs: usize,
    pub pearson_r: f32,
    pub spearman_rho: f32,
    pub state_level_aligned: bool,
}

/// Compute Pearson `r` and Spearman `rho` over paired slices, ignoring non-finite pairs.
pub fn compute_correlation(xs: &[f32], ys: &[f32], state_level_aligned: bool) -> Correlation {
    let n = xs.len().min(ys.len());
    let mut px = Vec::with_capacity(n);
    let mut py = Vec::with_capacity(n);
    for i in 0..n {
        if xs[i].is_finite() && ys[i].is_finite() {
            px.push(f64::from(xs[i]));
            py.push(f64::from(ys[i]));
        }
    }
    let n_pairs = px.len();
    if n_pairs < 2 {
        return Correlation {
            n_pairs,
            pearson_r: f32::NAN,
            spearman_rho: f32::NAN,
            state_level_aligned,
        };
    }
    let pearson_r = pearson_f64(&px, &py) as f32;
    let rx = average_ranks(&px);
    let ry = average_ranks(&py);
    let spearman_rho = pearson_f64(&rx, &ry) as f32;
    Correlation {
        n_pairs,
        pearson_r,
        spearman_rho,
        state_level_aligned,
    }
}

fn pearson_f64(xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len() as f64;
    let mx = xs.iter().sum::<f64>() / n;
    let my = ys.iter().sum::<f64>() / n;
    let mut num = 0.0;
    let mut dx2 = 0.0;
    let mut dy2 = 0.0;
    for (&x, &y) in xs.iter().zip(ys.iter()) {
        let dx = x - mx;
        let dy = y - my;
        num += dx * dy;
        dx2 += dx * dx;
        dy2 += dy * dy;
    }
    let den = (dx2 * dy2).sqrt();
    if den <= 1e-12 {
        f64::NAN
    } else {
        (num / den).clamp(-1.0, 1.0)
    }
}

fn average_ranks(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| values[a].total_cmp(&values[b]));
    let mut ranks = vec![0.0_f64; n];
    let mut i = 0;
    while i < n {
        let mut j = i + 1;
        while j < n && (values[order[j]] - values[order[i]]).abs() <= 1e-12 {
            j += 1;
        }
        let avg_rank = 0.5 * (i + j - 1) as f64 + 1.0;
        for &idx in &order[i..j] {
            ranks[idx] = avg_rank;
        }
        i = j;
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitset_operations_and_bounds() {
        let mut bs = BrushBitset::default();
        assert!(bs.is_empty());
        assert_eq!(bs.count(), 0);
        bs.set(0);
        bs.set(4806);
        bs.set(BITSET_CAPACITY + 10); // out-of-bounds ignored
        assert!(!bs.is_empty());
        assert!(bs.contains(0) && bs.contains(4806));
        assert!(!bs.contains(BITSET_CAPACITY + 10));
        assert_eq!(bs.count(), 2);

        bs.toggle(0);
        assert!(!bs.contains(0));
        bs.toggle(BITSET_CAPACITY + 1); // out-of-bounds ignored
        bs.clear(4806);
        bs.clear(BITSET_CAPACITY + 1);
        assert!(bs.is_empty());

        bs.set(17);
        bs.clear_all();
        assert!(bs.is_empty());
    }

    #[test]
    fn ratio_aggregation_and_summary_stats() {
        let nums = [10.0, 30.0, f32::NAN, 20.0];
        let dens = [100.0, 200.0, 50.0, 0.0];
        // Valid pairs: (10/100) + (30/200) -> 40 / 300 (None and Some(&empty_brush))
        let empty_bs = BrushBitset::new();
        let r = aggregate_ratio(&nums, &dens, None);
        assert!((r - (40.0 / 300.0)).abs() < 1e-5);
        assert!((aggregate_ratio(&nums, &dens, Some(&empty_bs)) - r).abs() < 1e-5);

        // Brushed subset: only index 1 -> 30 / 200 = 0.15
        let mut bs = BrushBitset::new();
        bs.set(1);
        let rb = aggregate_ratio(&nums, &dens, Some(&bs));
        assert!((rb - 0.15).abs() < 1e-5);

        // Empty denominator -> NaN
        assert!(aggregate_ratio(&[1.0], &[0.0], None).is_nan());

        // SummaryStats with weights, missing, empty brush, and single-element quantile
        let vals = [10.0, 20.0, 30.0, 40.0, f32::NAN];
        let wts = [1.0, 2.0, 3.0, 4.0, 5.0];
        let s = compute_summary(&vals, Some(&wts), Some(&empty_bs), 25.0);
        assert_eq!(s.n_valid, 4);
        assert_eq!(s.n_missing, 1);
        assert!((s.weighted_mean - 30.0).abs() < 1e-5);
        assert!((s.median - 25.0).abs() < 1e-5);
        assert!((s.iqr - 15.0).abs() < 1e-5);

        // Brushed single element + all-missing case
        let sb = compute_summary(&vals, None, Some(&bs), 25.0);
        assert_eq!(sb.n_valid, 1);
        assert!((sb.median - 20.0).abs() < 1e-5);

        let sm = compute_summary(&[f32::NAN], None, None, 0.0);
        assert_eq!(sm.n_valid, 0);
        assert_eq!(sm.n_missing, 1);
        assert!(sm.median.is_nan());
    }

    #[test]
    fn histogram_freedman_diaconis_and_correlations() {
        let data: Vec<f32> = (0..100).map(|i| i as f32).collect();
        let edges = Histogram::fixed_edges(&data);
        assert!(edges.len() >= 5 && edges.len() <= 25);

        let mut bs = BrushBitset::new();
        bs.set(0);
        bs.set(99);
        let empty_bs = BrushBitset::new();
        let h_none = Histogram::from_fixed_edges(edges.clone(), &[0.0, 50.0, 99.0, f32::NAN], None);
        assert_eq!(h_none.counts.iter().sum::<u32>(), 3);
        let h_all = Histogram::from_fixed_edges(
            edges.clone(),
            &[0.0, 50.0, 99.0, f32::NAN],
            Some(&empty_bs),
        );
        assert_eq!(h_all.counts.iter().sum::<u32>(), 3);
        assert_eq!(h_all.n_missing, 1);
        let h_brush = Histogram::from_fixed_edges(edges, &data, Some(&bs));
        assert_eq!(h_brush.counts.iter().sum::<u32>(), 2);

        // Edge cases: empty, constant, and zero-IQR (ties) fallback
        assert_eq!(Histogram::fixed_edges(&[f32::NAN]), vec![0.0, 1.0]);
        assert_eq!(Histogram::fixed_edges(&[5.0, 5.0]), vec![5.0, 6.0]);
        let zero_iqr = Histogram::fixed_edges(&[1.0, 1.0, 1.0, 1.0, 1.0, 10.0]);
        assert!(zero_iqr.len() >= 5);

        // Correlations: monotonic + ties + degenerate + insufficient pairs
        let c = compute_correlation(
            &[1.0, 2.0, 2.0, 4.0, f32::NAN],
            &[10.0, 20.0, 20.0, 80.0, 5.0],
            true,
        );
        assert_eq!(c.n_pairs, 4);
        assert!(c.state_level_aligned);
        assert!(c.pearson_r > 0.9);
        assert!((c.spearman_rho - 1.0).abs() < 1e-5);

        let c_const = compute_correlation(&[5.0, 5.0, 5.0], &[1.0, 2.0, 3.0], false);
        assert!(c_const.pearson_r.is_nan());

        let c_short = compute_correlation(&[1.0], &[2.0], false);
        assert_eq!(c_short.n_pairs, 1);
        assert!(c_short.pearson_r.is_nan());
    }
}

#[cfg(test)]
mod ipw622_fd_spearman_pins {
    use super::*;

    fn close(actual: f32, expected: f32) -> bool {
        (actual - expected).abs() < 1e-4
    }

    #[test]
    fn fixed_edges_over_zero_to_99_give_five_uniform_bins() {
        let data: Vec<f32> = (0..=99).map(|i| i as f32).collect();
        let edges = Histogram::fixed_edges(&data);
        assert_eq!(edges.len(), 6);
        let expected = [0.0, 19.8, 39.6, 59.4, 79.2, 99.0];
        assert!(edges.iter().zip(expected).all(|(g, w)| close(*g, w)));
    }

    #[test]
    fn fixed_edges_interpolated_quartiles_set_bin_count() {
        // q25 = 10, q75 = 40 + 0.25 * 10 = 42.5, IQR = 32.5, span / h = 125 / 32.5 = 3.85 -> 4 bins
        // floor or nearest-rank quartiles give IQR 30 and 5 bins
        let data = [0.0, 10.0, 10.0, 20.0, 30.0, 40.0, 50.0, 125.0];
        let edges = Histogram::fixed_edges(&data);
        let expected = [0.0, 31.25, 62.5, 93.75, 125.0];
        assert_eq!(edges.len(), 5);
        assert!(edges.iter().zip(expected).all(|(g, w)| close(*g, w)));
    }

    #[test]
    fn spearman_exact_value_without_ties() {
        // d^2 sum = 26, rho = 1 - 6 * 26 / (5 * 24) = -0.3
        let xs = [1.0, 2.0, 3.0, 4.0, 5.0];
        let ys = [5.0, 1.0, 4.0, 2.0, 3.0];
        let c = compute_correlation(&xs, &ys, false);
        assert!(close(c.spearman_rho, -0.3));
    }

    #[test]
    fn spearman_tied_x_uses_average_ranks() {
        let xs = [1.0, 2.0, 2.0, 4.0];
        let ys = [1.0, 2.0, 3.0, 4.0];
        let c = compute_correlation(&xs, &ys, false);
        assert!(close(c.spearman_rho, 3.0 / 10.0_f32.sqrt()));
    }
}

#[cfg(test)]
mod fd_clamp_pins {
    use super::*;

    // Sorted [0,1,1,1,1,2,2,hi]: n = 8, q25 = 1, q75 = 2, IQR = 1, so h = 1
    // and the raw bin count is ceil(hi). Test inputs sit at x.5 so ceil is safe.
    fn bins_for_span(hi: f32) -> usize {
        let data = [0.0, 1.0, 1.0, 1.0, 1.0, 2.0, 2.0, hi];
        Histogram::fixed_edges(&data).len() - 1
    }

    #[test]
    fn raw_three_clamps_up_to_four() {
        assert_eq!(bins_for_span(2.5), 4);
    }

    #[test]
    fn raw_four_stays_four() {
        assert_eq!(bins_for_span(3.5), 4);
    }

    #[test]
    fn raw_twenty_three_stays_twenty_three() {
        assert_eq!(bins_for_span(22.5), 23);
    }

    #[test]
    fn raw_twenty_four_stays_twenty_four() {
        assert_eq!(bins_for_span(23.5), 24);
    }

    #[test]
    fn raw_twenty_five_clamps_to_twenty_four() {
        assert_eq!(bins_for_span(24.5), 24);
    }

    #[test]
    fn raw_forty_one_clamps_to_twenty_four() {
        assert_eq!(bins_for_span(40.5), 24);
    }
}

#[cfg(test)]
mod bitset_weight_pins {
    use super::*;

    fn close(actual: f32, expected: f32) -> bool {
        (actual - expected).abs() < 1e-4
    }

    #[test]
    fn bitset_index_4863_in_range_is_set_and_cleared() {
        let mut bs = BrushBitset::new();
        bs.set(4863);
        assert!(bs.contains(4863));
        assert_eq!(bs.count(), 1);
        bs.toggle(4863);
        assert!(!bs.contains(4863));
        bs.set(4863);
        bs.clear(4863);
        assert!(bs.is_empty());
    }

    #[test]
    fn bitset_index_4864_at_capacity_is_a_no_op() {
        let mut bs = BrushBitset::new();
        bs.set(4863);
        bs.set(4864);
        assert!(!bs.contains(4864));
        assert_eq!(bs.count(), 1);
        bs.toggle(4864);
        bs.clear(4864);
        assert!(bs.contains(4863));
        assert_eq!(bs.count(), 1);
    }

    #[test]
    fn zero_weight_falls_back_to_one() {
        let s = compute_summary(&[10.0, 20.0], Some(&[0.0, 1.0]), None, 0.0);
        assert!(close(s.weighted_mean, 15.0));
    }

    #[test]
    fn small_positive_weight_is_used_as_given() {
        let s = compute_summary(&[10.0, 20.0], Some(&[0.5, 1.0]), None, 0.0);
        assert!(close(s.weighted_mean, 50.0 / 3.0));
    }
}
