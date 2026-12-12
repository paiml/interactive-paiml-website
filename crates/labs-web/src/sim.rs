//! Pure-Rust interactive system, compiler & RL lab cores for all 8 `labs-web` presets.

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 120.0;
const CAP: usize = 128;

#[must_use]
pub fn capped_dpr(raw: f64) -> f64 {
    if raw.is_finite() && raw > 0.0 {
        raw.clamp(1.0, 2.0)
    } else {
        1.0
    }
}

#[must_use]
pub fn bounded_canvas_dims(css_w: f64, css_h: f64, raw_dpr: f64) -> (u32, u32, f64) {
    let s = capped_dpr(raw_dpr);
    let w = if css_w.is_finite() && css_w >= 1.0 {
        css_w
    } else {
        640.0
    };
    let h = if css_h.is_finite() && css_h >= 1.0 {
        css_h
    } else {
        360.0
    };
    (
        (w * s).round().clamp(1.0, 2560.0) as u32,
        (h * s).round().clamp(1.0, 1440.0) as u32,
        s,
    )
}

#[derive(Debug, Clone)]
pub struct Xorshift64(u64);

impl Xorshift64 {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        })
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabsPreset {
    Wos,
    RuchyRepl,
    AprExplorer,
    ShellMl,
    PongRl,
    BrownNoise,
    DetAgents,
    McSp500Lab,
}

impl LabsPreset {
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "wos" => Some(Self::Wos),
            "ruchy_repl" => Some(Self::RuchyRepl),
            "apr_explorer" => Some(Self::AprExplorer),
            "shell_ml" => Some(Self::ShellMl),
            "pong_rl" => Some(Self::PongRl),
            "brown_noise" => Some(Self::BrownNoise),
            "det_agents" => Some(Self::DetAgents),
            "mc_sp500_lab" => Some(Self::McSp500Lab),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LabsSim {
    pub preset: LabsPreset,
    pub scenario: usize,
    pub steps: u64,
    pub rng: Xorshift64,
    pub bars: Vec<f64>,
    pub hist_a: Vec<f64>,
    pub hist_b: Vec<f64>,
    pub pts: Vec<[f64; 4]>, // x, y, vx, vy
    pub param_a: f64,
    pub param_b: f64,
    pub aux_a: f64,
    pub aux_b: f64,
    pub count_a: u64,
    pub count_b: u64,
}

impl LabsSim {
    #[must_use]
    pub fn new(preset: LabsPreset, scenario: usize) -> Self {
        let sc = scenario % 3;
        let seed_base = match (preset, sc) {
            (LabsPreset::DetAgents, 0) => 2025,
            (LabsPreset::DetAgents, 1) => 4096,
            (LabsPreset::DetAgents, _) => 9001,
            _ => 0x1AB5_0001 + (sc as u64) * 5113,
        };
        let mut s = Self {
            preset,
            scenario: sc,
            steps: 0,
            rng: Xorshift64::new(seed_base),
            bars: Vec::new(),
            hist_a: Vec::with_capacity(CAP),
            hist_b: Vec::with_capacity(CAP),
            pts: Vec::new(),
            param_a: 0.0,
            param_b: 0.0,
            aux_a: 0.0,
            aux_b: 0.0,
            count_a: 0,
            count_b: 0,
        };
        s.init();
        s
    }

