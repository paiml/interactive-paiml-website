//! Deterministic harness engineering, permission lattice, analytic detection probability
//! (`1 - exp(-r * N * scan_frac)`), empirical leakage split, held-out baseline region,
//! and binned PSI + Elo Brier drift models over `SoccerDb` for Course 6.

use dds_sim_core::{MatchRow, SoccerDb, SplitMix64};

/// S01: Proposal outcome across 3 concentric harness shells (tools, context, gate).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellVerdict {
    DroppedTool,
    DroppedContext,
    DroppedGate,
    Survived,
}

#[derive(Clone, Copy, Debug)]
pub struct ProposalItem {
    pub prob_home: f32,
    pub verdict: ShellVerdict,
}

fn classify_proposal(
    bad_tool: bool,
    future_leak: bool,
    p: f32,
    margin: f32,
    swap: bool,
) -> ShellVerdict {
    if swap && future_leak {
        return ShellVerdict::DroppedContext;
    }
    if bad_tool {
        return ShellVerdict::DroppedTool;
    }
    if future_leak {
        return ShellVerdict::DroppedContext;
    }
    if (p - 0.5).abs() < margin {
        ShellVerdict::DroppedGate
    } else {
        ShellVerdict::Survived
    }
}

/// Generate ~180 deterministic soccer Elo proposals filtered through 3 shells (`seed 6001`).
#[must_use]
pub fn simulate_proposal_stream(
    db: &SoccerDb,
    swap_shells: bool,
    gate_margin: f32,
) -> Vec<ProposalItem> {
    let mut rng = SplitMix64::new(0x1771 ^ db.seed);
    let mut out = Vec::with_capacity(180);
    for m in db
        .matches
        .iter()
        .filter(|m| m.league_id == 1 && m.season_idx == 7)
        .take(180)
    {
        let is_bad_tool = (rng.next_f64() as f32) > 0.78;
        let is_future_leak = rng.next_f64() > 0.80;
        let gdiff = f32::from(m.home_team_goal) - f32::from(m.away_team_goal);
        let p = (0.50 + gdiff * 0.08 + (rng.next_f64() as f32 - 0.5) * 0.24).clamp(0.12, 0.88);
        let verdict = classify_proposal(is_bad_tool, is_future_leak, p, gate_margin, swap_shells);
        out.push(ProposalItem {
            prob_home: p,
            verdict,
        });
    }
    out
}

/// S02: Permission decision (deny > ask > allow; unmatched = ask).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermDecision {
    Allow,
    Ask,
    Deny,
}

/// Shared Brier score gate limit used consistently by S12 model evaluation, stair geometry,
/// readouts, and unit tests.
pub const BRIER_GATE_LIMIT: f32 = 0.25;

/// 5 actions (`read, write, grant, drop, deploy`) × 4 targets (`sales.orders, dev, prod, soccer_lab`).
/// All 4 scenarios produce distinct policy grids:
/// 0 = base (3 empty gaps), 1 = `deploy dev` promoted to Allow, 2 = `read prod` hardened to Deny,
/// 3 = gap-audit mode (0 empty gaps + `deploy dev` Allow). Explicit `flip_allow` also promotes `deploy dev`.
#[must_use]
pub fn permission_lattice_grid(
    seed: u64,
    scenario_idx: u8,
    flip_allow: bool,
) -> [[(PermDecision, u16); 4]; 5] {
    let mode = scenario_idx % 4;
    let mut rules = [
        [
            PermDecision::Allow,
            PermDecision::Allow,
            PermDecision::Ask,
            PermDecision::Allow,
        ], // read
        [
            PermDecision::Ask,
            PermDecision::Allow,
            PermDecision::Deny,
            PermDecision::Allow,
        ], // write
        [
            PermDecision::Deny,
            PermDecision::Ask,
            PermDecision::Deny,
            PermDecision::Ask,
        ], // grant
        [
            PermDecision::Deny,
            PermDecision::Ask,
            PermDecision::Deny,
            PermDecision::Ask,
        ], // drop
        [
            PermDecision::Ask,
            PermDecision::Ask,
            PermDecision::Deny,
            PermDecision::Ask,
        ], // deploy
    ];
    if flip_allow || mode == 1 || mode == 3 {
        rules[4][1] = PermDecision::Allow; // deploy dev promoted to allow
    }
    if mode == 2 {
        rules[0][2] = PermDecision::Deny; // read prod locked down to deny
    }
    let fill_gaps = mode == 3;
    let mut counts = [[0u16; 4]; 5];
    let mut rng = SplitMix64::new(0x1772 ^ seed);
    for _ in 0..500 {
        let a = (rng.next_u64() as usize) % 5;
        let t = (rng.next_u64() as usize) % 4;
        // Leave 3 deliberate empty policy-gap cells unless gap-audit scenario (mode == 3) is active
        if !fill_gaps && ((a == 2 && t == 3) || (a == 3 && t == 1) || (a == 4 && t == 0)) {
            continue;
        }
        counts[a][t] += 1;
    }
    std::array::from_fn(|a| std::array::from_fn(|t| (rules[a][t], counts[a][t])))
}

