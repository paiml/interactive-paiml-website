//! Classic 1979-1984 3D WebGL2 wireframe arcade games in pure Rust+WASM:
//! - `battlezone_3d` (`game-battlezone-v1`)
//! - `tempest_3d` (`game-tempest-v1`)
//! - `star_raiders_3d` (`game-starraiders-v1`)

pub mod battlezone;
pub mod math3d;
pub mod shaders;
pub mod star_raiders;
pub mod tempest;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod webgl;

pub use battlezone::{
    cylinder_lateral_residual, ray_cylinder_intersect, resolve_tank_obstacles, BattlezoneInput,
    BattlezoneSim, ARENA_RADIUS, ENEMY_RADIUS, NEAR_PLANE, R_TANK,
};
pub use math3d::{
    bounded_canvas_dims, capped_dpr, clip_segment_near_4d, mat3_det, mat3_ortho_err,
    parse_css_color, Mat4, Palette, Quat, SceneBatch, Vec3, Vec4, Xorshift64, MAX_DPR, MIN_DPR,
    VERTEX_FLOATS,
};
pub use star_raiders::{StarRaidersInput, StarRaidersSim};
pub use tempest::{
    cyclic_delta, cyclic_step, lane_center, swept_lane_hit, tube_vertex, TempestInput, TempestSim,
    N_LANES,
};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "games3d_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// Supported 3D arcade game presets selected via `canvas[data-sim-preset]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Games3dPreset {
    Battlezone3d,
    Tempest3d,
    StarRaiders3d,
}

impl Games3dPreset {
    /// Parse `data-sim-preset` (`snake_case` or `kebab-case`).
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "battlezone_3d" | "battlezone-3d" => Some(Self::Battlezone3d),
            "tempest_3d" | "tempest-3d" => Some(Self::Tempest3d),
            "star_raiders_3d" | "star-raiders-3d" => Some(Self::StarRaiders3d),
            _ => None,
        }
    }

    /// Digit-free accessible default `aria-label` when none is provided in HTML.
    #[must_use]
    pub const fn aria_label(self) -> &'static str {
        match self {
            Self::Battlezone3d => "Battlezone Three-Dimensional Vector Tank interactive canvas",
            Self::Tempest3d => "Tempest Tube Vector Shooter interactive canvas",
            Self::StarRaiders3d => "Star Raiders Vector Space Combat interactive canvas",
        }
    }

    /// Direct canvas touch drag axes supported by this preset.
    #[must_use]
    pub const fn drag_axes(self) -> DragAxes {
        match self {
            Self::Tempest3d => DragAxes::Horizontal,
            Self::Battlezone3d | Self::StarRaiders3d => DragAxes::Cardinal2D,
        }
    }
}

/// Active swipe/drag axes for direct canvas touch interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragAxes {
    Horizontal,
    Cardinal2D,
}

/// Directional flags (`-1`, `0`, `+1`) produced by direct canvas drag tracking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DragDirs {
    pub x: i8,
    pub y: i8,
}

impl DragDirs {
    #[must_use]
    pub const fn left(self) -> bool {
        self.x < 0
    }

    #[must_use]
    pub const fn right(self) -> bool {
        self.x > 0
    }

    #[must_use]
    pub const fn up(self) -> bool {
        self.y < 0
    }

    #[must_use]
    pub const fn down(self) -> bool {
        self.y > 0
    }
}

/// Trailing-anchor pointer drag tracker for responsive touch canvas steering.
#[derive(Clone, Copy, Debug, Default)]
pub struct DragTracker {
    pointer_id: Option<i32>,
    anchor_x: f64,
    anchor_y: f64,
    engaged: bool,
}

impl DragTracker {
    const DEADZONE: f64 = 10.0;
    const TRAIL_LAG: f64 = 18.0;

    pub const fn begin(&mut self, pointer_id: i32, x: f64, y: f64) -> bool {
        if self.pointer_id.is_some() {
            return false;
        }
        self.pointer_id = Some(pointer_id);
        self.anchor_x = x;
        self.anchor_y = y;
        self.engaged = false;
        true
    }

