//! Deterministic SQL-modeled Elo, recursive CTE layers, invariant check towers,
//! and MVP view models over `SoccerDb`.

use dds_sim_core::{MatchRow, SoccerDb};

pub const ELO_BASE: f32 = 1500.0;
pub const K_GRID: [f32; 7] = [5.0, 10.0, 15.0, 20.0, 30.0, 40.0, 60.0];
pub const HA_GRID: [f32; 7] = [0.0, 40.0, 80.0, 100.0, 130.0, 160.0, 200.0];

/// Compact insertion sort (keeps WASM compact without `driftsort` monomorphization bloat).
pub fn sort_small_by<T>(slice: &mut [T], mut cmp: impl FnMut(&T, &T) -> std::cmp::Ordering) {
    for i in 1..slice.len() {
        let mut j = i;
        while j > 0 && cmp(&slice[j], &slice[j - 1]) == std::cmp::Ordering::Less {
            slice.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// Logistic expected home win score (`10^x = exp(x * ln 10)`).
#[must_use]
pub fn sql_elo_expected(home_r: f32, away_r: f32, home_adv: f32) -> f32 {
    let diff = (away_r - (home_r + home_adv)) * (std::f32::consts::LN_10 / 400.0);
    1.0 / (1.0 + diff.exp())
}

/// Actual score (`CASE WHEN home > away THEN 1.0 WHEN home = away THEN 0.5 ELSE 0.0 END`).
#[must_use]
pub fn sql_actual_case(hg: u8, ag: u8) -> f32 {
    match hg.cmp(&ag) {
        std::cmp::Ordering::Greater => 1.0,
        std::cmp::Ordering::Equal => 0.5,
        std::cmp::Ordering::Less => 0.0,
    }
}

/// Collect league-season matches explicitly ordered by `(day_index, match_api_id)`.
fn ordered_season_matches(db: &SoccerDb, league_id: u16, season_idx: u8) -> Vec<&MatchRow> {
    let clamped = season_idx.min(7);
    let mut rows: Vec<&MatchRow> = db
        .matches
        .iter()
        .filter(|m| m.league_id == league_id && m.season_idx == clamped)
        .collect();
    rows.sort_unstable_by_key(|m| (m.day_index, m.match_api_id));
    rows
}

/// Pre-resolve `(home_idx, away_idx, home_goals, away_goals)` against sorted `team_ids` using
/// binary search so unknown-team rows are skipped BEFORE computing stride & total.
fn resolve_season_matches(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    sorted_team_ids: &[u32],
) -> Vec<(usize, usize, u8, u8)> {
    ordered_season_matches(db, league_id, season_idx)
        .into_iter()
        .filter_map(|m| {
            let hi = sorted_team_ids.binary_search(&m.home_team_api_id).ok()?;
            let ai = sorted_team_ids.binary_search(&m.away_team_api_id).ok()?;
            Some((hi, ai, m.home_team_goal, m.away_team_goal))
        })
        .collect()
}

/// Recursive CTE unroll in `(day_index, match_api_id)` order: returns `(layers, final_team_elos, mse)`
/// where `layers` samples `max_layers` evenly-spaced season checkpoints spanning match 0 through the
/// final resolved match of the season (even when unknown-team rows are skipped).
#[must_use]
pub fn sql_recursive_cte_layers(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    k_factor: f32,
    home_adv: f32,
    max_layers: usize,
) -> (Vec<[f32; 8]>, Vec<(u32, f32)>, f32) {
    let mut teams: Vec<(u32, f32)> = db
        .teams
        .iter()
        .filter(|t| t.league_id == league_id)
        .map(|t| (t.team_api_id, ELO_BASE))
        .collect();
    sort_small_by(&mut teams, |a, b| a.0.cmp(&b.0));
    let team_ids: Vec<u32> = teams.iter().map(|t| t.0).collect();
    let resolved = resolve_season_matches(db, league_id, season_idx, &team_ids);
    let total = resolved.len();
    let target_layers = max_layers.max(1);
    let stride = (total / target_layers).max(1);

    let mut layers: Vec<[f32; 8]> = Vec::with_capacity(target_layers + 1);
    layers.push([ELO_BASE; 8]);

    let mut sq_err = 0.0_f32;
    let mut cnt = 0usize;

    for (hi, ai, hg, ag) in resolved {
        let exp = sql_elo_expected(teams[hi].1, teams[ai].1, home_adv);
        let act = sql_actual_case(hg, ag);
        let err = act - exp;
        sq_err += err * err;
        cnt += 1;
        let delta = k_factor * err;
        teams[hi].1 += delta;
        teams[ai].1 -= delta;

        let take_snap =
            (cnt.is_multiple_of(stride) && layers.len() < target_layers) || cnt == total;
        if take_snap && layers.len() <= target_layers {
            layers.push(std::array::from_fn(|i| {
                teams.get(i).map_or(ELO_BASE, |t| t.1)
            }));
        }
    }
    let mse = sq_err / (cnt.max(1) as f32);
    (layers, teams, mse)
}

/// Independent `f64` numerical cross-check evaluator (`10^(diff/400)`): filters, sorts,
/// resolves teams, and scores matches directly without sharing `ordered_season_matches`,
/// `resolve_season_matches`, `sql_elo_expected`, or `sql_actual_case` with the `f32` replay.
fn reference_elo_mse_f64(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    k_factor: f64,
    home_adv: f64,
) -> f32 {
    let clamped = season_idx.min(7);
    let mut ratings: Vec<(u32, f64)> = db
        .teams
        .iter()
        .filter(|t| t.league_id == league_id)
        .map(|t| (t.team_api_id, 1500.0_f64))
        .collect();
    let mut rows: Vec<&MatchRow> = db
        .matches
        .iter()
        .filter(|m| m.league_id == league_id && m.season_idx == clamped)
        .collect();
    rows.sort_by_key(|m| (m.day_index, m.match_api_id));
    let mut sq_err = 0.0_f64;
    let mut cnt = 0usize;
    for m in rows {
        let (Some(hi), Some(ai)) = (
            ratings.iter().position(|&(id, _)| id == m.home_team_api_id),
            ratings.iter().position(|&(id, _)| id == m.away_team_api_id),
        ) else {
            continue;
        };
        let exp = 1.0 / (1.0 + 10.0_f64.powf((ratings[ai].1 - (ratings[hi].1 + home_adv)) / 400.0));
        let act = match m.home_team_goal.cmp(&m.away_team_goal) {
            std::cmp::Ordering::Greater => 1.0_f64,
            std::cmp::Ordering::Equal => 0.5_f64,
            std::cmp::Ordering::Less => 0.0_f64,
        };
        let err = act - exp;
        sq_err += err * err;
        cnt += 1;
        let delta = k_factor * err;
        ratings[hi].1 += delta;
        ratings[ai].1 -= delta;
    }
    (sq_err / (cnt.max(1) as f64)) as f32
}

/// Count how many cells across two 7×7 MSE grids agree within `tol`.
#[must_use]
pub fn count_k_grid_parity(sql_grid: &[[f32; 7]; 7], ref_grid: &[[f32; 7]; 7], tol: f32) -> u32 {
    let mut ok = 0u32;
    for ki in 0..7 {
        for hi in 0..7 {
            if (sql_grid[ki][hi] - ref_grid[ki][hi]).abs() <= tol {
                ok += 1;
            }
        }
    }
    ok
}

/// 7×7 `(K, home_adv)` MSE precision cross-check comparing the `f32` recursive-CTE replay
/// against the independent `f64` reference evaluator.
#[derive(Clone, Copy, Debug)]
pub struct SqlKGridResult {
    pub grid: [[f32; 7]; 7],
    pub ref_grid: [[f32; 7]; 7],
    pub best_k: usize,
    pub best_h: usize,
    pub min_mse: f32,
    pub parity_cells: u32,
}

impl Default for SqlKGridResult {
    fn default() -> Self {
        Self {
            grid: [[0.0; 7]; 7],
            ref_grid: [[0.0; 7]; 7],
            best_k: 0,
            best_h: 0,
            min_mse: 0.0,
            parity_cells: 0,
        }
    }
}

/// SQL `elo_params` 7×7 grid MSE cross-checked cell-by-cell against `reference_elo_mse_f64`.
#[must_use]
pub fn sql_k_grid(db: &SoccerDb, league_id: u16, season_idx: u8) -> SqlKGridResult {
    let mut grid = [[0.0_f32; 7]; 7];
    let mut ref_grid = [[0.0_f32; 7]; 7];
    let mut bk = 0usize;
    let mut bh = 0usize;
    let mut best = f32::MAX;
    for (ki, &k) in K_GRID.iter().enumerate() {
        for (hi, &ha) in HA_GRID.iter().enumerate() {
            let (_, _, mse) = sql_recursive_cte_layers(db, league_id, season_idx, k, ha, 1);
            let ref_mse =
                reference_elo_mse_f64(db, league_id, season_idx, f64::from(k), f64::from(ha));
            grid[ki][hi] = mse;
            ref_grid[ki][hi] = ref_mse;
            if mse < best {
                best = mse;
                bk = ki;
                bh = hi;
            }
        }
    }
    let parity_cells = count_k_grid_parity(&grid, &ref_grid, 1e-4);
    SqlKGridResult {
        grid,
        ref_grid,
        best_k: bk,
        best_h: bh,
        min_mse: best,
        parity_cells,
    }
}

/// Five data-derived SQL invariant guard tower results.
#[derive(Clone, Copy, Debug)]
pub struct CheckTower {
    pub value_norm: f32,
    pub passed: bool,
}

/// Evaluate 5 genuine data-derived invariants over the replayed season Elo table:
/// 0. Schedule completeness: `>= 2` teams and every club played the full `2 * (n - 1)` round-robin.
/// 1. Zero-sum conservation: `|mean(Elo) - 1500| < 0.01` (fails under `inject_fail`).
/// 2. Rating bounds: all clubs stay within `(1100, 1900)`.
/// 3. Rating separation: `max(Elo) - min(Elo) > 20.0` (non-degenerate ratings).
/// 4. Calibration: `mse < 0.25` (strictly beats the naive `p = 0.5` coin-flip Brier bound `0.25`).
#[must_use]
pub fn sql_check_towers(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    inject_fail: bool,
) -> [CheckTower; 5] {
    let (_, mut teams, mse) = sql_recursive_cte_layers(db, league_id, season_idx, 20.0, 100.0, 1);
    if inject_fail && !teams.is_empty() {
        teams[0].1 += 45.0;
    }
    let team_ids: Vec<u32> = teams.iter().map(|t| t.0).collect();
    let mut played = vec![0usize; teams.len()];
    for (hi, ai, _, _) in resolve_season_matches(db, league_id, season_idx, &team_ids) {
        played[hi] += 1;
        played[ai] += 1;
    }
    let expected_played = teams.len().saturating_sub(1) * 2;
    let schedule_ok = teams.len() >= 2 && played.iter().all(|&p| p == expected_played);
    let min_played = played.iter().copied().min().unwrap_or(0) as f32;
    let sched_ratio = min_played / (expected_played.max(1) as f32);

    let n = teams.len().max(1) as f32;
    let avg_elo = teams.iter().map(|t| t.1).sum::<f32>() / n;
    let mean_drift = (avg_elo - ELO_BASE).abs();
    let min_elo = teams.iter().map(|t| t.1).fold(f32::MAX, f32::min);
    let max_elo = teams.iter().map(|t| t.1).fold(f32::MIN, f32::max);
    let spread = (max_elo - min_elo).max(0.0);
    let zero_sum_ok = !teams.is_empty() && mean_drift < 0.01;
    let bounds_ok = !teams.is_empty() && min_elo > 1100.0 && max_elo < 1900.0;
    [
        CheckTower {
            value_norm: sched_ratio.clamp(0.25, 0.96),
            passed: schedule_ok,
        },
        CheckTower {
            value_norm: (1.0 - mean_drift * 0.25).clamp(0.25, 0.96),
            passed: zero_sum_ok,
        },
        CheckTower {
            value_norm: (1.0 - spread / 800.0).clamp(0.25, 0.96),
            passed: bounds_ok,
        },
        CheckTower {
            value_norm: (spread / 300.0).clamp(0.25, 0.96),
            passed: spread > 20.0,
        },
        CheckTower {
            value_norm: (1.0 - mse).clamp(0.25, 0.96),
            passed: mse < 0.25,
        },
    ]
}

/// Shared undervalued-shortlist predicate used consistently by `c5-view-dag` and
/// `c5-score-breakdown-stacks`: `score_rank <= 24 && rating_rank - score_rank >= 2`.
#[must_use]
pub const fn is_sql_shortlist(r: &SqlMvpRow) -> bool {
    r.score_rank <= 24 && (r.rating_rank as i32) - (r.score_rank as i32) >= 2
}

/// SQL `mvp_scores` view row joined with team season Elo and match stats.
#[derive(Clone, Debug)]
pub struct SqlMvpRow {
    pub player_api_id: u32,
    pub rating_norm: f32,
    pub win_share: f32,
    /// Stamina-weighted estimated starts derived from team matches played in `season_idx`.
    pub starts: u8,
    pub team_elo: f32,
    pub score: f32,
    pub rating_rank: u16,
    pub score_rank: u16,
}

#[derive(Clone, Copy, Debug)]
struct MvpInput {
    player_api_id: u32,
    rating_norm: f32,
    win_share: f32,
    starts: u8,
    team_elo: f32,
}

fn collect_team_season_stats(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
) -> Vec<(u32, f32, u16, u16)> {
    let (_, team_elos, _) = sql_recursive_cte_layers(db, league_id, season_idx, 20.0, 100.0, 1);
    let mut stats: Vec<(u32, f32, u16, u16)> = team_elos
        .into_iter()
        .map(|(tid, elo)| (tid, elo, 0u16, 0u16))
        .collect();
    let clamped = season_idx.min(7);
    for m in &db.matches {
        if m.league_id != league_id || m.season_idx != clamped {
            continue;
        }
        let (Ok(hi), Ok(ai)) = (
            stats.binary_search_by_key(&m.home_team_api_id, |s| s.0),
            stats.binary_search_by_key(&m.away_team_api_id, |s| s.0),
        ) else {
            continue;
        };
        stats[hi].2 += 1;
        stats[ai].2 += 1;
        if m.home_team_goal > m.away_team_goal {
            stats[hi].3 += 1;
        } else if m.away_team_goal > m.home_team_goal {
            stats[ai].3 += 1;
        }
    }
    stats
}

#[derive(Clone, Copy, Debug)]
struct AttrSnap {
    id: u32,
    season_idx: u8,
    overall: u8,
    finishing: u8,
    dribbling: u8,
    short_passing: u8,
    stamina: Option<u8>,
}

fn latest_league_player_attrs(
    db: &SoccerDb,
    league_players: &[(u32, usize)],
    clamped: u8,
) -> Vec<Option<AttrSnap>> {
    let mut best_attr: Vec<Option<AttrSnap>> = vec![None; league_players.len()];
    for a in &db.player_attributes {
        if a.season_idx > clamped {
            continue;
        }
        if let Ok(pos) = league_players.binary_search_by_key(&a.player_api_id, |&(pid, _)| pid) {
            let take =
                best_attr[pos].is_none_or(|prev| (a.season_idx, a.id) > (prev.season_idx, prev.id));
            if take {
                best_attr[pos] = Some(AttrSnap {
                    id: a.id,
                    season_idx: a.season_idx,
                    overall: a.overall_rating,
                    finishing: a.finishing,
                    dribbling: a.dribbling,
                    short_passing: a.short_passing,
                    stamina: a.stamina,
                });
            }
        }
    }
    best_attr
}

/// Extract league-season MVP inputs using binary search over sorted team and player tables
/// (`O(M log T + A log P)`), breaking any same-season snapshot ties by `id` for storage-order
/// independence.
fn extract_league_mvp_inputs(db: &SoccerDb, league_id: u16, season_idx: u8) -> Vec<MvpInput> {
    let clamped = season_idx.min(7);
    let team_stats = collect_team_season_stats(db, league_id, clamped);
    if team_stats.is_empty() {
        return Vec::new();
    }
    let mut league_players: Vec<(u32, usize)> = db
        .players
        .iter()
        .filter_map(|p| {
            team_stats
                .binary_search_by_key(&p.team_api_id, |s| s.0)
                .ok()
                .map(|ti| (p.player_api_id, ti))
        })
        .collect();
    league_players.sort_unstable_by_key(|&(pid, _)| pid);
    let best_attr = latest_league_player_attrs(db, &league_players, clamped);

    let mut out = Vec::with_capacity(league_players.len());
    for (idx, &(pid, ti)) in league_players.iter().enumerate() {
        let Some(snap) = best_attr[idx] else {
            continue;
        };
        let (_, telo, played, wins) = team_stats[ti];
        let played_f = f32::from(played.max(1));
        let win_rate = f32::from(wins) / played_f;
        let fit = f32::from(snap.stamina.unwrap_or(snap.overall));
        let starts_f = (played_f * ((fit - 36.0) / 60.0).clamp(0.15, 0.95)).round();
        let starts = (starts_f as u8).clamp(1, played.clamp(1, 38) as u8);
        let rating_norm = ((f32::from(snap.overall) - 45.0) / 50.0).clamp(0.0, 1.0);
        let skill_norm = (((f32::from(snap.finishing)
            + f32::from(snap.dribbling)
            + f32::from(snap.short_passing))
            / 3.0)
            - 35.0)
            / 60.0;
        let win_share = (win_rate * 0.55 + skill_norm.clamp(0.0, 1.0) * 0.45).clamp(0.05, 1.0);
        out.push(MvpInput {
            player_api_id: pid,
            rating_norm,
            win_share,
            starts,
            team_elo: telo,
        });
    }
    out
}

fn score_mvp_inputs(inputs: &[MvpInput], w_rating: f32, min_starts: u8) -> Vec<SqlMvpRow> {
    let mut rows: Vec<SqlMvpRow> = inputs
        .iter()
        .filter(|inp| min_starts == 0 || inp.starts >= min_starts)
        .map(|inp| SqlMvpRow {
            player_api_id: inp.player_api_id,
            rating_norm: inp.rating_norm,
            win_share: inp.win_share,
            starts: inp.starts,
            team_elo: inp.team_elo,
            score: w_rating * inp.rating_norm + (1.0 - w_rating) * inp.win_share,
            rating_rank: 0,
            score_rank: 0,
        })
        .collect();

    sort_small_by(&mut rows, |a, b| {
        b.rating_norm
            .total_cmp(&a.rating_norm)
            .then_with(|| a.player_api_id.cmp(&b.player_api_id))
    });
    for (i, r) in rows.iter_mut().enumerate() {
        r.rating_rank = (i + 1) as u16;
    }

    sort_small_by(&mut rows, |a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.player_api_id.cmp(&b.player_api_id))
    });
    for (i, r) in rows.iter_mut().enumerate() {
        r.score_rank = (i + 1) as u16;
    }
    rows
}

/// Compute `mvp_scores` rows for `(league_id, season_idx)` filtered by `starts >= min_starts`.
#[must_use]
pub fn sql_mvp_scores(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    w_rating: f32,
    min_starts: u8,
) -> Vec<SqlMvpRow> {
    let inputs = extract_league_mvp_inputs(db, league_id, season_idx);
    score_mvp_inputs(&inputs, w_rating, min_starts)
}

/// Computed row counts for the 7 modeled SQL views in `c5-view-dag`:
/// `[elo_params, elo_sides, elo_rec, team_elo, mvp_inputs, mvp_scores, shortlist]`.
#[must_use]
pub fn sql_view_dag_counts(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    min_starts: u8,
) -> [u32; 7] {
    let clamped = season_idx.min(7);
    let sm = db
        .matches
        .iter()
        .filter(|m| m.league_id == league_id && m.season_idx == clamped)
        .count() as u32;
    let teams = db.teams.iter().filter(|t| t.league_id == league_id).count() as u32;
    let inputs = extract_league_mvp_inputs(db, league_id, clamped);
    let all_mvp = inputs.len() as u32;
    let elig = score_mvp_inputs(&inputs, 0.7, min_starts);
    let shortlist = elig.iter().filter(|r| is_sql_shortlist(r)).count() as u32;
    let param_grid = (K_GRID.len() * HA_GRID.len()) as u32;
    [
        param_grid,
        sm * 2,
        sm * 2,
        teams,
        all_mvp,
        elig.len() as u32,
        shortlist,
    ]
}

/// Linear `O(n)` single-pass winner lookup for one `(w_rating, min_starts)` sweep cell
/// (avoids sorting all players 42 times; matches `score_mvp_inputs(...).first()` tie-breaking).
fn best_mvp_for_cell(inputs: &[MvpInput], w_rating: f32, min_starts: u8) -> (u32, f32) {
    let mut best: Option<(u32, f32)> = None;
    let w_win = 1.0 - w_rating;
    for inp in inputs {
        if min_starts != 0 && inp.starts < min_starts {
            continue;
        }
        let sc = w_rating * inp.rating_norm + w_win * inp.win_share;
        let beats = best.is_none_or(|(bpid, bsc)| {
            sc.total_cmp(&bsc)
                .then_with(|| bpid.cmp(&inp.player_api_id))
                == std::cmp::Ordering::Greater
        });
        if beats {
            best = Some((inp.player_api_id, sc));
        }
    }
    best.unwrap_or((0, 0.5))
}

/// Precomputed SQL `params` CTE sensitivity surface (`c5-sql-params-sweep`).
/// Extracts league-season inputs once and evaluates the 42-cell `(w_rating, min_starts)` sweep
/// in `O(42 * n)` linear scans.
#[must_use]
pub fn sql_params_sweep_grid(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
) -> ([[usize; 6]; 7], [[f32; 6]; 7]) {
    const WEIGHTS: [f32; 7] = [0.30, 0.40, 0.50, 0.60, 0.70, 0.80, 0.90];
    const STARTS: [u8; 6] = [6, 10, 14, 18, 22, 26];
    let inputs = extract_league_mvp_inputs(db, league_id, season_idx);
    let mut winners: Vec<u32> = Vec::new();
    let mut cell_w = [[0usize; 6]; 7];
    let mut cell_s = [[0.0_f32; 6]; 7];
    for (wi, &w) in WEIGHTS.iter().enumerate() {
        for (si, &ms) in STARTS.iter().enumerate() {
            let (pid, sc) = best_mvp_for_cell(&inputs, w, ms);
            let cidx = winners.iter().position(|&id| id == pid).unwrap_or_else(|| {
                winners.push(pid);
                winners.len() - 1
            });
            cell_w[wi][si] = cidx;
            cell_s[wi][si] = sc;
        }
    }
    (cell_w, cell_s)
}

/// Matches from the first 10 distinct `day_index` matchdays in `(day_index, match_api_id)` order,
/// returning `(day_slot_0_to_9, rank_in_day)` so every vertical stack holds genuinely same-day
/// matches without modulo-wrapping distinct matchdays into the same slot.
#[must_use]
pub fn sql_date_slot_entries(db: &SoccerDb, league_id: u16, season_idx: u8) -> Vec<(u8, u8)> {
    let matches = ordered_season_matches(db, league_id, season_idx);
    let mut distinct_days: Vec<u16> = Vec::with_capacity(10);
    let mut counts = [0u8; 10];
    let mut out = Vec::new();
    for m in matches {
        let slot = if let Some(pos) = distinct_days.iter().position(|&d| d == m.day_index) {
            pos
        } else if distinct_days.len() < 10 {
            distinct_days.push(m.day_index);
            distinct_days.len() - 1
        } else {
            break;
        };
        let rank = counts[slot];
        counts[slot] = rank.saturating_add(1);
        out.push((slot as u8, rank));
    }
    out
}

/// Non-time parameter key controlling `C5QueryCache` invalidation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct C5CacheKey {
    pub preset_idx: u8,
    pub seed: u64,
    pub league_id: u16,
    pub season_idx: u8,
    pub min_starts: u8,
    pub inject_fail: bool,
}

