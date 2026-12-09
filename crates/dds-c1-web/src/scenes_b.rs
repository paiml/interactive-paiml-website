//! Course 1 WebGL2 scene builders (Part B: Sims 7–11).
//!
//! 7. `c1-join-particles` (2.2.3)
//! 8. `c1-fanout-check` (2.2.5)
//! 9. `c1-group-bars` (2.3.2)
//! 10. `c1-season-team-terrain` (2.3.4)
//! 11. `c1-points-race` (3.1.4)

use dds_sim_core::queries::{
    FanoutStats, JoinOutcome, TeamGoalTotal, TeamPoints, TeamSeasonMatrix,
};
use dds_sim_core::SplitMix64;

use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_ring, push_sphere_lit, push_studio_grid,
    push_terrain_quad,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, CORAL, ELEV, EMERALD,
    TEXT_PRIMARY,
};
use crate::scenes_a::SceneParams;

/// 7. `c1-join-particles` (C1 2.2.3): Inner join `Match.home_team_api_id` = `Team.team_api_id`.
pub fn build_join_particles(
    outcome: &JoinOutcome,
    league_team_count: usize,
    p: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, -0.02, 4.6, 3.6, 0.6);
    let total_teams = league_team_count.max(1);
    let kept_n = (outcome.right_rows as usize).min(total_teams);

    let phase = ((p.time_sec + 1.4) % 7.0) / 7.0;
    let attract = smoothstep(0.08, 0.56, phase);
    let fuse = smoothstep(0.50, 0.78, phase);

    // Right rail: Team key anchor monoliths (Sky-Blue).
    for ti in 0..kept_n {
        let z = -2.6 + 5.2 * (ti as f32) / ((total_teams.saturating_sub(1)).max(1) as f32);
        let pos = Vec3::new(2.55, 0.55, z);
        push_sphere_lit(batch, pos, 0.14, 8, 12, BLUE, 1.0);
        push_bar_lit(batch, 2.55, z, 0.16, 0.16, 0.0, 0.42, BLUE);
    }

    // Center join fusion rail (Emerald).
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.05, 0.0),
        Vec3::new(0.32, 0.05, 2.95),
        EMERALD,
        0.75,
        0.9,
    );

    // Left match stream particles attracting, fusing, or dropping out in Coral.
    let mut rng = SplitMix64::new(1208);
    let n_particles = 280usize;
    for i in 0..n_particles {
        let team_slot = i % total_teams;
        let z_target =
            -2.6 + 5.2 * (team_slot as f32) / ((total_teams.saturating_sub(1)).max(1) as f32);
        let start = Vec3::new(
            -3.2 + (rng.next_f32() - 0.5) * 0.9,
            0.35 + rng.next_f32() * 1.45,
            z_target + (rng.next_f32() - 0.5) * 0.45,
        );
        let is_matched = team_slot < kept_n;
        if is_matched {
            let join_pt = Vec3::new(
                (rng.next_f32() - 0.5) * 0.45,
                0.35 + (team_slot as f32 % 4.0) * 0.28 + rng.next_f32() * 0.25,
                z_target,
            );
            let cur = start.lerp(join_pt, attract);
            let col = lerp_rgb(AMBER, EMERALD, fuse);
            batch.push_point(cur, [col[0], col[1], col[2], 0.96]);
            if i % 9 == 0 {
                let right_pt = Vec3::new(2.55, 0.55, z_target);
                push_bezier_arc(
                    batch,
                    cur,
                    right_pt,
                    cur.lerp(right_pt, 0.5).add(Vec3::new(0.0, 0.45, 0.0)),
                    8,
                    [BLUE[0], BLUE[1], BLUE[2], 0.32 * attract],
                );
            }
        } else {
            let drop_t = smoothstep(0.38, 0.92, phase);
            let cur = Vec3::new(
                start.x + attract * 1.65,
                (start.y - drop_t * drop_t * 2.1).max(-0.95),
                start.z,
            );
            let alpha = (0.95 - drop_t * 0.65).clamp(0.18, 0.95);
            batch.push_point(cur, [CORAL[0], CORAL[1], CORAL[2], alpha]);
        }
    }
    batch.point_size = 10.5;
}

/// Scale `dup_keys / total_keys` proportionally onto `lanes` visual lanes (rounded to nearest).
#[must_use]
pub fn fanout_dup_lanes(dup_keys: u32, total_keys: u32, lanes: usize) -> usize {
    if dup_keys == 0 || total_keys == 0 || lanes == 0 {
        return 0;
    }
    let num = u64::from(dup_keys) * (lanes as u64) + u64::from(total_keys) / 2;
    ((num / u64::from(total_keys)) as usize).clamp(1, lanes)
}