    fn is_engaged(&self, dx: f64, dy: f64, axes: DragAxes) -> bool {
        self.engaged
            || match axes {
                DragAxes::Horizontal => dx.abs() >= Self::DEADZONE,
                DragAxes::Cardinal2D => dx.abs() >= Self::DEADZONE || dy.abs() >= Self::DEADZONE,
            }
    }

    fn clamp_trail(anchor: &mut f64, pos: f64) {
        *anchor = anchor.clamp(pos - Self::TRAIL_LAG, pos + Self::TRAIL_LAG);
    }

    pub fn update(&mut self, pointer_id: i32, x: f64, y: f64, axes: DragAxes) -> Option<DragDirs> {
        if self.pointer_id != Some(pointer_id) {
            return None;
        }
        let dx = x - self.anchor_x;
        let dy = y - self.anchor_y;
        if !self.is_engaged(dx, dy, axes) {
            return None;
        }
        self.engaged = true;
        Self::clamp_trail(&mut self.anchor_x, x);
        Self::clamp_trail(&mut self.anchor_y, y);
        let dx = x - self.anchor_x;
        let dy = y - self.anchor_y;
        let allow_y = matches!(axes, DragAxes::Cardinal2D);
        let dir_x = i8::from(dx >= Self::DEADZONE) - i8::from(dx <= -Self::DEADZONE);
        let dir_y = if allow_y {
            i8::from(dy >= Self::DEADZONE) - i8::from(dy <= -Self::DEADZONE)
        } else {
            0
        };
        Some(DragDirs { x: dir_x, y: dir_y })
    }

    pub fn end(&mut self, pointer_id: i32) -> bool {
        if self.pointer_id == Some(pointer_id) {
            let was_engaged = self.engaged;
            let _ = self.clear();
            was_engaged
        } else {
            false
        }
    }

    pub const fn clear(&mut self) -> Option<i32> {
        let old = self.pointer_id;
        self.pointer_id = None;
        self.anchor_x = 0.0;
        self.anchor_y = 0.0;
        self.engaged = false;
        old
    }
}

const KEY_UP: u16 = 1 << 0;
const KEY_DOWN: u16 = 1 << 1;
const KEY_LEFT: u16 = 1 << 2;
const KEY_RIGHT: u16 = 1 << 3;
const KEY_W: u16 = 1 << 4;
const KEY_S: u16 = 1 << 5;
const KEY_A: u16 = 1 << 6;
const KEY_D: u16 = 1 << 7;
const KEY_SPACE: u16 = 1 << 8;
const KEY_Z: u16 = 1 << 9;
const KEY_R: u16 = 1 << 10;

const EDGE_STEP_LEFT: u8 = 1 << 0;
const EDGE_STEP_RIGHT: u8 = 1 << 1;
const EDGE_ZAP: u8 = 1 << 2;
const EDGE_REPLAY: u8 = 1 << 3;

/// Held keyboard/touch + isolated canvas drag + edge-triggered action state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputState {
    held: u16,
    drag_held: u16,
    edges: u8,
}

/// Special non-gameplay UI shortcut keys handled by the stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpecialKey {
    #[default]
    None,
    Escape,
    Pause,
    ModeToggle,
}

/// Result of classifying a browser key event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyOutcome {
    pub is_game_key: bool,
    pub should_prevent_default: bool,
    pub is_escape: bool,
    pub special: SpecialKey,
}

impl InputState {
    /// Clear all held keys, drag mask, and edge flags.
    pub fn clear(&mut self) {
        self.held = 0;
        self.drag_held = 0;
        self.edges = 0;
    }

    const fn has(self, bit: u16) -> bool {
        ((self.held | self.drag_held) & bit) != 0
    }

    fn set_held(&mut self, bit: u16, pressed: bool) {
        if pressed {
            self.held |= bit;
        } else {
            self.held &= !bit;
        }
    }

