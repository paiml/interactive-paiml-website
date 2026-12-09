//! Course 1 WebGL2 scene builders (Part A: Sims 1–6).
//!
//! 1. `c1-globe-leagues` (1.1.5)
//! 2. `c1-two-engines` (1.2.3)
//! 3. `c1-schema-graph` (1.3.2)
//! 4. `c1-parquet-columns` (1.3.3)
//! 5. `c1-where-filter-cloud` (2.1.3)
//! 6. `c1-normalize-explode` (2.2.2)

use std::f32::consts::{PI, TAU};

use dds_sim_core::queries::{
    FilterCloudStats, LeagueMatchCount, ParquetColumnFootprint, PlayerSplitStats, SchemaSummary,
    SeasonGoalRow,
};
use dds_sim_core::SplitMix64;

use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_radial_pillar, push_ring, push_sphere_lit,
    push_studio_grid, sphere_dir,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, BORDER, CORAL, ELEV,
    EMERALD, SURFACE, TEXT_MUTED, TEXT_PRIMARY,
};

/// Shared runtime animation & parameter state passed into each C1 scene builder.
#[derive(Clone, Debug)]
pub struct SceneParams {
    pub time_sec: f32,
    pub league_id: u16,
    pub season_idx: u8,
    pub bar_scale: Option<f32>,
    pub plane_sweep: Option<f32>,
    pub explode: Option<f32>,
    pub merge: Option<f32>,
    pub height: Option<f32>,
    pub dup_factor: u32,
    pub dropped_teams: usize,
    pub highlight_idx: usize,
    pub query_all_cols: bool,
}

impl Default for SceneParams {
    fn default() -> Self {
        Self {
            time_sec: 0.0,
            league_id: 1,
            season_idx: 4,
            bar_scale: None,
            plane_sweep: None,
            explode: None,
            merge: None,
            height: None,
            dup_factor: 3,
            dropped_teams: 4,
            highlight_idx: 0,
            query_all_cols: false,
        }
    }
}

fn league_tier_color(match_count: u32) -> [f32; 3] {
    if match_count >= 2900 {
        AMBER
    } else if match_count >= 2200 {
        EMERALD
    } else if match_count >= 1600 {
        BLUE
    } else {
        CORAL
    }
}

const GLOBE_REF_LAT_DEG: f32 = 24.0;
const GLOBE_REF_LON_DEG: f32 = 7.0;
const GLOBE_LON_SCALE: f32 = 2.15;

/// Stylized spherical projection mapping `(lat_deg, lon_deg)` with visual equator shifted to
/// `24°N` (framing Europe's `38°N–56°N` band in the upper-front hemisphere facing the studio
/// camera) and longitude centered at `7°E` with `2.15×` longitudinal expansion for legibility.
/// Shared by both league markers and graticule curves so markers sit directly on matching
/// latitude/longitude grid lines.
fn globe_point(lat_deg: f32, lon_deg: f32, radius: f32) -> Vec3 {
    let phi = (lat_deg - GLOBE_REF_LAT_DEG)
        .clamp(-89.5, 89.5)
        .to_radians();
    let theta = (lon_deg - GLOBE_REF_LON_DEG).to_radians() * GLOBE_LON_SCALE;
    sphere_dir(phi, theta).scale(radius)
}

fn push_globe_graticule(batch: &mut SceneBatch, radius: f32) {
    let grid_col = [BORDER[0] * 1.4, BORDER[1] * 1.35, BORDER[2] * 1.25, 0.55];
    let lon_span = 360.0 / GLOBE_LON_SCALE;
    for lat_deg in [-36.0_f32, -6.0, 24.0, 48.0, 72.0] {
        let segs = 48usize;
        for i in 0..segs {
            let lon0 = GLOBE_REF_LON_DEG + lon_span * (i as f32) / (segs as f32);
            let lon1 = GLOBE_REF_LON_DEG + lon_span * ((i + 1) as f32) / (segs as f32);
            batch.push_line(
                globe_point(lat_deg, lon0, radius),
                globe_point(lat_deg, lon1, radius),
                grid_col,
            );
        }
    }
    for m in 0..12usize {
        let lon_deg = GLOBE_REF_LON_DEG + lon_span * (m as f32) / 12.0;
        let segs = 30usize;
        for i in 0..segs {
            let lat0 = (GLOBE_REF_LAT_DEG - 90.0) + 180.0 * (i as f32) / (segs as f32);
            let lat1 = (GLOBE_REF_LAT_DEG - 90.0) + 180.0 * ((i + 1) as f32) / (segs as f32);
            batch.push_line(
                globe_point(lat0, lon_deg, radius),
                globe_point(lat1, lon_deg, radius),
                grid_col,
            );
        }
    }
}