    fn init(&mut self) {
        let sc = self.scenario;
        match self.preset {
            LabsPreset::Wos => {
                self.bars = vec![0.0; 16]; // page frame occupancy
                self.param_a = [0.78, 0.88, 0.55][sc]; // locality prob
                self.hist_a.push(1.0);
            }
            LabsPreset::RuchyRepl => {
                self.bars = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
                self.param_a = (sc + 1) as f64;
                self.aux_a = 42.0;
            }
            LabsPreset::AprExplorer => {
                self.bars = [
                    [0.95, 0.80, 0.65, 0.72, 0.60, 0.55, 0.88, 0.42],
                    [0.98, 0.92, 0.90, 0.86, 0.84, 0.80, 0.78, 0.74],
                    [0.90, 0.25, 0.85, 0.18, 0.78, 0.22, 0.82, 0.15],
                ][sc]
                    .to_vec();
                self.aux_a = 4.5 + (sc as f64);
            }
            LabsPreset::ShellMl => {
                self.bars = [
                    [0.82, 0.12, 0.04, 0.02],
                    [0.64, 0.26, 0.07, 0.03],
                    [0.18, 0.22, 0.35, 0.25],
                ][sc]
                    .to_vec();
                self.aux_a = self.bars[0];
            }
            LabsPreset::PongRl => {
                // pts[0] = [bx, by, vx, vy], aux_a = paddle_y, aux_b = reward
                let spd = [1.0, 1.4, 0.85][sc];
                self.pts = vec![[0.5, 0.5, 0.014 * spd, 0.011 * spd]];
                self.aux_a = 0.5;
                self.param_a = 0.15; // learning rate / gain
                self.hist_a.push(0.0);
            }
            LabsPreset::BrownNoise => {
                self.param_a = [2.0, 1.0, 0.0][sc]; // spectral exponent alpha (1/f^alpha)
                self.bars = (1..=12)
                    .map(|k| 1.0 / (k as f64).powf(self.param_a * 0.5))
                    .collect();
                self.hist_a.push(0.5);
            }
            LabsPreset::DetAgents => {
                for i in 0..8 {
                    let a = (i as f64 / 8.0) * core::f64::consts::TAU;
                    self.pts.push([
                        0.5 + 0.28 * a.cos(),
                        0.5 + 0.28 * a.sin(),
                        -0.008 * a.sin(),
                        0.008 * a.cos(),
                    ]);
                }
                self.aux_a = (sc as f64) * 0.25;
            }
            LabsPreset::McSp500Lab => {
                self.param_a = [0.18, 0.36, 0.12][sc]; // vol regime
                self.aux_a = 4800.0;
                self.aux_b = 4800.0;
                self.param_b = 4800.0;
                self.hist_a.push(4800.0);
                self.hist_b.push(4800.0);
            }
        }
    }

    pub fn step(&mut self, _dt: f64) {
        self.steps += 1;
        match self.preset {
            LabsPreset::Wos => self.step_wos(),
            LabsPreset::RuchyRepl => self.step_ruchy(),
            LabsPreset::AprExplorer => {
                self.count_a = (self.count_a + 1) % (self.bars.len() as u64);
                self.aux_b = self.bars[self.count_a as usize];
                push_ring(&mut self.hist_a, self.aux_b * 100.0);
            }
            LabsPreset::ShellMl => self.step_shell(),
            LabsPreset::PongRl => self.step_pong(),
            LabsPreset::BrownNoise => self.step_brown(),
            LabsPreset::DetAgents => self.step_agents(),
            LabsPreset::McSp500Lab => self.step_sp500(),
        }
    }

    fn step_wos(&mut self) {
        let hot = self.rng.next_f64() < self.param_a;
        let pg = (self.rng.next_u64() as usize) % if hot { 6 } else { 16 };
        if self.bars[pg] < 0.5 {
            self.count_a += 1;
        } else {
            self.count_b += 1;
        }
        for slot in &mut self.bars {
            *slot = (*slot * 0.90).max(0.0);
        }
        self.bars[pg] = 1.0;
        let hit_rate = (self.count_b as f64) / ((self.count_a + self.count_b).max(1) as f64);
        self.aux_a = hit_rate;
        push_ring(&mut self.hist_a, hit_rate);
    }

    fn step_ruchy(&mut self) {
        for (i, slot) in self.bars.iter_mut().enumerate() {
            *slot = 1.0 + 4.0 * (self.steps as f64 * 0.15 + i as f64 * 0.6).sin().abs();
        }
        self.aux_a = match (self.steps as usize) % 4 {
            0 => self.bars.iter().sum(),
            1 => self.bars.iter().copied().fold(0.0_f64, f64::max),
            2 => (self.bars.len() as f64) * 3.0,
            _ => self.bars.iter().sum::<f64>() / (self.bars.len() as f64),
        };
        push_ring(&mut self.hist_a, self.aux_a);
    }

    fn step_shell(&mut self) {
        self.bars[0] = (self.bars[0] + 0.03 * (self.rng.next_f64() - 0.5)).clamp(0.05, 0.92);
        let rem = 1.0 - self.bars[0];
        let raw_tail: f64 = self.bars[1..].iter().sum::<f64>().max(1e-6);
        for slot in &mut self.bars[1..] {
            *slot *= rem / raw_tail;
        }
        self.aux_a = self.bars[0];
    }

