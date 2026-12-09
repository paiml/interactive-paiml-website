---
epic: null
status: historical
vendors: []
# These seven lines were added on 2026-12-09 so the repository's spec front-matter check can
# read this file. Everything after the closing line is the original, byte for byte (SHA-256 in SPEC-LEDGER.md).
---
# `APR-MAP-001` (`MAP-9` Closure + `/maps/us-economic-atlas/`) Plan (v2)

> **Status:** **v2 — Ready for Implementation.** Locked via `/grill-me` (4/4 decisions signed off) and hardened against all 3 independent reviews:
> 1. **Neon (`pro`) Adversarial Review** — standalone `maps-web` (`<= 58,368 B` WASM gz) + compact binary columnar bundle (vs `845 KB gz` Arrow/Parquet), loopback-only `?ws=` validator + strict CSP + frame caps, zero `"proven"`/`"provenance"`/`"proving"` substrings in HTML, `tokens.toml`-only SVG posters, `ScriptPolicy` + `shapes.yaml` + `deploy/deploy.sh` updates, `wasm-opt` baseline flags (never `--all-features`), `820px` tablet sheet breakpoint, `MAP-9` `wasm_only.txt` + one-colour mutation proof.
> 2. **Hydrogen (`pro`) Data Science Methodology Review** — `AlbersUsa` Aleutian antimeridian fix (`[-180, -129] ∪ [170, 180]`) + explicit `0.35×` linear (`0.1225×` area) Alaska inset disclosure + true geographic `km²` (`ALAND`) weighting; exact numerator/denominator ratio aggregation (`U/L`, `Pop/ALAND`, `Renewable/Total`, `MWh/Pop`) and official jurisdiction-level ACS `B19013`/`B19083` for the 51-state table; `f32::NAN` sentinel + 45° diagonal `NA` hatching + `Log1p` (never conflating `0.0` with `NA`); 256-entry OKLab Viridis/Cividis/RdBu LUTs (`mean_temp_c` anomaly centered at `0°C` vs 1991–2020 norm, `precip_mm` `RobustLinear [p2, p98]`); `2024 USD` CPI-U-RS deflation + 2020 canonical FIPS crosswalk (CT 9 Planning Regions -> 8 counties); Freedman–Diaconis fixed-edge histograms; Pearson $r$ + Spearman $\rho$ at coarsest common unit; mandatory ecological fallacy & Simpson's paradox disclosure.
> 3. **Hydrogen (`pro`) Performance Review** — standalone zero-heavy-dep `crates/maps-web` (`<= 58,368 B` gz WASM + `<= 120 KB` gz eager data = `<= 175 KB` gz total, beating `250 KB` ceiling); true 3-layer offscreen canvases (`base_canvas`, `lens_canvas`, `overlay_canvas`) using precomputed hex scanline RGBA `Framebuffer` + single `putImageData` (`~3.5–7.0 ms` p95 on SwiftShader vs `73–90 ms` Canvas2D paths); O(1) axial hex picking + O(1) viewport culling; `[u64; 76]` bitset brushing (`0` allocations); virtualized `<= 20`-row `DataTable` with `Vec<u16>` permutation sort; explicit `--content-encoding gzip` + immutable cache headers in `deploy/deploy.sh`.

---

## 1. Two-Part Delivery Architecture (True `MAP-9` Closure + Fast Public Web Atlas)

### Part A — Upstream `paiml/aprender` `MAP-9` Fixes & Closure Receipt
Fix the upstream blockers uncovered by the 3 reviews directly in `paiml/aprender` (and commit the final `MAP-9` closure receipt on `APR-MAP-001`):
1. **`AlbersUsa` Alaska antimeridian box (`crates/aprender-viz/src/geo/projection.rs`):** Extend Alaska longitude containment to `[-180.0, -129.0] ∪ [170.0, 180.0]` (`lat in [51.0, 72.0]`) so Aleutians West (`02016`) never triggers `GeoError::NoSubRegion`.
2. **`bundle/build.rs` Projection + Aggregation Modes:** Parameterize projection (`AlbersUsa` | `Mercator`), add per-column `ColumnMode` (`ExtensiveSum`, `IntensiveAreaWeighted`, `Ratio { num, den }`), and allow nullable CSV values (`""`, `"NA"`, suppression sentinels -> `NaN`).
3. **`ColorScale` & `LiveColumns` `NaN` Hygiene:** Guard `ColorScale::scale(NaN)` from clamping to `0.0`; allow `f32::NAN` as explicit `NO_DATA` in `LiveColumns` (while still rejecting `±Inf`), and unify `delta_wire` (`0xD1`) binary frame decoding in `WebSocketClient`.
4. **`MAP-9` Closure Receipt:** Record live URL `https://interactive.paiml.com/maps/us-economic-atlas/`, SHA-256 bundle/WASM digests, `wasm_only.txt` coverage, planted one-colour mutation proof, `FROZEN_VIOLATIONS`/`FROZEN_GATED` non-regression check, and SwiftShader `frame_p95_ms <= 16.67 ms` receipt.

