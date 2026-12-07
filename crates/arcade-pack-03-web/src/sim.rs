//! Unified controller for `arcade-pack-03-web` managing 2048 Merge Grid, Minesweeper Logic, Tower Defense Pathing, touch/key inputs, and apr-editor recovery.

use crate::common::{
    base64url_decode, base64url_encode, DragDirs, GamePreset, GameStatus, InputState, Key,
};
use crate::grid_2048::{project_and_recover as fix_grid_2048, Grid2048Game, Grid2048Params};
use crate::minesweeper::{
    project_and_recover as fix_minesweeper, MinesweeperGame, MinesweeperParams,
};
use crate::tower_defense::{
    project_and_recover as fix_tower_defense, TowerDefenseGame, TowerDefenseParams,
};

pub const AUTO_RESET_SECS: f64 = 2.0;

#[derive(Clone, Debug)]
pub enum GameKind {
    Grid2048(Box<Grid2048Game>),
    Minesweeper(Box<MinesweeperGame>),
    TowerDefense(Box<TowerDefenseGame>),
}

impl GameKind {
    pub fn new(preset: GamePreset) -> Self {
        let seed = preset.default_seed();
        match preset {
            GamePreset::Grid2048 => Self::Grid2048(Box::new(Grid2048Game::new(seed))),
            GamePreset::Minesweeper2d => Self::Minesweeper(Box::new(MinesweeperGame::new(seed))),
            GamePreset::TowerDefense2d => Self::TowerDefense(Box::new(TowerDefenseGame::new(seed))),
        }
    }

    pub fn reset_to_valid(&mut self, preset: GamePreset) {
        let seed = preset.default_seed();
        if !self.invariant_ok() {
            self.apply_default_params();
        }
        match self {
            Self::Grid2048(g) => g.reset(seed),
            Self::Minesweeper(g) => g.reset(seed),
            Self::TowerDefense(g) => g.reset(seed),
        }
    }

    fn apply_default_params(&mut self) {
        match self {
            Self::Grid2048(g) => g.apply_params(Grid2048Params::default()),
            Self::Minesweeper(g) => g.apply_params(MinesweeperParams::default()),
            Self::TowerDefense(g) => g.apply_params(TowerDefenseParams::default()),
        }
    }