/// Per-parameter cached `SoccerDb` query outputs so 60 fps animation frames never rescan tables.
#[derive(Clone, Debug)]
pub struct C5QueryCache {
    pub key: Option<C5CacheKey>,
    pub rebuilds: u32,
    pub layers: Vec<[f32; 8]>,
    pub date_slots: Vec<(u8, u8)>,
    pub towers: [CheckTower; 5],
    pub k_grid: SqlKGridResult,
    pub mvp_all: Vec<SqlMvpRow>,
    pub mvp_elig: Vec<SqlMvpRow>,
    pub mvp_sweep: ([[usize; 6]; 7], [[f32; 6]; 7]),
    pub dag: [u32; 7],
}

impl Default for C5QueryCache {
    fn default() -> Self {
        let z = CheckTower {
            passed: true,
            value_norm: 0.0,
        };
        Self {
            key: None,
            rebuilds: 0,
            layers: Vec::new(),
            date_slots: Vec::new(),
            towers: [z, z, z, z, z],
            k_grid: SqlKGridResult::default(),
            mvp_all: Vec::new(),
            mvp_elig: Vec::new(),
            mvp_sweep: ([[0; 6]; 7], [[0.0; 6]; 7]),
            dag: [0; 7],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dds_sim_core::DEFAULT_SEED;

    #[test]
    fn sql_models_satisfy_parity_and_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        assert!((sql_elo_expected(1500.0, 1500.0, 0.0) - 0.5).abs() < 1e-5);
        assert_eq!(sql_actual_case(3, 1), 1.0);
        assert_eq!(sql_actual_case(2, 2), 0.5);
        assert_eq!(sql_actual_case(0, 1), 0.0);

        let (layers, teams, mse) = sql_recursive_cte_layers(&db, 1, 0, 20.0, 100.0, 8);
        assert_eq!(layers.len(), 9);
        assert_eq!(teams.len(), 20);
        assert!(mse > 0.1 && mse < 0.3);
        // Final layer matches end-of-season team Elos (season-long stride, not first 8 matches).
        assert!((layers.last().unwrap()[0] - teams[0].1).abs() < 1e-4);

        let kg = sql_k_grid(&db, 1, 0);
        assert!((kg.grid[kg.best_k][kg.best_h] - kg.min_mse).abs() < 1e-6);
        assert_eq!(kg.parity_cells, 49);
        let mut mutated = kg.ref_grid;
        mutated[0][0] += 0.05;
        assert_eq!(count_k_grid_parity(&kg.grid, &mutated, 1e-4), 48);

        let pass_t = sql_check_towers(&db, 1, 0, false);
        assert!(pass_t.iter().all(|c| c.passed));
        let fail_t = sql_check_towers(&db, 1, 0, true);
        assert!(!fail_t[1].passed);
        assert!(fail_t[1].value_norm < pass_t[1].value_norm);

        // Season parameter genuinely changes MVP scores and view DAG counts.
        let mvp_s0 = sql_mvp_scores(&db, 1, 0, 0.7, 10);
        let mvp_s6 = sql_mvp_scores(&db, 1, 6, 0.7, 10);
        assert!(!mvp_s0.is_empty() && !mvp_s6.is_empty());
        assert!(mvp_s0
            .iter()
            .all(|r| r.rating_norm >= 0.0 && r.win_share > 0.0));
        assert_ne!(mvp_s0[0].score.to_bits(), mvp_s6[0].score.to_bits());

        let mvp_empty = sql_mvp_scores(&db, 99, 5, 0.7, 10);
        assert!(mvp_empty.is_empty());

        let counts = sql_view_dag_counts(&db, 1, 5, 10);
        assert_eq!(counts[0], 49);
        assert_eq!(counts[1], counts[2]);
        assert!(counts[4] >= counts[5]);

        // Date-slot ordering uses real distinct day_index dates and is storage-order-independent.
        let ordered = sql_date_slot_entries(&db, 1, 5);
        assert!(!ordered.is_empty());
        assert!(ordered.iter().all(|&(slot, _)| slot < 10));
        let mut rev_db = db;
        rev_db.matches.reverse();
        assert_eq!(ordered, sql_date_slot_entries(&rev_db, 1, 5));
    }

    #[test]
    fn sql_cte_and_mvp_handle_unknown_teams_and_reversed_attrs() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let (layers, teams, _) = sql_recursive_cte_layers(&db, 1, 0, 20.0, 100.0, 8);
        let mvp_s0 = sql_mvp_scores(&db, 1, 0, 0.7, 10);
        let mvp_s6 = sql_mvp_scores(&db, 1, 6, 0.7, 10);

        // Unknown team IDs are skipped cleanly, AND final end-of-season layer is still pushed!
        let mut bad_db = db.clone();
        bad_db.matches.push(MatchRow {
            id: 999_999,
            country_id: 1,
            league_id: 1,
            season_idx: 0,
            stage: 39,
            day_index: 300,
            match_api_id: 999_999,
            home_team_api_id: 999_991,
            away_team_api_id: teams[0].0,
            home_team_goal: 4,
            away_team_goal: 0,
        });
        let (layers_bad, teams_bad, _) = sql_recursive_cte_layers(&bad_db, 1, 0, 20.0, 100.0, 8);
        assert!((teams_bad[0].1 - teams[0].1).abs() < 1e-6);
        assert_eq!(layers_bad.len(), layers.len());
        assert!((layers_bad.last().unwrap()[0] - teams_bad[0].1).abs() < 1e-4);
        let ref_ok = reference_elo_mse_f64(&db, 1, 0, 20.0, 100.0);
        let ref_bad = reference_elo_mse_f64(&bad_db, 1, 0, 20.0, 100.0);
        assert!((ref_ok - ref_bad).abs() < 1e-6);

        // Reversed player_attributes produces bit-for-bit identical IDs, scores, and ranks.
        bad_db.player_attributes.reverse();
        let mvp_s0_rev = sql_mvp_scores(&bad_db, 1, 0, 0.7, 10);
        assert_eq!(mvp_s0_rev.len(), mvp_s0.len());
        for (a, b) in mvp_s0.iter().zip(&mvp_s0_rev) {
            assert_eq!(a.player_api_id, b.player_api_id);
            assert_eq!(a.score.to_bits(), b.score.to_bits());
            assert_eq!(a.rating_rank, b.rating_rank);
            assert_eq!(a.score_rank, b.score_rank);
        }
        let mvp_s6_rev = sql_mvp_scores(&bad_db, 1, 6, 0.7, 10);
        assert_eq!(mvp_s6_rev.len(), mvp_s6.len());
        for (a, b) in mvp_s6.iter().zip(&mvp_s6_rev) {
            assert_eq!(a.player_api_id, b.player_api_id);
            assert_eq!(a.score.to_bits(), b.score.to_bits());
        }
    }

