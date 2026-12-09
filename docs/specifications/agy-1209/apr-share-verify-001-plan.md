---
epic: null
status: historical
vendors: []
# These seven lines were added on 2026-12-09 so the repository's spec front-matter check can
# read this file. Everything after the closing line is the original, byte for byte (SHA-256 in SPEC-LEDGER.md).
---
# `APR-SHARE-VERIFY-001` — Carbon Architecture Plan v4: World-Class `apr comply` / `apr score` / `apr test bundle` for Shareable Simulations, `.apr` Models, WASM Apps & Electronic Notebooks

**Date:** `2026-12-06`  
**Status:** v4 — **APPROVED (Hydrogen `pro` Round 4 `VERDICT: PASS`)**

---

## 1. Locked Design Decisions (4/4 from `/grill-me`, Codebase-Reconciled)

1. **Collision-Free `apr` CLI Surface (`crates/apr-cli`, MSRV `1.91` / Toolchain `1.93.0` Clean):**
   - **No collision with existing `apr test` (`extended_commands.rs:575-606`) or global `--json` (`lib.rs:162-164`):**
     - `apr comply <target> [--strict] [--format table|json|sarif] [--lcov <lcov.info>]` — New top-level verb (reuses global `Cli.json`).
     - `apr score <target> [--badge <out.svg>] [--theme obsidian|midnight] [--attestation <out.json>] [--min-score <0..100>] [--lcov <lcov.info>]` — New top-level verb (reuses global `Cli.json`).
     - `apr test bundle <target> [--playbook <file.yaml>] [--browser]` — New `TestSubcommand::Bundle` variant under `ExtendedCommands::Test` (`apr probar bundle <target>` works via existing `#[command(alias = "probar")]`).
   - **`apr-cli` Guard Compliance (`surface.rs`, `hand_list_guard.rs`, `help_producer_truth.rs`, `lint_family_guard.rs`):**
     - `<target>` uses `batuta_common::cli_roles::InputFile` (accepting either a direct `VERIFY.toml` / `<slug>.verify.toml` file OR a bundle directory resolved to `<dir>/VERIFY.toml`); `--lcov`, `--playbook` use `InputFile`; `--badge`, `--attestation` use `OutputPath`.
     - CLI wiring in `apr-cli` lives in `crates/apr-cli/src/commands/share_verify.rs` (NOT `*_lint.rs`, avoiding `lint_family_guard.rs` `InvalidFormat` restrictions) with explicit module-level `#[deny(clippy::unwrap_used)]` (a `restriction` lint active even under `apr-cli/src/lib.rs:24`).
     - Register new top-level verbs (`comply`, `score`) in `contracts/apr-cli-commands-v1.yaml` and `contracts/apr-cli-command-safety-v1.yaml`, and wire any `crates/apr-cli/tests/*.rs` binary integration test in `ci/explicit-test-commands.d/` (satisfying `scripts/check_bin_cli_tests_wired.sh`).
     - All verification logic lives in a new **library-only** workspace crate `crates/aprender-share-verify`:
       - Registered in `scripts/cascade-publish.sh` `TIERS[<=9]` (satisfies `scripts/check_cascade_covers_all_crates.sh` `R1 COVERAGE`).
       - **No `[[bin]]` / `src/main.rs`** (satisfies `scripts/check_binary_debt.sh`).
       - **Zero direct YAML parser dependency** in `aprender-share-verify` (reads `Contract`, `NodeShape`, and `Sigma` exclusively through `aprender-contracts` to avoid dual-parser divergence; uses `toml` for `VERIFY.toml`, `serde_json` for `.ipynb` / `attestation.json`), links leaf crate **`apr-format`** (`crates/apr-format`, MSRV `1.91`, zero ML/GPU deps) for `.apr` binary header/tensor inspection, `flate2` + `tar` for in-memory `bundle.tar.gz` verification, `sha2` (`SHA-256`) for all digests, `unsafe_code = "deny"`, `#![deny(clippy::unwrap_used)]`, and **`100.00%` line coverage**.
   - **Honest Execution Boundary (Zero `wasmtime` MSRV `1.95` Hazard, Zero Shell-Out Default):**
     - `aprender-test-lib/runtime` (`wasmtime 48.0.3`, MSRV `1.95`) and `browser` remain **disabled** (`Cargo.toml:316, 403-411`).
     - Default `apr comply`, `apr score`, and `apr test bundle` are **100% in-process, zero shell-out** on MSRV `1.91` (`1.93.0`): they verify `.wasm` binaries (magic/sections/gzip/no-panic), `.apr` headers/tensors (`apr-format`), `.ipynb` JSON monotonic cell execution (`1..=N`) + canonical cell-output `SHA-256`, strict Zero-JS, `aprender-contracts` (`validate` + `run_sigma_gate_with` + `validate_shapes_strict` + `contract_proof_status_in`), and `LCOV` `100%` coverage.
     - Optional `--browser` on `apr test bundle` is explicitly an opt-in external-runner hook (invoking pinned headless Chrome / `probador` only when requested, and **failing closed with exit code `2` (`"not measured"`)** if absent from `PATH` — never silently skipped as pass); default mode never shells out.

