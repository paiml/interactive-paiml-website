---
epic: null
status: historical
vendors: []
# These seven lines were added on 2026-12-09 so the repository's spec front-matter check can
# read this file. Everything after the closing line is the original, byte for byte (SHA-256 in SPEC-LEDGER.md).
---
# `HOURLY-100-FACTORY-001` — Carbon Architecture Plan v3: Hourly Pareto-Optimal Game + Simulation Factory (100+ Client-Editable Verified Artifacts)

**Date:** `2026-12-06`  
**Status:** v3 — **APPROVED (Neon `pro` Round 3 `VERDICT: PASS`)** + 2 implementation notes folded in

---

## 1. Phase 0 Prerequisite (`FACTORY-PREP-001` — Must Land Before Hour #1)
Before arming the `0 * * * *` hourly daemon, land one clean prep PR on `paiml/interactive-paiml-website` (after **`DRACULA-BOSS-3D` (PR #13)**, **`MOBILE-TOUCH-FS-001`**, **`GAME-E2E-PLAYED-001`**, and **`SOVEREIGN-GATE-001`** merge to `main`, giving `68` sims + `11` games + `1` studio = **`80`** interactive entries):
1. **Complete Data-Driven Counts (`site/` & `CLAUDE.md`):**
   - Replace ALL hardcoded item counts (`68`, `10`, `163`, `55`, `173`) in `site/prerender/src/{content,feed,lib,page}.rs` (`content.rs:747-752`, `lib.rs:405`, `feed.rs:521`, `page.rs:127,131,137,525,531,570,874,884,925,1238,1479,1527,1619`), `site/content/site.toml:6,9-11`, and `CLAUDE.md:7,15,28` with dynamic counts computed from loaded TOMLs (lower-bound sanity checks `>= 68`, `>= 11`, `>= 55`).
2. **Active-Pack Driven Bundle Registry (Zero Empty Packs, Zero Vacuity Breakage):**
   - Derive active pack bundles dynamically from loaded TOML items in `site/prerender/src/{content,vendor,page,lib}.rs`, `site/gates/src/{checks,lib}.rs` (`ScriptPolicy`, `find_single_wasm_gz`), and `deploy/deploy.sh` (reading an emitted `site/public/.active-bundles` manifest during `validate_public_dir`, `aws s3 sync`, and `--self-test`).
   - Only packs referenced by at least one live TOML item are loaded/synced; empty/missing active packs AND unreferenced/orphan packs under `site/vendor/` fail loudly (anti-vacuity preserved!).
   - Extend `[data-sim-fullscreen]` to BOTH games and simulations; keep `[data-touch-pad]` (5-button arcade D-pad + Fire) strictly on **games** (and opt-in directional sims), never crowding continuous math/PDE simulations on `375x812`.
3. **Commit Deduplicated Backlog (`site/content/pareto-backlog-100.toml`):**
   - 100% slug- and concept-collision-free against all `80` existing entries -> 12 hourly drops (`12` games + `12` sims) = **`104` total**.

---

## 2. Cadence, Zero-Conflict Chaining, Atomic Lockdir & Disk Hygiene
- **Cron Schedule:** `0 * * * *` (`ExactTiming: true`, `IsDaemon: true`) via Antigravity `schedule`.
- **Atomic Lockdir (`mkdir`) + Max Concurrency = `1`:**
  - Use an atomic lock directory `/tmp/hourly-100-factory.lock.d` containing `meta.json` (`{pid, conv_id, started_at}`) + `ListConversations` check scoped strictly to tag `"hourly-100-drop"`.
  - If `lock.d` exists: check whether `started_at` exceeds `90m` AND `pid` is dead (or terminated on stale TTL) before reclaiming; otherwise exit cleanly (`max concurrency = 1`).
- **Zero-Conflict Overnight Queue Chaining:**
  - Always `git fetch origin main`.
  - Read `/tmp/hourly-100-ready.jsonl` FIRST:
    - Claimed slugs = union of `origin/main` TOMLs AND `/tmp/hourly-100-ready.jsonl` (zero duplicate claims!).
    - If unmerged local `hr-*` receipts exist in `/tmp/hourly-100-ready.jsonl`, check `! git merge-base --is-ancestor "$last_sha" origin/main` first; if still unmerged, branch `hr-<slot>` cleanly off the **latest verified local receipt branch head** (if already merged into `origin/main`, reset `base_ref` cleanly to `origin/main`) so sequential merges of overnight queued branches have **zero `bundle.tar.gz` binary merge conflicts**!
- **LD1 Toolchain & Disk Hygiene (`/` is 93% full — 130 GB free):**
  - Build locally with `wasm-bindgen 0.2.118` + `wasm-opt 112` + LD1 (`CARGO_TARGET_DIR=/mnt/nvme-raid0/dev-target/hr-<slot>`, `HOME=/mnt/nvme-raid0/dev-home/hr-<slot>`), **explicitly exporting `CARGO_HOME=/home/noah/.cargo`, `RUSTUP_HOME=/home/noah/.rustup`, and `PATH=/home/noah/.cargo/bin:$PATH`** so `cargo`, `rustup` (`wasm32-unknown-unknown`), and `wasm-bindgen` resolve cleanly.
  - Mandatory `trap` cleanup removes `/mnt/nvme-raid0/dev-target/hr-<slot>`, `/mnt/nvme-raid0/dev-home/hr-<slot>`, `site/public/`, and runs `git worktree remove --force ... && git worktree prune` on exit.
  - All helper shell scripts pass `bash -n`, `shellcheck -S error`, `bashrs lint`, and `--self-test`.
  - Hook-safe (`paiml-lane-guard.sh`): commits locally after Neon/Hydrogen `VERDICT: PASS` and appends `{branch, sha, base_ref, game_slug, sim_slug, coverage, e2e_pass}` to `/tmp/hourly-100-ready.jsonl` for orchestrator/Noah push & deploy.

---

## 3. Deduplicated Top-12 Pareto Wave (`site/content/pareto-backlog-100.toml`)
Explicit per-kind packs (`arcade-pack-01..04`, `arcade3d-pack-01`, `sim-pack-01..04`, `sim3d-pack-01`), zero slug collisions, zero conceptual duplicates:

| Hour | Game Pack | Game (Net-New Iconic + Contract) | Sim Pack | Simulation (Net-New Iconic + Contract) | Live-Edit & Manifold Recovery |
|---|---|---|---|---|---|
| **H01** | `arcade-pack-01` | **Frogger Crossing** (`frogger-2d` — lane-occupancy & safe-gap) | `sim-pack-01` | **Coupled Oscillators** (`coupled-oscillators-2d` — modal energy `E1+E2 == E0`) | Edit damping `c > 0` -> `FALSIFIED`; project `c = 0` + rescale velocities to `E == E0` |
| **H02** | `arcade-pack-01` | **Pac-Maze Ghost AI** (`pac-maze-2d` — BFS/A* + `APR1` `PolicyMlp` `pac-maze-ghost.apr`) | `sim-pack-01` | **Conway's Game of Life** (`game-of-life-2d` — deterministic Moore rule & bounds) | Edit `APR1` ghost weights / B/S rules; project valid weights & legal rules |
| **H03** | `arcade-pack-01` | **Missile Command** (`missile-command-2d` — ballistic intercept & blast-radius) | `sim-pack-01` | **MDP Value Iteration** (`mdp-value-iteration` — Banach contraction `gamma < 1`) | Edit `gamma >= 1.0` -> `FALSIFIED`; project `gamma < 1.0` & re-converge `V*` |
| **H04** | `arcade-pack-02` | **Centipede Arcade** (`centipede-2d` — segment chain topology & grid bounds) | `sim-pack-02` | **Cart-Pole PID + `APR1` `PolicyMlp`** (`pid-inverted-pendulum`, `cartpole-policy.apr`) | Edit `(Kp,Ki,Kd)` / `PolicyMlp` weights; project gains + upright safe-basin recovery |
| **H05** | `arcade-pack-02` | **Flappy Physics** (`flappy-physics-2d` — parabolic impulse & solvable gap) | `sim-pack-02` | **2D Wave Ripple Tank** (`wave-equation-2d` — 2D CFL `c*dt/dx <= 0.7071`) | Edit `c`/`dt` past 2D CFL -> `FALSIFIED`; project `dt` + sanitize 2D wave field |
| **H06** | `arcade-pack-02` | **Galaga Formation** (`galaga-2d` — Bezier dive-path & projectile conservation) | `sim-pack-02` | **Gray-Scott Reaction-Diffusion** (`reaction-diffusion-gs` — `u, v in [0, 1]`) | Edit `(F, k)` outside stability -> project `(F, k)` + clamp `(u, v)` to `[0, 1]` |
| **H07** | `arcade-pack-03` | **2048 Merge Grid** (`grid-2048` — `sum(tiles) == sum(spawned_tiles)` & monotone merge) | `sim-pack-03` | **Brachistochrone Race** (`brachistochrone-lab` — cycloid minimum-time & energy) | Edit ramp curvature / friction; project to energy-conserving cycloid manifold |
| **H08** | `arcade-pack-03` | **Minesweeper Logic** (`minesweeper-2d` — exact mine-count conservation) | `sim-pack-03` | **Mandelbrot & Julia Explorer** (`mandelbrot-zoom` — escape-radius `|z| > 2`) | Edit escape radius `< 2` -> `FALSIFIED`; project radius `>= 2.0` |
| **H09** | `arcade-pack-03` | **Tower Defense Pathing** (`tower-defense-2d` — graph connectivity & DPS budget) | `sim-pack-03` | **A* vs Dijkstra Maze Lab** (`astar-dijkstra-lab` — admissibility `h(n) <= h*(n)`) | Edit heuristic weight `w > 1` -> `FALSIFIED`; project `w <= 1.0` & re-solve |
| **H10** | `arcade-pack-04` | **Pinball Bumper Physics** (`pinball-2d` — passive restitution `e <= 1`) | `sim-pack-04` | **Spatial SEIR Grid** (`epidemic-seir-spatial` — 2D spatial `S+E+I+R == N` simplex) | Edit `e > 1` or non-conservative rates -> project params + re-normalize simplex |
| **H11** | `arcade-pack-04` | **Tron Lightcycles** (`tron-cycles-2d` — trail occupancy + `APR1` `tron-lookahead.apr`) | `sim-pack-04` | **2D Heat Plate** (`heat-equation-2d` — 2D discrete max principle `min <= T <= max`) | Edit diffusivity past `4*alpha*dt/dx^2 > 1` -> project `alpha` + clamp `T` |
| **H12** | `arcade3d-pack-01` | **3D Tunnel Runner** (`tunnel-runner-3d` — 3D corridor bounds & navigable lane) | `sim3d-pack-01` | **Raymarching SDF 3D** (`raymarch-sdf-3d` — Lipschitz `|nabla f| <= 1` step safety) | Edit step multiplier `> 1` -> `FALSIFIED`; project multiplier `<= 1.0` |

---

## 4. Honest Client-Side Editing, Compact WASM Budgets & `site-gates` Compliance
- **Realistic Pack Budgets (`<= 65,000 B` gz combined `.js + .wasm`, `<= 58,368 B` gz `.wasm`):**
  - **3 Canvas2D items** per `arcade-pack-XX` / `sim-pack-XX` (`<= 55 KB` gz projected); **2 WebGL2 items** per `arcade3d-pack-XX` / `sim3d-pack-XX` keeping shaders compact and **never** bundling `APR1`/SHA-256 code inside WebGL2 packs.
  - **Zero `serde` / `serde_json` / `toml` in WASM:** `<textarea data-apr-spec>` uses a zero-dep flat `key=value` parser (`<= 400 B` gz, 100% unit-tested) and reparses on `input` events.
  - **Safe `wasm-opt`:** `--enable-bulk-memory --enable-sign-ext --enable-mutable-globals --enable-nontrapping-float-to-int --enable-reference-types --enable-multivalue --strip-debug --strip-producers` (NEVER `--all-features`!) + `WebAssembly.validate()`.
- **Honest Contract Projection & Verified `.apr` Blobs:**
  - `project_and_recover(&mut params, &mut state)` projects **both** `&mut params` AND dynamical `&mut state` back onto the verified manifold.
  - Every `APR1` `PolicyMlp` (`6->8->4`, `412 B`) artifact (`pac-maze-ghost.apr`, `cartpole-policy.apr`, `tron-lookahead.apr`) is stored in `site/assets/games-apr/` and gated by `site/assets/games-apr/SHA256SUMS` + `verify_apr_blob_sha` (extended in `check_live_sim_dom` to verify any `[data-apr-url][data-apr-sha256]` element; `deploy/deploy.sh` skips/excludes `.active-bundles` from S3 upload while staying `bashrs lint` clean).
  - Button label is strictly honest: `"Fix .apr Policy & Contract"` when an `APR1` `.apr` blob is loaded; `"Project to Verified Manifold"` on pure math/physics items.
- **Complete `site-gates` DOM/A11y & CDP E2E Compliance:**
  - Explicit `id` + matching `<label for="<id>">` on every `<input>`, `<select>`, `<textarea>` (`checks.rs:540-553`).
  - `<h2>` stays outside `<summary>` (`checks.rs:522`), strict heading order `h1 -> h2 -> h3` (`checks.rs:501-520`), `button[data-sim-scenario]` (`checks.rs:154`), `canvas[data-sim-canvas][role="img"]` without `tabindex` (`checks.rs:223-228`), `.kbd-legend kbd` (`checks.rs:235`), `<math>` (`checks.rs:242`), `svg <= 4,000 B` (`checks.rs:652`), `tokens.toml` colors only, `>= 44px` tap targets, zero case-insensitive `"proven"` substring, and strictly ASCII `OK:`/`FALSIFIED:` telemetry (no `Δ`).
  - Keyboard listener bails out on `target.closest("button, input, textarea, select, a, summary")`.
  - Shareable URL state updates `#p=<base64url>` via `History::replace_state` + readonly `<input type="text" readonly data-apr-share-url>` (no `navigator.clipboard.writeText()` errors).
  - **Headless Chrome E2E (`1440x900` + `375x812`):** Opens `details.apr-editor > summary`, edits `<textarea data-apr-spec>` via CDP `input` events -> verifies `FALSIFIED:`, clicks `[data-apr-fix]` -> verifies `OK:`, `0` console errors.
- **5-Pillar Quality Gate (Every Drop):** `100.00%` line coverage (`site/` + pack crate), `WebAssembly.validate()`, headless-Chrome `GAME PLAYED` / `SIM PLAYED` + `FALSIFIED -> Fix` E2E, `pv validate` + `pv lint --gate sigma` + SHACL `pv shape-validate`, `pmat comply`, `bashrs lint`, and Neon/Hydrogen `VERDICT: PASS`.
