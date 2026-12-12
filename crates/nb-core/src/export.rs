//! Canonical zero-timestamp `.apr-nb.json` and NBFormat v4.5 `.ipynb` exporters
//! plus pure-Rust structural NBFormat v4.5 JSON validator.

use crate::crypto::sha256_hex;
use crate::fmt::json_escape;

/// One notebook cell persisted in `.apr-nb.json` and NBFormat v4.5 `.ipynb` exports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportCell {
    pub id: String,
    pub cell_type: String,
    pub source: String,
    pub execution_count: Option<u32>,
}

/// Provenance and output payload required to emit canonical notebook artifacts.
#[derive(Clone, Debug)]
pub struct ExportPayload {
    pub slug: String,
    pub title: String,
    pub notebook_seed: u64,
    pub params_spec: String,
    pub dataset_sha256s: Vec<String>,
    pub wasm_bundle_sha256: String,
    pub git_sha: String,
    pub display_list_hash: String,
    pub svg: String,
    pub assertion_ok: bool,
    pub assertion_msg: String,
    pub cli_command: String,
    pub cells: Vec<ExportCell>,
}

fn push_u64_dec(out: &mut String, mut n: u64) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut len = 0;
    while n > 0 {
        buf[len] = b'0' + (n % 10) as u8;
        n /= 10;
        len += 1;
    }
    for &b in buf[..len].iter().rev() {
        out.push(b as char);
    }
}

fn push_jstr(out: &mut String, s: &str) {
    out.push('"');
    out.push_str(&json_escape(s));
    out.push('"');
}

fn push_opt_ec(out: &mut String, ec: Option<u32>) {
    match ec {
        Some(n) => push_u64_dec(out, u64::from(n)),
        None => out.push_str("null"),
    }
}

#[inline(never)]
fn push_kv(out: &mut String, sep: &str, k: &str, v: &str) {
    out.push_str(sep);
    out.push('"');
    out.push_str(k);
    out.push_str("\":");
    push_jstr(out, v);
}

/// Emit canonical `.apr-nb.json` manifest (deterministic, zero wall-clock timestamps).
pub fn emit_apr_nb_json(p: &ExportPayload) -> String {
    let param_diff_sha256 = sha256_hex(p.params_spec.as_bytes());
    let mut mi = String::with_capacity(p.slug.len() + 140);
    mi.push_str(&p.slug);
    mi.push('|');
    push_u64_dec(&mut mi, p.notebook_seed);
    mi.push('|');
    mi.push_str(&param_diff_sha256);
    mi.push('|');
    mi.push_str(&p.display_list_hash);
    let manifest_sha256 = sha256_hex(mi.as_bytes());

    let mut out = String::with_capacity(384 + p.params_spec.len() + p.cells.len() * 64);
    out.push('{');
    push_kv(&mut out, "", "schema_version", "1.0.0");
    push_kv(&mut out, ",", "slug", &p.slug);
    push_kv(&mut out, ",", "nb_core_version", env!("CARGO_PKG_VERSION"));
    out.push_str(",\"notebook_seed\":");
    push_u64_dec(&mut out, p.notebook_seed);
    push_kv(&mut out, ",", "manifest_sha256", &manifest_sha256);
    push_kv(&mut out, ",", "param_diff_sha256", &param_diff_sha256);
    out.push_str(",\"dataset_sha256s\":[");
    for (i, ds) in p.dataset_sha256s.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        push_jstr(&mut out, ds);
    }
    out.push(']');
    push_kv(&mut out, ",", "wasm_bundle_sha256", &p.wasm_bundle_sha256);
    push_kv(&mut out, ",", "git_sha", &p.git_sha);
    out.push_str(",\"display_list_hashes\":[");
    push_jstr(&mut out, &p.display_list_hash);
    out.push_str("],\"assertion_ok\":");
    out.push_str(if p.assertion_ok { "true" } else { "false" });
    push_kv(&mut out, ",", "assertion_msg", &p.assertion_msg);
    push_kv(&mut out, ",", "params", &p.params_spec);
    out.push_str(",\"cells\":[");
    for (i, c) in p.cells.iter().enumerate() {
        out.push_str(if i == 0 { "{" } else { ",{" });
        push_kv(&mut out, "", "id", &sanitize_cell_id(&c.id));
        push_kv(&mut out, ",", "cell_type", &c.cell_type);
        out.push_str(",\"execution_count\":");
        push_opt_ec(&mut out, c.execution_count);
        push_kv(&mut out, ",", "source", &c.source);
        out.push('}');
    }
    out.push_str("]}\n");
    out
}

