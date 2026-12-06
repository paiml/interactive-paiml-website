//! Pure-Rust dynamical systems and orbital mechanics cores for all 9 `chaos-web` presets.
//!
//! 3D WebGL2 presets: `keplerian_j2`, `figure_eight`, `lorenz`
//! 2D Canvas2D presets: `seir`, `lotka_volterra`, `double_pendulum`, `harmonic`, `wave_1d`, `heat_1d`

use crate::math::{
    Camera3D, SceneBatch, Vec3, AMBER_GOLD, BORDER_DIM, CORAL, CYAN, EMERALD, INK_LIGHT,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 120.0;
const TRAIL_CAP: usize = 220;
const GRID_N: usize = 64;

/// Supported `data-sim-preset` values in `chaos-web`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChaosPreset {
    KeplerianJ2,
    FigureEight,
    Lorenz,
    Seir,
    LotkaVolterra,
    DoublePendulum,
    Harmonic,
    Wave1d,
    Heat1d,
}

impl ChaosPreset {
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "keplerian_j2" => Some(Self::KeplerianJ2),
            "figure_eight" => Some(Self::FigureEight),
            "lorenz" => Some(Self::Lorenz),
            "seir" => Some(Self::Seir),
            "lotka_volterra" => Some(Self::LotkaVolterra),
            "double_pendulum" => Some(Self::DoublePendulum),
            "harmonic" => Some(Self::Harmonic),
            "wave_1d" => Some(Self::Wave1d),
            "heat_1d" => Some(Self::Heat1d),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is_3d(self) -> bool {
        matches!(self, Self::KeplerianJ2 | Self::FigureEight | Self::Lorenz)
    }

    #[must_use]
    pub const fn default_camera(self) -> Camera3D {
        match self {
            Self::KeplerianJ2 => Camera3D::new(Vec3::new(0.0, 0.0, 0.0), 0.72, 0.42, 7.6),
            Self::FigureEight => Camera3D::new(Vec3::new(0.0, 0.0, 0.0), 0.48, 0.36, 5.2),
            _ => Camera3D::new(Vec3::new(0.0, 0.0, 0.0), 0.65, 0.34, 6.2),
        }
    }
}

#[derive(Debug, Clone)]
pub struct KeplerState {
    pub r: [f64; 3],
    pub v: [f64; 3],
    pub trail: Vec<[f32; 3]>,
    pub j2: f64,
    pub t: f64,
    pub steps: u64,
    pub e0: f64,
    pub scenario: usize,
}

impl KeplerState {
    #[must_use]
    pub fn new(scenario: usize) -> Self {
        let (r, v, j2) = match scenario % 3 {
            0 => ([2.2, 0.0, 0.0], [0.0, 0.42, 0.68], 0.045),
            1 => ([1.3, 0.0, 0.0], [0.0, 0.34, 1.05], 0.032),
            _ => ([2.0, 0.0, 0.0], [0.0, 0.05, 0.707], 0.0),
        };
        let e0 = Self::energy(r, v, j2);
        let mut s = Self {
            r,
            v,
            trail: Vec::with_capacity(TRAIL_CAP),
            j2,
            t: 0.0,
            steps: 0,
            e0,
            scenario: scenario % 3,
        };
        s.record_trail();
        s
    }

    fn energy(r: [f64; 3], v: [f64; 3], j2: f64) -> f64 {
        let r2 = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
        let dist = r2.sqrt().max(0.35);
        let v2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
        let mut e = 0.5 * v2 - 1.0 / dist;
        if j2 > 0.0 {
            let z2 = r[1] * r[1] / r2.max(0.1);
            e += j2 * (3.0 * z2 - 1.0) / (2.0 * dist * dist * dist);
        }
        e
    }

