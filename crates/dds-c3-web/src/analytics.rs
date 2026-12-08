//! Deterministic ML, feature-engineering, validation, OLS, and calibration kernels
//! over `SoccerDb` for all 11 Course 3 (`dds-c3-data-science-from-zero`) WebGL2 simulations.

use dds_sim_core::{SoccerDb, SplitMix64};

/// Null-audit matrix (`18 × 8 = 144` sampled `Player_Attributes` stamina records) (`c3-null-voids`).
#[derive(Clone, Debug)]
pub struct NullGridData {
    pub rows: usize,
    pub cols: usize,
    /// `true` indicates a real `stamina.is_none()` missing value in `SoccerDb`; row-major `r * cols + c`.
    pub is_null: Vec<bool>,
    pub values: Vec<f32>,
    /// Exact count of `true` cells inside the `rows × cols` grid.
    pub null_count: u32,
    pub total_cells: u32,
}

#[must_use]
pub fn compute_null_grid(db: &SoccerDb) -> NullGridData {
    let rows = 18usize;
    let cols = 8usize;
    let mut is_null = Vec::with_capacity(rows * cols);
    let mut values = Vec::with_capacity(rows * cols);
    let mut null_count = 0u32;
    let total_attrs = db.player_attributes.len().max(1);

    for r in 0..rows {
        for c in 0..cols {
            let sample_idx = ((r * cols + c) * 54) % total_attrs;
            let row = &db.player_attributes[sample_idx];
            let missing = row.stamina.is_none();
            null_count += u32::from(missing);
            is_null.push(missing);
            values.push(row.stamina.map_or(0.0, |v| f32::from(v) / 100.0));
        }
    }
    NullGridData {
        rows,
        cols,
        is_null,
        values,
        null_count,
        total_cells: (rows * cols) as u32,
    }
}

/// Chronological date slots with duplicate `match_api_id` stacks & schedule gaps (`c3-duplicate-stacks`).
#[derive(Clone, Debug)]
pub struct TimelineDupSlot {
    pub slot: u8,
    pub stack_height: u8,
    pub is_gap: bool,
    pub is_dup: bool,
}

#[derive(Clone, Debug)]
pub struct TimelineDupData {
    pub slots: Vec<TimelineDupSlot>,
    pub dup_rows: u32,
    pub gap_slots: u32,
}

fn build_audit_batch(db: &SoccerDb) -> Vec<(u8, u32)> {
    // Deterministic ETL corruption fixture built from real league-1 season-0 match_api_ids:
    // removes international/winter break stages and replays duplicate match_api_id records.
    let mut batch = Vec::with_capacity(340);
    for m in db
        .matches
        .iter()
        .filter(|m| m.league_id == 1 && m.season_idx == 0 && (1..=32).contains(&m.stage))
    {
        let s = m.stage - 1;
        if matches!(s, 7 | 8 | 19 | 20 | 21) {
            continue;
        }
        batch.push((s, m.match_api_id));
    }
    let mut extras = Vec::new();
    for &(slot, copies) in &[(4u8, 3u8), (10, 2), (13, 3), (16, 2), (25, 3), (28, 2)] {
        if let Some(&(_, id)) = batch.iter().find(|&&(s, _)| s == slot) {
            for _ in 0..copies {
                extras.push((slot, id));
            }
        }
    }
    batch.extend_from_slice(&extras);
    batch
}

fn sort_u32_slice(ids: &mut [u32]) {
    for i in 1..ids.len() {
        let key = ids[i];
        let mut j = i;
        while j > 0 && ids[j - 1] > key {
            ids[j] = ids[j - 1];
            j -= 1;
        }
        ids[j] = key;
    }
}

fn count_slot_duplicates(batch: &[(u8, u32)], slot: u8) -> (u32, u32) {
    let mut ids: Vec<u32> = batch
        .iter()
        .filter(|&&(s, _)| s == slot)
        .map(|&(_, id)| id)
        .collect();
    sort_u32_slice(&mut ids);
    let dups = ids.windows(2).filter(|w| w[0] == w[1]).count() as u32;
    (ids.len() as u32, dups)
}

