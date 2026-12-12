//! Pure-Rust SE(2) exclusion physics, relic sampling, and analytical
//! ray-cylinder / pillar occlusion geometry (`Contracts 1 & 2`).

use crate::math3d::{clamp_f32, Xorshift64};

/// Arena half-extent (`R = 12.0`).
pub const ARENA_HALF: f32 = 12.0;

/// Radius of each of the 4 symmetric octagonal pillars (`r_pillar = 1.1`).
pub const PILLAR_RADIUS: f32 = 1.1;

/// Player collision radius (`r_player = 0.6`).
pub const PLAYER_RADIUS: f32 = 0.6;

/// Dracula boss collision radius (`r_boss = 1.0`).
pub const BOSS_RADIUS: f32 = 1.0;

/// Relic pickup radius (`r_pickup = 1.25`).
pub const RELIC_PICKUP_RADIUS: f32 = 1.25;

/// Shadow bat collision radius.
pub const BAT_RADIUS: f32 = 0.35;

/// Relic arena clamp (`[-10.5, 10.5]^2`).
pub const RELIC_BOUND: f32 = 10.5;

/// Minimum distance from any relic to any pillar (`r_pillar + r_player + 0.5 = 2.2`).
pub const RELIC_PILLAR_CLEAR: f32 = PILLAR_RADIUS + PLAYER_RADIUS + 0.5;

/// Minimum pairwise separation between spawned relics (`>= 2.0`).
pub const RELIC_PAIR_CLEAR: f32 = 2.0;

/// Maximum Sunlight Vanish Beam range (`40.0 > 33.94` arena diagonal).
pub const MAX_RANGE: f32 = 40.0;

/// Numerical tolerance for exclusion assertions (`1e-5`).
pub const EXCL_TOL: f32 = 1e-5;

/// Four symmetric gothic nave stone pillars at `(+-4.5, +-4.5)`.
pub const PILLARS: [(f32, f32); 4] = [(-4.5, -4.5), (4.5, -4.5), (-4.5, 4.5), (4.5, 4.5)];

/// Clamp `(x, z)` into `[-ARENA_HALF + r, ARENA_HALF - r]^2`.
#[must_use]
pub fn clamp_arena(x: f32, z: f32, r: f32) -> (f32, f32) {
    let lim = ARENA_HALF - r;
    (clamp_f32(x, -lim, lim), clamp_f32(z, -lim, lim))
}

fn dir_or_x(dx: f32, dz: f32, dist: f32) -> (f32, f32) {
    if dist < 1e-9 {
        (1.0, 0.0)
    } else {
        (dx / dist, dz / dist)
    }
}

/// Push `(px, pz)` out of circle `(cx, cz)` to `min_dist`, using `(1.0, 0.0)` when `dist < 1e-9`.
#[must_use]
pub fn push_out_of_circle(px: f32, pz: f32, cx: f32, cz: f32, min_dist: f32) -> (f32, f32) {
    let dx = px - cx;
    let dz = pz - cz;
    let dist = dx.hypot(dz);
    if dist >= min_dist {
        return (px, pz);
    }
    let (nx, nz) = dir_or_x(dx, dz, dist);
    (cx + nx * min_dist, cz + nz * min_dist)
}

/// Project entity `(x, z)` with radius `r` inside arena walls and outside all 4 pillars.
#[must_use]
pub fn project_entity(mut x: f32, mut z: f32, r: f32) -> (f32, f32) {
    let min_p = r + PILLAR_RADIUS;
    for _ in 0..3 {
        (x, z) = clamp_arena(x, z, r);
        for &(cx, cz) in &PILLARS {
            (x, z) = push_out_of_circle(x, z, cx, cz, min_p);
        }
        (x, z) = clamp_arena(x, z, r);
    }
    (x, z)
}

fn boss_clearance_ok(bx: f32, bz: f32) -> bool {
    let lim = ARENA_HALF - BOSS_RADIUS;
    if bx.abs() > lim + 1e-6 || bz.abs() > lim + 1e-6 {
        return false;
    }
    let min_p = BOSS_RADIUS + PILLAR_RADIUS - EXCL_TOL;
    PILLARS
        .iter()
        .all(|&(cx, cz)| (bx - cx).hypot(bz - cz) >= min_p)
}