/// 8. `c1-fanout-check` (C1 2.2.5): Stacked plate explosion on duplicate join keys + pre/post towers.
pub fn build_fanout_check(stats: &FanoutStats, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.8, 3.4, 0.6);
    let fan_t = p
        .explode
        .unwrap_or_else(|| smoothstep(0.6, 3.6, (p.time_sec + 1.1) % 6.6));

    let lanes = 10usize;
    let dup_lanes = fanout_dup_lanes(stats.dup_keys, stats.total_keys, lanes);
    for i in 0..lanes {
        let x = -3.6 + (i as f32) * 0.62;
        let is_dup = i < dup_lanes;
        // Base row plate (Amber-Gold).
        push_box_lit(
            batch,
            Vec3::new(x, 0.14, 0.0),
            Vec3::new(0.24, 0.12, 1.15),
            AMBER,
            1.0,
            0.8,
        );
        if is_dup && fan_t > 0.05 {
            let extra = stats.dup_factor.saturating_sub(1);
            for copy in 1..=extra {
                let reveal =
                    ease_out_cubic(((fan_t * extra as f32) - (copy - 1) as f32).clamp(0.0, 1.0));
                if reveal > 0.02 {
                    let y = 0.14 + (copy as f32) * 0.44 * reveal;
                    let col = lerp_rgb(AMBER, CORAL, 0.65 + 0.15 * copy as f32);
                    push_box_lit(
                        batch,
                        Vec3::new(x, y, 0.0),
                        Vec3::new(0.24, 0.12, 1.15),
                        col,
                        1.0,
                        0.9,
                    );
                    batch.push_line(
                        Vec3::new(x, y - 0.16, 1.16),
                        Vec3::new(x, y - 0.16, -1.16),
                        [CORAL[0], CORAL[1], CORAL[2], 0.85 * reveal],
                    );
                }
            }
        }
    }

    // Side-by-side Before vs After total row-count comparison monuments on the right.
    let before_h = 1.65_f32;
    let ratio = (stats.output_rows as f32) / (stats.base_rows.max(1) as f32);
    let after_h = before_h * (1.0 + (ratio - 1.0) * fan_t);
    push_bar_lit(batch, 3.05, -0.55, 0.58, 0.58, 0.0, before_h, EMERALD);
    push_bar_lit(batch, 3.85, -0.55, 0.58, 0.58, 0.0, after_h, CORAL);
    batch.push_line(
        Vec3::new(2.70, before_h, -0.55),
        Vec3::new(4.25, before_h, -0.55),
        [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.72],
    );
    batch.push_point(
        Vec3::new(3.85, after_h + 0.18, -0.55),
        [CORAL[0], CORAL[1], CORAL[2], 0.98],
    );
    batch.point_size = 12.0;
}

/// 9. `c1-group-bars` (C1 2.3.2): Goal particles streaming into team bins & rising two-tone bars.
pub fn build_group_bars(totals: &[TeamGoalTotal], p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.8, 3.2, 0.6);
    let n = totals.len().clamp(1, 20);
    let max_g = totals
        .iter()
        .map(|t| t.total_goals)
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let rise = p
        .bar_scale
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 1.0) / 3.8).clamp(0.25, 1.0)));

    let mut rng = SplitMix64::new(1208);
    for (i, t) in totals.iter().take(n).enumerate() {
        let x = -4.0 + 8.0 * (i as f32) / ((n.saturating_sub(1)).max(1) as f32);
        let h_home = (t.home_goals as f32) / max_g * 2.75 * rise;
        let h_away = (t.away_goals as f32) / max_g * 2.75 * rise;
        let top_y = h_home + h_away;

        push_bar_lit(batch, x, 0.0, 0.28, 0.44, 0.0, h_home, AMBER);
        push_bar_lit(batch, x, 0.0, 0.28, 0.44, h_home, top_y, BLUE);

        // Streaming goal particles descending from the match cloud into each team's bin.
        let p_count = ((t.total_goals / 8).clamp(3, 10)) as usize;
        for k in 0..p_count {
            let phase = (p.time_sec * 0.48 + rng.next_f32() + k as f32 * 0.13).fract();
            let start = Vec3::new(
                (rng.next_f32() - 0.5) * 6.0,
                3.25 + rng.next_f32() * 0.65,
                (rng.next_f32() - 0.5) * 1.4,
            );
            let target = Vec3::new(x, top_y + 0.08, 0.0);
            let cur = start.lerp(target, ease_out_cubic(phase));
            let col = if k % 2 == 0 { AMBER } else { BLUE };
            batch.push_point(cur, [col[0], col[1], col[2], 0.92]);
        }
    }
    batch.point_size = 9.0;
}

