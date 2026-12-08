//! `sim-state-v1` canonical Preset-Delta codec, URL/file deflate-raw transport,
//! streaming inflate bomb guard, parameter clamping, and non-autorun script isolation.

use std::collections::BTreeMap;
use std::fmt;

use miniz_oxide::deflate::compress_to_vec;
use miniz_oxide::inflate::stream::{inflate, InflateState};
use miniz_oxide::{DataFormat, MZFlush, MZStatus};

use crate::hash::sha256;
use crate::product::ControlSpec;

/// Supported `sim-state-v1` schema version.
pub const SIM_STATE_SCHEMA_V1: u32 = 1;
/// Strictly enforced URL fragment byte ceiling (`< 2000 B`).
pub const MAX_URL_ENCODED_BYTES: usize = 2_000;
/// Streaming inflate cap for untrusted URL payloads (`64 KiB`).
pub const MAX_URL_INFLATE_BYTES: usize = 64 * 1024;
/// Streaming inflate cap for untrusted `.paimlsim` files (`1 MiB`).
pub const MAX_FILE_INFLATE_BYTES: usize = 1024 * 1024;
/// Raw encoded `.paimlsim` input ceiling checked BEFORE inflate (`2 MiB`).
pub const MAX_FILE_ENCODED_BYTES: usize = 2 * 1024 * 1024;
/// Binary header for `.paimlsim` overflow files.
pub const FILE_MAGIC: &[u8; 9] = b"PAIMLSIM\x01";

/// Structured contract violation error rendered as
/// `contract: sim-state-v1 FAIL <invariant> <observed>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractError {
    pub contract: &'static str,
    pub invariant: String,
    pub observed: String,
}

impl ContractError {
    #[must_use]
    pub fn state_fail(invariant: impl Into<String>, observed: impl Into<String>) -> Self {
        Self {
            contract: "sim-state-v1",
            invariant: invariant.into(),
            observed: observed.into(),
        }
    }

    #[must_use]
    pub fn new(
        contract: &'static str,
        invariant: impl Into<String>,
        observed: impl Into<String>,
    ) -> Self {
        Self {
            contract,
            invariant: invariant.into(),
            observed: observed.into(),
        }
    }
}

impl fmt::Display for ContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "contract: {} FAIL {} {}",
            self.contract, self.invariant, self.observed
        )
    }
}

impl std::error::Error for ContractError {}

/// Optional 3D camera pose persisted in `sim-state-v1`.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraState {
    pub pos: [f64; 3],
    pub target: [f64; 3],
    pub up: [f64; 3],
    pub fov: f64,
}

impl CameraState {
    fn normalized(&self) -> Result<Self, ContractError> {
        let mut out = self.clone();
        for v in out
            .pos
            .iter_mut()
            .chain(out.target.iter_mut())
            .chain(out.up.iter_mut())
        {
            *v = normalize_finite(*v)?;
        }
        out.fov = normalize_finite(out.fov)?;
        if out.fov <= 0.0 || out.fov >= 180.0 {
            return Err(ContractError::state_fail(
                "invalid_camera_fov",
                out.fov.to_string(),
            ));
        }
        Ok(out)
    }
}

/// Canonical Preset-Delta simulation state (`sim-state-v1`).
#[derive(Clone, Debug, PartialEq)]
pub struct SimStateV1 {
    pub schema: u32,
    pub page_id: String,
    pub preset_id: String,
    pub seed: u64,
    pub params: BTreeMap<String, f64>,
    pub camera: Option<CameraState>,
    pub patches: Option<BTreeMap<String, String>>,
    pub script: Option<String>,
    /// Runtime safety guard: ALWAYS `false` after decoding any untrusted payload.
    pub script_armed: bool,
}

/// Encoded state transport: short URL fragment (`< 2000 B`) or `.paimlsim` file (`>= 2000 B`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncodedState {
    Url(String),
    File(Vec<u8>),
}

impl SimStateV1 {
    #[must_use]
    pub fn new(page_id: impl Into<String>, preset_id: impl Into<String>, seed: u64) -> Self {
        Self {
            schema: SIM_STATE_SCHEMA_V1,
            page_id: page_id.into(),
            preset_id: preset_id.into(),
            seed,
            params: BTreeMap::new(),
            camera: None,
            patches: None,
            script: None,
            script_armed: false,
        }
    }

