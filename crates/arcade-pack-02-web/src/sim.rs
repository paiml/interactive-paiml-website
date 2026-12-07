//! Unified controller for `arcade-pack-02-web` managing Centipede Arcade, Flappy Physics, Galaga Formation, touch/key inputs, and apr-editor recovery.

use crate::centipede::{project_and_recover as fix_centipede, CentipedeGame, CentipedeParams};
use crate::common::{
    base64url_decode, base64url_encode, DragDirs, GamePreset, GameStatus, InputState, Key,
};
use crate::flappy::{project_and_recover as fix_flappy, FlappyGame, FlappyParams};
use crate::galaga::{project_and_recover as fix_galaga, GalagaGame, GalagaParams};

pub const AUTO_RESET_SECS: f64 = 2.0;

#[derive(Clone, Debug)]
pub enum GameKind {
    Centipede(Box<CentipedeGame>),
    Flappy(Box<FlappyGame>),
    Galaga(Box<GalagaGame>),
}

impl GameKind {
    pub fn new(preset: GamePreset) -> Self {
        let seed = preset.default_seed();
        match preset {
            GamePreset::Centipede2d => Self::Centipede(Box::new(CentipedeGame::new(seed))),
            GamePreset::FlappyPhysics2d => Self::Flappy(Box::new(FlappyGame::new(seed))),
            GamePreset::Galaga2d => Self::Galaga(Box::new(GalagaGame::new(seed))),
        }
    }

    pub fn reset_to_valid(&mut self, preset: GamePreset) {
        let seed = preset.default_seed();
        if !self.invariant_ok() {
            self.apply_default_params();
        }
        match self {
            Self::Centipede(g) => g.reset(seed),
            Self::Flappy(g) => g.reset(seed),
            Self::Galaga(g) => g.reset(seed),
        }
    }

    fn apply_default_params(&mut self) {
        match self {
            Self::Centipede(g) => g.apply_params(CentipedeParams::default()),
            Self::Flappy(g) => g.apply_params(FlappyParams::default()),
            Self::Galaga(g) => g.apply_params(GalagaParams::default()),
        }
    }

