//! `tierb-web`: 4 Tier-B Rust+WASM interactive simulations:
//! - `ligand_docking_3d` (3D WebGL2 Lennard-Jones 12-6 + electrostatics, Trott & Olson 2010)
//! - `krebs_cycle` (2D `Canvas2D` Cortassa et al. 2003 TCA metabolic flux ODE + pool conservation)
//! - `verlet_fur_2d` (2D `Canvas2D` Position-Based / Verlet strand dynamics, fixed buffer)
//! - `bouncing_ball_3d` (3D WebGL2 rigid-body restitution + Magnus spin + energy decay)

pub mod bounce;
pub mod docking;
pub mod fur;
pub mod krebs;
pub mod math;
pub mod shaders;

#[cfg(target_arch = "wasm32")]
mod canvas2d;
#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod webgl;

pub use bounce::{BounceBallSim, BounceScenario, ARENA_HALF_XZ, ARENA_HEIGHT, BALL_RADIUS};
pub use docking::{lennard_jones_12_6, screened_coulomb, DockingScenario, DockingSim};
pub use fur::{
    FurNode, FurScenario, VerletFurSim, NODES_PER_STRAND, SEG_REST_LEN, STRAND_COUNT, TOTAL_NODES,
};
pub use krebs::{KrebsScenario, KrebsSim, KrebsState, C_ADENINE, C_FAD, C_NAD};
pub use math::{
    bounded_canvas_dims, capped_dpr, Camera3D, Quat, SceneBatch, Vec3, MAX_DPR, MIN_DPR,
    VERTEX_FLOATS,
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "tierb_web.js";

/// Default readout DOM update interval in milliseconds.
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 125.0;

/// Simulation preset selected via `canvas[data-sim-preset]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    LigandDocking3d,
    KrebsCycle,
    VerletFur2d,
    BouncingBall3d,
}

impl Preset {
    /// Parse `data-sim-preset` attribute value.
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "ligand_docking_3d" => Some(Self::LigandDocking3d),
            "krebs_cycle" => Some(Self::KrebsCycle),
            "verlet_fur_2d" => Some(Self::VerletFur2d),
            "bouncing_ball_3d" => Some(Self::BouncingBall3d),
            _ => None,
        }
    }

    /// True if this preset renders with WebGL2 (3D); false for `Canvas2D` (2D).
    #[must_use]
    pub const fn is_3d(self) -> bool {
        matches!(self, Self::LigandDocking3d | Self::BouncingBall3d)
    }

    /// Accessible default `aria-label` when none is provided in HTML.
    #[must_use]
    pub const fn aria_label(self) -> &'static str {
        match self {
            Self::LigandDocking3d => {
                "Interactive 3D Lennard-Jones and electrostatic ligand-pocket docking"
            }
            Self::KrebsCycle => "Interactive Cortassa 2003 Krebs cycle metabolic flux simulator",
            Self::VerletFur2d => "Interactive 2D Position-Based Verlet fur strand simulator",
            Self::BouncingBall3d => "Interactive 3D bouncing ball with Magnus spin and restitution",
        }
    }
}

