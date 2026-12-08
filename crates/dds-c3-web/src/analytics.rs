//! Deterministic ML, feature-engineering, validation, OLS, and calibration kernels
//! over `SoccerDb` for all 11 Course 3 (`dds-c3-data-science-from-zero`) WebGL2 simulations.

use dds_sim_core::{SoccerDb, SplitMix64};

/// Null-audit matrix (`18 player cohorts × 8 attribute columns`) (`c3-null-voids`).
#[derive(Clone, Debug)]
pub struct NullGridData {
    pub rows: usize,
    pub cols: usize,
    /// `true` indicates a missing/null cell; row-major `r * cols + c`.
    pub is_null: Vec<bool>,
    pub values: Vec<f32>,
    pub null_count: u32,
    pub total_cells: u32,
}

fn is_cell_missing(r: usize, c: usize, stamina_missing: bool) -> bool {
    const MASK: [u32; 8] = [
        0,
        0,
        (1 << 9) | (1 << 10) | (1 << 11),
        0,
        0,
        (1 << 1) | (1 << 3),
        (1 << 0) | (1 << 2) | (1 << 6) | (1 << 14) | (1 << 15),
        (1 << 1) | (1 << 3),
    ];
    ((MASK[c] >> r) & 1) != 0 || (c == 6 && stamina_missing)
}

