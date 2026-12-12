//! Deterministic ML, feature-engineering, validation, OLS, and calibration kernels
//! over `SoccerDb` for all 11 Course 3 (`dds-c3-data-science-from-zero`) WebGL2 simulations.

use dds_sim_core::{SoccerDb, SplitMix64};

/// Null-audit matrix (`18 × 8 = 144` evenly-spaced `Player_Attributes` stamina records across the full table) (`c3-null-voids`).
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
    let total_cells = rows * cols;
    if db.player_attributes.is_empty() {
        return NullGridData {
            rows,
            cols,
            is_null: vec![false; total_cells],
            values: vec![0.0; total_cells],
            null_count: 0,
            total_cells: total_cells as u32,
        };
    }
    let mut is_null = Vec::with_capacity(total_cells);
    let mut values = Vec::with_capacity(total_cells);
    let mut null_count = 0u32;
    let total_attrs = db.player_attributes.len();

    for r in 0..rows {
        for c in 0..cols {
            let cell_idx = r * cols + c;
            let sample_idx = (cell_idx * total_attrs) / total_cells;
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
        total_cells: total_cells as u32,
    }
}

/// Chronological date slots for an injected ETL corruption teaching fixture (`c3-duplicate-stacks`).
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

fn fixture_profile(variant: u8) -> (&'static [u8], &'static [(u8, u8)]) {
    match variant % 4 {
        0 => (
            &[7, 8, 19, 20, 21],
            &[(4, 3), (10, 2), (13, 3), (16, 2), (25, 3), (28, 2)],
        ),
        1 => (&[6, 14, 22], &[(2, 4), (9, 3), (15, 4), (20, 4), (27, 4)]),
        2 => (
            &[3, 4, 11, 12, 18, 24, 25],
            &[(7, 2), (15, 3), (21, 2), (29, 3)],
        ),
        _ => (
            &[5, 13, 21, 29],
            &[(1, 3), (8, 4), (11, 3), (17, 4), (23, 4), (26, 4)],
        ),
    }
}

