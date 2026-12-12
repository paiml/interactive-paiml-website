//! Shared primitives: PRNG, input state, vector/trail helpers, CSS color parsing, and HiDPI sizing.

pub const ARENA_W: f64 = 640.0;
pub const ARENA_H: f64 = 360.0;

/// Supported classic 2D game presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GamePreset {
    Pong,
    Breakout,
    LunarLander,
    Asteroids,
    SpaceInvaders,
    Snake,
    Tetris,
}

impl GamePreset {
    /// Parse `data-sim-preset` attribute.
    pub fn from_attr(s: &str) -> Option<Self> {
        match s {
            "pong" => Some(Self::Pong),
            "breakout" => Some(Self::Breakout),
            "lunar_lander" => Some(Self::LunarLander),
            "asteroids" => Some(Self::Asteroids),
            "space_invaders" => Some(Self::SpaceInvaders),
            "snake" => Some(Self::Snake),
            "tetris" => Some(Self::Tetris),
            _ => None,
        }
    }

    /// Canonical deterministic seed per game.
    pub fn default_seed(self) -> u64 {
        match self {
            Self::Pong => 8001,
            Self::Breakout => 8002,
            Self::LunarLander => 8003,
            Self::Asteroids => 8004,
            Self::SpaceInvaders => 8005,
            Self::Snake => 8006,
            Self::Tetris => 8007,
        }
    }

    /// Short uppercase title rendered in the canvas HUD.
    pub fn hud_title(self) -> &'static str {
        match self {
            Self::Pong => "PONG",
            Self::Breakout => "BREAKOUT",
            Self::LunarLander => "LUNAR LANDER",
            Self::Asteroids => "ASTEROIDS",
            Self::SpaceInvaders => "SPACE INVADERS",
            Self::Snake => "SNAKE",
            Self::Tetris => "TETRIS",
        }
    }

    /// Direct canvas drag axes supported on touch devices.
    pub fn drag_axes(self) -> DragAxes {
        match self {
            Self::Pong => DragAxes::Vertical,
            Self::Breakout | Self::SpaceInvaders => DragAxes::Horizontal,
            Self::LunarLander | Self::Asteroids | Self::Snake | Self::Tetris => {
                DragAxes::Cardinal2D
            }
        }
    }
}

/// Active swipe/drag axes for direct canvas touch interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragAxes {
    Vertical,
    Horizontal,
    Cardinal2D,
}

/// Directional flags produced by direct canvas drag tracking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DragDirs {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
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

    pub fn begin(&mut self, pointer_id: i32, x: f64, y: f64) -> bool {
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
                DragAxes::Vertical => dy.abs() >= Self::DEADZONE,
                DragAxes::Horizontal => dx.abs() >= Self::DEADZONE,
                DragAxes::Cardinal2D => dx.abs() >= Self::DEADZONE || dy.abs() >= Self::DEADZONE,
            }
    }

    fn clamp_trail(anchor: &mut f64, pos: f64) {
        let d = pos - *anchor;
        if d > Self::TRAIL_LAG {
            *anchor = pos - Self::TRAIL_LAG;
        } else if d < -Self::TRAIL_LAG {
            *anchor = pos + Self::TRAIL_LAG;
        }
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
        let allow_x = !matches!(axes, DragAxes::Vertical);
        let allow_y = !matches!(axes, DragAxes::Horizontal);
        Some(DragDirs {
            left: allow_x && dx <= -Self::DEADZONE,
            right: allow_x && dx >= Self::DEADZONE,
            up: allow_y && dy <= -Self::DEADZONE,
            down: allow_y && dy >= Self::DEADZONE,
        })
    }

    pub fn end(&mut self, pointer_id: i32) -> bool {
        if self.pointer_id == Some(pointer_id) {
            let was_engaged = self.engaged;
            *self = Self::default();
            was_engaged
        } else {
            false
        }
    }

    pub fn clear(&mut self) -> Option<i32> {
        let old = self.pointer_id;
        *self = Self::default();
        old
    }
}

/// Lifecycle state of an arcade match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameStatus {
    Playing,
    GameOver,
    Victory,
}

/// Deterministic SplitMix64 PRNG.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_add(0x9e37_79b9_7f4a_7c15),
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
    }

    pub fn next_range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_f64()
    }

    pub fn next_usize(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper
    }
}