/// S03: Analytic standard error (`sd / sqrt(n)`) of mean home goals across `11` leagues × `10` sample sizes (`10..=370`).
pub const N_GRID: [usize; 10] = [10, 25, 50, 80, 120, 160, 210, 260, 315, 370];

#[must_use]
pub fn context_se_surface(db: &SoccerDb) -> [[f32; 10]; 11] {
    let mut grid = [[0.0_f32; 10]; 11];
    for li in 0..11usize {
        let lid = (li + 1) as u16;
        let mut sum = 0.0_f32;
        let mut sq = 0.0_f32;
        let mut cnt = 0u32;
        for m in &db.matches {
            if m.league_id == lid {
                let g = f32::from(m.home_team_goal);
                sum += g;
                sq += g * g;
                cnt += 1;
            }
        }
        let cf = cnt.max(1) as f32;
        let mean = sum / cf;
        let mean_sq = sq / cf;
        let var = (mean_sq - mean * mean).max(1e-6);
        let sd = var.sqrt();
        for (ni, &n) in N_GRID.iter().enumerate() {
            grid[li][ni] = sd / (n as f32).sqrt();
        }
    }
    grid
}

/// Interpolated normalized x-position in `[0.0, 1.0]` where a league's SE curve crosses `target_se`.
/// Returns `(x_frac, crossed)` where `crossed` is true when the league reaches `<= target_se` by `n=370`.
#[must_use]
pub fn se_threshold_crossing(row: &[f32; 10], target_se: f32) -> (f32, bool) {
    if row[0] <= target_se {
        return (0.0, true);
    }
    for i in 0..9 {
        if row[i] >= target_se && row[i + 1] <= target_se {
            let span = (row[i] - row[i + 1]).max(1e-6);
            let frac = ((row[i] - target_se) / span).clamp(0.0, 1.0);
            return ((i as f32 + frac) / 9.0, true);
        }
    }
    (1.0, false)
}

/// S05: Analytic Poisson-approximation detection probability `1 - exp(-r * N * scan_frac)`
/// over `log10(r)` × `scan_frac`.
pub const R_LOG_GRID: [f32; 7] = [-4.0, -3.5, -3.0, -2.5, -2.0, -1.5, -1.0];
pub const SCAN_GRID: [f32; 6] = [0.05, 0.15, 0.30, 0.50, 0.75, 1.0];

#[must_use]
pub fn gate_detection_surface(n_rows: f32) -> [[f32; 6]; 7] {
    let mut out = [[0.0_f32; 6]; 7];
    for (ri, &lr) in R_LOG_GRID.iter().enumerate() {
        let r = (lr * std::f32::consts::LN_10).exp();
        for (si, &sf) in SCAN_GRID.iter().enumerate() {
            let scanned = (n_rows * sf).max(1.0);
            let miss = (-r * scanned).exp();
            out[ri][si] = (1.0 - miss).clamp(0.0, 1.0);
        }
    }
    out
}

