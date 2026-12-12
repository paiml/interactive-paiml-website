//! Deterministic statistical computation kernels over `SoccerDb` for all 11 Course 2
//! (`dds-c2-statistics-from-zero`) WebGL2 simulations.

use dds_sim_core::{SoccerDb, SplitMix64};

/// Exact Wilson 95% confidence bounds `(lo, p, hi)` for `k` successes in `n` trials,
/// returning the observed proportion `p = k / n` alongside the Wilson interval `[lo, hi]`.
#[must_use]
pub fn wilson_95(k: u32, n: u32) -> (f32, f32, f32) {
    if n == 0 {
        return (0.0, 0.0, 0.0);
    }
    let z = 1.959_964_f64;
    let z2 = z * z;
    let nf = f64::from(n);
    let p = f64::from(k) / nf;
    let denom = 1.0 + z2 / nf;
    let center = (p + z2 / (2.0 * nf)) / denom;
    let half = (z * ((p * (1.0 - p) + z2 / (4.0 * nf)) / nf).sqrt()) / denom;
    (
        (center - half).clamp(0.0, 1.0) as f32,
        p as f32,
        (center + half).clamp(0.0, 1.0) as f32,
    )
}

/// Empirical CDF of total goals per match (exact counts for `k = 0..=9`; totals `>= 10` folded
/// into tail bin `10`) with exact quartiles.
#[derive(Clone, Debug)]
pub struct EcdfGoals {
    pub cdf: [f32; 11],
    pub counts: [u32; 11],
    pub p25: f32,
    pub p50: f32,
    pub p75: f32,
    pub total_matches: u32,
}

#[must_use]
pub fn compute_ecdf_goals(db: &SoccerDb) -> EcdfGoals {
    let mut counts = [0u32; 11];
    for m in &db.matches {
        let g = (usize::from(m.home_team_goal) + usize::from(m.away_team_goal)).min(10);
        counts[g] += 1;
    }
    let total_matches = db.matches.len() as u32;
    let denom = db.matches.len().max(1) as f32;
    let mut cdf = [0.0_f32; 11];
    let mut cum = 0u32;
    for k in 0..11 {
        cum += counts[k];
        cdf[k] = (cum as f32) / denom;
    }
    let q_at = |q: f32| -> f32 {
        // Exact empirical discrete quantile: smallest integer k where CDF(k) >= q.
        cdf.iter().position(|&v| v >= q).unwrap_or(10) as f32
    };
    EcdfGoals {
        cdf,
        counts,
        p25: q_at(0.25),
        p50: q_at(0.50),
        p75: q_at(0.75),
        total_matches,
    }
}

/// Histogram of `Player_Attributes.overall_rating` (16 three-point bins covering `48..=95`).
///
/// Ratings `< 48` fold into bin 0 and `>= 96` fold into bin 15, while `mean` and `median`
/// report the exact unclamped distribution.
#[derive(Clone, Debug)]
pub struct RatingHistogram {
    pub bins: [u32; 16],
    pub max_bin: u32,
    pub mean: f32,
    pub median: f32,
    pub count: u32,
}

/// Map 1-based `league_id` (`1..=11`) to 0-based league index (`0..11`), rejecting out-of-range IDs.
fn league_idx_0_10(league_id: u16) -> Option<usize> {
    league_id
        .checked_sub(1)
        .map(usize::from)
        .filter(|&i| i < 11)
}

#[must_use]
pub fn compute_rating_histogram(db: &SoccerDb) -> RatingHistogram {
    let mut bins = [0u32; 16];
    if db.player_attributes.is_empty() {
        return RatingHistogram {
            bins,
            max_bin: 1,
            mean: 0.0,
            median: 0.0,
            count: 0,
        };
    }
    let mut exact = [0u32; 100];
    let mut sum = 0u64;
    for r in &db.player_attributes {
        let v = usize::from(r.overall_rating).min(99);
        exact[v] += 1;
        sum += u64::from(r.overall_rating);
        let b = (r.overall_rating.saturating_sub(48) / 3).min(15) as usize;
        bins[b] += 1;
    }
    let count = db.player_attributes.len() as u32;
    let mean = (sum as f64 / f64::from(count)) as f32;
    let half = count.div_ceil(2);
    let mut acc = 0u32;
    let mut median = mean;
    for (v, &c) in exact.iter().enumerate() {
        acc += c;
        if acc >= half {
            median = v as f32;
            break;
        }
    }
    let max_bin = bins.iter().copied().max().unwrap_or(1).max(1);
    RatingHistogram {
        bins,
        max_bin,
        mean,
        median,
        count,
    }
}

/// Per-league box-and-whisker summary of total goals per match (exact Tukey `1.5 * IQR`).
///
/// `outlier_count` records the exact total number of matches outside `[Q1 - 1.5*IQR, Q3 + 1.5*IQR]`,
/// while `outliers` stores up to 4 lowest + 4 highest representative extreme values for bounded 3D rendering.
#[derive(Clone, Debug)]
pub struct LeagueBoxStats {
    pub league_id: u16,
    pub whisker_lo: f32,
    pub q1: f32,
    pub median: f32,
    pub q3: f32,
    pub whisker_hi: f32,
    pub outliers: Vec<f32>,
    pub outlier_count: u32,
}

/// Compact shell-sort for `f32` slices (avoids pulling Rust's driftsort into WASM).
fn sort_f32(xs: &mut [f32]) {
    let n = xs.len();
    let mut gap = n / 2;
    while gap > 0 {
        for i in gap..n {
            let key = xs[i];
            let mut j = i;
            while j >= gap && xs[j - gap] > key {
                xs[j] = xs[j - gap];
                j -= gap;
            }
            xs[j] = key;
        }
        gap /= 2;
    }
}