    /// Clamp all parameters matching `ControlSpec` to `[min, max]` and normalize `-0.0`.
    pub fn clamp_params(&mut self, specs: &[ControlSpec]) {
        for spec in specs {
            if let Some(val) = self.params.get_mut(spec.key) {
                let clamped = val.clamp(spec.min, spec.max);
                *val = if clamped == 0.0 { 0.0 } else { clamped };
            }
        }
    }

    /// Serialize to canonical JSON with fixed key order, shortest round-trip floats,
    /// `-0.0 -> 0.0` normalization, and NaN/Inf/schema refusal.
    pub fn to_canonical_json(&self) -> Result<String, ContractError> {
        if self.schema != SIM_STATE_SCHEMA_V1 {
            return Err(ContractError::state_fail(
                "unsupported_schema",
                self.schema.to_string(),
            ));
        }
        if self.page_id.is_empty() {
            return Err(ContractError::state_fail("empty_page_id", "<empty>"));
        }
        if self.preset_id.is_empty() {
            return Err(ContractError::state_fail("empty_preset_id", "<empty>"));
        }

        let mut out = String::with_capacity(128);
        out.push_str("{\"schema\":1,\"page_id\":");
        write_json_string(&mut out, &self.page_id);
        out.push_str(",\"preset_id\":");
        write_json_string(&mut out, &self.preset_id);
        out.push_str(",\"seed\":");
        out.push_str(&self.seed.to_string());
        out.push_str(",\"params\":{");
        for (i, (k, v)) in self.params.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_json_string(&mut out, k);
            out.push(':');
            out.push_str(&format_canonical_f64(*v)?);
        }
        out.push('}');

        if let Some(cam) = &self.camera {
            let norm = cam.normalized()?;
            out.push_str(",\"camera\":{\"pos\":");
            write_vec3(&mut out, norm.pos)?;
            out.push_str(",\"target\":");
            write_vec3(&mut out, norm.target)?;
            out.push_str(",\"up\":");
            write_vec3(&mut out, norm.up)?;
            out.push_str(",\"fov\":");
            out.push_str(&format_canonical_f64(norm.fov)?);
            out.push('}');
        }

        if let Some(patches) = &self.patches {
            out.push_str(",\"patches\":{");
            for (i, (k, v)) in patches.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json_string(&mut out, k);
                out.push(':');
                write_json_string(&mut out, v);
            }
            out.push('}');
        }

        if let Some(script) = &self.script {
            out.push_str(",\"script\":");
            write_json_string(&mut out, script);
        }

        out.push('}');
        Ok(out)
    }

    /// Strictly parse canonical JSON, refusing unknown fields, duplicate fields,
    /// wrong schema versions, and non-finite floats. Always sets `script_armed = false`.
    pub fn from_canonical_json(input: &str) -> Result<Self, ContractError> {
        let mut p = JsonParser::new(input);
        let state = p.parse_root()?;
        p.skip_ws();
        if !p.is_eof() {
            return Err(ContractError::state_fail("trailing_bytes", p.rest()));
        }
        Ok(state)
    }

    /// SHA-256 hash of canonical JSON bytes.
    pub fn canonical_hash(&self) -> Result<[u8; 32], ContractError> {
        let json = self.to_canonical_json()?;
        Ok(sha256(json.as_bytes()))
    }
}

/// Normalize `-0.0` to `0.0` and refuse `NaN`/`Inf`.
pub fn normalize_finite(v: f64) -> Result<f64, ContractError> {
    if !v.is_finite() {
        return Err(ContractError::state_fail("non_finite_float", v.to_string()));
    }
    Ok(if v == 0.0 { 0.0 } else { v })
}

/// Format a finite `f64` with shortest round-trip decimal representation and `-0.0 -> 0.0`.
pub fn format_canonical_f64(v: f64) -> Result<String, ContractError> {
    let n = normalize_finite(v)?;
    Ok(n.to_string())
}

