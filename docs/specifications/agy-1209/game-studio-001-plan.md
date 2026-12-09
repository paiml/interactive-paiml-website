---
epic: null
status: historical
vendors: []
# These seven lines were added on 2026-12-09 so the repository's spec front-matter check can
# read this file. Everything after the closing line is the original, byte for byte (SHA-256 in SPEC-LEDGER.md).
---
# `GAME-STUDIO-001` — Carbon Architecture Plan (Hydrogen-Amended v2)

**Date:** `2026-12-06`  
**Status:** Locked via `/grill-me` (4/4 decisions) + **Hydrogen Round 1 Fixes Applied**

---

## 1. Locked Design Decisions

1. **URL, Bundle ID & Site Placement:**
   - Lives at **`https://interactive.paiml.com/games/studio/`** (featured CTA at top of `/games/` + cross-linked from `https://noahgift.com/games/` once `GAMES-CLASSIC-001` lands `/games/`).
   - Standalone crate **`crates/gamestudio-web`** (`[lib] name = "gamestudio_web"`, alphanumeric bundle ID **`gamestudio`** → `site/vendor/gamestudio/`, `plain_segment`-clean across both repos).
   - **Hard WASM Gate:** `MAX_WASM_GZ <= 65 * 1024 B` (`66,560 B` `.wasm` gz only, matching `interactive-paiml-website/site/gates/src/lib.rs:19`), achieved via `opt-level = "z"`, `lto = true`, `wasm-opt -Oz`, zero external crates (`serde`, `serde_json`, `sha2` banned), manual byte/float formatters (zero `core::fmt`/`format!` bloat), and a **single unified WebGL2 renderer** for both 2D and 3D!
2. **Unified Single-Context WebGL2 Renderer (Eliminates 2D ↔ WebGL2 `<canvas>` Trap):**
   - **Never** switch a `<canvas>` between `getContext("2d")` and `getContext("webgl2")` at runtime (HTML5 binds context type permanently on first call!).
   - Render **both 2D (orthographic projection) and 3D (perspective projection with clip-space near-plane clipping)** inside **one WebGL2 context** (`TRIANGLES` + `GL_LINES`, `webglcontextlost` calling `ev.prevent_default()` + restoring `[data-sim-poster]`, `webglcontextrestored` recreating shaders/buffers).
   - Only if `canvas.getContext("webgl2")` returns `null` on **initial mount** (e.g. headless `--disable-gpu`), bind a lightweight Canvas2D `moveTo`/`lineTo` fallback drawing the exact same pure-Rust clipped 2D NDC line buffer!
3. **Authoring Model (Declarative Dual-Pane Studio, Full A11y):**
   - **Left Pane (Studio Builder):** Every `<select>` and `<input type="range">` carries an explicit `id` matched by `<label for="...">` (`checks.rs:395-403`), with `<input type="range">` styled `min-height: 44px; accent-color: var(--accent)` using `tokens.toml` vars only; contract toggles use `<button type="button" aria-pressed="...">`.
     - **4 Starter Templates:** `2D Elastic Duel`, `2D Torus Hunter`, `3D Pillar Boss Arena`, `Blank Primitives Sandbox`.
     - **Primitives:** Projection (`2D Ortho` / `3D Perspective`), Topology (`Bounded Box`, `Flat Torus T^2`, `3D Gothic Nave + 4 Pillars`), Physics (`Swept-AABB Elastic`, `Gravity + Thrust`, `SE(2) Ray-Cylinder LOS`), Entities (`Relic Count`, `Boss Phases`, `Speed`, `Obstacle Radius`).
     - **`.apr` AI Brain Workbench:** Swap pre-trained `.apr` brains (`<option data-sha256="...">` emitted by `site-prerender` from `site/assets/games-apr/SHA256SUMS`), **`Train +50 Episodes`**, **`Imitate Me`**, **`Export .apr`**.
     - **Contracts & "Break It" Mutants:** Only contracts/mutants applicable to the active `(Topology, Physics, Entities)` configuration are enabled (inapplicable ones display `N/A` and disabled button state — **zero vacuous `PASS`**!).
     - **Export Panel:** Downloads **Game Spec JSON**, full **`pv validate`-passing Contract YAML**, and **Trained `APR1` Binary** via temporary `<a download href="blob:...">` immediately removed after `.click()` + `Url::revoke_object_url(&url)`.
   - **Right Pane (Live Stage + Contract Monitor):**
     - `<div data-sim-root tabindex="0" role="region" aria-label="Game Studio stage">` containing `<canvas data-sim-canvas data-sim-preset="gamestudio" role="img" aria-label="Interactive Game Studio canvas">` (non-focusable, no `tabindex`), `[data-sim-poster]` (`posters/games/studio.svg <= 4,000 B`), `button[type="button"][data-sim-toggle]`, `[data-sim-reset]`, `[data-sim-scenario]` (`Human / AI`), ASCII telemetry (`[data-sim-steps]`, `[data-sim-invariant]`, `[data-sim-metric]`), and live **Contract Status Table** (`PASS` / `VIOLATION` / `N/A`).