### Part B — `paiml/interactive-paiml-website` (`/maps/` & `/maps/us-economic-atlas/`)
- **Crate:** Standalone pure-Rust `crates/maps-web` (`opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`, zero `parquet`/`arrow`/`zstd`/`roxmltree`/`png`/`serde_json`).
- **Budget:**
  - `maps_web_bg.wasm`: **`<= 58,368 B` gz** (`57 KiB`, fitting existing `MAX_PACK_WASM_GZ`!)
  - `maps_web.js + maps_boot.js`: **`<= 10,000 B` gz** (total WASM+JS `<= 65,000 B` gz!)
  - Eager columnar binary payload (`maps/us-economic-atlas/atlas.<sha16>.bin.gz` + `manifest.json`): **`<= 120 KB` gz** (`~55–70 KB` gz for 4,807 hex topology + quantized `u16` 8-lens snapshot + 51 state rows + 25-year BLS LAUS state series + coarse state borders) -> **Total eager transfer `<= 175 KB` gz** (well under `250 KB` gz!).
- **Pure-Rust / `dom.rs` Split:** 100% of projection (`AlbersUsa` 50 states + DC), axial hex picking/culling, 256-entry OKLab LUTs, `NA` diagonal hatching, Freedman–Diaconis histogram + `[u64; 76]` bitset brush, `SummaryStats`, Pearson $r$ / Spearman $\rho$, `DataTable` permutation sort, `LiveColumns` `0xD1` delta replay, `?ws=` loopback validator, and URL hash codec live in pure target-agnostic Rust modules (**`100.00%` `cargo llvm-cov`** on host). `web_sys`/`Canvas2D`/`WebSocket` live strictly in `dom.rs` (`#[cfg(target_arch = "wasm32")]`).

---

## 2. The 8 US-Gov-PD Lenses (`50 States + DC`, `2000..2024`)

| # | Lens ID | Agency & Series (`US-Gov-PD`) | Resolution & Aggregation | Scale & 256-OKLab LUT |
|---|---|---|---|---|
| 1 | `median_income` | Census SAIPE (`2000–2023/2024`, deflated to **2024 USD** via BLS CPI-U-RS) + official ACS `B19013` state values | County (`household-weighted` hex; official state row) | `RobustLinear [p2, p98]`, **Viridis** |
| 2 | `unemployment_rate` | BLS LAUS County & State Annual (`2000–2024`) | County (`Σ Unemployed / Σ Labor Force`) | `Linear [0, p98]`, **Cividis** |
| 3 | `gini_index` | Census ACS 5-Year `B19083` (`2006–2023`; `2000–2005` explicitly `NA` hatched) | County (non-decomposable: display median/IQR across brushed counties, official state `B19083` in table) | `Linear [0.35, 0.55]`, **Viridis** |
| 4 | `population_density` | Census Intercensal/Decennial Pop / fixed 2020 `ALAND` ($\text{km}^2$) | County (`Σ Pop / Σ ALAND_km2`, never projected plane area!) | `Log1p`, **Viridis** |
| 5 | `renewable_share` | U.S. EIA Historical State Net Generation (`2000–2024`, excl. pumped storage) | **State-Level (`N=51`)** (`Σ Renewable / Σ Total Gen`) — explicitly badged | `Linear [0, 100%]`, **Cividis** |
| 6 | `electricity_mwh_per_capita` | U.S. EIA State Net Generation / Census State Pop (`2000–2024`) | **State-Level (`N=51`)** (`Σ MWh / Σ Pop`) — explicitly badged | `Log1p`, **Viridis** |
| 7 | `temp_anomaly_c` | NOAA NCEI `nClimDiv` Annual Temp minus `1991–2020` Baseline (`2000–2024`) | County (true geographic area-weighted mean) | `Diverging { pivot: 0.0 }` symmetric, **RdBu** |
| 8 | `precip_mm` | NOAA NCEI `nClimDiv` Annual Precipitation (`2000–2024`) | County (true geographic area-weighted mean) | `RobustLinear [p2, p98]`, **Cividis** |

