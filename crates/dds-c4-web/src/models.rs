//! Deterministic Elo & MVP analytical models over `SoccerDb` for Course 4 WebGL2 scenes.

use dds_sim_core::SoccerDb;

/// Default Elo constants matching `databricks-data-science/src/dbx_ds/elo.py`.
pub const ELO_BASE: f32 = 1500.0;
pub const ELO_K_DEFAULT: f32 = 20.0;
pub const ELO_HOME_ADV_DEFAULT: f32 = 100.0;

/// Shared minimum rank gap (`rating_rank - score_rank`) for the undervalued shortlist.
pub const UNDERRATED_MIN_GAP: i32 = 3;

/// Shared maximum composite `score_rank` cutoff for the undervalued shortlist.
pub const SHORTLIST_MAX_SCORE_RANK: u16 = 24;

/// True when a player meets both undervalued-shortlist thresholds (`gap >= 3 && score_rank <= 24`).
#[must_use]
pub const fn is_underrated_shortlist(v: &PlayerValue) -> bool {
    let gap = (v.rating_rank as i32) - (v.score_rank as i32);
    gap >= UNDERRATED_MIN_GAP && v.score_rank <= SHORTLIST_MAX_SCORE_RANK
}

/// Expected home win score under logistic Elo formula (`10^x == exp(x * ln 10)`).
#[must_use]
pub fn elo_expected(home_r: f32, away_r: f32, home_adv: f32) -> f32 {
    let diff = (away_r - (home_r + home_adv)) * (std::f32::consts::LN_10 / 400.0);
    1.0 / (1.0 + diff.exp())
}