fn terrain_hypsometric_color(h_norm: f32) -> [f32; 3] {
    let t = h_norm.clamp(0.0, 1.0);
    if t < 0.35 {
        lerp_rgb(ELEV, BLUE, t / 0.35)
    } else if t < 0.72 {
        lerp_rgb(BLUE, EMERALD, (t - 0.35) / 0.37)
    } else {
        lerp_rgb(EMERALD, AMBER, (t - 0.72) / 0.28)
    }
}

/// 10. `c1-season-team-terrain` (C1 2.3.4): Sculpted 3D Team × Season goals heightfield terrain.
pub fn build_season_team_terrain(mat: &TeamSeasonMatrix, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.04, 4.8, 3.6, 0.6);
    let n_teams = mat.team_names.len();
    if n_teams == 0 {
        return;
    }
    let n_seasons = 8usize;
    let lift = p
        .height
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 1.2) / 3.4).clamp(0.25, 1.0)));
    let min_g = f32::from(mat.goals.iter().copied().min().unwrap_or(0));
    let max_g = f32::from(mat.max_goals.max(1));
    let span_g = (max_g - min_g).max(1.0);
    let x_denom = n_teams.saturating_sub(1).max(1) as f32;

    let grid_pt = |ti: usize, si: usize| -> (Vec3, f32) {
        let x = -3.8 + 7.6 * (ti as f32) / x_denom;
        let z = -2.4 + 4.8 * (si as f32) / ((n_seasons - 1) as f32);
        let raw = f32::from(mat.goals.get(ti * 8 + si).copied().unwrap_or(0));
        let norm = ((raw - min_g) / span_g).clamp(0.0, 1.0);
        (Vec3::new(x, (0.18 + 2.45 * norm) * lift, z), norm)
    };

    for ti in 0..n_teams.saturating_sub(1) {
        for si in 0..(n_seasons - 1) {
            let (p00, h00) = grid_pt(ti, si);
            let (p10, h10) = grid_pt(ti + 1, si);
            let (p11, h11) = grid_pt(ti + 1, si + 1);
            let (p01, h01) = grid_pt(ti, si + 1);
            let avg_h = (h00 + h10 + h11 + h01) * 0.25;
            let col = terrain_hypsometric_color(avg_h);
            push_terrain_quad(batch, p00, p10, p11, p01, col, 0.42);
        }
    }

    // Glowing peak beacon for each season's top-scoring club.
    for si in 0..n_seasons {
        let mut best_ti = 0usize;
        let mut best_g = 0u16;
        for ti in 0..n_teams {
            let g = mat.goals.get(ti * 8 + si).copied().unwrap_or(0);
            if g > best_g {
                best_g = g;
                best_ti = ti;
            }
        }
        let (peak, _) = grid_pt(best_ti, si);
        batch.push_line(
            peak,
            peak.add(Vec3::new(0.0, 0.45, 0.0)),
            [AMBER[0], AMBER[1], AMBER[2], 0.85],
        );
        batch.push_point(
            peak.add(Vec3::new(0.0, 0.48, 0.0)),
            [AMBER[0], AMBER[1], AMBER[2], 0.98],
        );
    }
    batch.point_size = 11.5;
}

fn race_rank_color(rank_f: f32) -> [f32; 3] {
    if rank_f < 2.5 {
        AMBER
    } else if rank_f < 5.5 {
        EMERALD
    } else if rank_f < 9.0 {
        BLUE
    } else {
        CORAL
    }
}

/// Active season indices `(s0, s1, frac)` shared by `build_points_race` and `format_cached_3`.
///
/// Advances monotonically through seasons `0..=7`; on the final season (`s0 == 7`) holds at
/// `(7, 7, 0.0)` for the closing beat instead of visually rewinding back to season `0`, then
/// restarts cleanly at season `0` on the next loop cycle.
#[must_use]
pub fn active_race_state(season_idx: u8, time_sec: f32) -> (usize, usize, f32) {
    let raw_s = (f32::from(season_idx.min(7)) + time_sec.max(0.0) / 1.45) % 8.0;
    let s0 = (raw_s.floor() as usize).min(7);
    if s0 == 7 {
        (7, 7, 0.0)
    } else {
        let frac = smoothstep(0.15, 0.85, raw_s.fract());
        (s0, s0 + 1, frac)
    }
}