fn corner_pinch_fallback(px: f32, pz: f32, bx: f32, bz: f32, min_pb: f32) -> (f32, f32) {
    let inward = (-px).atan2(-pz);
    let probe_r = min_pb + 0.05;
    let mut best = (bx, bz);
    let mut best_d2 = f32::INFINITY;
    for step in 0..16 {
        let ang = inward + (step as f32) * (std::f32::consts::TAU / 16.0);
        let cx = px + ang.sin() * probe_r;
        let cz = pz + ang.cos() * probe_r;
        if boss_clearance_ok(cx, cz) && (cx - px).hypot(cz - pz) >= min_pb {
            let d2 = (cx - bx) * (cx - bx) + (cz - bz) * (cz - bz);
            if d2 < best_d2 {
                best_d2 = d2;
                best = (cx, cz);
            }
        }
    }
    best
}

/// Mutual iterative SE(2) separation (`Contract 1`) with configurable iterations.
#[must_use]
pub fn resolve_player_and_boss_iters(
    player: (f32, f32),
    boss: (f32, f32),
    iters: usize,
) -> ((f32, f32), (f32, f32)) {
    let (mut px, mut pz) = project_entity(player.0, player.1, PLAYER_RADIUS);
    let (mut bx, mut bz) = project_entity(boss.0, boss.1, BOSS_RADIUS);
    let min_pb = PLAYER_RADIUS + BOSS_RADIUS;

    for _ in 0..iters {
        let dx = bx - px;
        let dz = bz - pz;
        let dist = dx.hypot(dz);
        if dist >= min_pb {
            break;
        }
        let (nx, nz) = dir_or_x(dx, dz, dist);
        let half = 0.5 * (min_pb - dist);
        (px, pz) = project_entity(px - nx * half, pz - nz * half, PLAYER_RADIUS);
        (bx, bz) = project_entity(bx + nx * half, bz + nz * half, BOSS_RADIUS);

        // If player was pinned against wall/pillar, Dracula yields inward for remaining overlap.
        let dx2 = bx - px;
        let dz2 = bz - pz;
        let dist2 = dx2.hypot(dz2);
        if dist2 < min_pb {
            let (nx2, nz2) = dir_or_x(dx2, dz2, dist2);
            (bx, bz) = project_entity(
                px + nx2 * (min_pb + 1e-4),
                pz + nz2 * (min_pb + 1e-4),
                BOSS_RADIUS,
            );
        }
    }

    if (bx - px).hypot(bz - pz) < min_pb - EXCL_TOL {
        (bx, bz) = corner_pinch_fallback(px, pz, bx, bz, min_pb);
    }

    ((px, pz), (bx, bz))
}

/// Mutual iterative SE(2) separation (`Contract 1`) where Dracula yields inward
/// whenever the player is pinned against an arena wall or pillar.
#[must_use]
pub fn resolve_player_and_boss(player: (f32, f32), boss: (f32, f32)) -> ((f32, f32), (f32, f32)) {
    resolve_player_and_boss_iters(player, boss, 8)
}

fn relic_valid(x: f32, z: f32, placed: &[(f32, f32)], count: usize) -> bool {
    if x.abs() > RELIC_BOUND || z.abs() > RELIC_BOUND {
        return false;
    }
    if PILLARS
        .iter()
        .any(|&(cx, cz)| (x - cx).hypot(z - cz) < RELIC_PILLAR_CLEAR)
    {
        return false;
    }
    placed[..count]
        .iter()
        .all(|&(rx, rz)| (x - rx).hypot(z - rz) >= RELIC_PAIR_CLEAR)
}