fn league_non_zero_rates(db: &SoccerDb) -> [f32; 11] {
    let mut totals = [0u32; 11];
    let mut non_zero = [0u32; 11];
    for m in &db.matches {
        let idx = usize::from(m.league_id.saturating_sub(1));
        if idx < 11 {
            totals[idx] += 1;
            non_zero[idx] += u32::from(m.home_team_goal > 0 || m.away_team_goal > 0);
        }
    }
    std::array::from_fn(|i| (non_zero[i] as f32) / (totals[i].max(1) as f32))
}

/// S06: Per-league quality scores (0..100) derived from per-league `db.matches` scoring
/// baselines plus a synthetic `day` (0..=7) null-odds defect injection on 0-based league indices
/// `2`, `5`, and `8` (`league_id` 3, 6, and 9) to demonstrate the `98` warn band and `95` hard
/// comply-block gate.
#[must_use]
pub fn league_quality_scores(db: &SoccerDb, day: u8) -> [f32; 11] {
    let rates = league_non_zero_rates(db);
    let d = f32::from(day.min(7));
    std::array::from_fn(|i| {
        let base = 98.2 + rates[i].clamp(0.0, 1.0) * 1.5;
        match i {
            2 => (base - d * 0.92).max(91.0), // drops below 95 -> COMPLY BLOCK
            5 => (base - d * 0.42).max(95.4), // enters 95..98 WARN band
            8 => (base - d * 0.36).max(95.9), // enters 95..98 WARN band
            _ => base.min(99.8),
        }
    })
}

fn eval_home_win_split(sample: &[(usize, usize, bool)], n_teams: usize, leaky: bool) -> (f32, f32) {
    let half = sample.len() / 2;
    let fit_end = if leaky { sample.len() } else { half };
    let mut h_win = vec![0.0_f32; n_teams];
    let mut h_tot = vec![0.0_f32; n_teams];
    for &(hi, _ai, won) in &sample[..fit_end] {
        h_tot[hi] += 1.0;
        if won {
            h_win[hi] += 1.0;
        }
    }
    let score_slice = |rows: &[(usize, usize, bool)]| -> f32 {
        let mut ok = 0u32;
        for &(hi, _ai, won) in rows {
            let rate = (h_win[hi] + 0.45) / (h_tot[hi] + 1.0);
            if (rate >= 0.5) == won {
                ok += 1;
            }
        }
        (ok as f32) / (rows.len().max(1) as f32)
    };
    (score_slice(&sample[..half]), score_slice(&sample[half..]))
}

fn leakage_pool_match(m: &MatchRow, scenario_idx: u8) -> bool {
    match scenario_idx % 4 {
        1 => m.season_idx < 4,
        2 => m.season_idx >= 4,
        3 => m.league_id <= 5,
        _ => true,
    }
}

/// S10: 60 clean + 60 leaky empirical train/test split accuracies evaluated over `db.matches`.
/// Clean splits fit per-team home-win rates strictly on the train half (`train_acc > test_acc`,
/// sitting below the `test == train` diagonal); leaky splits fit on train+test combined (target
/// leakage), scoring both halves in-sample so leaky points collapse onto the diagonal at elevated
/// test accuracy.
#[must_use]
pub fn leakage_split_clouds(db: &SoccerDb, scenario_idx: u8) -> Vec<(f32, f32, bool)> {
    let team_ids: Vec<u32> = db.teams.iter().map(|t| t.team_api_id).collect();
    let pool: Vec<(usize, usize, bool)> = db
        .matches
        .iter()
        .filter(|m| leakage_pool_match(m, scenario_idx))
        .filter_map(|m| {
            let hi = team_ids.iter().position(|&id| id == m.home_team_api_id)?;
            let ai = team_ids.iter().position(|&id| id == m.away_team_api_id)?;
            Some((hi, ai, m.home_team_goal > m.away_team_goal))
        })
        .collect();
    if pool.len() < 40 {
        return Vec::new();
    }
    let n_teams = team_ids.len();
    let mut rng = SplitMix64::new(0x177a ^ db.seed ^ u64::from(scenario_idx));
    let mut pts = Vec::with_capacity(120);
    let mut sample = Vec::with_capacity(80);
    for split_i in 0..60usize {
        sample.clear();
        let stride = (pool.len() / 80).max(1);
        let offset = (rng.next_u64() as usize) % pool.len();
        for k in 0..80 {
            let idx = (offset + k * stride + (split_i * 7 + k)) % pool.len();
            sample.push(pool[idx]);
        }
        let (clean_train, clean_test) = eval_home_win_split(&sample, n_teams, false);
        let (leaky_train, leaky_test) = eval_home_win_split(&sample, n_teams, true);
        pts.push((clean_train, clean_test, false));
        pts.push((leaky_train, leaky_test, true));
    }
    pts
}