fn push_globe_pillar(
    row: &LeagueMatchCount,
    idx: usize,
    scale_params: [f32; 3],
    p: &SceneParams,
    batch: &mut SceneBatch,
) -> Vec3 {
    let [radius, max_m, grow] = scale_params;
    let base = globe_point(row.lat_deg, row.lon_deg, radius);
    let axis = base.normalize_or(Vec3::new(0.0, 1.0, 0.0));
    let frac = (row.match_count as f32) / max_m;
    let is_focus = row.league_id == p.league_id;
    let h = (0.18 + 1.32 * frac) * grow.clamp(0.05, 1.5) * if is_focus { 1.12 } else { 1.0 };
    let col = if is_focus {
        AMBER
    } else {
        league_tier_color(row.match_count)
    };
    push_radial_pillar(batch, base, axis, 0.075, h, 8, col);
    let pulse = (if is_focus { 0.16 } else { 0.11 })
        + 0.03 * (p.time_sec * 2.4 + idx as f32 * 0.6).sin().abs();
    push_ring(
        batch,
        base.add(axis.scale(0.02)),
        axis,
        pulse,
        16,
        [col[0], col[1], col[2], if is_focus { 0.98 } else { 0.80 }],
    );
    batch.push_point(
        base.add(axis.scale(h + 0.06)),
        [col[0], col[1], col[2], 0.98],
    );
    base
}

/// 1. `c1-globe-leagues` (C1 1.1.5): Match count per league placed on a stylized 3D European globe.
pub fn build_globe_leagues(counts: &[LeagueMatchCount], p: &SceneParams, batch: &mut SceneBatch) {
    let radius = 1.80_f32;
    let globe_rgb = lerp_rgb(SURFACE, BLUE, 0.16);
    push_sphere_lit(
        batch,
        Vec3::new(0.0, 0.0, 0.0),
        radius,
        24,
        36,
        globe_rgb,
        1.0,
    );
    push_sphere_lit(
        batch,
        Vec3::new(0.0, 0.0, 0.0),
        radius * 1.045,
        18,
        28,
        BLUE,
        0.10,
    );
    push_globe_graticule(batch, radius * 1.006);

    let max_m = counts.iter().map(|c| c.match_count).max().unwrap_or(1) as f32;
    let grow = p
        .bar_scale
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec - 0.3) / 3.2).clamp(0.15, 1.0)));

    let mut anchors = Vec::with_capacity(counts.len());
    for (idx, row) in counts.iter().enumerate() {
        anchors.push(push_globe_pillar(row, idx, [radius, max_m, grow], p, batch));
    }

    // Inter-league curved European network arcs linking hubs.
    for i in 0..anchors.len().saturating_sub(1) {
        let a = anchors[i];
        let b = anchors[i + 1];
        let mid = a.add(b).scale(0.5).normalize_or(Vec3::new(0.0, 1.0, 0.0));
        let ctrl = mid.scale(radius * 1.24);
        push_bezier_arc(batch, a, b, ctrl, 12, [AMBER[0], AMBER[1], AMBER[2], 0.35]);
    }

    // Subtle orbital dust particles for broadcast depth.
    let mut rng = SplitMix64::new(1208);
    for _ in 0..70 {
        let phi = (rng.next_f32() - 0.5) * PI;
        let th = rng.next_f32() * TAU;
        let r = 3.2 + rng.next_f32() * 2.2;
        batch.push_point(
            sphere_dir(phi, th).scale(r),
            [TEXT_MUTED[0], TEXT_MUTED[1], TEXT_MUTED[2], 0.36],
        );
    }
    batch.point_size = 11.0;
}