/// Logical game keys mapped from DOM keyboard events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Action,
    AltAction,
}

impl Key {
    fn bit(self) -> u8 {
        1 << (self as u8)
    }

    /// Map a `KeyboardEvent.key` string into a logical game input.
    pub fn from_dom_key(key: &str) -> Option<Self> {
        match key {
            "ArrowUp" | "w" | "W" => Some(Self::Up),
            "ArrowDown" | "s" | "S" => Some(Self::Down),
            "ArrowLeft" | "a" | "A" => Some(Self::Left),
            "ArrowRight" | "d" | "D" => Some(Self::Right),
            " " | "Spacebar" | "Space" => Some(Self::Action),
            "z" | "Z" => Some(Self::AltAction),
            _ => None,
        }
    }
}

/// Keyboard state with continuous held bitmask, isolated canvas-drag mask, + edge triggers.
#[derive(Clone, Copy, Debug, Default)]
pub struct InputState {
    held: u8,
    drag_mask: u8,
    just_pressed: u8,
}

impl InputState {
    pub fn set_key(&mut self, key: Key, down: bool) {
        let b = key.bit();
        if down {
            if (self.held | self.drag_mask) & b == 0 {
                self.just_pressed |= b;
            }
            self.held |= b;
        } else {
            self.held &= !b;
        }
    }

    pub fn set_drag_dirs(&mut self, dirs: DragDirs) {
        let mut mask = 0u8;
        if dirs.left {
            mask |= Key::Left.bit();
        }
        if dirs.right {
            mask |= Key::Right.bit();
        }
        if dirs.up {
            mask |= Key::Up.bit();
        }
        if dirs.down {
            mask |= Key::Down.bit();
        }
        self.just_pressed |= mask & !(self.held | self.drag_mask);
        self.drag_mask = mask;
    }

    pub fn is_held(self, key: Key) -> bool {
        (self.held | self.drag_mask) & key.bit() != 0
    }

    pub fn was_pressed(self, key: Key) -> bool {
        self.just_pressed & key.bit() != 0
    }

    pub fn consume_edges(&mut self) {
        self.just_pressed = 0;
    }

    pub fn clear_all(&mut self) {
        self.held = 0;
        self.drag_mask = 0;
        self.just_pressed = 0;
    }
}

/// Fixed-capacity point ring buffer for phosphor motion trails.
#[derive(Clone, Debug)]
pub struct Trail<const N: usize> {
    pts: [(f64, f64); N],
    head: usize,
    len: usize,
}

impl<const N: usize> Default for Trail<N> {
    fn default() -> Self {
        Self {
            pts: [(0.0, 0.0); N],
            head: 0,
            len: 0,
        }
    }
}

impl<const N: usize> Trail<N> {
    pub fn push(&mut self, x: f64, y: f64) {
        self.pts[self.head] = (x, y);
        self.head = (self.head + 1) % N;
        if self.len < N {
            self.len += 1;
        }
    }

    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }

    /// Iterate points from oldest to newest.
    pub fn iter(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        let start = (self.head + N - self.len) % N;
        (0..self.len).map(move |i| self.pts[(start + i) % N])
    }
}

/// Transient arcade spark particle for hit-flash and shatter bursts.
#[derive(Clone, Copy, Debug)]
pub struct Spark {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub ttl: f64,
}

/// Emit `count` radial sparks capped at 48 active particles for bounded WASM cost.
pub fn spawn_sparks(out: &mut Vec<Spark>, x: f64, y: f64, rng: &mut Rng, count: usize, speed: f64) {
    for i in 0..count {
        if out.len() >= 48 {
            out.swap_remove(0);
        }
        let ang = (i as f64) * (core::f64::consts::TAU / (count.max(1) as f64))
            + rng.next_range(-0.35, 0.35);
        let spd = speed * rng.next_range(0.55, 1.15);
        out.push(Spark {
            x,
            y,
            vx: ang.cos() * spd,
            vy: ang.sin() * spd,
            ttl: 0.28,
        });
    }
}

/// Advance active sparks and prune expired entries.
pub fn step_sparks(out: &mut Vec<Spark>, dt: f64) {
    for s in out.iter_mut() {
        s.x += s.vx * dt;
        s.y += s.vy * dt;
        s.vx *= 0.94;
        s.vy *= 0.94;
        s.ttl -= dt;
    }
    out.retain(|s| s.ttl > 0.0);
}