    #[test]
    fn sql_towers_date_slots_and_sweep_match_reference() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        // Removing one season match breaks Tower 0 (schedule completeness).
        let mut short_db = db.clone();
        let pos = short_db
            .matches
            .iter()
            .position(|m| m.league_id == 1 && m.season_idx == 0)
            .expect("league 1 season 0 match");
        short_db.matches.remove(pos);
        let short_t = sql_check_towers(&short_db, 1, 0, false);
        assert!(!short_t[0].passed);

        // Distinct day_index dates never modulo-wrap stage 1 and stage 11 into slot 0.
        let mut two_day_db = db.clone();
        two_day_db
            .matches
            .retain(|m| m.league_id == 1 && m.season_idx == 5 && m.stage == 1);
        let mut extra = two_day_db.matches[0].clone();
        extra.id = 888_888;
        extra.match_api_id = 888_888;
        extra.stage = 11;
        extra.day_index += 70;
        two_day_db.matches.push(extra);
        let slots = sql_date_slot_entries(&two_day_db, 1, 5);
        let slot0_count = slots.iter().filter(|&&(s, _)| s == 0).count();
        let slot1_count = slots.iter().filter(|&&(s, _)| s == 1).count();
        assert_eq!(slot0_count, two_day_db.matches.len() - 1);
        assert_eq!(slot1_count, 1);