fn push_engine_rails(time_sec: f32, sep: f32, batch: &mut SceneBatch) {
    for side in [-1.0_f32, 1.0_f32] {
        let rx = side * (sep + 0.92);
        let col = if side < 0.0 { AMBER } else { BLUE };
        batch.push_line(
            Vec3::new(rx, 0.04, -3.0),
            Vec3::new(rx, 0.04, 3.0),
            [col[0], col[1], col[2], 0.75],
        );
        for k in 0..6 {
            let phase = (time_sec * 0.55 + k as f32 / 6.0).fract();
            let pz = -2.9 + phase * 5.8;
            batch.push_point(Vec3::new(rx, 0.16, pz), [col[0], col[1], col[2], 0.95]);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_engine_cell_pair(
    local_x: f32,
    z: f32,
    sep: f32,
    h_sql: f32,
    h_py: f32,
    merge: f32,
    stamp_glow: f32,
    batch: &mut SceneBatch,
) {
    let sql_col = lerp_rgb(AMBER, EMERALD, stamp_glow * 0.78);
    let py_col = lerp_rgb(BLUE, EMERALD, stamp_glow * 0.78);
    push_bar_lit(batch, local_x - sep, z, 0.36, 0.42, 0.0, h_sql, sql_col);
    if sep > 0.06 {
        push_bar_lit(batch, local_x + sep, z, 0.36, 0.42, 0.0, h_py, py_col);
        let y_mid = h_sql.min(h_py) + 0.06;
        batch.push_line(
            Vec3::new(local_x - sep + 0.18, y_mid, z),
            Vec3::new(local_x + sep - 0.18, y_mid, z),
            [EMERALD[0], EMERALD[1], EMERALD[2], 0.35 + 0.55 * merge],
        );
    } else {
        batch.push_point(
            Vec3::new(local_x, h_sql + 0.12, z),
            [EMERALD[0], EMERALD[1], EMERALD[2], 0.95],
        );
    }
}

/// 2. `c1-two-engines` (C1 1.2.3): Twin-algorithm parity lanes converging cell-by-cell.
pub fn build_two_engines(
    sql_rows: &[SeasonGoalRow; 8],
    py_rows: &[SeasonGoalRow; 8],
    p: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, -0.02, 4.6, 3.6, 0.6);
    let max_g = sql_rows
        .iter()
        .map(|r| r.total_goals)
        .max()
        .unwrap_or(1)
        .max(1) as f32;

    let lane_fill = smoothstep(0.0, 2.2, p.time_sec + 0.6);
    let merge = p
        .merge
        .unwrap_or_else(|| smoothstep(2.4, 5.2, p.time_sec % 7.5));
    let sep = (1.0 - merge) * 1.65;
    let stamp_glow = f32::from(u8::from(sql_rows == py_rows)) * smoothstep(0.75, 1.0, merge);

    for s in 0..8usize {
        let z = -2.45 + (s as f32) * 0.70;
        let row_reveal = ease_out_cubic(((lane_fill * 8.0) - s as f32).clamp(0.15, 1.0));
        let metrics_sql = [
            (sql_rows[s].home_goals as f32) / max_g * 2.4,
            (sql_rows[s].away_goals as f32) / max_g * 2.4,
            (sql_rows[s].total_goals as f32) / max_g * 2.2,
        ];
        let metrics_py = [
            (py_rows[s].home_goals as f32) / max_g * 2.4,
            (py_rows[s].away_goals as f32) / max_g * 2.4,
            (py_rows[s].total_goals as f32) / max_g * 2.2,
        ];
        for c in 0..3usize {
            let local_x = (c as f32 - 1.0) * 0.56;
            push_engine_cell_pair(
                local_x,
                z,
                sep,
                (0.14 + metrics_sql[c]) * row_reveal,
                (0.14 + metrics_py[c]) * row_reveal,
                merge,
                stamp_glow,
                batch,
            );
        }
    }
    push_engine_rails(p.time_sec, sep, batch);
    batch.point_size = 10.5;
}

fn push_schema_node(
    pos: Vec3,
    radius: f32,
    col: [f32; 3],
    is_hub: bool,
    time_sec: f32,
    batch: &mut SceneBatch,
) {
    push_sphere_lit(batch, pos, radius, 14, 20, col, 1.0);
    batch.push_line(
        Vec3::new(pos.x, pos.y - radius, pos.z),
        Vec3::new(pos.x, -1.64, pos.z),
        [BORDER[0] * 1.4, BORDER[1] * 1.3, BORDER[2] * 1.2, 0.55],
    );
    push_ring(
        batch,
        Vec3::new(pos.x, -1.62, pos.z),
        Vec3::new(0.0, 1.0, 0.0),
        radius * 0.9,
        18,
        [col[0], col[1], col[2], 0.55],
    );
    if is_hub {
        let halo_r = radius * (1.28 + 0.08 * (time_sec * 2.2).sin());
        push_ring(
            batch,
            pos,
            Vec3::new(0.0, 1.0, 0.0),
            halo_r,
            32,
            [AMBER[0], AMBER[1], AMBER[2], 0.85],
        );
        push_ring(
            batch,
            pos,
            Vec3::new(0.35, 0.85, 0.38),
            halo_r * 1.15,
            32,
            [AMBER[0], AMBER[1], AMBER[2], 0.45],
        );
    }
}

/// 3. `c1-schema-graph` (C1 1.3.2): Force-directed 7-table schema with `Match` as central hub.
pub fn build_schema_graph(summary: &SchemaSummary, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -1.65, 4.4, 4.4, 0.8);
    let settle = ease_out_cubic(((p.time_sec + 0.5) / 3.0).clamp(0.25, 1.0));

    let mut rng = SplitMix64::new(1208);
    let mut pos = [Vec3::default(); 7];
    pos[0] = Vec3::new(0.0, 0.45, 0.0);
    for (i, slot) in pos.iter_mut().enumerate().skip(1) {
        let ang = TAU * ((i - 1) as f32) / 6.0 + (rng.next_f32() - 0.5) * 0.25;
        let rad = (2.15 + (i % 2) as f32 * 0.55) * settle;
        let y = -0.35 + ((i % 3) as f32 - 1.0) * 0.65 * settle;
        *slot = Vec3::new(ang.cos() * rad, y + 0.35, ang.sin() * rad);
    }

    let palette = [AMBER, BLUE, EMERALD, BLUE, EMERALD, CORAL, CORAL];
    for (idx, node) in summary.nodes.iter().enumerate() {
        let log_r = ((node.row_count as f32).max(1.0).log10() / 4.4).clamp(0.22, 1.0);
        let radius = (0.18 + 0.62 * log_r) * (0.4 + 0.6 * settle);
        let col = if idx == p.highlight_idx || node.is_hub {
            AMBER
        } else {
            palette[idx]
        };
        push_schema_node(pos[idx], radius, col, node.is_hub, p.time_sec, batch);
    }

    for (ei, edge) in summary.edges.iter().enumerate() {
        let a = pos[edge.from_idx];
        let b = pos[edge.to_idx];
        let ctrl = a.lerp(b, 0.5).add(Vec3::new(0.0, 0.65, 0.0));
        let col = if edge.from_idx == 0 || edge.to_idx == 0 {
            AMBER
        } else {
            BLUE
        };
        push_bezier_arc(batch, a, b, ctrl, 16, [col[0], col[1], col[2], 0.72]);
        let t = (p.time_sec * 0.48 + ei as f32 * 0.17).fract();
        let omt = 1.0 - t;
        let pkt = a
            .scale(omt * omt)
            .add(ctrl.scale(2.0 * omt * t))
            .add(b.scale(t * t));
        batch.push_point(
            pkt,
            [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.98],
        );
    }
    batch.point_size = 11.5;
}

fn push_parquet_beam(top: Vec3, query_hi: f32, time_sec: f32, batch: &mut SceneBatch) {
    let q_target = Vec3::new(0.0, 3.05, 1.65);
    push_bezier_arc(
        batch,
        top,
        q_target,
        top.lerp(q_target, 0.5).add(Vec3::new(0.0, 0.35, 0.25)),
        14,
        [AMBER[0], AMBER[1], AMBER[2], 0.85 * query_hi],
    );
    for k in 0..4 {
        let u = (time_sec * 0.7 + k as f32 * 0.25).fract();
        batch.push_point(top.lerp(q_target, u), [AMBER[0], AMBER[1], AMBER[2], 0.95]);
    }
}

fn push_parquet_slab(
    geom: [f32; 3],
    selected: bool,
    slide: f32,
    query_hi: f32,
    time_sec: f32,
    batch: &mut SceneBatch,
) {
    let [cx, slab_w, slab_h] = geom;
    let pull_z = if selected {
        slide * 1.45
    } else {
        slide * 0.25 - 0.25
    };
    let (rgb, alpha, edge_a) = if selected {
        (lerp_rgb(BLUE, AMBER, query_hi), 1.0, 0.92)
    } else {
        (
            lerp_rgb(BLUE, ELEV, query_hi * 0.72),
            1.0 - query_hi * 0.62,
            0.35,
        )
    };
    push_box_lit(
        batch,
        Vec3::new(cx, slab_h * 0.5, pull_z),
        Vec3::new(slab_w * 0.46, slab_h * 0.5, 0.68),
        rgb,
        alpha,
        edge_a,
    );
    if selected && query_hi > 0.2 {
        push_parquet_beam(
            Vec3::new(cx, slab_h, pull_z + 0.35),
            query_hi,
            time_sec,
            batch,
        );
    }
}

/// 4. `c1-parquet-columns` (C1 1.3.3): Estimated columnar Parquet byte slabs + selective column projection.
pub fn build_parquet_columns(
    cols: &[ParquetColumnFootprint; 10],
    p: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, -0.02, 5.0, 3.6, 0.6);
    let max_b = cols.iter().map(|c| c.bytes).max().unwrap_or(1) as f32;
    let slide = p
        .explode
        .unwrap_or_else(|| smoothstep(0.6, 3.6, p.time_sec + 1.0));
    let query_hi = smoothstep(1.8, 4.2, p.time_sec + 1.5);

    push_box_lit(
        batch,
        Vec3::new(0.0, 1.25, -0.35),
        Vec3::new(4.15, 1.30, 0.95),
        ELEV,
        0.10,
        0.35,
    );

    let mut cursor_x = -3.72_f32;
    for col in cols {
        let log_scale = ((col.bytes as f32).max(128.0).log10() / max_b.log10()).clamp(0.28, 1.0);
        let slab_w = 0.60_f32;
        let slab_h = 0.55 + 2.15 * log_scale;
        let cx = cursor_x + slab_w * 0.5;
        cursor_x += slab_w + 0.16;
        let selected = p.query_all_cols || col.queried_default;
        push_parquet_slab(
            [cx, slab_w, slab_h],
            selected,
            slide,
            query_hi,
            p.time_sec,
            batch,
        );
    }

    push_box_lit(
        batch,
        Vec3::new(0.0, 3.05, 1.65),
        Vec3::new(1.55, 0.12, 0.22),
        EMERALD,
        1.0,
        0.85,
    );
    batch.point_size = 11.0;
}