    fn accel(&self, r: [f64; 3]) -> [f64; 3] {
        let r2 = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).max(0.18);
        let inv_r3 = 1.0 / (r2 * r2.sqrt());
        let z2 = r[1] * r[1] / r2;
        let p = 1.5 * self.j2 / r2;
        let k_eq = 1.0 + p * (1.0 - 5.0 * z2);
        let k_pol = 1.0 + p * (3.0 - 5.0 * z2);
        [
            -r[0] * inv_r3 * k_eq,
            -r[1] * inv_r3 * k_pol,
            -r[2] * inv_r3 * k_eq,
        ]
    }

    fn record_trail(&mut self) {
        if self.trail.len() >= TRAIL_CAP {
            self.trail.remove(0);
        }
        self.trail
            .push([self.r[0] as f32, self.r[1] as f32, self.r[2] as f32]);
    }

    pub fn step(&mut self, dt: f64) {
        let sub = 6;
        let h = dt / (sub as f64);
        for _ in 0..sub {
            let a0 = self.accel(self.r);
            let mut r1 = [0.0; 3];
            let mut vh = [0.0; 3];
            for k in 0..3 {
                vh[k] = self.v[k] + 0.5 * h * a0[k];
                r1[k] = self.r[k] + h * vh[k];
            }
            let a1 = self.accel(r1);
            for k in 0..3 {
                self.v[k] = vh[k] + 0.5 * h * a1[k];
                self.r[k] = r1[k];
            }
        }
        self.t += dt;
        self.steps += 1;
        self.record_trail();
    }

    #[must_use]
    pub fn energy_drift(&self) -> f64 {
        let e = Self::energy(self.r, self.v, self.j2);
        (e - self.e0).abs() / self.e0.abs().max(1e-6)
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match self.scenario {
            0 => "Sun-Sync J2",
            1 => "Molniya e=0.68",
            _ => "Kepler J2=0",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FigureEightState {
    pub pos: [[f64; 3]; 3],
    pub vel: [[f64; 3]; 3],
    pub trails: [Vec<[f32; 3]>; 3],
    pub l0: [f64; 3],
    pub steps: u64,
    pub scenario: usize,
}

impl FigureEightState {
    #[must_use]
    pub fn new(scenario: usize) -> Self {
        let (p0, p1, p2, v0, v1, v2) = match scenario % 3 {
            0 => (
                [-0.970_004_36, 0.0, 0.243_087_53],
                [0.970_004_36, 0.0, -0.243_087_53],
                [0.0, 0.0, 0.0],
                [0.466_203_685, 0.0, 0.432_365_73],
                [0.466_203_685, 0.0, 0.432_365_73],
                [-0.932_407_37, 0.0, -0.864_731_46],
            ),
            1 => (
                [-0.970_004_36, 0.14, 0.243_087_53],
                [0.970_004_36, -0.14, -0.243_087_53],
                [0.0, 0.0, 0.0],
                [0.466_203_685, -0.10, 0.432_365_73],
                [0.466_203_685, 0.10, 0.432_365_73],
                [-0.932_407_37, 0.0, -0.864_731_46],
            ),
            _ => (
                [1.15, 0.0, 0.0],
                [-0.575, 0.0, 0.995_9],
                [-0.575, 0.0, -0.995_9],
                [0.0, 0.08, 0.72],
                [-0.623_5, -0.04, -0.36],
                [0.623_5, -0.04, -0.36],
            ),
        };
        let pos = [p0, p1, p2];
        let vel = [v0, v1, v2];
        let l0 = Self::angular_momentum(&pos, &vel);
        let mut s = Self {
            pos,
            vel,
            trails: [
                Vec::with_capacity(TRAIL_CAP),
                Vec::with_capacity(TRAIL_CAP),
                Vec::with_capacity(TRAIL_CAP),
            ],
            l0,
            steps: 0,
            scenario: scenario % 3,
        };
        s.record();
        s
    }

    fn angular_momentum(pos: &[[f64; 3]; 3], vel: &[[f64; 3]; 3]) -> [f64; 3] {
        let mut l = [0.0; 3];
        for i in 0..3 {
            let (p, v) = (pos[i], vel[i]);
            l[0] += p[1] * v[2] - p[2] * v[1];
            l[1] += p[2] * v[0] - p[0] * v[2];
            l[2] += p[0] * v[1] - p[1] * v[0];
        }
        l
    }

    fn accels(pos: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
        let mut acc = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in (i + 1)..3 {
                let dx = pos[j][0] - pos[i][0];
                let dy = pos[j][1] - pos[i][1];
                let dz = pos[j][2] - pos[i][2];
                let d2 = (dx * dx + dy * dy + dz * dz).max(0.04);
                let inv_d3 = 1.0 / (d2 * d2.sqrt());
                let fx = dx * inv_d3;
                let fy = dy * inv_d3;
                let fz = dz * inv_d3;
                acc[i][0] += fx;
                acc[i][1] += fy;
                acc[i][2] += fz;
                acc[j][0] -= fx;
                acc[j][1] -= fy;
                acc[j][2] -= fz;
            }
        }
        acc
    }

    fn record(&mut self) {
        for i in 0..3 {
            if self.trails[i].len() >= TRAIL_CAP {
                self.trails[i].remove(0);
            }
            self.trails[i].push([
                (self.pos[i][0] * 1.45) as f32,
                (self.pos[i][1] * 1.45) as f32,
                (self.pos[i][2] * 1.45) as f32,
            ]);
        }
    }

    pub fn step(&mut self, dt: f64) {
        let sub = 8;
        let h = dt / (sub as f64);
        for _ in 0..sub {
            let a0 = Self::accels(&self.pos);
            for ((p, v), acc0) in self.pos.iter_mut().zip(&mut self.vel).zip(&a0) {
                for k in 0..3 {
                    v[k] += 0.5 * h * acc0[k];
                    p[k] += h * v[k];
                }
            }
            let a1 = Self::accels(&self.pos);
            for (v, acc1) in self.vel.iter_mut().zip(&a1) {
                for k in 0..3 {
                    v[k] += 0.5 * h * acc1[k];
                }
            }
        }
        self.steps += 1;
        self.record();
    }

    #[must_use]
    pub fn momentum_drift(&self) -> f64 {
        let l = Self::angular_momentum(&self.pos, &self.vel);
        let dx = l[0] - self.l0[0];
        let dy = l[1] - self.l0[1];
        let dz = l[2] - self.l0[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match self.scenario {
            0 => "Exact Figure-8",
            1 => "3D Inclined",
            _ => "Lagrange Ring",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LorenzState {
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub trail_a: Vec<[f32; 3]>,
    pub trail_b: Vec<[f32; 3]>,
    pub rho: f64,
    pub steps: u64,
    pub scenario: usize,
}

impl LorenzState {
    #[must_use]
    pub fn new(scenario: usize) -> Self {
        let rho = match scenario % 3 {
            0 => 28.0,
            1 => 35.0,
            _ => 21.0,
        };
        let a = [1.0, 1.0, 1.0];
        let b = [1.001, 1.0, 1.0];
        let mut s = Self {
            a,
            b,
            trail_a: Vec::with_capacity(TRAIL_CAP),
            trail_b: Vec::with_capacity(TRAIL_CAP),
            rho,
            steps: 0,
            scenario: scenario % 3,
        };
        s.record();
        s
    }

    fn deriv(s: [f64; 3], rho: f64) -> [f64; 3] {
        [
            10.0 * (s[1] - s[0]),
            s[0] * (rho - s[2]) - s[1],
            s[0] * s[1] - (8.0 / 3.0) * s[2],
        ]
    }

    fn rk4(s: [f64; 3], rho: f64, dt: f64) -> [f64; 3] {
        let k1 = Self::deriv(s, rho);
        let s2 = [
            s[0] + 0.5 * dt * k1[0],
            s[1] + 0.5 * dt * k1[1],
            s[2] + 0.5 * dt * k1[2],
        ];
        let k2 = Self::deriv(s2, rho);
        let s3 = [
            s[0] + 0.5 * dt * k2[0],
            s[1] + 0.5 * dt * k2[1],
            s[2] + 0.5 * dt * k2[2],
        ];
        let k3 = Self::deriv(s3, rho);
        let s4 = [s[0] + dt * k3[0], s[1] + dt * k3[1], s[2] + dt * k3[2]];
        let k4 = Self::deriv(s4, rho);
        [
            s[0] + (dt / 6.0) * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]),
            s[1] + (dt / 6.0) * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]),
            s[2] + (dt / 6.0) * (k1[2] + 2.0 * k2[2] + 2.0 * k3[2] + k4[2]),
        ]
    }

    fn scale_pt(p: [f64; 3]) -> [f32; 3] {
        [
            (p[0] * 0.085) as f32,
            ((p[2] - 25.0) * 0.085) as f32,
            (p[1] * 0.085) as f32,
        ]
    }

    fn record(&mut self) {
        if self.trail_a.len() >= TRAIL_CAP {
            self.trail_a.remove(0);
            self.trail_b.remove(0);
        }
        self.trail_a.push(Self::scale_pt(self.a));
        self.trail_b.push(Self::scale_pt(self.b));
    }

    pub fn step(&mut self, dt: f64) {
        let h = (dt * 0.35).clamp(0.002, 0.015);
        for _ in 0..2 {
            self.a = Self::rk4(self.a, self.rho, h * 0.5);
            self.b = Self::rk4(self.b, self.rho, h * 0.5);
        }
        self.steps += 1;
        self.record();
    }

    #[must_use]
    pub fn separation(&self) -> f64 {
        let dx = self.a[0] - self.b[0];
        let dy = self.a[1] - self.b[1];
        let dz = self.a[2] - self.b[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match self.scenario {
            0 => "Chaos rho=28",
            1 => "Hyper rho=35",
            _ => "Subcrit rho=21",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SeirState {
    pub y: [f64; 4], // S, E, I, R
    pub hist: Vec<[f32; 4]>,
    pub beta: f64,
    pub sigma: f64,
    pub gamma: f64,
    pub t: f64,
    pub steps: u64,
    pub scenario: usize,
}

impl SeirState {
    #[must_use]
    pub fn new(scenario: usize) -> Self {
        let (beta, sigma, gamma) = match scenario % 3 {
            0 => (0.64, 0.28, 0.18),
            1 => (0.36, 0.28, 0.22),
            _ => (0.90, 0.35, 0.16),
        };
        let y = [0.97, 0.02, 0.01, 0.0];
        Self {
            y,
            hist: vec![[0.97, 0.02, 0.01, 0.0]],
            beta,
            sigma,
            gamma,
            t: 0.0,
            steps: 0,
            scenario: scenario % 3,
        }
    }

    pub fn step(&mut self, dt: f64) {
        let h = dt * 2.4;
        let [s, e, i, r] = self.y;
        let ds = -self.beta * s * i;
        let de = self.beta * s * i - self.sigma * e;
        let di = self.sigma * e - self.gamma * i;
        let dr = self.gamma * i;
        let ns = (s + h * ds).clamp(0.0, 1.0);
        let ne = (e + h * de).clamp(0.0, 1.0);
        let ni = (i + h * di).clamp(0.0, 1.0);
        let nr = (r + h * dr).clamp(0.0, 1.0);
        let sum = (ns + ne + ni + nr).max(1e-9);
        self.y = [ns / sum, ne / sum, ni / sum, nr / sum];
        self.t += h;
        self.steps += 1;
        if self.hist.len() >= TRAIL_CAP {
            self.hist.remove(0);
        }
        self.hist.push([
            self.y[0] as f32,
            self.y[1] as f32,
            self.y[2] as f32,
            self.y[3] as f32,
        ]);
    }

    #[must_use]
    pub fn total_mass(&self) -> f64 {
        self.y.iter().sum()
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match self.scenario {
            0 => "R0=3.56 Wave",
            1 => "Suppressed",
            _ => "High R0=5.6",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LotkaState {
    pub x: f64,
    pub y: f64,
    pub v0: f64,
    pub hist: Vec<[f32; 2]>,
    pub params: [f64; 4], // alpha, beta, delta, gamma
    pub steps: u64,
    pub scenario: usize,
}

impl LotkaState {
    #[must_use]
    pub fn new(scenario: usize) -> Self {
        let (x, y, params) = match scenario % 3 {
            0 => (2.0, 0.9, [1.1, 0.65, 0.45, 0.85]),
            1 => (2.6, 1.5, [1.3, 0.70, 0.55, 0.90]),
            _ => (1.8, 0.6, [0.9, 0.50, 0.40, 1.0]),
        };
        let v0 = Self::first_integral(x, y, params);
        Self {
            x,
            y,
            v0,
            hist: vec![[x as f32, y as f32]],
            params,
            steps: 0,
            scenario: scenario % 3,
        }
    }

    fn first_integral(x: f64, y: f64, [a, b, d, g]: [f64; 4]) -> f64 {
        d * x - g * x.max(1e-6).ln() + b * y - a * y.max(1e-6).ln()
    }

    pub fn step(&mut self, dt: f64) {
        let h = dt * 1.6;
        let [a, b, d, g] = self.params;
        for _ in 0..4 {
            let sub = h * 0.25;
            self.x = (self.x * (1.0 + sub * (a - b * self.y))).max(0.05);
            self.y = (self.y * (1.0 + sub * (d * self.x - g))).max(0.05);
        }
        self.steps += 1;
        if self.hist.len() >= TRAIL_CAP {
            self.hist.remove(0);
        }
        self.hist.push([self.x as f32, self.y as f32]);
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match self.scenario {
            0 => "Cycle Balanced",
            1 => "Prey Boom",
            _ => "Apex Damp",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DoublePendulumState {
    pub th1: f64,
    pub th2: f64,
    pub w1: f64,
    pub w2: f64,
    pub b_th1: f64,
    pub b_th2: f64,
    pub b_w1: f64,
    pub b_w2: f64,
    pub trail: Vec<[f32; 2]>,
    pub e0: f64,
    pub steps: u64,
    pub scenario: usize,
}

impl DoublePendulumState {
    #[must_use]
    pub fn new(scenario: usize) -> Self {
        let (th1, th2) = match scenario % 3 {
            0 => (2.15, 2.55),
            1 => (0.55, -0.45),
            _ => (2.95, 2.95),
        };
        let e0 = Self::energy(th1, th2, 0.0, 0.0);
        Self {
            th1,
            th2,
            w1: 0.0,
            w2: 0.0,
            b_th1: th1 + 0.002,
            b_th2: th2,
            b_w1: 0.0,
            b_w2: 0.0,
            trail: Vec::with_capacity(TRAIL_CAP),
            e0,
            steps: 0,
            scenario: scenario % 3,
        }
    }

    fn energy(th1: f64, th2: f64, w1: f64, w2: f64) -> f64 {
        let d = th1 - th2;
        let t = 0.5 * (2.0 * w1 * w1 + w2 * w2 + 2.0 * w1 * w2 * d.cos());
        let v = -2.0 * 9.81 * th1.cos() - 9.81 * th2.cos();
        t + v
    }

    fn deriv(s: [f64; 4]) -> [f64; 4] {
        let [t1, t2, w1, w2] = s;
        let d = t1 - t2;
        let cd = d.cos();
        let sd = d.sin();
        let den = (2.0 - cd * cd).max(0.2);
        let a1 = (-9.81 * (3.0 * t1.sin() + (t1 - 2.0 * t2).sin())
            - 2.0 * sd * (w2 * w2 + w1 * w1 * cd))
            / (2.0 * den);
        let a2 = (2.0 * sd * (w1 * w1 * 2.0 + 2.0 * 9.81 * t1.cos() + w2 * w2 * cd)) / (2.0 * den);
        [w1, w2, a1.clamp(-60.0, 60.0), a2.clamp(-60.0, 60.0)]
    }

    fn advance_one(mut s: [f64; 4], dt: f64) -> [f64; 4] {
        let h = dt * 0.25;
        for _ in 0..4 {
            let k1 = Self::deriv(s);
            let k2 = Self::deriv([
                s[0] + 0.5 * h * k1[0],
                s[1] + 0.5 * h * k1[1],
                s[2] + 0.5 * h * k1[2],
                s[3] + 0.5 * h * k1[3],
            ]);
            for i in 0..4 {
                s[i] += h * k2[i];
            }
        }
        s
    }

    pub fn step(&mut self, dt: f64) {
        let a = Self::advance_one([self.th1, self.th2, self.w1, self.w2], dt * 0.55);
        [self.th1, self.th2, self.w1, self.w2] = a;
        let b = Self::advance_one([self.b_th1, self.b_th2, self.b_w1, self.b_w2], dt * 0.55);
        [self.b_th1, self.b_th2, self.b_w1, self.b_w2] = b;
        let x2 = self.th1.sin() + self.th2.sin();
        let y2 = self.th1.cos() + self.th2.cos();
        if self.trail.len() >= TRAIL_CAP {
            self.trail.remove(0);
        }
        self.trail.push([x2 as f32, y2 as f32]);
        self.steps += 1;
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match self.scenario {
            0 => "Chaotic High-E",
            1 => "Small Angle",
            _ => "Inverted 2mrad",
        }
    }
}

#[derive(Debug, Clone)]
pub struct HarmonicState {
    pub x: f64,
    pub v: f64,
    pub zeta: f64,
    pub omega0: f64,
    pub drive_amp: f64,
    pub drive_omega: f64,
    pub t: f64,
    pub trail: Vec<[f32; 2]>,
    pub steps: u64,
    pub scenario: usize,
}

impl HarmonicState {
    #[must_use]
    pub fn new(scenario: usize) -> Self {
        let (zeta, omega0, drive_amp, drive_omega) = match scenario % 3 {
            0 => (0.12, 3.2, 0.0, 0.0),
            1 => (1.0, 3.2, 0.0, 0.0),
            _ => (0.10, 3.2, 2.2, 3.15),
        };
        Self {
            x: 1.0,
            v: 0.0,
            zeta,
            omega0,
            drive_amp,
            drive_omega,
            t: 0.0,
            trail: vec![[1.0, 0.0]],
            steps: 0,
            scenario: scenario % 3,
        }
    }

    pub fn step(&mut self, dt: f64) {
        let h = dt * 0.5;
        for _ in 0..4 {
            let a = self.drive_amp * (self.drive_omega * self.t).cos()
                - 2.0 * self.zeta * self.omega0 * self.v
                - self.omega0 * self.omega0 * self.x;
            self.v += h * a * 0.5;
            self.x += h * self.v * 0.5;
            self.t += h * 0.5;
        }
        if self.trail.len() >= TRAIL_CAP {
            self.trail.remove(0);
        }
        self.trail.push([self.x as f32, (self.v * 0.3) as f32]);
        self.steps += 1;
    }

    #[must_use]
    pub fn energy(&self) -> f64 {
        0.5 * (self.v * self.v + self.omega0 * self.omega0 * self.x * self.x)
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match self.scenario {
            0 => "Underdamped",
            1 => "Critical z=1",
            _ => "Resonance",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Wave1dState {
    pub curr: Vec<f64>,
    pub prev: Vec<f64>,
    pub r2: f64,
    pub steps: u64,
    pub scenario: usize,
}

impl Wave1dState {
    #[must_use]
    pub fn new(scenario: usize) -> Self {
        let mut curr = vec![0.0; GRID_N];
        for (i, slot) in curr.iter_mut().enumerate().take(GRID_N - 1).skip(1) {
            let u = (i as f64) / ((GRID_N - 1) as f64);
            *slot = match scenario % 3 {
                0 => {
                    if u < 0.35 {
                        u / 0.35
                    } else {
                        (1.0 - u) / 0.65
                    }
                }
                1 => {
                    let d = (u - 0.5) * 9.0;
                    (-d * d).exp()
                }
                _ => (3.0 * core::f64::consts::PI * u).sin() * 0.9,
            };
        }
        Self {
            prev: curr.clone(),
            curr,
            r2: 0.64,
            steps: 0,
            scenario: scenario % 3,
        }
    }

    pub fn step(&mut self, _dt: f64) {
        for _ in 0..2 {
            let mut next = vec![0.0; GRID_N];
            for (i, slot) in next.iter_mut().enumerate().take(GRID_N - 1).skip(1) {
                *slot = 2.0 * self.curr[i] - self.prev[i]
                    + self.r2 * (self.curr[i - 1] - 2.0 * self.curr[i] + self.curr[i + 1]);
            }
            self.prev = core::mem::replace(&mut self.curr, next);
        }
        self.steps += 1;
    }

    #[must_use]
    pub fn energy(&self) -> f64 {
        let mut e = 0.0;
        for i in 1..(GRID_N - 1) {
            let ut = self.curr[i] - self.prev[i];
            let ux = self.curr[i + 1] - self.curr[i];
            e += ut * ut + self.r2 * ux * ux;
        }
        e
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match self.scenario {
            0 => "Plucked 0.35",
            1 => "Gaussian Pulse",
            _ => "Standing n=3",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Heat1dState {
    pub temp: Vec<f64>,
    pub r: f64,
    pub init_max: f64,
    pub steps: u64,
    pub scenario: usize,
}

impl Heat1dState {
    #[must_use]
    pub fn new(scenario: usize) -> Self {
        let mut temp = vec![0.0; GRID_N];
        for (i, slot) in temp.iter_mut().enumerate() {
            let u = (i as f64) / ((GRID_N - 1) as f64);
            *slot = match scenario % 3 {
                0 => {
                    if u < 0.5 {
                        1.0
                    } else {
                        0.0
                    }
                }
                1 => {
                    if (0.2..=0.35).contains(&u) || (0.65..=0.8).contains(&u) {
                        1.0
                    } else {
                        0.0
                    }
                }
                _ => {
                    let d = (u - 0.5) * 10.0;
                    (-d * d).exp()
                }
            };
        }
        Self {
            temp,
            r: 0.32,
            init_max: 1.0,
            steps: 0,
            scenario: scenario % 3,
        }
    }

    pub fn step(&mut self, _dt: f64) {
        let mut next = vec![0.0; GRID_N];
        for (i, slot) in next.iter_mut().enumerate().take(GRID_N - 1).skip(1) {
            *slot =
                self.temp[i] + self.r * (self.temp[i - 1] - 2.0 * self.temp[i] + self.temp[i + 1]);
        }
        self.temp = next;
        self.steps += 1;
    }

    #[must_use]
    pub fn peak(&self) -> f64 {
        self.temp.iter().copied().fold(0.0_f64, f64::max)
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match self.scenario {
            0 => "Step Front",
            1 => "Dual Spike",
            _ => "Gaussian Peak",
        }
    }
}

#[derive(Debug, Clone)]
pub enum ChaosSimKind {
    Kepler(KeplerState),
    FigureEight(FigureEightState),
    Lorenz(LorenzState),
    Seir(SeirState),
    Lotka(LotkaState),
    Pendulum(DoublePendulumState),
    Harmonic(HarmonicState),
    Wave(Wave1dState),
    Heat(Heat1dState),
}

#[derive(Debug, Clone)]
pub struct ChaosController {
    pub preset: ChaosPreset,
    pub sim: ChaosSimKind,
    pub camera: Camera3D,
    pub scenario: usize,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl ChaosController {
    #[must_use]
    pub fn new(preset: ChaosPreset, reduced_motion: bool) -> Self {
        let sim = Self::build_sim(preset, 0);
        Self {
            preset,
            sim,
            camera: preset.default_camera(),
            scenario: 0,
            playing: !reduced_motion,
            reduced_motion,
            dirty: true,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    fn build_sim(preset: ChaosPreset, scenario: usize) -> ChaosSimKind {
        match preset {
            ChaosPreset::KeplerianJ2 => ChaosSimKind::Kepler(KeplerState::new(scenario)),
            ChaosPreset::FigureEight => ChaosSimKind::FigureEight(FigureEightState::new(scenario)),
            ChaosPreset::Lorenz => ChaosSimKind::Lorenz(LorenzState::new(scenario)),
            ChaosPreset::Seir => ChaosSimKind::Seir(SeirState::new(scenario)),
            ChaosPreset::LotkaVolterra => ChaosSimKind::Lotka(LotkaState::new(scenario)),
            ChaosPreset::DoublePendulum => {
                ChaosSimKind::Pendulum(DoublePendulumState::new(scenario))
            }
            ChaosPreset::Harmonic => ChaosSimKind::Harmonic(HarmonicState::new(scenario)),
            ChaosPreset::Wave1d => ChaosSimKind::Wave(Wave1dState::new(scenario)),
            ChaosPreset::Heat1d => ChaosSimKind::Heat(Heat1dState::new(scenario)),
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
        self.sim = Self::build_sim(self.preset, self.scenario);
        self.camera = self.preset.default_camera();
        self.dirty = true;
    }

    pub fn next_scenario(&mut self) {
        self.scenario = (self.scenario + 1) % 3;
        self.sim = Self::build_sim(self.preset, self.scenario);
        self.dirty = true;
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.camera.orbit(-dx * 0.01, dy * 0.01);
        self.dirty = true;
    }

    pub fn zoom(&mut self, delta_y: f32) {
        let factor = if delta_y >= 0.0 { 1.08 } else { 0.92 };
        self.camera.zoom(factor);
        self.dirty = true;
    }

    pub fn advance_frame(&mut self, dt_sec: f64) {
        if !self.playing || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.001, 0.05);
        match &mut self.sim {
            ChaosSimKind::Kepler(s) => s.step(dt * 1.4),
            ChaosSimKind::FigureEight(s) => s.step(dt * 0.9),
            ChaosSimKind::Lorenz(s) => s.step(dt),
            ChaosSimKind::Seir(s) => s.step(dt),
            ChaosSimKind::Lotka(s) => s.step(dt),
            ChaosSimKind::Pendulum(s) => s.step(dt),
            ChaosSimKind::Harmonic(s) => s.step(dt),
            ChaosSimKind::Wave(s) => s.step(dt),
            ChaosSimKind::Heat(s) => s.step(dt),
        }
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

    #[must_use]
    pub const fn steps(&self) -> u64 {
        match &self.sim {
            ChaosSimKind::Kepler(s) => s.steps,
            ChaosSimKind::FigureEight(s) => s.steps,
            ChaosSimKind::Lorenz(s) => s.steps,
            ChaosSimKind::Seir(s) => s.steps,
            ChaosSimKind::Lotka(s) => s.steps,
            ChaosSimKind::Pendulum(s) => s.steps,
            ChaosSimKind::Harmonic(s) => s.steps,
            ChaosSimKind::Wave(s) => s.steps,
            ChaosSimKind::Heat(s) => s.steps,
        }
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match &self.sim {
            ChaosSimKind::Kepler(s) => s.scenario_label(),
            ChaosSimKind::FigureEight(s) => s.scenario_label(),
            ChaosSimKind::Lorenz(s) => s.scenario_label(),
            ChaosSimKind::Seir(s) => s.scenario_label(),
            ChaosSimKind::Lotka(s) => s.scenario_label(),
            ChaosSimKind::Pendulum(s) => s.scenario_label(),
            ChaosSimKind::Harmonic(s) => s.scenario_label(),
            ChaosSimKind::Wave(s) => s.scenario_label(),
            ChaosSimKind::Heat(s) => s.scenario_label(),
        }
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        match &self.sim {
            ChaosSimKind::Kepler(s) => {
                format!("dE/E0={:.4}% (Verlet+J2)", s.energy_drift() * 100.0)
            }
            ChaosSimKind::FigureEight(s) => format!("|L-L0|={:.4}", s.momentum_drift()),
            ChaosSimKind::Lorenz(s) => format!("rho={:.1} delta={:.3}", s.rho, s.separation()),
            ChaosSimKind::Seir(s) => format!("S+E+I+R={:.6}", s.total_mass()),
            ChaosSimKind::Lotka(s) => format!("V0={:.3} x,y>0", s.v0),
            ChaosSimKind::Pendulum(s) => format!("E0={:.2} J", s.e0),
            ChaosSimKind::Harmonic(s) => format!("z={:.2} E={:.3}", s.zeta, s.energy()),
            ChaosSimKind::Wave(s) => format!("u(0)=u(L)=0 CFL={:.2}", s.r2.sqrt()),
            ChaosSimKind::Heat(s) => format!("maxT={:.3}<={:.1}", s.peak(), s.init_max),
        }
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        match &self.sim {
            ChaosSimKind::Kepler(s) => {
                let rad = (s.r[0] * s.r[0] + s.r[1] * s.r[1] + s.r[2] * s.r[2]).sqrt();
                format!("r={rad:.2} J2={:.3}", s.j2)
            }
            ChaosSimKind::FigureEight(s) => {
                format!("x1={:.2} z1={:.2}", s.pos[0][0], s.pos[0][2])
            }
            ChaosSimKind::Lorenz(s) => {
                format!("x={:.1} z={:.1}", s.a[0], s.a[2])
            }
            ChaosSimKind::Seir(s) => {
                format!("I={:.1}% R={:.1}%", s.y[2] * 100.0, s.y[3] * 100.0)
            }
            ChaosSimKind::Lotka(s) => format!("prey={:.2} pred={:.2}", s.x, s.y),
            ChaosSimKind::Pendulum(s) => format!("th1={:.2} th2={:.2}", s.th1, s.th2),
            ChaosSimKind::Harmonic(s) => format!("x={:.3} v={:.3}", s.x, s.v),
            ChaosSimKind::Wave(s) => {
                format!("u[mid]={:.3} E={:.2}", s.curr[GRID_N / 2], s.energy())
            }
            ChaosSimKind::Heat(s) => {
                format!("T[mid]={:.3} peak={:.3}", s.temp[GRID_N / 2], s.peak())
            }
        }
    }

    /// Build vertex/point scene batch for the 3 WebGL2 presets.
    pub fn build_scene(&self, batch: &mut SceneBatch) {
        batch.clear();
        batch.point_size = 9.0;
        match &self.sim {
            ChaosSimKind::Kepler(s) => {
                batch.push_ring(Vec3::new(0.0, 0.0, 0.0), 0.55, 24, BORDER_DIM);
                batch.push_ring(Vec3::new(0.0, 0.0, 0.0), 2.2, 36, BORDER_DIM);
                batch.push_point(Vec3::new(0.0, 0.0, 0.0), AMBER_GOLD);
                push_trail(batch, &s.trail, CYAN);
                batch.push_point(
                    Vec3::new(s.r[0] as f32, s.r[1] as f32, s.r[2] as f32),
                    INK_LIGHT,
                );
            }
            ChaosSimKind::FigureEight(s) => {
                batch.push_ring(Vec3::new(0.0, 0.0, 0.0), 1.6, 28, BORDER_DIM);
                let cols = [AMBER_GOLD, CYAN, EMERALD];
                for (i, col) in cols.iter().enumerate() {
                    push_trail(batch, &s.trails[i], *col);
                    batch.push_point(
                        Vec3::new(
                            (s.pos[i][0] * 1.45) as f32,
                            (s.pos[i][1] * 1.45) as f32,
                            (s.pos[i][2] * 1.45) as f32,
                        ),
                        *col,
                    );
                }
            }
            ChaosSimKind::Lorenz(s) => {
                batch.push_ring(Vec3::new(0.0, 0.0, 0.0), 2.4, 24, BORDER_DIM);
                push_trail(batch, &s.trail_a, AMBER_GOLD);
                push_trail(batch, &s.trail_b, CORAL);
                let pa = LorenzState::scale_pt(s.a);
                let pb = LorenzState::scale_pt(s.b);
                batch.push_point(Vec3::new(pa[0], pa[1], pa[2]), AMBER_GOLD);
                batch.push_point(Vec3::new(pb[0], pb[1], pb[2]), CORAL);
            }
            _ => {}
        }
    }
}

fn push_trail(batch: &mut SceneBatch, trail: &[[f32; 3]], col: [f32; 4]) {
    for w in trail.windows(2) {
        let a = Vec3::new(w[0][0], w[0][1], w[0][2]);
        let b = Vec3::new(w[1][0], w[1][1], w[1][2]);
        batch.push_line(a, b, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{bounded_canvas_dims, capped_dpr};

    #[test]
    fn math_helpers_and_camera_invariants() {
        assert!((capped_dpr(f64::NAN) - 1.0).abs() < 1e-9);
        assert!((capped_dpr(4.0) - 2.0).abs() < 1e-9);
        assert_eq!(bounded_canvas_dims(0.0, -5.0, 1.5), (960, 540, 1.5));
        assert_eq!(bounded_canvas_dims(640.0, 360.0, 2.0), (1280, 720, 2.0));

        let a = Vec3::new(1.0, 0.0, 0.0);
        let b = Vec3::new(0.0, 1.0, 0.0);
        assert_eq!(a.vadd(b), Vec3::new(1.0, 1.0, 0.0));
        assert_eq!(Vec3::default().normalize(), Vec3::new(0.0, 1.0, 0.0));

        let mut cam = ChaosPreset::KeplerianJ2.default_camera();
        cam.orbit(0.2, -0.1);
        cam.orbit(f32::NAN, f32::INFINITY);
        cam.zoom(0.5);
        cam.zoom(-1.0);
        let m = cam.view_proj_matrix(16.0 / 9.0);
        assert!(m.iter().all(|v| v.is_finite()));
        let m2 = cam.view_proj_matrix(f32::NAN);
        assert!(m2.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn all_9_presets_step_cycle_reset_and_satisfy_contracts() {
        assert!(ChaosPreset::from_attr("unknown").is_none());
        let presets = [
            "keplerian_j2",
            "figure_eight",
            "lorenz",
            "seir",
            "lotka_volterra",
            "double_pendulum",
            "harmonic",
            "wave_1d",
            "heat_1d",
        ];
        for attr in presets {
            let p = ChaosPreset::from_attr(attr).expect("preset");
            let mut ctrl = ChaosController::new(p, true);
            assert!(ctrl.is_reduced_motion());
            assert!(!ctrl.is_playing());
            ctrl.advance_frame(0.016);
            assert_eq!(ctrl.steps(), 0);
            ctrl.toggle_play();
            assert!(ctrl.is_playing());
            ctrl.orbit(10.0, -5.0);
            ctrl.zoom(1.0);
            ctrl.zoom(-1.0);

            for _ in 0..240 {
                ctrl.advance_frame(0.016);
            }
            ctrl.advance_frame(f64::NAN);
            assert_eq!(ctrl.steps(), 240);
            assert!(ctrl.should_render());
            ctrl.mark_rendered();
            assert!(!ctrl.should_render());
            assert!(!ctrl.should_update_readout(f64::NAN));
            assert!(ctrl.should_update_readout(0.0));
            assert!(!ctrl.should_update_readout(10.0));
            assert!(!ctrl.invariant_text().is_empty());
            assert!(!ctrl.metric_text().is_empty());
            assert!(!ctrl.scenario_label().is_empty());

            let mut batch = SceneBatch::new();
            ctrl.build_scene(&mut batch);
            if p.is_3d() {
                assert!(!batch.points.is_empty());
            } else {
                assert!(batch.points.is_empty());
            }

            for _ in 0..3 {
                ctrl.next_scenario();
                ctrl.advance_frame(0.016);
                assert!(!ctrl.scenario_label().is_empty());
            }
            ctrl.reset();
            assert_eq!(ctrl.steps(), 0);
        }
    }

    #[test]
    fn seir_heat_wave_kepler_and_figure8_invariants_hold() {
        let mut s = SeirState::new(0);
        for _ in 0..500 {
            s.step(0.02);
        }
        assert!((s.total_mass() - 1.0).abs() < 1e-6);

        let mut h = Heat1dState::new(0);
        for _ in 0..100 {
            h.step(0.016);
        }
        assert!(h.peak() <= h.init_max + 1e-9);

        let mut w = Wave1dState::new(2);
        for _ in 0..100 {
            w.step(0.016);
        }
        assert_eq!(w.curr[0], 0.0);
        assert_eq!(w.curr[GRID_N - 1], 0.0);
        assert!(w.energy() > 0.0);

        let mut kep = KeplerState::new(0);
        for _ in 0..240 {
            kep.step(0.02);
        }
        assert!(kep.energy_drift() < 0.02);

        let mut f8 = FigureEightState::new(0);
        for _ in 0..240 {
            f8.step(0.015);
        }
        assert!(f8.momentum_drift() < 1e-4);
    }
}