---

## 2. Exact 44-Byte `APR1` Policy Format & Dedicated `site/assets/games-apr/` Pipeline

- **Zero Collision with Existing 55-Model `apr-rt-web` Pipeline:**
  - Dedicated directory **`site/assets/games-apr/`** (`game-stalker.apr`, `game-dodger.apr`, `game-hunter.apr`, `game-baseline.apr` + `SHA256SUMS`), loaded by a dedicated `vendor::load_game_apr_assets()` and synced in `deploy/deploy.sh` (`games-apr/*.apr`), leaving `site/assets/apr/` (`assert_eq!(apr.hashes.len(), 55)`) completely untouched!
- **Exact 44-Byte `APR1` Envelope (`ModelKind::PolicyMlp = 12`):**
  - `[0..4]`: `b"APR1"` · `[4]`: `version = 1` · `[5]`: `model_kind = 12` (`PolicyMlp`) · `[6]`: `variant = 0` · `[7]`: `0u8` · `[8..12]`: `payload_len = 368u32.to_le_bytes()` · `[12..44]`: `payload_sha256: [u8; 32]` (pure-Rust SHA-256).
  - Payload (`368 B` = `92` `f32` LE): `6 -> 8 (tanh) -> 4 (sigmoid)` policy MLP.
- **4-Sigmoid Multi-Key Action Space:**
  - Outputs 4 independent sigmoid channels `a[0..4] in (0, 1)` (threshold `> 0.5`), supporting simultaneous multi-key actions across all templates:
    - `2D Elastic Duel`: `a[0] = up`, `a[1] = down` (`a[2..4]` masked off)
    - `2D Torus Hunter` / `3D Pillar Boss`: `a[0] = fwd/thrust`, `a[1] = turn_left`, `a[2] = turn_right`, `a[3] = fire`
- **Deterministic In-Browser Training (`Xorshift64`):**
  - **`Train +50 Episodes`:** Evolution Strategies (`K = 10` candidates × `5` headless episodes × `200` ticks = `10,000` ticks, `< 50 ms` in WASM), updating weights along reward-weighted gradient and recomputing live 64-hex `APR1` SHA-256.
  - **`Imitate Me`:** Ring buffer of `256` human `(obs_6, action_4_binary)` tuples recorded during Human play; 20 deterministic binary-cross-entropy SGD epochs (`< 15 ms`) update the 92 weights immediately.

---

## 3. Six Non-Vacuous Contracts, All 6 Mutants & `pv validate` Contract Export

Every contract is active **only** when its primitive is present in the current `GameSpec` (else `N/A` + mutant disabled):

