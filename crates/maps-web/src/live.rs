//! Deterministic `2000..2024` time-lapse delta replay (`0xD1` binary frame codec),
//! strict loopback-only `?ws=` validator, and canonical URL hash codec.

/// Binary delta frame magic byte (`0xD1`).
pub const DELTA_MAGIC: u8 = 0xD1;
/// Hard cap on incoming WebSocket binary frame size (`256 KiB`).
pub const MAX_FRAME_BYTES: usize = 262_144;
/// Maximum hex cell index count allowed in a single delta frame.
pub const MAX_CELLS: usize = 4807;
/// Inclusive first and last atlas years.
pub const YEAR_MIN: u16 = 2000;
pub const YEAR_MAX: u16 = 2024;
/// Number of supported lenses (`0..8`).
pub const LENS_COUNT: u8 = 8;

/// Errors returned by the `0xD1` binary delta frame decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    TooLarge,
    Truncated,
    BadMagic,
    TooManyUpdates,
    CellOutOfRange,
    InfiniteValue,
}

/// Decoded `0xD1` delta frame carrying sparse `(cell_idx, value)` updates.
/// `f32::NAN` is explicitly permitted as `NO_DATA`; `±Inf` is rejected.
#[derive(Debug, Clone, PartialEq)]
pub struct DeltaFrame {
    pub lens_id: u8,
    pub year: u16,
    pub updates: Vec<(u16, f32)>,
}

/// Encode a `DeltaFrame` into the compact `0xD1` wire format.
pub fn encode_delta_frame(frame: &DeltaFrame) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + frame.updates.len() * 6);
    out.push(DELTA_MAGIC);
    out.push(frame.lens_id);
    out.extend_from_slice(&frame.year.to_le_bytes());
    out.extend_from_slice(&(frame.updates.len() as u16).to_le_bytes());
    for &(cell, val) in &frame.updates {
        out.extend_from_slice(&cell.to_le_bytes());
        out.extend_from_slice(&val.to_le_bytes());
    }
    out
}

fn decode_delta_entry(chunk: &[u8]) -> Result<(u16, f32), FrameError> {
    let cell = u16::from_le_bytes([chunk[0], chunk[1]]);
    if usize::from(cell) >= MAX_CELLS {
        return Err(FrameError::CellOutOfRange);
    }
    let val = f32::from_le_bytes([chunk[2], chunk[3], chunk[4], chunk[5]]);
    if val.is_infinite() {
        return Err(FrameError::InfiniteValue);
    }
    Ok((cell, val))
}

/// Decode and validate a `0xD1` binary delta frame.
pub fn decode_delta_frame(bytes: &[u8]) -> Result<DeltaFrame, FrameError> {
    if bytes.len() > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge);
    }
    if bytes.len() < 6 {
        return Err(FrameError::Truncated);
    }
    if bytes[0] != DELTA_MAGIC {
        return Err(FrameError::BadMagic);
    }
    let lens_id = bytes[1];
    let year = u16::from_le_bytes([bytes[2], bytes[3]]);
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    if count > MAX_CELLS {
        return Err(FrameError::TooManyUpdates);
    }
    if bytes.len() != 6 + count * 6 {
        return Err(FrameError::Truncated);
    }
    let mut updates = Vec::with_capacity(count);
    for chunk in bytes[6..].as_chunks::<6>().0 {
        updates.push(decode_delta_entry(chunk)?);
    }
    Ok(DeltaFrame {
        lens_id,
        year,
        updates,
    })
}

/// Connection status pill text for the live feed badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedStatus {
    OfflineStatic,
    Connecting,
    ConnectedLoopback,
    RejectedRemote,
}

impl FeedStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::OfflineStatic => "Offline: static bundle",
            Self::Connecting => "Connecting loopback feed...",
            Self::ConnectedLoopback => "Live: loopback feed",
            Self::RejectedRemote => "Offline: static bundle (remote ?ws= blocked)",
        }
    }
}

/// Deterministic `2000..2024` time-lapse playback controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveState {
    pub year: u16,
    pub playing: bool,
    pub status: FeedStatus,
}

impl Default for LiveState {
    fn default() -> Self {
        Self {
            year: YEAR_MAX,
            playing: false,
            status: FeedStatus::OfflineStatic,
        }
    }
}

impl LiveState {
    pub fn set_year(&mut self, year: u16) {
        self.year = year.clamp(YEAR_MIN, YEAR_MAX);
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
    }

    /// Advance by one year (wrapping `2024 -> 2000`) and return the new year.
    pub fn step_year(&mut self) -> u16 {
        self.year = if self.year >= YEAR_MAX {
            YEAR_MIN
        } else {
            self.year + 1
        };
        self.year
    }