- **Data Lineage Lockfile (`site/content/maps/maps-datasets.lock.toml`):** Records `agency`, `dataset_id`, `raw_url`, `retrieved_at`, `license_spdx = "US-Gov-PD"`, `raw_sha256`, `crosswalk_sha256` (2020 canonical FIPS including CT 9 Planning Regions -> 8 counties), `cpi_base_year = 2024`, `aggregation_mode`, `spatial_resolution`, and `bundle_sha256`.

---

## 3. Rendering, Security, Accessibility & Site-Gate Compliance

1. **True 3-Layer Offscreen Canvas + Scanline `ImageData` (`<= 7 ms` p95 SwiftShader):**
   - `base_canvas` (viewport + `160px` margin): state borders + graticule + hex outlines. Pan within `160px` = `0` base renders (`drawImage` blit `<= 0.15 ms`).
   - `lens_canvas` (viewport + `160px` margin): precomputed hex scanline span mask -> `u32` slice fill into pre-allocated `[u8; W*H*4]` RGBA buffer with 256-entry OKLab LUT + 45° diagonal `NA` hatching -> single `putImageData` (`~2 ms`).
   - `overlay_canvas` (viewport): hovered hex, selected state outline, brushed cell highlights (`<= 0.4 ms`, `0` base/lens renders).
   - **Zero per-frame heap allocations** in the 60 Hz time-lapse loop (`rgba` buffers, `[u64; 76]` brush bitset, `dirty_cells` all pre-allocated).
2. **Security & Offline Resilience:**
   - **Loopback-only `?ws=` validator:** Permits ONLY `ws://127.0.0.1:<port>/map/feed/...`, `ws://localhost:<port>/map/feed/...`, or `ws://[::1]:<port>/map/feed/...`. Rejects all remote hosts, credentials-in-URL, `http://`, `https://`, `javascript:` with visible read-only status pill (`Offline: static bundle`) and zero reconnect spam.
   - **Strict CSP** on `/maps/*`: `default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data:; connect-src 'self' ws://127.0.0.1:* ws://localhost:*; object-src 'none'; base-uri 'none'`.
   - **Frame caps:** Cap WS binary frames at `256 KiB` and validate `n <= 4807` before reading.
3. **Site-Gates, SHACL, Palette & `LayoutAudit` Compliance:**
   - **Zero `"proven"` / `"provenance"` / `"proving"` substrings** anywhere in rendered HTML/JSON (use `"source checksums"`, `"data lineage"`, `"cryptographic manifest"`, `"verified"`).
   - **SVG poster (`posters/maps/us-economic-atlas.svg`):** Uses strictly `tokens.toml` palette hexes; Viridis/Cividis/RdBu LUTs live strictly inside WASM `<canvas>` rendering.
   - **Responsive & Accessible UI:** Every `<input>`/`<select>` has explicit `id` + `<label for>`; dock collapses to responsive bottom sheet at **`<= 820px`** (covering `768×1024` tablet & `375×812` mobile); virtualized `DataTable` (`<= 20` visible rows) keeps `LayoutAudit` `O(N²)` overlap check `< 2 ms` with `0` defects across all 3 viewports.
   - **Mandatory Disclosures:** Legend discloses `Alaska 0.35× linear (0.1225× area) inset`; inspector dock footer discloses ecological fallacy, Simpson's paradox, ACS 90% MOE, and `[State-Level, N=51]` EIA resolution.
   - **`deploy/deploy.sh`:** Add explicit `maps/maps_*.js`, `maps/maps_*.wasm`, and `maps/us-economic-atlas/*` checks to `validate_public_dir` and S3 sync passes with `--content-encoding gzip` + `Cache-Control: public, max-age=31536000, immutable` on content-hashed data chunks.