/// Encode `SimStateV1` to `#s=<base64url(deflate_raw(json))>` if `< 2000 B`,
/// otherwise overflow to `.paimlsim` binary file (`PAIMLSIM\x01` + deflate-raw).
pub fn encode_url_or_file(state: &SimStateV1) -> Result<EncodedState, ContractError> {
    let json = state.to_canonical_json()?;
    let compressed = deflate_raw(json.as_bytes());
    let b64 = base64url_encode(&compressed);
    let url = format!("#s={b64}");
    if url.len() < MAX_URL_ENCODED_BYTES {
        Ok(EncodedState::Url(url))
    } else {
        let mut file = Vec::with_capacity(FILE_MAGIC.len() + compressed.len());
        file.extend_from_slice(FILE_MAGIC);
        file.extend_from_slice(&compressed);
        Ok(EncodedState::File(file))
    }
}

/// Decode a URL fragment `#s=...` with pre-decode length check (`< 2000 B`)
/// and streaming `64 KiB` inflate bomb guard.
pub fn decode_url(fragment: &str) -> Result<SimStateV1, ContractError> {
    if fragment.len() >= MAX_URL_ENCODED_BYTES {
        return Err(ContractError::state_fail(
            "url_payload_too_large",
            fragment.len().to_string(),
        ));
    }
    let encoded = fragment
        .strip_prefix("#s=")
        .ok_or_else(|| ContractError::state_fail("missing_url_prefix", fragment))?;
    let compressed = base64url_decode(encoded)?;
    let raw = streaming_inflate_capped(&compressed, MAX_URL_INFLATE_BYTES)?;
    let text = std::str::from_utf8(&raw)
        .map_err(|_| ContractError::state_fail("invalid_utf8", "non-utf8"))?;
    let mut state = SimStateV1::from_canonical_json(text)?;
    state.script_armed = false;
    Ok(state)
}

/// Decode a `.paimlsim` binary payload with pre-inflate raw input cap (`<= 2 MiB`)
/// and streaming `1 MiB` inflate bomb guard.
pub fn decode_file(bytes: &[u8]) -> Result<SimStateV1, ContractError> {
    if bytes.len() > MAX_FILE_ENCODED_BYTES {
        return Err(ContractError::state_fail(
            "file_payload_too_large",
            bytes.len().to_string(),
        ));
    }
    let compressed = bytes
        .strip_prefix(FILE_MAGIC)
        .ok_or_else(|| ContractError::state_fail("invalid_file_magic", bytes.len().to_string()))?;
    let raw = streaming_inflate_capped(compressed, MAX_FILE_INFLATE_BYTES)?;
    let text = std::str::from_utf8(&raw)
        .map_err(|_| ContractError::state_fail("invalid_utf8", "non-utf8"))?;
    let mut state = SimStateV1::from_canonical_json(text)?;
    state.script_armed = false;
    Ok(state)
}

/// Compress bytes with raw RFC 1951 deflate.
#[must_use]
pub fn deflate_raw(input: &[u8]) -> Vec<u8> {
    compress_to_vec(input, 7)
}

/// Streaming deflate-raw inflate that aborts BEFORE allocating past `max_bytes`.
pub fn streaming_inflate_capped(
    compressed: &[u8],
    max_bytes: usize,
) -> Result<Vec<u8>, ContractError> {
    let mut state = InflateState::new_boxed(DataFormat::Raw);
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut in_pos = 0usize;
    loop {
        let res = inflate(&mut state, &compressed[in_pos..], &mut chunk, MZFlush::None);
        in_pos += res.bytes_consumed;
        if out.len().saturating_add(res.bytes_written) > max_bytes {
            return Err(ContractError::state_fail(
                "inflate_limit_exceeded",
                format!(">{max_bytes}"),
            ));
        }
        out.extend_from_slice(&chunk[..res.bytes_written]);
        match res.status {
            Ok(MZStatus::StreamEnd) => return Ok(out),
            Ok(MZStatus::Ok) if res.bytes_consumed > 0 || res.bytes_written > 0 => {}
            _ => return Err(ContractError::state_fail("inflate_corrupt", "stream_error")),
        }
    }
}

const B64_ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Encode bytes using unpadded URL-safe base64 (RFC 4648 §5).
#[must_use]
pub fn base64url_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= data.len() {
        let n = ((data[i] as u32) << 16) | ((data[i + 1] as u32) << 8) | (data[i + 2] as u32);
        out.push(B64_ENC[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 0x3f) as usize] as char);
        out.push(B64_ENC[((n >> 6) & 0x3f) as usize] as char);
        out.push(B64_ENC[(n & 0x3f) as usize] as char);
        i += 3;
    }
    let rem = data.len() - i;
    if rem == 1 {
        let n = (data[i] as u32) << 16;
        out.push(B64_ENC[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 0x3f) as usize] as char);
    } else if rem == 2 {
        let n = ((data[i] as u32) << 16) | ((data[i + 1] as u32) << 8);
        out.push(B64_ENC[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 0x3f) as usize] as char);
        out.push(B64_ENC[((n >> 6) & 0x3f) as usize] as char);
    }
    out
}

