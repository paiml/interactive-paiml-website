//! Unified controller for `arcade-pack-01-web` managing game state, touch/key inputs, and apr-editor recovery.

use crate::common::{
    base64url_decode, base64url_encode, DragDirs, GamePreset, GameStatus, InputState, Key,
};
use crate::frogger::{project_and_recover, FroggerGame, FroggerParams};

pub const AUTO_RESET_SECS: f64 = 2.0;

#[derive(Clone, Debug)]
pub struct ArcadePack01Controller {
    pub preset: GamePreset,
    pub game: FroggerGame,
    pub ai_mode: bool,
    pub input: InputState,
    pub auto_reset_timer: f64,
    pub keyboard_captured: bool,
    pub spec_error: Option<String>,
    playing: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl ArcadePack01Controller {
    pub fn new(preset: GamePreset, reduced_motion: bool) -> Self {
        Self {
            preset,
            game: FroggerGame::new(preset.default_seed()),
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
        if !self.game.invariant_ok() {
            self.game.apply_params(FroggerParams::default());
        }
        self.game.reset(self.preset.default_seed());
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
        match FroggerParams::from_spec(raw) {
            Ok(params) => {
                self.spec_error = None;
                self.game.apply_params(params);
            }
            Err(err) => {
                self.spec_error = Some(err);
            }
        }
        self.dirty = true;
    }

    /// Project parameters and dynamical state back onto the verified manifold.
    pub fn fix_and_recover(&mut self) -> String {
        let mut params = self.game.params;
        project_and_recover(&mut params, &mut self.game);
        self.spec_error = None;
        self.auto_reset_timer = 0.0;
        self.dirty = true;
        params.to_spec()
    }

    pub fn spec_text(&self) -> String {
        self.game.params.to_spec()
    }

    pub fn encode_share_hash(spec: &str) -> String {
        format!("#p={}", base64url_encode(spec.as_bytes()))
    }

    pub fn decode_share_hash(hash: &str) -> Option<String> {
        let payload = hash
            .strip_prefix("#p=")
            .or_else(|| hash.strip_prefix("p="))?;
        let bytes = base64url_decode(payload)?;
        String::from_utf8(bytes).ok()
    }

    pub fn invariant_text(&self) -> String {
        if let Some(err) = &self.spec_error {
            format!("FALSIFIED: spec parse error ({err})")
        } else {
            self.game.invariant_text()
        }
    }

    pub fn handle_key_down(&mut self, dom_key: &str) -> bool {
        match dom_key {
            "Escape" => {
                self.release_capture();
                true
            }
            "p" | "P" => {
                self.toggle_play();
                true
            }
            "r" | "R" => {
                self.reset();
                true
            }
            "m" | "M" => {
                self.toggle_mode();
                true
            }
            _ => {
                let Some(k) = Key::from_dom_key(dom_key) else {
                    return false;
                };
                self.keyboard_captured = true;
                self.ai_mode = false;
                if self.game.status != GameStatus::Playing && k == Key::Action {
                    self.reset();
                    return true;
                }
                self.input.set_key(k, true);
                self.dirty = true;
                true
            }
        }
    }

    pub fn handle_key_up(&mut self, dom_key: &str) -> bool {
        if let Some(k) = Key::from_dom_key(dom_key) {
            self.input.set_key(k, false);
            return true;
        }
        false
    }

    pub fn release_capture(&mut self) {
        self.input.clear_all();
        self.keyboard_captured = false;
        self.dirty = true;
    }

    pub fn advance_frame(&mut self, dt: f64) {
        let dt = dt.clamp(0.0, 0.05);
        if self.game.status == GameStatus::Playing {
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
    fn controller_lifecycle_live_edit_share_hash_and_recovery_work() {
        let mut ctrl = ArcadePack01Controller::new(GamePreset::Frogger2d, false);
        assert!(ctrl.is_playing());
        assert!(ctrl.ai_mode);
        assert!(ctrl.invariant_text().starts_with("OK:"));

        let initial_spec = ctrl.spec_text();
        let hash = ArcadePack01Controller::encode_share_hash(&initial_spec);
        assert!(hash.starts_with("#p="));
        assert_eq!(
            ArcadePack01Controller::decode_share_hash(&hash).as_deref(),
            Some(initial_spec.as_str())
        );
        assert_eq!(ArcadePack01Controller::decode_share_hash("#other=1"), None);

        // Live-edit violation via spec text -> FALSIFIED -> fix_and_recover -> OK
        ctrl.apply_spec_str("lane_speed=2.20\nmin_safe_gap=0.40\nhop_cooldown=0.12\nlives=3");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));

        ctrl.apply_spec_str("not_a_kv");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));
        ctrl.apply_spec_str("lane_speed=2.20\nmin_safe_gap=0.40\nhop_cooldown=0.12\nlives=3");
        // Verify reset while invariant IS OK preserves valid params too
        let valid_custom = FroggerParams {
            lane_speed: 3.00,
            min_safe_gap: 2.50,
            hop_cooldown: 0.12,
            lives: 3,
        };
        ctrl.apply_spec_str(&valid_custom.to_spec());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        ctrl.reset();
        assert_eq!(ctrl.game.params, valid_custom);

        let fixed = ctrl.fix_and_recover();
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(fixed.contains("min_safe_gap="));

        // Frame stepping, drag, keys, auto-reset
        for _ in 0..20 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert!(ctrl.game.steps > 0);
        assert!(ctrl.should_render());
        ctrl.mark_rendered();
        assert!(!ctrl.should_render());

        ctrl.apply_drag_dirs(DragDirs {
            left: false,
            right: false,
            up: true,
            down: false,
        });
        assert!(!ctrl.ai_mode);
        assert!(ctrl.handle_key_down("ArrowUp"));
        assert!(ctrl.handle_key_up("ArrowUp"));
        assert!(!ctrl.handle_key_up("F1"));
        assert!(!ctrl.handle_key_down("F1"));
        assert!(ctrl.handle_key_down("p"));
        assert!(!ctrl.is_playing());
        assert!(ctrl.handle_key_down("p"));
        assert!(ctrl.handle_key_down("m"));
        assert_eq!(ctrl.scenario_label(), "Mode: AI (Switch)");
        ctrl.toggle_mode();
        assert_eq!(ctrl.scenario_label(), "Mode: Human (Switch)");
        assert!(ctrl.handle_key_down("r"));
        assert!(ctrl.handle_key_down("Escape"));
        assert!(!ctrl.keyboard_captured);

        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(20.0));

        // AI auto-reset after Victory & Space replay in Human mode
        ctrl.ai_mode = true;
        ctrl.game.status = GameStatus::Victory;
        for _ in 0..130 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.game.status, GameStatus::Playing);

        ctrl.ai_mode = false;
        ctrl.game.status = GameStatus::GameOver;
        ctrl.advance_frame(0.016);
        assert_eq!(ctrl.game.status, GameStatus::GameOver);
        assert!(ctrl.handle_key_down(" "));
        assert_eq!(ctrl.game.status, GameStatus::Playing);

        let paused = ArcadePack01Controller::new(GamePreset::Frogger2d, true);
        assert!(!paused.is_playing());
    }
}