    pub fn set_drag_dirs(&mut self, dirs: DragDirs) {
        let mut mask = 0u16;
        if dirs.left() {
            mask |= KEY_LEFT;
        }
        if dirs.right() {
            mask |= KEY_RIGHT;
        }
        if dirs.up() {
            mask |= KEY_UP;
        }
        if dirs.down() {
            mask |= KEY_DOWN;
        }
        if (mask & KEY_LEFT) != 0 && !self.has(KEY_LEFT) {
            self.edges |= EDGE_STEP_LEFT;
        }
        if (mask & KEY_RIGHT) != 0 && !self.has(KEY_RIGHT) {
            self.edges |= EDGE_STEP_RIGHT;
        }
        self.drag_held = mask;
    }

    fn take_edge(&mut self, bit: u8) -> bool {
        let on = (self.edges & bit) != 0;
        self.edges &= !bit;
        on
    }

    fn press_edge(&mut self, bit: u16, edge: u8, pressed: bool) {
        if pressed && !self.has(bit) {
            self.edges |= edge;
        }
        self.set_held(bit, pressed);
    }

    const fn special_outcome(special: SpecialKey) -> KeyOutcome {
        KeyOutcome {
            is_game_key: false,
            should_prevent_default: false,
            is_escape: matches!(special, SpecialKey::Escape),
            special,
        }
    }

    /// Apply a keyup/keydown update and return classification outcome.
    pub fn apply_key(&mut self, key: &str, code: &str, pressed: bool) -> KeyOutcome {
        if key == "Escape" || code == "Escape" {
            if pressed {
                self.clear();
            }
            return Self::special_outcome(SpecialKey::Escape);
        }
        if matches!(key, "p" | "P") {
            return Self::special_outcome(SpecialKey::Pause);
        }
        if matches!(key, "m" | "M") {
            return Self::special_outcome(SpecialKey::ModeToggle);
        }
        let (is_game, prevent) = match (key, code) {
            ("ArrowUp", _) => {
                self.set_held(KEY_UP, pressed);
                (true, true)
            }
            ("ArrowDown", _) => {
                self.set_held(KEY_DOWN, pressed);
                (true, true)
            }
            ("ArrowLeft", _) => {
                self.edge_held(KEY_LEFT, EDGE_STEP_LEFT, pressed);
                (true, true)
            }
            ("ArrowRight", _) => {
                self.edge_held(KEY_RIGHT, EDGE_STEP_RIGHT, pressed);
                (true, true)
            }
            (" " | "Spacebar" | "Space", _) | (_, "Space") => {
                self.edge_held(KEY_SPACE, EDGE_REPLAY, pressed);
                (true, true)
            }
            _ => (self.apply_letter_key(key, pressed), false),
        };
        KeyOutcome {
            is_game_key: is_game,
            should_prevent_default: prevent,
            is_escape: false,
            special: SpecialKey::None,
        }
    }

    fn edge_held(&mut self, bit: u16, edge: u8, pressed: bool) {
        if pressed && !self.has(bit) {
            self.edges |= edge;
        }
        self.set_held(bit, pressed);
    }

    fn apply_letter_key(&mut self, key: &str, pressed: bool) -> bool {
        match key {
            "w" | "W" => self.set_held(KEY_W, pressed),
            "s" | "S" => self.set_held(KEY_S, pressed),
            "a" | "A" => self.press_edge(KEY_A, EDGE_STEP_LEFT, pressed),
            "d" | "D" => self.press_edge(KEY_D, EDGE_STEP_RIGHT, pressed),
            "z" | "Z" => self.press_edge(KEY_Z, EDGE_ZAP, pressed),
            "r" | "R" => self.press_edge(KEY_R, EDGE_REPLAY, pressed),
            _ => return false,
        }
        true
    }

    fn take_battlezone(&mut self) -> BattlezoneInput {
        let fwd = self.has(KEY_W) || self.has(KEY_UP);
        let back = self.has(KEY_S) || self.has(KEY_DOWN);
        let left = self.has(KEY_A) || self.has(KEY_LEFT);
        let right = self.has(KEY_D) || self.has(KEY_RIGHT);
        BattlezoneInput {
            throttle: f32::from(i8::from(fwd) - i8::from(back)),
            turn: f32::from(i8::from(right) - i8::from(left)),
            fire: self.has(KEY_SPACE),
            replay: self.take_edge(EDGE_REPLAY),
        }
    }

