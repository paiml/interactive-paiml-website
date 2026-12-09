---
epic: null
status: historical
vendors: []
# These seven lines were added on 2026-12-09 so the repository's spec front-matter check can
# read this file. Everything after the closing line is the original, byte for byte (SHA-256 in SPEC-LEDGER.md).
---
# APR-NOTEBOOKS-001 (v2 — LOCKED) — Sovereign Stack Interactive `/notebooks/` Platform

**Status:** **LOCKED** (5/5 `/grill-me` Decisions + Hardened by **Neon Adversarial**, **Claude Fable 5.1 Architectural**, and **Claude Opus 5.5 MLOps Engineer** Reviews)
**Target Site:** `https://interactive.paiml.com/notebooks/` (`paiml/interactive-paiml-website`)
**Stack Policy:** 100% Sovereign Rust/WASM (`[dependencies]` empty on `wasm32` except `wasm-bindgen = "=0.2.118"`, `js-sys = "0.3.95"`, `web-sys = "0.3.95"`). Native build/test/verification uses `provable-contracts` (`pv`), `pmat`, `probar`, and external golden reference vectors. **Zero** Python/Jupyter server, **zero** hand-written JS, **zero** third-party JS/CDN libraries.

---

## 1. Hardened Architecture (3 Layers, Zero-Dep `wasm32`, `<= 58,368 B` gz)

### 1.1 Three-Crate Dependency Direction (100% Native Coverage + Code-Only WASM Budget)
1. **`crates/gg-core`** (pure Rust, **zero** `web-sys`, `100.00%` native line coverage):
   - **5 Marks:** `point`, `path`, `rect`, `segment`, `text`.
   - **4 Stats:** `identity`, `bin`, `boxplot`, `summary`.
   - **3 Scale Families:** position (`linear`, `log10`), color (`tokens.toml` 12-color discrete stops + `build.rs` precomputed 64/256-entry OKLCh LUT for continuous fills — zero runtime `cbrt`/`sin`/`cos`/`powf` in WASM!), and `facet_wrap` (auto-collapsing to `cols = 1` when CSS width `< 540 px`).
   - **Composed Presets:** Histogram (`bin` + `rect`), Bar (`identity` + `rect`), Heatmap (`identity` + `rect` + OKLCh LUT / single `ImageData` `put_image_data`), Boxplot (`boxplot` + `rect`/`segment`), and Volcano (`point` + 2 threshold `segment`s + `text` callouts). *(Violin/KDE deferred until byte-ledger room is measured.)*
   - **Display List Contract (`PlotIr`):** Emits device-independent primitives (`Rect`, `Line`, `Circle`, `Text`, `Clip`) using a fixed-width text-measurement trait (stubbed in native tests). Shared by Canvas2D painter, `xml_escape()`d SVG serializer, AND `STUDIO-PLAYBACK-001` display-list hashing!
2. **`crates/nb-core`** (pure Rust, **zero** `web-sys`, `100.00%` native line coverage, feature-gated per pack):
   - **Strictly Reactive DAG (Observable/Marimo semantics — no dual Colab stale-cell split):** `Source` (`Dataset`, `Param`, `Selection`) -> `Transform` (compiled scalar Rust kernels, zero `simd128`/`relaxed-simd`) -> `View` (`Plot`, `Table`, `Assertion` on `pv`, prerendered static HTML `Prose`).
   - **Acyclic Cross-Filtering:** Brush selection writes a row-index bitset into a **`Selection` Source node**; downstream filter/stats/table nodes consume it cleanly with zero DAG cycles!
   - **Order-Independent Per-Cell PRNG:** Pinned ChaCha8 algorithm seeded as `seed_c = SHA-256(notebook_seed || cell_id || param_hash)[..8]`, independent of execution order.
   - **Zero `core::fmt::float` / `serde` / `toml` on `wasm32`:** Fixed-point formatters/parsers (reusing `finance-pack-01-web/src/common.rs` discipline), compact `key=val` parameter editor only, `xml_escape()` on SVG, `json_escape()` on `.apr-nb.json`/`.ipynb`.
