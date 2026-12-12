//! Interactive 3D WebGL2 WASM visual proofs for Wave-2 `/math/` breakthroughs:
//! - `e8_sphere_packing` — Viazovska (2016/2022) `E_8` packing + Coxeter projection
//! - `alphatensor_4x4` — Fawzi et al. (2022) rank-47 4x4 matrix multiplication over `F_2`
//! - `diffusion_sde_ot` — Song et al. / De Bortoli (2021-2024) VP-SDE & Wasserstein-2 OT

pub mod alphatensor;
pub mod diffusion;
pub mod e8;
pub mod math3d;
pub mod shaders;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod webgl;

pub use alphatensor::{
    multiply_alphatensor_f2, multiply_naive64_f2, tensor_residual_after, verify_full_tensor_4096,
    AlphaTensorScenario, AlphaTensorSim, ALPHATENSOR_4X4_F2,
};
pub use diffusion::{
    gmm_score, hungarian_w2_assignment, vp_schedule, DiffusionScenario, DiffusionSim, N_PARTICLES,
    ODE_STEPS,
};
pub use e8::{
    computed_e8_density, coxeter_plane_basis, e8_theta_shell_count, generate_e8_roots,
    magic_radial_witness, verify_e8_root_invariants, E8Root, E8Scenario, E8Sim, E8_DENSITY_EXACT,
};
pub use math3d::{
    bounded_canvas_dims, capped_dpr, Camera3D, SceneBatch, Vec3, Xorshift64, MAX_DPR, MIN_DPR,
    VERTEX_FLOATS,
};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "math2_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// Supported Wave-2 `/math/` presets selected via `canvas[data-sim-preset]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Math2Preset {
    E8SpherePacking,
    Alphatensor4x4,
    DiffusionSdeOt,
}

impl Math2Preset {
    /// Parse `data-sim-preset` (`snake_case` or `kebab-case`).
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "e8_sphere_packing" | "e8-sphere-packing" => Some(Self::E8SpherePacking),
            "alphatensor_4x4" | "alphatensor-4x4" => Some(Self::Alphatensor4x4),
            "diffusion_sde_ot" | "diffusion-sde-ot" => Some(Self::DiffusionSdeOt),
            _ => None,
        }
    }

    /// Accessible default `aria-label` when none is provided in HTML.
    #[must_use]
    pub const fn aria_label(self) -> &'static str {
        match self {
            Self::E8SpherePacking => "Interactive 3D E8 sphere packing Coxeter plane projection",
            Self::Alphatensor4x4 => {
                "Interactive 3D AlphaTensor rank-47 4x4 matrix multiplication tensor"
            }
            Self::DiffusionSdeOt => {
                "Interactive 3D score-based diffusion SDE and Wasserstein-2 OT trajectory"
            }
        }
    }
}

enum SimKind {
    E8(E8Sim),
    Alpha(AlphaTensorSim),
    Diff(DiffusionSim),
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;

/// Unified pure-Rust simulation controller shared by all 3 Wave-2 math proofs.
pub struct Math2Controller {
    sim: SimKind,
    batch: SceneBatch,
    flags: u8,
    speed: f32,
    last_readout_ms: f64,
}

fn parse_u32_simple(s: &str) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    let mut acc = 0u32;
    for b in s.bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc.saturating_mul(10).saturating_add(u32::from(b - b'0'));
    }
    Some(acc)
}

fn parse_unsigned_f32(rest: &[u8]) -> Option<f32> {
    let mut val = 0.0_f32;
    let mut frac = 0.0_f32;
    let mut seen = false;
    for &b in rest {
        if b == b'.' && frac == 0.0 {
            frac = 0.1;
            continue;
        }
        if !b.is_ascii_digit() {
            return None;
        }
        seen = true;
        let d = f32::from(b - b'0');
        val = if frac == 0.0 {
            val * 10.0 + d
        } else {
            val + d * frac
        };
        if frac != 0.0 {
            frac *= 0.1;
        }
    }
    seen.then_some(val)
}

fn parse_f32_simple(s: &str) -> Option<f32> {
    let (neg, rest) = match s.as_bytes().split_first()? {
        (b'-', r) => (true, r),
        (b'+', r) => (false, r),
        _ => (false, s.as_bytes()),
    };
    let val = parse_unsigned_f32(rest)?;
    Some(if neg { -val } else { val })
}

