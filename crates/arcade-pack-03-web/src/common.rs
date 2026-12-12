//! Shared primitives: PRNG, input/drag state, flat key=value parser, base64url, colors, and HiDPI sizing.

pub const ARENA_W: f64 = 640.0;
pub const ARENA_H: f64 = 360.0;

/// Supported presets in `arcade-pack-03`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GamePreset {
    Grid2048,
    Minesweeper2d,
    TowerDefense2d,
}

impl GamePreset {
    /// Parse `data-sim-preset` attribute.
    pub fn from_attr(s: &str) -> Option<Self> {
        match s.trim() {
            "grid_2048" => Some(Self::Grid2048),
            "minesweeper_2d" => Some(Self::Minesweeper2d),
            "tower_defense_2d" => Some(Self::TowerDefense2d),
            _ => None,
        }
    }

    /// Canonical deterministic seed.
    pub fn default_seed(self) -> u64 {
        match self {
            Self::Grid2048 => 8014,
            Self::Minesweeper2d => 8015,
            Self::TowerDefense2d => 8016,
        }
    }

    /// Short uppercase title rendered in the canvas HUD.
    pub fn hud_title(self) -> &'static str {
        match self {
            Self::Grid2048 => "2048 MERGE GRID",
            Self::Minesweeper2d => "MINESWEEPER LOGIC",
            Self::TowerDefense2d => "TOWER DEFENSE PATHING",
        }
    }

    /// Direct canvas drag axes supported on touch devices.
    pub fn drag_axes(self) -> DragAxes {
        match self {
            Self::Grid2048 | Self::Minesweeper2d | Self::TowerDefense2d => DragAxes::Cardinal2D,
        }
    }
}

/// Active swipe/drag axes for direct canvas touch interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragAxes {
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