fn b64_val(b: u8, ctx: &str) -> Result<u32, ContractError> {
    match b {
        b'A'..=b'Z' => Ok((b - b'A') as u32),
        b'a'..=b'z' => Ok((b - b'a' + 26) as u32),
        b'0'..=b'9' => Ok((b - b'0' + 52) as u32),
        b'-' => Ok(62),
        b'_' => Ok(63),
        _ => Err(ContractError::state_fail("invalid_base64url_char", ctx)),
    }
}

/// Decode unpadded URL-safe base64 (RFC 4648 §5).
pub fn base64url_decode(s: &str) -> Result<Vec<u8>, ContractError> {
    let bytes = s.as_bytes();
    if bytes.len() % 4 == 1 {
        return Err(ContractError::state_fail(
            "invalid_base64url_len",
            bytes.len().to_string(),
        ));
    }
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let a = b64_val(bytes[i], s)?;
        let b = b64_val(bytes[i + 1], s)?;
        let c = b64_val(bytes[i + 2], s)?;
        let d = b64_val(bytes[i + 3], s)?;
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 0xff) as u8);
        out.push(((n >> 8) & 0xff) as u8);
        out.push((n & 0xff) as u8);
        i += 4;
    }
    let rem = bytes.len() - i;
    if rem == 2 {
        let a = b64_val(bytes[i], s)?;
        let b = b64_val(bytes[i + 1], s)?;
        let n = (a << 18) | (b << 12);
        out.push(((n >> 16) & 0xff) as u8);
    } else if rem == 3 {
        let a = b64_val(bytes[i], s)?;
        let b = b64_val(bytes[i + 1], s)?;
        let c = b64_val(bytes[i + 2], s)?;
        let n = (a << 18) | (b << 12) | (c << 6);
        out.push(((n >> 16) & 0xff) as u8);
        out.push(((n >> 8) & 0xff) as u8);
    }
    Ok(out)
}

fn write_vec3(out: &mut String, v: [f64; 3]) -> Result<(), ContractError> {
    out.push('[');
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format_canonical_f64(*x)?);
    }
    out.push(']');
    Ok(())
}