        // Linear O(n) sweep winner matches full sorted score_mvp_inputs().first().
        let (_, sweep_scores) = sql_params_sweep_grid(&db, 1, 5);
        let sorted_ref = sql_mvp_scores(&db, 1, 5, 0.70, 10);
        assert!((sweep_scores[4][1] - sorted_ref[0].score).abs() < 1e-6);

        // Cover empty attributes branch for extract_league_mvp_inputs.
        let mut no_attr = db;
        no_attr.player_attributes.clear();
        assert!(sql_mvp_scores(&no_attr, 1, 5, 0.7, 0).is_empty());
        assert_eq!(sql_params_sweep_grid(&no_attr, 1, 5).1[0][0], 0.5);
    }

    #[test]
    fn sql_check_towers_fail_individually_for_towers_2_3_and_4() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let league_teams: Vec<u32> = db
            .teams
            .iter()
            .filter(|t| t.league_id == 1)
            .map(|t| t.team_api_id)
            .collect();
        // Tower 2 (rating bounds 1100..1900): repeated away wins across all opponents push Elo > 1900.
        let mut runaway = db.clone();
        for k in 0..240u32 {
            let opp = league_teams[1 + (k as usize % (league_teams.len() - 1))];
            runaway.matches.push(MatchRow {
                id: 700_000 + k,
                country_id: 1,
                league_id: 1,
                season_idx: 0,
                stage: 40,
                day_index: 400 + k as u16,
                match_api_id: 700_000 + k,
                home_team_api_id: opp,
                away_team_api_id: league_teams[0],
                home_team_goal: 0,
                away_team_goal: 4,
            });
        }
        assert!(!sql_check_towers(&runaway, 1, 0, false)[2].passed);

        // Tower 3 (rating separation > 20.0): single draw match keeps Elo spread <= 6.0.
        let mut flat = db.clone();
        let mut kept = false;
        flat.matches.retain_mut(|m| {
            if m.league_id == 1 && m.season_idx == 0 {
                if kept {
                    return false;
                }
                kept = true;
                m.home_team_goal = 1;
                m.away_team_goal = 1;
            }
            true
        });
        assert!(!sql_check_towers(&flat, 1, 0, false)[3].passed);

        // Tower 4 (calibration mse < 0.25): all-away-wins defeats home-advantage model.
        let mut upsets = db;
        for m in &mut upsets.matches {
            if m.league_id == 1 && m.season_idx == 0 {
                m.home_team_goal = 0;
                m.away_team_goal = 3;
            }
        }
        assert!(!sql_check_towers(&upsets, 1, 0, false)[4].passed);
    }
}