/// Counting histogram across all `u8` goal counts (`0..=255`) for exact O(N) quantiles.
fn count_u8_hist(vals: &[u8]) -> [u32; 256] {
    let mut hist = [0u32; 256];
    for &v in vals {
        hist[usize::from(v)] += 1;
    }
    hist
}

fn quantile_from_hist(hist: &[u32; 256], target_rank: u32) -> f32 {
    let mut acc = 0u32;
    for (v, &c) in hist.iter().enumerate() {
        acc += c;
        if acc > target_rank {
            return v as f32;
        }
    }
    0.0
}

/// Extract lower Tukey whisker (`>= fence_lo`), exact lower outlier count,
/// and up to 4 representative low outliers for bounded 3D rendering.
fn extract_lower_whisker(
    hist: &[u32; 256],
    q1: f32,
    fence_lo: f32,
    outliers: &mut Vec<f32>,
) -> (f32, u32) {
    let mut whisker_lo = q1;
    let mut count = 0u32;
    for (v, &cnt) in hist.iter().enumerate() {
        if cnt == 0 {
            continue;
        }
        let vf = v as f32;
        if vf < fence_lo {
            count = count.saturating_add(cnt);
            let take = (cnt as usize).min(4usize.saturating_sub(outliers.len()));
            outliers.resize(outliers.len() + take, vf);
        } else if vf < whisker_lo {
            whisker_lo = vf;
        }
    }
    (whisker_lo, count)
}

/// Extract upper Tukey whisker (`<= fence_hi`), exact upper outlier count,
/// and up to 4 representative high outliers for bounded 3D rendering.
fn extract_upper_whisker(
    hist: &[u32; 256],
    q3: f32,
    fence_hi: f32,
    outliers: &mut Vec<f32>,
) -> (f32, u32) {
    let mut whisker_hi = q3;
    let mut count = 0u32;
    let max_len = outliers.len() + 4;
    for (v, &cnt) in hist.iter().enumerate().rev() {
        if cnt == 0 {
            continue;
        }
        let vf = v as f32;
        if vf > fence_hi {
            count = count.saturating_add(cnt);
            let take = (cnt as usize).min(max_len.saturating_sub(outliers.len()));
            outliers.resize(outliers.len() + take, vf);
        } else if vf > whisker_hi {
            whisker_hi = vf;
        }
    }
    (whisker_hi, count)
}

fn league_box_from_vals(league_id: u16, vals: &[u8]) -> LeagueBoxStats {
    let hist = count_u8_hist(vals);
    let n = vals.len().max(1) as u32;
    let q1 = quantile_from_hist(&hist, n / 4);
    let median = quantile_from_hist(&hist, n / 2);
    let q3 = quantile_from_hist(&hist, (3 * n) / 4);
    let iqr = q3 - q1;
    let fence_lo = (q1 - 1.5 * iqr).max(0.0);
    let fence_hi = q3 + 1.5 * iqr;
    let mut outliers = Vec::new();
    let (whisker_lo, lo_cnt) = extract_lower_whisker(&hist, q1, fence_lo, &mut outliers);
    let (whisker_hi, hi_cnt) = extract_upper_whisker(&hist, q3, fence_hi, &mut outliers);
    LeagueBoxStats {
        league_id,
        whisker_lo,
        q1,
        median,
        q3,
        whisker_hi,
        outliers,
        outlier_count: lo_cnt.saturating_add(hi_cnt),
    }
}

#[must_use]
pub fn compute_league_boxes(db: &SoccerDb) -> Vec<LeagueBoxStats> {
    let mut by_league: [Vec<u8>; 11] = std::array::from_fn(|_| Vec::new());
    for m in &db.matches {
        let Some(idx) = league_idx_0_10(m.league_id) else {
            continue;
        };
        by_league[idx].push(m.home_team_goal.saturating_add(m.away_team_goal));
    }
    by_league
        .iter()
        .enumerate()
        .map(|(i, vals)| league_box_from_vals((i as u16) + 1, vals))
        .collect()
}

/// Per-league home vs away win rates with Wilson 95% confidence bounds.
#[derive(Clone, Copy, Debug)]
pub struct HomeAwayPair {
    pub league_id: u16,
    pub home_lo: f32,
    pub home_rate: f32,
    pub home_hi: f32,
    pub away_lo: f32,
    pub away_rate: f32,
    pub away_hi: f32,
}

#[must_use]
pub fn compute_home_advantage_pairs(db: &SoccerDb) -> [HomeAwayPair; 11] {
    let mut hw = [0u32; 11];
    let mut aw = [0u32; 11];
    let mut tot = [0u32; 11];
    for m in &db.matches {
        let Some(i) = league_idx_0_10(m.league_id) else {
            continue;
        };
        tot[i] += 1;
        if m.home_team_goal > m.away_team_goal {
            hw[i] += 1;
        } else if m.away_team_goal > m.home_team_goal {
            aw[i] += 1;
        }
    }
    std::array::from_fn(|i| {
        let (h_lo, h_r, h_hi) = wilson_95(hw[i], tot[i]);
        let (a_lo, a_r, a_hi) = wilson_95(aw[i], tot[i]);
        HomeAwayPair {
            league_id: (i as u16) + 1,
            home_lo: h_lo,
            home_rate: h_r,
            home_hi: h_hi,
            away_lo: a_lo,
            away_rate: a_r,
            away_hi: a_hi,
        }
    })
}

