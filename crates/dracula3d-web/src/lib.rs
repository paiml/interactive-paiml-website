//! First-person 3D WebGL2 + `Canvas2D` fallback games in zero-JS Rust+WASM: Dracula Vanish
//! (`dracula-boss-3d`, `game-dracula-v1`) and Plumbline Survey (`tunnel-runner-3d`).

pub mod ai;
pub mod game;
pub mod math3d;
pub mod physics;
pub mod scene;
pub mod shaders;
pub mod tunnel;
pub mod tunnel_scene;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod webgl;

#[cfg(target_arch = "wasm32")]
pub use dom::start;

pub use ai::InputState;
pub use game::{DraculaGame, GameState, FIXED_DT};
pub use math3d::{bounded_canvas_dims, capped_dpr, Palette, NEAR_PLANE, VERTEX_FLOATS};
pub use scene::{build_scene, SceneBatch};
use tunnel::TunnelGame;
use tunnel_scene::build_tunnel_scene;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "dracula3d_web.js";

/// DOM attribute name used on touch-pad buttons (`site/prerender/src/page.rs`).
pub const TOUCH_KEY_ATTR: &str = "data-touch-key";

/// DOM selector used to discover touch-pad buttons inside a Dracula root element.
pub const TOUCH_KEY_SELECTOR: &str = "[data-touch-key]";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// Supported presets selected via `canvas[data-sim-preset]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraculaPreset {
    DraculaBoss3d,
    TunnelRunner3d,
}

impl DraculaPreset {
    /// Parse `data-sim-preset` (`snake_case` or `kebab-case`).
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "dracula_boss_3d" | "dracula-boss-3d" => Some(Self::DraculaBoss3d),
            "tunnel_runner_3d" | "tunnel-runner-3d" => Some(Self::TunnelRunner3d),
            _ => None,
        }
    }

    /// Digit-free accessible default `aria-label` when omitted in HTML.
    #[must_use]
    pub const fn aria_label(self) -> &'static str {
        match self {
            Self::DraculaBoss3d => "Dracula Vanish interactive Gothic nave",
            Self::TunnelRunner3d => "Plumbline Survey interactive conduit flight",
        }
    }
}

/// Side-effect classification returned by `DraculaController::handle_key`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyEffect {
    #[default]
    None,
    Escape,
    ModeChanged,
    ActionTaken,
}

/// Outcome returned by `DraculaController::handle_key` to guide DOM `preventDefault` and focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyOutcome {
    pub should_prevent_default: bool,
    pub effect: KeyEffect,
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DIRTY: u8 = 1 << 2;
const FLAG_FIRST_FRAME: u8 = 1 << 3;

const HELD_FWD: u8 = 1 << 0;
const HELD_BACK: u8 = 1 << 1;
const HELD_LEFT: u8 = 1 << 2;
const HELD_RIGHT: u8 = 1 << 3;

const MOVE_BINDINGS: [(&str, &str, u8, bool); 8] = [
    ("ArrowUp", "ArrowUp", HELD_FWD, true),
    ("ArrowDown", "ArrowDown", HELD_BACK, true),
    ("ArrowLeft", "ArrowLeft", HELD_LEFT, true),
    ("ArrowRight", "ArrowRight", HELD_RIGHT, true),
    ("w", "KeyW", HELD_FWD, false),
    ("s", "KeyS", HELD_BACK, false),
    ("a", "KeyA", HELD_LEFT, false),
    ("d", "KeyD", HELD_RIGHT, false),
];

fn map_move_bit(key: &str, code: &str) -> Option<(u8, bool)> {
    MOVE_BINDINGS.iter().find_map(|&(k, c, bit, prevent)| {
        (key.eq_ignore_ascii_case(k) || code == c).then_some((bit, prevent))
    })
}

/// Pure-Rust simulation controller bridging keyboard/controls, fixed-timestep loop, and rendering.
pub struct DraculaController {
    pub game: DraculaGame,
    /// Present only for the `tunnel_runner_3d` preset; it then replaces `game`.
    pub tunnel: Option<Box<TunnelGame>>,
    pub palette: Palette,
    pub batch: SceneBatch,
    held_mask: u8,
    pending_fire: bool,
    accum_sec: f32,
    flags: u8,
    last_readout_ms: f64,
}

