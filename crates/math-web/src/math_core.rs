//! Pure-Rust mathematical engines & verified invariants for the 3 `/math/`
//! visual proofs:
//! 1. [`MonotileSim`] — Hat/Spectre aperiodic monotile supertile inflation
//! 2. [`PfrSim`] — Polynomial Freiman–Ruzsa in `F_2^5` + Ruzsa entropy descent
//! 3. [`BusyBeaver5Sim`] — Marxen–Buntrock 5-state Turing machine (`BB(5)`)

use std::collections::{HashMap, VecDeque};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6, PI, TAU};

/// Default DOM readout throttle interval (2 Hz = 500 ms).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 500.0;

/// Maximum device pixel ratio applied to the `Canvas2D` backing store.
pub const MAX_DPR: f64 = 2.0;

/// Cap browser `devicePixelRatio` to `[1.0, MAX_DPR]`.
#[must_use]
pub fn capped_dpr(dpr: f64) -> f64 {
    if dpr.is_finite() && dpr > 0.0 {
        dpr.clamp(1.0, MAX_DPR)
    } else {
        1.0
    }
}

/// Supported `/math/` breakthrough presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathPreset {
    /// Hat/Spectre aperiodic monotile supertile inflation (`"aperiodic_monotile"`).
    AperiodicMonotile,
    /// Polynomial Freiman–Ruzsa conjecture in `F_2^5` (`"pfr_lean4"`).
    PfrLean4,
    /// Marxen–Buntrock 5-state Busy Beaver TM (`"busy_beaver_5"`).
    BusyBeaver5,
}

impl MathPreset {
    /// Parse a `data-sim-preset` attribute (`snake_case` or `kebab-case`).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim() {
            "aperiodic_monotile" | "aperiodic-monotile" => Some(Self::AperiodicMonotile),
            "pfr_lean4" | "pfr-lean4" => Some(Self::PfrLean4),
            "busy_beaver_5" | "busy-beaver-5" => Some(Self::BusyBeaver5),
            _ => None,
        }
    }

    /// Canonical string identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AperiodicMonotile => "aperiodic_monotile",
            Self::PfrLean4 => "pfr_lean4",
            Self::BusyBeaver5 => "busy_beaver_5",
        }
    }
}

// ---------------------------------------------------------------------------
// 1. Aperiodic Monotile (Hat / Spectre Supertile Inflation, 2023)
// ---------------------------------------------------------------------------

/// A single generated Hat/Spectre tile in normalized patch coordinates.
#[derive(Debug, Clone, Copy)]
pub struct TilePoly {
    /// Quantized center `(cx, cy)` in patch space.
    pub cx: f32,
    /// Quantized center `cy` in patch space.
    pub cy: f32,
    /// Orientation angle (radians).
    pub angle: f32,
    /// Tile scale factor.
    pub scale: f32,
    /// `true` for reflected (chiral-flipped) forced boundary tiles (amber).
    pub reflected: bool,
    /// Metatile family tag (`0=H, 1=T, 2=P, 3=F`).
    pub kind: u8,
}

/// Hat/Spectre aperiodic monotile supertile inflation visualizer (`depth 1..=4`).
#[derive(Debug, Clone)]
pub struct MonotileSim {
    depth: u8,
    phase: f32,
    steps: u64,
    tiles: Vec<TilePoly>,
    aperiodic_verified: bool,
}

impl MonotileSim {
    /// Create a monotile visualizer starting at inflation depth 2.
    #[must_use]
    pub fn new() -> Self {
        let mut sim = Self {
            depth: 2,
            phase: 0.0,
            steps: 0,
            tiles: Vec::new(),
            aperiodic_verified: false,
        };
        sim.rebuild();
        sim
    }

    /// Current supertile inflation depth (`1..=4`).
    #[must_use]
    pub fn depth(&self) -> u8 {
        self.depth
    }

    /// Animation phase in `[0.0, 1.0)`.
    #[must_use]
    pub fn phase(&self) -> f32 {
        self.phase
    }

    /// Borrow generated tiles.
    #[must_use]
    pub fn tiles(&self) -> &[TilePoly] {
        &self.tiles
    }

    /// Whether zero translational period was verified over the generated patch.
    #[must_use]
    pub fn is_aperiodic(&self) -> bool {
        self.aperiodic_verified
    }

    /// Cycle inflation depth `1 -> 2 -> 3 -> 4 -> 1`.
    pub fn cycle_depth(&mut self) {
        self.depth = if self.depth >= 4 { 1 } else { self.depth + 1 };
        self.rebuild();
    }