/// Running cumulative home-win rate sample with Wilson 95% half-width.
#[derive(Clone, Copy, Debug)]
pub struct RunningRatePoint {
    pub n_matches: u32,
    pub rate: f32,
    pub ci_half_width: f32,
}

fn bucket_matches_by_day(db: &SoccerDb) -> (Vec<u16>, Vec<u16>) {
    let mut day_wins = vec![0u16; 3200];
    let mut day_tot = vec![0u16; 3200];
    for m in &db.matches {
        let d = usize::from(m.day_index).min(3199);
        day_tot[d] += 1;
        if m.home_team_goal > m.away_team_goal {
            day_wins[d] += 1;
        }
    }
    (day_wins, day_tot)
}

fn build_ribbon_checkpoints(total: usize) -> [usize; 72] {
    let lo = total.min(10);
    let span = total.saturating_sub(lo);
    std::array::from_fn(|s| {
        let u = (s as f32) / 71.0;
        let n = (lo as f32) + (span as f32) * (u * u * u);
        (n.round() as usize).clamp(lo, total)
    })
}

#[must_use]
pub fn compute_running_rate_ribbon(db: &SoccerDb) -> Vec<RunningRatePoint> {
    let (day_wins, day_tot) = bucket_matches_by_day(db);
    let checkpoints = build_ribbon_checkpoints(db.matches.len().max(1));
    let mut out = Vec::with_capacity(72);
    let mut wins = 0u32;
    let mut seen = 0usize;
    let mut next_sample = 0usize;
    for d in 0..3200 {
        if day_tot[d] == 0 {
            continue;
        }
        seen += usize::from(day_tot[d]);
        wins += u32::from(day_wins[d]);
        if next_sample < 72 && seen >= checkpoints[next_sample] {
            let (lo, rate, hi) = wilson_95(wins, seen as u32);
            out.push(RunningRatePoint {
                n_matches: seen as u32,
                rate,
                ci_half_width: (hi - lo) * 0.5,
            });
            while next_sample < 72 && seen >= checkpoints[next_sample] {
                next_sample += 1;
            }
        }
    }
    out
}

/// Poisson fit vs observed per-team-match goal frequencies for `k = 0..=7`.
#[derive(Clone, Copy, Debug)]
pub struct PoissonFit {
    pub lambda: f32,
    pub fitted: [f32; 8],
    pub observed: [f32; 8],
}

#[must_use]
pub fn compute_poisson_fit(db: &SoccerDb) -> PoissonFit {
    let mut obs_counts = [0u32; 8];
    let mut goal_sum = 0u64;
    let n_team_matches = (db.matches.len() * 2).max(1);
    for m in &db.matches {
        goal_sum += u64::from(m.home_team_goal) + u64::from(m.away_team_goal);
        obs_counts[usize::from(m.home_team_goal).min(7)] += 1;
        obs_counts[usize::from(m.away_team_goal).min(7)] += 1;
    }
    let lam = (goal_sum as f64) / (n_team_matches as f64);
    let mut fitted = [0.0_f32; 8];
    let mut observed = [0.0_f32; 8];
    let mut fact = 1.0_f64;
    let e_neg = (-lam).exp();
    let mut head_sum = 0.0_f64;
    for k in 0..7 {
        if k > 1 {
            fact *= k as f64;
        }
        let pmf = e_neg * lam.powi(k as i32) / fact;
        head_sum += pmf;
        fitted[k] = pmf as f32;
        observed[k] = (obs_counts[k] as f32) / (n_team_matches as f32);
    }
    // Bin 7 is the tail P(X >= 7) for BOTH observed and fitted so both sum to 1.0.
    fitted[7] = (1.0 - head_sum).max(0.0) as f32;
    observed[7] = (obs_counts[7] as f32) / (n_team_matches as f32);
    PoissonFit {
        lambda: lam as f32,
        fitted,
        observed,
    }
}

/// 1,000 seeded Monte Carlo 380-match Poisson seasons (`home_wins, draws, away_wins`).
#[derive(Clone, Debug)]
pub struct MonteCarloSeasons {
    pub seasons: Vec<(u16, u16, u16)>,
    pub mean_hw: f32,
    pub mean_dr: f32,
    pub mean_aw: f32,
    pub sd_hw: f32,
    pub sd_dr: f32,
    pub sd_aw: f32,
    /// Empirical covariance `Cov(home_wins, draws)` on the `hw + dr + aw = 380` simplex plane.
    pub cov_hd: f32,
}

fn poisson_pmf_11(lam: f64) -> [f64; 11] {
    let mut probs = [0.0_f64; 11];
    let mut fact = 1.0_f64;
    let e_neg = (-lam).exp();
    for (k, slot) in probs.iter_mut().enumerate() {
        if k > 1 {
            fact *= k as f64;
        }
        *slot = e_neg * lam.powi(k as i32) / fact;
    }
    probs
}

fn poisson_outcome_probs(lam_h: f64, lam_a: f64) -> (f64, f64) {
    let ph = poisson_pmf_11(lam_h);
    let pa = poisson_pmf_11(lam_a);
    let mut p_home = 0.0_f64;
    let mut p_draw = 0.0_f64;
    for (h, &p_hi) in ph.iter().enumerate() {
        for (a, &p_ai) in pa.iter().enumerate() {
            match h.cmp(&a) {
                std::cmp::Ordering::Greater => p_home += p_hi * p_ai,
                std::cmp::Ordering::Equal => p_draw += p_hi * p_ai,
                std::cmp::Ordering::Less => {}
            }
        }
    }
    (p_home, p_draw)
}

