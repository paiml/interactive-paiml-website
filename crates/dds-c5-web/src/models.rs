//! Deterministic SQL-parity Elo, CTE layer, check tower, and MVP view models over `SoccerDb`.

use dds_sim_core::SoccerDb;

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

/// Recursive CTE unroll: returns `(layers, final_team_elos, mse)` where each layer is ratings of first 8 teams.
#[must_use]
pub fn sql_recursive_cte_layers(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    k_factor: f32,
    home_adv: f32,
    max_layers: usize,
) -> (Vec<[f32; 8]>, Vec<(u32, f32)>, f32) {
    let clamped = season_idx.min(7);
    let mut teams: Vec<(u32, f32)> = db
        .teams
        .iter()
        .filter(|t| t.league_id == league_id)
        .map(|t| (t.team_api_id, ELO_BASE))
        .collect();
    let mut layers: Vec<[f32; 8]> = Vec::with_capacity(max_layers + 1);
    layers.push([ELO_BASE; 8]);

    let mut sq_err = 0.0_f32;
    let mut cnt = 0u32;

    for m in &db.matches {
        if m.league_id != league_id || m.season_idx != clamped {
            continue;
        }
        let hi = teams
            .iter()
            .position(|t| t.0 == m.home_team_api_id)
            .unwrap_or(0);
        let ai = teams
            .iter()
            .position(|t| t.0 == m.away_team_api_id)
            .unwrap_or(0);
        let exp = sql_elo_expected(teams[hi].1, teams[ai].1, home_adv);
        let act = sql_actual_case(m.home_team_goal, m.away_team_goal);
        let err = act - exp;
        sq_err += err * err;
        cnt += 1;
        let delta = k_factor * err;
        teams[hi].1 += delta;
        teams[ai].1 -= delta;

        if layers.len() <= max_layers && (cnt.is_multiple_of(10) || cnt <= max_layers as u32) {
            layers.push(std::array::from_fn(|i| {
                teams.get(i).map_or(ELO_BASE, |t| t.1)
            }));
        }
    }
    let mse = sq_err / (cnt.max(1) as f32);
    (layers, teams, mse)
}

/// SQL `elo_params` 7×7 grid MSE + `(best_k_idx, best_ha_idx, min_mse)`.
#[must_use]
pub fn sql_k_grid(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
) -> ([[f32; 7]; 7], usize, usize, f32) {
    let mut grid = [[0.0_f32; 7]; 7];
    let mut bk = 0usize;
    let mut bh = 0usize;
    let mut best = f32::MAX;
    for (ki, &k) in K_GRID.iter().enumerate() {
        for (hi, &ha) in HA_GRID.iter().enumerate() {
            let (_, _, mse) = sql_recursive_cte_layers(db, league_id, season_idx, k, ha, 1);
            grid[ki][hi] = mse;
            if mse < best {
                best = mse;
                bk = ki;
                bh = hi;
            }
        }
    }
    (grid, bk, bh, best)
}

/// Five SQL check query tower results matching `sql/demo_elo.sql` 1.2.5.
#[derive(Clone, Copy, Debug)]
pub struct CheckTower {
    pub value_norm: f32,
    pub passed: bool,
}

#[must_use]
pub fn sql_check_towers(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    inject_fail: bool,
) -> [CheckTower; 5] {
    let (_, teams, mse) = sql_recursive_cte_layers(db, league_id, season_idx, 20.0, 100.0, 1);
    let n = teams.len().max(1) as f32;
    let avg_elo = teams.iter().map(|t| t.1).sum::<f32>() / n;
    let zero_sum_ok = (avg_elo - ELO_BASE).abs() < 0.01;
    let bounds_ok = teams.iter().all(|t| t.1 > 1100.0 && t.1 < 1900.0);
    [
        CheckTower {
            value_norm: 0.92,
            passed: !teams.is_empty(),
        },
        CheckTower {
            value_norm: 0.86,
            passed: zero_sum_ok,
        },
        CheckTower {
            value_norm: if inject_fail { 0.42 } else { 0.88 },
            passed: !inject_fail,
        },
        CheckTower {
            value_norm: 0.78,
            passed: bounds_ok,
        },
        CheckTower {
            value_norm: (1.0 - mse).clamp(0.4, 0.96),
            passed: mse < 0.30,
        },
    ]
}

/// SQL `mvp_scores` view row joined with team current Elo.
#[derive(Clone, Debug)]
pub struct SqlMvpRow {
    pub player_api_id: u32,
    pub rating_norm: f32,
    pub win_share: f32,
    pub starts: u8,
    pub team_elo: f32,
    pub score: f32,
    pub rating_rank: u16,
    pub score_rank: u16,
}