/// Trailing-anchor pointer drag tracker for touch canvas steering.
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

    fn clamp_trail(anchor: &mut f64, pos: f64) {
        *anchor = anchor.clamp(pos - Self::TRAIL_LAG, pos + Self::TRAIL_LAG);
    }

    pub fn update(&mut self, pointer_id: i32, x: f64, y: f64, _axes: DragAxes) -> Option<DragDirs> {
        if self.pointer_id != Some(pointer_id) {
            return None;
        }
        let dx = x - self.anchor_x;
        let dy = y - self.anchor_y;
        if !self.engaged && dx.abs() < Self::DEADZONE && dy.abs() < Self::DEADZONE {
            return None;
        }
        self.engaged = true;
        Self::clamp_trail(&mut self.anchor_x, x);
        Self::clamp_trail(&mut self.anchor_y, y);
        let dx = x - self.anchor_x;
        let dy = y - self.anchor_y;
        Some(DragDirs {
            left: dx <= -Self::DEADZONE,
            right: dx >= Self::DEADZONE,
            up: dy <= -Self::DEADZONE,
            down: dy >= Self::DEADZONE,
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
}

/// Logical game keys mapped from DOM keyboard and touch D-pad events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Action,
    Flag,
    Upgrade,
}

impl Key {
    fn bit(self) -> u8 {
        match self {
            Self::Up => 1 << 0,
            Self::Down => 1 << 1,
            Self::Left => 1 << 2,
            Self::Right => 1 << 3,
            Self::Action => 1 << 4,
            Self::Flag => 1 << 5,
            Self::Upgrade => 1 << 6,
        }
    }

    /// Map a `KeyboardEvent.key` string into a logical game input.
    pub fn from_dom_key(key: &str) -> Option<Self> {
        const KEY_MAP: &[(&str, Key)] = &[
            ("ArrowUp", Key::Up),
            ("w", Key::Up),
            ("W", Key::Up),
            ("ArrowDown", Key::Down),
            ("s", Key::Down),
            ("S", Key::Down),
            ("ArrowLeft", Key::Left),
            ("a", Key::Left),
            ("A", Key::Left),
            ("ArrowRight", Key::Right),
            ("d", Key::Right),
            ("D", Key::Right),
            (" ", Key::Action),
            ("Spacebar", Key::Action),
            ("Space", Key::Action),
            ("f", Key::Flag),
            ("F", Key::Flag),
            ("u", Key::Upgrade),
            ("U", Key::Upgrade),
        ];
        KEY_MAP
            .iter()
            .find_map(|&(pat, k)| (pat == key).then_some(k))
    }
}

/// Keyboard state with held bitmask, isolated drag mask, and edge triggers.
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
            if self.held & b == 0 {
                self.just_pressed |= b;
            }
            self.held |= b;
        } else {
            self.held &= !b;
        }
    }

    pub fn set_drag_dirs(&mut self, dirs: DragDirs) {
        let mask = (u8::from(dirs.left) * Key::Left.bit())
            | (u8::from(dirs.right) * Key::Right.bit())
            | (u8::from(dirs.up) * Key::Up.bit())
            | (u8::from(dirs.down) * Key::Down.bit());
        self.just_pressed |= mask & !self.drag_mask;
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

/// RGB triple resolved at runtime from CSS custom properties.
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

/// Format finite `f64` to 2 decimal places without pulling `core::fmt::float`.
pub fn fmt_fixed2(val: f64) -> String {
    if !val.is_finite() {
        return "NaN".into();
    }
    let v = (val * 100.0).round() as i64;
    let a = v.unsigned_abs();
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", a / 100, a % 100)
}

/// Convert a finite non-negative integer-valued `f64` to `u32`.
pub fn f64_to_u32_exact(n: f64) -> Option<u32> {
    (n.is_finite() && n >= 0.0 && n <= f64::from(u32::MAX) && (n - n.round()).abs() < 1e-9)
        .then_some(n.round() as u32)
}

/// Convert a finite integer-valued `f64` to `i32`.
pub fn f64_to_i32_exact(n: f64) -> Option<i32> {
    (n.is_finite()
        && n >= f64::from(i32::MIN)
        && n <= f64::from(i32::MAX)
        && (n - n.round()).abs() < 1e-9)
        .then_some(n.round() as i32)
}

/// Quantize a finite `f64` to 2 decimal places.
pub fn quantize_2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Clamp finite `v` to `[lo, hi]` quantized to 2 decimals, or return `fallback` on non-finite.
pub fn clamp_f64_or(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    quantize_2(if v.is_finite() {
        v.max(lo).min(hi)
    } else {
        fallback
    })
}

/// Check that `val` is finite and within `[lo, hi]`, returning an ASCII reason on failure.
pub fn check_param_range(name: &str, val: f64, lo: f64, hi: f64) -> Result<(), String> {
    if !val.is_finite() || !(lo..=hi).contains(&val) {
        return Err(format!(
            "{name}={} out of [{}, {}]",
            fmt_fixed2(val),
            fmt_fixed2(lo),
            fmt_fixed2(hi)
        ));
    }
    Ok(())
}

fn parse_mantissa(rest: &[u8]) -> Option<f64> {
    if rest.is_empty() {
        return None;
    }
    let mut val = 0.0_f64;
    let mut frac_div = 1.0_f64;
    let mut seen_dot = false;
    let mut digits = 0usize;
    for &b in rest {
        if b == b'.' && !seen_dot {
            seen_dot = true;
            continue;
        }
        if !b.is_ascii_digit() {
            return None;
        }
        val = val * 10.0 + f64::from(b - b'0');
        frac_div *= if seen_dot { 10.0 } else { 1.0 };
        digits += 1;
    }
    (digits > 0).then_some(val / frac_div)
}

/// Parse a finite decimal number without pulling std float parser tables.
pub fn parse_f64_decimal(raw: &str) -> Option<f64> {
    let s = raw.trim().as_bytes();
    let (sign, rest) = match s.first()? {
        b'-' => (-1.0, &s[1..]),
        b'+' => (1.0, &s[1..]),
        _ => (1.0, s),
    };
    let out = sign * parse_mantissa(rest)?;
    out.is_finite().then_some(out)
}

fn parse_kv_line(idx: usize, line: &str) -> Result<Option<(String, String)>, String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(None);
    }
    let (k, v) = trimmed
        .split_once('=')
        .ok_or_else(|| format!("line {}: missing '='", idx + 1))?;
    let (key, val) = (k.trim(), v.trim());
    if key.is_empty() || val.is_empty() {
        return Err(format!("line {}: empty key or value", idx + 1));
    }
    Ok(Some((key.to_string(), val.to_string())))
}