fn simulate_one_season(p_home: f64, p_draw: f64, rng: &mut SplitMix64) -> (u16, u16, u16) {
    let (mut hw, mut dr, mut aw) = (0u16, 0u16, 0u16);
    for _ in 0..380 {
        let u = rng.next_f64();
        if u < p_home {
            hw += 1;
        } else if u < p_home + p_draw {
            dr += 1;
        } else {
            aw += 1;
        }
    }
    (hw, dr, aw)
}

#[must_use]
pub fn simulate_monte_carlo_seasons(db: &SoccerDb, seed: u64, count: usize) -> MonteCarloSeasons {
    let n = db.matches.len().max(1) as f64;
    let lam_h = db
        .matches
        .iter()
        .map(|m| f64::from(m.home_team_goal))
        .sum::<f64>()
        / n;
    let lam_a = db
        .matches
        .iter()
        .map(|m| f64::from(m.away_team_goal))
        .sum::<f64>()
        / n;
    let (p_home, p_draw) = poisson_outcome_probs(lam_h, lam_a);

    let c = count.clamp(1, 1000);
    let mut seasons = Vec::with_capacity(c);
    let mut rng = SplitMix64::new(seed ^ 0xC2_225);
    let (mut sh, mut sd, mut sa) = (0.0_f64, 0.0_f64, 0.0_f64);
    for _ in 0..c {
        let (hw, dr, aw) = simulate_one_season(p_home, p_draw, &mut rng);
        sh += f64::from(hw);
        sd += f64::from(dr);
        sa += f64::from(aw);
        seasons.push((hw, dr, aw));
    }
    let cf = c as f64;
    let (mh, md, ma) = (sh / cf, sd / cf, sa / cf);
    let (mut vh, mut vd, mut va, mut chd) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for &(hw, dr, aw) in &seasons {
        let dh = f64::from(hw) - mh;
        let dd = f64::from(dr) - md;
        vh += dh * dh;
        vd += dd * dd;
        va += (f64::from(aw) - ma).powi(2);
        chd += dh * dd;
    }
    MonteCarloSeasons {
        seasons,
        mean_hw: mh as f32,
        mean_dr: md as f32,
        mean_aw: ma as f32,
        sd_hw: (vh / cf).sqrt().max(1.0) as f32,
        sd_dr: (vd / cf).sqrt().max(1.0) as f32,
        sd_aw: (va / cf).sqrt().max(1.0) as f32,
        cov_hd: (chd / cf) as f32,
    }
}

/// Team-season point `(avg_goals_per_match, points_per_match, league_id)` for confounding demo.
#[derive(Clone, Copy, Debug)]
pub struct ConfounderPoint {
    pub avg_goals: f32,
    pub ppg: f32,
    pub league_id: u16,
}

#[derive(Clone, Debug)]
pub struct ConfounderData {
    pub points: Vec<ConfounderPoint>,
    pub pooled_slope: f32,
    pub pooled_intercept: f32,
    pub league_fits: [(f32, f32); 11],
}

fn ols_line(xs: &[f32], ys: &[f32]) -> (f32, f32) {
    let n = xs.len().max(1) as f64;
    let mx = xs.iter().map(|&x| f64::from(x)).sum::<f64>() / n;
    let my = ys.iter().map(|&y| f64::from(y)).sum::<f64>() / n;
    let mut num = 0.0_f64;
    let mut den = 0.0_f64;
    for (&x, &y) in xs.iter().zip(ys.iter()) {
        let dx = f64::from(x) - mx;
        num += dx * (f64::from(y) - my);
        den += dx * dx;
    }
    let slope = if den > 1e-9 { num / den } else { 0.0 };
    (slope as f32, (my - slope * mx) as f32)
}

fn credit_s0_match(
    teams: &[dds_sim_core::schema::TeamRow],
    m: &dds_sim_core::schema::MatchRow,
    goals_for: &mut [u16],
    pts_sum: &mut [u16],
    games_cnt: &mut [u16],
) {
    let (hp, ap) = match m.home_team_goal.cmp(&m.away_team_goal) {
        std::cmp::Ordering::Greater => (3u16, 0u16),
        std::cmp::Ordering::Less => (0u16, 3u16),
        std::cmp::Ordering::Equal => (1u16, 1u16),
    };
    for (ti, t) in teams.iter().enumerate() {
        if t.team_api_id == m.home_team_api_id {
            goals_for[ti] += u16::from(m.home_team_goal);
            pts_sum[ti] += hp;
            games_cnt[ti] += 1;
        } else if t.team_api_id == m.away_team_api_id {
            goals_for[ti] += u16::from(m.away_team_goal);
            pts_sum[ti] += ap;
            games_cnt[ti] += 1;
        }
    }
}

#[must_use]
pub fn compute_confounder_data(db: &SoccerDb) -> ConfounderData {
    let n_teams = db.teams.len();
    let mut goals_for = vec![0u16; n_teams];
    let mut pts_sum = vec![0u16; n_teams];
    let mut games_cnt = vec![0u16; n_teams];
    for m in db.matches.iter().filter(|m| m.season_idx == 0) {
        credit_s0_match(&db.teams, m, &mut goals_for, &mut pts_sum, &mut games_cnt);
    }

    let mut points = Vec::with_capacity(n_teams);
    let mut all_x = Vec::with_capacity(n_teams);
    let mut all_y = Vec::with_capacity(n_teams);
    let mut lx: [Vec<f32>; 11] = std::array::from_fn(|_| Vec::new());
    let mut ly: [Vec<f32>; 11] = std::array::from_fn(|_| Vec::new());
    for (ti, t) in db.teams.iter().enumerate() {
        if games_cnt[ti] == 0 {
            continue;
        }
        let g = f32::from(games_cnt[ti]);
        let avg_g = f32::from(goals_for[ti]) / g;
        let ppg = f32::from(pts_sum[ti]) / g;
        let Some(li) = league_idx_0_10(t.league_id) else {
            continue;
        };
        points.push(ConfounderPoint {
            avg_goals: avg_g,
            ppg,
            league_id: t.league_id,
        });
        all_x.push(avg_g);
        all_y.push(ppg);
        lx[li].push(avg_g);
        ly[li].push(ppg);
    }
    let (pooled_slope, pooled_intercept) = ols_line(&all_x, &all_y);
    let league_fits = std::array::from_fn(|i| ols_line(&lx[i], &ly[i]));
    ConfounderData {
        points,
        pooled_slope,
        pooled_intercept,
        league_fits,
    }
}