/// RGB triple resolved at runtime from CSS custom properties (no hardcoded site hexes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn css_rgb(self) -> String {
        format!("rgb({},{},{})", self.0, self.1, self.2)
    }

    pub fn css_rgba(self, alpha: f64) -> String {
        let pct = (alpha.clamp(0.0, 1.0) * 100.0).round() as u8;
        format!(
            "rgba({},{},{},{}.{:02})",
            self.0,
            self.1,
            self.2,
            pct / 100,
            pct % 100
        )
    }
}

/// Format finite `f64` to 1 decimal place without pulling `core::fmt::float`.
pub fn fmt_fixed1(val: f64) -> String {
    let v = (val * 10.0).round() as i64;
    let a = v.unsigned_abs();
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{}", a / 10, a % 10)
}

/// Format finite `f64` to 2 decimal places without pulling `core::fmt::float`.
pub fn fmt_fixed2(val: f64) -> String {
    let v = (val * 100.0).round() as i64;
    let a = v.unsigned_abs();
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", a / 100, a % 100)
}

/// Format non-negative `f64` in scientific notation (`1.2e-9`) without `core::fmt::float`.
pub fn fmt_sci1(val: f64) -> String {
    let a = val.abs();
    if a < 1e-30 || !a.is_finite() {
        return "0.0e0".into();
    }
    let mut exp = 0i32;
    let mut m = a;
    while m >= 10.0 {
        m *= 0.1;
        exp += 1;
    }
    while m < 1.0 {
        m *= 10.0;
        exp -= 1;
    }
    let d = (m * 10.0).round() as u32;
    let (d, exp) = if d >= 100 {
        (d / 10, exp + 1)
    } else {
        (d, exp)
    };
    format!("{}.{}e{exp}", d / 10, d % 10)
}

/// Dynamic palette resolved from `:root` CSS variables via `getComputedStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub bg_ground: Rgb,
    pub bg_surface: Rgb,
    pub border_subtle: Rgb,
    pub text_primary: Rgb,
    pub text_muted: Rgb,
    pub accent: Rgb,
    pub green: Rgb,
    pub blue: Rgb,
    pub coral: Rgb,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            bg_ground: Rgb(12, 12, 12),
            bg_surface: Rgb(20, 20, 20),
            border_subtle: Rgb(48, 48, 48),
            text_primary: Rgb(232, 232, 232),
            text_muted: Rgb(150, 150, 150),
            accent: Rgb(240, 185, 40),
            green: Rgb(100, 215, 110),
            blue: Rgb(115, 190, 245),
            coral: Rgb(245, 95, 70),
        }
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

fn parse_u8_chan(s: &str) -> Option<u8> {
    let int_part = s.trim().split('.').next()?;
    int_part.parse::<u16>().ok().map(|v| v.min(255) as u8)
}

/// Parse `#rgb`, `#rrggbb`, `rgb(r,g,b)`, or `rgba(r,g,b,a)` CSS strings.
pub fn parse_css_color(raw: &str) -> Option<Rgb> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let b = hex.as_bytes();
        return match b.len() {
            3 => Some(Rgb(
                hex_byte(b[0], b[0])?,
                hex_byte(b[1], b[1])?,
                hex_byte(b[2], b[2])?,
            )),
            6 | 8 => Some(Rgb(
                hex_byte(b[0], b[1])?,
                hex_byte(b[2], b[3])?,
                hex_byte(b[4], b[5])?,
            )),
            _ => None,
        };
    }
    let inner = s
        .strip_prefix("rgb(")
        .or_else(|| s.strip_prefix("rgba("))?
        .strip_suffix(')')?;
    let mut parts = inner.split(',').map(parse_u8_chan);
    Some(Rgb(parts.next()??, parts.next()??, parts.next()??))
}

/// Bounded HiDPI backing dimensions `(pixel_w, pixel_h, effective_scale)`.
pub fn bounded_canvas_dims(css_w: f64, css_h: f64, dpr: f64) -> (u32, u32, f64) {
    let w = if css_w.is_finite() && css_w >= 32.0 {
        css_w
    } else {
        ARENA_W
    };
    let h = if css_h.is_finite() && css_h >= 32.0 {
        css_h
    } else {
        ARENA_H
    };
    let scale = if dpr.is_finite() {
        dpr.clamp(1.0, 2.5)
    } else {
        1.0
    };
    let pw = ((w * scale).round() as u32).clamp(64, 2560);
    let ph = ((h * scale).round() as u32).clamp(64, 1440);
    let eff = (f64::from(pw) / w).min(f64::from(ph) / h);
    (pw, ph, eff)
}