fn write_json_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct JsonParser<'a> {
    text: &'a str,
    src: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            text: s,
            src: s.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    fn skip_ws(&mut self) {
        while !self.is_eof() && matches!(self.src[self.pos], b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), ContractError> {
        self.skip_ws();
        match self.peek() {
            Some(b) if b == expected => {
                self.pos += 1;
                Ok(())
            }
            other => Err(ContractError::state_fail(
                "json_syntax",
                format!("expected '{}' got {:?}", expected as char, other),
            )),
        }
    }

    fn parse_string(&mut self) -> Result<String, ContractError> {
        self.expect_byte(b'"')?;
        let mut out = String::new();
        while !self.is_eof() {
            let ch = self.text[self.pos..].chars().next().unwrap_or('"');
            self.pos += ch.len_utf8();
            if ch == '"' {
                return Ok(out);
            }
            if ch == '\\' {
                if self.is_eof() {
                    return Err(ContractError::state_fail("unterminated_escape", "<eof>"));
                }
                let esc = self.src[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = self.text.get(self.pos..self.pos + 4).ok_or_else(|| {
                            ContractError::state_fail("bad_unicode_escape", "<eof>")
                        })?;
                        let code = u32::from_str_radix(hex, 16)
                            .map_err(|_| ContractError::state_fail("bad_unicode_escape", hex))?;
                        let u = char::from_u32(code)
                            .ok_or_else(|| ContractError::state_fail("bad_unicode_escape", hex))?;
                        out.push(u);
                        self.pos += 4;
                    }
                    other => {
                        return Err(ContractError::state_fail(
                            "unknown_escape",
                            (other as char).to_string(),
                        ));
                    }
                }
            } else {
                out.push(ch);
            }
        }
        Err(ContractError::state_fail("unterminated_string", "<eof>"))
    }

    fn parse_number_token(&mut self) -> Result<&'a str, ContractError> {
        self.skip_ws();
        let start = self.pos;
        while !self.is_eof()
            && !matches!(
                self.src[self.pos],
                b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t'
            )
        {
            self.pos += 1;
        }
        let tok = &self.text[start..self.pos];
        if tok.is_empty() {
            return Err(ContractError::state_fail("missing_number", "<empty>"));
        }
        Ok(tok)
    }

    fn parse_u64(&mut self) -> Result<u64, ContractError> {
        let tok = self.parse_number_token()?;
        tok.parse::<u64>()
            .map_err(|_| ContractError::state_fail("invalid_uint", tok))
    }

    fn parse_f64(&mut self) -> Result<f64, ContractError> {
        let tok = self.parse_number_token()?;
        let val = tok
            .parse::<f64>()
            .map_err(|_| ContractError::state_fail("invalid_float", tok))?;
        normalize_finite(val)
    }

    fn parse_vec3(&mut self) -> Result<[f64; 3], ContractError> {
        self.expect_byte(b'[')?;
        let a = self.parse_f64()?;
        self.expect_byte(b',')?;
        let b = self.parse_f64()?;
        self.expect_byte(b',')?;
        let c = self.parse_f64()?;
        self.expect_byte(b']')?;
        Ok([a, b, c])
    }

    fn parse_f64_map(&mut self) -> Result<BTreeMap<String, f64>, ContractError> {
        self.expect_byte(b'{')?;
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(map);
        }
        loop {
            let k = self.parse_string()?;
            self.expect_byte(b':')?;
            let v = self.parse_f64()?;
            if map.insert(k.clone(), v).is_some() {
                return Err(ContractError::state_fail("duplicate_param", k));
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(map);
                }
                other => {
                    return Err(ContractError::state_fail(
                        "json_syntax",
                        format!("params map unexpected {:?}", other),
                    ));
                }
            }
        }
    }

    fn parse_string_map(&mut self) -> Result<BTreeMap<String, String>, ContractError> {
        self.expect_byte(b'{')?;
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(map);
        }
        loop {
            let k = self.parse_string()?;
            self.expect_byte(b':')?;
            let v = self.parse_string()?;
            if map.insert(k.clone(), v).is_some() {
                return Err(ContractError::state_fail("duplicate_patch", k));
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(map);
                }
                other => {
                    return Err(ContractError::state_fail(
                        "json_syntax",
                        format!("patches map unexpected {:?}", other),
                    ));
                }
            }
        }
    }

    fn consume_obj_sep(&mut self, ctx: &str) -> Result<bool, ContractError> {
        self.skip_ws();
        match self.peek() {
            Some(b',') => {
                self.pos += 1;
                Ok(true)
            }
            Some(b'}') => {
                self.pos += 1;
                Ok(false)
            }
            other => Err(ContractError::state_fail(
                "json_syntax",
                format!("{ctx} unexpected {other:?}"),
            )),
        }
    }

    fn parse_camera_field(
        &mut self,
        key: &str,
        acc: &mut CameraFields,
    ) -> Result<(), ContractError> {
        match key {
            "pos" => set_once(
                &mut acc.pos,
                self.parse_vec3()?,
                "duplicate_camera_field",
                "pos",
            ),
            "target" => set_once(
                &mut acc.target,
                self.parse_vec3()?,
                "duplicate_camera_field",
                "target",
            ),
            "up" => set_once(
                &mut acc.up,
                self.parse_vec3()?,
                "duplicate_camera_field",
                "up",
            ),
            "fov" => set_once(
                &mut acc.fov,
                self.parse_f64()?,
                "duplicate_camera_field",
                "fov",
            ),
            other => Err(ContractError::state_fail("unknown_camera_field", other)),
        }
    }

    fn parse_camera(&mut self) -> Result<CameraState, ContractError> {
        self.expect_byte(b'{')?;
        let mut acc = CameraFields::default();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
        } else {
            loop {
                let k = self.parse_string()?;
                self.expect_byte(b':')?;
                self.parse_camera_field(&k, &mut acc)?;
                if !self.consume_obj_sep("camera")? {
                    break;
                }
            }
        }
        let cam = CameraState {
            pos: acc
                .pos
                .ok_or_else(|| ContractError::state_fail("missing_camera_field", "pos"))?,
            target: acc
                .target
                .ok_or_else(|| ContractError::state_fail("missing_camera_field", "target"))?,
            up: acc
                .up
                .ok_or_else(|| ContractError::state_fail("missing_camera_field", "up"))?,
            fov: acc
                .fov
                .ok_or_else(|| ContractError::state_fail("missing_camera_field", "fov"))?,
        };
        cam.normalized()
    }

    fn parse_root_field(&mut self, key: &str, acc: &mut RootFields) -> Result<(), ContractError> {
        match key {
            "schema" => {
                let v = self.parse_u64()?;
                let v32 = u32::try_from(v)
                    .map_err(|_| ContractError::state_fail("unsupported_schema", v.to_string()))?;
                set_once(&mut acc.schema, v32, "duplicate_field", "schema")
            }
            "page_id" => set_once(
                &mut acc.page_id,
                self.parse_string()?,
                "duplicate_field",
                "page_id",
            ),
            "preset_id" => set_once(
                &mut acc.preset_id,
                self.parse_string()?,
                "duplicate_field",
                "preset_id",
            ),
            "seed" => set_once(&mut acc.seed, self.parse_u64()?, "duplicate_field", "seed"),
            "params" => set_once(
                &mut acc.params,
                self.parse_f64_map()?,
                "duplicate_field",
                "params",
            ),
            "camera" => set_once(
                &mut acc.camera,
                self.parse_camera()?,
                "duplicate_field",
                "camera",
            ),
            "patches" => set_once(
                &mut acc.patches,
                self.parse_string_map()?,
                "duplicate_field",
                "patches",
            ),
            "script" => set_once(
                &mut acc.script,
                self.parse_string()?,
                "duplicate_field",
                "script",
            ),
            other => Err(ContractError::state_fail("unknown_field", other)),
        }
    }

    fn parse_root(&mut self) -> Result<SimStateV1, ContractError> {
        self.expect_byte(b'{')?;
        let mut acc = RootFields::default();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
        } else {
            loop {
                let key = self.parse_string()?;
                self.expect_byte(b':')?;
                self.parse_root_field(&key, &mut acc)?;
                if !self.consume_obj_sep("root")? {
                    break;
                }
            }
        }
        acc.finalize()
    }
}