    /// Apply a decoded `DeltaFrame` into a pre-allocated working slice.
    pub fn apply_frame(frame: &DeltaFrame, target: &mut [f32]) -> usize {
        let mut applied = 0usize;
        for &(cell, val) in &frame.updates {
            let idx = usize::from(cell);
            if idx < target.len() {
                target[idx] = val;
                applied += 1;
            }
        }
        applied
    }
}

/// Errors returned by the strict loopback-only `?ws=` validator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WsUrlError {
    BadScheme,
    ContainsCredentials,
    ControlOrWhitespace,
    NotLoopbackHost,
    InvalidPort,
    InvalidPath,
}

fn validate_loopback_authority(authority: &str) -> Result<(), WsUrlError> {
    if authority.contains('@') {
        return Err(WsUrlError::ContainsCredentials);
    }
    let (host, port_str) = match authority.strip_prefix("[::1]:") {
        Some(after) => ("[::1]", after),
        None => authority.split_once(':').ok_or(WsUrlError::InvalidPort)?,
    };
    if !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
        return Err(WsUrlError::NotLoopbackHost);
    }
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(WsUrlError::InvalidPort);
    }
    let port: u16 = port_str.parse().map_err(|_| WsUrlError::InvalidPort)?;
    if port == 0 {
        return Err(WsUrlError::InvalidPort);
    }
    Ok(())
}

/// Validate that a `?ws=` URL is strictly loopback (`ws://127.0.0.1:<port>/map/feed/...`,
/// `ws://localhost:<port>/map/feed/...`, or `ws://[::1]:<port>/map/feed/...`).
pub fn validate_ws_url(raw: &str) -> Result<String, WsUrlError> {
    if raw
        .bytes()
        .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(WsUrlError::ControlOrWhitespace);
    }
    let rest = raw.strip_prefix("ws://").ok_or(WsUrlError::BadScheme)?;
    let slash_pos = rest.find('/').ok_or(WsUrlError::InvalidPath)?;
    let (authority, path) = rest.split_at(slash_pos);
    validate_loopback_authority(authority)?;
    if !path.starts_with("/map/feed/") {
        return Err(WsUrlError::InvalidPath);
    }
    Ok(raw.to_string())
}

/// Canonical URL hash state (`#lens=...&year=...&state=...&at=...&dock=...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasHashState {
    pub lens: u8,
    pub year: u16,
    pub state_abbr: Option<[u8; 2]>,
    pub at_lat_e2: Option<i16>,
    pub at_lon_e2: Option<i16>,
    pub dock_open: bool,
}

impl Default for AtlasHashState {
    fn default() -> Self {
        Self {
            lens: 0,
            year: YEAR_MAX,
            state_abbr: None,
            at_lat_e2: None,
            at_lon_e2: None,
            dock_open: true,
        }
    }
}

impl AtlasHashState {
    /// Serialize into canonical `#lens=...&year=...&state=...&at=...&dock=...` format.
    pub fn encode(&self) -> String {
        let mut s = String::with_capacity(48);
        s.push_str("#lens=");
        push_u32(&mut s, u32::from(self.lens.min(LENS_COUNT - 1)));
        s.push_str("&year=");
        push_u32(&mut s, u32::from(self.year));
        if let Some(abbr) = self.state_abbr {
            s.push_str("&state=");
            s.push(char::from(abbr[0]));
            s.push(char::from(abbr[1]));
        }
        if let (Some(lat), Some(lon)) = (self.at_lat_e2, self.at_lon_e2) {
            s.push_str("&at=");
            push_e2(&mut s, lat);
            s.push(',');
            push_e2(&mut s, lon);
        }
        s.push_str(if self.dock_open { "&dock=1" } else { "&dock=0" });
        s
    }

    /// Parse and sanitize a URL hash string (invalid keys/values fall back safely).
    pub fn decode(raw: &str) -> Self {
        let mut out = Self::default();
        let trimmed = raw.trim().trim_start_matches('#');
        for part in trimmed.split('&') {
            if let Some((k, v)) = part.split_once('=') {
                out.apply_pair(k, v);
            }
        }
        out
    }

    fn apply_pair(&mut self, k: &str, v: &str) {
        match k {
            "lens" => self.apply_lens(v),
            "year" => self.apply_year(v),
            "dock" => self.dock_open = v != "0",
            _ => self.apply_geo_pair(k, v),
        }
    }

    fn apply_geo_pair(&mut self, k: &str, v: &str) {
        match k {
            "state" => self.apply_state(v),
            "at" => self.apply_at(v),
            _ => {}
        }
    }