/// Emit canonical NBFormat v4.5 `.ipynb` with valid cell IDs, honest `sovereign-rust`
/// kernelspec, non-executable CLI reproduction cell, user/scratch cells, and `image/svg+xml` output.
pub fn emit_ipynb_v45(p: &ExportPayload) -> String {
    let slug_id = sanitize_cell_id(&p.slug);
    let mut out = String::with_capacity(768 + p.svg.len() + p.params_spec.len());
    out.push_str("{\"nbformat\":4,\"nbformat_minor\":5,\"metadata\":{\"kernelspec\":{\"name\":\"sovereign-rust\",\"display_name\":\"Sovereign Rust (apr-nb)\",\"language\":\"rust\"},\"language_info\":{\"name\":\"rust\"}},\"cells\":[{\"id\":\"");
    out.push_str(&slug_id);
    out.push_str("-prose\",\"cell_type\":\"markdown\",\"metadata\":{},\"source\":[\"# ");
    out.push_str(&json_escape(&p.title));
    out.push_str("\\n\\nDeterministic Sovereign Rust notebook (`seed=");
    push_u64_dec(&mut out, p.notebook_seed);
    out.push_str("`, `digest=");
    out.push_str(&json_escape(&p.display_list_hash));
    out.push_str("`).\\n\\nAssertion: `");
    out.push_str(&json_escape(&p.assertion_msg));
    out.push_str("`\"]},{\"id\":\"");
    out.push_str(&slug_id);
    out.push_str("-repro\",\"cell_type\":\"code\",\"execution_count\":null,\"metadata\":{\"sovereign_non_executable\":true},\"source\":[\"// CLI: ");
    out.push_str(&json_escape(&p.cli_command));
    out.push_str("\\n// Params:\\n");
    out.push_str(&json_escape(&p.params_spec));
    out.push_str("\"],\"outputs\":[]},{\"id\":\"");
    out.push_str(&slug_id);
    out.push_str("-plot\",\"cell_type\":\"code\",\"execution_count\":1,\"metadata\":{},\"source\":[\"// PlotIr (");
    out.push_str(&json_escape(&p.display_list_hash));
    out.push_str(")\"],\"outputs\":[{\"output_type\":\"display_data\",\"metadata\":{},\"data\":{\"image/svg+xml\":[");
    push_jstr(&mut out, &p.svg);
    out.push_str("],\"text/plain\":[");
    push_jstr(&mut out, &p.assertion_msg);
    out.push_str("]}}]}");
    for (idx, c) in p.cells.iter().enumerate() {
        let mut raw_cid = slug_id.clone();
        raw_cid.push('-');
        raw_cid.push_str(&c.id);
        raw_cid.push('-');
        push_u64_dec(&mut raw_cid, (idx + 1) as u64);
        out.push_str(",{\"id\":");
        push_jstr(&mut out, &sanitize_cell_id(&raw_cid));
        if c.cell_type == "markdown" {
            out.push_str(",\"cell_type\":\"markdown\",\"metadata\":{},\"source\":[");
            push_jstr(&mut out, &c.source);
            out.push_str("]}");
        } else {
            out.push_str(",\"cell_type\":\"code\",\"execution_count\":");
            push_opt_ec(&mut out, c.execution_count);
            out.push_str(",\"metadata\":{\"sovereign_non_executable\":true},\"source\":[");
            push_jstr(&mut out, &c.source);
            out.push_str("],\"outputs\":[]}");
        }
    }
    out.push_str("]}\n");
    out
}

/// Sanitize a slug fragment into a valid NBFormat v4.5 cell ID (`^[a-zA-Z0-9-_]{1,48}$`).
pub fn sanitize_cell_id(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
            if out.len() >= 48 {
                break;
            }
        }
    }
    if out.is_empty() {
        "cell".into()
    } else {
        out
    }
}

