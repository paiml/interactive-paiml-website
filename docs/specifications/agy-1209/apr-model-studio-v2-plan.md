---
epic: null
status: historical
vendors: []
# These seven lines were added on 2026-12-09 so the repository's spec front-matter check can
# read this file. Everything after the closing line is the original, byte for byte (SHA-256 in SPEC-LEDGER.md).
---
# World-Class `.apr` Model Studio v2 Plan (Synthesized from 5 Hydrogen CRUX Audits)

> **Status:** Locked via `/grill-me` (4/4 decisions signed off) + synthesized from **5 independent Hydrogen (`pro`) CRUX Audits**:
> 1. **CRUX #1 — Hugging Face Hub / Model Cards (Mitchell et al. 2019)**
> 2. **CRUX #2 — scikit-learn Estimator Diagrams & ML Diagnostics**
> 3. **CRUX #3 — PyTorch Hub / TensorBoard / Netron Binary & Tensor Inspector**
> 4. **CRUX #4 — Plotly / Observable / TF Playground Parameter Workbench**
> 5. **CRUX #5 — Kaggle / DeepLearning.AI / Fast.ai Guided Learning & Comparison**

---

## 1. Root-Cause Summary of Current `/models/` Defects (Why It Felt "Crappy")

1. **Metadata–Artifact Dishonesty (CRUX #1 & #3):** `neural.toml` advertises `1.54B weights` / `apr-v2-q4k` while `/apr/*.apr` blobs are `176 B–11,645 B` `APR1 v1` reference artifacts — with hidden SHA-256 digests and **zero `.apr` download links**.
2. **Collapsed, Unsearchable Catalog (CRUX #1 & #5):** `/models/` hides **45 of 55 models** inside collapsed `<details>`, breaking `Ctrl+F`, task discovery, and side-by-side comparison.
3. **Blind, Frozen, Unlabeled Canvas (CRUX #2, #3, #4):** `render.rs` has **zero `fill_text` calls** (no axes, ticks, legends, or class/token labels), stamps meaningless 2D dots on bar charts/spectrograms/NLP, has **no `Q4_K`/`Q8_0` render arms**, double-hashes every `.apr` decode (`from_bytes`), omits norm division in `embed_cosine`, and ships **hardcoded placeholder metrics** in `train.rs` while leaving decoded `MlpModel::history` and `KMeansModel::margin_grid` unused!
4. **Zero Interactivity, Falsification, or Guided Learning (CRUX #4 & #5):** Only 1 button (`Reset Query`) + `pointerdown`-only canvas (zero keyboard access, zero sliders, zero hover crosshair, zero `.apr-editor` `OK -> FALSIFIED -> Repair` + `#p=` URL sharing, zero plain-English intuition, zero worked example trace, zero sibling comparison table).
5. **Tight WASM Headroom (CRUX #1–#4):** `apr_rt_web_bg.wasm` is `48,437 B` gz vs `MAX_MATH2_WASM_GZ = 51,200 B` (`50 KiB`) — only `~2.7 KB` gz left unless we strip dead payloads (`margin_grid`, `kv` monomorphization) and/or promote `apr_rt` to the standard pack budget (`MAX_PACK_WASM_GZ = 58,368 B`, `57 KiB`)!

---

## 2. World-Class Architecture (Zero Hand-Written JS, Pure Rust+WASM + Prerendered HTML)

### A. `/models/` Faceted Workbench (`ScriptPolicy::Zero` — Zero JS!)
- **Open All 55 Models:** Replace collapsed `<details>` with zero-JS **CSS radio facets** (`<input type="radio" class="sr-only">` + `<label for class="pill">`) filtering by **7 Families** (`linear`, `trees`, `clustering`, `bayesian`, `neural`, `timeseries`, `nlp`) and **Task** (`Regression`, `Classification`, `Clustering`, `Anomaly`, `Forecast`, `NLP/Sequence`), keeping all 55 cards in DOM for `Ctrl+F`.
- **Top-Level "Pick by Task" Quick Guide + Family Comparison Matrices:** `.table-scroll` wrapping `<table class="compare-table">` comparing **Model | Task | Complexity | Interpretability | Non-Linear? | Artifact Size | Primary Failure Mode**.
- **Dense `.model-card`:** Badge row (`model_id`, `task`, `LIVE WASM`, `CONTRACT PASS`), title, 2-line summary, `<dl class="card-specs">` (`Params`, `APR1 Size`, `Format`), and CTAs (`Try Live` -> `/models/<slug>/#stage`, `Download .apr`).

### B. `/models/<slug>/` 2-Column Model Studio (`.model-hub-grid`)
1. **Above-the-Fold Hub Header:** Breadcrumb, `<h1>`, badges (`model_id`, `task`, `APR1 v1`, `MIT/Apache-2.0`, `CONTRACT PASS`), 1-line summary.
2. **Left Column (`minmax(0, 1fr)`):**
   - **Plain-English Intuition & Decision Card (`.decision-card`):** *How It Thinks* (2 sentences), *Use When* / *Avoid When*, and clickable *Pick Instead* sibling links.
   - **Prerendered Estimator Pipeline Diagram (`.estimator-diagram`):** Zero-JS scikit-learn style flow: `[Input Schema] -> [Estimator + Hyperparameters] -> [APR1 SHA-256 Artifact] -> [Output Head & Contract]`.
   - **Interactive WASM Workbench (`#stage`, `tabindex="0"`, `role="region"`):**
     - **2-Panel Diagnostic Canvas (`render.rs`):** Left 58%: primary surface/curve with numeric axes, ticks, legends/colorbars (`tokens.toml` palette ONLY), dashed `p=threshold` contour, hover crosshair tooltip (`pointermove` coalesced to single `rAF`, `0%` idle CPU). Right 42%: family-specific real diagnostic plot (**Classification:** Confusion Matrix + ROC/AUC; **Regression:** Predicted vs Actual / Residuals; **Clustering:** Silhouette/Elbow/Scree; **Neural/NLP:** `MlpModel::history` loss/acc curve, `Q4_K`/`Q8_0` `|W_fp32 - W_q|` error histogram + exact cosine, labeled attention/token bars).
     - **Live Parameter & What-If Sliders (`.studio-field` + `<label for>`):** `x1`, `x2`, `threshold` / `alpha` / `temperature` / `k` + 2–3 one-click **"Try This" Guided Challenge** buttons (`[data-apr-challenge]`) + `[data-apr-bars]` instant probability/residual gauge bars + real `Performance.now()` `p50 / p95 µs` latency readout (`[data-apr-latency]`).
     - **`.apr-editor` Contract Falsification & `#p=` Shareable URL:** `<details class="apr-editor" data-apr-editor>` with `textarea[data-apr-spec]`, `[data-sim-invariant]` (`OK:` / `FALSIFIED:` ASCII-only), `button[data-apr-fix]` ("Repair Model Contract"), and `input[readonly][data-apr-share-url]`.
   - **Worked Example Trace (`.worked-trace`):** Concrete numeric substitution linking MathML equation directly to a `"Load Worked Query"` button (`[data-apr-query]`).
   - **Mitchell et al. Model Card & Sibling Comparison Table:** *Intended Use*, *Limitations & Browser Reference Scope* (honestly distinguishing compact `APR1` browser weights from full-scale checkpoints), *Mathematical Formulation* (`<math>`), and `.table-scroll` sibling `.compare-table` (`aria-current="page"` on current row).
3. **Right Sticky Column (`minmax(290px, 360px)`, stacks to `1fr` at `<= 900px`):**
   - **Live `.apr` Binary Artifact Inspector (`[data-apr-inspector]`):** Populated in WASM from fetched bytes — header (`APR1`, exact byte size, verified 64-hex SHA-256 badge, `<a download>` link), **Tensor Table** (`[data-apr-tensors]`: `name | shape | dtype | bytes | min | max | mean | std | zero%`), **Weight Distribution Histogram** (`[data-apr-hist-canvas]` + `<select id="apr-tensor-select">` with `<label for>`), and **Layer DAG / MACs** (`[data-apr-graph]`).
   - **CSS-Radio Tabbed "Use This Model" (`apr CLI` | `Rust (aprender)` | `Python`):** Zero-JS tabs with copyable verified snippets.

### C. `crates/apr-rt-web` Engineering & Budget Plan
- Fix double-decode SHA-256 (`models.rs:1738-1750`), fix `embed_cosine` norm division (`models.rs:1172-1192`), fix `BayesianModel::nb_posterior` log-priors (`models.rs:1453-1473`), strip unused `KMeansModel::margin_grid` (`~5 KB`), compute **real** summary metrics (`Acc`, `F1`, `ROC-AUC`, `R²`, `RMSE`, `MAE`, `Silhouette`, `Brier`) from decoded `.apr` weights + validation points (zero hardcoded placeholder metrics in `train.rs`!), and keep unified `apr_rt_web_bg.wasm <= 58,368 B` gz (`57 KiB` `MAX_PACK_WASM_GZ`, safe baseline `wasm-opt`, `WebAssembly.validate() == true`, `100.00%` `llvm-cov`).
- **Zero `"proven"`/`"provenance"`/`"proving"` substrings** in any rendered HTML/TOML/WASM text.

---

## 3. Falsifiable Verification Matrix
1. **`cargo test` + `cargo llvm-cov --fail-under-lines 100`** on `crates/apr-rt-web`, `site/prerender`, and `site/gates`: real metrics match brute-force references within `1e-5`, all 55 `.apr` blobs decode single-pass with non-empty `tensor_inventory()` & `graph_layers()`, `Q4_K`/`Q8_0` `dequant_cosine >= 0.995`, zero hardcoded metric constants.
2. **`site-gates` + `pv` SHACL:** `/models/` `0` `<script>` tags + `55` non-collapsed `.model-card`s; all 55 `/models/<slug>/` pages render `.decision-card`, `.estimator-diagram`, `[data-apr-inspector]`, `[data-apr-editor]`, `.worked-trace`, `.compare-table`, `<a href="/apr/<slug>.apr" download>`, `<label for>` on every control, `tokens.toml`-only hexes, and `apr_rt` WASM `<= 58,368 B` gz.
3. **`probar` `LayoutAudit` + E2E (3 viewports `1440x900`, `768x1024`, `375x812`):** `0` overflow/overlap/clipped/small-target defects across `/models/` + all 55 `/models/<slug>/`, slider & challenge mutations update `[data-apr-metric]` + `[data-apr-bars]`, `OK -> FALSIFIED -> Repair -> OK` + `#p=` URL roundtrip verified, `0` idle `rAF` frames, `p95 <= 16.67 ms` SwiftShader.