2. **Exact `aprender-contracts` Library Additions (Zero `std::process::exit`, Exact Existing Types):**
   - **`crates/aprender-contracts/src/ontology/shapes.rs`:**
     - Add `pub fn validate_shapes_strict(graph: &Graph, shapes: &[NodeShape]) -> Result<StrictShapeReport, String>` (using existing `&[NodeShape]`), checking per-shape `allowEmpty` anti-vacuity (`empty_shapes`), `uses_resolves` (`unresolved_uses`), `unnameable`, and `judged_by_class: BTreeMap<String, usize>` — returning `Result`, never `std::process::exit`.
   - **`crates/aprender-contracts/src/proof_status.rs`:**
     - Add `pub fn contract_proof_status_in(contract: &Contract, binding: Option<&BindingRegistry>, lean_root: Option<&Path>) -> ContractProofStatus` using the exact existing `ContractProofStatus` / `ProofLevel` / `BindingRegistry` types (avoiding CWD-global `OnceLock` and keeping `L1–L5` including `L5` reachable when bindings + Lean root are provided).
   - **`crates/aprender-contracts/src/schema/parser.rs` & `lint/sigma_gate.rs`:**
     - Add `"shapes.yaml"` to `NON_CONTRACT_FILENAMES` AND update `is_contract_yaml()` (`parser.rs:53-61`) to also exclude `name.ends_with(".shapes.yaml")`, so `collect_yaml_files`, `pv validate`, and `pv lint` never attempt to parse `shapes.yaml` or `<slug>.shapes.yaml` as a `Contract`.
     - Add `pub fn run_sigma_gate_with(sigma: &Sigma, docs: &[(&str, &Path, &str)]) -> SigmaOutcome` in `sigma_gate.rs` accepting **raw YAML strings** (parsed internally as `serde_yaml::Value` so §4.2 `entity:`, `relations:`, and `formal:`/`prose:` keys are preserved — never passing `&Contract` which drops unknown keys), validating against an embedded canonical share-verify `Sigma` ontology when `ontology.yaml` is absent on disk (and on-disk `ontology.yaml` when present).
   - **`crates/aprender-contracts/src/schema/kind.rs` (`SIM-001` Preserved):**
     - Add `ContractKind::Wasm` (`wasm`) and `ContractKind::Notebook` (`notebook`); use existing `ContractKind::ModelFamily` (`model-family`) for models.
     - Keep `SIM-001` (`validator.rs:369-377`) **100% intact** repo-wide: `kind: simulation` contracts retain their internal `shapes:` block (or bundles using external `shapes.yaml` declare `metadata.kind: wasm | model-family | notebook | schema`).