/// Explicit-size backing dimensions for a target with no layout rect (offscreen or export).
pub fn explicit_canvas_dims(width: f64, height: f64, dpr: f64) -> (u32, u32, f64) {
    bounded_canvas_dims(width, height, dpr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_rng_input_trail_and_color_helpers_work() {
        assert_eq!(GamePreset::from_attr("pong"), Some(GamePreset::Pong));
        assert_eq!(
            GamePreset::from_attr("breakout"),
            Some(GamePreset::Breakout)
        );
        assert_eq!(
            GamePreset::from_attr("lunar_lander"),
            Some(GamePreset::LunarLander)
        );
        assert_eq!(
            GamePreset::from_attr("asteroids"),
            Some(GamePreset::Asteroids)
        );
        assert_eq!(
            GamePreset::from_attr("space_invaders"),
            Some(GamePreset::SpaceInvaders)
        );
        assert_eq!(GamePreset::from_attr("snake"), Some(GamePreset::Snake));
        assert_eq!(GamePreset::from_attr("tetris"), Some(GamePreset::Tetris));
        assert_eq!(GamePreset::from_attr("unknown"), None);

        for p in [
            GamePreset::Pong,
            GamePreset::Breakout,
            GamePreset::LunarLander,
            GamePreset::Asteroids,
            GamePreset::SpaceInvaders,
            GamePreset::Snake,
            GamePreset::Tetris,
        ] {
            assert!(p.default_seed() > 0);
            assert!(!p.hud_title().is_empty());
            let _ = p.drag_axes();
        }
        assert_eq!(GamePreset::Pong.drag_axes(), DragAxes::Vertical);
        assert_eq!(GamePreset::Breakout.drag_axes(), DragAxes::Horizontal);
        assert_eq!(GamePreset::Asteroids.drag_axes(), DragAxes::Cardinal2D);

        let mut rng = Rng::new(42);
        let a = rng.next_range(-1.0, 1.0);
        assert!((-1.0..1.0).contains(&a));
        assert_eq!(rng.next_usize(0), 0);
        assert!(rng.next_usize(5) < 5);

        assert_eq!(Key::from_dom_key("ArrowUp"), Some(Key::Up));
        assert_eq!(Key::from_dom_key("s"), Some(Key::Down));
        assert_eq!(Key::from_dom_key("a"), Some(Key::Left));
        assert_eq!(Key::from_dom_key("d"), Some(Key::Right));
        assert_eq!(Key::from_dom_key(" "), Some(Key::Action));
        assert_eq!(Key::from_dom_key("Space"), Some(Key::Action));
        assert_eq!(Key::from_dom_key("z"), Some(Key::AltAction));
        assert_eq!(Key::from_dom_key("Escape"), None);

        let mut input = InputState::default();
        input.set_key(Key::Up, true);
        assert!(input.is_held(Key::Up));
        assert!(input.was_pressed(Key::Up));
        input.set_key(Key::Up, true);
        input.consume_edges();
        assert!(input.is_held(Key::Up));
        assert!(!input.was_pressed(Key::Up));
        input.set_key(Key::Up, false);
        assert!(!input.is_held(Key::Up));
        input.set_key(Key::Action, true);
        input.clear_all();
        assert!(!input.is_held(Key::Action));
        assert!(!input.was_pressed(Key::Action));

        let mut t: Trail<3> = Trail::default();
        t.push(1.0, 2.0);
        t.push(3.0, 4.0);
        t.push(5.0, 6.0);
        t.push(7.0, 8.0);
        let pts: Vec<_> = t.iter().collect();
        assert_eq!(pts, vec![(3.0, 4.0), (5.0, 6.0), (7.0, 8.0)]);
        t.clear();
        assert_eq!(t.iter().count(), 0);

        assert_eq!(parse_css_color("#1a2B3c"), Some(Rgb(26, 43, 60)));
        assert_eq!(parse_css_color("#abc"), Some(Rgb(170, 187, 204)));
        assert_eq!(parse_css_color("rgb(12, 34, 56)"), Some(Rgb(12, 34, 56)));
        assert_eq!(parse_css_color("rgba(1, 2, 3, 0.5)"), Some(Rgb(1, 2, 3)));
        assert_eq!(parse_css_color("#12345"), None);
        assert_eq!(parse_css_color("#gggggg"), None);
        assert_eq!(parse_css_color("hsl(0,0%,0%)"), None);

        let pal = Palette::default();
        assert_eq!(pal.accent.css_rgb(), "rgb(240,185,40)");
        assert_eq!(pal.accent.css_rgba(0.5), "rgba(240,185,40,0.50)");
        assert_eq!(fmt_fixed1(-12.34), "-12.3");
        assert_eq!(fmt_fixed2(-1.25), "-1.25");
        assert_eq!(fmt_sci1(0.0), "0.0e0");
        assert_eq!(fmt_sci1(250.0), "2.5e2");
        assert_eq!(fmt_sci1(0.0025), "2.5e-3");
        assert_eq!(fmt_sci1(9.99), "1.0e1");

        let (pw, ph, sc) = bounded_canvas_dims(640.0, 360.0, 2.0);
        assert_eq!((pw, ph), (1280, 720));
        assert!((sc - 2.0).abs() < 1e-6);
        let (fw, fh, _) = bounded_canvas_dims(f64::NAN, 10.0, f64::NAN);
        assert_eq!((fw, fh), (640, 360));

        let mut sparks = Vec::new();
        spawn_sparks(&mut sparks, 100.0, 100.0, &mut rng, 52, 90.0);
        assert_eq!(sparks.len(), 48);
        step_sparks(&mut sparks, 0.15);
        assert_eq!(sparks.len(), 48);
        step_sparks(&mut sparks, 0.20);
        assert!(sparks.is_empty());
    }

    #[test]
    fn drag_tracker_and_isolated_mask_work() {
        let mut dt = DragTracker::default();
        assert_eq!(dt.update(1, 0.0, 0.0, DragAxes::Vertical), None);
        assert!(dt.begin(1, 100.0, 100.0));
        assert_eq!(dt.update(2, 120.0, 120.0, DragAxes::Cardinal2D), None);
        assert_eq!(dt.update(1, 104.0, 104.0, DragAxes::Vertical), None);
        assert_eq!(dt.update(1, 104.0, 104.0, DragAxes::Horizontal), None);
        assert_eq!(dt.update(1, 104.0, 104.0, DragAxes::Cardinal2D), None);
        let d_right = dt.update(1, 140.0, 100.0, DragAxes::Horizontal).unwrap();
        assert!(d_right.right && !d_right.left && !d_right.up && !d_right.down);
        let d_rev = dt.update(1, 100.0, 100.0, DragAxes::Horizontal).unwrap();
        assert!(d_rev.left && !d_rev.right);
        assert!(!dt.end(2));
        assert!(dt.end(1));
        assert!(dt.begin(3, 50.0, 50.0));
        let d_down = dt.update(3, 50.0, 90.0, DragAxes::Vertical).unwrap();
        assert!(d_down.down && !d_down.up);
        let d_up = dt.update(3, 50.0, 50.0, DragAxes::Vertical).unwrap();
        assert!(d_up.up && !d_up.down);
        assert!(!dt.begin(4, 10.0, 10.0));
        assert!(!dt.end(4));
        assert!(dt.update(3, 50.0, 20.0, DragAxes::Vertical).is_some());
        assert_eq!(dt.clear(), Some(3));
        assert_eq!(dt.clear(), None);
        assert!(!dt.end(3));
        assert!(dt.begin(5, 100.0, 100.0));
        let d_2d = dt.update(5, 125.0, 130.0, DragAxes::Cardinal2D).unwrap();
        assert!(d_2d.right && d_2d.down);
        assert!(dt.end(5));

        let mut isolated = InputState::default();
        isolated.set_key(Key::Left, true);
        isolated.set_drag_dirs(DragDirs {
            left: true,
            right: true,
            up: true,
            down: true,
        });
        assert!(isolated.is_held(Key::Left) && isolated.is_held(Key::Right));
        assert!(isolated.is_held(Key::Up) && isolated.is_held(Key::Down));
        isolated.set_drag_dirs(DragDirs::default());
        assert!(isolated.is_held(Key::Left));
        assert!(!isolated.is_held(Key::Up) && !isolated.is_held(Key::Right));
    }

    #[test]
    fn explicit_canvas_dims_match_hand_derived_sizes() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let (w, h, s) = explicit_canvas_dims(1920.0, 1080.0, 1.0);
        assert_eq!((w, h), (1920, 1080));
        assert!(close(s, 1.0));
        // dpr 2 wants 3840x2160; the 2560x1440 cap gives scale 4/3.
        let (w, h, s) = explicit_canvas_dims(1920.0, 1080.0, 2.0);
        assert_eq!((w, h), (2560, 1440));
        assert!(close(s, 4.0 / 3.0));
        // 3840x2160 at dpr 1 is capped to 2560x1440 (scale 2/3).
        let (w, h, s) = explicit_canvas_dims(3840.0, 2160.0, 1.0);
        assert_eq!((w, h), (2560, 1440));
        assert!(close(s, 2.0 / 3.0));
        // Portrait: height 1920 is capped to 1440, scale 0.75.
        let (w, h, s) = explicit_canvas_dims(1080.0, 1920.0, 1.0);
        assert_eq!((w, h), (1080, 1440));
        assert!(close(s, 0.75));
        // Below the 64 px floor: 40x40 is raised to 64x64 (scale 1.6).
        let (w, h, s) = explicit_canvas_dims(40.0, 40.0, 1.0);
        assert_eq!((w, h), (64, 64));
        assert!(close(s, 1.6));
        let (w, h, s) = explicit_canvas_dims(640.0, 360.0, 1.5);
        assert_eq!((w, h), (960, 540));
        assert!(close(s, 1.5));
    }
}

