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
        match self {
            Self::Up => 1 << 0,
            Self::Down => 1 << 1,
            Self::Left => 1 << 2,
            Self::Right => 1 << 3,
            Self::Action => 1 << 4,
            Self::AltAction => 1 << 5,
        }
    }

    /// Map a `KeyboardEvent.key` string into a logical game input.
    pub fn from_dom_key(key: &str) -> Option<Self> {
        match key {
            "ArrowUp" | "w" | "W" => Some(Self::Up),
            "ArrowDown" | "s" | "S" => Some(Self::Down),
            "ArrowLeft" | "a" | "A" => Some(Self::Left),
            "ArrowRight" | "d" | "D" => Some(Self::Right),
            " " | "Spacebar" => Some(Self::Action),
            "z" | "Z" => Some(Self::AltAction),
            _ => None,
        }
    }
}

/// Keyboard state with continuous held bitmask + single-step edge triggers.
#[derive(Clone, Copy, Debug, Default)]
pub struct InputState {
    held: u8,
    just_pressed: u8,
}

impl InputState {
    pub fn set_key(&mut self, key: Key, down: bool) {
        let b = key.bit();
        if down {
            if self.held & b == 0 {
                self.just_pressed |= b;
            }
            self.held |= b;
        } else {
            self.held &= !b;
        }
    }

    pub fn is_held(self, key: Key) -> bool {
        self.held & key.bit() != 0
    }

    pub fn was_pressed(self, key: Key) -> bool {
        self.just_pressed & key.bit() != 0
    }

    pub fn consume_edges(&mut self) {
        self.just_pressed = 0;
    }

    pub fn clear_all(&mut self) {
        self.held = 0;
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
        }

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
}
