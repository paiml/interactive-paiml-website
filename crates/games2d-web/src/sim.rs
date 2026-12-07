//! Unified arcade game controller: attract AI mode, 2s auto-reset, human takeover, telemetry.

use crate::asteroids::AsteroidsGame;
use crate::breakout::BreakoutGame;
use crate::common::{DragDirs, GamePreset, GameStatus, InputState, Key};
use crate::lunar_lander::LunarLanderGame;
use crate::pong::PongGame;
use crate::snake::SnakeGame;
use crate::space_invaders::SpaceInvadersGame;
use crate::tetris::TetrisGame;

pub const AUTO_RESET_SECS: f64 = 2.0;

#[derive(Clone, Debug)]
pub enum GameKind {
    Pong(PongGame),
    Breakout(BreakoutGame),
    LunarLander(LunarLanderGame),
    Asteroids(AsteroidsGame),
    SpaceInvaders(SpaceInvadersGame),
    Snake(SnakeGame),
    Tetris(TetrisGame),
}

impl GameKind {
    pub fn new(preset: GamePreset) -> Self {
        let seed = preset.default_seed();
        match preset {
            GamePreset::Pong => Self::Pong(PongGame::new(seed)),
            GamePreset::Breakout => Self::Breakout(BreakoutGame::new(seed)),
            GamePreset::LunarLander => Self::LunarLander(LunarLanderGame::new(seed)),
            GamePreset::Asteroids => Self::Asteroids(AsteroidsGame::new(seed)),
            GamePreset::SpaceInvaders => Self::SpaceInvaders(SpaceInvadersGame::new(seed)),
            GamePreset::Snake => Self::Snake(SnakeGame::new(seed)),
            GamePreset::Tetris => Self::Tetris(TetrisGame::new(seed)),
        }
    }

    pub fn preset(&self) -> GamePreset {
        match self {
            Self::Pong(_) => GamePreset::Pong,
            Self::Breakout(_) => GamePreset::Breakout,
            Self::LunarLander(_) => GamePreset::LunarLander,
            Self::Asteroids(_) => GamePreset::Asteroids,
            Self::SpaceInvaders(_) => GamePreset::SpaceInvaders,
            Self::Snake(_) => GamePreset::Snake,
            Self::Tetris(_) => GamePreset::Tetris,
        }
    }