fn build_audit_batch(db: &SoccerDb, variant: u8) -> Vec<(u8, u32)> {
    // Deterministic ETL corruption teaching fixture built from real league-1 season-0 match_api_ids:
    // removes selected stages as schedule gaps and replays duplicate match_api_id records.
    let (gap_list, dup_plan) = fixture_profile(variant);
    let mut batch = Vec::with_capacity(340);
    for m in db
        .matches
        .iter()
        .filter(|m| m.league_id == 1 && m.season_idx == 0 && (1..=32).contains(&m.stage))
    {
        let s = m.stage - 1;
        if gap_list.contains(&s) {
            continue;
        }
        batch.push((s, m.match_api_id));
    }
    let mut extras = Vec::new();
    for &(slot, copies) in dup_plan {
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

/// Builds and counts an injected ETL corruption teaching fixture derived from league-1 season-0
/// `match_api_id` records to illustrate duplicate-key stacks and schedule gaps (`c3-duplicate-stacks`).
#[must_use]
pub fn compute_duplicate_timeline(db: &SoccerDb, variant: u8) -> TimelineDupData {
    let batch = build_audit_batch(db, variant);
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

/// Compact shell-sort for `(api_id, orig_idx)` pairs (sub-quadratic, zero driftsort WASM bloat).
fn sort_id_pairs(pairs: &mut [(u32, usize)]) {
    let n = pairs.len();
    let mut gap = n / 2;
    while gap > 0 {
        for i in gap..n {
            let key = pairs[i];
            let mut j = i;
            while j >= gap && pairs[j - gap].0 > key.0 {
                pairs[j] = pairs[j - gap];
                j -= gap;
            }
            pairs[j] = key;
        }
        gap /= 2;
    }
}

/// Strictly sorted `(team_api_id, orig_db_index)` lookup table independent of `db.teams` order.
fn build_team_index(db: &SoccerDb) -> Vec<(u32, usize)> {
    let mut pairs: Vec<(u32, usize)> = db
        .teams
        .iter()
        .enumerate()
        .map(|(i, t)| (t.team_api_id, i))
        .collect();
    sort_id_pairs(&mut pairs);
    pairs
}

/// Strictly sorted `(player_api_id, orig_db_index)` lookup table independent of `db.players` order.
fn build_player_index(db: &SoccerDb) -> Vec<(u32, usize)> {
    let mut pairs: Vec<(u32, usize)> = db
        .players
        .iter()
        .enumerate()
        .map(|(i, p)| (p.player_api_id, i))
        .collect();
    sort_id_pairs(&mut pairs);
    pairs
}

fn lookup_orig_idx(sorted_pairs: &[(u32, usize)], id: u32) -> Option<usize> {
    sorted_pairs
        .binary_search_by_key(&id, |&(k, _)| k)
        .ok()
        .map(|pos| sorted_pairs[pos].1)
}

/// Home-win rate surface across synthetic rest-day advantage bins (`<= -3` through `>= +4` days -> `0..=7`).
///
/// Outcomes come from `SoccerDb` across all 11 leagues (`c3-rest-surface`); intra-stage kickoff
/// offsets are deterministic synthetic Fri–Tue offsets computed via Knuth multiplicative hash
/// `((match_api_id.wrapping_mul(2_654_435_761) >> 24) % 5)`, and matches are ordered chronologically
/// by `(kickoff, match_api_id)` so results are independent of `db.matches` storage order.
#[derive(Clone, Debug)]
pub struct RestSurfaceData {
    pub rates: [[f32; 8]; 11],
    pub bin_counts: [[u32; 8]; 11],
    pub baseline_rate: f32,
}

fn synthetic_kickoff(m: &dds_sim_core::MatchRow) -> u16 {
    let offset = ((m.match_api_id.wrapping_mul(2_654_435_761) >> 24) % 5) as u16;
    m.day_index.saturating_add(offset)
}

/// Compact shell-sort for `(kickoff, match_api_id, orig_idx)` (avoids driftsort bloat in WASM).
fn sort_rest_order(items: &mut [(u16, u32, usize)]) {
    let n = items.len();
    let mut gap = n / 2;
    while gap > 0 {
        for i in gap..n {
            let key = items[i];
            let mut j = i;
            while j >= gap && (items[j - gap].0, items[j - gap].1) > (key.0, key.1) {
                items[j] = items[j - gap];
                j -= gap;
            }
            items[j] = key;
        }
        gap /= 2;
    }
}

fn advance_last_day(slot: &mut Option<u16>, kickoff: u16) {
    if slot.is_none_or(|prev| kickoff >= prev) {
        *slot = Some(kickoff);
    }
}

fn record_rest_match(
    m: &dds_sim_core::MatchRow,
    kickoff: u16,
    team_idx: &[(u32, usize)],
    last_day: &mut [Option<u16>],
    hw: &mut [[u32; 8]; 11],
    tot: &mut [[u32; 8]; 11],
) -> (u32, u32) {
    let (Some(h), Some(a)) = (
        lookup_orig_idx(team_idx, m.home_team_api_id),
        lookup_orig_idx(team_idx, m.away_team_api_id),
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
    // Preserve monotonicity: never overwrite last_day with an earlier synthetic kickoff.
    advance_last_day(&mut last_day[h], kickoff);
    advance_last_day(&mut last_day[a], kickoff);
    delta
}

/// Computes home-win rates across synthetic kickoff rest-day advantage bins (`home_rest - away_rest`).
///
/// Match outcomes are observed from `SoccerDb`; intra-stage kickoff days use deterministic synthetic
/// Fri–Tue offsets `((match_api_id.wrapping_mul(2_654_435_761) >> 24) % 5)` added to `MatchRow.day_index`,
/// processed in chronological `(kickoff, match_api_id)` order across all 8 bins (`<= -3` through `>= +4`
/// days, with edge bins clamped).
#[must_use]
pub fn compute_rest_surface(db: &SoccerDb) -> RestSurfaceData {
    let team_idx = build_team_index(db);
    let mut last_day: Vec<Option<u16>> = vec![None; db.teams.len()];
    let mut hw = [[0u32; 8]; 11];
    let mut tot = [[0u32; 8]; 11];
    let (mut all_hw, mut all_tot) = (0u32, 0u32);

    let mut order: Vec<(u16, u32, usize)> = db
        .matches
        .iter()
        .enumerate()
        .map(|(idx, m)| (synthetic_kickoff(m), m.match_api_id, idx))
        .collect();
    sort_rest_order(&mut order);

    for (kickoff, _, idx) in order {
        let (dhw, dtot) = record_rest_match(
            &db.matches[idx],
            kickoff,
            &team_idx,
            &mut last_day,
            &mut hw,
            &mut tot,
        );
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
        bin_counts: tot,
        baseline_rate: baseline,
    }
}

/// Temporal train/test split & Bernoulli(0.80) leakage summary shared between readout and conveyor
/// (`c3-leakage-beams`, `c3-random-split-conveyor`, `c3-time-cutoff-plane`).
#[derive(Clone, Copy, Debug)]
pub struct SplitSummary {
    pub total_rows: u32,
    pub train_rows: u32,
    pub test_rows: u32,
    pub cutoff_season: u8,
    pub random_leaked_future: u32,
    /// 40 evenly-spaced timeline matches sampled from the exact same Bernoulli(0.80) split pass.
    pub conveyor_test_slots: [bool; 40],
    /// Whether each sampled conveyor match falls in the held-out future era (`season_idx >= cutoff`).
    pub conveyor_is_future: [bool; 40],
}

#[must_use]
pub fn compute_split_summary(db: &SoccerDb, seed: u64) -> SplitSummary {
    let cutoff = 6u8;
    let total_len = db.matches.len();
    let total = total_len as u32;
    let train_rows = db.matches.iter().filter(|m| m.season_idx < cutoff).count() as u32;
    let test_rows = total - train_rows;
    let mut rng = SplitMix64::new(seed ^ 0xC3_212);
    let mut leaked = 0u32;
    let mut conveyor_test_slots = [false; 40];
    let mut conveyor_is_future = [false; 40];
    let mut next_slot = 0usize;
    let mut next_sample_idx = 0usize;

    for (idx, m) in db.matches.iter().enumerate() {
        let in_train = rng.next_f64() < 0.80;
        let is_future = m.season_idx >= cutoff;
        if in_train && is_future {
            leaked += 1;
        }
        while next_slot < 40 && idx == next_sample_idx {
            conveyor_test_slots[next_slot] = !in_train;
            conveyor_is_future[next_slot] = is_future;
            next_slot += 1;
            next_sample_idx = (next_slot * total_len) / 40;
        }
    }
    SplitSummary {
        total_rows: total,
        train_rows,
        test_rows,
        cutoff_season: cutoff,
        random_leaked_future: leaked,
        conveyor_test_slots,
        conveyor_is_future,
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

fn player_league_idx(
    db: &SoccerDb,
    player_idx: &[(u32, usize)],
    team_idx: &[(u32, usize)],
    player_api_id: u32,
) -> Option<usize> {
    let pi = lookup_orig_idx(player_idx, player_api_id)?;
    let ti = lookup_orig_idx(team_idx, db.players[pi].team_api_id)?;
    db.teams[ti]
        .league_id
        .checked_sub(1)
        .map(usize::from)
        .filter(|&l| l < 11)
}

#[must_use]
pub fn compute_rating_ols(db: &SoccerDb) -> RatingOlsData {
    let (b0, b1, b2) = fit_rating_beta(db);
    let player_idx = build_player_index(db);
    let team_idx = build_team_index(db);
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
        if let Some(league_idx) = player_league_idx(db, &player_idx, &team_idx, r.player_api_id) {
            // 15 two-point bins spanning [-15, +15) (bin 0: < -13, bin 7: [-1, +1) centered at 0,
            // bin 14: >= +13; bin centers -14..=+14, tails clamped to edge bins).
            let bin = (f32::midpoint(res, 15.0).floor() as i32).clamp(0, 14) as usize;
            residual_wall[league_idx][bin] += 1;
        }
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

struct TrainGdStats {
    gd_sum: Vec<f64>,
    m_cnt: Vec<u32>,
    p_base: f64,
}

fn fit_train_team_gd(db: &SoccerDb, team_idx: &[(u32, usize)]) -> TrainGdStats {
    let mut gd_sum = vec![0.0_f64; db.teams.len()];
    let mut m_cnt = vec![0u32; db.teams.len()];
    let (mut train_hw, mut train_n) = (0u32, 0u32);
    for m in db.matches.iter().filter(|m| m.season_idx < 6) {
        let diff = f64::from(m.home_team_goal) - f64::from(m.away_team_goal);
        if let Some(h) = lookup_orig_idx(team_idx, m.home_team_api_id) {
            gd_sum[h] += diff;
            m_cnt[h] += 1;
        }
        if let Some(a) = lookup_orig_idx(team_idx, m.away_team_api_id) {
            gd_sum[a] -= diff;
            m_cnt[a] += 1;
        }
        train_hw += u32::from(m.home_team_goal > m.away_team_goal);
        train_n += 1;
    }
    let p_base = (f64::from(train_hw) / f64::from(train_n.max(1))).clamp(0.05, 0.95);
    TrainGdStats {
        gd_sum,
        m_cnt,
        p_base,
    }
}

/// Computes a team's training-era mean goal difference, leaving out `exclude_diff` on training rows
/// so no match ever leaks its own goal difference into its feature.
fn team_gd_feature(
    team_idx: &[(u32, usize)],
    stats: &TrainGdStats,
    team_api_id: u32,
    exclude_diff: Option<f64>,
) -> f64 {
    let Some(i) = lookup_orig_idx(team_idx, team_api_id) else {
        return 0.0;
    };
    let (sum, cnt) = exclude_diff.map_or_else(
        || (stats.gd_sum[i], stats.m_cnt[i]),
        |d| (stats.gd_sum[i] - d, stats.m_cnt[i].saturating_sub(1)),
    );
    if cnt > 0 {
        sum / f64::from(cnt)
    } else {
        0.0
    }
}

fn match_gd_diff_feature(
    m: &dds_sim_core::MatchRow,
    team_idx: &[(u32, usize)],
    stats: &TrainGdStats,
) -> f64 {
    let (ex_h, ex_a) = if m.season_idx < 6 {
        let d = f64::from(m.home_team_goal) - f64::from(m.away_team_goal);
        (Some(d), Some(-d))
    } else {
        (None, None)
    };
    let h_gd = team_gd_feature(team_idx, stats, m.home_team_api_id, ex_h);
    let a_gd = team_gd_feature(team_idx, stats, m.away_team_api_id, ex_a);
    h_gd - a_gd
}

fn sigmoid(z: f64) -> f64 {
    1.0 / (1.0 + (-z).exp())
}

fn fit_logistic_gd(db: &SoccerDb, team_idx: &[(u32, usize)], stats: &TrainGdStats) -> (f64, f64) {
    // Fit intercept w0 and slope w1 strictly on training seasons (0..6) with leave-one-match-out GD features.
    let (mut w0, mut w1) = (0.0_f64, 0.0_f64);
    let lr = 1.4_f64;
    for _ in 0..32 {
        let (mut g0, mut g1, mut count) = (0.0_f64, 0.0_f64, 0.0_f64);
        for row in db.matches.iter().filter(|m| m.season_idx < 6) {
            let feat = match_gd_diff_feature(row, team_idx, stats);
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
    team_idx: &[(u32, usize)],
    stats: &TrainGdStats,
    weights: (f64, f64),
) -> EvalAccum {
    let (w0, w1) = weights;
    let p_base = stats.p_base;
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
        let feat = match_gd_diff_feature(m, team_idx, stats);
        let prob = sigmoid(w0 + w1 * feat).clamp(0.02, 0.98);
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

/// Fits a 1-feature logistic regression strictly on training seasons `0..6`.
///
/// Uses leave-one-match-out team goal difference on training rows so no match leaks its own
/// target, and evaluates strictly held-out out-of-sample calibration, accuracy, and log-loss
/// on seasons `6..8`. Seasons `0..6` metrics are in-sample (visually separated in scene 11).
#[must_use]
pub fn compute_model_eval(db: &SoccerDb) -> ModelEvalData {
    let team_idx = build_team_index(db);
    let stats = fit_train_team_gd(db, &team_idx);
    let (w0, w1) = fit_logistic_gd(db, &team_idx, &stats);
    let acc = accumulate_eval_matches(db, &team_idx, &stats, (w0, w1));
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
        p_base: stats.p_base as f32,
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

        let dup = compute_duplicate_timeline(&db, 0);
        assert_eq!(dup.slots.len(), 32);
        assert_eq!(dup.dup_rows, 15);
        assert_eq!(dup.gap_slots, 5);
        let dup1 = compute_duplicate_timeline(&db, 1);
        let dup2 = compute_duplicate_timeline(&db, 2);
        let dup3 = compute_duplicate_timeline(&db, 3);
        assert_eq!((dup1.dup_rows, dup1.gap_slots), (19, 3));
        assert_eq!((dup2.dup_rows, dup2.gap_slots), (10, 7));
        assert_eq!((dup3.dup_rows, dup3.gap_slots), (22, 4));
    }

    fn team_match_points(m: &dds_sim_core::MatchRow, team_id: u32) -> Option<u8> {
        let (scored, conceded) = if m.home_team_api_id == team_id {
            (m.home_team_goal, m.away_team_goal)
        } else if m.away_team_api_id == team_id {
            (m.away_team_goal, m.home_team_goal)
        } else {
            return None;
        };
        Some(match scored.cmp(&conceded) {
            std::cmp::Ordering::Greater => 3,
            std::cmp::Ordering::Equal => 1,
            std::cmp::Ordering::Less => 0,
        })
    }

    #[test]
    fn c3_form_trails_matches_exact_rolling_five_match_window() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let ft = compute_form_trails(&db, 1);
        assert_eq!(ft.trails.len(), 10);
        assert_eq!(ft.trails[0].len(), 38);
        // Verify exact rolling 5-match window bounds (partial rounds 0..4 and full rounds 4..38)
        // plus exact match against independent rolling-window sum for league-1 team 0.
        let t0_id = db
            .teams
            .iter()
            .find(|t| t.league_id == 1)
            .unwrap()
            .team_api_id;
        let pts_seq: Vec<u8> = db
            .matches
            .iter()
            .filter(|m| m.league_id == 1 && m.season_idx == 6)
            .filter_map(|m| team_match_points(m, t0_id))
            .collect();
        let expected_trail: Vec<u8> = (0..pts_seq.len())
            .map(|r| pts_seq[r.saturating_sub(4)..=r].iter().copied().sum())
            .collect();
        assert_eq!(ft.trails[0], expected_trail);
        assert!(ft.trails[0][0] <= 3 && ft.trails[0][1] <= 6);
        assert!(ft.trails[0].iter().all(|&v| v <= 15));
        assert!(ft.trails[0].iter().max() > ft.trails[0].iter().min());
    }

    #[test]
    fn c3_rest_surface_and_split_kernels_satisfy_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let rs = compute_rest_surface(&db);
        assert!(rs.baseline_rate > 0.40 && rs.baseline_rate < 0.55);
        assert!(rs.rates.iter().flatten().all(|&r| (0.0..=1.0).contains(&r)));
        // Every league must have real matches in ALL 8 rest bins (0..=7, <= -3 through >= +4 days).
        for (l, row) in rs.bin_counts.iter().enumerate() {
            for (b, &cnt) in row.iter().enumerate() {
                assert!(cnt > 0, "league {l} rest bin {b} was empty");
            }
        }

        let sp = compute_split_summary(&db, DEFAULT_SEED);
        assert_eq!(sp.train_rows + sp.test_rows, sp.total_rows);
        assert!(sp.random_leaked_future > 4000);
        let test_slots = sp.conveyor_test_slots.iter().filter(|&&t| t).count();
        assert!(test_slots > 0 && test_slots < 40);
        assert!(sp.conveyor_is_future.iter().any(|&f| f));
        assert!(sp.conveyor_is_future.iter().any(|&f| !f));
    }

    #[test]
    fn c3_ols_eval_and_edge_kernels_satisfy_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let sp = compute_split_summary(&db, DEFAULT_SEED);
        let ols = compute_rating_ols(&db);
        assert_eq!(ols.sample_pts.len(), 180);
        assert!(ols.rmse > 0.5 && ols.rmse < 8.0);
        assert!(ols.max_wall_bin > 10);
        let wall_sum: u32 = ols.residual_wall.iter().flatten().sum();
        assert_eq!(wall_sum, db.player_attributes.len() as u32);

        // Cover singular 3x3 branch.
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
        // Verify team_gd_feature zero-count branch (team with 0 matches in seasons 0..6).
        let zero_stats = TrainGdStats {
            gd_sum: vec![0.0; partial.teams.len()],
            m_cnt: vec![0; partial.teams.len()],
            p_base: 0.5,
        };
        let t_idx = build_team_index(&partial);
        assert_eq!(
            team_gd_feature(&t_idx, &zero_stats, partial.teams[0].team_api_id, None),
            0.0
        );
        partial.teams.clear();
        let empty_rest = compute_rest_surface(&partial);
        assert_eq!(empty_rest.baseline_rate, 0.0);
        let empty_eval = compute_model_eval(&partial);
        assert!(empty_eval.p_base > 0.40);
        partial.matches.clear();
        let empty_dup = compute_duplicate_timeline(&partial, 0);
        assert_eq!(empty_dup.dup_rows, 0);
        assert_eq!(empty_dup.gap_slots, 32);
    }

    #[test]
    fn out_of_order_teams_and_players_preserve_exact_ols_rest_and_eval() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let ols_orig = compute_rating_ols(&db);
        let rest_orig = compute_rest_surface(&db);
        let eval_orig = compute_model_eval(&db);

        let mut reordered = db;
        reordered.teams.reverse();
        reordered.players.reverse();
        reordered.matches.reverse();

        let ols_rev = compute_rating_ols(&reordered);
        let rest_rev = compute_rest_surface(&reordered);
        let eval_rev = compute_model_eval(&reordered);

        assert_eq!(ols_rev.residual_wall, ols_orig.residual_wall);
        assert_eq!(rest_rev.bin_counts, rest_orig.bin_counts);
        assert_eq!(rest_rev.rates, rest_orig.rates);
        assert_eq!(
            rest_rev.baseline_rate.to_bits(),
            rest_orig.baseline_rate.to_bits()
        );
        assert!((eval_rev.ece - eval_orig.ece).abs() < 1e-5);
        for s in 0..8 {
            assert!((eval_rev.log_loss[s] - eval_orig.log_loss[s]).abs() < 1e-5);
        }
    }

    #[test]
    fn null_grid_samples_evenly_across_entire_player_attributes_table() {
        let mut db = SoccerDb::generate(DEFAULT_SEED);
        let len = db.player_attributes.len();
        assert!(len > 144);
        // Place a distinct sentinel in the last evenly-spaced sample slot ((143 * len) / 144).
        let last_slot_idx = (143 * len) / 144;
        assert!(last_slot_idx > (len * 9) / 10);
        db.player_attributes[last_slot_idx].stamina = None;
        let ng_null = compute_null_grid(&db);
        assert!(ng_null.is_null[143]);

        db.player_attributes[last_slot_idx].stamina = Some(88);
        let ng_val = compute_null_grid(&db);
        assert!(!ng_val.is_null[143]);
        assert!((ng_val.values[143] - 0.88).abs() < 1e-5);
    }

    #[test]
    fn rest_surface_preserves_monotonic_last_day_on_out_of_order_kickoffs() {
        let mut slot = Some(100u16);
        advance_last_day(&mut slot, 90);
        assert_eq!(slot, Some(100));
        advance_last_day(&mut slot, 107);
        assert_eq!(slot, Some(107));

        // Guard non-monotonic kickoff (kickoff < last_day) AND out-of-range league_id (0 and 12
        // with strictly advancing kickoff > last_day so the league_id bounds check is reached).
        let db = SoccerDb::generate(DEFAULT_SEED);
        let t_idx = build_team_index(&db);
        let mut last_day = vec![Some(500u16); db.teams.len()];
        let mut hw = [[0u32; 8]; 11];
        let mut tot = [[0u32; 8]; 11];
        assert_eq!(
            record_rest_match(
                &db.matches[0],
                100,
                &t_idx,
                &mut last_day,
                &mut hw,
                &mut tot
            ),
            (0, 0)
        );
        for bad_league in [0u16, 12u16] {
            let mut bad_match = db.matches[0].clone();
            bad_match.league_id = bad_league;
            assert_eq!(
                record_rest_match(&bad_match, 505, &t_idx, &mut last_day, &mut hw, &mut tot),
                (0, 0),
                "out-of-range league_id={bad_league} must be ignored cleanly"
            );
        }
        assert_eq!(tot.iter().flatten().sum::<u32>(), 0);
    }

    #[test]
    fn empty_player_attributes_and_orphan_league_attribution_handled_safely() {
        let mut db = SoccerDb::generate(DEFAULT_SEED);
        let base_ols = compute_rating_ols(&db);

        // Derive per-league attribute counts independently from db.players + db.teams
        // (without calling player_league_idx) so any league shift/swap bug fails this test.
        let team_league: std::collections::BTreeMap<u32, u16> = db
            .teams
            .iter()
            .map(|t| (t.team_api_id, t.league_id))
            .collect();
        let player_team: std::collections::BTreeMap<u32, u32> = db
            .players
            .iter()
            .map(|p| (p.player_api_id, p.team_api_id))
            .collect();
        let mut expected_per_league = [0u32; 11];
        for r in &db.player_attributes {
            let tid = player_team[&r.player_api_id];
            let lid = team_league[&tid];
            assert!((1..=11).contains(&lid));
            expected_per_league[usize::from(lid - 1)] += 1;
        }
        for (l, &exp) in expected_per_league.iter().enumerate() {
            let row_sum: u32 = base_ols.residual_wall[l].iter().sum();
            assert_eq!(
                row_sum, exp,
                "league {l} residual_wall attribution mismatch"
            );
            assert!(row_sum > 0, "league {l} expected nonzero attributes");
        }

        // Inject an orphan attribute row (unknown player_api_id): must NOT spill into ENG (row 0)!
        let mut orphan = db.player_attributes[0].clone();
        orphan.player_api_id = 999_999_999;
        db.player_attributes.push(orphan);
        let with_orphan = compute_rating_ols(&db);
        let eng_before: u32 = base_ols.residual_wall[0].iter().sum();
        let eng_after: u32 = with_orphan.residual_wall[0].iter().sum();
        assert_eq!(eng_after, eng_before);
        let wall_total: u32 = with_orphan.residual_wall.iter().flatten().sum();
        assert_eq!(wall_total, (db.player_attributes.len() - 1) as u32);

        // Empty player_attributes returns zero-filled 18x8 null grid without panicking.
        db.player_attributes.clear();
        let empty_ng = compute_null_grid(&db);
        assert_eq!((empty_ng.rows, empty_ng.cols), (18, 8));
        assert_eq!(empty_ng.null_count, 0);
        assert_eq!(empty_ng.total_cells, 144);
        assert!(empty_ng.is_null.iter().all(|&b| !b));
        assert!(empty_ng.values.iter().all(|&v| v == 0.0));
    }
}

#[cfg(test)]
mod summarize_calibration_pins {
    use super::{summarize_calibration, EvalAccum};

    #[test]
    fn summarize_calibration_pins_bin_means_max_count_and_ece() {
        // Bin 0: 2 matches, pred sum 0.6 (mean 0.3), 1 home win (rate 0.5).
        // Bin 9: 3 matches, pred sum 2.7 (mean 0.9), 3 home wins (rate 1.0).
        let mut cal_pred_sum = [0.0_f64; 10];
        cal_pred_sum[0] = 0.6;
        cal_pred_sum[9] = 2.7;
        let acc = EvalAccum {
            cal_pred_sum,
            cal_obs_sum: [1, 0, 0, 0, 0, 0, 0, 0, 0, 3],
            cal_counts: [2, 0, 0, 0, 0, 0, 0, 0, 0, 3],
            cal_total: 5,
            base_ok: [0; 8],
            log_ok: [0; 8],
            base_ll: [0.0; 8],
            log_ll: [0.0; 8],
            s_cnt: [0; 8],
        };
        let (pred_mean, obs_rate, max_count, ece) = summarize_calibration(&acc);
        let tol = 1e-6;
        assert!((f64::from(pred_mean[0]) - 0.3).abs() < tol);
        assert!((f64::from(pred_mean[9]) - 0.9).abs() < tol);
        assert!((f64::from(obs_rate[0]) - 0.5).abs() < tol);
        assert!((f64::from(obs_rate[9]) - 1.0).abs() < tol);
        assert_eq!(max_count, 3);
        // ECE = (2/5) * |0.3 - 0.5| + (3/5) * |0.9 - 1.0| = 0.08 + 0.06 = 0.14
        assert!((f64::from(ece) - 0.14).abs() < tol);
    }
}

#[cfg(test)]
mod base_rate_clamp_and_cutoff {
    use super::compute_model_eval;
    use dds_sim_core::{SoccerDb, DEFAULT_SEED};

    // Replaces db.matches with one clone of db.matches[0] per (season_idx, home goals, away goals) row.
    fn p_base_for(rows: &[(u8, u8, u8)]) -> f32 {
        let mut db = SoccerDb::generate(DEFAULT_SEED);
        let template = db.matches[0].clone();
        db.matches = rows
            .iter()
            .map(|&(season_idx, home_goal, away_goal)| {
                let mut m = template.clone();
                m.season_idx = season_idx;
                m.home_team_goal = home_goal;
                m.away_team_goal = away_goal;
                m
            })
            .collect();
        compute_model_eval(&db).p_base
    }

    #[test]
    fn p_base_clamps_up_to_lower_bound_when_no_home_wins() {
        let p = p_base_for(&[(0, 0, 1); 4]);
        assert!((f64::from(p) - 0.05).abs() < 1e-6);
    }

    #[test]
    fn p_base_clamps_down_to_upper_bound_when_all_home_wins() {
        let p = p_base_for(&[(0, 1, 0); 4]);
        assert!((f64::from(p) - 0.95).abs() < 1e-6);
    }

    #[test]
    fn p_base_trains_on_season_5_and_ignores_season_6() {
        let mut rows: [(u8, u8, u8); 8] = [(5, 1, 0); 8];
        rows[4..].fill((6, 0, 1));
        let p = p_base_for(&rows);
        assert!((f64::from(p) - 0.95).abs() < 1e-6);
    }
}