fn fit_team_strength_prefix(
    train: &[(usize, usize, bool)],
    n_teams: usize,
) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>, f32) {
    let mut hw = vec![0.0_f32; n_teams];
    let mut ht = vec![0.0_f32; n_teams];
    let mut aw = vec![0.0_f32; n_teams];
    let mut at = vec![0.0_f32; n_teams];
    let mut tot_hw = 0u32;
    for &(hi, ai, won) in train {
        ht[hi] += 1.0;
        at[ai] += 1.0;
        if won {
            hw[hi] += 1.0;
            tot_hw += 1;
        } else {
            aw[ai] += 1.0;
        }
    }
    let prior_rate = (tot_hw as f32) / (train.len().max(1) as f32);
    (hw, ht, aw, at, prior_rate)
}

type MatchSplit = (Vec<(usize, usize, bool)>, Vec<(usize, usize, bool)>, u32);
type TeamPrefixStats = (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>, f32);

fn collect_temporal_split(db: &SoccerDb, team_ids: &[u32], target_s: u8) -> MatchSplit {
    let mut train_all = Vec::new();
    let mut eval_rows = Vec::new();
    let mut train_hw = 0u32;
    for m in &db.matches {
        let (Some(hi), Some(ai)) = (
            team_ids.iter().position(|&id| id == m.home_team_api_id),
            team_ids.iter().position(|&id| id == m.away_team_api_id),
        ) else {
            continue;
        };
        let won = m.home_team_goal > m.away_team_goal;
        if m.season_idx == target_s {
            eval_rows.push((hi, ai, won));
        } else if m.season_idx < target_s {
            train_hw += u32::from(won);
            train_all.push((hi, ai, won));
        }
    }
    (train_all, eval_rows, train_hw)
}

fn eval_eb_accuracy(
    eval_rows: &[(usize, usize, bool)],
    stats: &TeamPrefixStats,
    alpha: f32,
) -> f32 {
    let (hw, ht, aw, at, prior_rate) = stats;
    let mut correct = 0u32;
    for &(hi, ai, won) in eval_rows {
        let p_home = (hw[hi] + prior_rate * alpha) / (ht[hi] + alpha);
        let p_away_res = (aw[ai] + (1.0 - prior_rate) * alpha) / (at[ai] + alpha);
        if ((p_home + (1.0 - p_away_res)) * 0.5 >= 0.5) == won {
            correct += 1;
        }
    }
    (correct as f32) / (eval_rows.len() as f32)
}

