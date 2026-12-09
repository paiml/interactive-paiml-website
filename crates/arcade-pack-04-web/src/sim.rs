//! Unified controller for `arcade-pack-04-web` managing Pinball Bumper Physics, Tron Lightcycles, touch/key inputs, and apr-editor recovery.

use crate::apr::PolicyMlp;
use crate::common::{
    base64url_decode, base64url_encode, DragDirs, GamePreset, GameStatus, InputState, Key,
};
use crate::pinball::{project_and_recover as fix_pinball, PinballGame, PinballParams};
use crate::tron_cycles::{project_and_recover as fix_tron, TronGame, TronParams};

pub const AUTO_RESET_SECS: f64 = 2.0;

#[derive(Clone, Debug)]
pub enum GameKind {
    Pinball(Box<PinballGame>),
    Tron(Box<TronGame>),
}

impl GameKind {
    pub fn new(preset: GamePreset) -> Self {
        let seed = preset.default_seed();
        match preset {
            GamePreset::Pinball2d => Self::Pinball(Box::new(PinballGame::new(seed))),
            GamePreset::TronCycles2d => Self::Tron(Box::new(TronGame::new(seed))),
        }
    }

    pub fn reset_to_valid(&mut self, preset: GamePreset) {
        let seed = preset.default_seed();
        if !self.invariant_ok() {
            self.apply_default_params();
        }
        match self {
            Self::Pinball(g) => g.reset(seed),
            Self::Tron(g) => g.reset(seed),
        }
    }

    fn apply_default_params(&mut self) {
        match self {
            Self::Pinball(g) => g.apply_params(PinballParams::default()),
            Self::Tron(g) => {
                let mut p = TronParams::default();
                fix_tron(&mut p, g);
            }
        }
    }