    fn take_tempest(&mut self) -> TempestInput {
        let step_l = self.take_edge(EDGE_STEP_LEFT);
        let step_r = self.take_edge(EDGE_STEP_RIGHT);
        let hold_r = self.has(KEY_RIGHT) || self.has(KEY_D);
        let hold_l = self.has(KEY_LEFT) || self.has(KEY_A);
        TempestInput {
            step_dir: i8::from(step_r) - i8::from(step_l),
            hold_dir: i8::from(hold_r) - i8::from(hold_l),
            fire: self.has(KEY_SPACE),
            superzapper: self.take_edge(EDGE_ZAP),
            replay: self.take_edge(EDGE_REPLAY),
        }
    }

    fn take_star_raiders(&mut self) -> StarRaidersInput {
        let roll_r = self.has(KEY_RIGHT) || self.has(KEY_D);
        let roll_l = self.has(KEY_LEFT) || self.has(KEY_A);
        StarRaidersInput {
            pitch: f32::from(i8::from(self.has(KEY_UP)) - i8::from(self.has(KEY_DOWN))),
            roll: f32::from(i8::from(roll_r) - i8::from(roll_l)),
            throttle_delta: f32::from(i8::from(self.has(KEY_W)) - i8::from(self.has(KEY_S))),
            fire: self.has(KEY_SPACE),
            replay: self.take_edge(EDGE_REPLAY),
        }
    }
}

enum GameKind {
    Battlezone(BattlezoneSim),
    Tempest(TempestSim),
    StarRaiders(StarRaidersSim),
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DIRTY: u8 = 1 << 2;
const FLAG_FIRST_FRAME: u8 = 1 << 3;

/// Unified controller driving all 3 WebGL2 wireframe arcade classics.
pub struct Games3dController {
    game: GameKind,
    batch: SceneBatch,
    palette: Palette,
    input: InputState,
    flags: u8,
    last_readout_ms: f64,
}

impl Games3dController {
    /// Create a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: Games3dPreset, reduced_motion: bool) -> Self {
        let game = match preset {
            Games3dPreset::Battlezone3d => GameKind::Battlezone(BattlezoneSim::new(8101)),
            Games3dPreset::Tempest3d => GameKind::Tempest(TempestSim::new(8102)),
            Games3dPreset::StarRaiders3d => GameKind::StarRaiders(StarRaidersSim::new(8103)),
        };
        let mut flags = FLAG_DIRTY;
        if reduced_motion {
            flags |= FLAG_REDUCED;
        } else {
            flags |= FLAG_PLAYING;
        }
        Self {
            game,
            batch: SceneBatch::new(),
            palette: Palette::default(),
            input: InputState::default(),
            flags,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = palette;
        self.flags |= FLAG_DIRTY;
    }

