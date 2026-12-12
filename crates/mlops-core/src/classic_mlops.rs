//! Classic MLOps Pre-Flight: Serving SLA Queueing (Little's Law + Kingman p99),
//! Data Drift (PSI / KS / ECE + label delay), Class Imbalance Cost-Matrix + exact step-function AP,
//! and A/B Power + CUPED + SRM chi-squared.

/// Serving SLA queueing analysis (Little's Law + Kingman's VUT p99 approximation).
#[derive(Clone, Debug, PartialEq)]
pub struct ServingSlaReport {
    pub utilization_rho: f64,
    pub mean_queue_ms: f64,
    pub mean_total_ms: f64,
    pub p99_ms: f64,
    pub littles_law_wip: f64,
    pub saturated: bool,
}

/// Compute Little's Law & Kingman's approximation for an inference serving pool.
#[must_use]
pub fn compute_serving_sla(
    arrival_rps: f64,
    service_ms: f64,
    replicas: usize,
    cv_arrival: f64,
    cv_service: f64,
) -> ServingSlaReport {
    let cap_rps = (replicas.max(1) as f64) * (1000.0 / service_ms.max(0.01));
    let rho = arrival_rps / cap_rps;
    if rho >= 0.995 {
        return ServingSlaReport {
            utilization_rho: rho,
            mean_queue_ms: f64::INFINITY,
            mean_total_ms: f64::INFINITY,
            p99_ms: f64::INFINITY,
            littles_law_wip: f64::INFINITY,
            saturated: true,
        };
    }
    // Multi-server Sakasegawa Kingman approximation:
    // W_q ~= (rho^(sqrt(2(c+1)) - 1) / (c * (1 - rho))) * ((c_a^2 + c_s^2) / 2) * s_bar
    let c = replicas.max(1) as f64;
    let sakasegawa_exp = (2.0 * (c + 1.0)).sqrt() - 1.0;
    let mean_queue_ms = (rho.powf(sakasegawa_exp) / (c * (1.0 - rho)))
        * ((cv_arrival * cv_arrival + cv_service * cv_service) * 0.5)
        * service_ms;
    let mean_total_ms = service_ms + mean_queue_ms;
    // Exponential tail approximation for p99 queueing delay: ln(100) ~= 4.605
    let p99_ms = service_ms * 1.5 + mean_queue_ms * 4.605_170_186;
    let littles_law_wip = arrival_rps * (mean_total_ms / 1000.0);

    ServingSlaReport {
        utilization_rho: rho,
        mean_queue_ms,
        mean_total_ms,
        p99_ms,
        littles_law_wip,
        saturated: false,
    }
}

/// Data drift & calibration telemetry.
#[derive(Clone, Debug, PartialEq)]
pub struct DriftReport {
    pub psi: f64,
    pub ks_statistic: f64,
    pub ece: f64,
    pub retrain_recommended: bool,
    pub effective_detection_lag_days: f64,
}

/// Compute Population Stability Index (PSI), 2-sample KS statistic, and ECE.
#[must_use]
pub fn compute_drift_metrics(
    expected_bins: &[f64],
    actual_bins: &[f64],
    bin_conf: &[f64],
    bin_acc: &[f64],
    label_delay_days: f64,
) -> DriftReport {
    let eps = 1e-6;
    let sum_e: f64 = expected_bins.iter().sum::<f64>().max(eps);
    let sum_a: f64 = actual_bins.iter().sum::<f64>().max(eps);

    let mut psi = 0.0;
    let mut cdf_e = 0.0;
    let mut cdf_a = 0.0;
    let mut ks: f64 = 0.0;

    for (&e, &a) in expected_bins.iter().zip(actual_bins.iter()) {
        let pe = (e / sum_e).max(eps);
        let pa = (a / sum_a).max(eps);
        psi += (pa - pe) * (pa / pe).ln();
        cdf_e += e / sum_e;
        cdf_a += a / sum_a;
        ks = ks.max((cdf_e - cdf_a).abs());
    }

    let mut ece = 0.0;
    for ((&a, &conf), &acc) in actual_bins.iter().zip(bin_conf.iter()).zip(bin_acc.iter()) {
        ece += (a / sum_a) * (conf - acc).abs();
    }

    DriftReport {
        psi,
        ks_statistic: ks,
        ece,
        retrain_recommended: psi >= 0.20 || ks >= 0.15 || ece >= 0.08,
        effective_detection_lag_days: label_delay_days.max(0.0),
    }
}

