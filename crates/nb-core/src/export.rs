//! Canonical zero-timestamp `.apr-nb.json` and NBFormat v4.5 `.ipynb` exporters
//! plus pure-Rust NBFormat v4.5 schema validator.

use crate::crypto::sha256_hex;
use crate::fmt::json_escape;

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
}

/// Emit canonical `.apr-nb.json` manifest (deterministic, zero wall-clock timestamps).
pub fn emit_apr_nb_json(p: &ExportPayload) -> String {
    let param_diff_sha256 = sha256_hex(p.params_spec.as_bytes());
    let manifest_input = format!(
        "{}|{}|{}|{}",
        p.slug, p.notebook_seed, param_diff_sha256, p.display_list_hash
    );
    let manifest_sha256 = sha256_hex(manifest_input.as_bytes());
    let datasets_json: Vec<String> = p
        .dataset_sha256s
        .iter()
        .map(|s| format!("\"{}\"", json_escape(s)))
        .collect();

    format!(
        "{{\n  \"schema_version\": \"1.0.0\",\n  \"slug\": \"{}\",\n  \"nb_core_version\": \"{}\",\n  \"notebook_seed\": {},\n  \"manifest_sha256\": \"{manifest_sha256}\",\n  \"param_diff_sha256\": \"{param_diff_sha256}\",\n  \"dataset_sha256s\": [{}],\n  \"wasm_bundle_sha256\": \"{}\",\n  \"git_sha\": \"{}\",\n  \"display_list_hashes\": [\"{}\"],\n  \"assertion_ok\": {},\n  \"assertion_msg\": \"{}\",\n  \"params\": \"{}\"\n}}\n",
        json_escape(&p.slug),
        env!("CARGO_PKG_VERSION"),
        p.notebook_seed,
        datasets_json.join(", "),
        json_escape(&p.wasm_bundle_sha256),
        json_escape(&p.git_sha),
        json_escape(&p.display_list_hash),
        p.assertion_ok,
        json_escape(&p.assertion_msg),
        json_escape(&p.params_spec),
    )
}

/// Emit canonical NBFormat v4.5 `.ipynb` with valid cell IDs, honest `sovereign-rust`
/// kernelspec, non-executable CLI reproduction cell, and `image/svg+xml` output.
pub fn emit_ipynb_v45(p: &ExportPayload) -> String {
    let md_id = format!("{}-prose", sanitize_cell_id(&p.slug));
    let code_id = format!("{}-repro", sanitize_cell_id(&p.slug));
    let out_id = format!("{}-plot", sanitize_cell_id(&p.slug));

    let md_src = format!(
        "# {}\\n\\nDeterministic Sovereign Rust notebook (`seed={}`, `digest={}`).\\n\\nAssertion: `{}`",
        json_escape(&p.title),
        p.notebook_seed,
        json_escape(&p.display_list_hash),
        json_escape(&p.assertion_msg),
    );
    let cli_src = format!(
        "// Non-executable Sovereign Rust CLI / evcxr reproduction recipe\\n// Run locally: {}\\n// Params:\\n{}",
        json_escape(&p.cli_command),
        json_escape(&p.params_spec),
    );

    format!(
        "{{\n  \"nbformat\": 4,\n  \"nbformat_minor\": 5,\n  \"metadata\": {{\n    \"kernelspec\": {{\n      \"name\": \"sovereign-rust\",\n      \"display_name\": \"Sovereign Rust (apr-nb)\",\n      \"language\": \"rust\"\n    }},\n    \"language_info\": {{\n      \"name\": \"rust\"\n    }}\n  }},\n  \"cells\": [\n    {{\n      \"id\": \"{md_id}\",\n      \"cell_type\": \"markdown\",\n      \"metadata\": {{}},\n      \"source\": [\"{md_src}\"]\n    }},\n    {{\n      \"id\": \"{code_id}\",\n      \"cell_type\": \"code\",\n      \"execution_count\": null,\n      \"metadata\": {{\"sovereign_non_executable\": true}},\n      \"source\": [\"{cli_src}\"],\n      \"outputs\": []\n    }},\n    {{\n      \"id\": \"{out_id}\",\n      \"cell_type\": \"code\",\n      \"execution_count\": 1,\n      \"metadata\": {{}},\n      \"source\": [\"// Rendered PlotIr SVG display list ({})\"],\n      \"outputs\": [\n        {{\n          \"output_type\": \"display_data\",\n          \"metadata\": {{}},\n          \"data\": {{\n            \"image/svg+xml\": [\"{}\"],\n            \"text/plain\": [\"{}\"]\n          }}\n        }}\n      ]\n    }}\n  ]\n}}\n",
        json_escape(&p.display_list_hash),
        json_escape(&p.svg),
        json_escape(&p.assertion_msg),
    )
}