impl Math2Controller {
    /// Create a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: Math2Preset, reduced_motion: bool) -> Self {
        let sim = match preset {
            Math2Preset::E8SpherePacking => SimKind::E8(E8Sim::new()),
            Math2Preset::Alphatensor4x4 => SimKind::Alpha(AlphaTensorSim::new()),
            Math2Preset::DiffusionSdeOt => SimKind::Diff(DiffusionSim::new()),
        };
        let mut flags = FLAG_DIRTY;
        if reduced_motion {
            flags |= FLAG_REDUCED;
        } else {
            flags |= FLAG_PLAYING;
        }
        Self {
            sim,
            batch: SceneBatch::new(),
            flags,
            speed: 1.0,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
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
            SimKind::E8(s) => s.reset(),
            SimKind::Alpha(s) => s.reset(),
            SimKind::Diff(s) => s.reset(),
        }
        self.flags |= FLAG_DIRTY;
    }

    pub fn cycle_scenario(&mut self) {
        match &mut self.sim {
            SimKind::E8(s) => s.cycle_scenario(),
            SimKind::Alpha(s) => s.cycle_scenario(),
            SimKind::Diff(s) => s.cycle_scenario(),
        }
        self.flags |= FLAG_DIRTY;
    }

    pub fn orbit_camera(&mut self, d_yaw: f32, d_pitch: f32) {
        match &mut self.sim {
            SimKind::E8(s) => s.camera.orbit(d_yaw, d_pitch),
            SimKind::Alpha(s) => s.camera.orbit(d_yaw, d_pitch),
            SimKind::Diff(s) => s.camera.orbit(d_yaw, d_pitch),
        }
        self.flags |= FLAG_DIRTY;
    }

    pub fn zoom_camera(&mut self, factor: f32) {
        match &mut self.sim {
            SimKind::E8(s) => s.camera.zoom(factor),
            SimKind::Alpha(s) => s.camera.zoom(factor),
            SimKind::Diff(s) => s.camera.zoom(factor),
        }
        self.flags |= FLAG_DIRTY;
    }

    pub fn advance_frame(&mut self, dt_sec: f32) {
        if !self.is_playing() || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.step_inner(dt_sec * self.speed);
    }

    /// Deterministically advance by exact `dt_sec` (even when paused or under `prefers-reduced-motion`).
    pub fn step_deterministic(&mut self, dt_sec: f32) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.step_inner(dt_sec * self.speed);
    }

    fn step_inner(&mut self, dt_sec: f32) {
        let orbit_rate = match &mut self.sim {
            SimKind::E8(s) => {
                s.step(dt_sec);
                0.16
            }
            SimKind::Alpha(s) => {
                s.step(dt_sec);
                0.12
            }
            SimKind::Diff(s) => {
                s.step(dt_sec);
                0.14
            }
        };
        if (self.flags & FLAG_DRAGGING) == 0 {
            self.orbit_camera(dt_sec * orbit_rate, 0.0);
        }
        self.flags |= FLAG_DIRTY;
    }

    fn apply_scalar_param(&mut self, key: &str, val: &str) {
        if key == "speed" {
            if let Some(s) = parse_f32_simple(val) {
                self.speed = s.clamp(0.05, 8.0);
            }
        } else if key == "preset" || key == "scenario" {
            self.set_scenario_index(parse_u32_simple(val).unwrap_or(0).min(8));
        } else if key == "step" {
            self.step_n(parse_u32_simple(val).unwrap_or(0).min(600));
        }
    }

    fn set_scenario_index(&mut self, idx: u32) {
        self.sim = match self.sim {
            SimKind::E8(_) => SimKind::E8(E8Sim::new()),
            SimKind::Alpha(_) => SimKind::Alpha(AlphaTensorSim::new()),
            SimKind::Diff(_) => SimKind::Diff(DiffusionSim::new()),
        };
        for _ in 0..idx {
            self.cycle_scenario();
        }
    }

    fn step_n(&mut self, count: u32) {
        for _ in 0..count {
            self.step_deterministic(1.0 / 30.0);
        }
    }

    fn apply_camera_param(&mut self, key: &str, val: &str) {
        let Some(num) = parse_f32_simple(val) else {
            return;
        };
        match key {
            "yaw" => self.orbit_camera(num, 0.0),
            "pitch" => self.orbit_camera(0.0, num),
            "zoom" if num > 0.0 => self.zoom_camera(num.clamp(0.25, 4.0)),
            _ => {}
        }
    }

    /// Apply compact `key=val` parameter overrides (`speed=`, `preset=`, `step=`, `yaw=`, `pitch=`, `zoom=`).
    pub fn apply_params(&mut self, spec: &str) {
        for pair in spec.split(['&', ';', ',', '\n', ' ']) {
            let Some((k, v)) = pair.trim().split_once('=') else {
                continue;
            };
            let (key, val) = (k.trim(), v.trim());
            self.apply_scalar_param(key, val);
            self.apply_camera_param(key, val);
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
            SimKind::E8(s) => s.steps(),
            SimKind::Alpha(s) => s.steps(),
            SimKind::Diff(s) => s.steps(),
        }
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match &self.sim {
            SimKind::E8(s) => s.scenario().label(),
            SimKind::Alpha(s) => s.scenario().label(),
            SimKind::Diff(s) => s.scenario().label(),
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        match &self.sim {
            SimKind::E8(s) => s.invariant_readout(),
            SimKind::Alpha(s) => s.invariant_readout(),
            SimKind::Diff(s) => s.invariant_readout(),
        }
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        match &self.sim {
            SimKind::E8(s) => s.metric_readout(),
            SimKind::Alpha(s) => s.metric_readout(),
            SimKind::Diff(s) => s.metric_readout(),
        }
    }

    /// Populate and return `(camera, scene_batch)` for WebGL2 rendering.
    pub fn prepare_scene(&mut self) -> (&Camera3D, &SceneBatch) {
        match &self.sim {
            SimKind::E8(s) => {
                s.build_scene(&mut self.batch);
                (&s.camera, &self.batch)
            }
            SimKind::Alpha(s) => {
                s.build_scene(&mut self.batch);
                (&s.camera, &self.batch)
            }
            SimKind::Diff(s) => {
                s.build_scene(&mut self.batch);
                (&s.camera, &self.batch)
            }
        }
    }
}