    fn invariant_ok(&self) -> bool {
        match self {
            Self::Grid2048(g) => g.invariant_ok(),
            Self::Minesweeper(g) => g.invariant_ok(),
            Self::TowerDefense(g) => g.invariant_ok(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::Grid2048(g) => Grid2048Params::from_spec(raw).map(|p| g.apply_params(p)),
            Self::Minesweeper(g) => MinesweeperParams::from_spec(raw).map(|p| g.apply_params(p)),
            Self::TowerDefense(g) => TowerDefenseParams::from_spec(raw).map(|p| g.apply_params(p)),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::Grid2048(g) => {
                let mut p = g.params;
                fix_grid_2048(&mut p, g);
                p.to_spec()
            }
            Self::Minesweeper(g) => {
                let mut p = g.params;
                fix_minesweeper(&mut p, g);
                p.to_spec()
            }
            Self::TowerDefense(g) => {
                let mut p = g.params;
                fix_tower_defense(&mut p, g);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::Grid2048(g) => g.params.to_spec(),
            Self::Minesweeper(g) => g.params.to_spec(),
            Self::TowerDefense(g) => g.params.to_spec(),
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        match self {
            Self::Grid2048(g) => g.step(dt, ai_mode, input),
            Self::Minesweeper(g) => g.step(dt, ai_mode, input),
            Self::TowerDefense(g) => g.step(dt, ai_mode, input),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::Grid2048(g) => g.steps,
            Self::Minesweeper(g) => g.steps,
            Self::TowerDefense(g) => g.steps,
        }
    }

    pub fn status(&self) -> GameStatus {
        match self {
            Self::Grid2048(g) => g.status,
            Self::Minesweeper(g) => g.status,
            Self::TowerDefense(g) => g.status,
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::Grid2048(g) => g.invariant_text(),
            Self::Minesweeper(g) => g.invariant_text(),
            Self::TowerDefense(g) => g.invariant_text(),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        match self {
            Self::Grid2048(g) => g.metric_text(ai_mode),
            Self::Minesweeper(g) => g.metric_text(ai_mode),
            Self::TowerDefense(g) => g.metric_text(ai_mode),
        }
    }

    pub fn handle_canvas_tap(&mut self, arena_x: f64, arena_y: f64) -> bool {
        match self {
            Self::Grid2048(_) => false,
            Self::Minesweeper(g) => g.handle_canvas_tap(arena_x, arena_y),
            Self::TowerDefense(g) => g.handle_canvas_tap(arena_x, arena_y),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ArcadePack03Controller {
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

impl ArcadePack03Controller {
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
    fn grid_2048_controller_lifecycle_edit_hash_and_recovery_work() {
        let mut ctrl = ArcadePack03Controller::new(GamePreset::Grid2048, false);
        assert!(ctrl.is_playing());
        assert!(ctrl.ai_mode);
        assert!(ctrl.invariant_text().starts_with("OK: sum="));

        let initial_spec = ctrl.spec_text();
        let hash = ArcadePack03Controller::encode_share_hash(&initial_spec);
        assert!(hash.starts_with("#p="));
        assert_eq!(
            ArcadePack03Controller::decode_share_hash(&hash).as_deref(),
            Some(initial_spec.as_str())
        );
        assert_eq!(ArcadePack03Controller::decode_share_hash("#other=1"), None);
        let huge_payload = "x".repeat(crate::common::MAX_SPEC_BYTES + 1);
        let huge_hash = ArcadePack03Controller::encode_share_hash(&huge_payload);
        assert_eq!(ArcadePack03Controller::decode_share_hash(&huge_hash), None);

        ctrl.apply_spec_str(
            "spawn_base=3\nmerge_ratio=3\nfour_prob=0.10\ntarget_tile=2048\nai_hz=6.00",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));

        ctrl.apply_spec_str("not_a_kv");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str(
            "spawn_base=3\nmerge_ratio=3\nfour_prob=0.10\ntarget_tile=2048\nai_hz=6.00",
        );
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("merge_ratio=2"));
        assert!(fixed.contains("spawn_base=4"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..45 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 45);
        assert!(ctrl.metric_text().contains("SCORE"));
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
        assert!(!ctrl.handle_canvas_tap(100.0, 100.0));

        let paused = ArcadePack03Controller::new(GamePreset::Grid2048, true);
        assert!(!paused.is_playing());
    }

    #[test]
    fn minesweeper_controller_lifecycle_edit_tap_and_recovery_work() {
        let mut ctrl = ArcadePack03Controller::new(GamePreset::Minesweeper2d, false);
        assert!(ctrl.invariant_text().starts_with("OK: mines=16==16"));
        assert!(ctrl.spec_text().contains("mine_count=16"));

        ctrl.apply_spec_str("cols=12\nrows=9\nmine_count=99\nclue_offset=1\nai_hz=5.00");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str("cols=12\nrows=9\nmine_count=99\nclue_offset=1\nai_hz=5.00");
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("clue_offset=0"));
        assert!(fixed.contains("mine_count=21"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..40 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 40);
        assert!(ctrl.metric_text().contains("MINES"));
        assert!(ctrl.handle_key_down("f"));
        assert!(ctrl.handle_key_up("f"));
        assert!(ctrl.handle_canvas_tap(200.0, 180.0));
        assert!(!ctrl.ai_mode);
        set_status_for_test(&mut ctrl.game, GameStatus::GameOver);
        assert_eq!(ctrl.game.status(), GameStatus::GameOver);
    }

    #[test]
    fn tower_defense_controller_lifecycle_edit_tap_and_recovery_work() {
        let mut ctrl = ArcadePack03Controller::new(GamePreset::TowerDefense2d, false);
        assert!(ctrl.invariant_text().starts_with("OK: path="));
        assert!(ctrl.spec_text().contains("tower_dps=12.00"));

        ctrl.apply_spec_str(
            "tower_dps=45.00\nmax_dps_budget=72.00\ntower_cost=25\nblock_exit=1\nai_hz=4.00",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK: path="));

        ctrl.apply_spec_str(
            "tower_dps=45.00\nmax_dps_budget=72.00\ntower_cost=25\nblock_exit=1\nai_hz=4.00",
        );
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("block_exit=0"));
        assert!(fixed.contains("tower_dps=30.00"));
        assert!(ctrl.invariant_text().starts_with("OK: path="));

        for _ in 0..40 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 40);
        assert!(ctrl.metric_text().contains("GOLD"));
        ctrl.advance_frame(f64::NAN);
        assert!(ctrl.handle_key_down("ArrowRight"));
        assert!(ctrl.handle_key_down(" "));
        assert!(ctrl.handle_key_down("u"));
        assert!(ctrl.handle_key_up("u"));
        assert!(ctrl.handle_canvas_tap(320.0, 180.0));
        assert!(!ctrl.ai_mode);
        set_status_for_test(&mut ctrl.game, GameStatus::Victory);
        assert_eq!(ctrl.game.status(), GameStatus::Victory);
    }

    fn set_status_for_test(game: &mut GameKind, status: GameStatus) {
        match game {
            GameKind::Grid2048(g) => g.status = status,
            GameKind::Minesweeper(g) => g.status = status,
            GameKind::TowerDefense(g) => g.status = status,
        }
    }
}