/// 5. `c1-where-filter-cloud` (C1 2.1.3): Volumetric Match cloud swept by WHERE predicate plane.
pub fn build_where_filter_cloud(
    stats: &FilterCloudStats,
    sampled_seasons: &[u8],
    p: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, -1.25, 4.6, 2.8, 0.6);
    let sweep = p
        .plane_sweep
        .unwrap_or_else(|| smoothstep(0.6, 4.6, (p.time_sec + 1.2) % 6.8));
    let plane_x = -4.1 + sweep * 8.2;

    // Luminous sweeping translucent Amber-Gold predicate plane + frame.
    let n = Vec3::new(1.0, 0.0, 0.0);
    let pa = Vec3::new(plane_x, -1.2, -2.2);
    let pb = Vec3::new(plane_x, 2.3, -2.2);
    let pc = Vec3::new(plane_x, 2.3, 2.2);
    let pd = Vec3::new(plane_x, -1.2, 2.2);
    let glass = [AMBER[0], AMBER[1], AMBER[2], 0.18];
    batch.push_glass_tri(pa, pb, pc, n, glass);
    batch.push_glass_tri(pa, pc, pd, n, glass);
    let rim = [AMBER[0], AMBER[1], AMBER[2], 0.95];
    batch.push_line(pa, pb, rim);
    batch.push_line(pb, pc, rim);
    batch.push_line(pc, pd, rim);
    batch.push_line(pd, pa, rim);

    let mut rng = SplitMix64::new(1208);
    let target_s = stats.season_idx;
    for &season_idx in sampled_seasons {
        let sx = -3.5 + (f32::from(season_idx) + (rng.next_f32() - 0.5) * 0.72) * 0.96;
        let base_y = -0.35 + rng.next_f32() * 2.15;
        let sz = (rng.next_f32() - 0.5) * 3.4;
        let passed_plane = plane_x > sx;
        let survives = season_idx == target_s;

        if !passed_plane {
            let col = lerp_rgb(BLUE, TEXT_PRIMARY, 0.25);
            batch.push_point(Vec3::new(sx, base_y, sz), [col[0], col[1], col[2], 0.78]);
        } else if survives {
            let col = lerp_rgb(EMERALD, AMBER, 0.35);
            let lift = 0.22 * smoothstep(sx, sx + 0.8, plane_x);
            batch.push_point(
                Vec3::new(sx, base_y + lift, sz),
                [col[0], col[1], col[2], 0.98],
            );
        } else {
            let age = ((plane_x - sx) * 0.45).clamp(0.0, 1.4);
            let drop_y = (base_y - age * age * 1.45).max(-1.20);
            let fade = (0.55 - age * 0.36).clamp(0.08, 0.55);
            batch.push_point(
                Vec3::new(sx, drop_y, sz),
                [CORAL[0], CORAL[1], CORAL[2], fade],
            );
        }
    }

    // Surviving stratum base pedestal highlight.
    let surv_x = -3.5 + f32::from(target_s) * 0.96;
    push_box_lit(
        batch,
        Vec3::new(surv_x, -1.16, 0.0),
        Vec3::new(0.42, 0.07, 1.85),
        EMERALD,
        1.0,
        0.9,
    );
    batch.point_size = 8.2;
}