    fn apply_lens(&mut self, v: &str) {
        if let Ok(idx) = v.parse::<u8>() {
            if idx < LENS_COUNT {
                self.lens = idx;
            }
        }
    }

    fn apply_year(&mut self, v: &str) {
        if let Ok(y) = v.parse::<u16>() {
            self.year = y.clamp(YEAR_MIN, YEAR_MAX);
        }
    }

    fn apply_state(&mut self, v: &str) {
        let b = v.as_bytes();
        if b.len() == 2 && b[0].is_ascii_alphabetic() && b[1].is_ascii_alphabetic() {
            self.state_abbr = Some([b[0].to_ascii_uppercase(), b[1].to_ascii_uppercase()]);
        }
    }

    fn apply_at(&mut self, v: &str) {
        if let Some((la, lo)) = v.split_once(',') {
            if let (Some(lat), Some(lon)) = (parse_coord_e2(la, 9_000), parse_coord_e2(lo, 18_000))
            {
                self.at_lat_e2 = Some(lat);
                self.at_lon_e2 = Some(lon);
            }
        }
    }
}

fn push_u32(out: &mut String, mut n: u32) {
    let mut buf = [0u8; 10];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for &b in &buf[i..] {
        out.push(char::from(b));
    }
}

fn push_e2(out: &mut String, v: i16) {
    if v < 0 {
        out.push('-');
    }
    let abs = v.unsigned_abs();
    push_u32(out, u32::from(abs / 100));
    out.push('.');
    let frac = abs % 100;
    out.push(char::from(b'0' + (frac / 10) as u8));
    out.push(char::from(b'0' + (frac % 10) as u8));
}

fn parse_frac_e2(frac_s: &str) -> Option<i32> {
    if !frac_s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let fb = frac_s.as_bytes();
    let d1 = fb.first().map_or(0, |&b| i32::from(b - b'0'));
    let d2 = fb.get(1).map_or(0, |&b| i32::from(b - b'0'));
    Some(d1 * 10 + d2)
}