fn set_once<T>(
    slot: &mut Option<T>,
    value: T,
    invariant: &str,
    field: &str,
) -> Result<(), ContractError> {
    if slot.replace(value).is_some() {
        Err(ContractError::state_fail(invariant, field))
    } else {
        Ok(())
    }
}

#[derive(Default)]
struct CameraFields {
    pos: Option<[f64; 3]>,
    target: Option<[f64; 3]>,
    up: Option<[f64; 3]>,
    fov: Option<f64>,
}

#[derive(Default)]
struct RootFields {
    schema: Option<u32>,
    page_id: Option<String>,
    preset_id: Option<String>,
    seed: Option<u64>,
    params: Option<BTreeMap<String, f64>>,
    camera: Option<CameraState>,
    patches: Option<BTreeMap<String, String>>,
    script: Option<String>,
}

impl RootFields {
    fn finalize(self) -> Result<SimStateV1, ContractError> {
        let schema = self
            .schema
            .ok_or_else(|| ContractError::state_fail("missing_field", "schema"))?;
        if schema != SIM_STATE_SCHEMA_V1 {
            return Err(ContractError::state_fail(
                "unsupported_schema",
                schema.to_string(),
            ));
        }
        let page_id = self
            .page_id
            .ok_or_else(|| ContractError::state_fail("missing_field", "page_id"))?;
        if page_id.is_empty() {
            return Err(ContractError::state_fail("empty_page_id", "<empty>"));
        }
        let preset_id = self
            .preset_id
            .ok_or_else(|| ContractError::state_fail("missing_field", "preset_id"))?;
        if preset_id.is_empty() {
            return Err(ContractError::state_fail("empty_preset_id", "<empty>"));
        }
        let seed = self
            .seed
            .ok_or_else(|| ContractError::state_fail("missing_field", "seed"))?;
        let params = self
            .params
            .ok_or_else(|| ContractError::state_fail("missing_field", "params"))?;

        Ok(SimStateV1 {
            schema,
            page_id,
            preset_id,
            seed,
            params,
            camera: self.camera,
            patches: self.patches,
            script: self.script,
            script_armed: false,
        })
    }
}