fn push_explode_layer(
    front_z: f32,
    z: f32,
    layer_rgb: [f32; 3],
    draw_seams: bool,
    seams_a: f32,
    time_sec: f32,
    batch: &mut SceneBatch,
) {
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.45, z),
        Vec3::new(2.55, 1.55, 0.05),
        layer_rgb,
        0.22,
        0.65,
    );
    for r in 0..4usize {
        for c in 0..6usize {
            let x = -1.95 + (c as f32) * 0.78;
            let y = -0.60 + (r as f32) * 0.70;
            push_box_lit(
                batch,
                Vec3::new(x, y, z + 0.04),
                Vec3::new(0.24, 0.18, 0.05),
                layer_rgb,
                0.95,
                0.55,
            );
            if draw_seams {
                let p_front = Vec3::new(x, y, front_z);
                let p_back = Vec3::new(x, y, z);
                batch.push_line(
                    p_front,
                    p_back,
                    [AMBER[0], AMBER[1], AMBER[2], 0.52 * seams_a],
                );
                let pulse = (time_sec * 0.65 + (r * 6 + c) as f32 * 0.09).fract();
                batch.push_point(
                    p_front.lerp(p_back, pulse),
                    [
                        TEXT_PRIMARY[0],
                        TEXT_PRIMARY[1],
                        TEXT_PRIMARY[2],
                        0.92 * seams_a,
                    ],
                );
            }
        }
    }
}

