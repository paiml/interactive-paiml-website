//! 3D Multi-Stage Rocket, 3D Boids Swarm & 2D 128x128 Fluid Vortex WASM simulations.
//!
//! Pure-Rust core (`math`, `shaders`, `rocket`, `boids`, `fluid`) compiles and
//! unit-tests natively on Linux; `#[cfg(target_arch = "wasm32")]` modules
//! (`webgl`, `canvas2d`, `dom`) mount onto `canvas[data-sim-preset=...]`.

pub mod boids;
pub mod fluid;
pub mod math;
pub mod rocket;
pub mod shaders;

#[cfg(target_arch = "wasm32")]
mod canvas2d;
#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod webgl;

pub use boids::{Boid, BoidsScenario, BoidsSim, BOID_COUNT, BOUND_R, V_MAX, V_MIN};
pub use fluid::{FluidScenario, FluidSim, GRID_N};
pub use math::{
    capped_dpr, Camera3D, SceneBatch, Vec3, Xorshift64, MAX_DPR, MIN_DPR, VERTEX_FLOATS,
};
pub use rocket::{
    atmosphere_density, initial_total_mass, FlightStage, RocketScenario, RocketSim,
    CONTRACT_TSIOLKOVSKY_ENERGY_V1, EARTH_MU, G0, STAGE1_DRY_KG, STAGE1_ISP_S, STAGE1_PROP_KG,
    STAGE2_DRY_KG, STAGE2_ISP_S, STAGE2_PROP_KG, TSIOLKOVSKY_TOL,
};

/// Allowed simulation playback speed multipliers (`0.25x` to `4x`).
pub const SPEED_STEPS: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "aero_web.js";

/// Default readout DOM update interval in milliseconds.
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 125.0;

/// Simulation preset selected via `canvas[data-sim-preset]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    RocketAscent3d,
    BoidsSwarm3d,
    FluidVortex2d,
}

impl Preset {
    /// Parse `data-sim-preset` attribute value.
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr {
            "rocket_ascent_3d" => Some(Self::RocketAscent3d),
            "boids_swarm_3d" => Some(Self::BoidsSwarm3d),
            "fluid_vortex_2d" => Some(Self::FluidVortex2d),
            _ => None,
        }
    }

    /// True if this preset renders with WebGL2 (3D); false for `Canvas2D` (2D).
    #[must_use]
    pub const fn is_3d(self) -> bool {
        matches!(self, Self::RocketAscent3d | Self::BoidsSwarm3d)
    }

    /// Accessible default `aria-label` when none is provided in HTML.
    #[must_use]
    pub const fn aria_label(self) -> &'static str {
        match self {
            Self::RocketAscent3d => "Interactive 3D multi-stage rocket gravity-turn ascent",
            Self::BoidsSwarm3d => "Interactive 3D boids swarm flocking simulation",
            Self::FluidVortex2d => "Interactive 2D incompressible fluid vortex shedding simulation",
        }
    }
}

enum SimKind {
    Rocket(RocketSim),
    Boids(BoidsSim),
    Fluid(FluidSim),
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;

/// Unified pure-Rust simulation controller shared by all 3 presets.
pub struct AeroController {
    preset: Preset,
    sim: SimKind,
    batch: SceneBatch,
    flags: u8,
    speed_idx: usize,
    last_readout_ms: f64,
}

impl AeroController {
    /// Create a controller for the specified preset.
    #[must_use]
    pub fn new(preset: Preset, reduced_motion: bool) -> Self {
        let sim = match preset {
            Preset::RocketAscent3d => {
                SimKind::Rocket(RocketSim::new(RocketScenario::LeoGravityTurn))
            }
            Preset::BoidsSwarm3d => SimKind::Boids(BoidsSim::new(BoidsScenario::FreeFlock)),
            Preset::FluidVortex2d => SimKind::Fluid(FluidSim::new(FluidScenario::KarmanVortex)),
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
            speed_idx: 2, // 1.0x default
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    #[must_use]
    pub const fn preset(&self) -> Preset {
        self.preset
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
            SimKind::Rocket(s) => s.reset(),
            SimKind::Boids(s) => s.reset(),
            SimKind::Fluid(s) => s.reset(),
        }
        self.flags |= FLAG_DIRTY;
    }

    pub fn cycle_scenario(&mut self) {
        match &mut self.sim {
            SimKind::Rocket(s) => s.cycle_scenario(),
            SimKind::Boids(s) => s.cycle_scenario(),
            SimKind::Fluid(s) => s.cycle_scenario(),
        }
        self.flags |= FLAG_DIRTY;
    }

    /// Current playback speed multiplier (`0.25x` to `4x`).
    #[must_use]
    pub const fn speed_multiplier(&self) -> f32 {
        SPEED_STEPS[self.speed_idx]
    }

    /// Cycle playback speed through `0.25x -> 0.5x -> 1x -> 2x -> 4x -> 0.25x`.
    pub fn cycle_speed(&mut self) {
        self.speed_idx = (self.speed_idx + 1) % SPEED_STEPS.len();
        self.flags |= FLAG_DIRTY;
    }

    #[must_use]
    pub const fn speed_label(&self) -> &'static str {
        match self.speed_idx {
            0 => "Speed: 0.25x",
            1 => "Speed: 0.5x",
            2 => "Speed: 1x",
            3 => "Speed: 2x",
            _ => "Speed: 4x",
        }
    }