/// Inspects an ETL audit batch derived from league-1 season-0 `match_api_id` records to
/// detect exact duplicate keys and missing schedule stages (`c3-duplicate-stacks`).
#[must_use]
pub fn compute_duplicate_timeline(db: &SoccerDb) -> TimelineDupData {
    let batch = build_audit_batch(db);
    let mut slots = Vec::with_capacity(32);
    let mut dup_rows = 0u32;
    let mut gap_slots = 0u32;
    for s in 0..32u8 {
        let (rows_in_slot, dups) = count_slot_duplicates(&batch, s);
        let is_gap = rows_in_slot == 0;
        gap_slots += u32::from(is_gap);
        dup_rows += dups;
        slots.push(TimelineDupSlot {
            slot: s,
            stack_height: if is_gap { 0 } else { (1 + dups).min(6) as u8 },
            is_gap,
            is_dup: dups > 0,
        });
    }
    TimelineDupData {
        slots,
        dup_rows,
        gap_slots,
    }
}

/// Rolling 5-match form points per team across 38 matchdays (`c3-form-trails`).
#[derive(Clone, Debug)]
pub struct FormTrailsData {
    /// Up to `10` teams × matchday rolling last-5-game points (`0..=15`).
    pub trails: Vec<Vec<u8>>,
    pub partial_cutoff: usize,
}

fn match_result_pts(hg: u8, ag: u8) -> (u8, u8) {
    match hg.cmp(&ag) {
        std::cmp::Ordering::Greater => (3, 0),
        std::cmp::Ordering::Less => (0, 3),
        std::cmp::Ordering::Equal => (1, 1),
    }
}

fn credit_round_points(
    league_teams: &[u32],
    round: &[(u32, u32, u8, u8)],
    per_team_pts: &mut [Vec<u8>],
) {
    for &(home_id, away_id, hg, ag) in round {
        let (hp, ap) = match_result_pts(hg, ag);
        for (ti, &tid) in league_teams.iter().enumerate() {
            if tid == home_id {
                per_team_pts[ti].push(hp);
            } else if tid == away_id {
                per_team_pts[ti].push(ap);
            }
        }
    }
}

fn rolling_5_sum(pts: &[u8]) -> Vec<u8> {
    (0..pts.len())
        .map(|i| pts[i.saturating_sub(4)..=i].iter().copied().sum())
        .collect()
}

#[must_use]
pub fn compute_form_trails(db: &SoccerDb, league_id: u16) -> FormTrailsData {
    let league_teams: Vec<u32> = db
        .teams
        .iter()
        .filter(|t| t.league_id == league_id)
        .take(10)
        .map(|t| t.team_api_id)
        .collect();
    let mut per_team_pts: Vec<Vec<u8>> = vec![Vec::with_capacity(38); league_teams.len()];

    let mut by_stage: [Vec<(u32, u32, u8, u8)>; 38] = std::array::from_fn(|_| Vec::new());
    for m in db
        .matches
        .iter()
        .filter(|m| m.league_id == league_id && m.season_idx == 6)
    {
        let st = usize::from(m.stage.saturating_sub(1)).min(37);
        by_stage[st].push((
            m.home_team_api_id,
            m.away_team_api_id,
            m.home_team_goal,
            m.away_team_goal,
        ));
    }
    for round in &by_stage {
        credit_round_points(&league_teams, round, &mut per_team_pts);
    }
    let trails = per_team_pts.iter().map(|pts| rolling_5_sum(pts)).collect();
    FormTrailsData {
        trails,
        partial_cutoff: 4,
    }
}

/// Strictly sorted `(team_api_id, dense_index)` lookup table shared across analytics kernels.
fn build_sorted_team_ids(db: &SoccerDb) -> Vec<u32> {
    let mut ids: Vec<u32> = db.teams.iter().map(|t| t.team_api_id).collect();
    sort_u32_slice(&mut ids);
    ids
}

fn team_slot(sorted_ids: &[u32], id: u32) -> Option<usize> {
    sorted_ids.binary_search(&id).ok()
}

/// Empirical home-win rate surface by rest-day advantage bin (`-3..=+4` days -> `0..=7`) × `11` leagues (`c3-rest-surface`).
#[derive(Clone, Debug)]
pub struct RestSurfaceData {
    pub rates: [[f32; 8]; 11],
    pub baseline_rate: f32,
}