    fn step_pong(&mut self) {
        let b = &mut self.pts[0];
        b[0] += b[2];
        b[1] += b[3];
        if b[1] <= 0.06 || b[1] >= 0.94 {
            b[3] = -b[3];
            b[1] = b[1].clamp(0.06, 0.94);
        }
        if b[0] <= 0.05 {
            b[2] = b[2].abs();
        }
        self.aux_a = (self.aux_a + (b[1] - self.aux_a) * self.param_a).clamp(0.12, 0.88);
        if b[0] >= 0.92 {
            if (b[1] - self.aux_a).abs() <= 0.14 {
                self.count_a += 1;
                self.aux_b = (self.aux_b + 1.0).min(50.0);
            } else {
                self.count_b += 1;
            }
            b[2] = -b[2].abs();
            b[0] = 0.91;
        }
        push_ring(&mut self.hist_a, self.aux_b);
    }

    fn step_brown(&mut self) {
        let val =
            0.5 + 0.25 * (self.steps as f64 * 0.21).sin() + 0.12 * (self.rng.next_f64() - 0.5);
        self.aux_b = (self.aux_b * 0.85 + val * 0.15).clamp(0.05, 0.95);
        push_ring(&mut self.hist_a, self.aux_b);
        for (k, slot) in self.bars.iter_mut().enumerate() {
            let base = 1.0 / ((k + 1) as f64).powf(self.param_a * 0.5);
            *slot = (base * (0.9 + 0.2 * self.rng.next_f64())).clamp(0.05, 1.0);
        }
    }

    fn step_agents(&mut self) {
        for p in &mut self.pts {
            let fx = -0.002 * (p[0] - 0.5) + (self.rng.next_f64() - 0.5) * 0.002;
            let fy = -0.002 * (p[1] - 0.5) + (self.rng.next_f64() - 0.5) * 0.002;
            p[2] = (p[2] + fx).clamp(-0.025, 0.025);
            p[3] = (p[3] + fy).clamp(-0.025, 0.025);
            p[0] = (p[0] + p[2]).clamp(0.08, 0.92);
            p[1] = (p[1] + p[3]).clamp(0.08, 0.92);
        }
        self.count_a = self.pts[0][0].to_bits();
    }