/// Top players (up to 16) from the latest season snapshot (`c2-zscore-shelf`).
///
/// Standardized (z-scored) on `overall_rating` and `potential` against that same latest-season
/// snapshot present in `db.player_attributes`.
#[derive(Clone, Copy, Debug)]
pub struct PlayerZRow {
    pub id: u32,
    pub z_overall: f32,
    pub z_potential: f32,
}

fn latest_season_mean_sd(db: &SoccerDb, latest_season: u8) -> (f64, f64, f64, f64) {
    let mut count = 0usize;
    let mut sum_ov = 0.0_f64;
    let mut sum_po = 0.0_f64;
    for p in db
        .player_attributes
        .iter()
        .filter(|p| p.season_idx == latest_season)
    {
        count += 1;
        sum_ov += f64::from(p.overall_rating);
        sum_po += f64::from(p.potential);
    }
    let n = count.max(1) as f64;
    let m_ov = sum_ov / n;
    let m_po = sum_po / n;
    let mut var_ov = 0.0_f64;
    let mut var_po = 0.0_f64;
    for p in db
        .player_attributes
        .iter()
        .filter(|p| p.season_idx == latest_season)
    {
        var_ov += (f64::from(p.overall_rating) - m_ov).powi(2);
        var_po += (f64::from(p.potential) - m_po).powi(2);
    }
    (
        m_ov,
        m_po,
        (var_ov / n).sqrt().max(1.0),
        (var_po / n).sqrt().max(1.0),
    )
}

#[must_use]
pub fn compute_top_player_zscores(db: &SoccerDb) -> Vec<PlayerZRow> {
    // Standardize and rank against the SAME latest-season snapshot (max season_idx present)
    // and maintain exact top 16 without driftsort.
    let latest_season = db
        .player_attributes
        .iter()
        .map(|p| p.season_idx)
        .max()
        .unwrap_or(0);
    let (m_ov, m_po, sd_ov, sd_po) = latest_season_mean_sd(db, latest_season);
    let mut top = Vec::<PlayerZRow>::with_capacity(17);
    for p in db
        .player_attributes
        .iter()
        .filter(|p| p.season_idx == latest_season)
    {
        let cand = PlayerZRow {
            id: p.player_api_id,
            z_overall: ((f64::from(p.overall_rating) - m_ov) / sd_ov) as f32,
            z_potential: ((f64::from(p.potential) - m_po) / sd_po) as f32,
        };
        let sc = f32::midpoint(cand.z_overall, cand.z_potential);
        let pos = top
            .iter()
            .position(|r| f32::midpoint(r.z_overall, r.z_potential) < sc)
            .unwrap_or(top.len());
        if pos < 16 {
            top.insert(pos, cand);
            if top.len() > 16 {
                top.pop();
            }
        }
    }
    top
}

/// 11 leagues × 8 seasons raw goals-per-match and within-league standardized z-scores.
#[derive(Clone, Debug)]
pub struct LeagueZMatrix {
    pub raw_gpm: [[f32; 8]; 11],
    pub z_scores: [[f32; 8]; 11],
}

#[must_use]
pub fn compute_league_z_matrix(db: &SoccerDb) -> LeagueZMatrix {
    let mut goals = [[0u32; 8]; 11];
    let mut cnt = [[0u32; 8]; 11];
    for m in &db.matches {
        let Some(l) = league_idx_0_10(m.league_id) else {
            continue;
        };
        let s = usize::from(m.season_idx).min(7);
        goals[l][s] += u32::from(m.home_team_goal) + u32::from(m.away_team_goal);
        cnt[l][s] += 1;
    }
    let mut raw_gpm = [[0.0_f32; 8]; 11];
    let mut z_scores = [[0.0_f32; 8]; 11];
    for l in 0..11 {
        let mut sum = 0.0_f32;
        for s in 0..8 {
            raw_gpm[l][s] = (goals[l][s] as f32) / (cnt[l][s].max(1) as f32);
            sum += raw_gpm[l][s];
        }
        let mean = sum / 8.0;
        let var = raw_gpm[l]
            .iter()
            .map(|&v| (v - mean) * (v - mean))
            .sum::<f32>()
            / 8.0;
        let sd = var.sqrt().max(0.02);
        for s in 0..8 {
            z_scores[l][s] = (raw_gpm[l][s] - mean) / sd;
        }
    }
    LeagueZMatrix { raw_gpm, z_scores }
}

/// 2,000 unstratified single-season (`n = 380` matches/draw) bootstrap resamples of
/// `(home_mean, away_mean, draw_rate)` with 95% empirical CI box and bootstrap median.
#[derive(Clone, Debug)]
pub struct BootstrapCloud {
    pub samples: Vec<[f32; 3]>,
    pub ci_lo: [f32; 3],
    pub ci_hi: [f32; 3],
    pub median: [f32; 3],
    pub draw_n: u32,
}

