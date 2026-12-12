//! Fawzi et al. (2022) `AlphaTensor` Rank-47 4x4 Matrix Multiplication over `F_2`:
//! - Exact 47 rank-1 bilinear factors (u^(r), v^(r), w^(r)) from google-deepmind/alphatensor
//! - Live verification against naive 64-mul exact `F_2` arithmetic
//! - Exhaustive 256 basis-pair (4,096-entry tensor) residual & equality verifier

use crate::math3d::{Camera3D, SceneBatch, Vec3, Xorshift64, AMBER, BLUE, BORDER, CORAL, EMERALD};

/// Exact rank-47 4x4 matrix multiplication tensor decomposition over `F_2`.
///
/// Source: Fawzi et al. (2022), Nature 610, 47-53 (`google-deepmind/alphatensor`, Apache-2.0).
/// Each `(u, v, w)` triplet packs 4x4 row-major `F_2` bits into `u16` (`bit i = row*4 + col`).
pub const ALPHATENSOR_4X4_F2: [(u16, u16, u16); 47] = [
    (0x0004, 0x0100, 0x0013),
    (0x0064, 0x0890, 0x0018),
    (0x0054, 0x0405, 0x0014),
    (0x0044, 0x0d95, 0x0010),
    (0x0001, 0x0001, 0x0105),
    (0x0101, 0x039b, 0x0100),
    (0x0501, 0x0302, 0x0102),
    (0x0367, 0x0090, 0x0008),
    (0x3002, 0x0045, 0x1004),
    (0x6002, 0x0320, 0x1002),
    (0x2002, 0x0375, 0x1000),
    (0x3057, 0x0005, 0x0004),
    (0x6507, 0x0300, 0x0002),
    (0x1000, 0x3046, 0x5400),
    (0x9008, 0x3002, 0x7602),
    (0x8008, 0x7402, 0x7420),
    (0x0301, 0x0098, 0x0108),
    (0x9a08, 0x3000, 0xa602),
    (0x0a08, 0x3020, 0xab02),
    (0x0808, 0xb820, 0x8b20),
    (0x0020, 0x58c0, 0x8090),
    (0x00a8, 0x5040, 0xc0d4),
    (0xc008, 0x5400, 0x7064),
    (0xc058, 0x0400, 0x0064),
    (0x4828, 0x5820, 0x8020),
    (0x0400, 0x9a02, 0x0320),
    (0x0088, 0xd048, 0x84d0),
    (0x0098, 0x9008, 0x0cd8),
    (0x6a08, 0x0020, 0xa002),
    (0xc0a8, 0x5000, 0xc064),
    (0x0008, 0x1000, 0x7bdf),
    (0x0c08, 0x9800, 0x0ba8),
    (0x1110, 0x000e, 0x0400),
    (0x30a8, 0x0040, 0xc004),
    (0x8880, 0xe000, 0x8420),
    (0x0c68, 0x0800, 0x00a8),
    (0x4440, 0x0e00, 0x0020),
    (0x2220, 0x00e0, 0x8000),
    (0x0002, 0x0010, 0x1009),
    (0x0c98, 0x9000, 0x0ca8),
    (0x4000, 0x5620, 0x3020),
    (0x0010, 0x940c, 0x0450),
    (0x0398, 0x0008, 0x0c08),
    (0x1288, 0x3048, 0x8400),
    (0x0200, 0x30a8, 0x8900),
    (0x8418, 0x9402, 0x0420),
    (0x9508, 0x0002, 0x0602),
];

/// Interactive scenario modes cycled by `button[data-sim-scenario]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlphaTensorScenario {
    Rank47Live,
    TensorSweep4096,
    RankComparison,
}

impl AlphaTensorScenario {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Rank47Live => Self::TensorSweep4096,
            Self::TensorSweep4096 => Self::RankComparison,
            Self::RankComparison => Self::Rank47Live,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Rank47Live => "F2 Rank-47 Live",
            Self::TensorSweep4096 => "Tensor Sweep (4096)",
            Self::RankComparison => "Rank 47 vs 49 vs 64",
        }
    }
}

/// Compute `C = A * B (mod 2)` using `AlphaTensor`'s 47 bilinear multiplications.
#[must_use]
pub fn multiply_alphatensor_f2(a: u16, b: u16) -> u16 {
    let mut c = 0_u16;
    for &(u, v, w) in &ALPHATENSOR_4X4_F2 {
        let sa = (a & u).count_ones() & 1;
        let sb = (b & v).count_ones() & 1;
        if (sa & sb) != 0 {
            c ^= w;
        }
    }
    c
}