/// S11: Strict forward-in-time held-out home-win accuracy on `eval_season` trained ONLY on past
/// seasons (`season_idx < eval_season`), using a leak-free empirical-Bayes prior and a leak-free
/// majority-class baseline whose predicted class is chosen strictly from the training prefix
/// (`season_idx < eval_season`, never peeking at `eval_season` labels) and evaluated on `eval_season`.
#[must_use]
pub fn baseline_beat_surface(db: &SoccerDb, eval_season: u8) -> ([[f32; 8]; 8], f32) {
    const ALPHAS: [f32; 8] = [0.01, 0.1, 0.5, 2.0, 6.0, 18.0, 60.0, 200.0];
    const FRACS: [f32; 8] = [0.01, 0.03, 0.07, 0.15, 0.30, 0.50, 0.75, 1.00];
    let target_s = eval_season.min(7);
    let team_ids: Vec<u32> = db.teams.iter().map(|t| t.team_api_id).collect();
    let n_teams = team_ids.len().max(1);
    let (train_all, eval_rows, train_hw) = collect_temporal_split(db, &team_ids, target_s);
    if train_all.is_empty() || eval_rows.is_empty() {
        return ([[0.0; 8]; 8], 0.0);
    }
    // Majority class chosen strictly from past training prefix (season_idx < target_s).
    let train_majority_home = (train_hw as usize) * 2 >= train_all.len();
    let base_correct = eval_rows
        .iter()
        .filter(|&&(_, _, won)| won == train_majority_home)
        .count();
    let baseline = (base_correct as f32) / (eval_rows.len() as f32);
    let mut grid = [[baseline; 8]; 8];

    for (fi, &frac) in FRACS.iter().enumerate() {
        let take_n = ((train_all.len() as f32 * frac).round() as usize).clamp(1, train_all.len());
        let stats = fit_team_strength_prefix(&train_all[..take_n], n_teams);
        for (ki, &alpha) in ALPHAS.iter().enumerate() {
            grid[ki][fi] = eval_eb_accuracy(&eval_rows, &stats, alpha);
        }
    }
    (grid, baseline)
}

fn eval_elo_brier(matches: &[&MatchRow], team_ids: &[u32], k: f32, ha: f32) -> f32 {
    let mut elos = vec![1500.0_f32; team_ids.len()];
    let mut sq_err = 0.0_f32;
    let mut cnt = 0u32;
    for m in matches {
        let (Some(hi), Some(ai)) = (
            team_ids.iter().position(|&id| id == m.home_team_api_id),
            team_ids.iter().position(|&id| id == m.away_team_api_id),
        ) else {
            continue;
        };
        let diff = (elos[ai] - (elos[hi] + ha)) * (std::f32::consts::LN_10 / 400.0);
        let p = 1.0 / (1.0 + diff.exp());
        let y = match m.home_team_goal.cmp(&m.away_team_goal) {
            std::cmp::Ordering::Greater => 1.0,
            std::cmp::Ordering::Equal => 0.5,
            std::cmp::Ordering::Less => 0.0,
        };
        let err = y - p;
        sq_err += err * err;
        cnt += 1;
        let delta = k * err;
        elos[hi] += delta;
        elos[ai] -= delta;
    }
    sq_err / (cnt.max(1) as f32)
}

/// S12: True binned Population Stability Index (PSI) across total-goals bins (`0..=5+`)
/// against `ref_season`, plus empirical Elo Brier scores on `db.matches` for 6 benchmark
/// parameterizations `v1..v6` (including intentional miscalibrated canary `v4: K=120, HA=-160`).
#[must_use]
pub fn season_psi_and_versions(db: &SoccerDb, ref_season: u8) -> ([f32; 8], [f32; 6]) {
    let mut bins = [[0u32; 6]; 8];
    let mut totals = [0u32; 8];
    for m in &db.matches {
        let s = usize::from(m.season_idx.min(7));
        let b = usize::from(m.home_team_goal.saturating_add(m.away_team_goal)).min(5);
        bins[s][b] += 1;
        totals[s] += 1;
    }
    let ref_idx = usize::from(ref_season.min(7));
    let ref_tot = totals[ref_idx].max(1) as f32;
    let ref_p: [f32; 6] = std::array::from_fn(|b| ((bins[ref_idx][b] as f32) / ref_tot).max(1e-4));

    let psi = std::array::from_fn(|s| {
        if s == ref_idx {
            return 0.0;
        }
        let stot = totals[s].max(1) as f32;
        let mut sum = 0.0_f32;
        for b in 0..6 {
            let ps = ((bins[s][b] as f32) / stot).max(1e-4);
            let pr = ref_p[b];
            sum += (ps - pr) * (ps / pr).ln();
        }
        sum.max(0.0)
    });

    // Evaluate 6 real model versions on league 1 season 7 matches (v4 uses miscalibrated K=120, HA=-160)
    let team_ids: Vec<u32> = db
        .teams
        .iter()
        .filter(|t| t.league_id == 1)
        .map(|t| t.team_api_id)
        .collect();
    let eval_matches: Vec<&MatchRow> = db
        .matches
        .iter()
        .filter(|m| m.league_id == 1 && m.season_idx == 7)
        .collect();
    // Benchmark configs v1..v6 evaluated empirically on league 1 season 7 matches
    // (v4 is an intentional miscalibrated canary K=120, HA=-160 that breaches BRIER_GATE_LIMIT).
    let configs = [
        (0.0_f32, 0.0_f32), // v1: constant 0.50 prior
        (10.0, 40.0),       // v2: conservative Elo
        (20.0, 90.0),       // v3: well-calibrated Elo
        (120.0, -160.0),    // v4: intentional miscalibrated canary
        (18.0, 85.0),       // v5: rolled-back candidate
        (15.0, 95.0),       // v6: re-verified tuned Elo
    ];
    let brier = std::array::from_fn(|i| {
        let (k, ha) = configs[i];
        eval_elo_brier(&eval_matches, &team_ids, k, ha)
    });
    (psi, brier)
}