/// Compact deterministic insertion sort (avoids `driftsort` WASM monomorphization bloat).
pub fn sort_small_by<T>(slice: &mut [T], mut cmp: impl FnMut(&T, &T) -> std::cmp::Ordering) {
    for i in 1..slice.len() {
        let mut j = i;
        while j > 0 && cmp(&slice[j], &slice[j - 1]) == std::cmp::Ordering::Less {
            slice.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// Actual match score from home perspective (1.0 win, 0.5 draw, 0.0 loss).
#[must_use]
pub fn actual_home_score(hg: u8, ag: u8) -> f32 {
    match hg.cmp(&ag) {
        std::cmp::Ordering::Greater => 1.0,
        std::cmp::Ordering::Equal => 0.5,
        std::cmp::Ordering::Less => 0.0,
    }
}

/// Per-team Elo snapshot + league standings for a season.
#[derive(Clone, Debug)]
pub struct TeamSeasonState {
    pub team_api_id: u32,
    pub elo: f32,
    pub points: u16,
    pub played: u16,
    pub goal_diff: i16,
    pub history: Vec<(f32, u16, u16)>,
}

/// Replay a league-season of matches computing exact step-by-step Elo & points.
#[must_use]
pub fn replay_season_elo(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    k_factor: f32,
    home_adv: f32,
) -> (Vec<TeamSeasonState>, f32) {
    let clamped = season_idx.min(7);
    let mut states: Vec<TeamSeasonState> = db
        .teams
        .iter()
        .filter(|t| t.league_id == league_id)
        .map(|t| TeamSeasonState {
            team_api_id: t.team_api_id,
            elo: ELO_BASE,
            points: 0,
            played: 0,
            goal_diff: 0,
            history: vec![(ELO_BASE, 0, 0)],
        })
        .collect();

    let mut sq_err = 0.0_f32;
    let mut n_matches = 0u32;

    for m in &db.matches {
        if m.league_id != league_id || m.season_idx != clamped {
            continue;
        }
        let (Some(hi), Some(ai)) = (
            states
                .iter()
                .position(|s| s.team_api_id == m.home_team_api_id),
            states
                .iter()
                .position(|s| s.team_api_id == m.away_team_api_id),
        ) else {
            continue;
        };
        let exp = elo_expected(states[hi].elo, states[ai].elo, home_adv);
        let act = actual_home_score(m.home_team_goal, m.away_team_goal);
        let err = act - exp;
        sq_err += err * err;
        n_matches += 1;
        let delta = k_factor * err;
        let (hp, ap) = match m.home_team_goal.cmp(&m.away_team_goal) {
            std::cmp::Ordering::Greater => (3u16, 0u16),
            std::cmp::Ordering::Less => (0u16, 3u16),
            std::cmp::Ordering::Equal => (1u16, 1u16),
        };
        let gd = i16::from(m.home_team_goal) - i16::from(m.away_team_goal);
        states[hi].elo += delta;
        states[hi].points += hp;
        states[hi].played += 1;
        states[hi].goal_diff += gd;
        let h_snap = (states[hi].elo, states[hi].points, states[hi].played);
        states[hi].history.push(h_snap);

        states[ai].elo -= delta;
        states[ai].points += ap;
        states[ai].played += 1;
        states[ai].goal_diff -= gd;
        let a_snap = (states[ai].elo, states[ai].points, states[ai].played);
        states[ai].history.push(a_snap);
    }

    let mse = sq_err / (n_matches.max(1) as f32);
    (states, mse)
}

/// Grid of `(k, home_adv) -> mse` for `c4-k-error-surface`.
pub const K_GRID: [f32; 7] = [5.0, 10.0, 15.0, 20.0, 30.0, 40.0, 60.0];
pub const HA_GRID: [f32; 7] = [0.0, 40.0, 80.0, 100.0, 130.0, 160.0, 200.0];

/// Compute 7×7 Elo MSE error surface + `(best_k_idx, best_ha_idx, min_mse)`.
#[must_use]
pub fn compute_k_ha_surface(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
) -> ([[f32; 7]; 7], usize, usize, f32) {
    let mut grid = [[0.0_f32; 7]; 7];
    let mut best_k = 0usize;
    let mut best_h = 0usize;
    let mut best_err = f32::MAX;
    for (ki, &k) in K_GRID.iter().enumerate() {
        for (hi, &ha) in HA_GRID.iter().enumerate() {
            let (_s, mse) = replay_season_elo(db, league_id, season_idx, k, ha);
            grid[ki][hi] = mse;
            if mse < best_err {
                best_err = mse;
                best_k = ki;
                best_h = hi;
            }
        }
    }
    (grid, best_k, best_h, best_err)
}

/// Player value record for MVP scoring & undervalued shortlist scenes.
#[derive(Clone, Debug)]
pub struct PlayerValue {
    pub player_api_id: u32,
    pub quality_z: f32,
    pub impact_z: f32,
    pub appearances: u8,
    pub rating_rank: u16,
    pub score: f32,
    pub score_rank: u16,
}

/// Deterministic synthetic appearance proxy for `season_idx` (since `SoccerDb`'s 7-table schema
/// has no per-match lineup table). Combines each club's actual `played` matches in `season_idx`
/// with the player's latest `stamina` snapshot (`overall_rating` fallback when `stamina` is null)
/// so eligibility varies genuinely across seasons rather than using a static ID modulo.
fn synthetic_season_appearances(a: &dds_sim_core::PlayerAttributesRow, team_played: u16) -> u8 {
    if team_played == 0 {
        return 0;
    }
    let max_apps = u32::from(team_played.min(38));
    let stamina = u32::from(a.stamina.unwrap_or(a.overall_rating));
    let scaled = (max_apps * (25 + (stamina.saturating_sub(40) * 75) / 56)) / 100;
    let floor = max_apps.min(5);
    scaled.clamp(floor, max_apps) as u8
}

fn collect_season_raw_players(
    db: &SoccerDb,
    team_states: &[TeamSeasonState],
    season_idx: u8,
    min_appearances: u8,
) -> Vec<(u32, f32, f32, u8)> {
    let mut raw = Vec::new();
    for p in &db.players {
        let Some(st) = team_states.iter().find(|t| t.team_api_id == p.team_api_id) else {
            continue;
        };
        let Some(a) = latest_player_attr_for_season(db, p.player_api_id, season_idx) else {
            continue;
        };
        let apps = synthetic_season_appearances(a, st.played);
        if apps < min_appearances {
            continue;
        }
        let q = f32::from(a.overall_rating);
        let imp = f32::from(a.finishing) * 0.45
            + f32::from(a.dribbling) * 0.35
            + (st.elo - ELO_BASE) * 0.12;
        raw.push((p.player_api_id, q, imp, apps));
    }
    raw
}

fn score_season_players_with_states(
    db: &SoccerDb,
    team_states: &[TeamSeasonState],
    season_idx: u8,
    w_quality: f32,
    min_appearances: u8,
) -> Vec<PlayerValue> {
    let raw = collect_season_raw_players(db, team_states, season_idx, min_appearances);
    if raw.is_empty() {
        return Vec::new();
    }

    let n = raw.len() as f32;
    let mean_q = raw.iter().map(|r| r.1).sum::<f32>() / n;
    let mean_i = raw.iter().map(|r| r.2).sum::<f32>() / n;
    let std_q = (raw
        .iter()
        .map(|r| {
            let d = r.1 - mean_q;
            d * d
        })
        .sum::<f32>()
        / n)
        .sqrt()
        .max(0.01);
    let std_i = (raw
        .iter()
        .map(|r| {
            let d = r.2 - mean_i;
            d * d
        })
        .sum::<f32>()
        / n)
        .sqrt()
        .max(0.01);

    let w_imp = 1.0 - w_quality;
    let mut vals: Vec<PlayerValue> = raw
        .iter()
        .map(|&(pid, q, imp, apps)| {
            let qz = (q - mean_q) / std_q;
            let iz = (imp - mean_i) / std_i;
            PlayerValue {
                player_api_id: pid,
                quality_z: qz,
                impact_z: iz,
                appearances: apps,
                rating_rank: 0,
                score: w_quality * qz + w_imp * iz,
                score_rank: 0,
            }
        })
        .collect();

    // Assign rating_rank (1 = highest quality_z)
    sort_small_by(&mut vals, |a, b| {
        b.quality_z
            .total_cmp(&a.quality_z)
            .then_with(|| a.player_api_id.cmp(&b.player_api_id))
    });
    for (idx, v) in vals.iter_mut().enumerate() {
        v.rating_rank = (idx + 1) as u16;
    }

    // Assign score_rank (1 = highest score)
    sort_small_by(&mut vals, |a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.player_api_id.cmp(&b.player_api_id))
    });
    for (idx, v) in vals.iter_mut().enumerate() {
        v.score_rank = (idx + 1) as u16;
    }

    vals
}

/// Compute standardized `quality_z`, `impact_z`, composite score, and ranks for players in
/// `(league_id, season_idx)` using the unified MVP scoring model (`overall_rating` quality +
/// `0.45*finishing + 0.35*dribbling + 0.12*(team_elo - 1500)` impact) and synthetic per-season
/// appearance proxy.
#[must_use]
pub fn compute_player_values(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    w_quality: f32,
    min_appearances: u8,
    k_factor: f32,
    home_adv: f32,
) -> Vec<PlayerValue> {
    let (states, _) = replay_season_elo(db, league_id, season_idx, k_factor, home_adv);
    score_season_players_with_states(db, &states, season_idx.min(7), w_quality, min_appearances)
}

fn latest_player_attr_for_season(
    db: &SoccerDb,
    player_api_id: u32,
    season_idx: u8,
) -> Option<&dds_sim_core::PlayerAttributesRow> {
    db.player_attributes
        .iter()
        .filter(|a| a.player_api_id == player_api_id && a.season_idx <= season_idx)
        .max_by_key(|a| a.season_idx)
}

/// Compute per-season Top-6 MVP rankings across all 8 seasons using the exact same unified MVP
/// scoring function (`compute_player_values`) so season lollipops agree 100% with all other MVP
/// scenes on the active season.
#[must_use]
pub fn compute_season_mvp_history(
    db: &SoccerDb,
    league_id: u16,
    w_quality: f32,
    min_appearances: u8,
    k_factor: f32,
    home_adv: f32,
) -> [Vec<(u32, f32)>; 8] {
    std::array::from_fn(|s| {
        let vals = compute_player_values(
            db,
            league_id,
            s as u8,
            w_quality,
            min_appearances,
            k_factor,
            home_adv,
        );
        vals.into_iter()
            .take(6)
            .map(|v| (v.player_api_id, v.score))
            .collect()
    })
}

/// Stage row volumes across the 5-stage Course 4 pipeline (`c4-pipeline-flow`):
/// `[total_matches, league_matches, league_attr_snapshots, qualifying_players, undervalued_shortlist]`.
/// Stages 3–4 (`qualifying_players`, `undervalued_shortlist`) use the synthetic per-season
/// appearance proxy; monotonic non-increasing stage narrowing (`v[0] >= v[1] >= v[2] >= v[3] >= v[4]`)
/// is verified over the seeded `SoccerDb` datasets (`seeds 1208..=1210`) rather than claimed as a
/// structural invariant for arbitrary external tables.
#[must_use]
pub fn pipeline_stage_volumes(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    w_quality: f32,
    min_appearances: u8,
    k_factor: f32,
    home_adv: f32,
) -> [u32; 5] {
    let total_matches = db.matches.len() as u32;
    let league_matches = db
        .matches
        .iter()
        .filter(|m| m.league_id == league_id)
        .count() as u32;
    let league_teams: Vec<u32> = db
        .teams
        .iter()
        .filter(|t| t.league_id == league_id)
        .map(|t| t.team_api_id)
        .collect();
    let league_player_ids: Vec<u32> = db
        .players
        .iter()
        .filter(|p| league_teams.contains(&p.team_api_id))
        .map(|p| p.player_api_id)
        .collect();
    let attr_snapshots = db
        .player_attributes
        .iter()
        .filter(|a| league_player_ids.contains(&a.player_api_id))
        .count() as u32;
    let players = compute_player_values(
        db,
        league_id,
        season_idx,
        w_quality,
        min_appearances,
        k_factor,
        home_adv,
    );
    let shortlist = players
        .iter()
        .filter(|v| is_underrated_shortlist(v))
        .count() as u32;
    [
        total_matches,
        league_matches,
        attr_snapshots,
        players.len() as u32,
        shortlist,
    ]
}

/// Precomputed `(w_quality, min_appearances)` winner plateau grid (`c4-weight-sweep-surface`).
#[must_use]
pub fn compute_weight_sweep_grid(
    db: &SoccerDb,
    league_id: u16,
    season_idx: u8,
    k_factor: f32,
    home_adv: f32,
) -> ([[usize; 6]; 7], [[f32; 6]; 7]) {
    const WEIGHTS: [f32; 7] = [0.30, 0.40, 0.50, 0.60, 0.70, 0.80, 0.90];
    const MINS: [u8; 6] = [10, 14, 18, 22, 26, 30];
    let (states, _) = replay_season_elo(db, league_id, season_idx, k_factor, home_adv);
    let mut winners: Vec<u32> = Vec::new();
    let mut cell_win = [[0usize; 6]; 7];
    let mut cell_score = [[0.0_f32; 6]; 7];
    for (wi, &w) in WEIGHTS.iter().enumerate() {
        for (mi, &ma) in MINS.iter().enumerate() {
            let vals = score_season_players_with_states(db, &states, season_idx.min(7), w, ma);
            let (pid, sc) = vals
                .first()
                .map_or((0, 0.0), |v| (v.player_api_id, v.score));
            let cidx = winners.iter().position(|&id| id == pid).unwrap_or_else(|| {
                winners.push(pid);
                winners.len() - 1
            });
            cell_win[wi][mi] = cidx;
            cell_score[wi][mi] = sc;
        }
    }
    (cell_win, cell_score)
}

/// Non-time parameter key controlling `C4QueryCache` invalidation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct C4CacheKey {
    pub preset_idx: u8,
    pub seed: u64,
    pub league_id: u16,
    pub season_idx: u8,
    pub k_bits: u32,
    pub ha_bits: u32,
    pub wq_bits: u32,
    pub min_appearances: u8,
}