#[must_use]
pub fn compute_bootstrap_cloud(db: &SoccerDb, seed: u64, b_count: usize) -> BootstrapCloud {
    if db.matches.is_empty() {
        return BootstrapCloud {
            samples: Vec::new(),
            ci_lo: [0.0; 3],
            ci_hi: [0.0; 3],
            median: [0.0; 3],
            draw_n: 0,
        };
    }
    let b = b_count.clamp(40, 2000);
    let m_len = db.matches.len();
    let mut rng = SplitMix64::new(seed ^ 0xC2_314);
    let mut samples = Vec::with_capacity(b);
    let mut xs = Vec::with_capacity(b);
    let mut ys = Vec::with_capacity(b);
    let mut zs = Vec::with_capacity(b);

    // Unstratified 380-match single-season bootstrap draw with replacement from full DB.
    let draw_n = 380usize;
    let inv = 1.0 / (draw_n as f32);
    for _ in 0..b {
        let (mut hg, mut ag, mut dr) = (0u32, 0u32, 0u32);
        for _ in 0..draw_n {
            let m = &db.matches[rng.next_usize(m_len)];
            hg += u32::from(m.home_team_goal);
            ag += u32::from(m.away_team_goal);
            if m.home_team_goal == m.away_team_goal {
                dr += 1;
            }
        }
        let pt = [(hg as f32) * inv, (ag as f32) * inv, (dr as f32) * inv];
        xs.push(pt[0]);
        ys.push(pt[1]);
        zs.push(pt[2]);
        samples.push(pt);
    }
    sort_f32(&mut xs);
    sort_f32(&mut ys);
    sort_f32(&mut zs);
    let lo_i = (b * 25) / 1000;
    let hi_i = ((b * 975) / 1000).min(b - 1);
    let mid_i = b / 2;
    BootstrapCloud {
        samples,
        ci_lo: [xs[lo_i], ys[lo_i], zs[lo_i]],
        ci_hi: [xs[hi_i], ys[hi_i], zs[hi_i]],
        median: [xs[mid_i], ys[mid_i], zs[mid_i]],
        draw_n: draw_n as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dds_sim_core::DEFAULT_SEED;

    #[test]
    fn all_c2_statistical_kernels_satisfy_mathematical_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        assert_eq!(wilson_95(0, 0), (0.0, 0.0, 0.0));
        let (lo, p, hi) = wilson_95(46, 100);
        // Exact analytical Wilson 95% bounds for 46/100: [0.3656, 0.5574]
        assert!((p - 0.46).abs() < 1e-5);
        assert!((lo - 0.3656).abs() < 0.002);
        assert!((hi - 0.5574).abs() < 0.002);

        let ecdf = compute_ecdf_goals(&db);
        assert!((ecdf.cdf[10] - 1.0).abs() < 1e-5);
        assert_eq!(ecdf.p25, 2.0);
        assert_eq!(ecdf.p50, 3.0);
        assert_eq!(ecdf.p75, 4.0);
        assert!(ecdf.cdf[ecdf.p50 as usize] >= 0.50);
        assert!(ecdf.cdf[(ecdf.p50 as usize) - 1] < 0.50);

        let hist = compute_rating_histogram(&db);
        assert_eq!(hist.count as usize, db.player_attributes.len());
        assert!(hist.mean > 55.0 && hist.median > 55.0);

        let boxes = compute_league_boxes(&db);
        assert_eq!(boxes.len(), 11);
        assert!(boxes[0].q1 <= boxes[0].median && boxes[0].median <= boxes[0].q3);

        let pairs = compute_home_advantage_pairs(&db);
        assert!(pairs.iter().all(|r| r.home_rate > r.away_rate));

        let ribbon = compute_running_rate_ribbon(&db);
        assert!((40..=72).contains(&ribbon.len()));
        assert!(ribbon.windows(2).all(|w| w[0].n_matches < w[1].n_matches));
        assert!(ribbon[0].ci_half_width > ribbon.last().unwrap().ci_half_width * 5.0);

        let pois = compute_poisson_fit(&db);
        assert!(pois.lambda > 1.0 && pois.lambda < 2.0);
        assert!((pois.fitted[0] - (-pois.lambda).exp()).abs() < 1e-4);
        // Verify bin 7 holds exact upper tail mass P(X >= 7) = 1 - sum_{k=0..6} P(X = k).
        let exact_p0_6: f32 = pois.fitted[..7].iter().sum();
        assert!((pois.fitted[7] - (1.0 - exact_p0_6)).abs() < 1e-5);
        assert!((pois.observed.iter().sum::<f32>() - 1.0).abs() < 1e-4);

        let mc = simulate_monte_carlo_seasons(&db, DEFAULT_SEED, 1000);
        assert_eq!(mc.seasons.len(), 1000);
        assert!((mc.mean_hw + mc.mean_dr + mc.mean_aw - 380.0).abs() < 0.01);
        assert!(mc.cov_hd < 0.0); // negative correlation on hw + dr + aw = 380 simplex
    }

    #[test]
    fn c2_confounder_zscore_terrain_and_bootstrap_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let conf = compute_confounder_data(&db);
        assert_eq!(conf.points.len(), db.teams.len());
        assert!(conf.pooled_slope > 0.2);

        let zs = compute_top_player_zscores(&db);
        assert_eq!(zs.len(), 16);
        for w in zs.windows(2) {
            assert!(
                f32::midpoint(w[0].z_overall, w[0].z_potential)
                    >= f32::midpoint(w[1].z_overall, w[1].z_potential) - 1e-6
            );
        }

        let mat = compute_league_z_matrix(&db);
        for l in 0..11 {
            let raw_mean: f32 = mat.raw_gpm[l].iter().sum::<f32>() / 8.0;
            assert!(
                raw_mean > 1.5,
                "league {l} raw_gpm mean too low: {raw_mean}"
            );
            let z_mean: f32 = mat.z_scores[l].iter().sum::<f32>() / 8.0;
            assert!(
                z_mean.abs() < 1e-5,
                "league {l} z_scores mean not zero: {z_mean}"
            );
            let z_var: f32 = mat.z_scores[l]
                .iter()
                .map(|&z| (z - z_mean) * (z - z_mean))
                .sum::<f32>()
                / 8.0;
            assert!(
                (z_var - 1.0).abs() < 1e-4,
                "league {l} z_scores variance not unity: {z_var}"
            );
        }

        let boot = compute_bootstrap_cloud(&db, DEFAULT_SEED, 2000);
        assert_eq!(boot.samples.len(), 2000);
        assert_eq!(boot.draw_n, 380);
        assert!(boot.ci_lo[0] < boot.median[0] && boot.median[0] < boot.ci_hi[0]);

        // Edge branch coverage for ols_line, quantile_from_hist, and zero-game team filter.
        assert_eq!(ols_line(&[1.0, 1.0], &[2.0, 2.0]), (0.0, 2.0));
        assert_eq!(quantile_from_hist(&[0; 256], 1), 0.0);
        let mut partial = db;
        partial.matches.clear();
        assert!(compute_confounder_data(&partial).points.is_empty());
    }

    #[test]
    fn tukey_box_uses_observed_whiskers_both_outlier_tails_and_unclamped_goals() {
        // Case 1: Q1=2, Q3=3 => IQR=1, fence_lo=0.5, fence_hi=4.5.
        // Observed 0-goal matches fall below fence_lo and become lower outliers;
        // lower whisker must land on smallest observed value inside fence (1.0), NOT fence_lo (0.5).
        let with_one = [0u8, 0, 1, 2, 2, 2, 3, 3, 3, 3, 4, 8];
        let b1 = league_box_from_vals(1, &with_one);
        assert_eq!(b1.q1, 2.0);
        assert_eq!(b1.q3, 3.0);
        assert_eq!(b1.whisker_lo, 1.0);
        assert_eq!(b1.whisker_hi, 4.0);
        assert_eq!(b1.outliers, vec![0.0, 0.0, 8.0]);
        assert_eq!(b1.outlier_count, 3);

        // Case 2: No observed value between fence_lo (0.5) and Q1 (2.0) => whisker_lo == Q1 (2.0).
        let gap_below = [0u8, 0, 2, 2, 2, 3, 3, 3, 3];
        let b2 = league_box_from_vals(2, &gap_below);
        assert_eq!(b2.q1, 2.0);
        assert_eq!(b2.q3, 3.0);
        assert_eq!(b2.whisker_lo, 2.0);
        assert_eq!(b2.whisker_hi, 3.0);
        assert_eq!(b2.outliers, vec![0.0, 0.0]);
        assert_eq!(b2.outlier_count, 2);

        // Case 3: Goal totals >= 16 are preserved exactly (never folded into bin 15).
        let high_scoring = [10u8, 12, 16, 17, 18, 20, 22, 35];
        let b3 = league_box_from_vals(3, &high_scoring);
        assert_eq!(b3.q1, 16.0);
        assert_eq!(b3.q3, 22.0);
        assert_eq!(b3.whisker_lo, 10.0);
        assert_eq!(b3.whisker_hi, 22.0);
        assert_eq!(b3.outliers, vec![35.0]);
        assert_eq!(b3.outlier_count, 1);

        // Case 4: Zero-IQR (Q1 == Q3 == 2) follows exact Tukey 1.5*IQR == 0 without artificial floor;
        // outlier_count preserves all 6 outliers while representative `outliers` is capped at 4 per tail.
        let zero_iqr = [
            2u8, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 5, 6, 7, 8, 9, 10,
        ];
        let b4 = league_box_from_vals(4, &zero_iqr);
        assert_eq!(b4.q1, 2.0);
        assert_eq!(b4.q3, 2.0);
        assert_eq!(b4.whisker_lo, 2.0);
        assert_eq!(b4.whisker_hi, 2.0);
        assert_eq!(b4.outlier_count, 6);
        assert_eq!(b4.outliers.len(), 4);
    }

    #[test]
    fn top_player_zscores_ranks_dynamic_maximum_season_present() {
        let mut db = SoccerDb::generate(DEFAULT_SEED);
        let default_max = db
            .player_attributes
            .iter()
            .map(|p| p.season_idx)
            .max()
            .unwrap();
        let baseline = compute_top_player_zscores(&db);
        assert_eq!(baseline.len(), 16);
        for row in &baseline {
            assert!(db
                .player_attributes
                .iter()
                .any(|p| p.player_api_id == row.id && p.season_idx == default_max));
        }

        // Inject a single newer snapshot at default_max + 1: the shelf returns up to 16 players
        // from that latest snapshot (here 1, with z=0.0 relative to its own 1-row snapshot, and
        // format_cached_3 dynamically reports "Top {len} players").
        let mut newest = db.player_attributes[0].clone();
        newest.player_api_id = 999_999;
        newest.season_idx = default_max + 1;
        newest.overall_rating = 99;
        newest.potential = 99;
        db.player_attributes.push(newest);
        let updated = compute_top_player_zscores(&db);
        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].id, 999_999);
        assert_eq!(updated[0].z_overall, 0.0);
        assert_eq!(updated[0].z_potential, 0.0);
    }

    #[test]
    fn rating_median_exact_for_empty_singleton_odd_and_even_samples() {
        let base = SoccerDb::generate(DEFAULT_SEED);
        let template = base.player_attributes[0].clone();

        // Empty attributes table -> 0 count, 0 mean, 0 median without panic.
        let mut empty = base;
        empty.player_attributes.clear();
        let h0 = compute_rating_histogram(&empty);
        assert_eq!(h0.count, 0);
        assert_eq!(h0.mean, 0.0);
        assert_eq!(h0.median, 0.0);

        // Helper to build a synthetic player_attributes slice with exact ratings.
        let hist_for = |ratings: &[u8]| -> RatingHistogram {
            let mut db = empty.clone();
            for (i, &r) in ratings.iter().enumerate() {
                let mut row = template.clone();
                row.id = (i as u32) + 1;
                row.overall_rating = r;
                db.player_attributes.push(row);
            }
            compute_rating_histogram(&db)
        };

        // Singleton [75] -> median must be 75.0 (previously 0.0 due to half = 1/2 = 0).
        let h1 = hist_for(&[75]);
        assert_eq!(h1.count, 1);
        assert_eq!(h1.median, 75.0);

        // Odd [60, 70, 80] -> middle element 70.0 (previously 60.0).
        let h3 = hist_for(&[60, 70, 80]);
        assert_eq!(h3.median, 70.0);

        // Even [60, 70, 80, 90] -> 2nd order statistic 70.0.
        let h4 = hist_for(&[60, 70, 80, 90]);
        assert_eq!(h4.median, 70.0);

        // Out-of-range ratings fold into edge bins 0 (<48) and 15 (>=96) while mean stays exact.
        let h_edge = hist_for(&[40, 99]);
        assert_eq!(h_edge.bins[0], 1);
        assert_eq!(h_edge.bins[15], 1);
        assert!((h_edge.mean - 69.5).abs() < 1e-4);
    }

    #[test]
    fn sparse_empty_and_out_of_range_league_ids_never_panic() {
        let mut db = SoccerDb::generate(DEFAULT_SEED);
        // Keep only 3 matches (total < 10) and inject invalid league_id = 0 and 99.
        db.matches.truncate(3);
        let mut bad_m0 = db.matches[0].clone();
        bad_m0.league_id = 0;
        let mut bad_m99 = db.matches[0].clone();
        bad_m99.league_id = 99;
        db.matches.push(bad_m0);
        db.matches.push(bad_m99);
        db.teams[0].league_id = 0;

        let ribbon_sparse = compute_running_rate_ribbon(&db);
        assert!(!ribbon_sparse.is_empty());
        assert_eq!(compute_league_boxes(&db).len(), 11);
        let _ = compute_home_advantage_pairs(&db);
        let _ = compute_confounder_data(&db);
        let _ = compute_league_z_matrix(&db);

        // Empty matches DB: ecdf reports n=0, ribbon/bootstrap and all kernels succeed cleanly.
        db.matches.clear();
        assert_eq!(compute_ecdf_goals(&db).total_matches, 0);
        assert_eq!(compute_running_rate_ribbon(&db).len(), 0);
        let boot_empty = compute_bootstrap_cloud(&db, DEFAULT_SEED, 100);
        assert_eq!(boot_empty.samples.len(), 0);
        assert_eq!(boot_empty.draw_n, 0);
    }
}