/// Derive `(breach_idx, rollback_idx, breach_count)` empirically from 6 version Brier scores
/// against the shared `BRIER_GATE_LIMIT`.
#[must_use]
pub fn drift_rollback_indices(brier: &[f32; 6]) -> (usize, usize, u32) {
    let breach_count = brier.iter().filter(|&&b| b > BRIER_GATE_LIMIT).count() as u32;
    let breach_idx = brier
        .iter()
        .position(|&b| b > BRIER_GATE_LIMIT)
        .unwrap_or_else(|| {
            (0..6)
                .max_by(|&a, &b| brier[a].total_cmp(&brier[b]))
                .unwrap_or(0)
        });
    let rollback_idx = (0..breach_idx)
        .filter(|&i| brier[i] <= BRIER_GATE_LIMIT)
        .min_by(|&a, &b| brier[a].total_cmp(&brier[b]))
        .unwrap_or_else(|| {
            (0..6)
                .min_by(|&a, &b| brier[a].total_cmp(&brier[b]))
                .unwrap_or(0)
        });
    (breach_idx, rollback_idx, breach_count)
}

/// Non-time parameter key controlling `C6QueryCache` invalidation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct C6CacheKey {
    pub preset_idx: u8,
    pub seed: u64,
    pub scenario_idx: u8,
    pub swap_shells: bool,
    pub flip_allow: bool,
    pub fail_day: u8,
    pub gate_margin_bits: u32,
}

/// Per-parameter cached `SoccerDb` query outputs so 60 fps animation frames never rescan tables.
#[derive(Clone, Debug)]
pub struct C6QueryCache {
    pub key: Option<C6CacheKey>,
    pub rebuilds: u32,
    pub proposals: Vec<ProposalItem>,
    pub perm_grid: [[(PermDecision, u16); 4]; 5],
    pub se_grid: [[f32; 10]; 11],
    pub det_grid: [[f32; 6]; 7],
    pub league_scores: [f32; 11],
    pub leakage_pts: Vec<(f32, f32, bool)>,
    pub baseline_grid: ([[f32; 8]; 8], f32),
    pub drift: ([f32; 8], [f32; 6]),
}