/// Compute `C = A * B (mod 2)` using naive 64 scalar multiplications (`4^3`).
#[must_use]
pub fn multiply_naive64_f2(a: u16, b: u16) -> u16 {
    let mut c = 0_u16;
    for i in 0..4_u16 {
        for j in 0..4_u16 {
            let mut sum = 0_u16;
            for k in 0..4_u16 {
                let aik = (a >> (i * 4 + k)) & 1;
                let bkj = (b >> (k * 4 + j)) & 1;
                sum ^= aik & bkj;
            }
            c |= sum << (i * 4 + j);
        }
    }
    c
}

/// Exhaustively verify all `16 x 16 = 256` basis matrix pairs (4,096 tensor coordinates).
/// Returns total mismatching tensor entries (`0` on full exact verification).
#[must_use]
pub fn verify_full_tensor_4096() -> usize {
    let mut mismatches = 0_usize;
    for p in 0..16_u16 {
        let e_p = 1_u16 << p;
        for q in 0..16_u16 {
            let e_q = 1_u16 << q;
            let got = multiply_alphatensor_f2(e_p, e_q);
            let expected = multiply_naive64_f2(e_p, e_q);
            mismatches += (got ^ expected).count_ones() as usize;
        }
    }
    mismatches
}

/// Count remaining nonzero tensor coordinates after subtracting factors `0..active_count`.
#[must_use]
pub fn tensor_residual_after(active_count: usize) -> usize {
    let take = active_count.min(47);
    let mut nonzero = 0_usize;
    for p in 0..16_u16 {
        let e_p = 1_u16 << p;
        for q in 0..16_u16 {
            let e_q = 1_u16 << q;
            let mut partial = 0_u16;
            for &(u, v, w) in &ALPHATENSOR_4X4_F2[..take] {
                let sa = (e_p & u).count_ones() & 1;
                let sb = (e_q & v).count_ones() & 1;
                if (sa & sb) != 0 {
                    partial ^= w;
                }
            }
            let target = multiply_naive64_f2(e_p, e_q);
            nonzero += (partial ^ target).count_ones() as usize;
        }
    }
    nonzero
}

/// Interactive `AlphaTensor` 4x4 rank-47 matrix multiplication verifier & visualizer.
#[derive(Debug, Clone)]
pub struct AlphaTensorSim {
    pub camera: Camera3D,
    rng: Xorshift64,
    scenario: AlphaTensorScenario,
    mat_a: u16,
    mat_b: u16,
    mat_c_47: u16,
    mat_c_64: u16,
    active_factor: usize,
    verified_pairs: u64,
    mismatches: u64,
    tensor_errors: usize,
    steps: u64,
    accum_sec: f32,
}

impl AlphaTensorSim {
    #[must_use]
    pub fn new() -> Self {
        let tensor_errors = verify_full_tensor_4096();
        let mut sim = Self {
            camera: Camera3D::new(0.35, 0.30, 4.1, Vec3::default()),
            rng: Xorshift64::new(0xA1FA_4747),
            scenario: AlphaTensorScenario::Rank47Live,
            mat_a: 0,
            mat_b: 0,
            mat_c_47: 0,
            mat_c_64: 0,
            active_factor: 0,
            verified_pairs: 0,
            mismatches: 0,
            tensor_errors,
            steps: 0,
            accum_sec: 0.0,
        };
        sim.sample_next_pair();
        sim
    }

    pub fn reset(&mut self) {
        self.camera = Camera3D::new(0.35, 0.30, 4.1, Vec3::default());
        self.rng = Xorshift64::new(0xA1FA_4747);
        self.scenario = AlphaTensorScenario::Rank47Live;
        self.active_factor = 0;
        self.verified_pairs = 0;
        self.mismatches = 0;
        self.steps = 0;
        self.accum_sec = 0.0;
        self.sample_next_pair();
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
    }

    fn sample_next_pair(&mut self) {
        let (a, b) = if self.scenario == AlphaTensorScenario::TensorSweep4096 {
            let idx = (self.verified_pairs as usize) % 256;
            (1_u16 << (idx / 16), 1_u16 << (idx % 16))
        } else {
            (
                (self.rng.next_u64() & 0xffff) as u16,
                (self.rng.next_u64() & 0xffff) as u16,
            )
        };
        let c47 = multiply_alphatensor_f2(a, b);
        let c64 = multiply_naive64_f2(a, b);
        self.mismatches = self.mismatches.saturating_add(u64::from(c47 != c64));
        self.mat_a = a;
        self.mat_b = b;
        self.mat_c_47 = c47;
        self.mat_c_64 = c64;
        self.verified_pairs = self.verified_pairs.saturating_add(1);
    }