#[cfg(test)]
mod drag_deadzone_pins {
    use super::*;

    #[test]
    fn is_engaged_deadzone_boundary_pins() {
        let dt = DragTracker::default();
        assert!(!dt.is_engaged(9.6, 0.0, DragAxes::Horizontal));
        assert!(dt.is_engaged(10.4, 0.0, DragAxes::Horizontal));
        assert!(!dt.is_engaged(0.0, 9.6, DragAxes::Vertical));
        assert!(dt.is_engaged(0.0, 10.4, DragAxes::Vertical));
    }
}

#[cfg(test)]
mod clamp_trail_lag_pins {
    use super::*;

    #[test]
    fn clamp_trail_upper_at_and_under_lag_do_not_move() {
        let mut at_lag = 0.0_f64;
        DragTracker::clamp_trail(&mut at_lag, 18.0);
        assert!(at_lag.abs() < 1e-9);
        let mut under_lag = 0.0_f64;
        DragTracker::clamp_trail(&mut under_lag, 17.5);
        assert!(under_lag.abs() < 1e-9);
        let mut shifted = 100.0_f64;
        DragTracker::clamp_trail(&mut shifted, 117.5);
        assert!((shifted - 100.0).abs() < 1e-9);
    }

    #[test]
    fn clamp_trail_upper_one_step_over_lag_moves_anchor_to_pos_minus_18() {
        let mut anchor = 0.0_f64;
        DragTracker::clamp_trail(&mut anchor, 18.5);
        assert!((anchor - 0.5).abs() < 1e-9);
        let mut shifted = 100.0_f64;
        DragTracker::clamp_trail(&mut shifted, 118.5);
        assert!((shifted - 100.5).abs() < 1e-9);
    }

    #[test]
    fn clamp_trail_lower_at_and_under_lag_do_not_move() {
        let mut at_lag = 0.0_f64;
        DragTracker::clamp_trail(&mut at_lag, -18.0);
        assert!(at_lag.abs() < 1e-9);
        let mut under_lag = 0.0_f64;
        DragTracker::clamp_trail(&mut under_lag, -17.5);
        assert!(under_lag.abs() < 1e-9);
        let mut shifted = 100.0_f64;
        DragTracker::clamp_trail(&mut shifted, 82.5);
        assert!((shifted - 100.0).abs() < 1e-9);
    }

    #[test]
    fn clamp_trail_lower_one_step_over_lag_moves_anchor_to_pos_plus_18() {
        let mut anchor = 0.0_f64;
        DragTracker::clamp_trail(&mut anchor, -18.5);
        assert!((anchor + 0.5).abs() < 1e-9);
    }
}