impl Default for C6QueryCache {
    fn default() -> Self {
        Self {
            key: None,
            rebuilds: 0,
            proposals: Vec::new(),
            perm_grid: [[(PermDecision::Deny, 0); 4]; 5],
            se_grid: [[0.0; 10]; 11],
            det_grid: [[0.0; 6]; 7],
            league_scores: [99.0; 11],
            leakage_pts: Vec::new(),
            baseline_grid: ([[0.5; 8]; 8], 0.45),
            drift: ([0.0; 8], [0.21; 6]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dds_sim_core::DEFAULT_SEED;

    #[test]
    fn harness_models_satisfy_all_c6_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);

        // S01: swapping shells 1 & 2 reattributes dual-violation items between DroppedTool and
        // DroppedContext while preserving exact Survived and DroppedGate counts.
        let s1 = simulate_proposal_stream(&db, false, 0.05);
        let s2 = simulate_proposal_stream(&db, true, 0.05);
        let count_v =
            |xs: &[ProposalItem], v: ShellVerdict| xs.iter().filter(|p| p.verdict == v).count();
        assert_eq!(
            count_v(&s1, ShellVerdict::Survived),
            count_v(&s2, ShellVerdict::Survived)
        );
        assert_eq!(
            count_v(&s1, ShellVerdict::DroppedGate),
            count_v(&s2, ShellVerdict::DroppedGate)
        );
        assert!(count_v(&s1, ShellVerdict::DroppedTool) > count_v(&s2, ShellVerdict::DroppedTool));
        assert!(
            count_v(&s2, ShellVerdict::DroppedContext) > count_v(&s1, ShellVerdict::DroppedContext)
        );
        assert!(count_v(&s1, ShellVerdict::Survived) > 0);

        // S02: all 4 scenarios produce distinct policy grids (base, allow-dev, lock-prod, fill-gaps)
        let g0 = permission_lattice_grid(DEFAULT_SEED, 0, false);
        let g1 = permission_lattice_grid(DEFAULT_SEED, 1, false);
        let g2 = permission_lattice_grid(DEFAULT_SEED, 2, false);
        let g3 = permission_lattice_grid(DEFAULT_SEED, 3, false);
        assert_eq!(g0[2][3].1, 0);
        assert_eq!(g0[4][1].0, PermDecision::Ask);
        assert_eq!(g1[4][1].0, PermDecision::Allow);
        assert_eq!(g2[0][2].0, PermDecision::Deny);
        assert!(g3[2][3].1 > 0 && g3[3][1].1 > 0 && g3[4][0].1 > 0);

        // S03: analytic SE decreases monotonically and crossing helper covers all 3 branches
        let se = context_se_surface(&db);
        for li in 0..11 {
            assert!(se[li][0] > se[li][9]);
        }
        assert_eq!(se_threshold_crossing(&se[0], 1.0), (0.0, true));
        let (x_mid, ok_mid) = se_threshold_crossing(&se[0], 0.08);
        assert!(ok_mid && x_mid > 0.0 && x_mid < 1.0);
        assert_eq!(se_threshold_crossing(&se[0], 0.001), (1.0, false));

        // S05: full scan detects >= 5% sample everywhere
        let det = gate_detection_surface(3074.0);
        assert!(det[0][5] > det[0][0]);
        assert!(det[0][5] > 0.20 && det[0][5] < 0.35);

        // S06: day 7 drops league 2 below 95 (block) and keeps league 0 above 98
        let sc = league_quality_scores(&db, 7);
        assert!(sc[2] < 95.0);
        assert!(sc[0] > 98.0);
    }

    #[test]
    fn leakage_split_cloud_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);