/// Active simulation variant owned by `TierBController`.
pub enum SimKind {
    Docking(Box<DockingSim>),
    Krebs(Box<KrebsSim>),
    Fur(Box<VerletFurSim>),
    Bounce(Box<BounceBallSim>),
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;

/// Unified pure-Rust controller dispatching all 4 Tier-B simulations.
pub struct TierBController {
    preset: Preset,
    sim: SimKind,
    batch: SceneBatch,
    flags: u8,
    last_readout_ms: f64,
}

impl TierBController {
    #[must_use]
    pub fn new(preset: Preset, reduced_motion: bool) -> Self {
        let sim = match preset {
            Preset::LigandDocking3d => {
                SimKind::Docking(Box::new(DockingSim::new(DockingScenario::NativePose)))
            }
            Preset::KrebsCycle => SimKind::Krebs(Box::new(KrebsSim::new(KrebsScenario::BasalRest))),
            Preset::VerletFur2d => {
                SimKind::Fur(Box::new(VerletFurSim::new(FurScenario::GentleBreeze)))
            }
            Preset::BouncingBall3d => {
                SimKind::Bounce(Box::new(BounceBallSim::new(BounceScenario::MagnusCurve)))
            }
        };
        let mut flags = FLAG_DIRTY;
        if reduced_motion {
            flags |= FLAG_REDUCED;
        } else {
            flags |= FLAG_PLAYING;
        }
        Self {
            preset,
            sim,
            batch: SceneBatch::new(),
            flags,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    #[must_use]
    pub const fn preset(&self) -> Preset {
        self.preset
    }

    #[must_use]
    pub const fn sim(&self) -> &SimKind {
        &self.sim
    }

    #[must_use]
    pub const fn is_playing(&self) -> bool {
        (self.flags & FLAG_PLAYING) != 0
    }

    #[must_use]
    pub const fn is_reduced_motion(&self) -> bool {
        (self.flags & FLAG_REDUCED) != 0
    }

    #[must_use]
    pub const fn has_rendered_first_frame(&self) -> bool {
        (self.flags & FLAG_FIRST_FRAME) != 0
    }

    pub fn play(&mut self) {
        self.flags |= FLAG_PLAYING;
    }

    pub fn pause(&mut self) {
        self.flags &= !FLAG_PLAYING;
    }

    pub fn toggle_play(&mut self) {
        self.flags ^= FLAG_PLAYING;
        self.flags |= FLAG_DIRTY;
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        if reduced {
            self.flags |= FLAG_REDUCED;
            self.flags &= !FLAG_PLAYING;
        } else {
            self.flags &= !FLAG_REDUCED;
        }
    }

    pub fn set_dragging(&mut self, dragging: bool) {
        if dragging {
            self.flags |= FLAG_DRAGGING;
        } else {
            self.flags &= !FLAG_DRAGGING;
        }
    }

    pub fn mark_dirty(&mut self) {
        self.flags |= FLAG_DIRTY;
    }

    pub fn reset(&mut self) {
        match &mut self.sim {
            SimKind::Docking(s) => s.reset(),
            SimKind::Krebs(s) => s.reset(),
            SimKind::Fur(s) => s.reset(),
            SimKind::Bounce(s) => s.reset(),
        }
        self.flags |= FLAG_DIRTY;
    }

    pub fn cycle_scenario(&mut self) {
        match &mut self.sim {
            SimKind::Docking(s) => s.cycle_scenario(),
            SimKind::Krebs(s) => s.cycle_scenario(),
            SimKind::Fur(s) => s.cycle_scenario(),
            SimKind::Bounce(s) => s.cycle_scenario(),
        }
        self.flags |= FLAG_DIRTY;
    }

    pub fn orbit_camera(&mut self, d_yaw: f32, d_pitch: f32) {
        match &mut self.sim {
            SimKind::Docking(s) => {
                s.camera.orbit(d_yaw, d_pitch);
                self.flags |= FLAG_DIRTY;
            }
            SimKind::Bounce(s) => {
                s.camera.orbit(d_yaw, d_pitch);
                self.flags |= FLAG_DIRTY;
            }
            SimKind::Krebs(_) | SimKind::Fur(_) => {}
        }
    }

    pub fn zoom_camera(&mut self, factor: f32) {
        match &mut self.sim {
            SimKind::Docking(s) => {
                s.camera.zoom(factor);
                self.flags |= FLAG_DIRTY;
            }
            SimKind::Bounce(s) => {
                s.camera.zoom(factor);
                self.flags |= FLAG_DIRTY;
            }
            SimKind::Krebs(_) | SimKind::Fur(_) => {}
        }
    }

    pub fn interact_2d(&mut self, nx: f32, ny: f32, dx: f32, dy: f32) {
        match &mut self.sim {
            SimKind::Fur(s) => {
                s.apply_pointer_wind(nx, ny, dx, dy);
                self.flags |= FLAG_DIRTY;
            }
            SimKind::Krebs(s) => {
                s.pulse_workload();
                self.flags |= FLAG_DIRTY;
            }
            SimKind::Docking(_) | SimKind::Bounce(_) => {}
        }
    }

    pub fn advance_frame(&mut self, dt_sec: f32) {
        if !self.is_playing() || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dragging = (self.flags & FLAG_DRAGGING) != 0;
        match &mut self.sim {
            SimKind::Docking(s) => {
                s.step(dt_sec);
                if !dragging {
                    s.camera.orbit(dt_sec * 0.14, 0.0);
                }
            }
            SimKind::Krebs(s) => s.step(f64::from(dt_sec)),
            SimKind::Fur(s) => s.step(dt_sec),
            SimKind::Bounce(s) => {
                s.step(f64::from(dt_sec));
                if !dragging {
                    s.camera.orbit(dt_sec * 0.11, 0.0);
                }
            }
        }
        self.flags |= FLAG_DIRTY;
    }

    #[must_use]
    pub const fn should_render_frame(&self) -> bool {
        (self.flags & FLAG_DIRTY) != 0 || (self.flags & FLAG_FIRST_FRAME) == 0
    }

    pub fn mark_frame_rendered(&mut self) {
        self.flags &= !FLAG_DIRTY;
        self.flags |= FLAG_FIRST_FRAME;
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
            SimKind::Docking(s) => s.steps(),
            SimKind::Krebs(s) => s.steps(),
            SimKind::Fur(s) => s.steps(),
            SimKind::Bounce(s) => s.steps(),
        }
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match &self.sim {
            SimKind::Docking(s) => s.scenario().label(),
            SimKind::Krebs(s) => s.scenario().label(),
            SimKind::Fur(s) => s.scenario().label(),
            SimKind::Bounce(s) => s.scenario().label(),
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        match &self.sim {
            SimKind::Docking(s) => s.invariant_readout(),
            SimKind::Krebs(s) => s.invariant_readout(),
            SimKind::Fur(s) => s.invariant_readout(),
            SimKind::Bounce(s) => s.invariant_readout(),
        }
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        match &self.sim {
            SimKind::Docking(s) => s.metric_readout(),
            SimKind::Krebs(s) => s.metric_readout(),
            SimKind::Fur(s) => s.metric_readout(),
            SimKind::Bounce(s) => s.metric_readout(),
        }
    }

    /// Populate and return `(camera, scene_batch)` for 3D WebGL2 presets.
    pub fn prepare_3d_scene(&mut self) -> Option<(&Camera3D, &SceneBatch)> {
        match &self.sim {
            SimKind::Docking(s) => {
                s.build_scene(&mut self.batch);
                Some((&s.camera, &self.batch))
            }
            SimKind::Bounce(s) => {
                s.build_scene(&mut self.batch);
                Some((&s.camera, &self.batch))
            }
            SimKind::Krebs(_) | SimKind::Fur(_) => None,
        }
    }
}

/// Generate the 2-line ES module boot script (`tierb_boot.js`).
pub fn boot_js(loader_filename: &str) -> Result<String, String> {
    let stem = loader_filename
        .strip_suffix(".js")
        .or_else(|| loader_filename.strip_suffix(".mjs"))
        .ok_or_else(|| {
            format!("invalid loader filename {loader_filename:?}: must end with .js or .mjs")
        })?;

    if stem.is_empty()
        || loader_filename.starts_with('.')
        || loader_filename.contains("..")
        || !loader_filename
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(format!(
            "invalid loader filename {loader_filename:?}: must match [A-Za-z0-9._-]+ with non-empty stem"
        ));
    }

    Ok(format!(
        "import init from \"./{loader_filename}\";\ninit();\n"
    ))
}

/// Automatically executed when `tierb_boot.js` calls `init()`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    dom::start();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_js_emits_two_line_module_and_rejects_bad_filenames() {
        let js = boot_js(DEFAULT_LOADER_FILENAME).expect("default loader valid");
        assert_eq!(js, "import init from \"./tierb_web.js\";\ninit();\n");
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("tierb_web.wasm").is_err());
    }

    #[test]
    fn preset_parsing_and_controller_lifecycle_work_for_all_four_sims() {
        for (attr, expected, want_3d) in [
            ("ligand_docking_3d", Preset::LigandDocking3d, true),
            ("krebs_cycle", Preset::KrebsCycle, false),
            ("verlet_fur_2d", Preset::VerletFur2d, false),
            ("bouncing_ball_3d", Preset::BouncingBall3d, true),
        ] {
            let parsed = Preset::from_attr(attr).expect("valid preset");
            assert_eq!(parsed, expected);
            assert_eq!(parsed.is_3d(), want_3d);
            assert!(!parsed.aria_label().is_empty());

            let mut ctrl_rm = TierBController::new(parsed, true);
            assert!(!ctrl_rm.is_playing());
            ctrl_rm.advance_frame(0.016);
            assert_eq!(ctrl_rm.steps(), 0);
            assert_eq!(ctrl_rm.preset(), expected);
            let _ = ctrl_rm.sim();

            let mut ctrl = TierBController::new(parsed, false);
            assert!(ctrl.is_playing());
            assert!(ctrl.should_render_frame());
            ctrl.advance_frame(f32::NAN);
            ctrl.advance_frame(1.0 / 60.0);
            assert!(ctrl.steps() >= 1);
            assert!(!ctrl.invariant_readout().is_empty());
            assert!(!ctrl.metric_readout().is_empty());
            assert!(!ctrl.scenario_label().is_empty());
            assert!(ctrl.should_update_readout(0.0));
            assert!(!ctrl.should_update_readout(50.0));
            assert!(!ctrl.should_update_readout(f64::NAN));

            ctrl.orbit_camera(0.1, 0.05);
            ctrl.zoom_camera(1.1);
            ctrl.interact_2d(0.5, 0.5, 0.2, -0.2);
            assert_eq!(ctrl.prepare_3d_scene().is_some(), want_3d);

            ctrl.cycle_scenario();
            ctrl.reset();
            assert_eq!(ctrl.steps(), 0);
            ctrl.toggle_play();
            assert!(!ctrl.is_playing());
            ctrl.set_reduced_motion(true);
            assert!(ctrl.is_reduced_motion());
            ctrl.set_reduced_motion(false);
            ctrl.play();
            ctrl.set_dragging(true);
            ctrl.set_dragging(false);
            ctrl.mark_frame_rendered();
            assert!(ctrl.has_rendered_first_frame());
            ctrl.pause();
            assert!(!ctrl.is_playing());
        }
        assert_eq!(Preset::from_attr("unknown"), None);
    }
}