pub const MAX_SPEC_BYTES: usize = 4096;
pub const MAX_KV_PAIRS: usize = 32;

/// Zero-dependency flat `key=value` parser refusing malformed lines or duplicate keys.
pub fn parse_kv_pairs(raw: &str) -> Result<Vec<(String, String)>, String> {
    if raw.len() > MAX_SPEC_BYTES {
        return Err(format!("spec exceeds {MAX_SPEC_BYTES} bytes"));
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let Some((key, val)) = parse_kv_line(idx, line)? else {
            continue;
        };
        if out.iter().any(|(ek, _)| ek == &key) {
            return Err(format!("duplicate key '{key}'"));
        }
        if out.len() >= MAX_KV_PAIRS {
            return Err(format!("too many key=value pairs (max {MAX_KV_PAIRS})"));
        }
        out.push((key, val));
    }
    Ok(out)
}

const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64url_val(b: u8) -> Option<u8> {
    B64URL.iter().position(|&c| c == b).map(|i| i as u8)
}

/// Encode bytes using unpadded RFC 4648 base64url.
pub fn base64url_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64URL[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64URL[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64URL[((n >> 6) & 0x3f) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(B64URL[(n & 0x3f) as usize] as char);
        }
    }
    out
}

/// Decode unpadded RFC 4648 base64url bytes, returning `None` on malformed input.
pub fn base64url_decode(encoded: &str) -> Option<Vec<u8>> {
    let bytes = encoded.as_bytes();
    if bytes.len() > MAX_SPEC_BYTES * 2 || bytes.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    for chunk in bytes.chunks(4) {
        let v0 = u32::from(b64url_val(chunk[0])?);
        let v1 = u32::from(b64url_val(chunk[1])?);
        let v2 = if chunk.len() > 2 {
            u32::from(b64url_val(chunk[2])?)
        } else {
            0
        };
        let v3 = if chunk.len() > 3 {
            u32::from(b64url_val(chunk[3])?)
        } else {
            0
        };
        let n = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((n >> 16) & 0xff) as u8);
        if chunk.len() > 2 {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if chunk.len() > 3 {
            out.push((n & 0xff) as u8);
        }
    }
    Some(out)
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
            bg_ground: Rgb(10, 10, 10),
            bg_surface: Rgb(16, 16, 16),
            border_subtle: Rgb(46, 43, 36),
            text_primary: Rgb(235, 231, 221),
            text_muted: Rgb(154, 149, 138),
            accent: Rgb(255, 176, 0),
            green: Rgb(107, 217, 104),
            blue: Rgb(124, 196, 255),
            coral: Rgb(255, 93, 59),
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
    fn preset_rng_input_and_drag_helpers_work() {
        assert_eq!(
            GamePreset::from_attr("grid_2048"),
            Some(GamePreset::Grid2048)
        );
        assert_eq!(
            GamePreset::from_attr("minesweeper_2d"),
            Some(GamePreset::Minesweeper2d)
        );
        assert_eq!(
            GamePreset::from_attr("tower_defense_2d"),
            Some(GamePreset::TowerDefense2d)
        );
        assert_eq!(GamePreset::from_attr("unknown"), None);
        assert_eq!(GamePreset::Grid2048.default_seed(), 8014);
        assert_eq!(GamePreset::Minesweeper2d.default_seed(), 8015);
        assert_eq!(GamePreset::TowerDefense2d.default_seed(), 8016);
        assert_eq!(GamePreset::Grid2048.hud_title(), "2048 MERGE GRID");
        assert_eq!(GamePreset::Minesweeper2d.hud_title(), "MINESWEEPER LOGIC");
        assert_eq!(
            GamePreset::TowerDefense2d.hud_title(),
            "TOWER DEFENSE PATHING"
        );
        assert_eq!(GamePreset::Grid2048.drag_axes(), DragAxes::Cardinal2D);
        assert_eq!(GamePreset::Minesweeper2d.drag_axes(), DragAxes::Cardinal2D);
        assert_eq!(GamePreset::TowerDefense2d.drag_axes(), DragAxes::Cardinal2D);

        let mut rng = Rng::new(42);
        let a = rng.next_f64();
        assert!((0.0..1.0).contains(&a));

        assert_eq!(Key::from_dom_key("ArrowUp"), Some(Key::Up));
        assert_eq!(Key::from_dom_key("s"), Some(Key::Down));
        assert_eq!(Key::from_dom_key("a"), Some(Key::Left));
        assert_eq!(Key::from_dom_key("d"), Some(Key::Right));
        assert_eq!(Key::from_dom_key(" "), Some(Key::Action));
        assert_eq!(Key::from_dom_key("Space"), Some(Key::Action));
        assert_eq!(Key::from_dom_key("f"), Some(Key::Flag));
        assert_eq!(Key::from_dom_key("F"), Some(Key::Flag));
        assert_eq!(Key::from_dom_key("u"), Some(Key::Upgrade));
        assert_eq!(Key::from_dom_key("U"), Some(Key::Upgrade));
        assert_eq!(Key::from_dom_key("Escape"), None);

        let mut input = InputState::default();
        input.set_key(Key::Up, true);
        assert!(input.is_held(Key::Up));
        assert!(input.was_pressed(Key::Up));
        input.set_key(Key::Up, true);
        input.consume_edges();
        assert!(!input.was_pressed(Key::Up));
        input.set_key(Key::Up, false);
        assert!(!input.is_held(Key::Up));
        input.set_drag_dirs(DragDirs {
            left: true,
            right: true,
            up: true,
            down: true,
        });
        assert!(input.was_pressed(Key::Left));
        input.clear_all();
        assert!(!input.is_held(Key::Left));

        let mut dt = DragTracker::default();
        assert_eq!(dt.update(1, 0.0, 0.0, DragAxes::Cardinal2D), None);
        assert!(dt.begin(1, 100.0, 100.0));
        assert!(!dt.begin(2, 100.0, 100.0));
        assert_eq!(dt.update(2, 120.0, 120.0, DragAxes::Cardinal2D), None);
        assert_eq!(dt.update(1, 104.0, 104.0, DragAxes::Cardinal2D), None);
        let d = dt.update(1, 140.0, 140.0, DragAxes::Cardinal2D).unwrap();
        assert!(d.right && d.down);
        let d_back = dt.update(1, 100.0, 100.0, DragAxes::Cardinal2D).unwrap();
        assert!(d_back.left && d_back.up);
        assert!(!dt.end(2));
        assert!(dt.end(1));
        assert!(!dt.end(1));
        assert!(dt.begin(3, 10.0, 10.0));
        assert_eq!(dt.clear(), Some(3));
        assert_eq!(dt.clear(), None);
    }

    #[test]
    fn formatting_parsing_kv_base64url_colors_and_dims_work() {
        assert_eq!(fmt_fixed2(-1.234), "-1.23");
        assert_eq!(fmt_fixed2(2.4), "2.40");
        assert_eq!(fmt_fixed2(f64::NAN), "NaN");
        assert_eq!(f64_to_u32_exact(3.0), Some(3));
        assert_eq!(f64_to_u32_exact(-1.0), None);
        assert_eq!(f64_to_i32_exact(-2.0), Some(-2));
        assert_eq!(f64_to_i32_exact(1.5), None);
        assert_eq!(clamp_f64_or(f64::NAN, 1.0, 5.0, 2.5), 2.5);
        assert_eq!(clamp_f64_or(9.0, 1.0, 5.0, 2.5), 5.0);
        assert!(check_param_range("x", 2.0, 1.0, 5.0).is_ok());
        assert!(check_param_range("x", 9.0, 1.0, 5.0).is_err());

        assert_eq!(parse_f64_decimal("2.40"), Some(2.4));
        assert_eq!(parse_f64_decimal("-0.5"), Some(-0.5));
        assert_eq!(parse_f64_decimal("+3"), Some(3.0));
        assert_eq!(parse_f64_decimal(""), None);
        assert_eq!(parse_f64_decimal("-"), None);
        assert_eq!(parse_f64_decimal("."), None);
        assert_eq!(parse_f64_decimal("1.2.3"), None);

        let kv = parse_kv_pairs("# comment\n\nspawn_base = 2\nmerge_ratio=2\n").unwrap();
        assert_eq!(kv.len(), 2);
        assert!(parse_kv_pairs("badline").is_err());
        assert!(parse_kv_pairs("=1").is_err());
        assert!(parse_kv_pairs("a=").is_err());
        assert!(parse_kv_pairs("a=1\na=2").is_err());
        let big = "k=1\n".repeat(1200);
        assert!(parse_kv_pairs(&big).is_err());
        let many_keys: String = (0..=MAX_KV_PAIRS).map(|i| format!("k{i}=1\n")).collect();
        assert!(parse_kv_pairs(&many_keys).is_err());

        let mut act = InputState::default();
        act.set_key(Key::Action, true);
        assert!(act.was_pressed(Key::Action));
        act.set_key(Key::Flag, true);
        assert!(act.was_pressed(Key::Flag));
        for sample in [
            b"" as &[u8],
            b"a",
            b"ab",
            b"abc",
            b"\xfb\xff",
            b"merge_ratio=2\n",
        ] {
            let enc = base64url_encode(sample);
            assert_eq!(base64url_decode(&enc).as_deref(), Some(sample));
        }
        assert_eq!(base64url_decode("a"), None);
        assert_eq!(base64url_decode("ab!d"), None);
        assert_eq!(base64url_decode("abc="), None);
        let too_long_b64 = "A".repeat(MAX_SPEC_BYTES * 2 + 4);
        assert_eq!(base64url_decode(&too_long_b64), None);

        let pal = Palette::default();
        assert_eq!(pal.accent.css_rgb(), "rgb(255,176,0)");
        assert_eq!(pal.accent.css_rgba(0.5), "rgba(255,176,0,0.50)");
        assert_eq!(parse_css_color("#ffb000"), Some(Rgb(255, 176, 0)));
        assert_eq!(parse_css_color("#FFB000"), Some(Rgb(255, 176, 0)));
        assert_eq!(parse_css_color("#f80"), Some(Rgb(255, 136, 0)));
        assert_eq!(parse_css_color("#0a0a0aff"), Some(Rgb(10, 10, 10)));
        assert_eq!(parse_css_color("#12"), None);
        assert_eq!(parse_css_color("#gggggg"), None);
        assert_eq!(parse_css_color("rgb(10, 20, 30)"), Some(Rgb(10, 20, 30)));
        assert_eq!(
            parse_css_color("rgba(10, 20, 30, 0.5)"),
            Some(Rgb(10, 20, 30))
        );
        assert_eq!(parse_css_color("hsl(0,0%,0%)"), None);

        let (pw, ph, _) = bounded_canvas_dims(640.0, 360.0, 2.0);
        assert_eq!((pw, ph), (1280, 720));
        let (fw, fh, _) = bounded_canvas_dims(f64::NAN, 10.0, f64::NAN);
        assert_eq!((fw, fh), (640, 360));
    }
}