| # | Contract ID | Active When | Per-Tick Predicate (Pure Rust) | Matching Known-Bad Mutant (1-to-1) |
|---|---|---|---|---|
| 1 | `studio-bounds-v1` | Always | Box/Nave: `x,z in [-R+r, R-r]`; Torus: full wrap (`if p < 0.0 { p += L }`, `if p >= L { p -= L }`, clamping IEEE-754 `p == L => 0.0`) | `Corrupt Bounds` (disables clamp/wrap) |
| 2 | `studio-pillar-v1` | `pillars.len() > 0` | `dist_xz(entity, pillar_i) >= r_ent + r_pillar - 1e-5` | `Disable Pillar Exclusion` (skips projection) |
| 3 | `studio-swept-v1` | `Physics::SweptElastic` | Swept-AABB substep `travel < min_dim / 2`, zero wall/paddle tunneling | `Disable Swept-AABB` (single Euler step) |
| 4 | `studio-speed-v1` | Always | Elastic: `abs(||v|| - v0) < 1e-6`; Kinematics: `||v|| <= v_max` (0 allowed when stopped) | `Corrupt Speed Bound` (`1.25x` velocity surge) |
| 5 | `studio-relic-v1` | `relics_per_phase > 0 && Playing` | `relics_active + relics_collected == relics_per_phase` | `Break Relic Conservation` (drops relic without count) |
| 6 | `studio-los-v1` | `pillars.len() > 0 && has_beam` | `beam_hit <=> t_target in [0, max_range] && t_target < t_pillar` | `Disable LOS Occlusion` (shoots through pillars) |

- **Full `pv validate`-Passing Contract YAML Export:** Pure-Rust serializer emits a complete `pv` contract YAML (`metadata:`, `vocabulary:`, `shape:` with `closed: true` and `minCount: 1` on every constrained property, `equations:`, `invariants:`, `falsification_tests:`), verified against host `pv validate` in unit/CI tests!

---

## 4. Crate Layout, Keyboard Safety & Site Integration (`interactive-paiml-website`)

- **Pure-Rust Modules (`cargo llvm-cov --manifest-path crates/gamestudio-web/Cargo.toml --lib --fail-under-lines 100`, `Cyclomatic <= 30`, `Cognitive <= 25`, `0 SATD`):**
  - `src/lib.rs`, `src/spec.rs`, `src/apr_brain.rs`, `src/engine.rs`, `src/contracts.rs`, `src/scene.rs`.
- **WASM Mount (`#[cfg(target_arch = "wasm32")]`):**
  - `src/render.rs` (single WebGL2 ortho+perspective renderer + initial-mount Canvas2D fallback + `getComputedStyle` palette + `webglcontextlost`/`webglcontextrestored`).
  - `src/dom.rs` (scoped `[data-sim-root]` keyboard listeners, `canvas` `pointerdown -> root.focus()`, `prevent_default()` only on `Arrow*`/`Space` while `active_element == root`, modifier guard `ctrlKey|metaKey|altKey`, clear `held_keys` on `Escape` / `window`+`root` `blur` / `document` `visibilitychange`, `prefers-reduced-motion` via `match_media`, runtime-only `data-studio-mounted="1"`, immediate `revoke_object_url` on export).
- **Site Integration (`interactive-paiml-website`, after `/games/` merges from Track A):**
  - `site/vendor/gamestudio/` (40-hex `aprender_rev`), `site/assets/games-apr/` + `SHA256SUMS`, `posters/games/studio.svg` (`<= 4,000 B`), `site/prerender/src/{vendor.rs, content.rs, page.rs, poster.rs, style.rs, feed.rs, lib.rs}`, `site/gates/src/{checks.rs, lib.rs}` (`ScriptPolicy::GameStudioBoot`, `find_single_wasm_gz("gamestudio")`, `expected_canonical_urls`, `check_marketing_feed`), `deploy/deploy.sh` (`gamestudio` JS/WASM + `games-apr/*.apr`), and `.github/workflows/gate.yml` (`--lib --fail-under-lines 100`).