/// Class imbalance cost-matrix and exact step-function Average Precision report.
#[derive(Clone, Debug, PartialEq)]
pub struct PrCostReport {
    /// Exact step-function AP (`sum (R_k - R_{k-1}) * P_k`) — never over-optimistic.
    pub step_ap: f64,
    /// Trapezoidal PR-AUC (shown strictly for comparison; always `>= step_ap`).
    pub trapezoidal_pr_auc: f64,
    pub expected_cost_at_threshold: f64,
    pub precision_at_threshold: f64,
    pub recall_at_threshold: f64,
}

/// Compute exact step-function Average Precision, trapezoidal PR-AUC, and threshold cost matrix.
#[must_use]
pub fn compute_pr_metrics(
    scored_labels: &[(f64, bool)],
    threshold: f64,
    fp_cost: f64,
    fn_cost: f64,
) -> PrCostReport {
    let mut sorted = scored_labels.to_vec();
    sorted.sort_by(|a, b| b.0.total_cmp(&a.0));

    let total_pos = sorted.iter().filter(|(_, y)| *y).count();
    if total_pos == 0 {
        return PrCostReport {
            step_ap: 0.0,
            trapezoidal_pr_auc: 0.0,
            expected_cost_at_threshold: 0.0,
            precision_at_threshold: 0.0,
            recall_at_threshold: 0.0,
        };
    }

    let (step_ap, trapezoidal_pr_auc) = pr_curve_areas(&sorted, total_pos);
    let (thr_tp, thr_fp, thr_fn) = threshold_counts(&sorted, threshold);

    let expected_cost_at_threshold =
        (thr_fp as f64 * fp_cost + thr_fn as f64 * fn_cost) / sorted.len().max(1) as f64;
    let precision_at_threshold = if thr_tp + thr_fp == 0 {
        0.0
    } else {
        thr_tp as f64 / (thr_tp + thr_fp) as f64
    };

    PrCostReport {
        step_ap,
        trapezoidal_pr_auc,
        expected_cost_at_threshold,
        precision_at_threshold,
        recall_at_threshold: thr_tp as f64 / total_pos as f64,
    }
}

/// (step average precision, trapezoidal area) of the precision-recall curve. Tied scores are
/// grouped before each (recall, precision) step (exact sklearn AP semantics).
fn pr_curve_areas(sorted: &[(f64, bool)], total_pos: usize) -> (f64, f64) {
    let mut tp = 0usize;
    let mut seen = 0usize;
    let mut prev_recall = 0.0;
    let mut prev_prec: f64 = 1.0;
    let mut step_ap = 0.0;
    let mut trap_auc = 0.0;

    for group in sorted.chunk_by(|a, b| a.0.total_cmp(&b.0).is_eq()) {
        tp += group.iter().filter(|(_, y)| *y).count();
        seen += group.len();
        let recall = tp as f64 / total_pos as f64;
        let prec = tp as f64 / seen as f64;
        let dr = recall - prev_recall;
        if dr > 0.0 {
            step_ap += dr * prec;
            trap_auc += dr * (prec + prev_prec) * 0.5;
            prev_recall = recall;
            prev_prec = prec;
        } else {
            prev_prec = prev_prec.max(prec);
        }
    }
    (step_ap, trap_auc)
}

/// (true positives, false positives, false negatives) when `score >= threshold` predicts true.
fn threshold_counts(sorted: &[(f64, bool)], threshold: f64) -> (usize, usize, usize) {
    let (mut tp, mut fp, mut fneg) = (0usize, 0usize, 0usize);
    for &(score, is_pos) in sorted {
        match (score >= threshold, is_pos) {
            (true, true) => tp += 1,
            (true, false) => fp += 1,
            (false, true) => fneg += 1,
            (false, false) => {}
        }
    }
    (tp, fp, fneg)
}