3. **Website-Compatible 3-File Verification Bundle (Supports Unpacked Dirs, `bundle.tar.gz`, AND Flat Multi-Model Dirs):**
   - **Zero Conflicts with `noahgift-website` or `interactive-paiml-website` `MANIFEST.toml` (`#[serde(deny_unknown_fields)]`):**
     - Naming convention supports **both** layouts cleanly:
       - **Per-bundle directory** (e.g. `site/vendor/<slug>/`): `VERIFY.toml`, `contract.yaml`, `shapes.yaml` right beside existing `MANIFEST.toml` + `bundle.tar.gz`.
       - **Flat shared directory** (e.g. `site/assets/apr/` with 55 `.apr` models + `SHA256SUMS`): `<slug>.verify.toml`, `<slug>.contract.yaml`, `<slug>.shapes.yaml` (invoked as `apr comply site/assets/apr/<slug>.verify.toml`), leaving `load_apr_assets()` (`vendor.rs:256-288`) 100% untouched!
   - **Archive Container Support (`archive = "bundle.tar.gz"`):**
     - When `VERIFY.toml` specifies `archive = "bundle.tar.gz"` (optional `archive_sha256`), `aprender-share-verify` verifies the archive's `SHA-256` and reads every declared `.wasm`/`.js` entry **directly from `bundle.tar.gz` in memory** (`flate2` + `tar`), checking uncompressed/gzipped budgets, magic bytes, no-panic imports, and exact per-entry `SHA-256` without requiring extracted files on disk or breaking content-hashed `dist/` filenames!
   - **Strict `VERIFY.toml` Schema (`#[serde(deny_unknown_fields)]`):**
     - `slug`, `kind = "simulation" | "model" | "wasm" | "notebook"`, `version`, lowercase 40-hex `rev`, optional `archive` + `archive_sha256`, `assets: BTreeMap<String, String>` (`relative_path -> lowercase 64-hex sha256`, zero `..` or leading `/`), `max_gzip_bytes`, `replay_seed`, `replay_hash` (`SHA-256`), `zero_js = true`, `no_panic = true`, `title`, `summary`, `canonical_url`, `og_image`.
   - **Strict Zero-JS & No-Scripts Rule:**
     - Rejects any inline `<script>` in bundled `.html` (even containing `"wasm"`), rejects any `.sh` script inside a shareable bundle (repo CI scripts are gated separately by unconditional `bashrs lint` in `SOVEREIGN-GATE-001`), and accepts `.js` entries ONLY if declared with exact `SHA-256` in `VERIFY.toml` AND matching deterministic `wasm-bindgen` / `*_boot.js` structure (banning `eval(`, `new Function`, external `http://`/`https://` `fetch`, and undeclared `.js` files).

4. **Un-Gameable Hard-Fail Jidoka Floor + 100-pt Rubric + Deterministic `attestation.json` & Brand-Safe SVG Badge:**
   - **Hard-Fail Gates (`G1–G5`) — ANY failure forces `COMPLY: FAIL`, caps grade at `F`, score `0`, exit `1`:**
     - `G1 (pv-contract)`: `contract.yaml` valid, non-empty `equations`, `proof_obligations`, and `falsification_tests`, passes `run_sigma_gate_with`.
     - `G2 (shacl-graph)`: `shapes.yaml` passes `validate_shapes_strict` against `extract_bundle_rdf()` with `0` violations, `allowEmpty` forbidden, and ALL required target classes (`Bundle`, `Contract`, `Asset`, plus `NotebookCell` for `kind = "notebook"`) judged (`>= 1` node each).
     - `G3 (wasm-notebook-zerojs)`: Real `.wasm` magic/gzip-budget/no-panic checks (`>= 1` `.wasm` required for `wasm`/`simulation`), strict Zero-JS check, monotonic `1..=N` `.ipynb` cell execution + canonical cell-output `SHA-256 == replay_hash` (for `notebook`).
     - `G4 (artifact-integrity)`: Every asset in `VERIFY.toml` passes relative-path traversal check, exact lowercase 64-hex `SHA-256`, `.apr` header/tensor sanity via `apr-format`, gzip budget, and case-insensitive `"proven"` ban on **human-facing fields** (`title`, `summary`, contract descriptions, HTML fallbacks, and rendered SVG badges — avoiding false positives on schema keys like `provenance` or `PROVENANCE.toml`).
     - `G5 (quality-and-coverage)`: Zero SATD (`TODO`/`FIXME`/`HACK`) in bundle files. **No self-attested coverage bypass:** coverage is NEVER read from `attestation.json`.
       - With `--strict`: **fails closed (`COMPLY: FAIL`)** unless `--lcov <lcov.info>` is provided AND parsed line coverage `== 100.00%`.
       - Without `--strict` and without `--lcov`: records `coverage_verified: false` and withholds the `20 pt` coverage pillar (`A+` impossible without real verified `100%` LCOV!).
   - **100-Point Direct Evidence Rubric (Integer `u8` `0..=100`, Zero `score_contract_weighted` Inflation):**
     - `30` pv/SHACL + `25` WASM/notebook/Zero-JS/replay + `20` real `100%` LCOV coverage + `15` gzip/APR budget margin + `10` shareability/OG/WCAG.
     - Proof Tier (`L1–L5`) reported orthogonally via `contract_proof_status_in()`.
   - **Deterministic `attestation.json`:**
     - Canonical `BTreeMap` key ordering, sorted arrays, integer scores, and `attestation_sha256` computed over the canonical JSON pre-image **with `attestation_sha256` omitted**, then inserted into the final emitted JSON.
   - **Brand-Safe, Palette-Parameterized Zero-JS SVG Badge (`--badge <out.svg> --theme obsidian|midnight`):**
     - `--theme obsidian`: exact `interactive-paiml-website/site/content/tokens.toml` hexes (`#0a0a0a`, `#161616`, `#2e2b24`, `#ebe7dd`, `#ffb000`, `#6bd968`, `#ff5d3b`).
     - `--theme midnight`: exact `noahgift-website/site/gates/shapes.yaml` Midnight-Navy hexes (`#0c1224`, `#141c34`, `#6170a0`, `#ffffff`, `#f5c443`, `#22c55e`, `#f97316`).
     - **CSS Color-Word Safe (`noahgift-website` `brand::check_svg`):** The SVG template, attributes, IDs, and labels contain **zero** CSS color words from `brand.rs` `NAMES` (no `"navy"`, `"green"`, `"black"`, `"blue"`, `"red"`, `"gold"`, `"orange"`, `"white"`, etc. anywhere in raw SVG text — theme name is never emitted into the SVG). Strict XML escaping (`&`, `<`, `>`, `"`, `'`), zero active SVG tags/handlers, `<= 3,000 B`.