/// Parse URL query string (`?embed=1&chrome=0&alpha=1`) into `(embed, chrome_zero, alpha)`.
#[must_use]
pub fn parse_embed_flags(search: &str) -> (bool, bool, bool) {
    let mut embed = false;
    let mut chrome_zero = false;
    let mut alpha = false;
    for pair in search.trim_start_matches('?').split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        match (k, v) {
            ("embed", "1" | "true") => embed = true,
            ("chrome", "0" | "false") => chrome_zero = true,
            ("alpha", "1" | "true") => alpha = true,
            _ => {}
        }
    }
    (embed, chrome_zero, alpha)
}

/// Generate the 2-line ES module boot script (`math2_boot.js`).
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
        assert_eq!(js, "import init from \"./math2_web.js\";\ninit();\n");
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("bad.txt").is_err());
    }

    #[test]
    fn controller_lifecycle_covers_all_three_presets() {
        for (attr, expected) in [
            ("e8_sphere_packing", Math2Preset::E8SpherePacking),
            ("e8-sphere-packing", Math2Preset::E8SpherePacking),
            ("alphatensor_4x4", Math2Preset::Alphatensor4x4),
            ("alphatensor-4x4", Math2Preset::Alphatensor4x4),
            ("diffusion_sde_ot", Math2Preset::DiffusionSdeOt),
            ("diffusion-sde-ot", Math2Preset::DiffusionSdeOt),
        ] {
            assert_eq!(Math2Preset::from_attr(attr), Some(expected));
            assert!(!expected.aria_label().is_empty());

            let paused_ctrl = Math2Controller::new(expected, true);
            assert!(!paused_ctrl.is_playing());
            assert!(paused_ctrl.is_reduced_motion());

            let mut ctrl = Math2Controller::new(expected, false);
            assert!(ctrl.is_playing());
            assert!(ctrl.should_render_frame());
            let (_, batch) = ctrl.prepare_scene();
            assert!(!batch.points.is_empty());
            ctrl.mark_frame_rendered();
            assert!(ctrl.has_rendered_first_frame());
            assert!(!ctrl.should_render_frame());

            ctrl.advance_frame(-1.0);
            ctrl.advance_frame(1.0 / 60.0);
            assert!(ctrl.steps() >= 1);
            assert!(ctrl.should_update_readout(0.0));
            assert!(!ctrl.should_update_readout(100.0));
            assert!(!ctrl.should_update_readout(f64::NAN));
            assert!(ctrl.should_update_readout(300.0));

            ctrl.orbit_camera(0.1, 0.05);
            ctrl.zoom_camera(0.9);
            ctrl.set_dragging(true);
            ctrl.advance_frame(1.0 / 60.0);
            ctrl.set_dragging(false);

            ctrl.cycle_scenario();
            assert!(!ctrl.scenario_label().is_empty());
            assert!(!ctrl.invariant_readout().is_empty());
            assert!(!ctrl.metric_readout().is_empty());

            ctrl.toggle_play();
            assert!(!ctrl.is_playing());
            ctrl.play();
            assert!(ctrl.is_playing());
            ctrl.pause();
            assert!(!ctrl.is_playing());

            ctrl.set_reduced_motion(true);
            assert!(ctrl.is_reduced_motion());
            assert!(!ctrl.is_playing());
            ctrl.set_reduced_motion(false);
            ctrl.reset();
            ctrl.mark_dirty();
            assert!(ctrl.should_render_frame());
        }
        assert_eq!(Math2Preset::from_attr("unknown"), None);
    }

    #[test]
    fn deterministic_bridge_params_and_embed_flags() {
        assert_eq!(
            parse_embed_flags("?embed=1&chrome=0&alpha=1"),
            (true, true, true)
        );
        assert_eq!(parse_embed_flags("?foo=bar&noval"), (false, false, false));

        let mut ctrl = Math2Controller::new(Math2Preset::Alphatensor4x4, true);
        let initial_label = ctrl.scenario_label();
        assert!(!ctrl.is_playing());
        ctrl.step_deterministic(-1.0);
        assert_eq!(ctrl.steps(), 0);
        ctrl.step_deterministic(1.0 / 30.0);
        assert_eq!(ctrl.steps(), 1);

        // Idempotent preset selection: calling preset=1 twice lands on the same scenario,
        // and preset=0 restores scenario 0.
        ctrl.apply_params("preset=1");
        let label_one = ctrl.scenario_label();
        ctrl.apply_params("preset=1");
        assert_eq!(ctrl.scenario_label(), label_one);
        ctrl.apply_params("preset=0");
        assert_eq!(ctrl.scenario_label(), initial_label);

        ctrl.apply_params("speed=+2.0&preset=1&step=2&yaw=-0.1&pitch=0.05&zoom=1.1&ignored=1&bare");
        ctrl.apply_params("speed=&step=&speed=bad&step=bad&yaw=bad&pitch=bad&zoom=bad&zoom=-1");
        assert_eq!(ctrl.steps(), 2);

        for preset in [Math2Preset::E8SpherePacking, Math2Preset::DiffusionSdeOt] {
            let mut c = Math2Controller::new(preset, true);
            let s0 = c.scenario_label();
            c.apply_params("scenario=1");
            let s1 = c.scenario_label();
            c.apply_params("scenario=1");
            assert_eq!(c.scenario_label(), s1);
            c.apply_params("scenario=0");
            assert_eq!(c.scenario_label(), s0);
        }
    }
}

