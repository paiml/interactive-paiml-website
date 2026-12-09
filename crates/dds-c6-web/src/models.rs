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

/// 5 actions (`read, write, grant, drop, deploy`) × 4 targets (`sales.orders, dev, prod, soccer_lab`).
#[must_use]
pub fn permission_lattice_grid(seed: u64, flip_allow: bool) -> [[(PermDecision, u16); 4]; 5] {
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
    if flip_allow {
        rules[4][1] = PermDecision::Allow; // deploy dev flipped to allow
    }
    let mut counts = [[0u16; 4]; 5];
    let mut rng = SplitMix64::new(0x1772 ^ seed);
    for _ in 0..500 {
        let a = (rng.next_u64() as usize) % 5;
        let t = (rng.next_u64() as usize) % 4;
        // Leave 3 deliberate empty policy-gap cells so empty cells stand out cleanly
        if (a == 2 && t == 3) || (a == 3 && t == 1) || (a == 4 && t == 0) {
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

/// S06: Per-league quality scores (0..100) with injected null-odds defects across `day` (0..=7).
#[must_use]
pub fn league_quality_scores(db: &SoccerDb, day: u8) -> [f32; 11] {
    let mut rng = SplitMix64::new(0x1776 ^ db.seed);
    let d = f32::from(day.min(7));
    std::array::from_fn(|i| {
        let base = 98.4 + (rng.next_f64() as f32) * 1.3;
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

/// S10: 60 clean + 60 leaky empirical train/test split accuracies evaluated over `db.matches`.
/// Clean splits fit per-team home-win rates strictly on the train half; leaky splits fit on
/// train+test combined (target leakage), inflating held-out test accuracy above the diagonal.
#[must_use]
pub fn leakage_split_clouds(db: &SoccerDb, scenario_idx: u8) -> Vec<(f32, f32, bool)> {
    let team_ids: Vec<u32> = db.teams.iter().map(|t| t.team_api_id).collect();
    let pool: Vec<(usize, usize, bool)> = db
        .matches
        .iter()
        .filter(|m| match scenario_idx % 4 {
            1 => m.season_idx < 4,
            2 => m.season_idx >= 4,
            3 => m.league_id <= 5,
            _ => true,
        })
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
) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut hw = vec![0.0_f32; n_teams];
    let mut ht = vec![0.0_f32; n_teams];
    let mut aw = vec![0.0_f32; n_teams];
    let mut at = vec![0.0_f32; n_teams];
    for &(hi, ai, won) in train {
        ht[hi] += 1.0;
        at[ai] += 1.0;
        if won {
            hw[hi] += 1.0;
        } else {
            aw[ai] += 1.0;
        }
    }
    (hw, ht, aw, at)
}

/// S11: Real held-out home-win accuracy on `eval_season` across 8 empirical-Bayes shrinkage
/// settings (`alpha`, complexity proxy `k`) × 8 training data fractions, vs always-home-win baseline.
#[must_use]
pub fn baseline_beat_surface(db: &SoccerDb, eval_season: u8) -> ([[f32; 8]; 8], f32) {
    const ALPHAS: [f32; 8] = [0.01, 0.1, 0.5, 2.0, 6.0, 18.0, 60.0, 200.0];
    const FRACS: [f32; 8] = [0.01, 0.03, 0.07, 0.15, 0.30, 0.50, 0.75, 1.00];
    let target_s = eval_season.min(7);
    let team_ids: Vec<u32> = db.teams.iter().map(|t| t.team_api_id).collect();
    let n_teams = team_ids.len().max(1);

    let mut train_all = Vec::new();
    let mut eval_rows = Vec::new();
    let mut hw_base = 0u32;
    for m in &db.matches {
        let (Some(hi), Some(ai)) = (
            team_ids.iter().position(|&id| id == m.home_team_api_id),
            team_ids.iter().position(|&id| id == m.away_team_api_id),
        ) else {
            continue;
        };
        let won = m.home_team_goal > m.away_team_goal;
        if m.season_idx == target_s {
            if won {
                hw_base += 1;
            }
            eval_rows.push((hi, ai, won));
        } else {
            train_all.push((hi, ai, won));
        }
    }
    if train_all.is_empty() || eval_rows.is_empty() {
        return ([[0.0; 8]; 8], 0.0);
    }
    let home_rate = (hw_base as f32) / (eval_rows.len() as f32);
    let baseline = home_rate.max(1.0 - home_rate);
    let mut grid = [[baseline; 8]; 8];

    for (fi, &frac) in FRACS.iter().enumerate() {
        let take_n = ((train_all.len() as f32 * frac).round() as usize).clamp(1, train_all.len());
        let (hw, ht, aw, at) = fit_team_strength_prefix(&train_all[..take_n], n_teams);
        for (ki, &alpha) in ALPHAS.iter().enumerate() {
            let mut correct = 0u32;
            for &(hi, ai, won) in &eval_rows {
                let p_home = (hw[hi] + home_rate * alpha) / (ht[hi] + alpha);
                let p_away_res = (aw[ai] + (1.0 - home_rate) * alpha) / (at[ai] + alpha);
                let pred = (p_home + (1.0 - p_away_res)) * 0.5 >= 0.5;
                if pred == won {
                    correct += 1;
                }
            }
            grid[ki][fi] = (correct as f32) / (eval_rows.len() as f32);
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
/// against `ref_season`, plus 6 empirical Elo model-version Brier scores evaluated on `db.matches`.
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
    let configs = [
        (0.0_f32, 0.0_f32), // v1: constant 0.50 prior
        (10.0, 40.0),       // v2: conservative Elo
        (20.0, 90.0),       // v3: well-calibrated Elo (rollback target)
        (120.0, -160.0),    // v4: miscalibrated broken release (breaches Brier > 0.25)
        (18.0, 85.0),       // v5: rolled-back candidate
        (15.0, 95.0),       // v6: re-verified tuned Elo
    ];
    let brier = std::array::from_fn(|i| {
        let (k, ha) = configs[i];
        eval_elo_brier(&eval_matches, &team_ids, k, ha)
    });
    (psi, brier)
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

        // S01: swapping shells 1 & 2 preserves exact survivor count (commutativity!)
        let s1 = simulate_proposal_stream(&db, false, 0.05);
        let s2 = simulate_proposal_stream(&db, true, 0.05);
        let surv1 = s1
            .iter()
            .filter(|p| p.verdict == ShellVerdict::Survived)
            .count();
        let surv2 = s2
            .iter()
            .filter(|p| p.verdict == ShellVerdict::Survived)
            .count();
        assert_eq!(surv1, surv2);
        assert!(surv1 > 0 && surv1 < s1.len());

        // S02: permission lattice has empty gap cells + allow flip works
        let g0 = permission_lattice_grid(DEFAULT_SEED, false);
        let g1 = permission_lattice_grid(DEFAULT_SEED, true);
        assert_eq!(g0[2][3].1, 0);
        assert_eq!(g0[4][1].0, PermDecision::Ask);
        assert_eq!(g1[4][1].0, PermDecision::Allow);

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

        // S10: real empirical leaky splits inflate test acc above clean splits on SoccerDb
        for sidx in 0..4u8 {
            let pts = leakage_split_clouds(&db, sidx);
            assert_eq!(pts.len(), 120);
            let clean_m = pts.iter().filter(|p| !p.2).map(|p| p.1).sum::<f32>() / 60.0;
            let leaky_m = pts.iter().filter(|p| p.2).map(|p| p.1).sum::<f32>() / 60.0;
            assert!(
                leaky_m > clean_m + 0.03,
                "sidx={sidx}: leaky={leaky_m} clean={clean_m}"
            );
        }
        let mut empty_db = db.clone();
        empty_db.matches.clear();
        assert!(leakage_split_clouds(&empty_db, 0).is_empty());

        // S11: real held-out evaluation beats baseline at sweet spot & handles empty/unknown teams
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
        let _ = baseline_beat_surface(&bad_db, 7);

        // S12: true binned PSI is 0.0 at ref_season and >= 0 elsewhere; broken v4 breaches Brier > 0.25
        let (psi, brier) = season_psi_and_versions(&bad_db, 0);
        assert!((psi[0] - 0.0).abs() < 1e-6);
        assert!(psi[1..].iter().all(|&v| v >= 0.0));
        assert!(
            brier[3] > 0.25,
            "expected miscalibrated v4 Brier > 0.25, got {}",
            brier[3]
        );
        assert!(brier[2] < brier[3]);
    }
}