---

## 2. Falsification & Verification Checklist (Popperian)
- **Known-Bad Mutant Tests (`100.00%` Covered in `crates/aprender-share-verify`):**
  1. Missing `VERIFY.toml` / `contract.yaml` / `shapes.yaml` -> `COMPLY: FAIL`, grade `F`, score `0`.
  2. Valid bundle + `100%` LCOV + `10/10` shareability, BUT 1 SHACL violation -> `G2` fails, grade `F`, score `0`.
  3. Empty SHACL target class (`allowEmpty` or 0 `Asset` nodes judged) -> `G2` fails (anti-vacuity).
  4. `bundle.tar.gz` archive mode (`site/vendor/<slug>/`) with valid vs tampered entry, AND flat `<slug>.verify.toml` mode (`site/assets/apr/`) with valid vs tampered `.apr` -> exact pass/fail.
  5. `../escape` path, inline `<script>/* wasm */</script>`, undeclared `.js`, or human-facing `"proven"` -> `G3`/`G4` fails loudly; schema key `provenance` does NOT false-positive.
  6. Out-of-order notebook (`[1, 3, 2]`) or `null` `execution_count` -> `G3` fails loudly.
  7. `apr comply --strict` without `--lcov`, OR forged `attestation.json` claiming `coverage: 100` -> fails closed / ignored.
  8. SVG badge with `<script>alert(1)</script>` slug -> XML-escaped, zero raw `<script>`, zero CSS color words from `brand.rs` `NAMES`, passes both Obsidian and Midnight token checks.
- **Zero-Warning & Coverage Mandate:**
  - `cargo fmt --check`, `cargo clippy -p aprender-share-verify -p apr-cli --all-targets -- -D warnings`, `cargo test -p aprender-share-verify -p apr-cli --lib` (`surface_guard_tests`, `hand_list_guard`, `help_producer_truth`), `cargo llvm-cov -p aprender-share-verify --fail-under-lines 100`, `scripts/check_binary_debt.sh`, `scripts/check_cascade_covers_all_crates.sh`, `scripts/check_bin_cli_tests_wired.sh`, `scripts/check_src_test_files_wired.sh`, `scripts/check_msrv.sh`, `pmat comply`, and `pv validate` + `pv lint --gate sigma`.