/// 6. `c1-normalize-explode` (C1 2.2.2): Exploded `Player` -> `Player_Attributes` strata + key seams.
pub fn build_normalize_explode(split: &PlayerSplitStats, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -1.45, 4.4, 4.4, 0.7);
    let explode = p
        .explode
        .unwrap_or_else(|| smoothstep(0.4, 3.4, (p.time_sec + 1.0) % 6.4));
    let seams_a = smoothstep(0.25, 0.85, explode);
    let front_z = 1.65 * explode + 0.35 * (1.0 - explode);

    push_box_lit(
        batch,
        Vec3::new(0.0, 0.45, front_z),
        Vec3::new(2.55, 1.55, 0.07),
        SURFACE,
        0.85,
        0.7,
    );
    for r in 0..4usize {
        for c in 0..6usize {
            let x = -1.95 + (c as f32) * 0.78;
            let y = -0.60 + (r as f32) * 0.70;
            push_box_lit(
                batch,
                Vec3::new(x, y, front_z + 0.08),
                Vec3::new(0.28, 0.22, 0.07),
                AMBER,
                1.0,
                0.85,
            );
        }
    }

    let snaps = split.snapshots_per_player.clamp(1, 3) as usize;
    let colors = [BLUE, EMERALD, lerp_rgb(BLUE, AMBER, 0.35)];
    let focus_s = p.highlight_idx % snaps;
    for (s, &base_rgb) in colors.iter().take(snaps).enumerate() {
        let z = front_z - (0.35 + 1.18 * explode) * ((s + 1) as f32);
        let layer_rgb = if s == focus_s && p.highlight_idx > 0 {
            AMBER
        } else {
            base_rgb
        };
        push_explode_layer(
            front_z,
            z,
            layer_rgb,
            s == snaps - 1 && seams_a > 0.05,
            seams_a,
            p.time_sec,
            batch,
        );
    }
    batch.point_size = 9.5;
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

    fn max_radius(buf: &[f32]) -> f32 {
        buf.as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            .fold(0.0_f32, f32::max)
    }

    #[test]
    fn globe_and_two_engines_geometry_behavior() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let counts = db.league_match_counts();
        let mut batch = SceneBatch::new();

        let p_short = SceneParams {
            time_sec: 3.5,
            bar_scale: Some(0.2),
            ..SceneParams::default()
        };
        build_globe_leagues(&counts, &p_short, &mut batch);
        let r_short = max_radius(&batch.solid_tris);
        batch.clear();

        let p = SceneParams {
            time_sec: 3.5,
            ..SceneParams::default()
        };
        build_globe_leagues(&counts, &p, &mut batch);
        let (lo, hi) = buf_bounds(&batch.solid_tris);
        let spread = color_spread(&batch.solid_tris);
        assert!(hi[0] - lo[0] > 3.5 && hi[1] - lo[1] > 3.5 && hi[2] - lo[2] > 3.5);
        assert!(max_radius(&batch.solid_tris) > r_short + 0.5);
        assert!(spread[0] > 0.3 && spread[1] > 0.3 && spread[2] > 0.3);
        batch.clear();

        let sql = db.goals_per_season_sql(p.league_id);
        let py = db.goals_per_season_python(p.league_id);
        let p_sep = SceneParams {
            merge: Some(0.0),
            ..p.clone()
        };
        build_two_engines(&sql, &py, &p_sep, &mut batch);
        let (sep_lo, sep_hi) = buf_bounds(&batch.solid_tris);
        assert!(sep_lo[0] < -2.0 && sep_hi[0] > 2.0);
        assert!(batch
            .solid_tris
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .any(|v| v[0] < -1.5 && v[6] > v[8]));
        assert!(batch
            .solid_tris
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .any(|v| v[0] > 1.5 && v[8] > v[6]));
        batch.clear();

        let p_merged = SceneParams {
            merge: Some(1.0),
            ..p
        };
        build_two_engines(&sql, &py, &p_merged, &mut batch);
        let (m_lo, m_hi) = buf_bounds(&batch.solid_tris);
        assert!(m_hi[0] - m_lo[0] < (sep_hi[0] - sep_lo[0]) - 2.0);
        assert!(batch
            .points
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .any(|v| v[7] > v[6] && v[7] > v[8]));
    }

    #[test]
    fn globe_marker_projection_aligns_with_graticule_curves() {
        let mut batch = SceneBatch::new();
        let radius = 1.80_f32;
        push_globe_graticule(&mut batch, radius);
        let marker = globe_point(48.0, 7.0, radius);
        let hits = batch
            .lines
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .filter(|v| {
                let d = Vec3::new(v[0] - marker.x, v[1] - marker.y, v[2] - marker.z).len();
                d < 1e-4
            })
            .count();
        // Closed 48°N parallel emits 2 segment endpoints at lon=7°E (start of i=0 and end of i=47)
        // and the 7°E meridian emits 2 segment endpoints at lat=48°N (i=18->19 and i=19->20) => 4 hits.
        assert!(
            hits >= 4,
            "expected parallel+meridian intersection at (48°N, 7°E), got {hits}"
        );
    }

    #[test]
    fn schema_and_parquet_geometry_behavior() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let mut batch = SceneBatch::new();
        let mut p = SceneParams {
            time_sec: 3.5,
            ..SceneParams::default()
        };

        let schema = db.schema_summary();
        build_schema_graph(&schema, &p, &mut batch);
        let (lo, hi) = buf_bounds(&batch.solid_tris);
        let spread = color_spread(&batch.solid_tris);
        assert!(hi[0] - lo[0] > 3.5 && hi[2] - lo[2] > 3.5);
        assert!(spread[0] > 0.3 && spread[1] > 0.3 && spread[2] > 0.3);
        let base_tris = batch.solid_tris.clone();
        batch.clear();

        p.highlight_idx = 2;
        build_schema_graph(&schema, &p, &mut batch);
        assert_ne!(batch.solid_tris, base_tris);
        batch.clear();

        let cols = db.match_parquet_column_bytes();
        p.highlight_idx = 0;
        build_parquet_columns(&cols, &p, &mut batch);
        let (p_lo, p_hi) = buf_bounds(&batch.solid_tris);
        let projected_pts = batch.points.len();
        assert!(p_hi[1] - p_lo[1] > 2.0 && projected_pts > 0);
        batch.clear();

        p.query_all_cols = true;
        build_parquet_columns(&cols, &p, &mut batch);
        assert!(batch.points.len() > projected_pts * 2);
    }

    #[test]
    fn where_cloud_and_normalize_geometry_behavior() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let mut batch = SceneBatch::new();
        let mut p = SceneParams {
            time_sec: 3.5,
            ..SceneParams::default()
        };

        let filt = db.filter_matches_by_season(p.season_idx);
        let stride = (db.matches.len() / 2000).max(1);
        let sampled: Vec<u8> = db
            .matches
            .iter()
            .step_by(stride)
            .map(|m| m.season_idx)
            .collect();
        build_where_filter_cloud(&filt, &sampled, &p, &mut batch);
        assert_eq!(batch.glass_tris.len(), 12 * VERTEX_FLOATS);
        let p_spread = color_spread(&batch.points);
        assert!(p_spread[0] > 0.3 && p_spread[1] > 0.3);
        batch.clear();

        p.plane_sweep = Some(0.45);
        build_where_filter_cloud(&filt, &sampled, &p, &mut batch);
        let expected_x = -4.1 + 0.45 * 8.2;
        let plane_verts = &batch.glass_tris.as_chunks::<VERTEX_FLOATS>().0[6..12];
        assert!(plane_verts.iter().all(|v| (v[0] - expected_x).abs() < 1e-4));
        let mid_spread = color_spread(&batch.points);
        assert!(mid_spread[0] > 0.3 && mid_spread[1] > 0.3 && mid_spread[2] > 0.5);
        batch.clear();

        let split = db.player_attribute_split_stats();
        p.explode = Some(0.0);
        build_normalize_explode(&split, &p, &mut batch);
        let (_, z0_hi) = buf_bounds(&batch.solid_tris);
        assert!(batch.points.is_empty() && z0_hi[2] < 0.6);
        batch.clear();

        p.explode = Some(1.0);
        build_normalize_explode(&split, &p, &mut batch);
        let (_, z1_hi) = buf_bounds(&batch.solid_tris);
        let base_norm = batch.glass_tris.clone();
        assert!(!batch.points.is_empty() && z1_hi[2] > z0_hi[2] + 1.0);
        batch.clear();

        p.highlight_idx = 1;
        build_normalize_explode(&split, &p, &mut batch);
        assert_ne!(batch.glass_tris, base_norm);
    }
}