    fn invariant_ok(&self) -> bool {
        match self {
            Self::Centipede(g) => g.invariant_ok(),
            Self::Flappy(g) => g.invariant_ok(),
            Self::Galaga(g) => g.invariant_ok(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::Centipede(g) => CentipedeParams::from_spec(raw).map(|p| g.apply_params(p)),
            Self::Flappy(g) => FlappyParams::from_spec(raw).map(|p| g.apply_params(p)),
            Self::Galaga(g) => GalagaParams::from_spec(raw).map(|p| g.apply_params(p)),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::Centipede(g) => {
                let mut p = g.params;
                fix_centipede(&mut p, g);
                p.to_spec()
            }
            Self::Flappy(g) => {
                let mut p = g.params;
                fix_flappy(&mut p, g);
                p.to_spec()
            }
            Self::Galaga(g) => {
                let mut p = g.params;
                fix_galaga(&mut p, g);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::Centipede(g) => g.params.to_spec(),
            Self::Flappy(g) => g.params.to_spec(),
            Self::Galaga(g) => g.params.to_spec(),
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        match self {
            Self::Centipede(g) => g.step(dt, ai_mode, input),
            Self::Flappy(g) => g.step(dt, ai_mode, input),
            Self::Galaga(g) => g.step(dt, ai_mode, input),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::Centipede(g) => g.steps,
            Self::Flappy(g) => g.steps,
            Self::Galaga(g) => g.steps,
        }
    }

    pub fn status(&self) -> GameStatus {
        match self {
            Self::Centipede(g) => g.status,
            Self::Flappy(g) => g.status,
            Self::Galaga(g) => g.status,
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::Centipede(g) => g.invariant_text(),
            Self::Flappy(g) => g.invariant_text(),
            Self::Galaga(g) => g.invariant_text(),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        match self {
            Self::Centipede(g) => g.metric_text(ai_mode),
            Self::Flappy(g) => g.metric_text(ai_mode),
            Self::Galaga(g) => g.metric_text(ai_mode),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ArcadePack02Controller {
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

impl ArcadePack02Controller {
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
        let active = next != DragDirs::default();
        self.ai_mode &= !active;
        self.keyboard_captured |= active;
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

    pub fn release_capture(&mut self) {
        self.input.clear_all();
        self.keyboard_captured = false;
        self.dirty = true;
    }

    pub fn advance_frame(&mut self, dt: f64) {
        let dt = dt.clamp(0.0, 0.05);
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
    fn centipede_controller_lifecycle_edit_hash_and_recovery_work() {
        let mut ctrl = ArcadePack02Controller::new(GamePreset::Centipede2d, false);
        assert!(ctrl.is_playing());
        assert!(ctrl.ai_mode);
        assert!(ctrl.invariant_text().starts_with("OK: chains="));

        let initial_spec = ctrl.spec_text();
        let hash = ArcadePack02Controller::encode_share_hash(&initial_spec);
        assert!(hash.starts_with("#p="));
        assert_eq!(
            ArcadePack02Controller::decode_share_hash(&hash).as_deref(),
            Some(initial_spec.as_str())
        );
        assert_eq!(ArcadePack02Controller::decode_share_hash("#other=1"), None);
        let huge_payload = "x".repeat(crate::common::MAX_SPEC_BYTES + 1);
        let huge_hash = ArcadePack02Controller::encode_share_hash(&huge_payload);
        assert_eq!(ArcadePack02Controller::decode_share_hash(&huge_hash), None);

        ctrl.apply_spec_str(
            "centipede_speed=32.00\nlink_stride=3\nmushroom_count=24\nbolt_speed=22.00\nlives=3",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));

        ctrl.apply_spec_str("not_a_kv");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str(
            "centipede_speed=32.00\nlink_stride=3\nmushroom_count=24\nbolt_speed=22.00\nlives=3",
        );
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("link_stride=1"));
        assert!(fixed.contains("centipede_speed=16.00"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..25 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert!(ctrl.steps() == 25);
        assert!(ctrl.metric_text().contains("WAVE"));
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

        ctrl.ai_mode = true;
        set_status_for_test(&mut ctrl.game, GameStatus::Victory);
        for _ in 0..130 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.game.status(), GameStatus::Playing);

        ctrl.ai_mode = false;
        set_status_for_test(&mut ctrl.game, GameStatus::GameOver);
        ctrl.advance_frame(0.016);
        assert_eq!(ctrl.game.status(), GameStatus::GameOver);
        assert!(ctrl.handle_key_down(" "));
        assert_eq!(ctrl.game.status(), GameStatus::Playing);

        let paused = ArcadePack02Controller::new(GamePreset::Centipede2d, true);
        assert!(!paused.is_playing());
    }

    #[test]
    fn flappy_controller_live_edit_and_recovery_work() {
        let mut ctrl = ArcadePack02Controller::new(GamePreset::FlappyPhysics2d, false);
        assert!(ctrl.invariant_text().starts_with("OK: gap=112.00"));
        assert!(ctrl.spec_text().contains("gravity=980.00"));

        ctrl.apply_spec_str(
            "gravity=-980.00\nflap_impulse=340.00\npipe_gap=16.00\npipe_speed=155.00\nlives=3",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str(
            "gravity=-980.00\nflap_impulse=500.00\npipe_gap=16.00\npipe_speed=155.00\nlives=3",
        );
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("gravity=980.00"));
        assert!(fixed.contains("pipe_gap=64.00"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..40 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 40);
        assert!(ctrl.metric_text().contains("SCORE"));

        set_status_for_test(&mut ctrl.game, GameStatus::GameOver);
        assert_eq!(ctrl.game.status(), GameStatus::GameOver);
    }

    #[test]
    fn galaga_controller_live_edit_and_recovery_work() {
        let mut ctrl = ArcadePack02Controller::new(GamePreset::Galaga2d, false);
        assert!(ctrl.invariant_text().starts_with("OK: dive_y<="));
        assert!(ctrl.spec_text().contains("dive_max_y=286.00"));

        ctrl.apply_spec_str(
            "dive_speed=135.00\ndive_span=240.00\ndive_max_y=390.00\nshot_cap=12\nlives=3",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str(
            "dive_speed=135.00\ndive_span=240.00\ndive_max_y=390.00\nshot_cap=12\nlives=3",
        );
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("dive_max_y=316.00"));
        assert!(fixed.contains("shot_cap=4"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..45 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 45);
        assert!(ctrl.metric_text().contains("SHOTS"));

        set_status_for_test(&mut ctrl.game, GameStatus::Victory);
        assert_eq!(ctrl.game.status(), GameStatus::Victory);
    }

    fn set_status_for_test(game: &mut GameKind, status: GameStatus) {
        match game {
            GameKind::Centipede(g) => g.status = status,
            GameKind::Flappy(g) => g.status = status,
            GameKind::Galaga(g) => g.status = status,
        }
    }
}