    pub fn step(&mut self, dt_sec: f32) {
        self.steps = self.steps.saturating_add(1);
        self.accum_sec += dt_sec;
        if self.accum_sec >= 0.08 {
            self.accum_sec = 0.0;
            self.active_factor = (self.active_factor + 1) % 47;
            if self.active_factor == 0 {
                self.sample_next_pair();
            }
        }
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    #[must_use]
    pub const fn scenario(&self) -> AlphaTensorScenario {
        self.scenario
    }

    #[must_use]
    pub const fn tensor_errors(&self) -> usize {
        self.tensor_errors
    }

    #[must_use]
    pub const fn mismatches(&self) -> u64 {
        self.mismatches
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        if self.tensor_errors == 0 && self.mismatches == 0 {
            format!(
                "rank 47 F_2 == 64-mul exact · 0/4096 tensor err ({} pairs)",
                self.verified_pairs
            )
        } else {
            "TENSOR VERIFICATION MISMATCH".into()
        }
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        let r = self.active_factor + 1;
        let (u, v, w) = ALPHATENSOR_4X4_F2[self.active_factor];
        let active = ((self.mat_a & u).count_ones() & 1) & ((self.mat_b & v).count_ones() & 1);
        format!(
            "m_{r:02}/47={active} · nnz(w)={} · -26.6% vs 64",
            w.count_ones()
        )
    }

    fn grid_cell_pos(x_base: f32, y_base: f32, z_base: f32, bit_idx: usize) -> Vec3 {
        let row = (bit_idx / 4) as f32;
        let col = (bit_idx % 4) as f32;
        Vec3::new(
            x_base + (col - 1.5) * 0.24,
            y_base + (1.5 - row) * 0.24,
            z_base,
        )
    }

    pub fn build_scene(&self, batch: &mut SceneBatch) {
        batch.clear();
        batch.point_size = 9.0;
        self.push_matrix_grids(batch);
        let active_node = self.push_factor_ring(batch);
        self.push_active_beams(batch, active_node);
        if self.scenario == AlphaTensorScenario::RankComparison {
            push_rank_bars(batch);
        }
    }

    fn push_matrix_grids(&self, batch: &mut SceneBatch) {
        for idx in 0..16 {
            let bit = 1_u16 << idx;
            let ca = if (self.mat_a & bit) != 0 {
                AMBER
            } else {
                BORDER
            };
            let cb = if (self.mat_b & bit) != 0 {
                BLUE
            } else {
                BORDER
            };
            let cc = if (self.mat_c_47 & bit) != 0 {
                EMERALD
            } else {
                BORDER
            };
            batch.push_point(Self::grid_cell_pos(-1.45, 0.55, 0.0, idx), ca, 0.95);
            batch.push_point(Self::grid_cell_pos(1.45, 0.55, 0.0, idx), cb, 0.95);
            batch.push_point(Self::grid_cell_pos(0.0, -0.95, 0.25, idx), cc, 0.95);
        }
    }

    fn push_factor_ring(&self, batch: &mut SceneBatch) -> Vec3 {
        let mut active_node = Vec3::default();
        for (r, &(u, v, _)) in ALPHATENSOR_4X4_F2.iter().enumerate() {
            let angle = (r as f32 / 47.0) * std::f32::consts::TAU;
            let pos = Vec3::new(
                0.68 * angle.cos(),
                0.55 + 0.16 * (2.0 * angle).sin(),
                0.68 * angle.sin(),
            );
            let fires =
                (((self.mat_a & u).count_ones() & 1) & ((self.mat_b & v).count_ones() & 1)) != 0;
            let color = if r == self.active_factor {
                CORAL
            } else if fires {
                EMERALD
            } else {
                BLUE
            };
            let alpha = if r == self.active_factor { 1.0 } else { 0.72 };
            batch.push_point(pos, color, alpha);
            if r == self.active_factor {
                active_node = pos;
            }
        }
        active_node
    }

    fn push_active_beams(&self, batch: &mut SceneBatch, active_node: Vec3) {
        let (u_act, v_act, w_act) = ALPHATENSOR_4X4_F2[self.active_factor];
        let prod_active = (((self.mat_a & u_act).count_ones() & 1)
            & ((self.mat_b & v_act).count_ones() & 1))
            != 0;
        let (c_beam, w_alpha) = if prod_active {
            (EMERALD, 0.9)
        } else {
            (BORDER, 0.35)
        };
        for idx in 0..16 {
            let bit = 1_u16 << idx;
            if (u_act & bit) != 0 {
                batch.push_line(
                    Self::grid_cell_pos(-1.45, 0.55, 0.0, idx),
                    active_node,
                    AMBER,
                    0.75,
                );
            }
            if (v_act & bit) != 0 {
                batch.push_line(
                    Self::grid_cell_pos(1.45, 0.55, 0.0, idx),
                    active_node,
                    BLUE,
                    0.75,
                );
            }
            if (w_act & bit) != 0 {
                batch.push_line(
                    active_node,
                    Self::grid_cell_pos(0.0, -0.95, 0.25, idx),
                    c_beam,
                    w_alpha,
                );
            }
        }
    }
}

fn push_rank_bars(batch: &mut SceneBatch) {
    let bars = [
        (-0.7_f32, 47.0 / 64.0, EMERALD),
        (0.0, 49.0 / 64.0, BLUE),
        (0.7, 1.0, CORAL),
    ];
    for (bx, h, col) in bars {
        let y0 = -1.45_f32;
        let y1 = y0 + h * 0.65;
        batch.push_quad(
            Vec3::new(bx - 0.14, y0, 0.8),
            Vec3::new(bx + 0.14, y0, 0.8),
            Vec3::new(bx + 0.14, y1, 0.8),
            Vec3::new(bx - 0.14, y1, 0.8),
            col,
            0.85,
        );
    }
}

impl Default for AlphaTensorSim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alphatensor_rank47_matches_naive_64_on_all_4096_tensor_entries() {
        assert_eq!(ALPHATENSOR_4X4_F2.len(), 47);
        assert_eq!(verify_full_tensor_4096(), 0);
        assert_eq!(tensor_residual_after(0), 64);
        assert!(tensor_residual_after(24) > 0);
        assert_eq!(tensor_residual_after(47), 0);
    }