fn push_race_bar(
    ranks: (f32, f32),
    pts: (u16, u16),
    frac: f32,
    max_pts: f32,
    alpha: f32,
    batch: &mut SceneBatch,
) {
    let (r0, r1) = ranks;
    let (pts0, pts1) = pts;
    let rank_f = r0 + (r1 - r0) * frac;
    let pts_f = f32::from(pts0) + (f32::from(pts1) - f32::from(pts0)) * frac;
    let len_x = (pts_f / max_pts) * 5.6;
    let z = -2.85 + rank_f * 0.52;
    let bar_h = 0.22 + (1.0 - (rank_f / 12.0).min(1.0)) * 0.28;
    let hop_y = if r1 < r0 {
        (frac * std::f32::consts::PI).sin() * 0.34
    } else {
        0.0
    };
    let col = race_rank_color(rank_f);
    push_box_lit(
        batch,
        Vec3::new(-2.8 + len_x * 0.5, hop_y + bar_h * 0.5, z),
        Vec3::new(len_x * 0.5, bar_h * 0.5, 0.14),
        col,
        alpha,
        0.78 * alpha,
    );
    batch.push_point(
        Vec3::new(-2.8 + len_x + 0.14, hop_y + bar_h * 0.55, z),
        [col[0], col[1], col[2], 0.98 * alpha],
    );
    if (r0 - r1).abs() > 0.01 && alpha > 0.25 {
        let a = Vec3::new(-2.8 + len_x, bar_h + 0.06, -2.85 + r0 * 0.52);
        let b = Vec3::new(-2.8 + len_x, bar_h + 0.06, -2.85 + r1 * 0.52);
        push_bezier_arc(
            batch,
            a,
            b,
            a.lerp(b, 0.5).add(Vec3::new(0.0, 0.52, 0.0)),
            10,
            [col[0], col[1], col[2], 0.68 * alpha],
        );
    }
}

fn race_slot_and_alpha(rank0: usize, rank1: usize, top_n: usize, frac: f32) -> (f32, f32, f32) {
    let exit_slot = top_n as f32;
    let r0 = if rank0 < top_n {
        rank0 as f32
    } else {
        exit_slot
    };
    let r1 = if rank1 < top_n {
        rank1 as f32
    } else {
        exit_slot
    };
    let alpha = match (rank0 < top_n, rank1 < top_n) {
        (true, true) => 1.0,
        (true, false) => (1.0 - frac).max(0.05),
        (false, true) => frac.max(0.05),
        (false, false) => 0.0,
    };
    (r0, r1, alpha)
}

fn push_season_rail(s0: usize, s1: usize, batch: &mut SceneBatch) {
    for s in 0..8usize {
        let sx = -2.8 + (s as f32) * 0.80;
        let active = s == s0 || s == s1;
        let c = if active { AMBER } else { BLUE };
        push_ring(
            batch,
            Vec3::new(sx, 0.03, 3.25),
            Vec3::new(0.0, 1.0, 0.0),
            if active { 0.18 } else { 0.10 },
            14,
            [c[0], c[1], c[2], if active { 0.95 } else { 0.45 }],
        );
    }
}