    pub fn reset(&mut self) {
        let seed = self.preset().default_seed();
        match self {
            Self::Pong(g) => g.reset(seed),
            Self::Breakout(g) => g.reset(seed),
            Self::LunarLander(g) => g.reset(seed),
            Self::Asteroids(g) => g.reset(seed),
            Self::SpaceInvaders(g) => g.reset(seed),
            Self::Snake(g) => g.reset(seed),
            Self::Tetris(g) => g.reset(seed),
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        match self {
            Self::Pong(g) => g.step(dt, ai_mode, input),
            Self::Breakout(g) => g.step(dt, ai_mode, input),
            Self::LunarLander(g) => g.step(dt, ai_mode, input),
            Self::Asteroids(g) => g.step(dt, ai_mode, input),
            Self::SpaceInvaders(g) => g.step(dt, ai_mode, input),
            Self::Snake(g) => g.step(dt, ai_mode, input),
            Self::Tetris(g) => g.step(dt, ai_mode, input),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::Pong(g) => g.steps,
            Self::Breakout(g) => g.steps,
            Self::LunarLander(g) => g.steps,
            Self::Asteroids(g) => g.steps,
            Self::SpaceInvaders(g) => g.steps,
            Self::Snake(g) => g.steps,
            Self::Tetris(g) => g.steps,
        }
    }

    pub fn status(&self) -> GameStatus {
        match self {
            Self::Pong(g) => g.status,
            Self::Breakout(g) => g.status,
            Self::LunarLander(g) => g.status,
            Self::Asteroids(g) => g.status,
            Self::SpaceInvaders(g) => g.status,
            Self::Snake(g) => g.status,
            Self::Tetris(g) => g.status,
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::Pong(g) => g.invariant_text(),
            Self::Breakout(g) => g.invariant_text(),
            Self::LunarLander(g) => g.invariant_text(),
            Self::Asteroids(g) => g.invariant_text(),
            Self::SpaceInvaders(g) => g.invariant_text(),
            Self::Snake(g) => g.invariant_text(),
            Self::Tetris(g) => g.invariant_text(),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        match self {
            Self::Pong(g) => g.metric_text(ai_mode),
            Self::Breakout(g) => g.metric_text(ai_mode),
            Self::LunarLander(g) => g.metric_text(ai_mode),
            Self::Asteroids(g) => g.metric_text(ai_mode),
            Self::SpaceInvaders(g) => g.metric_text(ai_mode),
            Self::Snake(g) => g.metric_text(ai_mode),
            Self::Tetris(g) => g.metric_text(ai_mode),
        }
    }
}

#[derive(Clone, Debug)]
pub struct GamesController {
    pub game: GameKind,
    pub ai_mode: bool,
    pub input: InputState,
    pub auto_reset_timer: f64,
    pub keyboard_captured: bool,
    playing: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl GamesController {
    pub fn new(preset: GamePreset, reduced_motion: bool) -> Self {
        Self {
            game: GameKind::new(preset),
            ai_mode: true,
            input: InputState::default(),
            auto_reset_timer: 0.0,
            keyboard_captured: false,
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
        self.game.reset();
        self.auto_reset_timer = 0.0;
        self.dirty = true;
    }

    pub fn toggle_mode(&mut self) {
        self.ai_mode = !self.ai_mode;
        if !self.ai_mode {
            if let GameKind::Snake(ref mut s) = self.game {
                s.arm_human_grace();
            }
        }
        self.input.clear_all();
        self.dirty = true;
    }

    /// Apply directional flags from canvas touch drag without clearing held touch/keyboard keys.
    pub fn apply_drag_dirs(&mut self, next: DragDirs) {
        if next != DragDirs::default() {
            self.ai_mode = false;
            self.keyboard_captured = true;
        }
        self.input.set_drag_dirs(next);
        self.dirty = true;
    }

    pub fn scenario_label(&self) -> &'static str {
        if self.ai_mode {
            "Mode: AI (Switch)"
        } else {
            "Mode: Human (Switch)"
        }
    }

    /// Handle a scoped keydown on `[data-sim-root]`. Returns `true` if handled.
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
                if self.game.status() != GameStatus::Playing && k == Key::Action {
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
    fn controller_supports_all_7_presets_attract_auto_reset_and_human_controls() {
        let presets = [
            GamePreset::Pong,
            GamePreset::Breakout,
            GamePreset::LunarLander,
            GamePreset::Asteroids,
            GamePreset::SpaceInvaders,
            GamePreset::Snake,
            GamePreset::Tetris,
        ];
        for preset in presets {
            let mut ctrl = GamesController::new(preset, false);
            assert!(ctrl.is_playing());
            assert!(ctrl.ai_mode);
            assert_eq!(ctrl.game.preset(), preset);
            for _ in 0..20 {
                ctrl.advance_frame(1.0 / 60.0);
            }
            assert!(ctrl.game.steps() > 0);
            assert!(ctrl.should_render());
            ctrl.mark_rendered();
            assert!(!ctrl.should_render());
            let inv = ctrl.game.invariant_text();
            let met = ctrl.game.metric_text(ctrl.ai_mode);
            assert!(inv.is_ascii() && !inv.to_ascii_lowercase().contains("proven"));
            assert!(met.is_ascii() && !met.to_ascii_lowercase().contains("proven"));

            // Human takeover and key release lifecycle
            assert!(ctrl.handle_key_down("ArrowLeft"));
            assert!(!ctrl.ai_mode);
            assert!(ctrl.keyboard_captured);
            assert!(ctrl.handle_key_up("ArrowLeft"));
            assert!(!ctrl.handle_key_up("F1"));
            assert!(!ctrl.handle_key_down("F1"));
            assert!(ctrl.handle_key_down("Escape"));
            assert!(!ctrl.keyboard_captured);
            ctrl.toggle_mode();
            assert!(ctrl.ai_mode);
            assert_eq!(ctrl.scenario_label(), "Mode: AI (Switch)");
            ctrl.toggle_mode();
            assert_eq!(ctrl.scenario_label(), "Mode: Human (Switch)");
            ctrl.toggle_play();
            assert!(!ctrl.is_playing());
            assert!(ctrl.handle_key_down("p"));
            assert!(ctrl.is_playing());
            assert!(ctrl.handle_key_down("m"));
            assert!(ctrl.handle_key_down("r"));
            assert!(!format!("{:?}", ctrl.clone()).is_empty());
            ctrl.reset();
        }
    }

    #[test]
    fn reduced_motion_boots_paused_and_ai_auto_resets_after_two_seconds() {
        let mut paused = GamesController::new(GamePreset::Pong, true);
        assert!(!paused.is_playing());
        assert!(paused.should_update_readout(0.0));
        assert!(!paused.should_update_readout(20.0));

        let mut ctrl = GamesController::new(GamePreset::Pong, false);
        let mut p_vic = crate::pong::PongGame::new(8001);
        p_vic.status = GameStatus::Victory;
        ctrl.game = GameKind::Pong(p_vic);
        for _ in 0..130 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.game.status(), GameStatus::Playing);

        // Space replays in human mode on GameOver; advancing frame before Space does not auto-reset
        ctrl.ai_mode = false;
        let mut p_over = crate::pong::PongGame::new(8001);
        p_over.status = GameStatus::GameOver;
        ctrl.game = GameKind::Pong(p_over);
        ctrl.advance_frame(0.016);
        assert_eq!(ctrl.game.status(), GameStatus::GameOver);
        assert!(ctrl.handle_key_down(" "));
        assert_eq!(ctrl.game.status(), GameStatus::Playing);

        assert!(ctrl.handle_key_down("Space"));
        assert!(ctrl.handle_key_down("ArrowLeft"));
        assert!(ctrl.input.is_held(Key::Action));
        ctrl.apply_drag_dirs(DragDirs {
            left: true,
            right: false,
            up: true,
            down: false,
        });
        assert!(ctrl.input.is_held(Key::Left));
        assert!(ctrl.input.is_held(Key::Up));
        assert!(ctrl.input.is_held(Key::Action));
        ctrl.apply_drag_dirs(DragDirs::default());
        assert!(ctrl.input.is_held(Key::Left));
        assert!(!ctrl.input.is_held(Key::Up));
        assert!(ctrl.input.is_held(Key::Action));
        assert!(ctrl.handle_key_up("ArrowLeft"));
        assert!(!ctrl.input.is_held(Key::Left));
        assert!(ctrl.handle_key_up("Space"));
        assert!(!ctrl.input.is_held(Key::Action));
    }
}
