//! Pure-Rust Queueing Theory & Monte Carlo simulation cores for all 14 `quant-web` presets.

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 120.0;
const CAP: usize = 160;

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

    pub fn next_normal(&mut self) -> f64 {
        let u1 = self.next_f64().clamp(1e-7, 1.0 - 1e-7);
        let u2 = self.next_f64();
        (-2.0 * u1.ln()).sqrt() * (core::f64::consts::TAU * u2).cos()
    }
}

#[must_use]
fn norm_cdf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.231_641_9 * x.abs());
    let poly = t
        * (0.319_381_530
            + t * (-0.356_563_782
                + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    let pdf = (-0.5 * x * x).exp() / (core::f64::consts::TAU).sqrt();
    let c = 1.0 - pdf * poly;
    if x >= 0.0 {
        c
    } else {
        1.0 - c
    }
}

#[must_use]
fn van_der_corput(mut idx: usize, base: usize) -> f64 {
    let mut f = 1.0;
    let mut r = 0.0;
    while idx > 0 {
        f /= base as f64;
        r += f * ((idx % base) as f64);
        idx /= base;
    }
    r
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantPreset {
    Mmc,
    Kingman,
    LittlesLaw,
    JacksonNet,
    Kanban,
    PriorityMm1,
    TandemBlocking,
    GbmSp500,
    BsGreeks,
    ImpSampling,
    BootstrapCi,
    SobolQmc,
    VarCvar,
    BarrierBridge,
}

impl QuantPreset {
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "mmc" => Some(Self::Mmc),
            "kingman" => Some(Self::Kingman),
            "littles_law" => Some(Self::LittlesLaw),
            "jackson_net" => Some(Self::JacksonNet),
            "kanban" => Some(Self::Kanban),
            "priority_mm1" => Some(Self::PriorityMm1),
            "tandem_blocking" => Some(Self::TandemBlocking),
            "gbm_sp500" => Some(Self::GbmSp500),
            "bs_greeks" => Some(Self::BsGreeks),
            "imp_sampling" => Some(Self::ImpSampling),
            "bootstrap_ci" => Some(Self::BootstrapCi),
            "sobol_qmc" => Some(Self::SobolQmc),
            "var_cvar" => Some(Self::VarCvar),
            "barrier_bridge" => Some(Self::BarrierBridge),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlotData {
    pub bars: Vec<f32>,
    pub line_a: Vec<f32>,
    pub line_b: Vec<f32>,
    pub pts: Vec<[f32; 2]>,
    pub title_a: &'static str,
    pub title_b: &'static str,
}

#[derive(Debug, Clone)]
pub struct QuantSim {
    pub preset: QuantPreset,
    pub scenario: usize,
    pub steps: u64,
    pub rng: Xorshift64,
    pub hist_a: Vec<f64>,
    pub hist_b: Vec<f64>,
    pub samples: Vec<f64>,
    pub pts: Vec<[f64; 2]>,
    pub param_a: f64,
    pub param_b: f64,
    pub aux_a: f64,
    pub aux_b: f64,
    pub count_a: u64,
    pub count_b: u64,
}

impl QuantSim {
    #[must_use]
    pub fn new(preset: QuantPreset, scenario: usize) -> Self {
        let sc = scenario % 3;
        let mut s = Self {
            preset,
            scenario: sc,
            steps: 0,
            rng: Xorshift64::new(0x51A7_0001 + (sc as u64) * 7919),
            hist_a: Vec::with_capacity(CAP),
            hist_b: Vec::with_capacity(CAP),
            samples: Vec::with_capacity(CAP),
            pts: Vec::with_capacity(CAP),
            param_a: 0.0,
            param_b: 0.0,
            aux_a: 0.0,
            aux_b: 0.0,
            count_a: 0,
            count_b: 0,
        };
        s.init_preset();
        s
    }

    fn init_preset(&mut self) {
        let sc = self.scenario;
        match self.preset {
            QuantPreset::Mmc => {
                self.param_a = [0.72, 0.90, 0.58][sc]; // rho
                self.param_b = [3.0, 3.0, 5.0][sc]; // c servers
                self.hist_a.push(self.param_a * 4.0);
            }
            QuantPreset::Kingman => {
                self.param_a = [0.5, 1.0, 2.0][sc]; // CV^2
                self.param_b = [0.65, 0.78, 0.88][sc]; // target rho
                self.hist_a.push(1.0);
            }
            QuantPreset::LittlesLaw => {
                self.param_a = [3.2, 5.0, 2.1][sc]; // arrival lambda
                self.param_b = [1.4, 1.2, 0.9][sc]; // mean sojourn W
                self.hist_a.push(self.param_a * self.param_b);
                self.hist_b.push(self.param_a * self.param_b);
            }
            QuantPreset::JacksonNet => {
                self.param_a = [0.20, 0.35, 0.45][sc]; // feedback p31
                self.param_b = [4.0, 3.6, 3.2][sc]; // service rate mu
                self.hist_a.push(1.0);
            }
            QuantPreset::Kanban => {
                self.param_a = [6.0, 10.0, 3.0][sc]; // WIP cap K
                self.param_b = 0.0; // active WIP
                self.samples = vec![1.0, 1.0, 1.0, 1.0];
            }
            QuantPreset::PriorityMm1 => {
                self.param_a = [0.74, 0.68, 0.86][sc]; // total rho
                self.param_b = [0.5, 0.25, 0.4][sc]; // hi-prio share
                self.hist_a.push(0.4);
                self.hist_b.push(1.2);
            }
            QuantPreset::TandemBlocking => {
                self.param_a = [4.0, 0.0, 6.0][sc]; // buffer cap B
                self.param_b = 0.0; // buf occ
            }
            QuantPreset::GbmSp500 => {
                self.param_a = [0.08, -0.04, 0.0][sc]; // mu
                self.param_b = [0.18, 0.40, 0.22][sc]; // sigma
                self.aux_a = 100.0;
                self.aux_b = 100.0;
                self.hist_a.push(100.0);
                self.hist_b.push(100.0);
            }
            QuantPreset::BsGreeks => {
                self.param_a = [100.0, 88.0, 100.0][sc]; // strike K
                self.param_b = [0.20, 0.20, 0.35][sc]; // vol sigma
                self.aux_a = 100.0; // spot S
            }
            QuantPreset::ImpSampling => {
                self.param_a = [3.5, 4.5, 3.0][sc]; // barrier a
                self.hist_a.push(0.0);
                self.hist_b.push(0.0);
            }
            QuantPreset::BootstrapCi => {
                let base = if sc == 1 { 2.0 } else { 0.8 };
                self.samples = (0..24)
                    .map(|i| base + ((i as f64 * 0.37).sin().abs()) * (1.2 + 0.5 * sc as f64))
                    .collect();
                self.aux_a = 1.0;
                self.aux_b = 1.6;
            }
            QuantPreset::SobolQmc => {
                self.param_a = [0.0, 1.0, 2.0][sc]; // 0=Halton(2,3), 1=Halton(3,5), 2=PRNG
            }
            QuantPreset::VarCvar => {
                self.param_a = [0.95, 0.99, 0.95][sc]; // alpha
                self.param_b = [1.0, 1.2, 1.8][sc]; // tail mult
                self.aux_a = 1.65;
                self.aux_b = 2.06;
            }
            QuantPreset::BarrierBridge => {
                self.param_a = [125.0, 112.0, 160.0][sc]; // barrier H
                self.aux_a = 100.0;
                self.hist_a.push(100.0);
            }
        }
    }

    fn push_ring(v: &mut Vec<f64>, val: f64) {
        if v.len() >= CAP {
            v.remove(0);
        }
        v.push(val);
    }

    pub fn step(&mut self, _dt: f64) {
        self.steps += 1;
        match self.preset {
            QuantPreset::Mmc => self.step_mmc(),
            QuantPreset::Kingman => self.step_kingman(),
            QuantPreset::LittlesLaw => self.step_littles(),
            QuantPreset::JacksonNet => self.step_jackson(),
            QuantPreset::Kanban => self.step_kanban(),
            QuantPreset::PriorityMm1 => self.step_priority(),
            QuantPreset::TandemBlocking => self.step_tandem(),
            QuantPreset::GbmSp500 => self.step_gbm(),
            QuantPreset::BsGreeks => self.step_bs(),
            QuantPreset::ImpSampling => self.step_imp(),
            QuantPreset::BootstrapCi => self.step_bootstrap(),
            QuantPreset::SobolQmc => self.step_sobol(),
            QuantPreset::VarCvar => self.step_var(),
            QuantPreset::BarrierBridge => self.step_barrier(),
        }
    }

    fn step_mmc(&mut self) {
        let c = self.param_b.max(1.0);
        let arr = (self.rng.next_f64() < self.param_a * 0.65) as u64;
        let busy_pre = (self.count_a as f64).min(c);
        let p_dep = (busy_pre / c) * 0.65;
        let dep = (self.rng.next_f64() < p_dep) as u64;
        self.count_a = (self.count_a + arr).saturating_sub(dep).min(18);
        let busy = (self.count_a as f64).min(c);
        Self::push_ring(&mut self.hist_a, self.count_a as f64);
        Self::push_ring(&mut self.hist_b, busy);
        self.aux_a = busy / c;
    }

    fn step_kingman(&mut self) {
        let osc = 0.14 * ((self.steps as f64) * 0.04).sin();
        let rho = (self.param_b + osc).clamp(0.10, 0.94);
        let wq = self.param_a * (rho / (1.0 - rho)) * 0.5;
        Self::push_ring(&mut self.hist_a, wq.min(12.0));
        self.aux_a = wq;
        self.aux_b = rho;
    }

    fn step_littles(&mut self) {
        let w = (self.param_b + self.rng.next_normal() * 0.15).max(0.2);
        let l_emp = self.param_a * w;
        self.aux_a = if self.steps == 1 {
            l_emp
        } else {
            0.85 * self.aux_a + 0.15 * l_emp
        };
        self.aux_b = l_emp;
        Self::push_ring(&mut self.hist_a, self.aux_a);
        Self::push_ring(&mut self.hist_b, self.param_a * self.param_b);
    }

    fn step_jackson(&mut self) {
        let eff_lam = 1.6 / (1.0 - self.param_a).max(0.1);
        let rho = eff_lam / self.param_b;
        let l_tot = 3.0 * (rho / (1.0 - rho).max(0.05));
        Self::push_ring(&mut self.hist_a, l_tot + self.rng.next_normal() * 0.25);
        self.aux_a = eff_lam;
        self.aux_b = rho;
    }

    fn step_kanban(&mut self) {
        let rel = self.rng.next_f64() * 2.0;
        self.param_b = (self.param_b + rel - self.rng.next_f64() * 1.9).clamp(1.0, self.param_a);
        Self::push_ring(&mut self.hist_a, self.param_b);
        self.aux_a = self.param_b;
    }

    fn step_priority(&mut self) {
        let rho = self.param_a;
        let w1 = (0.5 * rho / (1.0 - rho * self.param_b)).max(0.05);
        let w2 = w1 / (1.0 - rho).max(0.05);
        self.aux_a = w1;
        self.aux_b = w2;
        Self::push_ring(&mut self.hist_a, w1 + self.rng.next_f64() * 0.08);
        Self::push_ring(&mut self.hist_b, w2 + self.rng.next_f64() * 0.15);
    }

    fn step_tandem(&mut self) {
        if self.rng.next_f64() < 0.72 {
            if (self.count_a as f64) < self.param_a {
                self.count_a += 1;
            } else {
                self.count_b += 1;
            }
        }
        if self.count_a > 0 && self.rng.next_f64() < 0.65 {
            self.count_a -= 1;
        }
        Self::push_ring(&mut self.hist_a, self.count_a as f64);
        Self::push_ring(&mut self.hist_b, self.count_b as f64);
    }

    fn step_gbm(&mut self) {
        let dt: f64 = 1.0 / 252.0;
        let (z1, z2) = (self.rng.next_normal(), self.rng.next_normal());
        let drift = (self.param_a - 0.5 * self.param_b * self.param_b) * dt;
        self.aux_a =
            (self.aux_a * (drift + self.param_b * dt.sqrt() * z1).exp()).clamp(30.0, 260.0);
        self.aux_b =
            (self.aux_b * (drift + self.param_b * dt.sqrt() * z2).exp()).clamp(30.0, 260.0);
        if self.hist_a.len() >= CAP {
            self.aux_a = 100.0;
            self.aux_b = 100.0;
            self.hist_a.clear();
            self.hist_b.clear();
        }
        self.hist_a.push(self.aux_a);
        self.hist_b.push(self.aux_b);
    }

    fn step_bs(&mut self) {
        self.aux_a = self.param_a * (1.0 + 0.35 * (self.steps as f64 * 0.06).sin());
        let vol = self.param_b;
        let d1 = ((self.aux_a / self.param_a).ln() + 0.5 * vol * vol) / vol;
        let delta = norm_cdf(d1);
        let call = self.aux_a * delta - self.param_a * 0.96 * norm_cdf(d1 - vol);
        self.aux_b = delta;
        Self::push_ring(&mut self.hist_a, delta);
        Self::push_ring(&mut self.hist_b, call.max(0.0));
    }

    fn step_imp(&mut self) {
        let thr = self.param_a;
        if self.rng.next_normal() > thr {
            self.count_a += 1;
        }
        let q = thr + self.rng.next_normal();
        let sample_is = if q > thr {
            (thr * thr * 0.5 - thr * q).exp()
        } else {
            0.0
        };
        let n = self.steps as f64;
        self.aux_a = (self.count_a as f64) / n;
        self.aux_b = self.aux_b * ((n - 1.0) / n) + sample_is / n;
        Self::push_ring(&mut self.hist_a, self.aux_a * 1e4);
        Self::push_ring(&mut self.hist_b, self.aux_b * 1e4);
    }

    fn step_bootstrap(&mut self) {
        let n = self.samples.len().max(1);
        let sum: f64 = (0..n)
            .map(|_| self.samples[(self.rng.next_u64() as usize) % n])
            .sum();
        Self::push_ring(&mut self.hist_a, sum / (n as f64));
        if self.hist_a.len() >= 8 {
            let mut sorted = self.hist_a.clone();
            sorted.sort_by(f64::total_cmp);
            self.aux_a = sorted[sorted.len() / 20];
            self.aux_b = sorted[(sorted.len() * 19) / 20];
        }
    }

    fn step_sobol(&mut self) {
        for _ in 0..4 {
            self.count_a += 1;
            let idx = self.count_a as usize;
            let (use_x, use_y) = if self.param_a > 1.5 {
                (self.rng.next_f64(), self.rng.next_f64())
            } else if self.param_a > 0.5 {
                (van_der_corput(idx, 3), van_der_corput(idx, 5))
            } else {
                (van_der_corput(idx, 2), van_der_corput(idx, 3))
            };
            if use_x * use_x + use_y * use_y <= 1.0 {
                self.count_b += 1;
            }
            if self.pts.len() >= CAP {
                self.pts.remove(0);
            }
            self.pts.push([use_x, use_y]);
        }
        self.aux_a = 4.0 * (self.count_b as f64) / (self.count_a as f64);
        Self::push_ring(&mut self.hist_a, (self.aux_a - core::f64::consts::PI).abs());
    }

    fn step_var(&mut self) {
        Self::push_ring(
            &mut self.hist_a,
            self.rng.next_normal().abs() * self.param_b,
        );
        let mut sorted = self.hist_a.clone();
        sorted.sort_by(f64::total_cmp);
        let cut = ((sorted.len() as f64 * self.param_a) as usize).min(sorted.len() - 1);
        self.aux_a = sorted[cut];
        let tail = &sorted[cut..];
        self.aux_b = tail.iter().sum::<f64>() / (tail.len().max(1) as f64);
    }

    fn step_barrier(&mut self) {
        let dt: f64 = 1.0 / 128.0;
        let prev = self.aux_a;
        self.aux_a *= (0.04 * dt + 0.24 * dt.sqrt() * self.rng.next_normal()).exp();
        let b = self.param_a;
        self.aux_b = if self.aux_a >= b || prev >= b {
            self.count_a += 1;
            1.0
        } else {
            (-2.0 * (b - prev) * (b - self.aux_a) / (0.24 * 0.24 * dt * prev * self.aux_a)).exp()
        };
        if self.hist_a.len() >= CAP || self.aux_a >= b {
            self.aux_a = 100.0;
            self.hist_a.clear();
        }
        self.hist_a.push(self.aux_a.clamp(60.0, b + 5.0));
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match (self.preset, self.scenario) {
            (QuantPreset::Mmc, 0) => "Load rho=0.72",
            (QuantPreset::Mmc, 1) => "Heavy rho=0.90",
            (QuantPreset::Mmc, _) => "c=5 Servers",
            (QuantPreset::Kingman, 0) => "Low CV=0.7",
            (QuantPreset::Kingman, 1) => "Poisson CV=1",
            (QuantPreset::Kingman, _) => "Bursty CV=1.4",
            (QuantPreset::LittlesLaw, 0) => "Steady lam=3.2",
            (QuantPreset::LittlesLaw, 1) => "Burst lam=5.0",
            (QuantPreset::LittlesLaw, _) => "Fast Drain",
            (QuantPreset::JacksonNet, 0) => "Feedback 20%",
            (QuantPreset::JacksonNet, 1) => "Feedback 35%",
            (QuantPreset::JacksonNet, _) => "Near Sat",
            (QuantPreset::Kanban, 0) => "Cap K=6",
            (QuantPreset::Kanban, 1) => "Cap K=10",
            (QuantPreset::Kanban, _) => "Tight K=3",
            (QuantPreset::PriorityMm1, 0) => "50/50 Split",
            (QuantPreset::PriorityMm1, 1) => "25% High Prio",
            (QuantPreset::PriorityMm1, _) => "Heavy rho=0.86",
            (QuantPreset::TandemBlocking, 0) => "Buffer B=4",
            (QuantPreset::TandemBlocking, 1) => "Zero Buf B=0",
            (QuantPreset::TandemBlocking, _) => "Buffer B=6",
            (QuantPreset::GbmSp500, 0) => "Bull 8% v18%",
            (QuantPreset::GbmSp500, 1) => "Stress v40%",
            (QuantPreset::GbmSp500, _) => "Zero Drift",
            (QuantPreset::BsGreeks, 0) => "ATM K=100",
            (QuantPreset::BsGreeks, 1) => "ITM K=88",
            (QuantPreset::BsGreeks, _) => "High Vol 35%",
            (QuantPreset::ImpSampling, 0) => "Tail z>3.5",
            (QuantPreset::ImpSampling, 1) => "Rare z>4.5",
            (QuantPreset::ImpSampling, _) => "Tail z>3.0",
            (QuantPreset::BootstrapCi, 0) => "n=24 Skew",
            (QuantPreset::BootstrapCi, 1) => "n=24 Shifted",
            (QuantPreset::BootstrapCi, _) => "High Disp",
            (QuantPreset::SobolQmc, 0) => "Halton (2,3)",
            (QuantPreset::SobolQmc, 1) => "Halton (3,5)",
            (QuantPreset::SobolQmc, _) => "PRNG Baseline",
            (QuantPreset::VarCvar, 0) => "95% Tail",
            (QuantPreset::VarCvar, 1) => "99% Tail",
            (QuantPreset::VarCvar, _) => "Fat-Tail 1.8x",
            (QuantPreset::BarrierBridge, 0) => "Barrier H=125",
            (QuantPreset::BarrierBridge, 1) => "Tight H=112",
            (QuantPreset::BarrierBridge, _) => "Far H=160",
        }
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        match self.preset {
            QuantPreset::Mmc => format!("rho={:.2} < 1.0 c={:.0}", self.param_a, self.param_b),
            QuantPreset::Kingman => format!("Wq={:.2} rho={:.2}", self.aux_a, self.aux_b),
            QuantPreset::LittlesLaw => {
                format!("L_emp={:.2} ~ lam*W={:.2}", self.aux_a, self.aux_b)
            }
            QuantPreset::JacksonNet => {
                format!("lam_eff={:.2} rho={:.2}", self.aux_a, self.aux_b)
            }
            QuantPreset::Kanban => format!("WIP={:.1} <= K={:.0}", self.aux_a, self.param_a),
            QuantPreset::PriorityMm1 => format!("W1={:.2} <= W2={:.2}", self.aux_a, self.aux_b),
            QuantPreset::TandemBlocking => {
                format!(
                    "buf={}/{:.0} blk={}",
                    self.count_a, self.param_a, self.count_b
                )
            }
            QuantPreset::GbmSp500 => format!("S_t={:.2} > 0", self.aux_a),
            QuantPreset::BsGreeks => format!("Delta={:.3} in [0,1]", self.aux_b),
            QuantPreset::ImpSampling => format!("IS={:.2e}", self.aux_b),
            QuantPreset::BootstrapCi => format!("CI95=[{:.2}, {:.2}]", self.aux_a, self.aux_b),
            QuantPreset::SobolQmc => format!("pi_hat={:.4} n={}", self.aux_a, self.count_a),
            QuantPreset::VarCvar => format!("CVaR={:.2} >= VaR={:.2}", self.aux_b, self.aux_a),
            QuantPreset::BarrierBridge => format!("hits={} H={:.0}", self.count_a, self.param_a),
        }
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        match self.preset {
            QuantPreset::Mmc => format!("Q={} util={:.0}%", self.count_a, self.aux_a * 100.0),
            QuantPreset::Kingman => format!("Wq={:.2}x", self.aux_a),
            QuantPreset::LittlesLaw => format!("L={:.2}", self.aux_a),
            QuantPreset::JacksonNet => format!("rho={:.2}", self.aux_b),
            QuantPreset::Kanban => format!("WIP={:.1}/{:.0}", self.aux_a, self.param_a),
            QuantPreset::PriorityMm1 => format!("W1={:.2} W2={:.2}", self.aux_a, self.aux_b),
            QuantPreset::TandemBlocking => format!("dropped={}", self.count_b),
            QuantPreset::GbmSp500 => format!("S1={:.1} S2={:.1}", self.aux_a, self.aux_b),
            QuantPreset::BsGreeks => format!("S={:.1} d={:.2}", self.aux_a, self.aux_b),
            QuantPreset::ImpSampling => format!("crude={:.2e}", self.aux_a),
            QuantPreset::BootstrapCi => format!("lo={:.2} hi={:.2}", self.aux_a, self.aux_b),
            QuantPreset::SobolQmc => {
                format!("err={:.4}", (self.aux_a - core::f64::consts::PI).abs())
            }
            QuantPreset::VarCvar => format!("VaR={:.2} CVaR={:.2}", self.aux_a, self.aux_b),
            QuantPreset::BarrierBridge => format!("S={:.1} p_hit={:.2}", self.aux_a, self.aux_b),
        }
    }

    #[must_use]
    pub fn plot_data(&self) -> PlotData {
        let mut bars = Vec::new();
        if self.preset == QuantPreset::BootstrapCi || self.preset == QuantPreset::VarCvar {
            let mut bins = [0u32; 12];
            let max_v = self
                .hist_a
                .iter()
                .copied()
                .fold(1.0_f64, f64::max)
                .max(1e-3);
            for &v in &self.hist_a {
                let bi = ((v / max_v) * 11.0).clamp(0.0, 11.0) as usize;
                bins[bi] += 1;
            }
            let top = (*bins.iter().max().unwrap_or(&1)).max(1) as f32;
            bars = bins.iter().map(|&c| (c as f32) / top).collect();
        }
        PlotData {
            bars,
            line_a: self.hist_a.iter().map(|&v| v as f32).collect(),
            line_b: self.hist_b.iter().map(|&v| v as f32).collect(),
            pts: self
                .pts
                .iter()
                .map(|&[x, y]| [x as f32, y as f32])
                .collect(),
            title_a: self.scenario_label(),
            title_b: "",
        }
    }
}

#[derive(Debug, Clone)]
pub struct QuantController {
    pub sim: QuantSim,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl QuantController {
    #[must_use]
    pub fn new(preset: QuantPreset, reduced_motion: bool) -> Self {
        Self {
            sim: QuantSim::new(preset, 0),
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
        self.sim = QuantSim::new(self.sim.preset, self.sim.scenario);
        self.dirty = true;
    }

    pub fn next_scenario(&mut self) {
        self.sim = QuantSim::new(self.sim.preset, (self.sim.scenario + 1) % 3);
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
    fn all_14_quant_presets_step_cycle_reset_and_satisfy_contracts() {
        assert!(QuantPreset::from_attr("missing").is_none());
        assert!((capped_dpr(f64::NAN) - 1.0).abs() < 1e-9);
        assert!((capped_dpr(4.0) - 2.0).abs() < 1e-9);
        assert_eq!(bounded_canvas_dims(-1.0, 0.0, 1.5), (960, 540, 1.5));
        assert_eq!(bounded_canvas_dims(640.0, 360.0, 2.0), (1280, 720, 2.0));
        let mut r0 = Xorshift64::new(0);
        assert_ne!(r0.next_u64(), 0);
        assert!(norm_cdf(-2.0) < 0.05 && norm_cdf(2.0) > 0.95);

        let presets = [
            "mmc",
            "kingman",
            "littles_law",
            "jackson_net",
            "kanban",
            "priority_mm1",
            "tandem_blocking",
            "gbm_sp500",
            "bs_greeks",
            "imp_sampling",
            "bootstrap_ci",
            "sobol_qmc",
            "var_cvar",
            "barrier_bridge",
        ];
        for attr in presets {
            let p = QuantPreset::from_attr(attr).expect("preset");
            let mut c = QuantController::new(p, true);
            assert!(c.is_reduced_motion());
            assert!(!c.is_playing());
            c.advance_frame(0.016);
            assert_eq!(c.sim.steps, 0);
            c.toggle_play();
            for _ in 0..200 {
                c.advance_frame(0.016);
            }
            c.advance_frame(f64::NAN);
            assert_eq!(c.sim.steps, 200);
            assert!(c.should_render());
            c.mark_rendered();
            assert!(!c.should_render());
            assert!(!c.should_update_readout(f64::NAN));
            assert!(c.should_update_readout(0.0));
            assert!(!c.should_update_readout(5.0));
            assert!(!c.sim.invariant_text().is_empty());
            assert!(!c.sim.metric_text().is_empty());
            let plot = c.sim.plot_data();
            assert!(!plot.title_a.is_empty());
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

        // Contract assertions
        let mut kanban = QuantController::new(QuantPreset::Kanban, false);
        for _ in 0..60 {
            kanban.advance_frame(0.016);
            assert!(kanban.sim.param_b <= kanban.sim.param_a);
        }
        let mut var = QuantController::new(QuantPreset::VarCvar, false);
        for _ in 0..80 {
            var.advance_frame(0.016);
        }
        assert!(var.sim.aux_b >= var.sim.aux_a);

        // Edge hits for imp_sampling + barrier_bridge wrap
        let mut imp = QuantSim::new(QuantPreset::ImpSampling, 2);
        imp.param_a = 1.0;
        for _ in 0..80 {
            imp.step(0.016);
        }
        assert!(imp.count_a > 0);
        let mut bar = QuantSim::new(QuantPreset::BarrierBridge, 1);
        for _ in 0..800 {
            bar.step(0.016);
        }
    }
}

#[cfg(test)]
mod van_der_corput_digit_pins {
    use super::van_der_corput;

    fn close(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 1e-12
    }

    #[test]
    fn base_two_and_three_digit_values() {
        assert!(close(van_der_corput(1, 2), 0.5));
        assert!(close(van_der_corput(2, 2), 0.25));
        assert!(close(van_der_corput(3, 2), 0.75));
        assert!(close(van_der_corput(4, 2), 0.125));
        assert!(close(van_der_corput(6, 2), 0.375));
        assert!(close(van_der_corput(1, 3), 1.0 / 3.0));
        assert!(close(van_der_corput(3, 3), 1.0 / 9.0));
        assert!(close(van_der_corput(4, 3), 4.0 / 9.0));
        assert!(close(van_der_corput(5, 3), 7.0 / 9.0));
    }
}

#[cfg(test)]
mod canvas_cap_bounds_pins {
    use super::bounded_canvas_dims;

    #[test]
    fn width_and_height_caps_at_2560_and_1440_are_pinned_either_side() {
        let (below_w, below_h, below_s) = bounded_canvas_dims(1250.0, 700.0, 2.0);
        assert_eq!((below_w, below_h), (2500, 1400));
        assert!((below_s - 2.0).abs() < 1e-9);

        let (at_w, at_h, at_s) = bounded_canvas_dims(1300.0, 740.0, 2.0);
        assert_eq!((at_w, at_h), (2560, 1440));
        assert!((at_s - 2.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod readout_interval_edges {
    use super::*;

    #[test]
    fn readout_fires_at_exactly_120_and_240_ms_not_just_before() {
        let mut c = QuantController::new(QuantPreset::from_attr("mmc").expect("preset"), false);
        assert!(c.should_update_readout(0.0));
        assert!(!c.should_update_readout(119.999));
        assert!(c.should_update_readout(120.0));
        assert!(!c.should_update_readout(239.999));
        assert!(c.should_update_readout(240.0));
    }
}