/// Validate that a cell ID matches NBFormat v4.5 `^[a-zA-Z0-9-_]{1,64}$`.
pub fn is_valid_cell_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

enum JsonVal {
    Null,
    Bool,
    Int(i64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn get(&self, key: &str) -> Option<&JsonVal> {
        let Self::Obj(pairs) = self else {
            return None;
        };
        pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn as_str(&self) -> Option<&str> {
        if let Self::Str(s) = self {
            Some(s.as_str())
        } else {
            None
        }
    }

    fn as_int(&self) -> Option<i64> {
        if let Self::Int(n) = self {
            Some(*n)
        } else {
            None
        }
    }

    fn as_arr(&self) -> Option<&[JsonVal]> {
        if let Self::Arr(a) = self {
            Some(a.as_slice())
        } else {
            None
        }
    }
}

struct JsonParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, ch: u8) -> Result<(), String> {
        self.skip_ws();
        if self.peek() == Some(ch) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at byte {}", ch as char, self.pos))
        }
    }

    fn parse_val(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(JsonVal::Str),
            _ => self.parse_scalar(),
        }
    }

    fn parse_scalar(&mut self) -> Result<JsonVal, String> {
        match self.peek() {
            Some(b't') => self.parse_lit(b"true", JsonVal::Bool),
            Some(b'f') => self.parse_lit(b"false", JsonVal::Bool),
            Some(b'n') => self.parse_lit(b"null", JsonVal::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_int().map(JsonVal::Int),
            _ => Err(format!("unexpected JSON token at byte {}", self.pos)),
        }
    }

    fn parse_lit(&mut self, lit: &[u8], val: JsonVal) -> Result<JsonVal, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid JSON literal at byte {}", self.pos))
        }
    }

    fn parse_int(&mut self) -> Result<i64, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        let s = &self.src[start..self.pos];
        s.parse::<i64>()
            .map_err(|_| format!("invalid integer '{s}'"))
    }

    fn parse_escape(&mut self) -> Result<char, String> {
        const SIMPLE: &[(u8, char)] = &[
            (b'"', '"'),
            (b'\\', '\\'),
            (b'/', '/'),
            (b'n', '\n'),
            (b'r', '\r'),
            (b't', '\t'),
        ];
        let esc = self
            .bytes
            .get(self.pos)
            .copied()
            .ok_or_else(|| "unterminated escape".to_string())?;
        self.pos += 1;
        if let Some(&(_, ch)) = SIMPLE.iter().find(|&&(k, _)| k == esc) {
            return Ok(ch);
        }
        if esc == b'u' {
            return self.parse_unicode_escape();
        }
        Err("unknown JSON escape".into())
    }

    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        let ch = self
            .bytes
            .get(self.pos..self.pos + 4)
            .and_then(|s| std::str::from_utf8(s).ok())
            .and_then(|s| u32::from_str_radix(s, 16).ok())
            .and_then(char::from_u32)
            .ok_or_else(|| "invalid unicode escape".to_string())?;
        self.pos += 4;
        Ok(ch)
    }

    fn parse_str(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while let Some(b) = self.peek() {
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                out.push(self.parse_escape()?);
            } else {
                let start = self.pos - 1;
                while self.pos < self.bytes.len()
                    && self.bytes[self.pos] != b'"'
                    && self.bytes[self.pos] != b'\\'
                {
                    self.pos += 1;
                }
                out.push_str(&self.src[start..self.pos]);
            }
        }
        Err("unterminated JSON string".into())
    }

    fn parse_arr(&mut self) -> Result<JsonVal, String> {
        self.expect(b'[')?;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_val()?);
            self.skip_ws();
            if self.peek() == Some(b',') {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.expect(b']')?;
        Ok(JsonVal::Arr(items))
    }

    fn parse_obj(&mut self) -> Result<JsonVal, String> {
        self.expect(b'{')?;
        self.skip_ws();
        let mut pairs = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(pairs));
        }
        loop {
            self.skip_ws();
            let k = self.parse_str()?;
            self.expect(b':')?;
            let v = self.parse_val()?;
            pairs.push((k, v));
            self.skip_ws();
            if self.peek() == Some(b',') {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.expect(b'}')?;
        Ok(JsonVal::Obj(pairs))
    }
}