/// A/B Power + CUPED variance reduction + SRM chi-squared report.
#[derive(Clone, Debug, PartialEq)]
pub struct AbPowerReport {
    pub raw_n_per_arm: usize,
    pub cuped_n_per_arm: usize,
    pub cuped_variance_factor: f64,
    pub srm_chi2: f64,
    pub srm_detected: bool,
}

/// Compute two-proportion A/B sample size (alpha=0.05, power=0.80), CUPED reduction, and SRM chi2.
#[must_use]
pub fn compute_ab_test(
    baseline_rate: f64,
    mde_abs: f64,
    cuped_corr_rho: f64,
    obs_control: usize,
    obs_treatment: usize,
) -> AbPowerReport {
    let p1 = baseline_rate.clamp(0.001, 0.999);
    let p2 = (p1 + mde_abs).clamp(0.001, 0.999);
    let diff = (p2 - p1).abs().max(1e-6);
    let p_bar = 0.5 * (p1 + p2);
    let z_alpha = 1.959_963_985;
    let z_beta = 0.841_621_234;
    let num = z_alpha * (2.0 * p_bar * (1.0 - p_bar)).sqrt()
        + z_beta * (p1 * (1.0 - p1) + p2 * (1.0 - p2)).sqrt();
    let raw_n = (num * num / (diff * diff)).ceil() as usize;

    let rho = cuped_corr_rho.clamp(-0.99, 0.99);
    let cuped_factor = 1.0 - rho * rho;
    let cuped_n = ((raw_n as f64) * cuped_factor).ceil() as usize;

    // 50/50 split Sample Ratio Mismatch chi-squared (df=1, p<0.001 threshold = 10.828)
    let total = (obs_control + obs_treatment) as f64;
    let srm_chi2 = if total <= 0.0 {
        0.0
    } else {
        let exp = total * 0.5;
        let dc = obs_control as f64 - exp;
        let dt = obs_treatment as f64 - exp;
        (dc * dc + dt * dt) / exp
    };

    AbPowerReport {
        raw_n_per_arm: raw_n,
        cuped_n_per_arm: cuped_n,
        cuped_variance_factor: cuped_factor,
        srm_chi2,
        srm_detected: srm_chi2 > 10.828,
    }
}

/// Evaluation Leakage & Temporal Split Lab report comparing naive random split
/// (with pre-split target-encoding leakage & temporal lookahead) against strict
/// temporal/group split + point-in-time feature joins.
#[derive(Clone, Debug, PartialEq)]
pub struct EvalLeakageReport {
    pub leaky_val_auc: f64,
    pub honest_prod_auc: f64,
    pub optimism_bias: f64,
    pub effective_target_leak_gain: f64,
    pub leakage_severity: &'static str,
}

/// Compute evaluation optimism bias from pre-split target encoding, lookahead, and group overlap.
#[must_use]
pub fn compute_eval_leakage(
    base_signal_auc: f64,
    pre_split_target_enc_cardinality: usize,
    n_samples: usize,
    lookahead_horizon_frac: f64,
    group_overlap_frac: f64,
    temporal_autocorr: f64,
) -> EvalLeakageReport {
    let base = base_signal_auc.clamp(0.50, 0.99);
    let mem_ratio =
        (pre_split_target_enc_cardinality as f64 / n_samples.max(1) as f64).clamp(0.0, 1.0);
    let target_gain = (1.0 - base) * (1.0 - (-2.5 * mem_ratio).exp()) * 0.65;

    let lookahead = lookahead_horizon_frac.clamp(0.0, 1.0);
    let overlap = group_overlap_frac.clamp(0.0, 1.0);
    let autocorr = temporal_autocorr.clamp(0.0, 1.0);
    let temporal_leak_frac = (0.45 * lookahead + 0.40 * overlap * autocorr).clamp(0.0, 0.85);
    let temporal_gain = (1.0 - base - target_gain).max(0.0) * temporal_leak_frac;

    let leaky_val_auc = (base + target_gain + temporal_gain).clamp(0.50, 0.999);
    let drift_drop = lookahead * (1.0 - autocorr) * 0.08;
    let honest_prod_auc = (base - drift_drop).clamp(0.50, leaky_val_auc);
    let optimism_bias = (leaky_val_auc - honest_prod_auc).max(0.0);

    let leakage_severity = if optimism_bias < 0.01 {
        "NONE"
    } else if optimism_bias < 0.04 {
        "MODERATE"
    } else if optimism_bias < 0.10 {
        "SEVERE"
    } else {
        "CATASTROPHIC"
    };

    EvalLeakageReport {
        leaky_val_auc,
        honest_prod_auc,
        optimism_bias,
        effective_target_leak_gain: target_gain,
        leakage_severity,
    }
}