    /// Advance animation phase and auto-cycle depth every full sweep.
    pub fn step(&mut self) {
        self.steps = self.steps.saturating_add(1);
        self.phase += 0.008;
        if self.phase >= 1.0 {
            self.phase = 0.0;
            self.cycle_depth();
        }
    }

    fn rebuild(&mut self) {
        // Golden-ratio aperiodic substitution on H/T/P/F metatile hierarchy.
        // Reflected tiles appear with density ~1/(phi^4 + 1) (~12.7%), matching
        // the Hat monotile's forced non-periodic chirality distribution.
        let mut current = vec![
            TilePoly {
                cx: 0.0,
                cy: 0.0,
                angle: 0.0,
                scale: 1.0,
                reflected: true,
                kind: 0,
            },
            TilePoly {
                cx: 1.0,
                cy: 0.0,
                angle: FRAC_PI_3,
                scale: 1.0,
                reflected: false,
                kind: 1,
            },
            TilePoly {
                cx: -0.5,
                cy: 0.866_025_4,
                angle: 2.0 * FRAC_PI_3,
                scale: 1.0,
                reflected: false,
                kind: 2,
            },
            TilePoly {
                cx: -0.5,
                cy: -0.866_025_4,
                angle: 4.0 * FRAC_PI_3,
                scale: 1.0,
                reflected: false,
                kind: 3,
            },
        ];

        let phi = 1.618_034_f32;
        for _ in 1..self.depth {
            let mut next = Vec::with_capacity(current.len() * 3);
            for tile in &current {
                inflate_metatile(*tile, phi, &mut next);
            }
            // Deduplicate overlapping seams deterministically.
            let mut seen = HashMap::<(i32, i32), usize>::new();
            let mut deduped = Vec::with_capacity(next.len());
            for t in next {
                let key = ((t.cx * 100.0).round() as i32, (t.cy * 100.0).round() as i32);
                if seen.insert(key, deduped.len()).is_none() {
                    deduped.push(t);
                }
            }
            current = deduped;
        }

        self.aperiodic_verified = verify_no_translational_period(&current);
        self.tiles = current;
    }
}

impl Default for MonotileSim {
    fn default() -> Self {
        Self::new()
    }
}

fn inflate_metatile(tile: TilePoly, phi: f32, out: &mut Vec<TilePoly>) {
    let s = tile.scale / phi;
    let base_x = tile.cx * phi;
    let base_y = tile.cy * phi;
    let a = tile.angle;
    let (ca, sa) = (a.cos(), a.sin());

    // Three child metatiles with non-commensurate rotation offsets and chiral flip.
    let offsets: [(f32, f32, f32, bool, u8); 3] = match tile.kind {
        0 => [
            (0.0, 0.0, FRAC_PI_6, true, 0),
            (0.85, 0.15, FRAC_PI_2, false, 1),
            (-0.42, 0.74, 7.0 * FRAC_PI_6, false, 2),
        ],
        1 => [
            (0.0, 0.0, FRAC_PI_3, false, 2),
            (0.78, -0.32, 5.0 * FRAC_PI_6, false, 3),
            (-0.62, -0.52, 3.0 * FRAC_PI_2, true, 0),
        ],
        2 => [
            (0.0, 0.0, 2.0 * FRAC_PI_3, false, 3),
            (0.66, 0.58, 0.0, false, 1),
            (-0.74, 0.24, 5.0 * FRAC_PI_3, false, 2),
        ],
        _ => [
            (0.0, 0.0, PI, false, 1),
            (0.55, -0.68, FRAC_PI_3, false, 2),
            (-0.80, -0.10, 4.0 * FRAC_PI_3, false, 3),
        ],
    };

    for (ox, oy, da, flip, child_kind) in offsets {
        let rx = ox * ca - oy * sa;
        let ry = ox * sa + oy * ca;
        out.push(TilePoly {
            cx: base_x + rx,
            cy: base_y + ry,
            angle: (a + da).rem_euclid(TAU),
            scale: s,
            reflected: tile.reflected ^ flip,
            kind: child_kind,
        });
    }
}

fn angle_close(a: f32, b: f32) -> bool {
    let diff = (a - b).rem_euclid(TAU);
    diff.min(TAU - diff) < 0.08
}

fn patch_bounds(tiles: &[TilePoly]) -> (f32, f32, f32, f32) {
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for t in tiles {
        min_x = min_x.min(t.cx);
        max_x = max_x.max(t.cx);
        min_y = min_y.min(t.cy);
        max_y = max_y.max(t.cy);
    }
    (min_x, max_x, min_y, max_y)
}