fn has_timestamp_key(val: &JsonVal) -> bool {
    match val {
        JsonVal::Obj(pairs) => pairs
            .iter()
            .any(|(k, v)| k.to_ascii_lowercase().contains("timestamp") || has_timestamp_key(v)),
        JsonVal::Arr(items) => items.iter().any(has_timestamp_key),
        _ => false,
    }
}

fn validate_cell(cell: &JsonVal) -> Result<bool, String> {
    let id = cell
        .get("id")
        .and_then(JsonVal::as_str)
        .ok_or_else(|| "cell missing string id".to_string())?;
    if !is_valid_cell_id(id) {
        return Err(format!("invalid NBFormat v4.5 cell id '{id}'"));
    }
    let kind = cell
        .get("cell_type")
        .and_then(JsonVal::as_str)
        .ok_or_else(|| "cell missing cell_type".to_string())?;
    if kind != "markdown" && kind != "code" {
        return Err(format!("unsupported cell_type '{kind}'"));
    }
    if kind == "code" {
        if let Some(lines) = cell.get("source").and_then(JsonVal::as_arr) {
            if lines
                .iter()
                .filter_map(JsonVal::as_str)
                .any(|s| s.contains("!apr"))
            {
                return Err("forbidden fake Python !apr in code cell".into());
            }
        }
    }
    let has_svg = cell
        .get("outputs")
        .and_then(JsonVal::as_arr)
        .is_some_and(|outs| {
            outs.iter()
                .any(|o| o.get("data").and_then(|d| d.get("image/svg+xml")).is_some())
        });
    Ok(has_svg)
}