#[cfg(test)]
mod param_bound_tests {
    use super::*;

    fn applied(preset: Math2Preset, spec: &str) -> Math2Controller {
        let mut ctrl = Math2Controller::new(preset, true);
        ctrl.apply_params(spec);
        ctrl
    }

    #[test]
    fn speed_below_floor_clamps_up_and_above_passes() {
        let speed = |spec: &str| applied(Math2Preset::E8SpherePacking, spec).speed;
        assert!((speed("speed=0.049") - 0.05).abs() < 1e-6);
        assert!((speed("speed=0.051") - 0.051).abs() < 1e-6);
    }

    #[test]
    fn speed_above_ceiling_clamps_down_and_below_passes() {
        let speed = |spec: &str| applied(Math2Preset::E8SpherePacking, spec).speed;
        assert!((speed("speed=8.0") - 8.0).abs() < 1e-6);
        assert!((speed("speed=8.2") - 8.0).abs() < 1e-6);
        assert!((speed("speed=7.9") - 7.9).abs() < 1e-6);
    }

    #[test]
    fn step_cap_600_straddled_by_599_and_601() {
        let steps = |spec: &str| applied(Math2Preset::Alphatensor4x4, spec).steps();
        assert_eq!(steps("step=599"), 599);
        assert_eq!(steps("step=600"), 600);
        assert_eq!(steps("step=601"), 600);
    }

    #[test]
    fn scenario_cap_8_selects_index_2_of_three() {
        for preset in [
            Math2Preset::E8SpherePacking,
            Math2Preset::Alphatensor4x4,
            Math2Preset::DiffusionSdeOt,
        ] {
            let label = |spec: &str| applied(preset, spec).scenario_label();
            let index_2 = label("scenario=2");
            assert_ne!(label("scenario=0"), index_2);
            assert_eq!(label("scenario=8"), index_2);
            assert_eq!(label("scenario=9"), index_2);
        }
    }
}
