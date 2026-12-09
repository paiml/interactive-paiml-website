---
epic: null
status: historical
vendors: []
# These seven lines were added on 2026-12-09 so the repository's spec front-matter check can
# read this file. Everything after the closing line is the original, byte for byte (SHA-256 in SPEC-LEDGER.md).
---
# `aprender-simulate-yaml` — Declarative Provable Simulations & Games Plan (v3)

> **Status:** Revision v3 — incorporates all 5 `/grill-me` decisions AND resolves all Neon Round 1 & Round 2 blockers. Ready for Neon Round 3 sign-off (`VERDICT: PASS`).
> **Target Repository:** `paiml/aprender` (clean worktree off `origin/main`)
> **Workspace Integration:** Leaf crate `aprender-simulate-yaml` consumed by existing `aprender-simulate` (`simular`), `apr sim` CLI, `contracts/sim-spec-v1.yaml`, and `aprender-simulate-demos-webgl`'s `data-sim-*` DOM contract.

---

## 1. Locked Design Decisions (`/grill-me` + Neon Rounds 1–2 Resolutions)

| # | Dimension | Locked v3 Design |
|---|---|---|
| 1 | **Leaf Crate & Cascade Publish** | Dedicated **leaf** publishable workspace crate `crates/aprender-simulate-yaml` (`[lib] name = "simular_yaml"`, no `publish = false`, **zero** dependency on `aprender-simulate` so there is no Cargo cycle; any optional bridge into `edd::v2`/`determinism` lives inside `crates/aprender-simulate`). Registered in `scripts/cascade-publish.sh` strictly before `TIERS[10]` (`apr-cli`) and `TIERS[13]` (`aprender-simulate`). Core (`default-features = false`) depends only on `serde`, `serde_json`, `sha2`, `libm`, `thiserror` (zero `clap`/`regex`/`rand`/`apr-format`). Full YAML parsing (`serde-saphyr`) is behind the `yaml` feature (`std`, enabled by default on native, disabled on `wasm32`). Pure-byte `.apr` v1/v2 MLP tensor reader included directly. |
| 2 | **Mechanics Expressiveness (Hybrid)** | **Zero ad-hoc Rust per domain:** (a) `kind: simulation` uses a generic smooth ODE state-vector (`state`, `deriv`, and discrete mode-switching `events` with fixed-tick substep splitting); (b) `kind: game` uses verified rigid/swept-collision 2D/3D primitives (`rect`, `circle`, `wall`, `goal`, `pong_elastic` speed-preserving kinematic reflection, contact triggers) + explicit `.apr` model source (`weights_b64` or `model_path`) and `input_norm` (`mean`, `std`) tensor I/O bindings. |
| 3 | **Dual-Mode Contracts & Sound Repair** | **Strict CLI/CI mode** fails closed on any invalid YAML, unknown field, SHACL violation, or failed invariant. **Browser Studio mode** evaluates contracts every fixed tick without panicking (`OK` / `FALSIFIED { id, expr, lhs, rhs, residual }`). **`repair()` soundness:** static DAG acyclicity check on repair dependency graph at validation time; box clamp `[min, max]` applied **both before and after** every projection pass (max 8 passes); explicit fixed-point check (`|x_{k+1} - x_k| == 0`) or loud `Unrepairable` error. |
| 4 | **`apr sim` CLI & Surface Lock Integration** | **No CLI collision:** `apr sim` ALREADY mounts `simular::cli::Commands` (`crates/apr-cli/src/commands_enum.rs:1000-1001`, `dispatch.rs:81-94`, `crates/aprender-simulate/src/cli/args.rs`). Existing `apr sim validate` and `apr sim run` auto-detect `sim_version: "1.0"` manifests and dispatch to `simular_yaml`. New `repair` (PR 1) and `bundle` (PR 2) subcommands are added inside `simular::cli::Commands` (using `clap` derive only, preserving single foreign mount in `surface.rs`) AND updated in lockstep across all 6 locked surface/reach files: `contracts/bin-apr-cli--apr-v1.yaml`, `contracts/bin-aprender--apr-v1.yaml`, `contracts/bin-aprender-simulate--aprender-simulate-v1.yaml`, `contracts/apr-cli-commands-v1.yaml`, `docs/audits/surface_audit.csv`, and `crates/apr-cli/tests/beat_apr_sibling_cli_reach.rs` (`SIM_COMMANDS`). |
| 5 | **`pv` / SHACL Contract Placement** | **Top-level `contracts/sim-spec-v1.yaml`** (matching `contracts/sim3d-spec-v1.yaml`, outside `contracts/simular/` so `check_symbolic_simular.rs`'s `files.len() == 4` assertion is untouched). Includes full `metadata:` (with `valid_under:` so `ont7_valid_under_gate.rs` stays within `contracts/lint-baseline.json`), `equations:`, `proof_obligations:`, `falsification_tests:`, and `shapes:` blocks (forbidding `and`/`xone`/`sparql`/`targetNode`, nested `node > 1`, and `or`/`not` on properties). Explicit N-Triples extractor (`simular_yaml::emit_rdf_nt`) emits fully expanded `https://paiml.com/sim#` IRIs with **zero blank nodes** for `pv shape-validate` / `pv lint --gate shapes`. Update `crates/aprender-contracts-cli/tests/repo_tree_pv.rs` (`shapes_n` / `plant_violations`) in lockstep. |
| 6 | **Cross-Platform Determinism** | Pure-Rust `libm` crate (`libm::sin`, `cos`, `log`, `exp`, `sqrt`, `hypot`) across both native and `wasm32`, `#![deny(clippy::imprecise_flops)]`, `-0.0 -> +0.0` canonicalization, immediate `NaN`/`Inf` rejection, integer `dt_ns: u64` step clock (matching `aprender-simulate/src/determinism.rs`), and canonical `1e-9` fixed-point quantized telemetry SHA-256 hashing so `x86_64`, `aarch64`, and `wasm32` produce byte-identical trajectory digests. |
| 7 | **WASM Studio & Size Budget (`<= 65,000` B gz)** | `crates/aprender-simulate-yaml-wasm` is marked `publish = false`. Keep `serde-saphyr` and SHACL **out of `wasm32`**. `apr sim bundle` compiles validated YAML -> compact JSON (or typed binary IR if size spike warrants) for the generic WASM player. In-browser Studio edits are scoped strictly to **`parameters.*.value` sliders/key=val overrides, presets, `#p=` URL overrides (validated on load), and parameter-block `Repair`** (no nested YAML AST reparsing in WASM). Gate PR 2 early on a measured `wasm32` size spike against `SIM_ENVELOPE = 65_000` bytes gz combined (`.wasm` + JS glue) using exact `build_wasm.sh` flags (`wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-reference-types`), with Canvas2D-only / binary-IR fallback if `serde_json` + `libm` + WebGL2 approaches 65 KB. |
| 8 | **2-Stage PR Plan** | **PR 1:** `docs/specifications/aprender-simulate-yaml.md` (dated ISO `YYYY-MM-DD` in header) + leaf `crates/aprender-simulate-yaml` (core IR, bounded math/boolean DSL, `libm` smooth RK4 + substep event splitting + swept 2D game engine, pure-byte `.apr` MLP reader, DAG `repair()`, N-Triples emitter, `100.00%` line coverage) + `contracts/sim-spec-v1.yaml` + `scripts/cascade-publish.sh` + `apr sim validate|run|repair` (+ 6 surface/reach files & `repo_tree_pv.rs`) + 2 golden specs (`staged-rocket.sim.yaml`, `pong-arena.game.yaml`). **PR 2:** `crates/aprender-simulate-yaml-wasm` (`publish = false`, measured `<= 65,000` B gz combined, `data-sim-*` DOM contract, zero hand-written JS) + `apr sim bundle` + headless Chrome E2E. |

---

## 2. Schema Grammar (`sim_version: "1.0"`)

### 2A. Generic Smooth ODE Simulation (`kind: simulation`) — `staged-rocket.sim.yaml`
Smooth vector field within each discrete mode (`burning` is a `state` variable, NOT a discontinuous `if(m > mf)` inside `deriv`); exact event clamping splits `[0, dt]` into `[0, sub_dt]` -> fire event -> `[sub_dt, dt]` within the same `dt_ns` tick (preserving `t(k) = k * dt_ns`):
```yaml
sim_version: "1.0"
kind: simulation
id: staged-rocket
title: "Staged Rocket Ascent"
seed: 42

integrator:
  method: rk4 # rk4 | symplectic_euler | velocity_verlet
  dt_ns: 50_000_000 # 0.05 s exact integer nanoseconds, in (0, 100_000_000]
  max_substeps: 8
  exact_event_clamping: true # bisects smooth guard g(sub_dt)=0, integrates [0, sub_dt], fires event, integrates [sub_dt, dt] within same dt_ns tick

parameters:
  ve1:     { value: 3000.0, min: 1500.0, max: 4500.0, unit: "m/s" }
  m0_1:    { value: 10000.0, min: 2000.0, max: 50000.0, unit: "kg" }
  mf_1:    { value: 3000.0, min: 500.0, max: 40000.0, unit: "kg" }
  mdot_1:  { value: 60.0, min: 10.0, max: 500.0, unit: "kg/s" }
  ve2:     { value: 3400.0, min: 1500.0, max: 4500.0, unit: "m/s" }
  m0_2:    { value: 2200.0, min: 500.0, max: 20000.0, unit: "kg" }
  mf_2:    { value: 600.0, min: 100.0, max: 15000.0, unit: "kg" }
  mdot_2:  { value: 20.0, min: 5.0, max: 200.0, unit: "kg/s" }
  g0:      { value: 9.80665, min: 0.0, max: 25.0, unit: "m/s^2" }
  cd_a:    { value: 1.2, min: 0.0, max: 20.0, unit: "m^2" }
  rho0:    { value: 1.225, min: 0.0, max: 5.0, unit: "kg/m^3" }
  h_scale: { value: 8500.0, min: 1000.0, max: 50000.0, unit: "m" }

state:
  y:           { init: "0.0", unit: "m" }
  vy:          { init: "0.0", unit: "m/s" }
  m:           { init: "m0_1", unit: "kg" }
  stage:       { init: "1.0", unit: "1" }
  burning:     { init: "1.0", unit: "1" }     # smooth mode flag (constant within RK4 stages)
  dv_ideal:    { init: "0.0", unit: "m/s" }   # ∫(T/m) dt (pure thrust quadrature)
  dv_expected: { init: "0.0", unit: "m/s" }   # cumulative analytical Δv of completed stages

derived:
  ve_act:   "if(stage < 1.5, ve1, ve2)"
  mdot_act: "if(stage < 1.5, mdot_1, mdot_2) * burning"
  thrust:   "ve_act * mdot_act"
  rho:      "rho0 * exp(-max(0.0, y) / h_scale)"
  q_dyn:    "0.5 * rho * vy * vy"
  drag:     "q_dyn * cd_a * if(vy >= 0.0, 1.0, -1.0)"

deriv:
  y:           "vy"
  vy:          "(thrust - drag) / m - g0"
  m:           "-mdot_act"
  stage:       "0.0"
  burning:     "0.0"
  dv_ideal:    "thrust / m"
  dv_expected: "0.0"

events:
  - id: stage1_burnout
    when: "stage < 1.5 && burning > 0.5 && m <= mf_1"
    guard_expr: "m - mf_1" # smooth monotonic zero-crossing for exact sub_dt bisection
    assign:
      dv_expected: "dv_expected + ve1 * ln(m0_1 / mf_1)"
      m: "m0_2"
      stage: "2.0"
      burning: "if(m0_2 > mf_2, 1.0, 0.0)"
  - id: stage2_burnout
    when: "stage > 1.5 && burning > 0.5 && m <= mf_2"
    guard_expr: "m - mf_2"
    assign:
      m: "mf_2"
      burning: "0.0"
  - id: ground_impact
    when: "stage > 1.5 && y <= 0.0 && vy < 0.0"
    guard_expr: "y"
    assign:
      y: "0.0"
      vy: "0.0"
      burning: "0.0"

presets:
  - id: vacuum_tsiolkovsky
    label: "Vacuum Tsiolkovsky"
    overrides: { g0: 0.0, rho0: 0.0, cd_a: 0.0 }
  - id: single_stage_suborbital
    label: "1-Stage Suborbital"
    overrides: { m0_2: 600.0, mf_2: 600.0 }

contracts:
  - id: stage1_mass_ratio
    kind: parameter_invariant
    expr: "m0_1 > mf_1"
    repair: { param: mf_1, clamp_expr: "min(mf_1, m0_1 * 0.9)" }
  - id: stage2_mass_ratio
    kind: parameter_invariant
    expr: "m0_2 >= mf_2"
    repair: { param: mf_2, clamp_expr: "min(mf_2, m0_2)" }
  - id: tsiolkovsky_step_invariant
    kind: runtime_invariant
    expr: "abs(dv_ideal - (dv_expected + ve_act * ln(if(stage < 1.5, m0_1, m0_2) / m))) <= 1e-6 * max(1.0, ve_act)"
```

### 2B. Verified Game Primitives (`kind: game`) — `pong-arena.game.yaml`
Declarative 2D arena, bodies, goals, speed-preserving `pong_elastic` swept reflection, controls, and explicit `.apr` model weights + normalization:
```yaml
sim_version: "1.0"
kind: game
id: pong-arena
title: "Pong Arena"
seed: 7

arena:
  dimensions: 2
  bounds: [0.0, 1.0, 0.0, 0.6]
  walls:
    - { side: top, response: elastic, restitution: 1.0 }
    - { side: bottom, response: elastic, restitution: 1.0 }
    - { side: left, response: goal, award_score: right, reset_entity: ball }
    - { side: right, response: goal, award_score: left, reset_entity: ball }

integrator:
  method: symplectic_euler
  dt_ns: 16_666_667 # 60 Hz fixed step
  max_substeps: 8

parameters:
  ball_speed:   { value: 0.65, min: 0.2, max: 2.0, unit: "m/s" }
  restitution:  { value: 1.0, min: 0.5, max: 1.0, unit: "1" }
  paddle_speed: { value: 0.85, min: 0.3, max: 2.0, unit: "m/s" }

bodies:
  - { id: ball, shape: circle, radius: 0.015, pos: [0.5, 0.3], vel: ["ball_speed * 0.8", "ball_speed * 0.6"] }
  - { id: paddle_left, shape: rect, size: [0.02, 0.12], pos: [0.04, 0.3], axis_lock: y }
  - { id: paddle_right, shape: rect, size: [0.02, 0.12], pos: [0.96, 0.3], axis_lock: y }

collisions:
  # pong_elastic: swept circle-vs-rect reflection that preserves |v_ball| * restitution
  # (normal-only bounce + hit-offset deflect angle, zero paddle vertical momentum injection)
  - { pair: [ball, paddle_left], mode: pong_elastic, restitution: "restitution", max_deflect_rad: 1.05 }
  - { pair: [ball, paddle_right], mode: pong_elastic, restitution: "restitution", max_deflect_rad: 1.05 }

controls:
  - { input: keyboard_vertical, target: paddle_left, speed: "paddle_speed" }
  - { input: pointer_drag, target: paddle_left, speed: "paddle_speed" }

ai_brain:
  target: paddle_right
  kind: apr_mlp_v1 # pure-byte .apr v1/v2 reader (or built-in proportional_tracker)
  weights_b64: "<base64-encoded-apr-v1-weights>" # or model_path: "models/pong_ai.apr"
  sha256: "<64-hex-sha256>"
  inputs: ["ball.x", "ball.y", "ball.vx", "ball.vy", "paddle_right.y"]
  input_norm:
    mean: [0.5, 0.3, 0.0, 0.0, 0.3]
    std:  [0.5, 0.3, 1.0, 1.0, 0.3]
  outputs: ["paddle_right.vy_cmd"]
  output_scale: "paddle_speed"

contracts:
  - id: restitution_non_amplifying
    kind: parameter_invariant
    expr: "restitution <= 1.0"
    repair: { param: restitution, clamp_expr: "min(restitution, 1.0)" }
  - id: speed_bounded_no_tunnel
    kind: runtime_invariant
    expr: "ball.speed <= ball_speed * 1.0001 && !collision.tunneled"
```

---

## 3. Expression DSL & Repair Soundness

- **Bounded Pure-Math & Boolean AST (`src/expression.rs`):**
  - Max depth `16`, max nodes `64`, zero loops, zero recursion, zero heap allocation on eval.
  - **Operators:** unary `-`, `!`; arithmetic `+`, `-`, `*`, `/`; comparisons `<`, `<=`, `>`, `>=`, `==`, `!=`; logical `&&`, `||`.
  - **Builtins:** `abs`, `min`, `max`, `clamp`, `sqrt`, `sin`, `cos`, `ln`, `exp`, `hypot`, `if(cond, a, b)` — all transcendental/sqrt calls delegate to pure-Rust **`libm`** for bit-identical `x86_64`/`aarch64`/`wasm32` evaluation.
  - **Symbol namespaces (statically resolved before stepping):**
    - Scalar identifiers from `parameters`, `state`, `derived`, and built-in clock (`t`, `step`).
    - Dotted entity/collision telemetry for `kind: game`: `<body_id>.{x, y, vx, vy, speed}`, `collision.tunneled` (bool), `score.<side>`. Unknown identifier = hard validation error.
  - `-0.0` canonicalized to `+0.0`; `NaN`/`±Inf` returns `EvalError::NonFinite` -> immediate `FALSIFIED`.
- **Repair Solver (`src/contracts.rs`):**
  1. At validate time, build dependency graph of `(repair.param -> identifiers in repair.clamp_expr)` and reject cycles (`SimYamlError::CyclicRepairGraph`).
  2. Topologically sort repairs.
  3. Run up to `8` passes: clamp all params to `[min, max]`, evaluate each repair in topological order, immediately re-clamp the modified param to `[min, max]`.
  4. Verify fixed-point (`delta == 0.0`) AND all `parameter_invariant` contracts `OK`; otherwise return `SimYamlError::Unrepairable`.

---

## 4. Workspace & CI Gates Compliance Checklist

- **Workspace Lints & Guards:** `unsafe_code = "deny"`, zero `unwrap()` in non-test code (`.clippy.toml`), `cognitive-complexity <= 15`, `rustfmt --check`, `cargo clippy --all-targets -- -D warnings`, `clap` derive only (`scripts/check_no_hand_rolled_parsers.sh`), ISO `YYYY-MM-DD` date in spec header (`scripts/check_spec_proposed_dated.sh`), all `CARGO_BIN_EXE_*` tests wired (`scripts/check_bin_cli_tests_wired.sh`).
- **Publishability & Cascade Order:** `aprender-simulate-yaml` is publishable leaf crate added to `scripts/cascade-publish.sh` before `TIERS[10]` (`apr-cli`), passing `scripts/check_publishable_deps_publishable.sh`, `scripts/check_package_includes.sh`, and `scripts/check_cascade_covers_all_crates.sh`. `aprender-simulate-yaml-wasm` (PR 2) sets `publish = false`.
- **Surface & Reach Contracts (PR 1 + PR 2):** Update in lockstep:
  1. `contracts/bin-apr-cli--apr-v1.yaml`
  2. `contracts/bin-aprender--apr-v1.yaml`
  3. `contracts/bin-aprender-simulate--aprender-simulate-v1.yaml`
  4. `contracts/apr-cli-commands-v1.yaml` (`cargo test -p apr-cli --test cli_commands`)
  5. `docs/audits/surface_audit.csv`
  6. `crates/apr-cli/tests/beat_apr_sibling_cli_reach.rs` (`SIM_COMMANDS`)
- **SHACL / `pv` Gate:** Top-level `contracts/sim-spec-v1.yaml` (with `valid_under:`) passes `pv validate contracts/`, `pv lint contracts/` (within `contracts/lint-baseline.json`), `pv shape-validate` on emitted N-Triples (zero blank nodes, expanded IRIs), `check_symbolic_simular.rs` unchanged (`files.len() == 4`), and updated `crates/aprender-contracts-cli/tests/repo_tree_pv.rs`.
- **Coverage (`G7`):** `100.00%` line coverage on `crates/aprender-simulate-yaml`.
- **WASM Budget (PR 2):** Early measured size spike `<= 65,000` bytes gzipped combined (`.wasm` + JS glue) using exact `build_wasm.sh` `wasm-opt` flags, `WebAssembly.validate() == true`, zero hand-written JS, Chrome E2E `0` console errors testing `OK -> FALSIFIED -> Repair -> OK -> #p= reload`.

---

## 5. Classic Maya 2D/3D Viewport, Gizmo & Sharing Contract (PR 2 — Locked via `/grill-me #3`)

| # | Dimension | Locked Decision |
|---|---|---|
| 1 | **2D/3D WASM Bundle Split** | Two ultra-lean auto-selected bundles chosen automatically by `apr sim bundle` from `arena.dimensions`: `sim-yaml-2d-wasm` (Canvas2D, `<= 45 KB` gz combined) and `sim-yaml-3d-wasm` (WebGL2, `<= 65 KB` gz combined). |
| 2 | **Gizmo Authoring Scope (`Q/W/E/R`)** | v1 direct manipulation mutates existing entities' transforms (`pos`, `vel`, `rot`, `size`) and `parameters` (keeping `#p=` URLs compact and contracts 100% statically bound). Add/delete bodies deferred to v2. |
| 3 | **Mid-Run (`t > 0`) Editing & Undo** | Dual-mode: dragging a gizmo at `t = 0` edits initial state directly; dragging at `t > 0` injects a live perturbation into the running/paused state with a one-click **Set as Initial (t=0)** button and `Ctrl+Z` undo stack. |
| 4 | **Camera Framing & `#p=&cam=` Sharing** | Desktop Maya hotkeys: `Alt+LMB` tumble (3D), `Alt+MMB` pan (2D/3D), `Alt+RMB`/wheel dolly/zoom, `F` frame selected/all, `1/2/3` orthographic/perspective snap. `#p=` parameter overrides auto-sync via throttled `replaceState`; `cam=` (`yaw,pitch,dist,target` or 2D `pan_x,pan_y,zoom`) is embedded on **Copy Share Link** (or when camera differs from spec default) to keep browser history clean. |
| 5 | **Mobile / Touch Maya Ergonomics** | Explicit toolbar pill toggle **`Play | Orbit | Gizmo (Q/W/E/R)`**: 1-finger drives the active mode, 2-finger always pans + pinch-zooms, alongside `Reset View (F)`, `Fullscreen`, `Repair`, `Copy Share Link`, and `Download YAML` controls. |