#[must_use]
pub fn sql_mvp_scores(
    db: &SoccerDb,
    league_id: u16,
    w_rating: f32,
    min_starts: u8,
) -> Vec<SqlMvpRow> {
    let (_, team_elos, _) = sql_recursive_cte_layers(db, league_id, 5, 20.0, 100.0, 1);
    let mut rows: Vec<SqlMvpRow> = Vec::new();
    for p in &db.players {
        let Some(&(_, telo)) = team_elos.iter().find(|t| t.0 == p.team_api_id) else {
            continue;
        };
        let mut r_sum = 0.0_f32;
        let mut r_cnt = 0u32;
        let mut skill_sum = 0.0_f32;
        for a in db
            .player_attributes
            .iter()
            .filter(|a| a.player_api_id == p.player_api_id)
        {
            r_sum += f32::from(a.overall_rating);
            skill_sum += f32::from(a.finishing) * 0.55 + f32::from(a.dribbling) * 0.45;
            r_cnt += 1;
        }
        let starts = (4 + (p.player_api_id % 32)) as u8;
        if min_starts > 0 && starts < min_starts {
            continue;
        }
        let cf = r_cnt.max(1) as f32;
        let rating_norm = ((r_sum / cf) - 60.0) / 30.0;
        let role_shift = ((p.player_api_id % 9) as f32 - 4.0) * 0.14;
        let win_share = (((telo - 1350.0) / 300.0) * 0.55
            + ((skill_sum / cf) - 55.0) / 45.0 * 0.45
            + role_shift)
            .clamp(0.05, 1.35);
        let score = w_rating * rating_norm + (1.0 - w_rating) * win_share;
        rows.push(SqlMvpRow {
            player_api_id: p.player_api_id,
            rating_norm,
            win_share,
            starts,
            team_elo: telo,
            score,
            rating_rank: 0,
            score_rank: 0,
        });
    }

    sort_small_by(&mut rows, |a, b| b.rating_norm.total_cmp(&a.rating_norm));
    for (i, r) in rows.iter_mut().enumerate() {
        r.rating_rank = (i + 1) as u16;
    }

    sort_small_by(&mut rows, |a, b| b.score.total_cmp(&a.score));
    for (i, r) in rows.iter_mut().enumerate() {
        r.score_rank = (i + 1) as u16;
    }
    rows
}

/// Measured row counts for the 7 views in `sql/c5_views.sql` (`c5-view-dag`).
#[must_use]
pub fn sql_view_dag_counts(db: &SoccerDb, league_id: u16) -> [u32; 7] {
    let lm = db
        .matches
        .iter()
        .filter(|m| m.league_id == league_id)
        .count() as u32;
    let teams = db.teams.iter().filter(|t| t.league_id == league_id).count() as u32;
    let all_mvp = sql_mvp_scores(db, league_id, 0.7, 0).len() as u32;
    let elig_mvp = sql_mvp_scores(db, league_id, 0.7, 10).len() as u32;
    // elo_params(49), elo_sides(2*lm), elo_rec(2*lm), team_elo(teams), mvp_inputs(all_mvp), mvp_scores(elig_mvp), shortlist(6)
    [49, lm * 2, lm * 2, teams, all_mvp, elig_mvp, 6]
}

/// Precomputed SQL `params` CTE sensitivity surface (`c5-sql-params-sweep`).
#[must_use]
pub fn sql_params_sweep_grid(db: &SoccerDb, league_id: u16) -> ([[usize; 6]; 7], [[f32; 6]; 7]) {
    const WEIGHTS: [f32; 7] = [0.30, 0.40, 0.50, 0.60, 0.70, 0.80, 0.90];
    const STARTS: [u8; 6] = [6, 10, 14, 18, 22, 26];
    let mut winners: Vec<u32> = Vec::new();
    let mut cell_w = [[0usize; 6]; 7];
    let mut cell_s = [[0.0_f32; 6]; 7];
    for (wi, &w) in WEIGHTS.iter().enumerate() {
        for (si, &ms) in STARTS.iter().enumerate() {
            let rows = sql_mvp_scores(db, league_id, w, ms);
            let (pid, sc) = rows
                .first()
                .map_or((0, 0.5), |r| (r.player_api_id, r.score));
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

/// First 64 matchday stage indices for a league-season (`c5-order-date-slots`).
#[must_use]
pub fn sql_date_slot_stages(db: &SoccerDb, league_id: u16, season_idx: u8) -> Vec<u8> {
    db.matches
        .iter()
        .filter(|m| m.league_id == league_id && m.season_idx == season_idx)
        .take(64)
        .map(|m| m.stage)
        .collect()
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
    pub date_stages: Vec<u8>,
    pub towers: [CheckTower; 5],
    pub k_grid: ([[f32; 7]; 7], usize, usize, f32),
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
            date_stages: Vec::new(),
            towers: [z, z, z, z, z],
            k_grid: ([[0.0; 7]; 7], 0, 0, 0.0),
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
        assert!(layers.len() >= 8);
        assert_eq!(teams.len(), 20);
        assert!(mse > 0.1 && mse < 0.3);

        let (grid, bk, bh, best) = sql_k_grid(&db, 1, 0);
        assert!((grid[bk][bh] - best).abs() < 1e-6);

        let pass_t = sql_check_towers(&db, 1, 0, false);
        assert!(pass_t.iter().all(|c| c.passed));
        let fail_t = sql_check_towers(&db, 1, 0, true);
        assert!(!fail_t[2].passed);

        let mvp_all = sql_mvp_scores(&db, 1, 0.7, 0);
        let mvp_cut = sql_mvp_scores(&db, 1, 0.7, 10);
        assert!(mvp_all.len() >= mvp_cut.len());
        assert!(!mvp_cut.is_empty());

        let counts = sql_view_dag_counts(&db, 1);
        assert_eq!(counts[0], 49);
        assert_eq!(counts[6], 6);
    }
}