fn parse_coord_e2(raw: &str, max_abs_e2: i32) -> Option<i16> {
    let (neg, body) = raw
        .strip_prefix('-')
        .map_or((false, raw), |rest| (true, rest));
    let (int_s, frac_s) = body.split_once('.').unwrap_or((body, ""));
    if int_s.is_empty() || !int_s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let int_part: i32 = int_s.parse().ok()?;
    let frac = parse_frac_e2(frac_s)?;
    let mag = int_part.checked_mul(100)?.checked_add(frac)?;
    if mag > max_abs_e2 {
        return None;
    }
    Some((if neg { -mag } else { mag }) as i16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_frame_codec_allows_nan_and_rejects_inf_and_malformed() {
        let frame = DeltaFrame {
            lens_id: 2,
            year: 2020,
            updates: vec![(0, 42.5), (10, f32::NAN)],
        };
        let bytes = encode_delta_frame(&frame);
        let decoded = decode_delta_frame(&bytes).expect("valid");
        assert_eq!(decoded.lens_id, 2);
        assert_eq!(decoded.year, 2020);
        assert_eq!(decoded.updates.len(), 2);
        assert!((decoded.updates[0].1 - 42.5).abs() < 1e-6);
        assert!(decoded.updates[1].1.is_nan());

        // Apply to target buffer (including out-of-range target index)
        let mut buf = [0.0_f32; 5];
        assert_eq!(LiveState::apply_frame(&decoded, &mut buf), 1);
        assert!((buf[0] - 42.5).abs() < 1e-6);

        // Reject > 256 KiB
        assert_eq!(
            decode_delta_frame(&vec![0u8; MAX_FRAME_BYTES + 1]),
            Err(FrameError::TooLarge)
        );
        // Reject short header
        assert_eq!(decode_delta_frame(&[0xD1, 0]), Err(FrameError::Truncated));
        // Reject bad magic
        assert_eq!(
            decode_delta_frame(&[0x00, 0, 0, 0, 0, 0]),
            Err(FrameError::BadMagic)
        );
        // Reject count > MAX_CELLS
        let mut too_many = vec![DELTA_MAGIC, 0, 0, 0];
        too_many.extend_from_slice(&(4808u16).to_le_bytes());
        assert_eq!(
            decode_delta_frame(&too_many),
            Err(FrameError::TooManyUpdates)
        );
        // Reject truncated body
        let mut trunc = bytes.clone();
        trunc.pop();
        assert_eq!(decode_delta_frame(&trunc), Err(FrameError::Truncated));
        // Reject cell_idx >= MAX_CELLS
        let bad_cell = encode_delta_frame(&DeltaFrame {
            lens_id: 0,
            year: 2024,
            updates: vec![(4807, 1.0)],
        });
        assert_eq!(
            decode_delta_frame(&bad_cell),
            Err(FrameError::CellOutOfRange)
        );
        // Reject +Inf and -Inf
        let inf_frame = encode_delta_frame(&DeltaFrame {
            lens_id: 0,
            year: 2024,
            updates: vec![(0, f32::INFINITY)],
        });
        assert_eq!(
            decode_delta_frame(&inf_frame),
            Err(FrameError::InfiniteValue)
        );
    }

    #[test]
    fn live_state_playback_and_status_labels() {
        let mut live = LiveState::default();
        assert_eq!(live.year, 2024);
        assert_eq!(live.step_year(), 2000);
        assert_eq!(live.step_year(), 2001);
        live.set_year(1990);
        assert_eq!(live.year, 2000);
        live.toggle_play();
        assert!(live.playing);
        assert!(FeedStatus::OfflineStatic.label().contains("Offline"));
        assert!(FeedStatus::Connecting.label().contains("Connecting"));
        assert!(FeedStatus::ConnectedLoopback.label().contains("loopback"));
        assert!(FeedStatus::RejectedRemote.label().contains("blocked"));
    }

    #[test]
    fn ws_url_validator_enforces_strict_loopback_only() {
        assert!(validate_ws_url("ws://127.0.0.1:8787/map/feed/v1").is_ok());
        assert!(validate_ws_url("ws://localhost:9000/map/feed/live").is_ok());
        assert!(validate_ws_url("ws://[::1]:8080/map/feed/stream").is_ok());

        assert_eq!(
            validate_ws_url("wss://example.com/map/feed/v1"),
            Err(WsUrlError::BadScheme)
        );
        assert_eq!(
            validate_ws_url("javascript:alert(1)"),
            Err(WsUrlError::BadScheme)
        );
        assert_eq!(
            validate_ws_url("ws://127.0.0.1:8080/map/feed/a b"),
            Err(WsUrlError::ControlOrWhitespace)
        );
        assert_eq!(
            validate_ws_url("ws://user:pass@127.0.0.1:8080/map/feed/v1"),
            Err(WsUrlError::ContainsCredentials)
        );
        assert_eq!(
            validate_ws_url("ws://evil.com:8080/map/feed/v1"),
            Err(WsUrlError::NotLoopbackHost)
        );
        assert_eq!(
            validate_ws_url("ws://127.0.0.1/map/feed/v1"),
            Err(WsUrlError::InvalidPort)
        );
        assert_eq!(
            validate_ws_url("ws://127.0.0.1:0/map/feed/v1"),
            Err(WsUrlError::InvalidPort)
        );
        assert_eq!(
            validate_ws_url("ws://127.0.0.1:+8080/map/feed/v1"),
            Err(WsUrlError::InvalidPort)
        );
        assert_eq!(
            validate_ws_url("ws://127.0.0.1:70000/map/feed/v1"),
            Err(WsUrlError::InvalidPort)
        );
        assert_eq!(
            validate_ws_url("ws://127.0.0.1:8080/other"),
            Err(WsUrlError::InvalidPath)
        );
        assert_eq!(
            validate_ws_url("ws://127.0.0.1:8080"),
            Err(WsUrlError::InvalidPath)
        );
    }

    #[test]
    fn hash_codec_roundtrip_and_sanitization() {
        let st = AtlasHashState {
            lens: 4,
            year: 2019,
            state_abbr: Some(*b"CA"),
            at_lat_e2: Some(3777),
            at_lon_e2: Some(-12242),
            dock_open: false,
        };
        let encoded = st.encode();
        assert_eq!(
            encoded,
            "#lens=4&year=2019&state=CA&at=37.77,-122.42&dock=0"
        );
        assert_eq!(AtlasHashState::decode(&encoded), st);

        // Default encode (no state, no at, dock=1)
        let def = AtlasHashState::default();
        assert_eq!(def.encode(), "#lens=0&year=2024&dock=1");

        // Sanitize garbage / out-of-range inputs
        let sanitized = AtlasHashState::decode(
            "#badtoken&lens=abc&lens=99&year=abc&year=1800&state=1!&at=nocomma&at=x,y&at=12.ab,0&at=999,0&unknown=1&dock=1",
        );
        assert_eq!(sanitized.lens, 0);
        assert_eq!(sanitized.year, 2000);
        assert_eq!(sanitized.state_abbr, None);
        assert_eq!(sanitized.at_lat_e2, None);
        assert!(sanitized.dock_open);

        // Integer-only coordinates without decimal point
        let int_at = AtlasHashState::decode("#at=40,-100");
        assert_eq!(int_at.at_lat_e2, Some(4000));
        assert_eq!(int_at.at_lon_e2, Some(-10000));
    }
}