/// Structurally validate canonical NBFormat v4.5 invariants on emitted `.ipynb` JSON text.
pub fn validate_ipynb(raw: &str) -> Result<(), String> {
    let mut parser = JsonParser::new(raw);
    let root = parser.parse_val()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err("trailing characters after JSON root".into());
    }
    if root.get("nbformat").and_then(JsonVal::as_int) != Some(4)
        || root.get("nbformat_minor").and_then(JsonVal::as_int) != Some(5)
    {
        return Err("missing nbformat 4.5 header".into());
    }
    let ks_name = root
        .get("metadata")
        .and_then(|m| m.get("kernelspec"))
        .and_then(|k| k.get("name"))
        .and_then(JsonVal::as_str);
    if ks_name != Some("sovereign-rust") {
        return Err("missing honest sovereign-rust kernelspec".into());
    }
    if has_timestamp_key(&root) {
        return Err("forbidden wall-clock timestamp key in notebook JSON".into());
    }
    let cells = root
        .get("cells")
        .and_then(JsonVal::as_arr)
        .ok_or_else(|| "missing cells array".to_string())?;
    let mut any_svg = false;
    for cell in cells {
        any_svg |= validate_cell(cell)?;
    }
    if !any_svg {
        return Err("missing image/svg+xml output".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_payload() -> ExportPayload {
        ExportPayload {
            slug: "anscombe-simpson-paradox".into(),
            title: "Anscombe & Simpson".into(),
            notebook_seed: 1973,
            params_spec: "view=0\noutlier_y3=12.74".into(),
            dataset_sha256s: vec!["abc123".into()],
            wasm_bundle_sha256: "def456".into(),
            git_sha: "f9d83c6".into(),
            display_list_hash: "0123456789abcdef".into(),
            svg: "<svg viewBox=\"0 0 10 10\"></svg>".into(),
            assertion_ok: true,
            assertion_msg: "OK: all 4 quartets match".into(),
            cli_command: "cargo test -p nb-core n01".into(),
            cells: vec![
                ExportCell {
                    id: "scratch-md".into(),
                    cell_type: "markdown".into(),
                    source: "Notes about timestamp-free determinism\t\r\n\\/\u{0007}".into(),
                    execution_count: None,
                },
                ExportCell {
                    id: "scratch-code".into(),
                    cell_type: "code".into(),
                    source: "// user note".into(),
                    execution_count: Some(2),
                },
            ],
        }
    }

    #[test]
    fn apr_nb_json_and_ipynb_are_canonical_and_structurally_valid() {
        let p = sample_payload();
        assert!(!format!("{p:?}").is_empty());
        assert_eq!(p.cells[0], p.cells[0].clone());
        let j1 = emit_apr_nb_json(&p);
        let j2 = emit_apr_nb_json(&p);
        assert_eq!(j1, j2);
        assert!(j1.contains("\"manifest_sha256\""));
        assert!(j1.contains("\"scratch-md\""));
        assert!(j1.contains("\"scratch-code\""));

        let mut p_empty = p.clone();
        p_empty.notebook_seed = 0;
        p_empty.dataset_sha256s.push("second_sha".into());
        p_empty.cells.clear();
        let j_empty = emit_apr_nb_json(&p_empty);
        assert!(j_empty.contains("\"cells\":[]"));
        assert!(j_empty.contains("\"notebook_seed\":0"));
        assert!(j_empty.contains("\"second_sha\""));

        let nb1 = emit_ipynb_v45(&p);
        let nb2 = emit_ipynb_v45(&p);
        assert_eq!(nb1, nb2);
        // Prose containing the word "timestamp" must NOT trigger a false-positive rejection!
        validate_ipynb(&nb1).expect("valid nbformat 4.5 with prose mentioning timestamp");

        assert_eq!(sanitize_cell_id("!!!"), "cell");
        assert_eq!(sanitize_cell_id(&"a".repeat(60)).len(), 48);
    }

    #[test]
    fn structural_ipynb_validator_rejects_malformed_and_invalid_inputs() {
        assert!(validate_ipynb("{").is_err());
        assert!(validate_ipynb("{} trailing").is_err());
        assert!(validate_ipynb("[]").is_err());
        assert!(validate_ipynb("{\"a\": nope}").is_err());
        assert!(validate_ipynb("{\"a\": @}").is_err());
        assert!(validate_ipynb("{\"a\": tru}").is_err());
        assert!(validate_ipynb("{\"a\": fals}").is_err());
        assert!(validate_ipynb("{\"a\": nul}").is_err());
        assert!(validate_ipynb("{\"a\": -}").is_err());
        assert!(validate_ipynb("{\"a\": \"unterminated").is_err());
        assert!(validate_ipynb("{\"a\": \"\\").is_err());
        assert!(validate_ipynb("{\"a\": \"\\z\"}").is_err());
        assert!(validate_ipynb("{\"a\": \"\\u12\"}").is_err());
        assert!(validate_ipynb("{}").is_err());
        assert!(validate_ipynb("{\"nbformat\": 4, \"nbformat_minor\": 5}").is_err());
        assert!(validate_ipynb(
            "{\"nbformat\": 4, \"nbformat_minor\": 5, \"metadata\": {\"kernelspec\": {\"name\": \"sovereign-rust\"}, \"timestamp\": 1}, \"cells\": []}"
        )
        .is_err());
        assert!(validate_ipynb(
            "{\"nbformat\": 4, \"nbformat_minor\": 5, \"metadata\": {\"kernelspec\": {\"name\": \"sovereign-rust\"}}}"
        )
        .is_err());
        assert!(validate_ipynb(
            "{\"nbformat\": 4, \"nbformat_minor\": 5, \"metadata\": {\"kernelspec\": {\"name\": \"sovereign-rust\"}}, \"cells\": [{}]}"
        )
        .is_err());
        assert!(validate_ipynb(
            "{\"nbformat\": 4, \"nbformat_minor\": 5, \"metadata\": {\"kernelspec\": {\"name\": \"sovereign-rust\"}}, \"cells\": [{\"id\": \"bad id!\", \"cell_type\": \"markdown\"}]}"
        )
        .is_err());
        assert!(validate_ipynb(
            "{\"nbformat\": 4, \"nbformat_minor\": 5, \"metadata\": {\"kernelspec\": {\"name\": \"sovereign-rust\"}}, \"cells\": [{\"id\": \"ok\"}]}"
        )
        .is_err());
        assert!(validate_ipynb(
            "{\"nbformat\": 4, \"nbformat_minor\": 5, \"metadata\": {\"kernelspec\": {\"name\": \"sovereign-rust\"}}, \"cells\": [{\"id\": \"ok\", \"cell_type\": \"raw\"}]}"
        )
        .is_err());
        assert!(validate_ipynb(
            "{\"nbformat\": 4, \"nbformat_minor\": 5, \"metadata\": {\"kernelspec\": {\"name\": \"sovereign-rust\"}}, \"cells\": [{\"id\": \"ok\", \"cell_type\": \"code\", \"source\": [\"!apr run\"]}]}"
        )
        .is_err());
        assert!(validate_ipynb(
            "{\"nbformat\": 4, \"nbformat_minor\": 5, \"metadata\": {\"kernelspec\": {\"name\": \"sovereign-rust\"}}, \"cells\": [{\"id\": \"ok\", \"cell_type\": \"code\", \"outputs\": []}]}"
        )
        .is_err());
        assert!(validate_ipynb(
            "{\"nbformat\": 4, \"nbformat_minor\": 5, \"metadata\": {\"kernelspec\": {\"name\": \"sovereign-rust\"}}, \"cells\": [{\"id\": \"ok\", \"cell_type\": \"code\", \"source\": [\"// ok\"], \"outputs\": []}]}"
        )
        .is_err());
        // Exercise bool(false), int(-1), and unicode escape in parser
        let mut p = JsonParser::new("{\"ok\": false, \"n\": -1, \"s\": \"\\u0041\\/\"}");
        let v = p.parse_val().expect("parses");
        assert_eq!(v.get("n").and_then(JsonVal::as_int), Some(-1));
        assert_eq!(v.get("s").and_then(JsonVal::as_str), Some("A/"));
        assert_eq!(v.get("ok").and_then(JsonVal::as_str), None);
        assert_eq!(v.get("ok").and_then(JsonVal::as_int), None);
        assert!(v.get("ok").and_then(JsonVal::as_arr).is_none());
        assert!(JsonVal::Null.get("x").is_none());
    }
}

#[cfg(test)]
mod cell_id_bounds_tests {
    use super::*;

    #[test]
    fn cell_id_validator_pins_64_char_bound_and_charset() {
        // NBFormat v4.5 cell id bound is 64 bytes: 64 is the last valid length, 65 the first invalid.
        let id64 = "a".repeat(64);
        let id65 = "a".repeat(65);
        assert!(is_valid_cell_id(&id64));
        assert!(!is_valid_cell_id(&id65));
        assert!(!is_valid_cell_id(""));
        // Dot is outside [a-zA-Z0-9-_]; underscore and dash are inside.
        assert!(!is_valid_cell_id("a.b"));
        assert!(is_valid_cell_id("a_-b"));
        // Non-ASCII letter and spaces are dropped; ASCII '-' and '_' are kept.
        assert_eq!(sanitize_cell_id("a \u{e9} b-c_d"), "ab-c_d");
    }
}

#[cfg(test)]
mod apr_nb_json_fragment_pins {
    use super::*;

    #[test]
    fn apr_nb_json_pins_execution_counts_and_dataset_order() {
        let payload = ExportPayload {
            slug: "fragment-pin".into(),
            title: "Fragment pin".into(),
            notebook_seed: 7,
            params_spec: "view=0".into(),
            dataset_sha256s: vec!["abc123".into(), "second_sha".into()],
            wasm_bundle_sha256: "def456".into(),
            git_sha: "f9d83c6".into(),
            display_list_hash: "0123456789abcdef".into(),
            svg: "<svg></svg>".into(),
            assertion_ok: true,
            assertion_msg: "OK".into(),
            cli_command: "cargo test".into(),
            cells: vec![
                ExportCell {
                    id: "unrun-md".into(),
                    cell_type: "markdown".into(),
                    source: "not run".into(),
                    execution_count: None,
                },
                ExportCell {
                    id: "run-code".into(),
                    cell_type: "code".into(),
                    source: "run twice".into(),
                    execution_count: Some(2),
                },
            ],
        };
        let out = emit_apr_nb_json(&payload);
        assert!(out.contains(
            "\"id\":\"unrun-md\",\"cell_type\":\"markdown\",\"execution_count\":null,\"source\":\"not run\""
        ));
        assert!(out.contains(
            "\"id\":\"run-code\",\"cell_type\":\"code\",\"execution_count\":2,\"source\":\"run twice\""
        ));
        assert!(out.contains(
            "\"dataset_sha256s\":[\"abc123\",\"second_sha\"],\"wasm_bundle_sha256\":\"def456\""
        ));
    }
}