#[cfg(test)]
mod trail_lag_pin_756 {
    use super::*;

    #[test]
    fn clamp_trail_pins_trail_lag_at_18() {
        let mut above = 118.72;
        DragTracker::clamp_trail(&mut above, 100.0);
        assert!((above - 118.0).abs() < 1e-9);

        let mut inside = 117.28;
        DragTracker::clamp_trail(&mut inside, 100.0);
        assert!((inside - 117.28).abs() < 1e-9);
    }
}

#[cfg(test)]
mod css_floor_807 {
    use super::*;

    #[test]
    fn bounded_canvas_dims_pins_css_floor_at_32() {
        let (rej_w, rej_h, rej_scale) = bounded_canvas_dims(31.5, 360.0, 2.0);
        assert_eq!((rej_w, rej_h), (1280, 720));
        assert!((rej_scale - 2.0).abs() < 1e-9);

        let (acc_w, acc_h, acc_scale) = bounded_canvas_dims(32.5, 360.0, 2.0);
        assert_eq!((acc_w, acc_h), (65, 720));
        assert!((acc_scale - 2.0).abs() < 1e-9);

        let (eq_w, eq_h, eq_scale) = bounded_canvas_dims(32.0, 360.0, 2.0);
        assert_eq!((eq_w, eq_h), (64, 720));
        assert!((eq_scale - 2.0).abs() < 1e-9);
    }
}