    pub fn orbit_camera(&mut self, d_yaw: f32, d_pitch: f32) {
        match &mut self.sim {
            SimKind::Rocket(s) => {
                s.camera.orbit(d_yaw, d_pitch);
                self.flags |= FLAG_DIRTY;
            }
            SimKind::Boids(s) => {
                s.camera.orbit(d_yaw, d_pitch);
                self.flags |= FLAG_DIRTY;
            }
            SimKind::Fluid(_) => {}
        }
    }

    pub fn zoom_camera(&mut self, factor: f32) {
        match &mut self.sim {
            SimKind::Rocket(s) => {
                s.camera.zoom(factor);
                self.flags |= FLAG_DIRTY;
            }
            SimKind::Boids(s) => {
                s.camera.zoom(factor);
                self.flags |= FLAG_DIRTY;
            }
            SimKind::Fluid(_) => {}
        }
    }

    pub fn inject_fluid_impulse(&mut self, nx: f32, ny: f32, dx: f32, dy: f32) {
        if let SimKind::Fluid(s) = &mut self.sim {
            s.inject_impulse(nx, ny, dx, dy);
            self.flags |= FLAG_DIRTY;
        }
    }

    pub fn advance_frame(&mut self, dt_sec: f32) {
        if !self.is_playing() || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dragging = (self.flags & FLAG_DRAGGING) != 0;
        let scaled_dt = dt_sec * self.speed_multiplier();
        match &mut self.sim {
            SimKind::Rocket(s) => {
                s.advance_frame(scaled_dt);
                if !dragging {
                    s.camera.orbit(dt_sec * 0.09, 0.0);
                }
            }
            SimKind::Boids(s) => {
                s.step(scaled_dt);
                if !dragging {
                    s.camera.orbit(dt_sec * 0.14, 0.0);
                }
            }
            SimKind::Fluid(s) => {
                s.step(scaled_dt);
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
            SimKind::Rocket(s) => s.steps(),
            SimKind::Boids(s) => s.steps(),
            SimKind::Fluid(s) => s.steps(),
        }
    }

    #[must_use]
    pub fn scenario_label(&self) -> &'static str {
        match &self.sim {
            SimKind::Rocket(s) => s.scenario().label(),
            SimKind::Boids(s) => s.scenario().label(),
            SimKind::Fluid(s) => s.scenario().label(),
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        match &self.sim {
            SimKind::Rocket(s) => s.invariant_readout(),
            SimKind::Boids(s) => s.invariant_readout(),
            SimKind::Fluid(s) => s.invariant_readout(),
        }
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        match &self.sim {
            SimKind::Rocket(s) => s.metric_readout(),
            SimKind::Boids(s) => s.metric_readout(),
            SimKind::Fluid(s) => s.metric_readout(),
        }
    }

    /// Populate and return `(camera, scene_batch)` for 3D presets.
    pub fn prepare_3d_scene(&mut self) -> Option<(&Camera3D, &SceneBatch)> {
        match &self.sim {
            SimKind::Rocket(s) => {
                s.build_scene(&mut self.batch);
                Some((&s.camera, &self.batch))
            }
            SimKind::Boids(s) => {
                s.build_scene(&mut self.batch);
                Some((&s.camera, &self.batch))
            }
            SimKind::Fluid(_) => None,
        }
    }

    /// Access mutable 2D fluid simulator when mounted as `fluid_vortex_2d`.
    pub fn fluid_sim_mut(&mut self) -> Option<&mut FluidSim> {
        match &mut self.sim {
            SimKind::Fluid(s) => Some(s),
            _ => None,
        }
    }
}

/// Generate the 2-line ES module boot script (`aero_boot.js`).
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_js_emits_two_line_module_and_rejects_bad_filenames() {
        let js = boot_js(DEFAULT_LOADER_FILENAME).expect("default loader valid");
        assert_eq!(js, "import init from \"./aero_web.js\";\ninit();\n");
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
    }

    #[test]
    fn preset_parsing_and_controller_lifecycle() {
        for (attr, expected) in [
            ("rocket_ascent_3d", Preset::RocketAscent3d),
            ("boids_swarm_3d", Preset::BoidsSwarm3d),
            ("fluid_vortex_2d", Preset::FluidVortex2d),
        ] {
            assert_eq!(Preset::from_attr(attr), Some(expected));
            let mut ctrl = AeroController::new(expected, false);
            assert!(ctrl.should_render_frame());
            ctrl.advance_frame(1.0 / 60.0);
            assert!(ctrl.steps() >= 1);
            assert_ne!(ctrl.invariant_readout(), "");
            assert_ne!(ctrl.metric_readout(), "");
            ctrl.cycle_scenario();
            ctrl.cycle_speed();
            assert_eq!(ctrl.speed_multiplier(), 2.0);
            assert_eq!(ctrl.speed_label(), "Speed: 2x");
            ctrl.cycle_speed();
            assert_eq!(ctrl.speed_multiplier(), 4.0);
            ctrl.cycle_speed();
            assert_eq!(ctrl.speed_multiplier(), 0.25);
            ctrl.cycle_speed();
            assert_eq!(ctrl.speed_multiplier(), 0.5);
            ctrl.cycle_speed();
            assert_eq!(ctrl.speed_multiplier(), 1.0);
            ctrl.reset();
            ctrl.mark_frame_rendered();
            assert!(ctrl.has_rendered_first_frame());
        }
        assert_eq!(Preset::from_attr("unknown"), None);
    }
}