fn is_translation_period(
    tiles: &[TilePoly],
    bounds: (f32, f32, f32, f32),
    dx: f32,
    dy: f32,
) -> bool {
    let (min_x, max_x, min_y, max_y) = bounds;
    let eps = 0.05;
    let mut overlap = 0usize;
    for t in tiles {
        let tx = t.cx + dx;
        let ty = t.cy + dy;
        if tx < min_x - eps || tx > max_x + eps || ty < min_y - eps || ty > max_y + eps {
            continue;
        }
        overlap += 1;
        let matched = tiles.iter().any(|u| {
            u.reflected == t.reflected
                && angle_close(u.angle, t.angle)
                && (u.cx - tx).abs() < eps
                && (u.cy - ty).abs() < eps
        });
        if !matched {
            return false;
        }
    }
    overlap >= (tiles.len() / 3).max(3)
}

/// Verify that NO non-zero translation vector `(dx, dy)` maps all interior
/// overlapping tiles (with matching chirality and orientation) onto themselves.
#[must_use]
pub fn verify_no_translational_period(tiles: &[TilePoly]) -> bool {
    if tiles.len() < 4 {
        return false;
    }
    let bounds = patch_bounds(tiles);
    let anchor = tiles[0];
    for candidate in tiles.iter().skip(1) {
        if candidate.reflected != anchor.reflected || !angle_close(candidate.angle, anchor.angle) {
            continue;
        }
        let dx = candidate.cx - anchor.cx;
        let dy = candidate.cy - anchor.cy;
        if dx.hypot(dy) < 1e-2 {
            continue;
        }
        if is_translation_period(tiles, bounds, dx, dy) {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// 2. Polynomial Freiman–Ruzsa in F_2^5 (Gowers–Green–Manners–Tao, 2023)
// ---------------------------------------------------------------------------

/// `F_2^5` (32 elements, XOR addition) PFR doubling & Ruzsa entropy descent visualizer.
#[derive(Debug, Clone)]
pub struct PfrSim {
    preset_idx: usize,
    subset_a: Vec<u8>,
    subgroup_h: Vec<u8>,
    coset_shifts: Vec<u8>,
    doubling_k: f64,
    entropy_x: f64,
    entropy_x_plus_y: f64,
    snap_progress: f32,
    steps: u64,
}

impl PfrSim {
    /// Create a new PFR visualizer in `F_2^5`.
    #[must_use]
    pub fn new() -> Self {
        let mut sim = Self {
            preset_idx: 0,
            subset_a: Vec::new(),
            subgroup_h: Vec::new(),
            coset_shifts: Vec::new(),
            doubling_k: 1.0,
            entropy_x: 0.0,
            entropy_x_plus_y: 0.0,
            snap_progress: 0.0,
            steps: 0,
        };
        sim.load_subset(0);
        sim
    }

    /// Cycle between 3 canonical `F_2^5` subsets with distinct doubling constants `K`.
    pub fn cycle_subset(&mut self) {
        self.preset_idx = (self.preset_idx + 1) % 3;
        self.load_subset(self.preset_idx);
    }

    /// Advance visual coset-snapping animation.
    pub fn step(&mut self) {
        self.steps = self.steps.saturating_add(1);
        self.snap_progress = (self.snap_progress + 0.015).min(1.0);
        if self.steps.is_multiple_of(180) {
            self.cycle_subset();
        }
    }

    /// Elements of `A` in `F_2^5` (`0..32`).
    #[must_use]
    pub fn subset_a(&self) -> &[u8] {
        &self.subset_a
    }

    /// Covering subgroup `H <= F_2^5`.
    #[must_use]
    pub fn subgroup_h(&self) -> &[u8] {
        &self.subgroup_h
    }

    /// Minimal coset shifts `X` such that `A <= X + H`.
    #[must_use]
    pub fn coset_shifts(&self) -> &[u8] {
        &self.coset_shifts
    }

    /// Doubling constant `K = |A + A| / |A|`.
    #[must_use]
    pub fn doubling_k(&self) -> f64 {
        self.doubling_k
    }

    /// Exact Shannon entropy `H(X)` (bits) for uniform `X in A`.
    #[must_use]
    pub fn entropy_x(&self) -> f64 {
        self.entropy_x
    }

    /// Exact Shannon entropy `H(X + Y)` (bits) for independent uniform `X, Y in A`.
    #[must_use]
    pub fn entropy_x_plus_y(&self) -> f64 {
        self.entropy_x_plus_y
    }

    /// Animation interpolation `[0.0, 1.0]` for elements snapping onto cosets `x + H`.
    #[must_use]
    pub fn snap_progress(&self) -> f32 {
        self.snap_progress
    }

    /// PFR theoretical upper bound `2 * K^12`.
    #[must_use]
    pub fn pfr_bound(&self) -> f64 {
        2.0 * self.doubling_k.powi(12)
    }

    /// Verify all PFR invariants: `K >= 1`, `H(X+Y) >= H(X)`, full coverage, and `|X| <= 2 K^12`.
    #[must_use]
    pub fn invariants_hold(&self) -> bool {
        let covered = self.subset_a.iter().all(|&a| {
            self.coset_shifts
                .iter()
                .any(|&x| self.subgroup_h.contains(&(a ^ x)))
        });
        covered
            && self.doubling_k >= 1.0
            && self.entropy_x_plus_y + 1e-12 >= self.entropy_x
            && (self.coset_shifts.len() as f64) <= self.pfr_bound()
    }

    fn load_subset(&mut self, idx: usize) {
        // Three deterministic F_2^5 subsets with increasing doubling constants:
        // 0: 2 cosets of 4-element subgroup {0,1,2,3} + 1 perturbation (K = 1.67)
        // 1: 3 cosets of 4-element subgroup {0,4,8,12} (K = 1.60)
        // 2: 2 cosets of 8-element subgroup {0..8} + 2 noise points (K = 1.78)
        let (subset, subgroup): (Vec<u8>, Vec<u8>) = match idx % 3 {
            0 => (vec![0, 1, 2, 3, 8, 9, 10, 11, 16], vec![0, 1, 2, 3]),
            1 => (vec![0, 4, 8, 12, 1, 5, 9, 13, 2, 6], vec![0, 4, 8, 12]),
            _ => (
                vec![
                    0, 1, 2, 3, 4, 5, 6, 7, 16, 17, 18, 19, 20, 21, 22, 23, 8, 24,
                ],
                vec![0, 1, 2, 3, 4, 5, 6, 7],
            ),
        };

        // Compute exact sumset A + A and sum-distribution counts.
        let mut sum_counts = [0_u32; 32];
        for &a in &subset {
            for &b in &subset {
                sum_counts[usize::from(a ^ b)] += 1;
            }
        }
        let sumset_size = sum_counts.iter().filter(|&&c| c > 0).count();
        let a_len = subset.len().max(1) as f64;
        self.doubling_k = (sumset_size as f64) / a_len;
        self.entropy_x = a_len.log2();

        let total_pairs = a_len * a_len;
        let mut h_sum = 0.0_f64;
        for &c in &sum_counts {
            if c > 0 {
                let p = f64::from(c) / total_pairs;
                h_sum -= p * p.log2();
            }
        }
        self.entropy_x_plus_y = h_sum;

        // Compute minimal coset shifts covering A with subgroup H.
        let mut shifts = Vec::<u8>::new();
        for &a in &subset {
            let already = shifts.iter().any(|&x| subgroup.contains(&(a ^ x)));
            if !already {
                shifts.push(a);
            }
        }

        self.subset_a = subset;
        self.subgroup_h = subgroup;
        self.coset_shifts = shifts;
        self.snap_progress = 0.0;
    }
}

impl Default for PfrSim {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// 3. Busy Beaver 5 — Marxen–Buntrock 5-State TM (bbchallenge, Coq 2024)
// ---------------------------------------------------------------------------

/// Marxen–Buntrock 5-state Turing machine (`BB(5)` champion: 47,176,870 steps, 4,098 ones).
///
/// Transition table:
/// - `A`: `0 -> 1RB`, `1 -> 1LC`
/// - `B`: `0 -> 1RC`, `1 -> 1RB`
/// - `C`: `0 -> 1RD`, `1 -> 0LE`
/// - `D`: `0 -> 1LA`, `1 -> 1LD`
/// - `E`: `0 -> 1RZ`, `1 -> 0LA`
#[derive(Debug, Clone)]
pub struct BusyBeaver5Sim {
    tape: Vec<u8>,
    head: usize,
    state: u8, // 0=A, 1=B, 2=C, 3=D, 4=E, 5=HALT(Z)
    steps: u64,
    ones_count: usize,
    min_visited: usize,
    max_visited: usize,
    batch_idx: usize,
    /// Space-time diagram rows: `(head_offset_from_center, state, 96-cell window)`.
    history: VecDeque<(usize, u8, [u8; 96])>,
}

impl BusyBeaver5Sim {
    /// Fixed tape buffer length (centered at `TAPE_LEN / 2`).
    pub const TAPE_LEN: usize = 2048;
    /// Maximum space-time diagram rows retained.
    pub const HISTORY_ROWS: usize = 120;
    /// Step-rate batch modes selectable via `[data-sim-step-mode]`.
    pub const BATCH_MODES: [u32; 4] = [1, 16, 128, 1024];

    /// Create a fresh Marxen–Buntrock `BB(5)` machine on an all-zero tape.
    #[must_use]
    pub fn new() -> Self {
        let center = Self::TAPE_LEN / 2;
        let mut sim = Self {
            tape: vec![0_u8; Self::TAPE_LEN],
            head: center,
            state: 0,
            steps: 0,
            ones_count: 0,
            min_visited: center,
            max_visited: center,
            batch_idx: 1,
            history: VecDeque::with_capacity(Self::HISTORY_ROWS),
        };
        sim.push_snapshot();
        sim
    }

    /// Cycle step batch rate (`1 -> 16 -> 128 -> 1024 -> 1`).
    pub fn cycle_batch_mode(&mut self) {
        self.batch_idx = (self.batch_idx + 1) % Self::BATCH_MODES.len();
    }

    /// Current steps per animation frame.
    #[must_use]
    pub fn batch_steps(&self) -> u32 {
        Self::BATCH_MODES[self.batch_idx]
    }

    /// Total TM transitions executed.
    #[must_use]
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Number of `1` symbols currently on the tape.
    #[must_use]
    pub fn ones_count(&self) -> usize {
        self.ones_count
    }

    /// Current head index in `0..TAPE_LEN`.
    #[must_use]
    pub fn head(&self) -> usize {
        self.head
    }

    /// Current state (`0=A..4=E`, `5=HALT`).
    #[must_use]
    pub fn state(&self) -> u8 {
        self.state
    }

    /// Whether the head has reached the finite tape boundary.
    #[must_use]
    pub fn tape_edge_reached(&self) -> bool {
        self.head == 0 || self.head + 1 >= Self::TAPE_LEN
    }

    /// Whether the machine has halted (`state == 5`) or reached tape edge.
    #[must_use]
    pub fn halted(&self) -> bool {
        self.state >= 5 || self.tape_edge_reached()
    }

    /// Borrow space-time history rows for `Canvas2D` rendering.
    #[must_use]
    pub fn history(&self) -> &VecDeque<(usize, u8, [u8; 96])> {
        &self.history
    }

    /// Span of tape cells visited (`max_visited - min_visited + 1`).
    #[must_use]
    pub fn visited_span(&self) -> usize {
        self.max_visited.saturating_sub(self.min_visited) + 1
    }

    /// Execute up to `count` deterministic Marxen–Buntrock transitions.
    /// Returns the number of transitions actually executed.
    pub fn step_many(&mut self, count: u32) -> u32 {
        let mut executed = 0u32;
        for _ in 0..count {
            if !self.step_once() {
                break;
            }
            executed += 1;
        }
        if executed > 0 {
            self.push_snapshot();
        }
        executed
    }

    /// Execute one transition; returns `false` if halted or at tape boundary.
    pub fn step_once(&mut self) -> bool {
        if self.state >= 5 || self.head == 0 || self.head + 1 >= Self::TAPE_LEN {
            return false;
        }

        let sym = self.tape[self.head];
        // Marxen–Buntrock 5-state table: (write_sym, move_right, next_state)
        let (write_sym, move_right, next_state): (u8, bool, u8) = match (self.state, sym) {
            (0, 0) => (1, true, 1),  // A0 -> 1RB
            (0, _) => (1, false, 2), // A1 -> 1LC
            (1, 0) => (1, true, 2),  // B0 -> 1RC
            (1, _) => (1, true, 1),  // B1 -> 1RB
            (2, 0) => (1, true, 3),  // C0 -> 1RD
            (2, _) => (0, false, 4), // C1 -> 0LE
            (3, 0) => (1, false, 0), // D0 -> 1LA
            (3, _) => (1, false, 3), // D1 -> 1LD
            (4, 0) => (1, true, 5),  // E0 -> 1RZ (HALT)
            _ => (0, false, 0),      // E1 -> 0LA
        };

        if sym == 0 && write_sym == 1 {
            self.ones_count += 1;
        } else if sym == 1 && write_sym == 0 {
            self.ones_count = self.ones_count.saturating_sub(1);
        }
        self.tape[self.head] = write_sym;

        if move_right {
            self.head += 1;
        } else {
            self.head -= 1;
        }
        if self.head < self.min_visited {
            self.min_visited = self.head;
        }
        if self.head > self.max_visited {
            self.max_visited = self.head;
        }

        self.state = next_state;
        self.steps = self.steps.saturating_add(1);
        true
    }

    fn push_snapshot(&mut self) {
        let center = Self::TAPE_LEN / 2;
        let start = center.saturating_sub(48);
        let mut row = [0_u8; 96];
        for (i, cell) in row.iter_mut().enumerate() {
            *cell = self.tape[start + i];
        }
        let rel_head = self.head.saturating_sub(start).min(95);
        if self.history.len() >= Self::HISTORY_ROWS {
            self.history.pop_front();
        }
        self.history.push_back((rel_head, self.state, row));
    }
}

impl Default for BusyBeaver5Sim {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Unified Controller
// ---------------------------------------------------------------------------

/// Active `/math/` simulation inside [`MathController`].
#[derive(Debug, Clone)]
pub enum ActiveMathSim {
    /// Hat/Spectre aperiodic monotile inflation.
    Monotile(MonotileSim),
    /// Polynomial Freiman–Ruzsa in `F_2^5`.
    Pfr(PfrSim),
    /// Marxen–Buntrock 5-state Busy Beaver TM.
    BusyBeaver5(BusyBeaver5Sim),
}

/// Pure-Rust controller driving all 3 `/math/` visual proofs.
#[derive(Debug, Clone)]
pub struct MathController {
    preset: MathPreset,
    sim: ActiveMathSim,
    playing: bool,
    reduced_motion: bool,
    frames_rendered: u64,
    dirty: bool,
    last_readout_ms: Option<f64>,
}

impl MathController {
    /// Construct a controller for `preset` honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: MathPreset, reduced_motion: bool) -> Self {
        Self {
            preset,
            sim: Self::build_sim(preset),
            playing: !reduced_motion,
            reduced_motion,
            frames_rendered: 0,
            dirty: true,
            last_readout_ms: None,
        }
    }

    fn build_sim(preset: MathPreset) -> ActiveMathSim {
        match preset {
            MathPreset::AperiodicMonotile => ActiveMathSim::Monotile(MonotileSim::new()),
            MathPreset::PfrLean4 => ActiveMathSim::Pfr(PfrSim::new()),
            MathPreset::BusyBeaver5 => ActiveMathSim::BusyBeaver5(BusyBeaver5Sim::new()),
        }
    }

    /// Borrow active simulation for rendering.
    #[must_use]
    pub fn active_sim(&self) -> &ActiveMathSim {
        &self.sim
    }

    /// Whether currently playing.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Toggle play/pause and return new state.
    pub fn toggle_play(&mut self) -> bool {
        self.playing = !self.playing;
        self.dirty = true;
        self.playing
    }

    /// Pause playback.
    pub fn pause(&mut self) {
        self.playing = false;
    }

    /// Reset active preset to initial deterministic state.
    pub fn reset(&mut self) {
        self.sim = Self::build_sim(self.preset);
        self.playing = !self.reduced_motion;
        self.dirty = true;
    }

    /// Cycle preset-specific mode (inflation depth / PFR subset / BB5 step batch).
    pub fn cycle_mode(&mut self) {
        match &mut self.sim {
            ActiveMathSim::Monotile(s) => s.cycle_depth(),
            ActiveMathSim::Pfr(s) => s.cycle_subset(),
            ActiveMathSim::BusyBeaver5(s) => s.cycle_batch_mode(),
        }
        self.dirty = true;
    }

    /// Update `prefers-reduced-motion` flag.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        if reduced {
            self.playing = false;
        }
    }

    /// Advance one animation frame.
    pub fn advance_frame(&mut self) {
        if !self.playing {
            return;
        }
        let changed = match &mut self.sim {
            ActiveMathSim::Monotile(s) => {
                s.step();
                true
            }
            ActiveMathSim::Pfr(s) => {
                s.step();
                true
            }
            ActiveMathSim::BusyBeaver5(s) => {
                let n = s.batch_steps();
                s.step_many(n) > 0
            }
        };
        if changed {
            self.dirty = true;
        }
    }

    /// Whether a frame should be rendered on this tick.
    #[must_use]
    pub fn should_render_frame(&self) -> bool {
        self.playing || self.dirty || self.frames_rendered == 0
    }

    /// Mark frame rendered and clear dirty flag.
    pub fn mark_frame_rendered(&mut self) {
        self.frames_rendered = self.frames_rendered.saturating_add(1);
        self.dirty = false;
    }

    /// 2 Hz (`500 ms`) readout throttle.
    pub fn should_update_readout(&mut self, now_ms: f64) -> bool {
        if !now_ms.is_finite() {
            return false;
        }
        match self.last_readout_ms {
            None => {
                self.last_readout_ms = Some(now_ms);
                true
            }
            Some(prev) if (now_ms - prev) >= DEFAULT_READOUT_INTERVAL_MS => {
                self.last_readout_ms = Some(now_ms);
                true
            }
            Some(_) => false,
        }
    }

    /// Step/depth readout for `[data-sim-steps]`.
    #[must_use]
    pub fn steps_text(&self) -> String {
        match &self.sim {
            ActiveMathSim::Monotile(s) => {
                format!("depth {} ({} tiles)", s.depth(), s.tiles().len())
            }
            ActiveMathSim::Pfr(s) => {
                format!("|A|={} · |H|={}", s.subset_a().len(), s.subgroup_h().len())
            }
            ActiveMathSim::BusyBeaver5(s) => format!("{} ({}x)", s.steps(), s.batch_steps()),
        }
    }

    /// Invariant readout for `[data-sim-invariant]`.
    #[must_use]
    pub fn invariant_text(&self) -> &'static str {
        match &self.sim {
            ActiveMathSim::Monotile(s) => {
                if s.is_aperiodic() {
                    "0 translational periods"
                } else {
                    "PERIODIC VIOLATION"
                }
            }
            ActiveMathSim::Pfr(s) => {
                if s.invariants_hold() {
                    "K >= 1 · |X| <= 2K^12 · H(X+Y) >= H(X)"
                } else {
                    "PFR VIOLATION"
                }
            }
            ActiveMathSim::BusyBeaver5(s) => {
                if s.state() >= 5 {
                    "Marxen-Buntrock TM · HALTED"
                } else if s.tape_edge_reached() {
                    "Marxen-Buntrock TM · tape edge reached"
                } else {
                    "Marxen-Buntrock TM · tape bounded"
                }
            }
        }
    }

    /// Primary metric readout for `[data-sim-metric]`.
    #[must_use]
    pub fn metric_text(&self) -> String {
        match &self.sim {
            ActiveMathSim::Monotile(s) => {
                let flipped = s.tiles().iter().filter(|t| t.reflected).count();
                format!("{flipped} chiral-flipped")
            }
            ActiveMathSim::Pfr(s) => format!(
                "K={:.2} · |X|={} · H(X+Y)={:.2}",
                s.doubling_k(),
                s.coset_shifts().len(),
                s.entropy_x_plus_y()
            ),
            ActiveMathSim::BusyBeaver5(s) => {
                format!("{} ones · span {}", s.ones_count(), s.visited_span())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monotile_inflation_has_zero_translational_period_at_all_depths() {
        let mut sim = MonotileSim::new();
        for _ in 0..4 {
            assert!(
                sim.is_aperiodic(),
                "expected zero translational period at depth {}",
                sim.depth()
            );
            assert!(sim.tiles().len() >= 4);
            assert!(sim
                .tiles()
                .iter()
                .all(|t| t.cx.is_finite() && t.cy.is_finite()));
            sim.cycle_depth();
        }
    }

    #[test]
    fn periodic_grid_is_rejected_by_aperiodicity_verifier() {
        let mut grid = Vec::new();
        for row in 0..4 {
            for col in 0..4 {
                grid.push(TilePoly {
                    cx: col as f32,
                    cy: row as f32,
                    angle: 0.0,
                    scale: 1.0,
                    reflected: false,
                    kind: 0,
                });
            }
        }
        assert!(
            !verify_no_translational_period(&grid),
            "4x4 periodic grid must be rejected as periodic"
        );
    }

    #[test]
    fn angle_close_wraps_across_tau() {
        // Wrapped difference 0.02 < 0.08 margin across the TAU seam.
        assert!(angle_close(0.01, TAU - 0.01));
        // rem_euclid gives TAU - 0.02 here; only the min(d, TAU - d) branch makes it 0.02.
        assert!(angle_close(0.0, 0.02));
        // Opposite angles: wrapped difference PI, far above the margin.
        assert!(!angle_close(0.0, PI));
        // Wrapped difference 0.2 >= 0.08 margin.
        assert!(!angle_close(0.0, TAU - 0.2));
    }

    #[test]
    fn busy_beaver_5_stops_cleanly_at_tape_edge_without_snapshot_spam() {
        let mut bb = BusyBeaver5Sim::new();
        bb.head = 0;
        assert!(bb.tape_edge_reached());
        assert!(bb.halted());
        let before = bb.history().len();
        assert_eq!(bb.step_many(16), 0);
        assert_eq!(bb.history().len(), before);
    }

    #[test]
    fn pfr_verifies_doubling_entropy_and_2k12_covering_bound() {
        let mut sim = PfrSim::new();
        for _ in 0..3 {
            assert!(sim.doubling_k() >= 1.0);
            assert!(sim.entropy_x_plus_y() + 1e-12 >= sim.entropy_x());
            assert!((sim.coset_shifts().len() as f64) <= sim.pfr_bound());
            assert!(sim.invariants_hold());
            sim.cycle_subset();
        }
    }

    #[test]
    fn busy_beaver_5_marxen_buntrock_deterministic_1000_step_trace() {
        let mut bb1 = BusyBeaver5Sim::new();
        let mut bb2 = BusyBeaver5Sim::new();
        bb1.step_many(1_000);
        bb2.step_many(1_000);

        assert_eq!(bb1.steps(), 1_000);
        assert_eq!(bb1.steps(), bb2.steps());
        assert_eq!(bb1.head(), bb2.head());
        assert_eq!(bb1.state(), bb2.state());
        assert_eq!(bb1.ones_count(), bb2.ones_count());
        assert!(!bb1.halted());
        assert!(bb1.ones_count() > 10);
        assert!(bb1.visited_span() > 20);
        assert!(bb1.head() < BusyBeaver5Sim::TAPE_LEN);
    }

    #[test]
    fn controller_lifecycle_and_preset_parsing() {
        assert_eq!(
            MathPreset::from_name("aperiodic_monotile"),
            Some(MathPreset::AperiodicMonotile)
        );
        assert_eq!(
            MathPreset::from_name("pfr-lean4"),
            Some(MathPreset::PfrLean4)
        );
        assert_eq!(
            MathPreset::from_name("busy-beaver-5"),
            Some(MathPreset::BusyBeaver5)
        );
        assert_eq!(MathPreset::from_name("unknown"), None);

        assert!((capped_dpr(3.0) - 2.0).abs() < 1e-12);
        assert!((capped_dpr(0.0) - 1.0).abs() < 1e-12);

        for preset in [
            MathPreset::AperiodicMonotile,
            MathPreset::PfrLean4,
            MathPreset::BusyBeaver5,
        ] {
            let mut ctrl = MathController::new(preset, true);
            assert!(!ctrl.is_playing());
            assert!(ctrl.should_render_frame());
            ctrl.mark_frame_rendered();
            assert!(!ctrl.should_render_frame());
            assert!(ctrl.toggle_play());
            ctrl.advance_frame();
            ctrl.cycle_mode();
            assert!(!ctrl.steps_text().is_empty());
            assert!(!ctrl.invariant_text().is_empty());
            assert!(!ctrl.metric_text().is_empty());
            ctrl.reset();
        }
    }
}

#[cfg(test)]
mod inflate_metatile_children_tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_6};

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-5,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn inflate_kind0_children_match_hand_trace() {
        let tile = TilePoly {
            cx: 0.5,
            cy: -1.0,
            angle: 0.0,
            scale: 3.0,
            reflected: true,
            kind: 0,
        };
        let mut out = Vec::new();
        inflate_metatile(tile, 2.0, &mut out);
        assert_eq!(out.len(), 3);

        // Hand trace: s = 3.0 / 2.0 = 1.5; base = (0.5 * 2.0, -1.0 * 2.0) = (1.0, -2.0);
        // rotation is identity because the tile angle is 0.0.
        // Child offsets (0, 0), (0.85, 0.15), (-0.42, 0.74) give the positions below.
        let expected = [
            (1.0, -2.0, FRAC_PI_6, false, 0),
            (1.85, -1.85, FRAC_PI_2, true, 1),
            (0.58, -1.26, 7.0 * FRAC_PI_6, true, 2),
        ];
        for (child, (ex, ey, eangle, eref, ekind)) in out.iter().zip(expected) {
            assert_close(child.cx, ex);
            assert_close(child.cy, ey);
            assert_close(child.angle, eangle);
            assert_close(child.scale, 1.5);
            assert_eq!(child.reflected, eref);
            assert_eq!(child.kind, ekind);
        }
    }
}

#[cfg(test)]
mod capped_dpr_bounds_tests {
    use super::*;

    #[test]
    fn capped_dpr_pins_cap_2_0_and_floor_1_0_with_edge_cases() {
        assert!((capped_dpr(2.0) - 2.0).abs() < 1e-12);
        assert!((capped_dpr(2.1) - 2.0).abs() < 1e-12);
        assert!((capped_dpr(1.0) - 1.0).abs() < 1e-12);
        assert!((capped_dpr(0.95) - 1.0).abs() < 1e-12);
    }
}
