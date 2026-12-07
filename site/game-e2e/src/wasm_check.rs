//! WebAssembly binary validation catching experimental/corrupt value types (e.g. WasmGC 0x1/0x6b).

use crate::pixel::sha256_hex;
use std::fs;
use std::path::{Path, PathBuf};
use wasmparser::{Validator, WasmFeatures};

/// Validation verdict for a single vendored `.wasm` module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WasmCheckResult {
    pub rel_path: String,
    pub bytes: usize,
    pub sha256: String,
    pub valid: bool,
    pub error: Option<String>,
}

/// Baseline browser WebAssembly feature set matching Chrome/Firefox/Safari without WasmGC.
/// Note: `GC_TYPES` is required by `wasmparser` alongside `REFERENCE_TYPES` for `externref`
/// tables in vendored `demos`/`sim` bundles; `WasmFeatures::GC` itself stays strictly disabled.
#[must_use]
pub fn baseline_wasm_features() -> WasmFeatures {
    WasmFeatures::FLOATS
        | WasmFeatures::MUTABLE_GLOBAL
        | WasmFeatures::SATURATING_FLOAT_TO_INT
        | WasmFeatures::SIGN_EXTENSION
        | WasmFeatures::REFERENCE_TYPES
        | WasmFeatures::MULTI_VALUE
        | WasmFeatures::BULK_MEMORY
        | WasmFeatures::GC_TYPES
}

/// Validate a raw WebAssembly binary slice against baseline browser features.
#[must_use]
pub fn validate_wasm_bytes(rel_path: &str, bytes: &[u8]) -> WasmCheckResult {
    let sha256 = sha256_hex(bytes);
    let mut validator = Validator::new_with_features(baseline_wasm_features());
    match validator.validate_all(bytes) {
        Ok(_) => WasmCheckResult {
            rel_path: rel_path.to_string(),
            bytes: bytes.len(),
            sha256,
            valid: true,
            error: None,
        },
        Err(e) => WasmCheckResult {
            rel_path: rel_path.to_string(),
            bytes: bytes.len(),
            sha256,
            valid: false,
            error: Some(e.to_string()),
        },
    }
}

/// Validate every `.wasm` file in `files` relative to `public_dir`.
pub fn validate_all_wasm(
    public_dir: &Path,
    files: &[PathBuf],
) -> Result<Vec<WasmCheckResult>, String> {
    let mut out = Vec::with_capacity(files.len());
    for path in files {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let rel = path
            .strip_prefix(public_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push(validate_wasm_bytes(&rel, &bytes));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_minimal_wasm_and_rejects_corrupt_value_type_0x1() {
        assert!(!baseline_wasm_features().contains(WasmFeatures::GC));
        // Minimal valid WASM module: magic + version 1 + empty type section.
        let valid_wasm = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
        let ok = validate_wasm_bytes("ok.wasm", &valid_wasm);
        assert!(ok.valid, "{ok:?}");
        assert_eq!(ok.bytes, 8);
        assert_eq!(ok.sha256.len(), 64);

        // Mutated type section declaring invalid value type 0x01 (Chrome CompileError 0x1 pattern).
        let corrupt_wasm = [
            0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // header
            0x01, 0x05, 0x01, 0x60, 0x01, 0x01, 0x00, // type section: func(0x01) -> ()
        ];
        let bad = validate_wasm_bytes("bad.wasm", &corrupt_wasm);
        assert!(!bad.valid);
        assert!(bad.error.is_some());

        let tmp = std::env::temp_dir().join(format!("ipaiml-wasm-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let f = tmp.join("ok.wasm");
        fs::write(&f, valid_wasm).unwrap();
        let res = validate_all_wasm(&tmp, std::slice::from_ref(&f)).expect("read");
        assert_eq!(res.len(), 1);
        assert!(res[0].valid);
        assert!(validate_all_wasm(&tmp, &[tmp.join("missing.wasm")]).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