/// Sanitize a slug fragment into a valid NBFormat v4.5 cell ID (`^[a-zA-Z0-9-_]{1,56}$`).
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

const REQUIRED_IPYNB_MARKERS: &[(&str, &str)] = &[
    ("\"nbformat\": 4", "missing nbformat 4.5 header"),
    ("\"nbformat_minor\": 5", "missing nbformat 4.5 header"),
    (
        "\"name\": \"sovereign-rust\"",
        "missing honest sovereign-rust kernelspec",
    ),
    ("\"image/svg+xml\"", "missing image/svg+xml output"),
];

fn validate_ipynb_cell_ids(raw: &str) -> Result<(), String> {
    for line in raw.lines() {
        let Some(rest) = line.trim().strip_prefix("\"id\": \"") else {
            continue;
        };
        let id = rest.trim_end_matches("\",");
        if !is_valid_cell_id(id) {
            return Err(format!("invalid NBFormat v4.5 cell id '{id}'"));
        }
    }
    Ok(())
}

/// Validate canonical NBFormat v4.5 invariants on emitted `.ipynb` JSON text.
pub fn validate_ipynb(raw: &str) -> Result<(), String> {
    for &(needle, msg) in REQUIRED_IPYNB_MARKERS {
        if !raw.contains(needle) {
            return Err(msg.into());
        }
    }
    if raw.contains("!apr") || raw.contains("timestamp") {
        return Err("forbidden fake Python !apr or wall-clock timestamp".into());
    }
    validate_ipynb_cell_ids(raw)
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
        }
    }

    #[test]
    fn apr_nb_json_and_ipynb_are_canonical_and_valid() {
        let p = sample_payload();
        let j1 = emit_apr_nb_json(&p);
        let j2 = emit_apr_nb_json(&p);
        assert_eq!(j1, j2);
        assert!(j1.contains("\"manifest_sha256\""));
        assert!(!j1.contains("timestamp"));

        let nb1 = emit_ipynb_v45(&p);
        let nb2 = emit_ipynb_v45(&p);
        assert_eq!(nb1, nb2);
        validate_ipynb(&nb1).expect("valid nbformat 4.5");

        assert_eq!(sanitize_cell_id("!!!"), "cell");
        assert_eq!(sanitize_cell_id(&"a".repeat(60)).len(), 48);
        assert!(validate_ipynb("{}").is_err());
        assert!(validate_ipynb("\"nbformat\": 4 \"nbformat_minor\": 5").is_err());
        assert!(validate_ipynb(
            "\"nbformat\": 4 \"nbformat_minor\": 5 \"name\": \"sovereign-rust\""
        )
        .is_err());
        assert!(validate_ipynb(
            "\"nbformat\": 4 \"nbformat_minor\": 5 \"name\": \"sovereign-rust\" \"image/svg+xml\" !apr"
        )
        .is_err());
        assert!(validate_ipynb(
            "\"nbformat\": 4\n\"nbformat_minor\": 5\n\"name\": \"sovereign-rust\"\n\"image/svg+xml\"\n\"id\": \"bad id!\","
        )
        .is_err());
    }
}