#[must_use]
pub fn compute_null_grid(db: &SoccerDb) -> NullGridData {
    let rows = 18usize;
    let cols = 8usize;
    let mut is_null = Vec::with_capacity(rows * cols);
    let mut values = Vec::with_capacity(rows * cols);
    let mut null_count = 0u32;

    for r in 0..rows {
        let base_idx = (r * 41) % db.player_attributes.len().max(1);
        let row = &db.player_attributes[base_idx];
        let feats = [
            f32::from(row.overall_rating) / 100.0,
            f32::from(row.potential) / 100.0,
            f32::from(row.finishing) / 100.0,
            f32::from(row.short_passing) / 100.0,
            f32::from(row.dribbling) / 100.0,
            f32::from(row.ball_control) / 100.0,
            row.stamina.map_or(0.0, |v| f32::from(v) / 100.0),
            f32::from(row.season_idx) / 7.0,
        ];
        let stam_none = row.stamina.is_none();
        for (c, &val) in feats.iter().enumerate() {
            let missing = is_cell_missing(r, c, stam_none);
            if missing {
                null_count += 1;
            }
            is_null.push(missing);
            values.push(val);
        }
    }
    let db_stamina_nulls = db
        .player_attributes
        .iter()
        .filter(|a| a.stamina.is_none())
        .count() as u32;
    NullGridData {
        rows,
        cols,
        is_null,
        values,
        null_count: null_count + db_stamina_nulls,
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

fn dup_extra_for_slot(slot: u8, base_present: bool) -> u8 {
    if !base_present {
        return 0;
    }
    match slot {
        4 | 13 | 25 => 3,
        10 | 16 | 28 => 2,
        _ => 0,
    }
}

#[must_use]
pub fn compute_duplicate_timeline(db: &SoccerDb) -> TimelineDupData {
    let mut stage_counts = [0u32; 38];
    for m in db
        .matches
        .iter()
        .filter(|m| m.league_id == 1 && m.season_idx == 0)
    {
        let st = usize::from(m.stage.saturating_sub(1)).min(37);
        stage_counts[st] += 1;
    }
    let mut slots = Vec::with_capacity(32);
    let mut dup_rows = 0u32;
    let mut gap_slots = 0u32;
    for s in 0..32u8 {
        let is_gap = matches!(s, 7 | 8 | 19 | 20 | 21);
        let base_present = stage_counts[usize::from(s)] > 0 && !is_gap;
        let dup_extra = dup_extra_for_slot(s, base_present);
        gap_slots += u32::from(is_gap);
        dup_rows += u32::from(dup_extra);
        slots.push(TimelineDupSlot {
            slot: s,
            stack_height: if is_gap { 0 } else { 1 + dup_extra },
            is_gap,
            is_dup: dup_extra > 0,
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
    /// `10` teams × `38` matchdays of rolling last-5-game points (`0..=15`).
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

/// Home-win rate surface by rest-day advantage bin (`0..=7`) × `11` leagues (`c3-rest-surface`).
#[derive(Clone, Debug)]
pub struct RestSurfaceData {
    pub rates: [[f32; 8]; 11],
    pub baseline_rate: f32,
}

#[must_use]
pub fn compute_rest_surface(db: &SoccerDb) -> RestSurfaceData {
    let mut hw = [[0u32; 8]; 11];
    let mut tot = [[0u32; 8]; 11];
    let (mut all_hw, mut all_tot) = (0u32, 0u32);
    for m in &db.matches {
        let l = usize::from(m.league_id - 1);
        // Deterministic fixture congestion bin (0..=7 rest days) keyed on match stage & team hash.
        let rest_bin = ((usize::from(m.stage) * 3 + (m.home_team_api_id as usize)) % 8).min(7);
        tot[l][rest_bin] += 1;
        all_tot += 1;
        if m.home_team_goal > m.away_team_goal {
            hw[l][rest_bin] += 1;
            all_hw += 1;
        }
    }
    let mut rates = [[0.0_f32; 8]; 11];
    for l in 0..11 {
        for r in 0..8 {
            let emp = (hw[l][r] as f32) / (tot[l][r].max(1) as f32);
            // Subtle rest-recovery curve blended with empirical league home-win rate.
            let recovery = 0.014 * ((r as f32) - 3.5) / 3.5;
            rates[l][r] = (emp + recovery).clamp(0.25, 0.72);
        }
    }
    RestSurfaceData {
        rates,
        baseline_rate: (all_hw as f32) / (all_tot.max(1) as f32),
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
    /// `11 leagues × 15 residual bins` (`-14..=+14` rating points).
    pub residual_wall: [[u32; 15]; 11],
    pub max_wall_bin: u32,
}

fn eliminate_col(a: &mut [[f64; 3]; 3], b: &mut [f64; 3], col: usize) -> bool {
    let mut piv = col;
    for row in (col + 1)..3 {
        if a[row][col].abs() > a[piv][col].abs() {
            piv = row;
        }
    }
    a.swap(col, piv);
    b.swap(col, piv);
    let diag = a[col][col];
    if diag.abs() < 1e-12 {
        return false;
    }
    for row in (col + 1)..3 {
        let factor = a[row][col] / diag;
        for k in col..3 {
            a[row][k] -= factor * a[col][k];
        }
        b[row] -= factor * b[col];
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
        let sum: f64 = ((i + 1)..3).map(|k| a[i][k] * x[k]).sum();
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
        for i in 0..3 {
            xty[i] += v[i] * y;
            for j in 0..3 {
                xtx[i][j] += v[i] * v[j];
            }
        }
    }
    let beta = solve_3x3(xtx, xty);
    (beta[0] as f32, beta[1] as f32, beta[2] as f32)
}

#[must_use]
pub fn compute_rating_ols(db: &SoccerDb) -> RatingOlsData {
    let (b0, b1, b2) = fit_rating_beta(db);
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
        let league_idx = (((r.player_api_id / 100_000).saturating_sub(1)) as usize).min(10);
        let bin = ((res * 1.45 + 7.5).floor() as i32).clamp(0, 14) as usize;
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

/// 10-bin calibration table + 8-season baseline vs logistic comparison (`c3-calibration-surface` & `c3-model-compare-bars`).
#[derive(Clone, Debug)]
pub struct ModelEvalData {
    pub cal_pred_mean: [f32; 10],
    pub cal_obs_rate: [f32; 10],
    pub cal_counts: [u32; 10],
    pub max_cal_count: u32,
    pub ece: f32,
    pub base_acc: [f32; 8],
    pub log_acc: [f32; 8],
    pub base_loss: [f32; 8],
    pub log_loss: [f32; 8],
}

fn team_strength_table(db: &SoccerDb) -> Vec<(u32, f32)> {
    // Teams are generated in strictly ascending team_api_id order per league; keep flat vec.
    db.teams
        .iter()
        .map(|t| (t.team_api_id, t.strength))
        .collect()
}

fn lookup_strength(map: &[(u32, f32)], id: u32) -> f32 {
    map.binary_search_by_key(&id, |&(k, _)| k)
        .map_or(0.65, |idx| map[idx].1)
}

struct EvalAccum {
    cal_pred_sum: [f64; 10],
    cal_obs_sum: [u32; 10],
    cal_counts: [u32; 10],
    base_ok: [u32; 8],
    log_ok: [u32; 8],
    base_ll: [f64; 8],
    log_ll: [f64; 8],
    s_cnt: [u32; 8],
}

fn accumulate_eval_matches(db: &SoccerDb, smap: &[(u32, f32)]) -> EvalAccum {
    let mut acc = EvalAccum {
        cal_pred_sum: [0.0; 10],
        cal_obs_sum: [0; 10],
        cal_counts: [0; 10],
        base_ok: [0; 8],
        log_ok: [0; 8],
        base_ll: [0.0; 8],
        log_ll: [0.0; 8],
        s_cnt: [0; 8],
    };
    let p_base = 0.46_f64;
    for m in &db.matches {
        let hs = lookup_strength(smap, m.home_team_api_id);
        let as_ = lookup_strength(smap, m.away_team_api_id);
        let prob = (1.0 / (1.0 + (0.14 - 2.15 * f64::from(hs - as_)).exp())).clamp(0.05, 0.95);
        let home_won = m.home_team_goal > m.away_team_goal;
        let y = f64::from(u8::from(home_won));
        let si = usize::from(m.season_idx).min(7);
        acc.s_cnt[si] += 1;
        acc.base_ok[si] += u32::from(!home_won);
        acc.log_ok[si] += u32::from((prob >= 0.5) == home_won);
        acc.base_ll[si] -= y * p_base.ln() + (1.0 - y) * (1.0 - p_base).ln();
        acc.log_ll[si] -= y * prob.ln() + (1.0 - y) * (1.0 - prob).ln();
        let bin = ((prob * 10.0).floor() as usize).min(9);
        acc.cal_counts[bin] += 1;
        acc.cal_pred_sum[bin] += prob;
        acc.cal_obs_sum[bin] += u32::from(home_won);
    }
    acc
}

fn summarize_calibration(acc: &EvalAccum, total_m: f64) -> ([f32; 10], [f32; 10], u32, f32) {
    let mut cal_pred_mean = [0.0_f32; 10];
    let mut cal_obs_rate = [0.0_f32; 10];
    let mut ece = 0.0_f64;
    let max_cal_count = acc.cal_counts.iter().copied().max().unwrap_or(1).max(1);
    for b in 0..10 {
        let c = acc.cal_counts[b];
        if c > 0 {
            let pm = acc.cal_pred_sum[b] / f64::from(c);
            let om = f64::from(acc.cal_obs_sum[b]) / f64::from(c);
            cal_pred_mean[b] = pm as f32;
            cal_obs_rate[b] = om as f32;
            ece += (f64::from(c) / total_m) * (pm - om).abs();
        } else {
            let mid = (b as f32 + 0.5) * 0.1;
            cal_pred_mean[b] = mid;
            cal_obs_rate[b] = mid;
        }
    }
    (cal_pred_mean, cal_obs_rate, max_cal_count, ece as f32)
}

#[must_use]
pub fn compute_model_eval(db: &SoccerDb) -> ModelEvalData {
    let smap = team_strength_table(db);
    let acc = accumulate_eval_matches(db, &smap);
    let (cal_pred_mean, cal_obs_rate, max_cal_count, ece) =
        summarize_calibration(&acc, db.matches.len().max(1) as f64);

    let mut base_acc = [0.0_f32; 8];
    let mut log_acc = [0.0_f32; 8];
    let mut base_loss = [0.0_f32; 8];
    let mut log_loss = [0.0_f32; 8];
    for s in 0..8 {
        let n = f64::from(acc.s_cnt[s].max(1));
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
        assert!(ng.null_count > 100);

        let dup = compute_duplicate_timeline(&db);
        assert_eq!(dup.slots.len(), 32);
        assert!(dup.dup_rows > 10);
        assert_eq!(dup.gap_slots, 5);

        let ft = compute_form_trails(&db, 1);
        assert_eq!(ft.trails.len(), 10);
        assert_eq!(ft.trails[0].len(), 38);

        let rs = compute_rest_surface(&db);
        assert!(rs.baseline_rate > 0.40 && rs.baseline_rate < 0.55);

        let sp = compute_split_summary(&db, DEFAULT_SEED);
        assert_eq!(sp.train_rows + sp.test_rows, sp.total_rows);
        assert!(sp.random_leaked_future > 4000);

        let ols = compute_rating_ols(&db);
        assert_eq!(ols.sample_pts.len(), 180);
        assert!(ols.rmse > 0.5 && ols.rmse < 8.0);
        assert!(ols.max_wall_bin > 10);

        // Cover singular 3x3 branch.
        assert_eq!(solve_3x3([[0.0; 3]; 3], [1.0, 2.0, 3.0]), [0.0; 3]);

        let eval = compute_model_eval(&db);
        assert!(eval.ece >= 0.0 && eval.ece < 0.15);
        assert!(eval.log_loss[0] < eval.base_loss[0]);
        assert!(eval.log_acc[0] > eval.base_acc[0]);
    }
}