/// Feature Store online/offline skew, RAM budget, and p99 fan-out hydration latency report.
#[derive(Clone, Debug, PartialEq)]
pub struct FeatureStoreReport {
    pub online_ram_gib: f64,
    pub ttl_staleness_error: f64,
    pub freshness_score: f64,
    pub fanout_p99_breach_prob: f64,
    pub hydrated_p99_ms: f64,
    pub exceeds_ram_budget: bool,
}

const GIB_BYTES: f64 = 1_073_741_824.0;
const ONLINE_STORE_OVERHEAD: f64 = 1.35;

/// Model Redis/DynamoDB online feature store RAM (GiB), TTL staleness skew,
/// and exact `1 - (1 - p)^K` p99 tail amplification across `K` feature groups.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn compute_feature_store(
    entities: u64,
    features_per_entity: usize,
    bytes_per_feature: usize,
    replication: usize,
    ram_budget_gib: f64,
    ttl_hours: f64,
    drift_rate_per_hour: f64,
    feature_groups_k: usize,
    single_group_p50_ms: f64,
    single_group_p99_ms: f64,
    cache_hit_ratio: f64,
) -> FeatureStoreReport {
    let raw_bytes = (entities as f64)
        * (features_per_entity.max(1) as f64)
        * (bytes_per_feature.max(1) as f64)
        * (replication.max(1) as f64)
        * ONLINE_STORE_OVERHEAD;
    let online_ram_gib = raw_bytes / GIB_BYTES;

    let ttl = ttl_hours.max(0.0);
    let drift = drift_rate_per_hour.max(0.0);
    let ttl_staleness_error = 1.0 - (-drift * ttl * 0.5).exp();
    let freshness_score = (1.0 - ttl_staleness_error).clamp(0.0, 1.0);

    let k = feature_groups_k.max(1);
    let fanout_p99_breach_prob = 1.0 - (1.0 - 0.01_f64).powi(k as i32);
    let p50 = single_group_p50_ms.max(0.1);
    let p99 = single_group_p99_ms.max(p50);
    let hit = cache_hit_ratio.clamp(0.0, 1.0);
    let hydrated_p99_ms = p50 + (p99 - p50) * (1.0 + (k as f64).ln()) + (1.0 - hit) * p99 * 2.5;

    FeatureStoreReport {
        online_ram_gib,
        ttl_staleness_error,
        freshness_score,
        fanout_p99_breach_prob,
        hydrated_p99_ms,
        exceeds_ram_budget: online_ram_gib > ram_budget_gib.max(0.0),
    }
}

#[cfg(test)]
mod eval_leakage_severity_boundary_778 {
    use super::compute_eval_leakage;

    #[test]
    fn severity_flips_from_severe_to_catastrophic_at_ten_percent_bias() {
        let below = compute_eval_leakage(0.84, 50_000, 50_000, 0.0, 0.0, 0.0);
        assert!((below.optimism_bias - 0.095_463_160_100).abs() < 1e-9);
        assert_eq!(below.leakage_severity, "SEVERE");

        let above = compute_eval_leakage(0.825, 50_000, 50_000, 0.0, 0.0, 0.0);
        assert!((above.optimism_bias - 0.104_412_831_400).abs() < 1e-9);
        assert_eq!(above.leakage_severity, "CATASTROPHIC");
    }
}

#[cfg(test)]
mod ece_retrain_cap_pin_802 {
    use super::compute_drift_metrics;