    #[must_use]
    pub const fn palette(&self) -> &Palette {
        &self.palette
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
    pub const fn is_human_mode(&self) -> bool {
        match &self.game {
            GameKind::Battlezone(s) => s.human_mode,
            GameKind::Tempest(s) => s.human_mode,
            GameKind::StarRaiders(s) => s.human_mode,
        }
    }

    pub fn set_human_mode(&mut self, human: bool) {
        match &mut self.game {
            GameKind::Battlezone(s) => s.human_mode = human,
            GameKind::Tempest(s) => s.human_mode = human,
            GameKind::StarRaiders(s) => s.human_mode = human,
        }
        self.flags |= FLAG_DIRTY;
    }

    pub fn toggle_human_mode(&mut self) {
        let next = !self.is_human_mode();
        self.set_human_mode(next);
        if !next {
            self.input.clear();
        }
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

    pub fn mark_dirty(&mut self) {
        self.flags |= FLAG_DIRTY;
    }

    pub fn clear_input(&mut self) {
        self.input.clear();
    }

    #[must_use]
    pub const fn preset(&self) -> Games3dPreset {
        match &self.game {
            GameKind::Battlezone(_) => Games3dPreset::Battlezone3d,
            GameKind::Tempest(_) => Games3dPreset::Tempest3d,
            GameKind::StarRaiders(_) => Games3dPreset::StarRaiders3d,
        }
    }

    pub fn apply_drag_dirs(&mut self, next: DragDirs) {
        self.input.set_drag_dirs(next);
        if next != DragDirs::default() {
            self.set_human_mode(true);
        }
        self.flags |= FLAG_DIRTY;
    }

    /// Process a key event, switching into Human Mode when a game control key is pressed.
    pub fn handle_key(&mut self, key: &str, code: &str, pressed: bool) -> KeyOutcome {
        let outcome = self.input.apply_key(key, code, pressed);
        if pressed {
            match outcome.special {
                SpecialKey::Pause => self.toggle_play(),
                SpecialKey::ModeToggle => self.toggle_human_mode(),
                SpecialKey::None if outcome.is_game_key && key != "r" && key != "R" => {
                    self.set_human_mode(true);
                }
                SpecialKey::Escape | SpecialKey::None => {}
            }
        }
        outcome
    }

    pub fn reset(&mut self) {
        self.input.clear();
        match &mut self.game {
            GameKind::Battlezone(s) => s.reset(),
            GameKind::Tempest(s) => s.reset(),
            GameKind::StarRaiders(s) => s.reset(),
        }
        self.flags |= FLAG_DIRTY;
    }

    pub fn advance_frame(&mut self, dt_sec: f32) {
        if !self.is_playing() || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        match &mut self.game {
            GameKind::Battlezone(s) => {
                let inp = self.input.take_battlezone();
                s.step(dt_sec, inp);
            }
            GameKind::Tempest(s) => {
                let inp = self.input.take_tempest();
                s.step(dt_sec, inp);
            }
            GameKind::StarRaiders(s) => {
                let inp = self.input.take_star_raiders();
                s.step(dt_sec, inp);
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
        match &self.game {
            GameKind::Battlezone(s) => s.steps,
            GameKind::Tempest(s) => s.steps,
            GameKind::StarRaiders(s) => s.steps,
        }
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        if self.is_human_mode() {
            "Human / AI (Human)"
        } else {
            "Human / AI (AI)"
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        match &self.game {
            GameKind::Battlezone(s) => s.invariant_readout(),
            GameKind::Tempest(s) => s.invariant_readout(),
            GameKind::StarRaiders(s) => s.invariant_readout(),
        }
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        match &self.game {
            GameKind::Battlezone(s) => s.metric_readout(),
            GameKind::Tempest(s) => s.metric_readout(),
            GameKind::StarRaiders(s) => s.metric_readout(),
        }
    }

    /// Build the current WebGL2 wireframe scene batch for `aspect`.
    pub fn prepare_scene(&mut self, aspect: f32) -> &SceneBatch {
        match &self.game {
            GameKind::Battlezone(s) => s.build_scene(&self.palette, aspect, &mut self.batch),
            GameKind::Tempest(s) => s.build_scene(&self.palette, aspect, &mut self.batch),
            GameKind::StarRaiders(s) => s.build_scene(&self.palette, aspect, &mut self.batch),
        }
        &self.batch
    }
}

/// Generate the 2-line ES module boot script (`games3d_boot.js`).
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
        let js = boot_js(DEFAULT_LOADER_FILENAME).expect("valid");
        assert_eq!(js, "import init from \"./games3d_web.js\";\ninit();\n");
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("bad.txt").is_err());
    }

    #[test]
    fn key_mapping_and_controller_lifecycle_cover_all_three_games() {
        let mut inp = InputState::default();
        for (k, c, prevent) in [
            ("ArrowUp", "ArrowUp", true),
            ("ArrowDown", "ArrowDown", true),
            ("ArrowLeft", "ArrowLeft", true),
            ("ArrowRight", "ArrowRight", true),
            (" ", "Space", true),
            ("Space", "Space", true),
            ("Unidentified", "Space", true),
            ("w", "KeyW", false),
            ("a", "KeyA", false),
            ("s", "KeyS", false),
            ("d", "KeyD", false),
            ("z", "KeyZ", false),
            ("r", "KeyR", false),
        ] {
            let out = inp.apply_key(k, c, true);
            assert!(out.is_game_key);
            assert_eq!(out.should_prevent_default, prevent);
            assert!(!out.is_escape);
            let _ = inp.apply_key(k, c, false);
        }
        assert!(!inp.apply_key("x", "KeyX", true).is_game_key);
        let _ = inp.apply_key("a", "KeyA", true);
        assert!(inp.take_battlezone().turn < 0.0);
        let _ = inp.apply_key("a", "KeyA", false);
        let _ = inp.apply_key("d", "KeyD", true);
        assert!(inp.take_battlezone().turn > 0.0);
        let _ = inp.apply_key("d", "KeyD", false);
        let esc = inp.apply_key("Escape", "Escape", true);
        assert!(esc.is_escape);
        let _ = inp.apply_key("Escape", "Escape", false);
        assert_eq!(inp.apply_key("p", "KeyP", true).special, SpecialKey::Pause);
        assert_eq!(
            inp.apply_key("m", "KeyM", true).special,
            SpecialKey::ModeToggle
        );
    }

    #[test]
    fn controller_lifecycle_covers_all_three_games() {
        for (attr, preset) in [
            ("battlezone_3d", Games3dPreset::Battlezone3d),
            ("battlezone-3d", Games3dPreset::Battlezone3d),
            ("tempest_3d", Games3dPreset::Tempest3d),
            ("tempest-3d", Games3dPreset::Tempest3d),
            ("star_raiders_3d", Games3dPreset::StarRaiders3d),
            ("star-raiders-3d", Games3dPreset::StarRaiders3d),
        ] {
            assert_eq!(Games3dPreset::from_attr(attr), Some(preset));
            assert_ne!(preset.aria_label(), "");
            let _ = preset.drag_axes();

            let paused = Games3dController::new(preset, true);
            assert!(!paused.is_playing());
            assert!(paused.is_reduced_motion());

            let mut ctrl = Games3dController::new(preset, false);
            assert_eq!(ctrl.preset(), preset);
            ctrl.set_palette(Palette::default());
            assert_eq!(ctrl.palette(), &Palette::default());
            assert!(ctrl.is_playing());
            assert!(ctrl.should_render_frame());
            assert_ne!(ctrl.prepare_scene(16.0 / 9.0).lines, [] as [f32; 0]);
            ctrl.mark_frame_rendered();
            assert!(!ctrl.should_render_frame());

            ctrl.advance_frame(-1.0);
            ctrl.advance_frame(1.0 / 60.0);
            assert_eq!(ctrl.steps(), 1);
            assert!(ctrl.should_update_readout(0.0));
            assert!(!ctrl.should_update_readout(100.0));
            assert!(!ctrl.should_update_readout(f64::NAN));
            assert!(ctrl.should_update_readout(300.0));

            assert_eq!(ctrl.scenario_label(), "Human / AI (AI)");
            let out = ctrl.handle_key(" ", "Space", true);
            let _ = ctrl.handle_key(" ", "Space", false);
            assert!(out.is_game_key);
            assert!(ctrl.is_human_mode());
            assert_eq!(ctrl.scenario_label(), "Human / AI (Human)");
            ctrl.advance_frame(1.0 / 60.0);
            ctrl.toggle_human_mode();
            assert!(!ctrl.is_human_mode());
            let _ = ctrl.handle_key("r", "KeyR", true);
            ctrl.toggle_human_mode();
            assert!(ctrl.is_human_mode());
            ctrl.toggle_human_mode();
            ctrl.clear_input();

            assert!(ctrl.invariant_readout().is_ascii());
            assert!(ctrl.metric_readout().is_ascii());

            assert_eq!(
                ctrl.handle_key("p", "KeyP", true).special,
                SpecialKey::Pause
            );
            assert!(!ctrl.is_playing());
            assert_eq!(
                ctrl.handle_key("p", "KeyP", true).special,
                SpecialKey::Pause
            );
            assert!(ctrl.is_playing());
            assert_eq!(
                ctrl.handle_key("m", "KeyM", true).special,
                SpecialKey::ModeToggle
            );
            assert!(ctrl.is_human_mode());
            assert_eq!(
                ctrl.handle_key("m", "KeyM", true).special,
                SpecialKey::ModeToggle
            );
            assert!(!ctrl.is_human_mode());
            assert_eq!(
                ctrl.handle_key("Escape", "Escape", true).special,
                SpecialKey::Escape
            );

            ctrl.toggle_play();
            assert!(!ctrl.is_playing());
            ctrl.play();
            assert!(ctrl.is_playing());
            ctrl.pause();
            assert!(!ctrl.is_playing());
            ctrl.set_reduced_motion(true);
            assert!(ctrl.is_reduced_motion());
            ctrl.set_reduced_motion(false);
            ctrl.reset();
            assert_eq!(ctrl.steps(), 0);
            ctrl.mark_dirty();
            assert!(ctrl.should_render_frame());
        }
        assert_eq!(Games3dPreset::from_attr("unknown"), None);
    }

    #[test]
    fn touch_drag_tracker_and_apply_drag_dirs() {
        let mut ctrl = Games3dController::new(Games3dPreset::Battlezone3d, false);
        let _ = ctrl.handle_key("ArrowLeft", "ArrowLeft", true);
        ctrl.apply_drag_dirs(DragDirs { x: 1, y: -1 });
        assert!(ctrl.is_human_mode());
        // Clearing drag must not release simultaneously held touch/keyboard ArrowLeft
        ctrl.apply_drag_dirs(DragDirs::default());
        assert!(ctrl.input.has(KEY_LEFT));
        assert!(!ctrl.input.has(KEY_RIGHT));
        assert!(!ctrl.input.has(KEY_UP));
        ctrl.clear_input();
        ctrl.apply_drag_dirs(DragDirs { x: -1, y: 1 });
        assert!(ctrl.input.has(KEY_LEFT) && ctrl.input.has(KEY_DOWN));
        ctrl.apply_drag_dirs(DragDirs::default());
        assert!(!ctrl.input.has(KEY_LEFT) && !ctrl.input.has(KEY_DOWN));

        let mut dt = DragTracker::default();
        assert_eq!(dt.update(1, 0.0, 0.0, DragAxes::Horizontal), None);
        assert!(dt.begin(1, 50.0, 50.0));
        // Secondary pointer must not overwrite active drag
        assert!(!dt.begin(99, 10.0, 10.0));
        assert!(!dt.end(99));
        assert_eq!(dt.update(2, 80.0, 50.0, DragAxes::Horizontal), None);
        assert_eq!(dt.update(1, 54.0, 50.0, DragAxes::Horizontal), None);
        assert_eq!(dt.update(1, 54.0, 54.0, DragAxes::Cardinal2D), None);
        let d_horiz = dt.update(1, 90.0, 80.0, DragAxes::Horizontal).unwrap();
        assert!(d_horiz.right() && !d_horiz.down());
        let d1 = dt.update(1, 130.0, 90.0, DragAxes::Cardinal2D).unwrap();
        assert!(d1.right() && d1.down());
        let d2 = dt.update(1, 90.0, 50.0, DragAxes::Cardinal2D).unwrap();
        assert!(d2.left() && d2.up());
        assert!(!dt.end(2));
        assert!(dt.end(1));
        assert_eq!(dt.clear(), None);
        assert!(dt.begin(7, 10.0, 10.0));
        assert_eq!(dt.clear(), Some(7));
    }
}

#[cfg(test)]
mod drag_deadzone_pins {
    use super::*;

    #[test]
    fn deadzone_boundary_is_ten_per_axis() {
        let tracker = DragTracker::default();
        assert!(!tracker.is_engaged(9.6, 0.0, DragAxes::Horizontal));
        assert!(tracker.is_engaged(10.4, 0.0, DragAxes::Horizontal));
        assert!(!tracker.is_engaged(0.0, 9.6, DragAxes::Cardinal2D));
        assert!(tracker.is_engaged(0.0, 10.4, DragAxes::Cardinal2D));
    }
}