#[cfg(test)]
mod league_idx_range_tests {
    use super::league_idx_0_10;

    #[test]
    fn league_idx_accepts_ids_one_to_eleven_only() {
        assert_eq!(league_idx_0_10(1), Some(0));
        assert_eq!(league_idx_0_10(11), Some(10));
        assert_eq!(league_idx_0_10(12), None);
        assert_eq!(league_idx_0_10(0), None);
    }
}

#[cfg(test)]
mod tukey_fence_strict_edges {
    use super::*;

    fn upper_case(x: u8) -> LeagueBoxStats {
        league_box_from_vals(1, &[60, 60, 60, 70, 70, 80, 80, x])
    }

    fn lower_case(x: u8) -> LeagueBoxStats {
        league_box_from_vals(1, &[x, 60, 60, 70, 70, 80, 80, 80])
    }

    #[test]
    fn tukey_upper_fence_strict_at_110_with_q1_60_median_70_q3_80() {
        let over = upper_case(111);
        assert_eq!((over.q1, over.median, over.q3), (60.0, 70.0, 80.0));
        assert_eq!(over.outlier_count, 1);
        assert_eq!(over.outliers, vec![111.0]);
        assert_eq!(over.whisker_hi, 80.0);
        let at = upper_case(110);
        assert_eq!(at.outlier_count, 0);
        assert_eq!(at.whisker_hi, 110.0);
        let under = upper_case(109);
        assert_eq!(under.outlier_count, 0);
        assert_eq!(under.whisker_hi, 109.0);
    }

    #[test]
    fn tukey_lower_fence_strict_at_30_with_q1_60_median_70_q3_80() {
        let under = lower_case(29);
        assert_eq!((under.q1, under.median, under.q3), (60.0, 70.0, 80.0));
        assert_eq!(under.outlier_count, 1);
        assert_eq!(under.outliers, vec![29.0]);
        assert_eq!(under.whisker_lo, 60.0);
        let at = lower_case(30);
        assert_eq!(at.outlier_count, 0);
        assert_eq!(at.whisker_lo, 30.0);
        let over = lower_case(31);
        assert_eq!(over.outlier_count, 0);
        assert_eq!(over.whisker_lo, 31.0);
    }
}
