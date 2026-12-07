//! Unified controller for `arcade-pack-01-web` managing Frogger, Pac-Maze, Missile Command, touch/key inputs, and apr-editor recovery.

use crate::apr::PolicyMlp;
use crate::common::{
    base64url_decode, base64url_encode, DragDirs, GamePreset, GameStatus, InputState, Key,
};
use crate::frogger::{project_and_recover as fix_frogger, FroggerGame, FroggerParams};
use crate::missile_command::{
    project_and_recover as fix_missile, MissileCommandGame, MissileParams,
};
use crate::pac_maze::{
    default_ghost_policy, project_and_recover as fix_pac_maze, PacMazeGame, PacMazeParams,
};

pub const AUTO_RESET_SECS: f64 = 2.0;

#[derive(Clone, Debug)]
pub enum GameKind {
    Frogger(FroggerGame),
    PacMaze(Box<PacMazeGame>),
    MissileCommand(Box<MissileCommandGame>),
}

fn reset_pac_maze(g: &mut PacMazeGame, seed: u64) {
    if !g.invariant_ok() {
        g.apr_error = None;
        if !g.apr_verified {
            g.brain = default_ghost_policy();
        }
        g.apply_params(PacMazeParams::default());
    }
    g.reset(seed);
}

impl GameKind {
    pub fn new(preset: GamePreset) -> Self {
        let seed = preset.default_seed();
        match preset {
            GamePreset::Frogger2d => Self::Frogger(FroggerGame::new(seed)),
            GamePreset::PacMaze2d => Self::PacMaze(Box::new(PacMazeGame::new(seed))),
            GamePreset::MissileCommand2d => {
                Self::MissileCommand(Box::new(MissileCommandGame::new(seed)))
            }
        }
    }

    pub fn reset_to_valid(&mut self, preset: GamePreset) {
        let seed = preset.default_seed();
        match self {
            Self::Frogger(g) => {
                if !g.invariant_ok() {
                    g.apply_params(FroggerParams::default());
                }
                g.reset(seed);
            }
            Self::PacMaze(g) => reset_pac_maze(g, seed),
            Self::MissileCommand(g) => {
                if !g.invariant_ok() {
                    g.apply_params(MissileParams::default());
                }
                g.reset(seed);
            }
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::Frogger(g) => FroggerParams::from_spec(raw).map(|p| g.apply_params(p)),
            Self::PacMaze(g) => PacMazeParams::from_spec(raw).map(|p| g.apply_params(p)),
            Self::MissileCommand(g) => MissileParams::from_spec(raw).map(|p| g.apply_params(p)),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::Frogger(g) => {
                let mut p = g.params;
                fix_frogger(&mut p, g);
                p.to_spec()
            }
            Self::PacMaze(g) => {
                let mut p = g.params;
                fix_pac_maze(&mut p, g);
                p.to_spec()
            }
            Self::MissileCommand(g) => {
                let mut p = g.params;
                fix_missile(&mut p, g);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::Frogger(g) => g.params.to_spec(),
            Self::PacMaze(g) => g.params.to_spec(),
            Self::MissileCommand(g) => g.params.to_spec(),
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        match self {
            Self::Frogger(g) => g.step(dt, ai_mode, input),
            Self::PacMaze(g) => g.step(dt, ai_mode, input),
            Self::MissileCommand(g) => g.step(dt, ai_mode, input),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::Frogger(g) => g.steps,
            Self::PacMaze(g) => g.steps,
            Self::MissileCommand(g) => g.steps,
        }
    }

    pub fn status(&self) -> GameStatus {
        match self {
            Self::Frogger(g) => g.status,
            Self::PacMaze(g) => g.status,
            Self::MissileCommand(g) => g.status,
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::Frogger(g) => g.invariant_text(),
            Self::PacMaze(g) => g.invariant_text(),
            Self::MissileCommand(g) => g.invariant_text(),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        match self {
            Self::Frogger(g) => g.metric_text(ai_mode),
            Self::PacMaze(g) => g.metric_text(ai_mode),
            Self::MissileCommand(g) => g.metric_text(ai_mode),
        }
    }

    pub fn apply_apr_result(&mut self, res: Result<PolicyMlp, &'static str>) {
        if let Self::PacMaze(g) = self {
            g.apply_apr_policy(res);
        }
    }
}

#[derive(Clone, Debug)]
pub struct ArcadePack01Controller {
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

impl ArcadePack01Controller {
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

    pub fn apply_apr_bytes(&mut self, bytes: &[u8], expected_sha: &str) {
        let res = PolicyMlp::decode_apr(bytes, Some(expected_sha));
        self.game.apply_apr_result(res);
        self.dirty = true;
    }

    pub fn apply_apr_error(&mut self, msg: &'static str) {
        self.game.apply_apr_result(Err(msg));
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

        ctrl.apply_spec_str("lane_speed=2.20\nmin_safe_gap=0.40\nhop_cooldown=0.12\nlives=3");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));

        ctrl.apply_spec_str("not_a_kv");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));
        ctrl.apply_spec_str("lane_speed=2.20\nmin_safe_gap=0.40\nhop_cooldown=0.12\nlives=3");

        let valid_custom = FroggerParams {
            lane_speed: 3.00,
            min_safe_gap: 2.50,
            hop_cooldown: 0.12,
            lives: 3,
        };
        ctrl.apply_spec_str(&valid_custom.to_spec());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        ctrl.reset();
        assert_eq!(ctrl.spec_text(), valid_custom.to_spec());

        ctrl.apply_spec_str("lane_speed=2.20\nmin_safe_gap=0.40\nhop_cooldown=0.12\nlives=3");
        let fixed = ctrl.fix_and_recover();
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(fixed.contains("min_safe_gap="));

        for _ in 0..20 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert!(ctrl.steps() > 0);
        assert!(!ctrl.metric_text().is_empty());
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
        ctrl.apply_drag_dirs(DragDirs::default());
        ctrl.apply_apr_error("ignored for frogger");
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

        let paused = ArcadePack01Controller::new(GamePreset::Frogger2d, true);
        assert!(!paused.is_playing());
    }