3. **`crates/nb-pack-{01,02,03}-web`** (thin `web-sys` view + 2 notebooks per pack, `<= 58,368 B` WASM gz, `<= 65,000 B` `.js+.wasm` gz):
   - **PR 1 Byte Ledger Gate:** Measure gz bytes of `gg-core`, `nb-core`, and `nb-view` glue in isolation before adding notebook kernels!
   - **Datasets:** Compiled into compact quantized/delta static slices via hermetic `build.rs` (for small tables like Anscombe/Berkeley/CPI-U) OR shipped out-of-band as static columnar files fetched at boot and SHA-256-verified in Rust (`<= 32 KB` gz/notebook) so the WASM budget stays code-only!
   - **Interaction Split & Mobile `LayoutAudit` Safety (`375×812`):**
     - Hover/zoom/pan live purely in view-domain state (`WheelEvent` `{ passive: false }`); brush writes to the `Selection` Source node.
     - Explicit **Pan/Scroll (`touch-action: pan-y`) vs Brush (`touch-action: none`) mode toggle** via `PointerEvent` + `set_pointer_capture`.
     - Tooltips rendered **inside Canvas2D** + mirrored into `<output aria-live="polite">` (zero `InteractiveSiblingOverlap`).
     - All controls `min-height: 44px; min-width: 44px; flex-wrap: wrap; gap: 8px`, every `<input>`/`<select>`/`<textarea>` paired with `id` + `<label for="...">`, tables wrapped in `.table-scroll { overflow-x: auto; max-width: 100%; }`, strict ASCII telemetry, zero `"proven"` copy.
   - **Exports & Security (`NOTEBOOKS_CSP`):**
     - `NOTEBOOKS_CSP` adds `img-src 'self' data: blob:` (preserving `script-src 'self' 'wasm-unsafe-eval'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'`).
     - PNG export via browser `HtmlCanvasElement::to_blob`, deferred `Url::revoke_object_url` (`set_timeout(..., 5000)` — never synchronous after `a.click()`).
     - `#nb=` URL hash stores **only versioned quantized parameter deltas** (`<= 2,048 B`, `base64url` allowlist, hard domain clamps, zero `innerHTML`).

---

## 2. Wave-1 Seed Notebooks (3 Packs × 2 Notebooks = 6 Cited Notebooks)

| Pack | ID | Domain | Slug | Exact Mathematical, Statistical & Dataset Contract |
|---|---|---|---|---|
| **Pack 01** | **N01** | Data Science | `anscombe-simpson-paradox` | Verbatim Anscombe (1973) `4×11` + Bickel et al. (1975) UC Berkeley 6-dept admissions (`n = 4,526`); `facet_wrap` (`2×2` desktop / `1`-col mobile) + OLS + correlation invariants |
| **Pack 01** | **N02** | Data Science | `bls-cpi-seasonal-decomposition` | Locked BLS CPI-U **NSA** (`CUUR0000SA0`, reused from `finance-datasets.lock.toml`); `ln(CPI)` LOESS-STL (`n_inner = 2, n_outer = 1`, zero dropped endpoints, exact reconstruction `max \|exp(T+S+R) - CPI\| < 1e-9`) |
| **Pack 02** | **N03** | Machine Learning | `bias-variance-regularization` | Disclosed deterministic synthetic generator (fixed train/val split before sweep, Chebyshev/orthogonal `[-1, 1]` basis `1 <= degree <= 12`, standardized features, **unpenalized intercept**, Ridge partial-pivoted Gauss-Jordan + Lasso soft-thresholding CD convergence assertion; links to `/models/ridge-regression/`) |
| **Pack 02** | **N04** | Machine Learning | `roc-pr-calibration-drift` | Disclosed deterministic synthetic drift generator; equal-mass ECE (`clamp(0,1)` + skip empty bins, `0 <= ECE <= 1`), reference-quantile PSI with Laplace smoothing (`alpha = 0.5`, guaranteed `PSI >= 0`), grouped-tie ROC/PR (`(0,1)` anchor, `P==0||N==0` guard); links to `/models/logistic-regression/` |
| **Pack 03** | **N05** | Bioinformatics | `rnaseq-volcano-differential-expr` | Curated open-access Bioconductor `airway` (`GSE52778`, pinned version, explicit precomputed DESeq2 GLM) top variance-ranked subset; exact `bh_fdr` (`f64::total_cmp` sort + backward cumulative min spanning ties -> monotonic `q`, `-log10(q.max(1e-300))`, independent-filtering mask), volcano preset + brush-filtered gene table |
| **Pack 03** | **N06** | Bioinformatics | `protein-kmer-gc-alignment` | Paired **RefSeq mRNA (`NM_000518.5` HBB, Public Domain)** for GC% + canonical DNA k-mers AND **UniProt translation (`P68871`, `CC-BY-4.0` attribution)** for odd-window Kyte-Doolittle (`3..=25`, FASTA/ambiguous-AA stripping, truncated-center bounds) + **BLOSUM62 Gotoh affine-gap (`open = 10, extend = 1`, `Diag > Up > Left`)** Smith-Waterman (`<= 128 aa` single `ImageData` heatmap / `<= 500 aa` alignment, EMBOSS `water` golden vectors) |