impl DraculaController {
    /// Create a new seeded controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: DraculaPreset, reduced_motion: bool) -> Self {
        let mut flags = FLAG_DIRTY;
        if reduced_motion {
            flags |= FLAG_REDUCED;
        } else {
            flags |= FLAG_PLAYING;
        }
        Self {
            game: DraculaGame::new(202_691, true),
            tunnel: (preset == DraculaPreset::TunnelRunner3d)
                .then(|| Box::new(TunnelGame::new(202_812, true))),
            palette: Palette::default(),
            batch: SceneBatch::new(),
            held_mask: 0,
            pending_fire: false,
            accum_sec: 0.0,
            flags,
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

    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = palette;
        self.flags |= FLAG_DIRTY;
    }

    pub fn mark_dirty(&mut self) {
        self.flags |= FLAG_DIRTY;
    }

    pub fn clear_input(&mut self) {
        self.held_mask = 0;
        self.pending_fire = false;
    }

    const fn ai_mode(&self) -> bool {
        match &self.tunnel {
            Some(t) => t.ai_mode,
            None => self.game.ai_mode,
        }
    }

    fn set_ai_mode(&mut self, on: bool) {
        match &mut self.tunnel {
            Some(t) => t.ai_mode = on,
            None => self.game.ai_mode = on,
        }
    }

    fn step_game(&mut self, input: InputState) {
        match &mut self.tunnel {
            Some(t) => t.step_fixed(input),
            None => self.game.step_fixed(input),
        }
    }

    /// Fixed steps simulated so far.
    #[must_use]
    pub fn steps(&self) -> u64 {
        self.tunnel.as_ref().map_or(self.game.steps, |t| t.steps)
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        self.tunnel
            .as_ref()
            .map_or_else(|| self.game.invariant_readout(), |t| t.invariant_readout())
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        self.tunnel
            .as_ref()
            .map_or_else(|| self.game.metric_readout(), |t| t.metric_readout())
    }

    pub fn reset(&mut self) {
        match &mut self.tunnel {
            Some(t) => t.reset(),
            None => self.game.reset(),
        }
        self.clear_input();
        self.accum_sec = 0.0;
        self.flags |= FLAG_DIRTY;
    }

    pub fn toggle_human_mode(&mut self) {
        self.set_ai_mode(!self.ai_mode());
        self.clear_input();
        self.flags |= FLAG_DIRTY;
    }

    fn set_held_bit(&mut self, bit: u8, pressed: bool) {
        if pressed {
            self.held_mask |= bit;
        } else {
            self.held_mask &= !bit;
        }
    }

    /// Handle keydown (`pressed = true`) and keyup (`pressed = false`) events.
    pub fn handle_key(&mut self, key: &str, code: &str, pressed: bool, repeat: bool) -> KeyOutcome {
        if key == "Escape" || code == "Escape" {
            self.clear_input();
            return KeyOutcome {
                should_prevent_default: false,
                effect: KeyEffect::Escape,
            };
        }
        if let Some((bit, prevent)) = map_move_bit(key, code) {
            self.set_held_bit(bit, pressed);
            return self.human_key_outcome(prevent, pressed);
        }
        if key == " " || key == "Spacebar" || code == "Space" {
            if pressed && !repeat {
                self.pending_fire = true;
            }
            return self.human_key_outcome(true, pressed);
        }
        let effect = if pressed && !repeat {
            self.handle_meta_key(key, code)
        } else {
            KeyEffect::None
        };
        KeyOutcome {
            should_prevent_default: false,
            effect,
        }
    }

    fn handle_meta_key(&mut self, key: &str, code: &str) -> KeyEffect {
        if matches!(key, "p" | "P") || code == "KeyP" {
            self.toggle_play();
            KeyEffect::ActionTaken
        } else if matches!(key, "r" | "R") || code == "KeyR" {
            self.reset();
            KeyEffect::ActionTaken
        } else if matches!(key, "m" | "M") || code == "KeyM" {
            self.toggle_human_mode();
            KeyEffect::ModeChanged
        } else {
            KeyEffect::None
        }
    }

    fn human_key_outcome(&mut self, prevent: bool, pressed: bool) -> KeyOutcome {
        let effect = if pressed && self.ai_mode() {
            self.set_ai_mode(false);
            KeyEffect::ModeChanged
        } else {
            KeyEffect::None
        };
        KeyOutcome {
            should_prevent_default: prevent,
            effect,
        }
    }

    fn current_human_input(&self) -> InputState {
        let thrust = i8::from((self.held_mask & HELD_FWD) != 0)
            - i8::from((self.held_mask & HELD_BACK) != 0);
        let turn = i8::from((self.held_mask & HELD_RIGHT) != 0)
            - i8::from((self.held_mask & HELD_LEFT) != 0);
        InputState {
            thrust,
            turn,
            fire: false,
        }
    }

