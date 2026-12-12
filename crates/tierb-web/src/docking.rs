//! 3D WebGL2 Lennard-Jones 12-6 + Screened Electrostatics Ligand-Pocket Docking (`ligand_docking_3d`).
//!
//! Educational in-silico model implementing rigid-body 6-DOF scoring and damped
//! force/torque docking (Lennard-Jones 1924; Trott & Olson 2010).

use crate::math::{Camera3D, Quat, SceneBatch, Vec3, AMBER, CORAL, CYAN, EMERALD, IVORY};

const VIEW_SCALE: f32 = 0.19;
const COULOMB_K: f32 = 42.0;
const DEBYE_KAPPA: f32 = 0.22;
const CYCLE_HOLD_SEC: f32 = 14.0;

/// Docking educational scenario toggled via `button[data-sim-scenario]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockingScenario {
    /// Complementary polar donors/acceptors dock smoothly into pocket minimum.
    NativePose = 0,
    /// Flipped ligand partial charges create Coulomb repulsion inside pocket.
    ElectrostaticClash = 1,
    /// Oversized steric ligand radii trigger LJ 12-6 repulsive wall exclusion.
    StericBulkyAnalog = 2,
}

impl DockingScenario {
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::NativePose => Self::ElectrostaticClash,
            Self::ElectrostaticClash => Self::StericBulkyAnalog,
            Self::StericBulkyAnalog => Self::NativePose,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NativePose => "Native Pose",
            Self::ElectrostaticClash => "Electrostatic Clash",
            Self::StericBulkyAnalog => "Steric Bulky Analog",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct AtomSpec {
    local: Vec3,
    sigma: f32,
    eps: f32,
    charge: f32,
}

const RECEPTOR: [AtomSpec; 16] = [
    // Asymmetric H-bond donors (+0.65e, +0.55e) breaking (z, q) -> (-z, -q) inversion symmetry
    AtomSpec {
        local: Vec3::new(0.0, -1.2, 4.3),
        sigma: 1.40,
        eps: 0.30,
        charge: 0.65,
    },
    AtomSpec {
        local: Vec3::new(0.0, -1.2, -4.3),
        sigma: 1.40,
        eps: 0.30,
        charge: 0.55,
    },
    // Hydrophobic binding cleft floor (~3.9 A below ligand core)
    AtomSpec {
        local: Vec3::new(-2.0, -4.0, -1.4),
        sigma: 1.80,
        eps: 0.28,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(2.0, -4.0, -1.4),
        sigma: 1.80,
        eps: 0.28,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(-2.0, -4.0, 1.4),
        sigma: 1.80,
        eps: 0.28,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(2.0, -4.0, 1.4),
        sigma: 1.80,
        eps: 0.28,
        charge: 0.0,
    },
    // Left pocket wall: H-bond acceptor (-0.55e) facing ligand C1 donor (+0.55e)
    AtomSpec {
        local: Vec3::new(-5.0, -0.4, 0.0),
        sigma: 1.50,
        eps: 0.28,
        charge: -0.55,
    },
    AtomSpec {
        local: Vec3::new(-4.8, 0.8, -2.1),
        sigma: 1.80,
        eps: 0.24,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(-4.8, 0.8, 2.1),
        sigma: 1.80,
        eps: 0.24,
        charge: 0.0,
    },
    // Right pocket wall (~3.65 A from C2 at x=+1.4)
    AtomSpec {
        local: Vec3::new(5.0, -0.4, 0.0),
        sigma: 1.80,
        eps: 0.26,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(4.8, 0.8, -2.1),
        sigma: 1.80,
        eps: 0.24,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(4.8, 0.8, 2.1),
        sigma: 1.80,
        eps: 0.24,
        charge: 0.0,
    },
    // Rim stabilizing residues
    AtomSpec {
        local: Vec3::new(0.0, 0.9, -4.5),
        sigma: 1.75,
        eps: 0.24,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(0.0, 0.9, 4.5),
        sigma: 1.75,
        eps: 0.24,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(-4.8, 1.4, 0.0),
        sigma: 1.75,
        eps: 0.22,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(4.8, 1.4, 0.0),
        sigma: 1.75,
        eps: 0.22,
        charge: 0.0,
    },
];

const LIGAND_BASE: [AtomSpec; 7] = [
    AtomSpec {
        local: Vec3::new(0.0, 0.0, 0.0),
        sigma: 1.75,
        eps: 0.24,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(-1.4, -0.1, 0.0),
        sigma: 1.50,
        eps: 0.26,
        charge: 0.55,
    },
    AtomSpec {
        local: Vec3::new(1.4, -0.1, 0.0),
        sigma: 1.75,
        eps: 0.24,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(0.0, -0.8, 1.1),
        sigma: 1.45,
        eps: 0.28,
        charge: -0.55,
    },
    AtomSpec {
        local: Vec3::new(0.0, -0.8, -1.1),
        sigma: 1.45,
        eps: 0.28,
        charge: -0.50,
    },
    AtomSpec {
        local: Vec3::new(0.0, 1.1, 0.45),
        sigma: 1.70,
        eps: 0.22,
        charge: 0.0,
    },
    AtomSpec {
        local: Vec3::new(0.0, 1.1, -0.45),
        sigma: 1.70,
        eps: 0.22,
        charge: 0.0,
    },
];

const LIGAND_BONDS: [(usize, usize); 7] = [(0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (0, 6), (5, 6)];

/// Evaluate canonical Lennard-Jones 12-6 potential `4 * eps * ((sigma/r)^12 - (sigma/r)^6)`.
#[must_use]
pub fn lennard_jones_12_6(r: f32, eps: f32, sigma: f32) -> f32 {
    if !r.is_finite() || !eps.is_finite() || !sigma.is_finite() || sigma <= 0.0 || eps < 0.0 {
        return 0.0;
    }
    let r_safe = r.max(0.25 * sigma);
    let sr = sigma / r_safe;
    let inv_sq = sr * sr;
    let pow6 = inv_sq * inv_sq * inv_sq;
    let pow12 = pow6 * pow6;
    4.0 * eps * (pow12 - pow6)
}

/// Evaluate Debye-Huckel screened Coulomb electrostatics `(K * q1 * q2 / r) * exp(-kappa * r)`.
#[must_use]
pub fn screened_coulomb(r: f32, q1: f32, q2: f32) -> f32 {
    if !r.is_finite() || !q1.is_finite() || !q2.is_finite() {
        return 0.0;
    }
    let r_safe = r.max(0.5);
    (COULOMB_K * q1 * q2 / r_safe) * (-DEBYE_KAPPA * r_safe).exp()
}

/// Pure-Rust 3D Lennard-Jones + electrostatics docking simulator.
pub struct DockingSim {
    pub camera: Camera3D,
    scenario: DockingScenario,
    pos: Vec3,
    vel: Vec3,
    rot: Quat,
    omega: Vec3,
    energy_kcal: f32,
    initial_energy_kcal: f32,
    rmsd_angstrom: f32,
    min_pair_r: f32,
    sim_time: f32,
    steps: u64,
}

impl DockingSim {
    #[must_use]
    pub fn new(scenario: DockingScenario) -> Self {
        let mut sim = Self {
            camera: Camera3D::new(0.62, 0.34, 3.45, Vec3::new(0.0, -0.05, 0.0)),
            scenario,
            pos: Vec3::new(0.45, 5.75, -0.35),
            vel: Vec3::default(),
            rot: Quat::from_axis_angle(Vec3::new(0.25, 0.90, 0.35), 0.48),
            omega: Vec3::default(),
            energy_kcal: 0.0,
            initial_energy_kcal: 0.0,
            rmsd_angstrom: 0.0,
            min_pair_r: 0.0,
            sim_time: 0.0,
            steps: 0,
        };
        sim.refresh_scores();
        sim.initial_energy_kcal = sim.energy_kcal;
        sim
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        let cam = self.camera.clone();
        *self = Self::new(sc);
        self.camera = cam;
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    #[must_use]
    pub const fn scenario(&self) -> DockingScenario {
        self.scenario
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    #[must_use]
    pub const fn binding_energy_kcal(&self) -> f32 {
        self.energy_kcal
    }

    #[must_use]
    pub const fn initial_energy_kcal(&self) -> f32 {
        self.initial_energy_kcal
    }

    #[must_use]
    pub const fn rmsd_angstrom(&self) -> f32 {
        self.rmsd_angstrom
    }

    #[must_use]
    pub const fn min_pair_distance(&self) -> f32 {
        self.min_pair_r
    }

    #[must_use]
    pub fn pose_center(&self) -> Vec3 {
        self.pos
    }

    fn ligand_atom_params(&self, idx: usize) -> (Vec3, f32, f32, f32) {
        let spec = LIGAND_BASE[idx];
        let world = self.pos.plus(self.rot.rotate(spec.local));
        let sigma = if self.scenario == DockingScenario::StericBulkyAnalog {
            spec.sigma * 1.54
        } else {
            spec.sigma
        };
        let charge = if self.scenario == DockingScenario::ElectrostaticClash {
            -spec.charge
        } else {
            spec.charge
        };
        (world, sigma, spec.eps, charge)
    }

    fn evaluate_forces(&self) -> (Vec3, Vec3, f32, f32, f32) {
        let mut net_f = Vec3::default();
        let mut net_tau = Vec3::default();
        let mut e_total = 0.0_f32;
        let mut min_r = f32::MAX;
        let mut rmsd_sum = 0.0_f32;

        for (li, base_atom) in LIGAND_BASE.iter().enumerate() {
            let (l_pos, l_sig, l_eps, l_q) = self.ligand_atom_params(li);
            let ref_pos = base_atom.local;
            let d_ref = l_pos.minus(ref_pos);
            rmsd_sum += d_ref.len_sq();

            let arm = l_pos.minus(self.pos);
            let mut atom_f = Vec3::default();

            for rec in &RECEPTOR {
                let dv = l_pos.minus(rec.local);
                let r = dv.len().max(1e-3);
                if r < min_r {
                    min_r = r;
                }
                let sigma = l_sig + rec.sigma;
                let eps = (l_eps * rec.eps).sqrt();

                let r_eval = r.max(0.75 * sigma);
                e_total += lennard_jones_12_6(r_eval, eps, sigma)
                    + screened_coulomb(r_eval, l_q, rec.charge);

                let f_mag = pair_force_mag(r_eval, eps, sigma, l_q, rec.charge).clamp(-35.0, 35.0);
                atom_f = atom_f.plus(dv.scale(f_mag / r));
            }

            // Gentle harmonic funnel steering long-range unbound approach toward pocket origin.
            let funnel = Vec3::new(-l_pos.x, (-l_pos.y).min(0.0) * 1.2, -l_pos.z).scale(0.18);
            atom_f = atom_f.plus(funnel);
            net_f = net_f.plus(atom_f);
            net_tau = net_tau.plus(arm.cross(atom_f));
        }

        let rmsd = (rmsd_sum / (LIGAND_BASE.len() as f32)).sqrt();
        (net_f, net_tau, e_total, rmsd, min_r)
    }

    fn refresh_scores(&mut self) {
        let (_, _, e, rmsd, min_r) = self.evaluate_forces();
        self.energy_kcal = if e.is_finite() { e } else { 0.0 };
        self.rmsd_angstrom = if rmsd.is_finite() { rmsd } else { 0.0 };
        self.min_pair_r = if min_r.is_finite() { min_r } else { 0.0 };
    }

    /// Advance rigid-body 6-DOF docking dynamics by `dt_sec`.
    pub fn step(&mut self, dt_sec: f32) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.002, 0.03);
        self.sim_time += dt;
        if self.sim_time >= CYCLE_HOLD_SEC {
            self.reset();
            return;
        }

        let sub_dt = dt * 0.5;
        for _ in 0..2 {
            let (net_f, net_tau, _, _, _) = self.evaluate_forces();
            let acc = net_f.scale(0.65).minus(self.vel.scale(2.8));
            let alpha = net_tau.scale(0.55).minus(self.omega.scale(3.0));

            self.vel = clamp_vec(self.vel.plus(acc.scale(sub_dt)), 8.0);
            self.omega = clamp_vec(self.omega.plus(alpha.scale(sub_dt)), 6.0);
            self.pos = clamp_vec(self.pos.plus(self.vel.scale(sub_dt)), 8.5);
            self.rot = self.rot.integrate(self.omega, sub_dt);
        }

        self.refresh_scores();
        self.steps = self.steps.saturating_add(1);
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        format!("{} · r_min {:.2}Å", self.scenario.label(), self.min_pair_r)
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        format!(
            "ΔG {:.2} kcal/mol · RMSD {:.2} Å",
            self.energy_kcal, self.rmsd_angstrom
        )
    }

    /// Emit 3D pocket cage, receptor pharmacophore spheres, ligand bonds/atoms, and H-bond links.
    pub fn build_scene(&self, batch: &mut SceneBatch) {
        batch.clear();
        batch.point_size = 8.0;

        // 1. Receptor pocket wireframe boundary & floor grid
        batch.push_wire_box(
            Vec3::new(-5.7 * VIEW_SCALE, -4.3 * VIEW_SCALE, -4.8 * VIEW_SCALE),
            Vec3::new(5.7 * VIEW_SCALE, 2.9 * VIEW_SCALE, 4.8 * VIEW_SCALE),
            CYAN,
            0.22,
        );

        // 2. Receptor pocket atoms (donor=EMERALD, acceptor=CORAL, hydrophobic=CYAN)
        for rec in &RECEPTOR {
            let p = rec.local.scale(VIEW_SCALE);
            let color = charge_color(rec.charge);
            let rad = rec.sigma * VIEW_SCALE * 0.24;
            batch.push_octahedron(p, rad, color, 0.85);
        }

        // Connect adjacent pocket rim atoms with subtle wireframe ribs
        for pair in [
            (6, 7),
            (6, 8),
            (9, 10),
            (9, 11),
            (2, 3),
            (3, 5),
            (5, 4),
            (4, 2),
        ] {
            let a = RECEPTOR[pair.0].local.scale(VIEW_SCALE);
            let b = RECEPTOR[pair.1].local.scale(VIEW_SCALE);
            batch.push_line(a, b, CYAN, 0.35);
        }

        // 3. Ligand atom positions & covalent bond scaffold
        let mut lig_world = [Vec3::default(); 7];
        for (i, slot) in lig_world.iter_mut().enumerate() {
            let (w, _, _, q) = self.ligand_atom_params(i);
            let p = w.scale(VIEW_SCALE);
            *slot = p;
            let color = if q.abs() > 0.2 {
                charge_color(q)
            } else {
                AMBER
            };
            batch.push_octahedron(p, 0.085, color, 1.0);
        }

        for (i, j) in LIGAND_BONDS {
            let mid = lig_world[i].plus(lig_world[j]).scale(0.5);
            batch.push_line(lig_world[i], lig_world[j], IVORY, 0.95);
            batch.push_point(mid, AMBER, 0.70);
        }

        // 4. Polar / H-bond interaction links between ligand polar atoms and pocket anchors
        self.push_polar_links(batch);
    }

    fn push_polar_links(&self, batch: &mut SceneBatch) {
        for (li, _) in LIGAND_BASE.iter().enumerate() {
            let (lw, _, _, lq) = self.ligand_atom_params(li);
            if lq.abs() < 0.2 {
                continue;
            }
            for rec in &RECEPTOR {
                if rec.charge.abs() < 0.2 {
                    continue;
                }
                let r = lw.minus(rec.local).len();
                if r < 6.0 {
                    let link_col = if (lq * rec.charge) < 0.0 {
                        EMERALD
                    } else {
                        CORAL
                    };
                    let a = lw.scale(VIEW_SCALE);
                    let b = rec.local.scale(VIEW_SCALE);
                    batch.push_line(a, b, link_col, 0.85);
                    batch.push_point(a.plus(b).scale(0.5), link_col, 0.95);
                }
            }
        }
    }
}

fn pair_force_mag(r: f32, eps: f32, sigma: f32, q1: f32, q2: f32) -> f32 {
    let sr = sigma / r;
    let inv_sq = sr * sr;
    let pow6 = inv_sq * inv_sq * inv_sq;
    let pow12 = pow6 * pow6;
    // Negative derivative of V_LJ(r): repulsive (>0) for r < 2^(1/6)*sigma, attractive (<0) outside.
    let f_lj = (24.0 * eps / r) * (2.0 * pow12 - pow6);
    let f_coul =
        (COULOMB_K * q1 * q2) * (-DEBYE_KAPPA * r).exp() * (1.0 / (r * r) + DEBYE_KAPPA / r);
    f_lj + f_coul
}

fn charge_color(q: f32) -> [f32; 3] {
    if q > 0.2 {
        EMERALD
    } else if q < -0.2 {
        CORAL
    } else {
        CYAN
    }
}

fn clamp_vec(v: Vec3, max_len: f32) -> Vec3 {
    if !v.is_finite() {
        return Vec3::default();
    }
    let l = v.len();
    if l > max_len {
        v.scale(max_len / l)
    } else {
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lj_12_6_minimum_and_repulsive_wall_match_analytics() {
        let sigma = 3.4_f32;
        let eps = 0.25_f32;
        let r_min = 2.0_f32.powf(1.0 / 6.0) * sigma;
        let v_min = lennard_jones_12_6(r_min, eps, sigma);
        assert!((v_min + eps).abs() < 1e-5, "V(r_min)={v_min} != -eps");
        assert!(lennard_jones_12_6(sigma, eps, sigma).abs() < 1e-5);
        assert!(lennard_jones_12_6(0.8 * sigma, eps, sigma) > 0.0);
        assert!(lennard_jones_12_6(1.4 * sigma, eps, sigma) < 0.0);
        assert!(lennard_jones_12_6(f32::NAN, eps, sigma).abs() < 1e-12);
        assert!(screened_coulomb(f32::NAN, 1.0, -1.0).abs() < 1e-12);
    }

    #[test]
    fn native_docking_reduces_energy_and_rmsd_below_clash_scenarios() {
        let mut native = DockingSim::new(DockingScenario::NativePose);
        let e0 = native.binding_energy_kcal();
        for _ in 0..320 {
            native.step(0.02);
            assert!(native.binding_energy_kcal().is_finite());
            assert!(native.rmsd_angstrom().is_finite() && native.rmsd_angstrom() >= 0.0);
            assert!(native.min_pair_distance() > 0.5);
        }
        assert!(
            native.binding_energy_kcal() < e0 && native.binding_energy_kcal() < -5.0,
            "native docking should reach favorable pocket minimum: e0={e0}, e_final={}",
            native.binding_energy_kcal()
        );
        assert!(
            native.rmsd_angstrom() < 1.0,
            "native pose RMSD should settle near binding site: {}",
            native.rmsd_angstrom()
        );

        let mut clash = DockingSim::new(DockingScenario::ElectrostaticClash);
        let mut bulky = DockingSim::new(DockingScenario::StericBulkyAnalog);
        for _ in 0..320 {
            clash.step(0.02);
            bulky.step(0.02);
        }
        assert!(
            native.binding_energy_kcal() < clash.binding_energy_kcal() - 4.0,
            "native ({}) must score significantly better than asymmetric electrostatic clash ({})",
            native.binding_energy_kcal(),
            clash.binding_energy_kcal()
        );
        assert!(
            native.binding_energy_kcal() < bulky.binding_energy_kcal() - 2.0,
            "native ({}) must score significantly better than steric bulky analog ({})",
            native.binding_energy_kcal(),
            bulky.binding_energy_kcal()
        );

        let mut batch = SceneBatch::new();
        native.build_scene(&mut batch);
        clash.build_scene(&mut batch);
        assert!(!batch.triangles.is_empty());
        assert!(!batch.lines.is_empty());
        assert!(!batch.points.is_empty());

        native.step(f32::NAN);
        assert!(native.initial_energy_kcal().is_finite());
        assert!(native.pose_center().is_finite());
        native.cycle_scenario();
        assert_eq!(native.scenario(), DockingScenario::ElectrostaticClash);
        native.cycle_scenario();
        assert_eq!(native.scenario(), DockingScenario::StericBulkyAnalog);
        native.cycle_scenario();
        assert_eq!(native.scenario(), DockingScenario::NativePose);
        for _ in 0..800 {
            native.step(0.02);
        }
        assert!(native.binding_energy_kcal().is_finite());
    }
}

#[cfg(test)]
mod docking_threshold_pins_518 {
    use super::*;

    #[test]
    fn charge_color_pins_0_2_threshold_on_both_signs() {
        assert_eq!(charge_color(0.65), EMERALD);
        assert_eq!(charge_color(0.21), EMERALD);
        assert_eq!(charge_color(0.2), CYAN);
        assert_eq!(charge_color(0.0), CYAN);
        assert_eq!(charge_color(-0.2), CYAN);
        assert_eq!(charge_color(-0.21), CORAL);
        assert_eq!(charge_color(-0.55), CORAL);
    }

    #[test]
    fn lj_12_6_exact_values_at_two_sigma_and_at_quarter_sigma_clamp() {
        // r = 2 sigma: 4 * (2^-12 - 2^-6) = -252 / 4096
        assert!((lennard_jones_12_6(2.0, 1.0, 1.0) + 252.0 / 4096.0).abs() < 1e-7);
        // r below 0.25 sigma is clamped to 0.25 sigma: sr = 4, 4 * (4^12 - 4^6)
        let clamped = lennard_jones_12_6(0.1, 1.0, 1.0);
        assert!((clamped - 67_092_480.0).abs() < 1.0, "{clamped}");
        assert!((lennard_jones_12_6(0.2375, 1.0, 1.0) - clamped).abs() < 1.0);
        assert!((lennard_jones_12_6(0.25, 1.0, 1.0) - clamped).abs() < 1.0);
    }

    #[test]
    fn zero_dt_is_ignored_and_fourteen_second_hold_resets_steps() {
        let mut sim = DockingSim::new(DockingScenario::NativePose);
        let before = sim.pose_center();
        sim.step(0.0);
        assert_eq!(sim.steps(), 0);
        let after = sim.pose_center();
        assert!((after.x - before.x).abs() < 1e-6);
        assert!((after.y - before.y).abs() < 1e-6);
        assert!((after.z - before.z).abs() < 1e-6);
        // 466 x 0.03 s = 13.98 s, still below the 14 s hold.
        for _ in 0..466 {
            sim.step(0.03);
        }
        assert_eq!(sim.steps(), 466);
        // 467 x 0.03 s = 14.01 s, at or past the hold: state resets.
        sim.step(0.03);
        assert_eq!(sim.steps(), 0);
        assert_eq!(sim.scenario(), DockingScenario::NativePose);
    }
}

#[cfg(test)]
mod clamp_vec_pin_tests_552 {
    use super::*;

    #[test]
    fn clamp_vec_scales_3_4_5_down_to_2_5_limit() {
        // Length 5 exceeds the 2.5 limit, so the vector scales by 0.5 to (1.5, 2.0, 0.0).
        let clamped = clamp_vec(Vec3::new(3.0, 4.0, 0.0), 2.5);
        assert!((clamped.x - 1.5).abs() < 1e-5);
        assert!((clamped.y - 2.0).abs() < 1e-5);
        assert!(clamped.z.abs() < 1e-5);
    }

    #[test]
    fn clamp_vec_returns_inside_vector_unchanged() {
        // Length 1.0 is below the 2.5 limit, so the input comes back as is.
        let out = clamp_vec(Vec3::new(0.6, 0.8, 0.0), 2.5);
        assert!((out.x - 0.6).abs() < 1e-6);
        assert!((out.y - 0.8).abs() < 1e-6);
        assert!(out.z.abs() < 1e-6);
    }
}

#[cfg(test)]
mod lj_floor_unclamped_767 {
    use super::*;

    #[test]
    fn lj_12_6_unclamped_just_above_quarter_sigma_floor() {
        // r = 0.2625 is 5 percent above the 0.25 sigma floor, so r_safe = r (no clamp).
        // sr = 80/21, V = 4 * (sr^12 - sr^6) = 37_356_500.6 by hand.
        let value = lennard_jones_12_6(0.2625, 1.0, 1.0);
        let expected = 37_356_500.0_f32;
        assert!((value - expected).abs() / expected < 1e-4);
    }
}