    fn invariant_ok(&self) -> bool {
        match self {
            Self::Pinball(g) => g.invariant_ok(),
            Self::Tron(g) => g.invariant_ok(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::Pinball(g) => PinballParams::from_spec(raw).map(|p| g.apply_params(p)),
            Self::Tron(g) => TronParams::from_spec(raw).map(|p| g.apply_params(p)),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::Pinball(g) => {
                let mut p = g.params;
                fix_pinball(&mut p, g);
                p.to_spec()
            }
            Self::Tron(g) => {
                let mut p = g.params;
                fix_tron(&mut p, g);
                p.to_spec()
            }
        }
    }

    pub fn apply_apr_result(&mut self, res: Result<PolicyMlp, &'static str>) {
        if let Self::Tron(g) = self {
            g.apply_apr_result(res);
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::Pinball(g) => g.params.to_spec(),
            Self::Tron(g) => g.params.to_spec(),
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        match self {
            Self::Pinball(g) => g.step(dt, ai_mode, input),
            Self::Tron(g) => g.step(dt, ai_mode, input),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::Pinball(g) => g.steps,
            Self::Tron(g) => g.steps,
        }
    }

    pub fn status(&self) -> GameStatus {
        match self {
            Self::Pinball(g) => g.status,
            Self::Tron(g) => g.status,
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::Pinball(g) => g.invariant_text(),
            Self::Tron(g) => g.invariant_text(),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        match self {
            Self::Pinball(g) => g.metric_text(ai_mode),
            Self::Tron(g) => g.metric_text(ai_mode),
        }
    }

    pub fn handle_canvas_tap(&mut self, arena_x: f64, arena_y: f64) -> bool {
        match self {
            Self::Pinball(g) => {
                if !(crate::pinball::TABLE_LEFT..=crate::pinball::TABLE_RIGHT).contains(&arena_x) {
                    return false;
                }
                if g.in_lane {
                    g.plunger_charge = 0.90;
                    return true;
                }
                if arena_x < 211.0 {
                    g.left_pulse = 0.14;
                } else {
                    g.right_pulse = 0.14;
                }
                let _ = arena_y;
                true
            }
            Self::Tron(g) => g.handle_tap(arena_x, arena_y),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ArcadePack04Controller {
    pub preset: GamePreset,
    pub game: GameKind,
    pub ai_mode: bool,
    pub input: InputState,
    pub auto_reset_timer: f64,
    pub keyboard_captured: bool,
    pub spec_error: Option<String>,
    playing: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl ArcadePack04Controller {
    pub fn new(preset: GamePreset, reduced_motion: bool) -> Self {
        Self {
            preset,
            game: GameKind::new(preset),
            ai_mode: true,
            input: InputState::default(),
            auto_reset_timer: 0.0,
            keyboard_captured: false,
            spec_error: None,
            playing: !reduced_motion,
            dirty: true,
            last_readout_ms: -1000.0,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        self.dirty = true;
    }

    pub fn reset(&mut self) {
        self.game.reset_to_valid(self.preset);
        self.spec_error = None;
        self.auto_reset_timer = 0.0;
        self.dirty = true;
    }

    pub fn toggle_mode(&mut self) {
        self.ai_mode = !self.ai_mode;
        self.input.clear_all();
        self.dirty = true;
    }

    pub fn scenario_label(&self) -> &'static str {
        if self.ai_mode {
            "Mode: AI (Switch)"
        } else {
            "Mode: Human (Switch)"
        }
    }

    pub fn apply_drag_dirs(&mut self, next: DragDirs) {
        if next != DragDirs::default() {
            self.ai_mode = false;
            self.keyboard_captured = true;
        }
        self.input.set_drag_dirs(next);
        self.dirty = true;
    }

    /// Apply client-edited `key=value` spec from `<textarea data-apr-spec>`.
    pub fn apply_spec_str(&mut self, raw: &str) {
        match self.game.apply_spec_str(raw) {
            Ok(()) => self.spec_error = None,
            Err(err) => self.spec_error = Some(err),
        }
        self.dirty = true;
    }

    /// Project parameters and dynamical state back onto the verified manifold.
    pub fn fix_and_recover(&mut self) -> String {
        let fixed = self.game.fix_and_recover();
        self.spec_error = None;
        self.auto_reset_timer = 0.0;
        self.dirty = true;
        fixed
    }

    /// Decode and apply a fetched `APR1` binary blob verified against `expected_sha`.
    pub fn apply_apr_bytes(&mut self, bytes: &[u8], expected_sha: &str) {
        let res = PolicyMlp::decode_apr(bytes, Some(expected_sha));
        self.game.apply_apr_result(res);
        self.dirty = true;
    }

    /// Record an `APR1` network/fetch error on the active game.
    pub fn apply_apr_error(&mut self, err: &'static str) {
        self.game.apply_apr_result(Err(err));
        self.dirty = true;
    }

    pub fn spec_text(&self) -> String {
        self.game.spec_text()
    }

    pub fn encode_share_hash(spec: &str) -> String {
        format!("#p={}", base64url_encode(spec.as_bytes()))
    }

    pub fn decode_share_hash(hash: &str) -> Option<String> {
        let payload = hash
            .strip_prefix("#p=")
            .or_else(|| hash.strip_prefix("p="))?;
        let bytes = base64url_decode(payload)?;
        if bytes.len() > crate::common::MAX_SPEC_BYTES {
            return None;
        }
        String::from_utf8(bytes).ok()
    }

    pub fn invariant_text(&self) -> String {
        if let Some(err) = &self.spec_error {
            format!("FALSIFIED: spec parse error ({err})")
        } else {
            self.game.invariant_text()
        }
    }

    pub fn metric_text(&self) -> String {
        self.game.metric_text(self.ai_mode)
    }

    pub fn steps(&self) -> u64 {
        self.game.steps()
    }

    pub fn handle_key_down(&mut self, dom_key: &str) -> bool {
        match dom_key {
            "Escape" => self.release_capture(),
            "p" | "P" => self.toggle_play(),
            "r" | "R" => self.reset(),
            "m" | "M" => self.toggle_mode(),
            _ => return self.handle_direction_or_action(dom_key),
        }
        true
    }

    fn handle_direction_or_action(&mut self, dom_key: &str) -> bool {
        let Some(k) = Key::from_dom_key(dom_key) else {
            return false;
        };
        self.keyboard_captured = true;
        self.ai_mode = false;
        if self.game.status() != GameStatus::Playing && k == Key::Action {
            self.reset();
            return true;
        }
        self.input.set_key(k, true);
        self.dirty = true;
        true
    }

    pub fn handle_key_up(&mut self, dom_key: &str) -> bool {
        if let Some(k) = Key::from_dom_key(dom_key) {
            self.input.set_key(k, false);
            return true;
        }
        false
    }

    pub fn handle_canvas_tap(&mut self, arena_x: f64, arena_y: f64) -> bool {
        if self.game.handle_canvas_tap(arena_x, arena_y) {
            self.ai_mode = false;
            self.keyboard_captured = true;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn release_capture(&mut self) {
        self.input.clear_all();
        self.keyboard_captured = false;
        self.dirty = true;
    }

    pub fn advance_frame(&mut self, dt: f64) {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.05)
        } else {
            0.0
        };
        if self.game.status() == GameStatus::Playing {
            self.game.step(dt, self.ai_mode, self.input);
            self.input.consume_edges();
            self.auto_reset_timer = 0.0;
        } else if self.ai_mode {
            self.auto_reset_timer += dt;
            if self.auto_reset_timer >= AUTO_RESET_SECS {
                self.reset();
            }
        }
        self.dirty = true;
    }

    pub fn should_render(&self) -> bool {
        self.dirty
    }

    pub fn mark_rendered(&mut self) {
        self.dirty = false;
    }

    pub fn should_update_readout(&mut self, now_ms: f64) -> bool {
        if now_ms - self.last_readout_ms >= 90.0 {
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
    fn pinball_controller_lifecycle_edit_hash_and_recovery_work() {
        let mut ctrl = ArcadePack04Controller::new(GamePreset::Pinball2d, false);
        assert!(ctrl.is_playing());
        assert!(ctrl.ai_mode);
        assert!(ctrl.invariant_text().starts_with("OK: e=0.90"));

        let initial_spec = ctrl.spec_text();
        let hash = ArcadePack04Controller::encode_share_hash(&initial_spec);
        assert!(hash.starts_with("#p="));
        assert_eq!(
            ArcadePack04Controller::decode_share_hash(&hash).as_deref(),
            Some(initial_spec.as_str())
        );
        assert_eq!(ArcadePack04Controller::decode_share_hash("#other=1"), None);
        let huge_payload = "x".repeat(crate::common::MAX_SPEC_BYTES + 1);
        let huge_hash = ArcadePack04Controller::encode_share_hash(&huge_payload);
        assert_eq!(ArcadePack04Controller::decode_share_hash(&huge_hash), None);

        ctrl.apply_spec_str(
            "restitution=1.25\ngravity=420.00\nbumper_radius=18.00\nmax_ball_speed=520.00\nflipper_omega=16.00",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));

        ctrl.apply_spec_str("not_a_kv");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str(
            "restitution=1.25\ngravity=420.00\nbumper_radius=18.00\nmax_ball_speed=520.00\nflipper_omega=16.00",
        );
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("restitution=1.00"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..45 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 45);
        assert!(ctrl.metric_text().contains("MODE AI"));
    }

    #[test]
    fn pinball_controller_keys_drag_tap_pause_and_auto_reset_work() {
        let mut ctrl = ArcadePack04Controller::new(GamePreset::Pinball2d, true);
        assert!(!ctrl.is_playing());
        assert!(ctrl.should_render());
        ctrl.mark_rendered();
        assert!(!ctrl.should_render());
        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(10.0));

        assert!(ctrl.handle_key_down("p"));
        assert!(ctrl.is_playing());
        assert!(ctrl.scenario_label().contains("AI"));
        assert!(ctrl.handle_key_down("m"));
        assert!(ctrl.scenario_label().contains("Human"));
        assert!(ctrl.handle_key_down("ArrowLeft"));
        assert!(ctrl.handle_key_up("ArrowLeft"));
        assert!(!ctrl.handle_key_down("Tab"));
        assert!(!ctrl.handle_key_up("Tab"));
        assert!(ctrl.handle_key_down("r"));
        assert!(ctrl.handle_key_down("Escape"));
        assert!(!ctrl.keyboard_captured);

        ctrl.apply_drag_dirs(DragDirs::default());
        ctrl.apply_drag_dirs(DragDirs {
            left: true,
            ..DragDirs::default()
        });
        assert!(!ctrl.ai_mode);
        assert!(!ctrl.handle_canvas_tap(520.0, 200.0));
        assert!(ctrl.handle_canvas_tap(100.0, 200.0));
        ctrl.advance_frame(f64::NAN);

        if let GameKind::Pinball(ref mut g) = ctrl.game {
            g.in_lane = false;
        }
        assert!(ctrl.handle_canvas_tap(100.0, 200.0));
        assert!(ctrl.handle_canvas_tap(300.0, 200.0));
        if let GameKind::Pinball(ref mut g) = ctrl.game {
            g.status = GameStatus::GameOver;
        }
        ctrl.ai_mode = false;
        ctrl.advance_frame(0.05);
        assert!(ctrl.handle_key_down(" "));
        if let GameKind::Pinball(ref mut g) = ctrl.game {
            g.status = GameStatus::GameOver;
        }
        ctrl.ai_mode = true;
        for _ in 0..50 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.game.status(), GameStatus::Playing);
    }

    #[test]
    fn tron_controller_lifecycle_apr_edit_and_recovery_work() {
        let mut ctrl = ArcadePack04Controller::new(GamePreset::TronCycles2d, false);
        assert!(ctrl.invariant_text().starts_with("OK: trail_excl=1"));
        let brain = crate::tron_cycles::default_tron_policy();
        let blob = brain.encode_apr();
        let sha = brain.file_sha256_hex();
        ctrl.apply_apr_bytes(&blob, &sha);
        assert!(ctrl.invariant_text().contains("APR1=OK"));

        ctrl.apply_apr_error("APR1 HTTP error");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: APR1 HTTP error"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str(
            "grid_speed=11.00\nlookahead_depth=6.00\nmlp_w0=12.00\ntrail_check=0.00",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("trail_check=1.00"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        assert!(ctrl.handle_canvas_tap(400.0, 200.0));
        assert!(!ctrl.ai_mode);
        for _ in 0..10 {
            ctrl.advance_frame(0.05);
        }
        assert!(ctrl.steps() > 0);
        assert!(ctrl.metric_text().contains("Mode:Human"));
        let _ = ctrl.spec_text();
    }
}