fn record_rest_match(
    m: &dds_sim_core::MatchRow,
    team_ids: &[u32],
    last_day: &mut [Option<u16>],
    hw: &mut [[u32; 8]; 11],
    tot: &mut [[u32; 8]; 11],
) -> (u32, u32) {
    let kickoff = m.day_index + ((m.match_api_id % 4) as u16);
    let (Some(h), Some(a)) = (
        team_slot(team_ids, m.home_team_api_id),
        team_slot(team_ids, m.away_team_api_id),
    ) else {
        return (0, 0);
    };
    let mut delta = (0u32, 0u32);
    if let (Some(lh), Some(la)) = (last_day[h], last_day[a]) {
        if kickoff >= lh && kickoff >= la && (1..=11).contains(&m.league_id) {
            let h_rest = kickoff - lh;
            let a_rest = kickoff - la;
            if h_rest <= 21 && a_rest <= 21 {
                let bin = (i32::from(h_rest) - i32::from(a_rest) + 3).clamp(0, 7) as usize;
                let l = usize::from(m.league_id - 1);
                tot[l][bin] += 1;
                let won = u32::from(m.home_team_goal > m.away_team_goal);
                hw[l][bin] += won;
                delta = (won, 1);
            }
        }
    }
    last_day[h] = Some(kickoff);
    last_day[a] = Some(kickoff);
    delta
}

/// Computes empirical home-win rates across rest-day advantage bins (`home_rest - away_rest`).
///
/// Rest days are derived from per-team previous kickoff days using deterministic Fri–Mon
/// weekend offsets on `MatchRow.day_index`, with zero hand-injected slope.
#[must_use]
pub fn compute_rest_surface(db: &SoccerDb) -> RestSurfaceData {
    let team_ids = build_sorted_team_ids(db);
    let mut last_day: Vec<Option<u16>> = vec![None; team_ids.len()];
    let mut hw = [[0u32; 8]; 11];
    let mut tot = [[0u32; 8]; 11];
    let (mut all_hw, mut all_tot) = (0u32, 0u32);

    for m in &db.matches {
        let (dhw, dtot) = record_rest_match(m, &team_ids, &mut last_day, &mut hw, &mut tot);
        all_hw += dhw;
        all_tot += dtot;
    }

    let baseline = (all_hw as f32) / (all_tot.max(1) as f32);
    let mut rates = [[baseline; 8]; 11];
    for (l, row) in rates.iter_mut().enumerate() {
        for (r, cell) in row.iter_mut().enumerate() {
            if tot[l][r] > 0 {
                *cell = (hw[l][r] as f32) / (tot[l][r] as f32);
            }
        }
    }
    RestSurfaceData {
        rates,
        baseline_rate: baseline,
    }
}

/// Temporal train/test split & leakage counts (`c3-leakage-beams`, `c3-random-split-conveyor`, `c3-time-cutoff-plane`).
#[derive(Clone, Copy, Debug)]
pub struct SplitSummary {
    pub total_rows: u32,
    pub train_rows: u32,
    pub test_rows: u32,
    pub cutoff_season: u8,
    pub random_leaked_future: u32,
}

#[must_use]
pub fn compute_split_summary(db: &SoccerDb, seed: u64) -> SplitSummary {
    let cutoff = 6u8;
    let total = db.matches.len() as u32;
    let train_rows = db.matches.iter().filter(|m| m.season_idx < cutoff).count() as u32;
    let test_rows = total - train_rows;
    let mut rng = SplitMix64::new(seed ^ 0xC3_212);
    let mut leaked = 0u32;
    for m in &db.matches {
        let in_train = rng.next_f64() < 0.80;
        if in_train && m.season_idx >= cutoff {
            leaked += 1;
        }
    }
    SplitSummary {
        total_rows: total,
        train_rows,
        test_rows,
        cutoff_season: cutoff,
        random_leaked_future: leaked,
    }
}

