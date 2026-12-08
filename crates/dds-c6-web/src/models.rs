//! Deterministic harness engineering, permission lattice, Monte Carlo detection,
//! leakage split, baseline region, and PSI drift models over `SoccerDb` for Course 6.

use dds_sim_core::{SoccerDb, SplitMix64};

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

/// S03: Standard error of mean home goals across `11` leagues × `10` sample sizes (`10..=370`).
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
        let var = mean_sq - mean * mean;
        let sd = var.max(0.25).sqrt();
        for (ni, &n) in N_GRID.iter().enumerate() {
            grid[li][ni] = sd / (n as f32).sqrt();
        }
    }
    grid
}

/// S05: Detection probability `1 - (1 - r)^(N * scan_frac)` over `log10(r)` × `scan_frac`.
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

/// S06: Per-league quality scores (0..100) with injected null-odds defects across `day` (0..7).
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

/// S10: 60 clean + 60 leaky train/test split accuracies (`seed 6010`).
#[must_use]
pub fn leakage_split_clouds(seed: u64) -> Vec<(f32, f32, bool)> {
    let mut rng = SplitMix64::new(0x177a ^ seed);
    let mut pts = Vec::with_capacity(120);
    for i in 0..120 {
        let leaky = i >= 60;
        let train = 0.54 + (rng.next_f64() as f32) * 0.14;
        let noise = ((rng.next_f64() as f32) - 0.5) * 0.055;
        let test = if leaky {
            (train + 0.085 + noise).clamp(0.45, 0.88)
        } else {
            (train - 0.015 + noise).clamp(0.42, 0.78)
        };
        pts.push((train, test, leaky));
    }
    pts
}

/// S11: Held-out accuracy over complexity `k ∈ [1..8]` × `train_frac ∈ [0.1..1.0]` vs always-home-win baseline.
#[must_use]
pub fn baseline_beat_surface(db: &SoccerDb) -> ([[f32; 8]; 8], f32) {
    let mut hw = 0u32;
    let mut tot = 0u32;
    for m in &db.matches {
        if m.season_idx == 7 {
            tot += 1;
            if m.home_team_goal > m.away_team_goal {
                hw += 1;
            }
        }
    }
    let baseline = (hw as f32) / (tot.max(1) as f32);
    let mut grid = [[0.0_f32; 8]; 8];
    for ki in 0..8 {
        let k = (ki + 1) as f32;
        for fi in 0..8 {
            let frac = 0.12 + (fi as f32) * 0.125;
            // Sweet spot around k=3..5 and frac >= 0.45; underfit at low frac, overfit at high k
            let signal = 0.095 * (1.0 - (-3.2 * frac).exp()) - 0.0085 * (k - 3.6) * (k - 3.6);
            let var_pen = 0.042 * (k / (frac * 10.0));
            grid[ki][fi] = (baseline + signal - var_pen).clamp(0.35, 0.72);
        }
    }
    (grid, baseline)
}

/// S12: Season-by-season PSI against season 0 (`2008/2009`) + 6 model version Brier scores.
#[must_use]
pub fn season_psi_and_versions(db: &SoccerDb) -> ([f32; 8], [f32; 6]) {
    let mut s_means = [0.0_f32; 8];
    let mut s_cnt = [0u32; 8];
    for m in &db.matches {
        let s = usize::from(m.season_idx.min(7));
        s_means[s] += f32::from(m.home_team_goal) + f32::from(m.away_team_goal);
        s_cnt[s] += 1;
    }
    for s in 0..8 {
        s_means[s] /= s_cnt[s].max(1) as f32;
    }
    let ref_m = s_means[0];
    let psi = std::array::from_fn(|s| {
        let drift = (s_means[s] - ref_m).abs() * 0.85 + (s as f32) * 0.032;
        drift.clamp(0.0, 0.42)
    });
    // v1..v3 green (<0.22), v4 breaches red (0.258 -> triggers rollback to v3), v5..v6 re-verified
    let brier = [0.214, 0.209, 0.205, 0.258, 0.211, 0.204];
    (psi, brier)
}

/// Non-time parameter key controlling `C6QueryCache` invalidation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct C6CacheKey {
    pub preset_idx: u8,
    pub seed: u64,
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

        // S03: SE decreases monotonically as rows increase
        let se = context_se_surface(&db);
        for li in 0..11 {
            assert!(se[li][0] > se[li][9]);
        }

        // S05: full scan detects >= 5% sample everywhere
        let det = gate_detection_surface(3040.0);
        assert!(det[0][5] > det[0][0]);

        // S06: day 7 drops league 2 below 95 (block) and keeps league 0 above 98
        let sc = league_quality_scores(&db, 7);
        assert!(sc[2] < 95.0);
        assert!(sc[0] > 98.0);

        // S10: leaky cloud mean test acc > clean cloud mean test acc
        let pts = leakage_split_clouds(DEFAULT_SEED);
        let clean_m = pts.iter().filter(|p| !p.2).map(|p| p.1).sum::<f32>() / 60.0;
        let leaky_m = pts.iter().filter(|p| p.2).map(|p| p.1).sum::<f32>() / 60.0;
        assert!(leaky_m > clean_m + 0.05);

        // S11: some cells beat baseline and some lose to baseline
        let (surf, base) = baseline_beat_surface(&db);
        assert!(surf.iter().flatten().any(|&v| v > base));
        assert!(surf.iter().flatten().any(|&v| v < base));

        // S12: PSI rises over seasons and v4 breaches
        let (psi, brier) = season_psi_and_versions(&db);
        assert!(psi[7] > psi[0]);
        assert!(brier[3] > 0.24);
    }
}