/// Sample 3 Sunlight Relic XZ coordinates with bounded random `trials` and deterministic fallback.
#[must_use]
pub fn sample_relic_positions_trials(rng: &mut Xorshift64, trials: usize) -> [(f32, f32); 3] {
    const FALLBACK: [(f32, f32); 3] = [(0.0, -7.5), (-7.5, 4.5), (7.5, 4.5)];
    let mut out = FALLBACK;
    for slot in 0..3 {
        let mut placed = false;
        for _ in 0..trials {
            let x = rng.range_f32(-RELIC_BOUND, RELIC_BOUND);
            let z = rng.range_f32(-RELIC_BOUND, RELIC_BOUND);
            if relic_valid(x, z, &out, slot) {
                out[slot] = (x, z);
                placed = true;
                break;
            }
        }
        if !placed {
            for candidate in FALLBACK {
                if relic_valid(candidate.0, candidate.1, &out, slot) {
                    out[slot] = candidate;
                    break;
                }
            }
        }
    }
    out
}

/// Sample 3 Sunlight Relic XZ coordinates satisfying Contract 1 clearance bounds.
#[must_use]
pub fn sample_relic_positions(rng: &mut Xorshift64) -> [(f32, f32); 3] {
    sample_relic_positions_trials(rng, 96)
}

/// Guarded analytical quadratic ray-circle solver (`Contract 2`).
///
/// Returns `None` when `Delta < 0 || t2 < 0` (missed or strictly behind player);
/// otherwise returns `if t1 >= 0.0 { Some(t1) } else { Some(t2) }` (guarding `c_q <= 0`).
#[must_use]
pub fn ray_circle(ox: f32, oz: f32, dx: f32, dz: f32, cx: f32, cz: f32, r: f32) -> Option<f32> {
    let fx = f64::from(dx);
    let fz = f64::from(dz);
    let len = fx.hypot(fz);
    if !len.is_finite() || len <= 1e-9 || r <= 0.0 {
        return None;
    }
    let ux = fx / len;
    let uz = fz / len;
    let mx = f64::from(ox) - f64::from(cx);
    let mz = f64::from(oz) - f64::from(cz);
    let b = mx * ux + mz * uz;
    let px = mx - b * ux;
    let pz = mz - b * uz;
    let rf = f64::from(r);
    let delta = rf * rf - (px * px + pz * pz);
    if delta < 0.0 {
        return None;
    }
    let root = delta.sqrt();
    let t1 = -b - root;
    let t2 = -b + root;
    if t2 < 0.0 {
        return None;
    }
    if t1 >= 0.0 {
        Some(t1 as f32)
    } else {
        Some(t2 as f32)
    }
}

/// Closest forward intersection distance with any of the 4 pillars.
#[must_use]
pub fn ray_nearest_pillar(ox: f32, oz: f32, dx: f32, dz: f32) -> Option<f32> {
    let mut best: Option<f32> = None;
    for &(cx, cz) in &PILLARS {
        if let Some(t) = ray_circle(ox, oz, dx, dz, cx, cz, PILLAR_RADIUS) {
            best = Some(best.map_or(t, |cur| cur.min(t)));
        }
    }
    best
}

/// Evaluate Contract 2 boss hit predicate and beam travel distance:
/// `ray_hits_boss <=> t_boss.is_some() && t_boss <= MAX_RANGE && t_pillar.map_or(true, |tp| t_boss < tp)`.
#[must_use]
pub fn ray_hits_boss(
    ox: f32,
    oz: f32,
    dx: f32,
    dz: f32,
    bx: f32,
    bz: f32,
) -> (bool, f32, Option<f32>) {
    let t_boss = ray_circle(ox, oz, dx, dz, bx, bz, BOSS_RADIUS);
    let t_pillar = ray_nearest_pillar(ox, oz, dx, dz);
    let hit = t_boss.is_some_and(|tb| tb <= MAX_RANGE && t_pillar.is_none_or(|tp| tb < tp));
    let beam_dist = if hit {
        t_boss.unwrap_or(MAX_RANGE)
    } else {
        t_pillar.unwrap_or(MAX_RANGE).min(MAX_RANGE)
    };
    (hit, beam_dist, t_boss)
}