    #[test]
    fn alphatensor_random_matrices_and_sim_lifecycle() {
        let mut rng = Xorshift64::new(0x2022_0404);
        for _ in 0..200 {
            let a = (rng.next_u64() & 0xffff) as u16;
            let b = (rng.next_u64() & 0xffff) as u16;
            assert_eq!(multiply_alphatensor_f2(a, b), multiply_naive64_f2(a, b));
        }

        let mut sim = AlphaTensorSim::default();
        assert_eq!(sim.tensor_errors(), 0);
        assert_eq!(sim.mismatches(), 0);
        let mut batch = SceneBatch::new();
        for _ in 0..3 {
            assert!(!sim.scenario().label().is_empty());
            for _ in 0..60 {
                sim.step(0.05);
                sim.build_scene(&mut batch);
                assert!(!sim.metric_readout().is_empty());
            }
            assert!(!batch.points.is_empty());
            assert!(!batch.lines.is_empty());
            assert!(!sim.invariant_readout().is_empty());
            sim.cycle_scenario();
        }
        assert_eq!(sim.mismatches(), 0);
        sim.mismatches = 1;
        assert_eq!(sim.invariant_readout(), "TENSOR VERIFICATION MISMATCH");
        sim.reset();
        assert_eq!(sim.steps(), 0);
    }
}

#[cfg(test)]
mod frame_tick_threshold_tests {
    use super::*;

    #[test]
    fn step_0_0799_sec_keeps_factor_zero() {
        let mut sim = AlphaTensorSim::default();
        sim.step(0.0799);
        assert_eq!(sim.active_factor, 0);
    }

    #[test]
    fn step_0_08_sec_advances_factor_to_one() {
        let mut sim = AlphaTensorSim::default();
        sim.step(0.08);
        assert_eq!(sim.active_factor, 1);
    }

    #[test]
    fn forty_seventh_tick_wraps_factor_to_zero_and_adds_verified_pair() {
        let mut sim = AlphaTensorSim::default();
        for _ in 0..46 {
            sim.step(0.08);
        }
        assert_eq!(sim.active_factor, 46);
        assert_eq!(sim.verified_pairs, 1);
        sim.step(0.08);
        assert_eq!(sim.active_factor, 0);
        assert_eq!(sim.verified_pairs, 2);
    }

    #[test]
    fn two_steps_of_0_05_sec_carry_accumulator_to_tick() {
        let mut sim = AlphaTensorSim::default();
        sim.step(0.05);
        assert_eq!(sim.active_factor, 0);
        sim.step(0.05);
        assert_eq!(sim.active_factor, 1);
    }
}

#[cfg(test)]
mod residual_cap_48_tests {
    use super::*;

    #[test]
    fn residual_at_one_over_cap_48_equals_full_47_residual_zero() {
        let full = tensor_residual_after(47);
        let over = tensor_residual_after(48);
        assert_eq!(full, 0);
        assert_eq!(over, full);
    }
}