---

## 3. Sovereign MLOps Reproducibility, SHACL & Hourly Factory Gates (`N07–N30`)

- **Dataset Lock (`site/content/notebooks/notebooks-datasets.lock.toml`):** Dual `source_sha256` (vendored raw upstream bytes) + `normalized_sha256` + `normalizer_rev` + `accession_version`/DOI + `license_spdx` + `attribution` + per-column `{dtype, unit, range, na_policy}` + redirect-free HTTP-200 citations in `site/content/links.lock.toml`.
- **Canonical Exports (Zero Wall-Clock Timestamps):**
  - `.apr-nb.json`: manifest SHA-256, param-diff SHA-256, dataset SHA-256s, WASM bundle SHA-256, git SHA, `nb-core` version, `notebook_seed`, display-list hashes.
  - `.ipynb` (NBFormat v4.5): valid cell `id`s (`^[a-zA-Z0-9-_]{1,64}$`), non-executable Sovereign CLI / `evcxr` reproduction cells (honest kernelspec, never fake Python `!apr`), `image/svg+xml` plot outputs (byte-identical across browsers), schema-validated in Rust.
- **Notebook Admission Test & `ont:NotebookPage` SHACL (`site/gates/src/shacl.rs` + `shapes.yaml`):** Requires `ont:hasSeed`, `ont:licenseSPDX`, `ont:hasReferenceVector`, `>= 3` prerendered prose cells, `>= 1` `Assertion` cell with `ont:falsifiedBy` (mutation-verified perturbation flipping `OK:` -> `FALSIFIED:`), locked dataset, and sibling `/models/` or `/simulations/` cross-link.
- **Hourly Factory Gates (`N07–N30`, `docs/roadmaps/hourly-factory-queue.yaml`):** WIP = 1, assertion mutation gate, external golden reference vectors, novelty Jaccard `< 0.6` (replacing heavy UMAP with PCA scree/loadings; clearing CFD license before CRISPR), per-pack byte-ledger ratchet, and 1-in-6 audit andon.
- **`CB-200 <= 246` & Real CI Wiring:** Modular `<= 40` LoC / `cy <= 12` / `cog <= 12` functions, zero AST duplication, wired into `site/prerender`, `site/gates` (`check_notebooks_dom`, `check_pack_budget`, `shacl.rs`), `Makefile`, `.github/workflows/gate.yml` (`100%` line coverage), `site/e2e`, and `deploy/deploy.sh`.

---

## 4. Implementation Slices
1. **PR 1 (`paiml/interactive-paiml-website`): `crates/gg-core` + `crates/nb-core` + Byte Ledger Gate + `crates/nb-pack-01-web` (`N01–N02`) + `/notebooks/` Prerender, `ont:NotebookPage` SHACL, `notebooks-datasets.lock.toml`, and `links.lock.toml`.**
2. **PR 2 (`paiml/interactive-paiml-website`): `crates/nb-pack-02-web` (`N03–N04` ML) + `crates/nb-pack-03-web` (`N05–N06` Bioinformatics) + `N07–N30` Hourly Queue Wiring.**
3. **PR 3 (`paiml/interactive-paiml-website`): Wire `/notebooks/` into `STUDIO-PLAYBACK-001` Display-List & Resize Verification + Live Production Deploy to `https://interactive.paiml.com/notebooks/`.**