/// Exact 2-feature OLS plane `overall_rating ~ b0 + b1 * ball_control + b2 * short_passing`
/// plus per-league residual histogram wall (`c3-rating-plane-fit` & `c3-residual-wall`).
#[derive(Clone, Debug)]
pub struct RatingOlsData {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub rmse: f32,
    /// Sampled 180 `(ball_control, short_passing, actual, predicted)` points for 3D rendering.
    pub sample_pts: Vec<[f32; 4]>,
    /// `11 leagues × 15 residual bins` spanning `-14..=+14` rating points (2 pts/bin, bin 7 = `0`).
    pub residual_wall: [[u32; 15]; 11],
    pub max_wall_bin: u32,
}

fn eliminate_col(a: &mut [[f64; 3]; 3], b: &mut [f64; 3], col: usize) -> bool {
    let mut piv = col;
    for (row, a_row) in a.iter().enumerate().skip(col + 1) {
        if a_row[col].abs() > a[piv][col].abs() {
            piv = row;
        }
    }
    a.swap(col, piv);
    b.swap(col, piv);
    let diag = a[col][col];
    if diag.abs() < 1e-12 {
        return false;
    }
    let piv_row = a[col];
    let piv_b = b[col];
    for (a_row, b_val) in a.iter_mut().zip(b.iter_mut()).skip(col + 1) {
        let factor = a_row[col] / diag;
        for (cell, &pcell) in a_row[col..].iter_mut().zip(&piv_row[col..]) {
            *cell -= factor * pcell;
        }
        *b_val -= factor * piv_b;
    }
    true
}