/// Return index of the nearest pillar occluding segment `(ax, az) -> (bx, bz)` (if any).
#[must_use]
pub fn segment_occluding_pillar(ax: f32, az: f32, bx: f32, bz: f32, inflate: f32) -> Option<usize> {
    let dx = bx - ax;
    let dz = bz - az;
    let dist = dx.hypot(dz);
    if dist < 1e-6 {
        return None;
    }
    let ux = dx / dist;
    let uz = dz / dist;
    let mut best: Option<(usize, f32)> = None;
    for (idx, &(cx, cz)) in PILLARS.iter().enumerate() {
        if let Some(t) = ray_circle(ax, az, ux, uz, cx, cz, PILLAR_RADIUS + inflate) {
            if t < dist && best.is_none_or(|(_, bt)| t < bt) {
                best = Some((idx, t));
            }
        }
    }
    best.map(|(i, _)| i)
}

fn check_relic_invariants(relics: &[(f32, f32); 3], active: [bool; 3]) -> bool {
    for i in 0..3 {
        if !active[i] {
            continue;
        }
        let (rx, rz) = relics[i];
        if rx.abs() > RELIC_BOUND + EXCL_TOL || rz.abs() > RELIC_BOUND + EXCL_TOL {
            return false;
        }
        if PILLARS
            .iter()
            .any(|&(cx, cz)| (rx - cx).hypot(rz - cz) < RELIC_PILLAR_CLEAR - EXCL_TOL)
        {
            return false;
        }
    }
    true
}