    fn set_status_for_test(game: &mut GameKind, status: GameStatus) {
        match game {
            GameKind::Frogger(g) => g.status = status,
            GameKind::PacMaze(g) => g.status = status,
            GameKind::MissileCommand(g) => g.status = status,
        }
    }

    #[test]
    fn pac_maze_controller_apr_verification_edit_and_recovery_work() {
        let mut ctrl = ArcadePack01Controller::new(GamePreset::PacMaze2d, false);
        assert!(ctrl.spec_text().contains("policy_w0=3.20"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        ctrl.apply_apr_error("APR1 error: fetch failed");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        let policy = default_ghost_policy();
        let blob = policy.encode_apr();
        let sha = policy.file_sha256_hex();
        ctrl.apply_apr_bytes(&blob, &sha);
        assert!(ctrl.invariant_text().contains("apr1=ok"));
        ctrl.reset();
        assert!(ctrl.invariant_text().contains("apr1=ok"));

        ctrl.apply_spec_str(
            "policy_w0=99.00\npolicy_bias=0.25\nastar_weight=2.00\nghost_speed=4.20\nlives=3",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        ctrl.reset();
        assert!(ctrl.invariant_text().contains("apr1=ok"));
        ctrl.apply_spec_str(
            "policy_w0=99.00\npolicy_bias=0.25\nastar_weight=2.00\nghost_speed=4.20\nlives=3",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("policy_w0=6.00"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..20 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert!(ctrl.steps() == 20);
        assert!(ctrl.metric_text().contains("PELLETS"));
        set_status_for_test(&mut ctrl.game, GameStatus::Playing);
    }

    #[test]
    fn missile_command_controller_edit_fire_and_recovery_work() {
        let mut ctrl = ArcadePack01Controller::new(GamePreset::MissileCommand2d, false);
        assert!(ctrl.spec_text().contains("blast_radius=36.00"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str(
            "blast_radius=120.00\ninterceptor_speed=140.00\nenemy_speed=90.00\nwave_missiles=10",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("blast_radius=64.00"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str(
            "blast_radius=120.00\ninterceptor_speed=260.00\nenemy_speed=48.00\nwave_missiles=10",
        );
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..20 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 20);
        assert!(ctrl.metric_text().contains("CITIES"));
        assert!(ctrl.handle_key_down(" "));
        assert!(!ctrl.ai_mode);
        set_status_for_test(&mut ctrl.game, GameStatus::Playing);
    }
}