    // One bin of weight 1.0 makes psi and ks 0, so only ECE can trigger retrain.
    #[test]
    fn ece_076_below_cap_does_not_recommend_retrain() {
        let report = compute_drift_metrics(&[1.0], &[1.0], &[0.5], &[0.4205], 0.0);
        assert!(!report.retrain_recommended);
    }

    #[test]
    fn ece_084_above_cap_recommends_retrain() {
        let report = compute_drift_metrics(&[1.0], &[1.0], &[0.5], &[0.4195], 0.0);
        assert!(report.retrain_recommended);
    }
}

#[cfg(test)]
mod ab_srm_cuped_pin_844 {
    use super::compute_ab_test;

    // Baseline 0.10 and MDE 0.01 fix the sample size. Rho 0.0 keeps CUPED off in the SRM tests.
    // SRM chi2 = (dc^2 + dt^2) / (total / 2), where dc and dt are the arm counts minus total / 2.
    // For a split of d each side, chi2 = 4 d^2 / total.

    #[test]
    fn srm_split_162_chi2_10_4976_below_cap_not_detected() {
        let report = compute_ab_test(0.10, 0.01, 0.0, 5162, 4838);
        assert!((report.srm_chi2 - 10.4976).abs() < 1e-9);
        assert!(!report.srm_detected);
    }

    #[test]
    fn srm_split_165_chi2_10_89_above_cap_detected() {
        let report = compute_ab_test(0.10, 0.01, 0.0, 5165, 4835);
        assert!((report.srm_chi2 - 10.89).abs() < 1e-9);
        assert!(report.srm_detected);
    }

    #[test]
    fn srm_split_1500_total_831_200_chi2_10_827719_not_detected() {
        let report = compute_ab_test(0.10, 0.01, 0.0, 417_100, 414_100);
        assert!((report.srm_chi2 - 10.827_719).abs() < 1e-6);
        assert!(!report.srm_detected);
    }

    #[test]
    fn srm_split_1500_total_831_140_chi2_10_828501_detected() {
        let report = compute_ab_test(0.10, 0.01, 0.0, 417_070, 414_070);
        assert!((report.srm_chi2 - 10.828_501).abs() < 1e-6);
        assert!(report.srm_detected);
    }

    // chi2 = (2 * 2707^2) / 1353500 = 10.828 exactly (divisor total / 2 = 1353500). The > cap is false.
    #[test]
    fn srm_split_2707_total_2_707_000_chi2_exactly_10_828_not_detected() {
        let report = compute_ab_test(0.10, 0.01, 0.0, 1_356_207, 1_350_793);
        assert!((report.srm_chi2 - 10.828).abs() < 1e-9);
        assert!(!report.srm_detected);
    }

    // Total 831164, exp 415582, d 1500: chi2 = 4500000 / 415582 = 10.828188 (rounded),
    // inside the window [10.828, 10.828501) that no other case pins. Detected.
    #[test]
    fn srm_split_1500_total_831_164_chi2_10_828188_detected() {
        let report = compute_ab_test(0.10, 0.01, 0.0, 417_082, 414_082);
        assert!((report.srm_chi2 - 10.828_188).abs() < 1e-6);
        assert!(report.srm_detected);
    }

    #[test]
    fn cuped_rho_0_9405_unclamped_factor_0_115_459_750() {
        let report = compute_ab_test(0.10, 0.01, 0.9405, 5000, 5000);
        assert!((report.cuped_variance_factor - 0.115_459_750).abs() < 1e-9);
    }

    #[test]
    fn cuped_rho_1_0395_clamped_to_0_99_factor_0_0199() {
        let report = compute_ab_test(0.10, 0.01, 1.0395, 5000, 5000);
        assert!((report.cuped_variance_factor - 0.0199).abs() < 1e-9);
    }

    #[test]
    fn cuped_negative_rho_mirrors_positive_factors() {
        let below = compute_ab_test(0.10, 0.01, -0.9405, 5000, 5000);
        assert!((below.cuped_variance_factor - 0.115_459_750).abs() < 1e-9);
        let above = compute_ab_test(0.10, 0.01, -1.0395, 5000, 5000);
        assert!((above.cuped_variance_factor - 0.0199).abs() < 1e-9);
    }
}