/// Verify Contract 1 spatial exclusion bounds hold simultaneously.
#[must_use]
pub fn check_exclusion_invariants(
    px: f32,
    pz: f32,
    bx: f32,
    bz: f32,
    relics: &[(f32, f32); 3],
    active: &[bool; 3],
) -> bool {
    let p_lim = ARENA_HALF - PLAYER_RADIUS + EXCL_TOL;
    let b_lim = ARENA_HALF - BOSS_RADIUS + EXCL_TOL;
    if px.abs() > p_lim || pz.abs() > p_lim || bx.abs() > b_lim || bz.abs() > b_lim {
        return false;
    }
    let min_p = PLAYER_RADIUS + PILLAR_RADIUS - EXCL_TOL;
    let min_b = BOSS_RADIUS + PILLAR_RADIUS - EXCL_TOL;
    let pillars_ok = PILLARS
        .iter()
        .all(|&(cx, cz)| (px - cx).hypot(pz - cz) >= min_p && (bx - cx).hypot(bz - cz) >= min_b);
    if !pillars_ok || (px - bx).hypot(pz - bz) < PLAYER_RADIUS + BOSS_RADIUS - EXCL_TOL {
        return false;
    }
    check_relic_invariants(relics, *active)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutual_separation_handles_coincidence_and_wall_pillar_pinch() {
        // Exact coincidence falls back deterministically to (1.0, 0.0).
        let (p0, b0) = resolve_player_and_boss((0.0, 0.0), (0.0, 0.0));
        assert!(b0.0 > p0.0);
        assert!((b0.0 - p0.0).hypot(b0.1 - p0.1) >= PLAYER_RADIUS + BOSS_RADIUS - EXCL_TOL);

        // Corner pinch: player at extreme corner, boss overlapping -> boss yields inward.
        let (pc, bc) = resolve_player_and_boss((11.4, 11.4), (11.0, 11.0));
        assert!(pc.0 <= 11.4 + EXCL_TOL && pc.1 <= 11.4 + EXCL_TOL);
        assert!(bc.0 <= 11.0 + EXCL_TOL && bc.1 <= 11.0 + EXCL_TOL);
        assert!((bc.0 - pc.0).hypot(bc.1 - pc.1) >= PLAYER_RADIUS + BOSS_RADIUS - EXCL_TOL);

        // Pillar pinch: player pinned against pillar (4.5, 4.5), boss directly behind.
        let (pp, bp) = resolve_player_and_boss((4.5 + 1.7, 4.5), (4.5 + 1.8, 4.5));
        assert!((pp.0 - 4.5).hypot(pp.1 - 4.5) >= PLAYER_RADIUS + PILLAR_RADIUS - EXCL_TOL);
        assert!((bp.0 - 4.5).hypot(bp.1 - 4.5) >= BOSS_RADIUS + PILLAR_RADIUS - EXCL_TOL);
        assert!((bp.0 - pp.0).hypot(bp.1 - pp.1) >= PLAYER_RADIUS + BOSS_RADIUS - EXCL_TOL);

        // Coincident push_out_of_circle + corner fallback & clearance predicates directly exercised.
        assert_eq!(push_out_of_circle(4.5, 4.5, 4.5, 4.5, 1.7), (6.2, 4.5));
        assert!(!boss_clearance_ok(12.0, 0.0));
        assert!(!boss_clearance_ok(4.5, 4.5));
        let fb = corner_pinch_fallback(11.4, 11.4, 11.0, 11.0, PLAYER_RADIUS + BOSS_RADIUS);
        assert!(boss_clearance_ok(fb.0, fb.1));
        assert!((fb.0 - 11.4).hypot(fb.1 - 11.4) >= PLAYER_RADIUS + BOSS_RADIUS - EXCL_TOL);
        let fb2 = resolve_player_and_boss_iters((11.4, 11.4), (11.0, 11.0), 0);
        assert!(boss_clearance_ok(fb2.1 .0, fb2.1 .1));
        assert!(
            (fb2.1 .0 - fb2.0 .0).hypot(fb2.1 .1 - fb2.0 .1)
                >= PLAYER_RADIUS + BOSS_RADIUS - EXCL_TOL
        );
        assert!(!relic_valid(11.0, 0.0, &[], 0));
        let det_relics = sample_relic_positions_trials(&mut Xorshift64::new(1), 0);
        assert_eq!(det_relics, [(0.0, -7.5), (-7.5, 4.5), (7.5, 4.5)]);
    }

    #[test]
    fn relic_sampler_satisfies_bounds_and_pairwise_clearance() {
        let mut rng = Xorshift64::new(202_691);
        for _ in 0..10 {
            let relics = sample_relic_positions(&mut rng);
            assert!(check_exclusion_invariants(
                0.0,
                9.5,
                0.0,
                -8.0,
                &relics,
                &[true, true, true]
            ));
            for i in 0..3 {
                for j in (i + 1)..3 {
                    assert!(
                        (relics[i].0 - relics[j].0).hypot(relics[i].1 - relics[j].1)
                            >= RELIC_PAIR_CLEAR - EXCL_TOL
                    );
                }
            }
        }
        // Invariants reject invalid player/boss/relic states cleanly.
        let ok_relics = [(0.0, -7.5), (-7.5, 4.5), (7.5, 4.5)];
        assert!(!check_exclusion_invariants(
            11.8,
            0.0,
            0.0,
            0.0,
            &ok_relics,
            &[false, false, false]
        ));
        assert!(!check_exclusion_invariants(
            4.5,
            4.5,
            0.0,
            0.0,
            &ok_relics,
            &[false, false, false]
        ));
        assert!(!check_exclusion_invariants(
            0.0,
            0.0,
            4.5,
            4.5,
            &ok_relics,
            &[false, false, false]
        ));
        assert!(!check_exclusion_invariants(
            0.0,
            0.0,
            0.5,
            0.0,
            &ok_relics,
            &[false, false, false]
        ));
        assert!(!check_exclusion_invariants(
            0.0,
            0.0,
            0.0,
            -8.0,
            &[(11.0, 0.0), ok_relics[1], ok_relics[2]],
            &[true, false, false]
        ));
        assert!(!check_exclusion_invariants(
            0.0,
            0.0,
            0.0,
            -8.0,
            &[(4.5, 4.5), ok_relics[1], ok_relics[2]],
            &[true, false, false]
        ));
    }

    #[test]
    fn ray_circle_and_pillar_occlusion_match_contract2() {
        // Invalid ray direction or radius returns None.
        assert!(ray_circle(0.0, 0.0, 0.0, 0.0, 0.0, -5.0, 1.0).is_none());
        assert!(ray_circle(0.0, 0.0, 0.0, -1.0, 0.0, -5.0, 0.0).is_none());

        // Miss (delta < 0) and behind player (t2 < 0) return None.
        assert!(ray_circle(0.0, 0.0, 0.0, -1.0, 5.0, -5.0, 1.0).is_none());
        assert!(ray_circle(0.0, 0.0, 0.0, -1.0, 0.0, 5.0, 1.0).is_none());

        // Entry root surface residual < 1e-5.
        let t = ray_circle(0.0, 8.0, 1.2, -12.0, 1.0, -4.0, BOSS_RADIUS).expect("hit");
        let len = 1.2_f32.hypot(-12.0);
        let hx = 1.2 / len * t;
        let hz = 8.0 + (-12.0 / len) * t;
        let residual = ((hx - 1.0).hypot(hz + 4.0) - BOSS_RADIUS).abs();
        assert!(residual < 1e-5, "residual={residual}");

        // Cross-arena grazing rays stay strictly < 1e-5 surface residual (no f32 cancellation).
        let (ox, oz) = (11.4_f32, 11.4_f32);
        let (cx, cz) = (-11.0_f32, -11.0_f32);
        let base = f64::from(cz - oz).atan2(f64::from(cx - ox));
        let half = (f64::from(BOSS_RADIUS) / f64::from(ox - cx).hypot(f64::from(oz - cz))).asin();
        for step in 1..=200 {
            let ang = base + half - f64::from(step) * 1e-5;
            let dx = ang.cos() as f32;
            let dz = ang.sin() as f32;
            let tg = ray_circle(ox, oz, dx, dz, cx, cz, BOSS_RADIUS).expect("grazing hit");
            let dlen = dx.hypot(dz);
            let gx = ox + (dx / dlen) * tg;
            let gz = oz + (dz / dlen) * tg;
            let gres = ((gx - cx).hypot(gz - cz) - BOSS_RADIUS).abs();
            assert!(gres < 1e-5);
        }

        // Interior origin (c_q <= 0): returns positive exit root t2 instead of negative t1.
        let t_exit = ray_circle(0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0).expect("exit");
        assert!((t_exit - 1.0).abs() < 1e-5);

        // Unobstructed vs pillar-occluded boss hit.
        let (hit_clear, dist_clear, _) = ray_hits_boss(0.0, 9.0, 0.0, -1.0, 0.0, -5.0);
        assert!(hit_clear);
        assert!((dist_clear - 13.0).abs() < 1e-4);

        let (hit_blocked, dist_blocked, _) = ray_hits_boss(-4.5, 9.0, 0.0, -1.0, -4.5, -8.0);
        assert!(!hit_blocked);
        assert!((dist_blocked - (4.5 - PILLAR_RADIUS)).abs() < 1e-4);

        assert_eq!(
            segment_occluding_pillar(-4.5, 9.0, -4.5, -8.0, 0.0),
            Some(2)
        );
        assert_eq!(segment_occluding_pillar(0.0, 9.0, 0.0, -8.0, 0.0), None);
        assert_eq!(segment_occluding_pillar(0.0, 0.0, 0.0, 0.0, 0.0), None);
    }
}

#[cfg(test)]
mod clamp_arena_limit_pins {
    use super::*;

    #[test]
    fn clamp_arena_limit_is_arena_half_minus_radius() {
        // r = 0.6 gives limit 12.0 - 0.6 = 11.4.
        let (x_hi, z_hi) = clamp_arena(11.86, 0.5, 0.6);
        assert!((x_hi - 11.4).abs() < 1e-4, "x_hi={x_hi}");
        assert!((z_hi - 0.5).abs() < 1e-4, "z_hi={z_hi}");
        let (x_in, z_in) = clamp_arena(10.94, 0.5, 0.6);
        assert!((x_in - 10.94).abs() < 1e-4, "x_in={x_in}");
        assert!((z_in - 0.5).abs() < 1e-4, "z_in={z_in}");
        let (x_lo, z_lo) = clamp_arena(-11.86, 0.5, 0.6);
        assert!((x_lo + 11.4).abs() < 1e-4, "x_lo={x_lo}");
        assert!((z_lo - 0.5).abs() < 1e-4, "z_lo={z_lo}");
    }
}