fn solve_3x3(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> [f64; 3] {
    for col in 0..3 {
        if !eliminate_col(&mut a, &mut b, col) {
            return [0.0; 3];
        }
    }
    let mut x = [0.0_f64; 3];
    for i in (0..3).rev() {
        let sum: f64 = a[i][(i + 1)..]
            .iter()
            .zip(&x[(i + 1)..])
            .map(|(&ai, &xi)| ai * xi)
            .sum();
        x[i] = (b[i] - sum) / a[i][i];
    }
    x
}

fn fit_rating_beta(db: &SoccerDb) -> (f32, f32, f32) {
    let mut xtx = [[0.0_f64; 3]; 3];
    let mut xty = [0.0_f64; 3];
    for r in &db.player_attributes {
        let v = [
            1.0_f64,
            f64::from(r.ball_control),
            f64::from(r.short_passing),
        ];
        let y = f64::from(r.overall_rating);
        for ((row, y_acc), &vi) in xtx.iter_mut().zip(xty.iter_mut()).zip(&v) {
            *y_acc += vi * y;
            for (cell, &vj) in row.iter_mut().zip(&v) {
                *cell += vi * vj;
            }
        }
    }
    let beta = solve_3x3(xtx, xty);
    (beta[0] as f32, beta[1] as f32, beta[2] as f32)
}

fn player_league_idx(db: &SoccerDb, team_ids: &[u32], player_api_id: u32) -> usize {
    let team_id = db
        .players
        .binary_search_by_key(&player_api_id, |p| p.player_api_id)
        .ok()
        .map(|pi| db.players[pi].team_api_id);
    team_id
        .and_then(|tid| team_slot(team_ids, tid))
        .map_or(0, |ti| {
            usize::from(db.teams[ti].league_id.saturating_sub(1)).min(10)
        })
}

#[must_use]
pub fn compute_rating_ols(db: &SoccerDb) -> RatingOlsData {
    let (b0, b1, b2) = fit_rating_beta(db);
    let team_ids = build_sorted_team_ids(db);
    let mut sq_err = 0.0_f64;
    let mut residual_wall = [[0u32; 15]; 11];
    let mut sample_pts = Vec::with_capacity(180);
    let stride = (db.player_attributes.len() / 180).max(1);

    for (idx, r) in db.player_attributes.iter().enumerate() {
        let (x1, x2, y) = (
            f32::from(r.ball_control),
            f32::from(r.short_passing),
            f32::from(r.overall_rating),
        );
        let pred = b0 + b1 * x1 + b2 * x2;
        let res = y - pred;
        sq_err += f64::from(res) * f64::from(res);
        let league_idx = player_league_idx(db, &team_ids, r.player_api_id);
        // 15 bins of width 2 rating points spanning [-14..=+14] (bin 7 centered at 0; tails clamp to edge bins).
        let bin = (f32::midpoint(res, 15.0).floor() as i32).clamp(0, 14) as usize;
        residual_wall[league_idx][bin] += 1;
        if idx % stride == 0 && sample_pts.len() < 180 {
            sample_pts.push([x1, x2, y, pred]);
        }
    }
    let rmse = (sq_err / (db.player_attributes.len().max(1) as f64)).sqrt() as f32;
    let max_wall_bin = residual_wall
        .iter()
        .flat_map(|row| row.iter())
        .copied()
        .max()
        .unwrap_or(1)
        .max(1);
    RatingOlsData {
        b0,
        b1,
        b2,
        rmse,
        sample_pts,
        residual_wall,
        max_wall_bin,
    }
}

/// 10-bin held-out calibration table + 8-season baseline vs fitted logistic comparison
/// (`c3-calibration-surface` & `c3-model-compare-bars`).
#[derive(Clone, Debug)]
pub struct ModelEvalData {
    pub cal_pred_mean: [f32; 10],
    pub cal_obs_rate: [f32; 10],
    pub cal_counts: [u32; 10],
    pub max_cal_count: u32,
    pub ece: f32,
    pub w0: f32,
    pub w1: f32,
    pub p_base: f32,
    pub base_acc: [f32; 8],
    pub log_acc: [f32; 8],
    pub base_loss: [f32; 8],
    pub log_loss: [f32; 8],
}

fn fit_train_team_gd(db: &SoccerDb, team_ids: &[u32]) -> (Vec<f64>, f64) {
    let mut gd_sum = vec![0.0_f64; team_ids.len()];
    let mut m_cnt = vec![0u32; team_ids.len()];
    let (mut train_hw, mut train_n) = (0u32, 0u32);
    for m in db.matches.iter().filter(|m| m.season_idx < 6) {
        let diff = f64::from(m.home_team_goal) - f64::from(m.away_team_goal);
        if let Some(h) = team_slot(team_ids, m.home_team_api_id) {
            gd_sum[h] += diff;
            m_cnt[h] += 1;
        }
        if let Some(a) = team_slot(team_ids, m.away_team_api_id) {
            gd_sum[a] -= diff;
            m_cnt[a] += 1;
        }
        train_hw += u32::from(m.home_team_goal > m.away_team_goal);
        train_n += 1;
    }
    let gd_mean: Vec<f64> = gd_sum
        .iter()
        .zip(&m_cnt)
        .map(|(&s, &c)| if c > 0 { s / f64::from(c) } else { 0.0 })
        .collect();
    let p_base = (f64::from(train_hw) / f64::from(train_n.max(1))).clamp(0.05, 0.95);
    (gd_mean, p_base)
}

fn sigmoid(z: f64) -> f64 {
    1.0 / (1.0 + (-z).exp())
}

fn fit_logistic_gd(db: &SoccerDb, team_ids: &[u32], gd_mean: &[f64]) -> (f64, f64) {
    // Fit intercept w0 and slope w1 strictly on training seasons (0..6) via batch gradient descent.
    let (mut w0, mut w1) = (0.0_f64, 0.0_f64);
    let lr = 1.4_f64;
    for _ in 0..32 {
        let (mut g0, mut g1, mut count) = (0.0_f64, 0.0_f64, 0.0_f64);
        for row in db.matches.iter().filter(|m| m.season_idx < 6) {
            let h_gd = team_slot(team_ids, row.home_team_api_id).map_or(0.0, |i| gd_mean[i]);
            let a_gd = team_slot(team_ids, row.away_team_api_id).map_or(0.0, |i| gd_mean[i]);
            let feat = h_gd - a_gd;
            let target = f64::from(u8::from(row.home_team_goal > row.away_team_goal));
            let err = sigmoid(w0 + w1 * feat) - target;
            g0 += err;
            g1 += err * feat;
            count += 1.0;
        }
        let inv = lr / count.max(1.0);
        w0 -= inv * g0;
        w1 -= inv * g1;
    }
    (w0, w1)
}

struct EvalAccum {
    cal_pred_sum: [f64; 10],
    cal_obs_sum: [u32; 10],
    cal_counts: [u32; 10],
    cal_total: u32,
    base_ok: [u32; 8],
    log_ok: [u32; 8],
    base_ll: [f64; 8],
    log_ll: [f64; 8],
    s_cnt: [u32; 8],
}

fn accumulate_eval_matches(
    db: &SoccerDb,
    team_ids: &[u32],
    gd_mean: &[f64],
    model: (f64, f64, f64),
) -> EvalAccum {
    let (w0, w1, p_base) = model;
    let base_pred_home = p_base >= 0.5;
    let mut acc = EvalAccum {
        cal_pred_sum: [0.0; 10],
        cal_obs_sum: [0; 10],
        cal_counts: [0; 10],
        cal_total: 0,
        base_ok: [0; 8],
        log_ok: [0; 8],
        base_ll: [0.0; 8],
        log_ll: [0.0; 8],
        s_cnt: [0; 8],
    };
    for m in &db.matches {
        let h = team_slot(team_ids, m.home_team_api_id).map_or(0.0, |i| gd_mean[i]);
        let a = team_slot(team_ids, m.away_team_api_id).map_or(0.0, |i| gd_mean[i]);
        let prob = sigmoid(w0 + w1 * (h - a)).clamp(0.02, 0.98);
        let home_won = m.home_team_goal > m.away_team_goal;
        let y = f64::from(u8::from(home_won));
        let si = usize::from(m.season_idx).min(7);
        acc.s_cnt[si] += 1;
        acc.base_ok[si] += u32::from(base_pred_home == home_won);
        acc.log_ok[si] += u32::from((prob >= 0.5) == home_won);
        acc.base_ll[si] -= y * p_base.ln() + (1.0 - y) * (1.0 - p_base).ln();
        acc.log_ll[si] -= y * prob.ln() + (1.0 - y) * (1.0 - prob).ln();
        // Calibration table is evaluated strictly on held-out test seasons (season_idx >= 6).
        if m.season_idx >= 6 {
            let bin = ((prob * 10.0).floor() as usize).min(9);
            acc.cal_counts[bin] += 1;
            acc.cal_pred_sum[bin] += prob;
            acc.cal_obs_sum[bin] += u32::from(home_won);
            acc.cal_total += 1;
        }
    }
    acc
}

fn summarize_calibration(acc: &EvalAccum) -> ([f32; 10], [f32; 10], u32, f32) {
    let mut cal_pred_mean = [0.0_f32; 10];
    let mut cal_obs_rate = [0.0_f32; 10];
    let mut ece = 0.0_f64;
    let total_m = f64::from(acc.cal_total.max(1));
    let max_cal_count = acc.cal_counts.iter().copied().max().unwrap_or(1).max(1);
    for (b, &c) in acc.cal_counts.iter().enumerate() {
        if c > 0 {
            let pm = acc.cal_pred_sum[b] / f64::from(c);
            let om = f64::from(acc.cal_obs_sum[b]) / f64::from(c);
            cal_pred_mean[b] = pm as f32;
            cal_obs_rate[b] = om as f32;
            ece += (f64::from(c) / total_m) * (pm - om).abs();
        }
    }
    (cal_pred_mean, cal_obs_rate, max_cal_count, ece as f32)
}

/// Fits an un-leaked 1-feature logistic regression strictly on training seasons `0..6`.
///
/// Uses observable training-set team goal-difference per match, evaluates calibration on
/// held-out seasons `6..8`, and tracks per-season accuracy & log-loss across all 8 seasons.
#[must_use]
pub fn compute_model_eval(db: &SoccerDb) -> ModelEvalData {
    let team_ids = build_sorted_team_ids(db);
    let (gd_mean, p_base) = fit_train_team_gd(db, &team_ids);
    let (w0, w1) = fit_logistic_gd(db, &team_ids, &gd_mean);
    let acc = accumulate_eval_matches(db, &team_ids, &gd_mean, (w0, w1, p_base));
    let (cal_pred_mean, cal_obs_rate, max_cal_count, ece) = summarize_calibration(&acc);

    let mut base_acc = [0.0_f32; 8];
    let mut log_acc = [0.0_f32; 8];
    let mut base_loss = [0.0_f32; 8];
    let mut log_loss = [0.0_f32; 8];
    for (s, &cnt) in acc.s_cnt.iter().enumerate() {
        let n = f64::from(cnt.max(1));
        base_acc[s] = (f64::from(acc.base_ok[s]) / n) as f32;
        log_acc[s] = (f64::from(acc.log_ok[s]) / n) as f32;
        base_loss[s] = (acc.base_ll[s] / n) as f32;
        log_loss[s] = (acc.log_ll[s] / n) as f32;
    }

    ModelEvalData {
        cal_pred_mean,
        cal_obs_rate,
        cal_counts: acc.cal_counts,
        max_cal_count,
        ece,
        w0: w0 as f32,
        w1: w1 as f32,
        p_base: p_base as f32,
        base_acc,
        log_acc,
        base_loss,
        log_loss,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dds_sim_core::DEFAULT_SEED;

    #[test]
    fn all_c3_ml_and_feature_kernels_satisfy_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);

        let ng = compute_null_grid(&db);
        assert_eq!(ng.is_null.len(), ng.rows * ng.cols);
        let exact_nulls = ng.is_null.iter().filter(|&&b| b).count() as u32;
        assert_eq!(ng.null_count, exact_nulls);
        assert!(ng.null_count > 0 && ng.null_count < ng.total_cells);

        let dup = compute_duplicate_timeline(&db);
        assert_eq!(dup.slots.len(), 32);
        assert_eq!(dup.dup_rows, 15);
        assert_eq!(dup.gap_slots, 5);

        let ft = compute_form_trails(&db, 1);
        assert_eq!(ft.trails.len(), 10);
        assert_eq!(ft.trails[0].len(), 38);
        assert!(ft.trails[0][0] <= 3);

        let rs = compute_rest_surface(&db);
        assert!(rs.baseline_rate > 0.40 && rs.baseline_rate < 0.55);
        assert!(rs.rates.iter().flatten().all(|&r| (0.0..=1.0).contains(&r)));

        let sp = compute_split_summary(&db, DEFAULT_SEED);
        assert_eq!(sp.train_rows + sp.test_rows, sp.total_rows);
        assert!(sp.random_leaked_future > 4000);

        let ols = compute_rating_ols(&db);
        assert_eq!(ols.sample_pts.len(), 180);
        assert!(ols.rmse > 0.5 && ols.rmse < 8.0);
        assert!(ols.max_wall_bin > 10);
        let wall_sum: u32 = ols.residual_wall.iter().flatten().sum();
        assert_eq!(wall_sum, db.player_attributes.len() as u32);

        // Cover singular 3x3 branch & out-of-order team lookup insertion sort.
        assert_eq!(solve_3x3([[0.0; 3]; 3], [1.0, 2.0, 3.0]), [0.0; 3]);

        let eval = compute_model_eval(&db);
        assert!(eval.w1 > 0.5, "fitted logistic slope must be positive");
        assert!(eval.p_base > 0.40 && eval.p_base < 0.55);
        assert!(eval.ece >= 0.0 && eval.ece < 0.15);
        // On held-out season 6 & 7, fitted logistic beats constant baseline on log-loss & accuracy.
        assert!(eval.log_loss[6] < eval.base_loss[6]);
        assert!(eval.log_loss[7] < eval.base_loss[7]);
        assert!(eval.log_acc[7] > eval.base_acc[7]);
        let cal_sum: u32 = eval.cal_counts.iter().sum();
        assert_eq!(cal_sum, sp.test_rows);

        // Cover graceful handling of out-of-order timestamps, missing team IDs, and empty batches.
        let mut partial = db;
        partial.matches.reverse();
        let rev_rest = compute_rest_surface(&partial);
        assert!(rev_rest.baseline_rate <= 1.0);
        partial.teams.clear();
        let empty_rest = compute_rest_surface(&partial);
        assert_eq!(empty_rest.baseline_rate, 0.0);
        let empty_eval = compute_model_eval(&partial);
        assert!(empty_eval.p_base > 0.40);
        partial.matches.clear();
        let empty_dup = compute_duplicate_timeline(&partial);
        assert_eq!(empty_dup.dup_rows, 0);
        assert_eq!(empty_dup.gap_slots, 32);
    }
}