/// Per-parameter cached `SoccerDb` query outputs so 60 fps animation frames never rescan tables.
#[derive(Clone, Debug, Default)]
pub struct C4QueryCache {
    pub key: Option<C4CacheKey>,
    pub rebuilds: u32,
    pub elo: (Vec<TeamSeasonState>, f32),
    pub k_surface: ([[f32; 7]; 7], usize, usize, f32),
    pub players: Vec<PlayerValue>,
    pub season_mvps: [Vec<(u32, f32)>; 8],
    pub weight_sweep: ([[usize; 6]; 7], [[f32; 6]; 7]),
    pub pipeline: [u32; 5],
    pub sample_goals: (u8, u8),
}

/// Sample a decisive match from `(league_id, season_idx)`. Falls back strictly within the
/// selected league (any match in the season -> decisive match in another season of the same league
/// -> any match in the same league -> synthetic `(2, 1)`), never borrowing from another league.
#[must_use]
pub fn sample_decisive_match_goals(db: &SoccerDb, league_id: u16, season_idx: u8) -> (u8, u8) {
    let clamped = season_idx.min(7);
    let picked = db
        .matches
        .iter()
        .find(|m| {
            m.league_id == league_id
                && m.season_idx == clamped
                && m.home_team_goal != m.away_team_goal
        })
        .or_else(|| {
            db.matches
                .iter()
                .find(|m| m.league_id == league_id && m.season_idx == clamped)
        })
        .or_else(|| {
            db.matches
                .iter()
                .find(|m| m.league_id == league_id && m.home_team_goal != m.away_team_goal)
        })
        .or_else(|| db.matches.iter().find(|m| m.league_id == league_id));
    picked.map_or((2, 1), |m| (m.home_team_goal, m.away_team_goal))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dds_sim_core::{DEFAULT_SEED, LEAGUE_SPECS};

    #[test]
    fn elo_and_mvp_models_satisfy_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        assert!((elo_expected(1500.0, 1500.0, 0.0) - 0.5).abs() < 1e-5);
        assert_eq!(actual_home_score(2, 1), 1.0);
        assert_eq!(actual_home_score(1, 1), 0.5);
        assert_eq!(actual_home_score(0, 2), 0.0);

        let (states, mse) = replay_season_elo(&db, 1, 0, ELO_K_DEFAULT, ELO_HOME_ADV_DEFAULT);
        assert_eq!(states.len(), 20);
        assert!(mse > 0.1 && mse < 0.3);
        let elo_sum: f32 = states.iter().map(|s| s.elo).sum();
        assert!((elo_sum - 20.0 * ELO_BASE).abs() < 1e-2);

        let (grid, bk, bh, best_err) = compute_k_ha_surface(&db, 1, 0);
        assert!((grid[bk][bh] - best_err).abs() < 1e-6);

        let players =
            compute_player_values(&db, 1, 5, 0.7, 12, ELO_K_DEFAULT, ELO_HOME_ADV_DEFAULT);
        assert!(!players.is_empty());
        assert_eq!(players[0].score_rank, 1);

        let empty = compute_player_values(&db, 99, 5, 0.7, 10, ELO_K_DEFAULT, ELO_HOME_ADV_DEFAULT);
        assert!(empty.is_empty());

        // Verify unknown team IDs in matches are skipped instead of corrupting team 0.
        let mut bad_db = db.clone();
        bad_db.matches.push(dds_sim_core::MatchRow {
            id: 999_999,
            country_id: 1,
            league_id: 1,
            season_idx: 0,
            stage: 39,
            day_index: 300,
            match_api_id: 999_999,
            home_team_api_id: 999_991,
            away_team_api_id: states[0].team_api_id,
            home_team_goal: 5,
            away_team_goal: 0,
        });
        let (states_bad, _) = replay_season_elo(&bad_db, 1, 0, ELO_K_DEFAULT, ELO_HOME_ADV_DEFAULT);
        assert!((states_bad[0].elo - states[0].elo).abs() < 1e-6);
        assert_eq!(states_bad[0].points, states[0].points);

        // Verify per-season MVP history uses the EXACT same scoring model as compute_player_values.
        let hist_a =
            compute_season_mvp_history(&db, 1, 0.7, 12, ELO_K_DEFAULT, ELO_HOME_ADV_DEFAULT);
        let hist_b =
            compute_season_mvp_history(&db, 1, 0.25, 12, ELO_K_DEFAULT, ELO_HOME_ADV_DEFAULT);
        assert!(hist_a.iter().all(|s| s.len() == 6));
        assert_eq!(hist_a[5][0].0, players[0].player_api_id);
        assert!((hist_a[5][0].1 - players[0].score).abs() < 1e-6);
        assert_ne!(hist_a[0][0], hist_a[6][0]);
        assert_ne!(hist_a[5], hist_b[5]);
        let hist_empty =
            compute_season_mvp_history(&db, 99, 0.7, 12, ELO_K_DEFAULT, ELO_HOME_ADV_DEFAULT);
        assert!(hist_empty.iter().all(Vec::is_empty));
        let mut attrless_db = db;
        attrless_db.player_attributes.clear();
        let hist_no_attr = compute_season_mvp_history(
            &attrless_db,
            1,
            0.7,
            12,
            ELO_K_DEFAULT,
            ELO_HOME_ADV_DEFAULT,
        );
        assert!(hist_no_attr.iter().all(Vec::is_empty));
    }

    fn assert_pipeline_monotonic(db: &SoccerDb, league_id: u16, season_idx: u8, w_q: f32, ma: u8) {
        let v = pipeline_stage_volumes(
            db,
            league_id,
            season_idx,
            w_q,
            ma,
            ELO_K_DEFAULT,
            ELO_HOME_ADV_DEFAULT,
        );
        assert!(
            v.windows(2).all(|w| w[0] >= w[1]),
            "league={league_id} s={season_idx} min_app={ma} non-monotonic pipeline: {v:?}"
        );
    }

    #[test]
    fn pipeline_volumes_are_monotonic_across_leagues_and_params() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let vols = pipeline_stage_volumes(&db, 1, 5, 0.7, 12, ELO_K_DEFAULT, ELO_HOME_ADV_DEFAULT);
        assert!(
            vols.windows(2).all(|w| w[0] > w[1]) && vols[4] > 0,
            "default pipeline must strictly narrow across all 5 stages: {vols:?}"
        );
        for spec in &LEAGUE_SPECS {
            for ma in 5u8..=34u8 {
                assert_pipeline_monotonic(&db, spec.id, 5, 0.7, ma);
            }
        }
    }

    #[test]
    fn pipeline_volumes_are_monotonic_across_alt_seeds() {
        for seed in [1209u64, 1210] {
            let alt_db = SoccerDb::generate(seed);
            for (league_id, season_idx) in [(1u16, 0u8), (5, 3), (10, 7)] {
                assert_pipeline_monotonic(&alt_db, league_id, season_idx, 0.6, 10);
            }
        }
    }

    #[test]
    fn sample_decisive_match_goals_never_borrows_other_leagues() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let mut draw_only_season = db.clone();
        for m in &mut draw_only_season.matches {
            if m.league_id == 1 && m.season_idx == 2 {
                m.home_team_goal = 1;
                m.away_team_goal = 1;
            }
        }
        assert_eq!(sample_decisive_match_goals(&draw_only_season, 1, 2), (1, 1));
        let mut missing_season = db.clone();
        missing_season
            .matches
            .retain(|m| !(m.league_id == 1 && m.season_idx == 2));
        let (hg, ag) = sample_decisive_match_goals(&missing_season, 1, 2);
        assert_ne!(hg, ag);
        let mut draw_only_league = db.clone();
        for m in &mut draw_only_league.matches {
            if m.league_id == 1 {
                m.home_team_goal = 0;
                m.away_team_goal = 0;
            }
        }
        assert_eq!(sample_decisive_match_goals(&draw_only_league, 1, 0), (0, 0));
        assert_eq!(sample_decisive_match_goals(&db, 99, 0), (2, 1));
    }

    #[test]
    fn zero_played_season_returns_zero_appearances_and_no_qualifiers() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let sample_attr = &db.player_attributes[0];
        assert_eq!(synthetic_season_appearances(sample_attr, 0), 0);
        for played in 1u16..=4 {
            let apps = synthetic_season_appearances(sample_attr, played);
            assert!(
                apps >= 1 && u16::from(apps) <= played,
                "played={played} produced invalid apps={apps}"
            );
        }
        let mut no_matches_db = db;
        no_matches_db
            .matches
            .retain(|m| !(m.league_id == 1 && m.season_idx == 5));
        let vals = compute_player_values(
            &no_matches_db,
            1,
            5,
            0.7,
            5,
            ELO_K_DEFAULT,
            ELO_HOME_ADV_DEFAULT,
        );
        assert!(vals.is_empty());
    }
}

#[cfg(test)]
mod underrated_shortlist_edges {
    use super::*;

    fn player(rating_rank: u16, score_rank: u16) -> PlayerValue {
        PlayerValue {
            player_api_id: 1,
            quality_z: 0.0,
            impact_z: 0.0,
            appearances: 10,
            rating_rank,
            score: 0.0,
            score_rank,
        }
    }

    #[test]
    fn gap_at_three_is_true_and_gap_two_or_reversed_is_false() {
        assert!(is_underrated_shortlist(&player(10, 7)));
        assert!(!is_underrated_shortlist(&player(9, 7)));
        assert!(!is_underrated_shortlist(&player(7, 10)));
    }

    #[test]
    fn score_rank_at_cap_24_is_true_and_25_or_30_is_false() {
        assert!(is_underrated_shortlist(&player(27, 24)));
        assert!(!is_underrated_shortlist(&player(28, 25)));
        assert!(!is_underrated_shortlist(&player(40, 30)));
    }
}