    /// Advance fixed-timestep simulation (`FIXED_DT = 1/60 s`).
    pub fn advance_frame(&mut self, dt_sec: f32) {
        if !self.is_playing() || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.accum_sec = (self.accum_sec + dt_sec).min(0.1);
        let ticks = (self.accum_sec / FIXED_DT).floor() as u32;
        if ticks == 0 {
            return;
        }
        self.accum_sec -= (ticks as f32) * FIXED_DT;
        for _ in 0..ticks {
            let mut input = self.current_human_input();
            input.fire |= std::mem::take(&mut self.pending_fire);
            self.step_game(input);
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
    pub const fn scenario_label(&self) -> &'static str {
        if self.ai_mode() {
            "Mode: AI Attract"
        } else {
            "Mode: Human"
        }
    }

    #[must_use]
    pub fn prepare_scene(&mut self, aspect: f32) -> &SceneBatch {
        let (pal, batch) = (&self.palette, &mut self.batch);
        match &self.tunnel {
            Some(t) => build_tunnel_scene(t, pal, aspect, batch),
            None => build_scene(&self.game, pal, aspect, batch),
        }
        &self.batch
    }
}

/// Generate the 2-line ES module boot script (`dracula3d_boot.js`).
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
    fn boot_js_emits_two_line_module_and_rejects_bad_paths() {
        let js = boot_js(DEFAULT_LOADER_FILENAME).expect("valid boot js");
        assert_eq!(js, "import init from \"./dracula3d_web.js\";\ninit();\n");
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("bad.txt").is_err());
    }

    #[test]
    fn controller_keyboard_mode_and_lifecycle_work() {
        assert_eq!(
            DraculaPreset::from_attr("dracula_boss_3d"),
            Some(DraculaPreset::DraculaBoss3d)
        );
        assert_eq!(
            DraculaPreset::from_attr("dracula-boss-3d"),
            Some(DraculaPreset::DraculaBoss3d)
        );
        assert_eq!(DraculaPreset::from_attr("other"), None);
        assert_ne!(DraculaPreset::DraculaBoss3d.aria_label(), "");

        let paused = DraculaController::new(DraculaPreset::DraculaBoss3d, true);
        assert!(!paused.is_playing());
        assert!(paused.is_reduced_motion());

        let mut ctrl = DraculaController::new(DraculaPreset::DraculaBoss3d, false);
        assert!(ctrl.is_playing());
        assert!(ctrl.should_render_frame());
        assert_eq!(ctrl.scenario_label(), "Mode: AI Attract");

        let p_res = ctrl.handle_key("p", "KeyP", true, false);
        assert_eq!(p_res.effect, KeyEffect::ActionTaken);
        assert!(!ctrl.is_playing());
        assert!(ctrl.game.ai_mode);
        ctrl.play();
        let r_res = ctrl.handle_key("r", "KeyR", true, false);
        assert_eq!(r_res.effect, KeyEffect::ActionTaken);
        assert!(ctrl.game.ai_mode);

        let m_res = ctrl.handle_key("m", "KeyM", true, false);
        assert_eq!(m_res.effect, KeyEffect::ModeChanged);
        assert_eq!(ctrl.scenario_label(), "Mode: Human");
        ctrl.toggle_human_mode();
        assert_eq!(ctrl.scenario_label(), "Mode: AI Attract");

        let k_w = ctrl.handle_key("w", "KeyW", true, false);
        assert_eq!(k_w.effect, KeyEffect::ModeChanged);
        assert!(!k_w.should_prevent_default);
        assert!(!ctrl.game.ai_mode);
        let _ = ctrl.handle_key("w", "KeyW", false, false);
        let _ = ctrl.handle_key("s", "KeyS", true, false);
        let _ = ctrl.handle_key("s", "KeyS", false, false);
        let _ = ctrl.handle_key("a", "KeyA", true, false);
        let _ = ctrl.handle_key("a", "KeyA", false, false);
        let _ = ctrl.handle_key("d", "KeyD", true, false);
        let _ = ctrl.handle_key("d", "KeyD", false, false);
        let k_up = ctrl.handle_key("ArrowUp", "ArrowUp", true, false);
        assert!(k_up.should_prevent_default);
        let k_up_code = ctrl.handle_key("", "ArrowUp", false, false);
        assert!(k_up_code.should_prevent_default);
        let _ = ctrl.handle_key("ArrowDown", "ArrowDown", true, false);
        let _ = ctrl.handle_key("ArrowLeft", "ArrowLeft", true, false);
        let _ = ctrl.handle_key("ArrowRight", "ArrowRight", true, false);
        let space_ev = ctrl.handle_key(" ", "Space", true, false);
        assert!(space_ev.should_prevent_default);
        let space_rep = ctrl.handle_key(" ", "Space", true, true);
        assert!(space_rep.should_prevent_default);
        let other = ctrl.handle_key("x", "KeyX", true, false);
        assert_eq!(other.effect, KeyEffect::None);
        let rep = ctrl.handle_key("p", "KeyP", true, true);
        assert_eq!(rep.effect, KeyEffect::None);
        let rel = ctrl.handle_key("r", "KeyR", false, false);
        assert_eq!(rel.effect, KeyEffect::None);

        ctrl.advance_frame(0.001);
        ctrl.advance_frame(1.0 / 60.0);
        assert!(ctrl.game.steps >= 1);
        let _ = ctrl.prepare_scene(16.0 / 9.0);
        ctrl.mark_frame_rendered();
        assert!(!ctrl.should_render_frame());

        let esc = ctrl.handle_key("Escape", "Escape", true, false);
        assert_eq!(esc.effect, KeyEffect::Escape);
        assert_eq!(ctrl.held_mask, 0);

        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(100.0));
        assert!(!ctrl.should_update_readout(f64::NAN));
        assert!(ctrl.should_update_readout(300.0));

        ctrl.set_palette(Palette::default());
        ctrl.mark_dirty();
        ctrl.pause();
        ctrl.advance_frame(0.1);
        ctrl.set_reduced_motion(true);
        assert!(ctrl.is_reduced_motion());
        ctrl.set_reduced_motion(false);
        ctrl.reset();
    }
    #[test]
    fn tunnel_preset_drives_its_own_game_through_the_shared_controls() {
        for attr in ["tunnel_runner_3d", "tunnel-runner-3d"] {
            assert_eq!(
                DraculaPreset::from_attr(attr),
                Some(DraculaPreset::TunnelRunner3d)
            );
        }
        assert!(DraculaPreset::TunnelRunner3d
            .aria_label()
            .contains("Plumbline"));

        let mut ctrl = DraculaController::new(DraculaPreset::TunnelRunner3d, false);
        assert_eq!(ctrl.scenario_label(), "Mode: AI Attract");
        assert!(ctrl.invariant_readout().starts_with("OK:"));
        assert!(ctrl.metric_readout().starts_with("FLYING"));
        let key = ctrl.handle_key("ArrowRight", "ArrowRight", true, false);
        assert_eq!(key.effect, KeyEffect::ModeChanged);
        let _ = ctrl.handle_key("ArrowUp", "ArrowUp", true, false);
        let _ = ctrl.handle_key(" ", "Space", true, false);
        ctrl.advance_frame(0.05);
        assert_eq!(ctrl.steps(), 3);
        assert_eq!(ctrl.game.steps, 0);
        let t = ctrl.tunnel.as_ref().expect("tunnel game");
        assert!(t.x > 0.0 && t.y > 0.0 && t.folded);
        assert!(ctrl.prepare_scene(1.5).lines_clip.len() > 100);
        ctrl.toggle_human_mode();
        assert_eq!(ctrl.scenario_label(), "Mode: AI Attract");
        ctrl.reset();
        assert_eq!(ctrl.steps(), 0);

        let boss = DraculaController::new(DraculaPreset::DraculaBoss3d, false);
        assert!(boss.tunnel.is_none());
        assert_eq!(boss.steps(), 0);
        assert!(boss.invariant_readout().starts_with("OK"));
        assert!(boss.metric_readout().starts_with("PLAY"));
    }

    #[test]
    fn touch_pad_selector_matches_prerender_attribute_and_handles_touch_keys() {
        assert_eq!(TOUCH_KEY_ATTR, "data-touch-key");
        assert_eq!(TOUCH_KEY_SELECTOR, "[data-touch-key]");
        let mut ctrl = DraculaController::new(DraculaPreset::DraculaBoss3d, false);
        for key in ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Space"] {
            let down = ctrl.handle_key(key, key, true, false);
            assert!(down.should_prevent_default);
            let _ = ctrl.handle_key(key, key, false, false);
        }
    }
}