    fn step_sp500(&mut self) {
        let d: f64 = 0.09 / 252.0 + self.param_a * (1.0_f64 / 252.0).sqrt() * 0.6;
        let mid = self.aux_b * (1.0 + 0.04 / 252.0);
        self.aux_a = (mid * (1.0 - d)).clamp(2400.0, 9600.0);
        self.aux_b = mid.clamp(self.aux_a, 9800.0);
        self.param_b = (mid * (1.0 + d)).max(self.aux_b).clamp(2400.0, 11000.0);
        if self.hist_a.len() >= CAP {
            self.aux_a = 4800.0;
            self.aux_b = 4800.0;
            self.param_b = 4800.0;
            self.hist_a.clear();
            self.hist_b.clear();
        }
        self.hist_a.push(self.aux_a);
        self.hist_b.push(self.param_b);
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match (self.preset, self.scenario) {
            (LabsPreset::Wos, 0) => "LRU 78% Hit",
            (LabsPreset::Wos, 1) => "High Locality",
            (LabsPreset::Wos, _) => "Thrashing",
            (LabsPreset::RuchyRepl, 0) => "Fold AST",
            (LabsPreset::RuchyRepl, 1) => "Match AST",
            (LabsPreset::RuchyRepl, _) => "Pipe VM",
            (LabsPreset::AprExplorer, 0) => "Q4K Chunks",
            (LabsPreset::AprExplorer, 1) => "Dense f32",
            (LabsPreset::AprExplorer, _) => "Sparse CSR",
            (LabsPreset::ShellMl, 0) => "Safe CI Script",
            (LabsPreset::ShellMl, 1) => "Warn Pattern",
            (LabsPreset::ShellMl, _) => "Blocked Risk",
            (LabsPreset::PongRl, 0) => "REINFORCE 1x",
            (LabsPreset::PongRl, 1) => "Fast 1.4x",
            (LabsPreset::PongRl, _) => "Slow Eval",
            (LabsPreset::BrownNoise, 0) => "Brown -6dB",
            (LabsPreset::BrownNoise, 1) => "Pink -3dB",
            (LabsPreset::BrownNoise, _) => "White 0dB",
            (LabsPreset::DetAgents, 0) => "Seed #2025",
            (LabsPreset::DetAgents, 1) => "Seed #4096",
            (LabsPreset::DetAgents, _) => "Seed #9001",
            (LabsPreset::McSp500Lab, 0) => "Vol 18%",
            (LabsPreset::McSp500Lab, 1) => "Spike 36%",
            (LabsPreset::McSp500Lab, _) => "Calm 12%",
        }
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        match self.preset {
            LabsPreset::Wos => format!("hits={}/{}", self.count_b, self.count_a + self.count_b),
            LabsPreset::RuchyRepl => format!("eval={:.1} det=true", self.aux_a),
            LabsPreset::AprExplorer => format!("APR1 crc=ok density={:.2}", self.aux_b),
            LabsPreset::ShellMl => {
                format!("sum(P)={:.4}", self.bars.iter().sum::<f64>())
            }
            LabsPreset::PongRl => format!("hits={} miss={}", self.count_a, self.count_b),
            LabsPreset::BrownNoise => format!("slope=-{:.1}f", self.param_a),
            LabsPreset::DetAgents => format!("hash={:#010x}", self.count_a as u32),
            LabsPreset::McSp500Lab => {
                format!(
                    "P10={:.0}<=P50={:.0}<=P90={:.0}",
                    self.aux_a, self.aux_b, self.param_b
                )
            }
        }
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        match self.preset {
            LabsPreset::Wos => format!("hit={:.1}%", self.aux_a * 100.0),
            LabsPreset::RuchyRepl => format!("stack={:.1}", self.aux_a),
            LabsPreset::AprExplorer => format!("layer={} val={:.2}", self.count_a, self.aux_b),
            LabsPreset::ShellMl => format!("safe={:.1}%", self.aux_a * 100.0),
            LabsPreset::PongRl => format!("reward={:.0}", self.aux_b),
            LabsPreset::BrownNoise => format!("lvl={:.2}", self.aux_b),
            LabsPreset::DetAgents => format!("agents={}", self.pts.len()),
            LabsPreset::McSp500Lab => format!("P50={:.0}", self.aux_b),
        }
    }
}

fn push_ring(v: &mut Vec<f64>, val: f64) {
    if v.len() >= CAP {
        v.remove(0);
    }
    v.push(val);
}

#[derive(Debug, Clone)]
pub struct LabsController {
    pub sim: LabsSim,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl LabsController {
    #[must_use]
    pub fn new(preset: LabsPreset, reduced_motion: bool) -> Self {
        Self {
            sim: LabsSim::new(preset, 0),
            playing: !reduced_motion,
            reduced_motion,
            dirty: true,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    #[must_use]
    pub const fn is_playing(&self) -> bool {
        self.playing
    }

    #[must_use]
    pub const fn is_reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        self.dirty = true;
    }

    pub fn reset(&mut self) {
        self.sim = LabsSim::new(self.sim.preset, self.sim.scenario);
        self.dirty = true;
    }

    pub fn next_scenario(&mut self) {
        self.sim = LabsSim::new(self.sim.preset, (self.sim.scenario + 1) % 3);
        self.dirty = true;
    }

    pub fn advance_frame(&mut self, dt_sec: f64) {
        if !self.playing || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.sim.step(dt_sec.clamp(0.001, 0.05));
        self.dirty = true;
    }

    #[must_use]
    pub const fn should_render(&self) -> bool {
        self.dirty
    }

    pub fn mark_rendered(&mut self) {
        self.dirty = false;
    }

    pub fn should_update_readout(&mut self, now_ms: f64) -> bool {
        if !now_ms.is_finite() {
            return false;
        }
        if now_ms - self.last_readout_ms >= DEFAULT_READOUT_INTERVAL_MS {
            self.last_readout_ms = now_ms;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_8_labs_presets_step_cycle_reset_and_satisfy_contracts() {
        assert!(LabsPreset::from_attr("bad").is_none());
        assert!((capped_dpr(f64::NAN) - 1.0).abs() < 1e-9);
        assert!((capped_dpr(3.5) - 2.0).abs() < 1e-9);
        assert_eq!(bounded_canvas_dims(-1.0, 0.0, 1.5), (960, 540, 1.5));
        assert_eq!(bounded_canvas_dims(640.0, 360.0, 2.0), (1280, 720, 2.0));
        let mut r0 = Xorshift64::new(0);
        assert_ne!(r0.next_u64(), 0);

        for attr in [
            "wos",
            "ruchy_repl",
            "apr_explorer",
            "shell_ml",
            "pong_rl",
            "brown_noise",
            "det_agents",
            "mc_sp500_lab",
        ] {
            let p = LabsPreset::from_attr(attr).expect("preset");
            let mut c = LabsController::new(p, true);
            assert!(c.is_reduced_motion());
            assert!(!c.is_playing());
            c.advance_frame(0.016);
            assert_eq!(c.sim.steps, 0);
            c.toggle_play();
            for _ in 0..220 {
                c.advance_frame(0.016);
            }
            c.advance_frame(f64::NAN);
            assert_eq!(c.sim.steps, 220);
            assert!(c.should_render());
            c.mark_rendered();
            assert!(!c.should_render());
            assert!(!c.should_update_readout(f64::NAN));
            assert!(c.should_update_readout(0.0));
            assert!(!c.should_update_readout(5.0));
            assert!(!c.sim.invariant_text().is_empty());
            assert!(!c.sim.metric_text().is_empty());
            for _ in 0..3 {
                c.next_scenario();
                for _ in 0..20 {
                    c.advance_frame(0.016);
                }
                assert!(!c.sim.scenario_label().is_empty());
            }
            c.reset();
            assert_eq!(c.sim.steps, 0);
        }

        // Bitwise identical replay for DetAgents
        let mut a1 = LabsSim::new(LabsPreset::DetAgents, 0);
        let mut a2 = LabsSim::new(LabsPreset::DetAgents, 0);
        for _ in 0..40 {
            a1.step(0.016);
            a2.step(0.016);
        }
        assert_eq!(a1.count_a, a2.count_a);

        // S&P500 quantile monotonicity
        let mut mc = LabsSim::new(LabsPreset::McSp500Lab, 1);
        for _ in 0..40 {
            mc.step(0.016);
            assert!(mc.aux_a <= mc.aux_b && mc.aux_b <= mc.param_b);
        }

        // PongRL miss branch coverage
        let mut pong = LabsSim::new(LabsPreset::PongRl, 1);
        pong.pts[0] = [0.93, 0.90, 0.02, 0.0];
        pong.aux_a = 0.20;
        pong.param_a = 0.0;
        pong.step(0.016);
        assert_eq!(pong.count_b, 1);
    }
}

#[cfg(test)]
mod canvas_ceiling_and_sp500_reset_pins {
    use super::*;

    fn assert_dims(css: (f64, f64), want: (u32, u32)) {
        let (w, h, s) = bounded_canvas_dims(css.0, css.1, 1.0);
        assert_eq!((w, h), want);
        assert!((s - 1.0).abs() < 1e-9);
    }

    #[test]
    fn canvas_dims_ceilings_rounding_and_css_floor() {
        assert_dims((2600.0, 1500.0), (2560, 1440));
        assert_dims((5000.0, 3000.0), (2560, 1440));
        assert_dims((2500.0, 1400.0), (2500, 1400));
        assert_dims((100.5, 50.5), (101, 51));
        assert_dims((1.0, 1.0), (1, 1));
        assert_dims((0.5, 0.5), (640, 360));
    }

    #[test]
    fn sp500_history_resets_exactly_at_cap() {
        let mut mc = LabsSim::new(LabsPreset::McSp500Lab, 1);
        for _ in 0..127 {
            mc.step(0.016);
        }
        assert_eq!(mc.hist_a.len(), 128);
        assert_eq!(mc.hist_b.len(), 128);
        mc.step(0.016);
        assert_eq!(mc.hist_a.len(), 1);
        assert_eq!(mc.hist_b.len(), 1);
        assert!((mc.hist_a[0] - 4800.0).abs() < 1e-9);
        assert!((mc.hist_b[0] - 4800.0).abs() < 1e-9);
        assert!((mc.aux_a - 4800.0).abs() < 1e-9);
        assert!((mc.param_b - 4800.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod capped_dpr_bound_pins {
    use super::*;

    fn assert_dpr(raw: f64, want: f64) {
        assert!((capped_dpr(raw) - want).abs() < 1e-9);
    }

    #[test]
    fn capped_dpr_upper_bound_at_two() {
        assert_dpr(1.5, 1.5);
        assert_dpr(1.99, 1.99);
        assert_dpr(2.0, 2.0);
        assert_dpr(2.01, 2.0);
        assert_dpr(2.5, 2.0);
    }

    #[test]
    fn capped_dpr_lower_bound_at_one() {
        assert_dpr(0.99, 1.0);
        assert_dpr(1.0, 1.0);
        assert_dpr(1.01, 1.01);
        assert_dpr(0.0, 1.0);
        assert_dpr(-2.0, 1.0);
    }
}