        // S10: clean splits sit below the diagonal (train > test); leaky splits sit near the
        // diagonal (train ≈ test) at significantly higher test accuracy than clean splits.
        for sidx in 0..4u8 {
            let pts = leakage_split_clouds(&db, sidx);
            assert_eq!(pts.len(), 120);
            // Assert ZERO silent clipping across all 4 scenarios on the unified [0.25, 1.00] domain.
            assert!(
                pts.iter()
                    .all(|&(tr, te, _)| (0.25..=1.00).contains(&tr) && (0.25..=1.00).contains(&te)),
                "sidx={sidx}: accuracy fell outside [0.25, 1.00]"
            );
            let clean_train = pts.iter().filter(|p| !p.2).map(|p| p.0).sum::<f32>() / 60.0;
            let clean_test = pts.iter().filter(|p| !p.2).map(|p| p.1).sum::<f32>() / 60.0;
            let leaky_train = pts.iter().filter(|p| p.2).map(|p| p.0).sum::<f32>() / 60.0;
            let leaky_test = pts.iter().filter(|p| p.2).map(|p| p.1).sum::<f32>() / 60.0;
            assert!(
                leaky_test > clean_test + 0.03,
                "sidx={sidx}: leaky_test={leaky_test} clean_test={clean_test}"
            );
            assert!(
                clean_train > clean_test + 0.05,
                "sidx={sidx}: clean must generalize worse than train: tr={clean_train} te={clean_test}"
            );
            assert!(
                (leaky_test - leaky_train).abs() < 0.05,
                "sidx={sidx}: leaky train & test should sit near diagonal: tr={leaky_train} te={leaky_test}"
            );
        }
        let mut empty_db = db;
        empty_db.matches.clear();
        assert!(leakage_split_clouds(&empty_db, 0).is_empty());
    }

    #[test]
    fn baseline_temporal_and_brier_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let mut empty_db = db.clone();
        empty_db.matches.clear();

        // S11: strict past-only training (mutating future seasons 6..=7 changes NOTHING for eval=5)
        // and leak-free training-prefix empirical-Bayes prior.
        let (surf5, base5) = baseline_beat_surface(&db, 5);
        let mut future_mut = db.clone();
        for m in &mut future_mut.matches {
            if m.season_idx > 5 {
                std::mem::swap(&mut m.home_team_goal, &mut m.away_team_goal);
            }
        }
        let (surf5_mut, base5_mut) = baseline_beat_surface(&future_mut, 5);
        assert_eq!(surf5, surf5_mut, "S11 leaked future season outcomes!");
        assert_eq!(base5.to_bits(), base5_mut.to_bits());
        // Verify majority class comes strictly from training prefix (not eval_rows oracle):
        // forcing all eval_season=5 matches to home-win makes training majority (non-home) drop to 0.0.
        let mut all_home_eval = db.clone();
        for m in &mut all_home_eval.matches {
            if m.season_idx == 5 {
                m.home_team_goal = 3;
                m.away_team_goal = 0;
            }
        }
        let (_, base_non_oracle) = baseline_beat_surface(&all_home_eval, 5);
        assert!(
            base_non_oracle < 0.01,
            "baseline must use training majority class, not eval oracle: {base_non_oracle}"
        );
        assert_eq!(baseline_beat_surface(&db, 0).1, 0.0);

        let (surf, base) = baseline_beat_surface(&db, 7);
        assert!(surf.iter().flatten().any(|&v| v > base));
        assert!(surf.iter().flatten().any(|&v| v < base));
        let (empty_surf, _) = baseline_beat_surface(&empty_db, 7);
        assert!((empty_surf[0][0] - 0.0).abs() < 1e-6);

        let mut bad_db = db;
        bad_db.matches.push(MatchRow {
            id: 999_999,
            country_id: 1,
            league_id: 1,
            season_idx: 7,
            stage: 39,
            day_index: 300,
            match_api_id: 999_999,
            home_team_api_id: 999_991,
            away_team_api_id: 999_992,
            home_team_goal: 2,
            away_team_goal: 1,
        });
        let mut oob_league_row = bad_db.matches.last().cloned().unwrap();
        oob_league_row.league_id = 99;
        bad_db.matches.push(oob_league_row);
        let _ = baseline_beat_surface(&bad_db, 7);
        let _ = league_quality_scores(&bad_db, 7);

        // S12: true binned PSI & shared BRIER_GATE_LIMIT breach + dynamic rollback index
        let (psi, brier) = season_psi_and_versions(&bad_db, 0);
        assert!((psi[0] - 0.0).abs() < 1e-6);
        assert!(psi[1..].iter().all(|&v| v >= 0.0));
        assert!(brier[3] > BRIER_GATE_LIMIT);
        let (bi, ri, bc) = drift_rollback_indices(&brier);
        assert_eq!(bi, 3);
        assert!(ri < bi && brier[ri] <= BRIER_GATE_LIMIT);
        assert!(bc >= 1);
        // Cover zero-breach and first-element breach fallback paths cleanly
        assert_eq!(
            drift_rollback_indices(&[0.22, 0.21, 0.20, 0.23, 0.19, 0.20]),
            (3, 2, 0)
        );
        assert_eq!(
            drift_rollback_indices(&[0.30, 0.20, 0.19, 0.21, 0.22, 0.20]),
            (0, 2, 1)
        );
    }
}