/// 11. `c1-points-race` (C1 3.1.4): Animated 3D points bar race across 8 European seasons.
pub fn build_points_race(tables: &[Vec<TeamPoints>; 8], p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.8, 3.6, 0.6);
    let (s0, s1, frac) = active_race_state(p.season_idx, p.time_sec);
    let t0 = &tables[s0];
    let t1 = &tables[s1];
    let max_pts = f32::from(
        t0.iter()
            .chain(t1.iter())
            .map(|r| r.points)
            .max()
            .unwrap_or(80)
            .max(1),
    );

    let top_n = t0.len().min(12);
    for (rank0, row0) in t0.iter().enumerate() {
        let (rank1, pts1) = t1
            .iter()
            .enumerate()
            .find(|(_, r)| r.team_api_id == row0.team_api_id)
            .map_or((rank0, row0.points), |(idx, r)| (idx, r.points));
        let (r0, r1, alpha) = race_slot_and_alpha(rank0, rank1, top_n, frac);
        if alpha > 0.0 {
            push_race_bar((r0, r1), (row0.points, pts1), frac, max_pts, alpha, batch);
        }
    }
    push_season_rail(s0, s1, batch);
    batch.point_size = 11.0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math3d::VERTEX_FLOATS;
    use dds_sim_core::{SoccerDb, DEFAULT_SEED};

    fn buf_bounds(buf: &[f32]) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for v in buf.as_chunks::<VERTEX_FLOATS>().0 {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(v[axis]);
                hi[axis] = hi[axis].max(v[axis]);
            }
        }
        (lo, hi)
    }

    fn color_spread(buf: &[f32]) -> [f32; 3] {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for v in buf.as_chunks::<VERTEX_FLOATS>().0 {
            for c in 0..3 {
                lo[c] = lo[c].min(v[6 + c]);
                hi[c] = hi[c].max(v[6 + c]);
            }
        }
        [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
    }

    fn max_y_in_x_band(buf: &[f32], x_min: f32, x_max: f32) -> f32 {
        buf.as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .filter(|v| v[0] >= x_min && v[0] <= x_max)
            .map(|v| v[1])
            .fold(f32::NEG_INFINITY, f32::max)
    }

    #[test]
    fn join_and_fanout_geometry_behavior() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let mut batch = SceneBatch::new();
        let p = SceneParams {
            time_sec: 3.4,
            ..SceneParams::default()
        };

        let join = db.inner_join_matches_teams(p.league_id, p.dropped_teams);
        let n_teams = db
            .teams
            .iter()
            .filter(|t| t.league_id == p.league_id)
            .count();
        build_join_particles(&join, n_teams, &p, &mut batch);
        let (_, j_hi) = buf_bounds(&batch.solid_tris);
        let (jp_lo, _) = buf_bounds(&batch.points);
        let jp_spread = color_spread(&batch.points);
        let eng_solid = batch.solid_tris.len();
        assert!(j_hi[0] > 2.4 && jp_lo[0] < -0.5);
        assert!(jp_spread[0] > 0.3 && jp_spread[1] > 0.3);
        batch.clear();

        let join_sui = db.inner_join_matches_teams(11, 12);
        let n_sui = db.teams.iter().filter(|t| t.league_id == 11).count();
        assert_eq!(n_sui, 10);
        build_join_particles(&join_sui, n_sui, &p, &mut batch);
        assert!(batch.solid_tris.len() < eng_solid);
        batch.clear();

        let fan = db.fanout_simulation(p.league_id, 4, p.dup_factor);
        assert_eq!(fanout_dup_lanes(fan.dup_keys, fan.total_keys, 10), 2);
        assert_eq!(fanout_dup_lanes(4, 10, 10), 4);
        assert_eq!(fanout_dup_lanes(0, 20, 10), 0);
        assert_eq!(fanout_dup_lanes(1, 20, 10), 1);
        assert_eq!(fanout_dup_lanes(20, 20, 10), 10);

        let p_mid = SceneParams {
            explode: Some(0.25),
            ..p.clone()
        };
        build_fanout_check(&fan, &p_mid, &mut batch);
        let after_mid = max_y_in_x_band(&batch.solid_tris, 3.5, 4.2);
        batch.clear();

        build_fanout_check(&fan, &p, &mut batch);
        let (f_lo, _) = buf_bounds(&batch.solid_tris);
        let before_h = max_y_in_x_band(&batch.solid_tris, 2.7, 3.4);
        let after_full = max_y_in_x_band(&batch.solid_tris, 3.5, 4.2);
        let f_spread = color_spread(&batch.solid_tris);
        assert!(f_lo[0] < -3.0);
        assert!((before_h - 1.65).abs() < 1e-3);
        assert!(after_full > before_h + 0.4 && after_full > after_mid + 0.2);
        assert!(f_spread[0] > 0.3 && f_spread[1] > 0.3 && f_spread[2] > 0.2);
    }

    #[test]
    fn group_bars_and_terrain_geometry_behavior() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let mut batch = SceneBatch::new();
        let p = SceneParams {
            time_sec: 3.4,
            ..SceneParams::default()
        };

        let low_c = terrain_hypsometric_color(0.15);
        assert!(low_c[2] > low_c[0]);

        let totals = db.team_goal_totals(p.league_id, p.season_idx);
        build_group_bars(&totals, &p, &mut batch);
        let left_y = max_y_in_x_band(&batch.solid_tris, -4.2, -2.5);
        let right_y = max_y_in_x_band(&batch.solid_tris, 2.5, 4.2);
        let g_spread = color_spread(&batch.solid_tris);
        assert!(left_y > 2.0 && left_y > right_y + 0.2);
        assert!(g_spread[0] > 0.4 && g_spread[2] > 0.4);
        batch.clear();

        let mat = db.team_season_goal_matrix(p.league_id);
        let p_low = SceneParams {
            height: Some(0.3),
            ..p.clone()
        };
        build_season_team_terrain(&mat, &p_low, &mut batch);
        let (_, low_hi) = buf_bounds(&batch.solid_tris);
        batch.clear();

        build_season_team_terrain(&mat, &p, &mut batch);
        let (t_lo, t_hi) = buf_bounds(&batch.solid_tris);
        let t_spread = color_spread(&batch.solid_tris);
        assert!(t_hi[0] - t_lo[0] > 7.5 && t_hi[2] - t_lo[2] > 4.7);
        assert!(t_hi[1] - t_lo[1] > 1.5 && t_hi[1] > low_hi[1] + 1.0);
        assert_eq!(batch.points.len(), 8 * VERTEX_FLOATS);
        assert!(t_spread[0] > 0.3 && t_spread[1] > 0.3 && t_spread[2] > 0.3);
        batch.clear();

        // Degenerate 0-team and 1-team matrices must never panic or index out of bounds.
        let empty_mat = db.team_season_goal_matrix(999);
        build_season_team_terrain(&empty_mat, &p, &mut batch);
        assert!(batch.solid_tris.is_empty() && batch.points.is_empty());
        batch.clear();

        let single_mat = TeamSeasonMatrix {
            league_id: 999,
            team_names: vec![String::from("SOLO")],
            goals: vec![30; 8],
            max_goals: 30,
        };
        build_season_team_terrain(&single_mat, &p, &mut batch);
        assert_eq!(batch.solid_tris.len(), 0);
        assert_eq!(batch.points.len(), 8 * VERTEX_FLOATS);
    }

    #[test]
    fn points_race_geometry_ordering_and_colors() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let mut batch = SceneBatch::new();
        let race = db.season_points_race(1);

        // Exact season-0 snapshot (frac == 0): verify monotone rank Z slots, bar lengths, and tier colors.
        let p_snap = SceneParams {
            season_idx: 0,
            time_sec: 0.0,
            ..SceneParams::default()
        };
        build_points_race(&race, &p_snap, &mut batch);
        let all_tips = batch.points.as_chunks::<VERTEX_FLOATS>().0;
        assert!(all_tips.len() >= 12);
        let tips = &all_tips[..12];
        for pair in tips.windows(2) {
            assert!(pair[1][2] > pair[0][2] + 0.45, "rank Z slots must increase");
            assert!(
                pair[0][0] >= pair[1][0] - 1e-4,
                "bar lengths must be ordered descending by points"
            );
        }
        assert!(tips[0][0] > tips[11][0] + 0.5);
        assert!(tips[0][6] > 0.9 && tips[0][7] > 0.6 && tips[0][8] < 0.1);
        assert!(tips[11][6] > 0.9 && tips[11][7] < 0.45 && tips[11][8] < 0.3);
        let (r_lo, r_hi) = buf_bounds(&batch.solid_tris);
        assert!(r_hi[0] - r_lo[0] > 2.5 && r_hi[1] > 0.4 && r_hi[2] - r_lo[2] > 5.0);
        batch.clear();

        // Mid-transition frame exercises rank-swap hops, overtaking arcs, and faded exit slots.
        let p_mid = SceneParams {
            season_idx: 4,
            time_sec: 3.4,
            ..SceneParams::default()
        };
        build_points_race(&race, &p_mid, &mut batch);
        assert!(batch.total_vertices() > 300 && !batch.lines.is_empty());
        assert_eq!(race_slot_and_alpha(15, 16, 12, 0.5).2, 0.0);
        batch.clear();

        // Final season (7) holds monotonically at (7, 7, 0.0) without rewinding back to season 0,
        // then restarts cleanly at season 0 on the next loop cycle.
        assert_eq!(active_race_state(7, 0.0), (7, 7, 0.0));
        assert_eq!(active_race_state(7, 0.8), (7, 7, 0.0));
        assert_eq!(active_race_state(7, 1.50).0, 0);
        let p_final = SceneParams {
            season_idx: 7,
            time_sec: 0.8,
            ..SceneParams::default()
        };
        build_points_race(&race, &p_final, &mut batch);
        assert!(batch.total_vertices() > 300);
    }
}
