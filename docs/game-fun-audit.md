# GAME-FUN-ARCHITECT-001 — Arcade Playtest & Fun Audit

- **Audited target:** `https://interactive.paiml.com/games/` (`11` live deployed games:
  `7` Canvas2D + `3` WebGL2 3D + `/games/studio/`; `/games/dracula-boss-3d/` returned HTTP
  `404` and is not yet deployed on `origin/main`).
- **Playtest harness:** `scripts/game-fun-playtest.sh` + `scripts/game_fun_cdp.py`
  driving `/usr/local/bin/chrome-headless-shell` (`158.0.8127.88`) with SwiftShader WebGL2
  at desktop `1440x900` and mobile `375x812`.

## 5-Axis Fun, Strategy & Usability Rubric (0–100)

| Axis | Weight | Criteria |
|---|---:|---|
| 1. Game Feel & Juice | 25 | Input responsiveness, hit flash / sparks, motion trails, speed curves |
| 2. Strategy & Skill Ceiling | 25 | Risk/reward loops, combos/multipliers, fair AI, wave escalation |
| 3. Usability & Onboarding | 20 | Instant clarity, `1440x900` above-the-fold fit, controls & Pause/Reset ergonomics |
| 4. Visual Clarity & Arcade Polish | 15 | HUD legibility, Obsidian + Amber-Gold contrast, distinct silhouettes |
| 5. Contract Integrity | 15 | Zero tunneling, zero unfair spawns, `Invariant: OK`, deterministic replay & reset |

## Baseline Live Audit (`origin/main` @ `3b320bd`)

Console errors across all `11` games: `0`. HTTP errors: `0`.
Desktop `1440x900` `above_fold`: `0/11` (all `11` stages pushed controls below `y=900`).
`/games/studio/` suffered severe CSS overflow (`.studio-pane` overlapped `#sim` on desktop,
and mobile `375px` rendered a `699px` wide canvas clipped by `overflow-x: clip`).

| Game | Feel (25) | Strat (25) | Usab (20) | Clar (15) | Integ (15) | Total | Live Baseline Observations |
|---|---:|---:|---:|---:|---:|---:|---|
| `pong` | 15 | 16 | 11 | 12 | 15 | **69** | `AI(51) Human(101->239) RALLY=2`, `fold=false` (`ctrl_y=1149`); no flash/sparks; click focus trap |
| `breakout` | 14 | 15 | 10 | 12 | 15 | **66** | `AI(55) Human(108->222) SCORE=30`; `fold=false` cuts paddle; `0.25s` auto-drop; no combo/sparks |
| `space-invaders` | 14 | 15 | 11 | 9 | 15 | **64** | `AI(55) Human(115->215) SCORE=210`; 55 identical rects (`ctx.rect`); zero bursts; `fold=false` |
| `asteroids` | 15 | 17 | 11 | 10 | 15 | **68** | `AI(55) Human(108->238) SCORE=190`; smooth octagons; no thruster flame/split sparks; `fold=false` |
| `lunar-lander` | 14 | 15 | 10 | 10 | 15 | **64** | `AI(55) Human(102->246) FUEL=106`; no in-canvas `VY`/`VX`/`TILT`/fuel bar HUD; `fold=false` |
| `snake` | 13 | 14 | 10 | 11 | 15 | **63** | `AI(55) Human(108->137) SCORE=30`; ~`0.1s` AI->Human wall crash (`GAME OVER`); no grid lines |
| `tetris` | 15 | 13 | 11 | 11 | 15 | **65** | `AI(55) Human(103->222) SCORE=0`; `next_kind` exists yet **NEXT box undrawn**; 0 drop pts |
| `battlezone-3d` | 17 | 18 | 10 | 13 | 14 | **72** | `AI(49) Human(98->236) score=1000`; `reset_steps_dropped=false`, `paused_frozen=false`; no `P`/`M` |
| `star-raiders-3d` | 16 | 17 | 10 | 12 | 14 | **69** | `AI(48) Human(97->217) energy=974`; `reset_steps_dropped=false`; no off-screen target chevron |
| `tempest-3d` | 18 | 19 | 11 | 12 | 14 | **74** | `AI(48) Human(109->217) score=750 hits=5`; rim clips canvas edge; `reset_steps_dropped=false` |
| `studio` | 17 | 19 | 7 | 9 | 14 | **66** | `AI(60) Human(115->234) OK(5/5)`; desktop `.studio-pane` overlaps `#sim`; mobile `w=699px` |

**Baseline Portfolio Average:** **`67.3 / 100`** (`min=63`, `max=74`, `total=740/1100`).

## Top-5 Highest-Impact Cycle 1 Upgrades (Implemented)

1. **Fix `/games/studio/` Dual-Pane Overflow, Mobile `699px` Clipping & Above-the-Fold Framing
   (`site/prerender`):**
   - Enforced `min-width: 0; max-width: 100%;` on `.studio-grid > *`, `.studio-pane`,
     `.studio-field`, `.studio-workbench`, and `#sim`, plus table overflow scroll and code wrap;
     fixed stray trailing backslash before `.contract-table th, .contract-table td` in `style.rs`.
   - Compacted hero spacing, `.game-stage-wrap { max-width: 680px; }`, and
     `.studio-grid #sim .sim-stage canvas { max-height: 332px; }` + compact `.kbd-legend` margins
     so **11/11** games keep canvas (`y<=752px`), primary controls (`y<=804px`), AND `.kbd-legend`
     (`y<=897px`) above `y=900` on desktop `1440x900` at initial `scrollY=0`.
   - Restored focus to `[data-sim-root]` after Reset / Human-AI button clicks across 2D & 3D.

2. **Fix `games3d-web` Reset/Pause/Hotkey Defects & Combat Readability (`crates/games3d-web`):**
   - Reset `steps = 0` on `reset()` in Battlezone, Tempest, and Star Raiders; flushed DOM
     readouts immediately on `Pause`; wired `P` (Pause) and `M` (Human/AI) hotkeys across 3D.
   - Added Battlezone moving `12m` ground ticks + target-lock diamond + cannon reload gauge,
     Star Raiders off-boresight Zylon guidance chevron, and Tempest `rim_r=2.15` viewport padding
     + full-web Superzapper flash + ASCII `"Z_16 OK ..."` invariant readout.
   - Extracted key-event helpers to bring `games3d-web` max cognitive complexity below `25`.

3. **Render Tetris `NEXT` Preview Box, Drop Scoring & Well Grid (`crates/games2d-web`):**
   - Added right-side `NEXT` piece preview box, `LEVEL`/`LINES` panel, subtle vertical well
     guidelines, line-clear flash, streak combo, and classic soft/hard drop points (`+1`/`+2`).

4. **Upgrade Lunar Lander Telemetry & Breakout Combo / Launch Ergonomics (`crates/games2d-web`):**
   - Added Lunar Lander Apollo struts, starfield, fuel gauge bar, and live color-coded
     `VY / VX / TILT` safe-landing HUD.
   - Added Breakout `X1..X4` streak multiplier, brick shatter sparks, paddle flash, and
     wait-for-Space launch aim vector in Human mode (`"PRESS SPACE TO LAUNCH"`).

5. **Distinct Arcade Silhouettes, Sparks & Fair Snake Handoff (`crates/games2d-web`, `site/content`):**
   - Space Invaders: Squid / Crab / Octopus vector silhouettes by row, streak bonus, muzzle/hit flash,
     explosion sparks.
   - Asteroids: deterministic strictly-convex jagged polygon profiles (`[0.84, 1.12]`), amber
     thruster flame cone, rock split sparks.
   - Snake: `16x10` grid hairlines, pulsing food ring, speed ramp, snake eyes, and `0.5s`
     AI->Human takeover grace window (`READY!`); documented `R / Space` replay in `games2d.toml`.
   - Pong: paddle hit flashes + wall/paddle sparks while keeping `abs(||v||-v0)=0.0e0`.

## Cycle 1 Post-Upgrade Audit (`site/public` via CDP)

Verified after final edit on `11/11` games (`playtest-cycle1/report.json`):
`0` console errors, `0` HTTP errors, **`11/11` `above_fold=true`** (at `scrollY=0`: canvas bottom
`<= 752px`, `.sim-controls` bottom `<= 804px`, `.kbd-legend` bottom `<= 897px < 900`),
**`0px` mobile overflow** (`canvas_rect.w = 373px` across all 11), **`studio_overlap=false`**,
**`paused_steps_frozen=true`**, **`reset_steps_dropped=true`**.

| Game | Feel | Strat | Usab | Clar | Integ | Before | After | Delta | Cycle 1 Verified Telemetry |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `pong` | 19 | 17 | 18 | 14 | 15 | 69 | **83** | `+14` | `AI(51) Human(101->239) RALLY=2 abs(\|\|v\|\|-v0)=0.0e0` `fold=T` |
| `breakout` | 20 | 20 | 18 | 14 | 15 | 66 | **87** | `+21` | `AI(55) Human(103->253) SCORE=30 X1 LIVES=2 50/50` `fold=T` |
| `space-invaders` | 19 | 18 | 18 | 14 | 15 | 64 | **84** | `+20` | `AI(55) Human(109->207) SCORE=330 LIVES=3 55/55` `fold=T` |
| `asteroids` | 20 | 18 | 18 | 14 | 15 | 68 | **85** | `+17` | `AI(55) Human(102->228) SCORE=60 16/16 sparks` `fold=T` |
| `lunar-lander` | 18 | 19 | 18 | 14 | 15 | 64 | **84** | `+20` | `AI(55) Human(108->252) FUEL=106 dE=0.0e0 HUD` `fold=T` |
| `snake` | 17 | 17 | 18 | 14 | 15 | 63 | **81** | `+18` | `AI(55) Human(96->129) SCORE=30 LEN=6 0.5s-grace` `fold=T` |
| `tetris` | 19 | 21 | 18 | 14 | 15 | 65 | **87** | `+22` | `AI(55) Human(103->223) SCORE=283 NEXT+drop+grid` `fold=T` |
| `battlezone-3d` | 20 | 20 | 18 | 14 | 15 | 72 | **87** | `+15` | `AI(48) Human(111->254) score=1000 reset=T pause=T` `fold=T` |
| `star-raiders-3d` | 18 | 20 | 18 | 14 | 15 | 69 | **85** | `+16` | `AI(48) Human(110->233) energy=834 chevron reset=T` `fold=T` |
| `tempest-3d` | 21 | 20 | 18 | 15 | 15 | 74 | **89** | `+15` | `AI(47) Human(99->209) score=750 Z_16 OK rim-fit` `fold=T` |
| `studio` | 18 | 20 | 17 | 13 | 15 | 66 | **83** | `+17` | `AI(56) Human(108->227) score=20 ov=F w=373 table-ok` |

**Cycle 1 Portfolio Average:** **`85.0 / 100`** (**`+17.7`** vs `67.3` baseline; `935/1100` vs
`740/1100`, every game `>= 81`).

## Engineering & Gate Verification Receipts

- **WASM Builds (`wasm-opt -Oz`, explicit baseline flags, no `--all-features`, `WebAssembly.validate` PASS):**
  - `games2d`: `bundle.tar.gz = 51,642 B`; `games2d_web_bg.wasm` raw `107,880 B` -> gzip `47,515 B`
    (`<= 56,320 B`); `games2d_web.js + games2d_web_bg.wasm` gzip `52,488 B` (tar all 3 files
    `52,551 B`; `site/public/games2d/` all `.js + .wasm` gzip `52,579 B <= 65,000 B`).
  - `games3d`: `bundle.tar.gz = 57,830 B`; `games3d_web_bg.wasm` raw `118,819 B` -> gzip `53,142 B`
    (`<= 58,368 B`); `games3d_web.js + games3d_web_bg.wasm` gzip `58,969 B` (tar all 3 files
    `59,032 B`; `site/public/games3d/` all `.js + .wasm` gzip `59,061 B <= 65,000 B`).
- **100.00% Line Coverage (`cargo llvm-cov --show-missing-lines --fail-under-lines 100` on `gx10`):**
  - `crates/games2d-web`: `3,187 / 3,187` lines (`100.00%`, `17/17` tests, `0` missed).
  - `crates/games3d-web`: `3,071 / 3,071` lines (`100.00%`, `17/17` tests, `0` missed).
  - `site/` workspace: `5,465 / 5,465` lines (`100.00%`, `0` missed) + `site-gates: conforms`.
  - `crates/gamestudio-web --lib`: `3,330 / 3,330` lines (`100.00%`, `16/16` unit + `1/1` `pv_validate`).
- **PMAT & Shell Quality:**
  - `pmat analyze complexity --max-cyclomatic 30 --max-cognitive 25`: `0` functions above
    threshold in `crates/games2d-web/src`, `crates/games3d-web/src`, and `site/prerender/src`.
  - `pmat analyze satd`: `0` SATD violations in `crates/games2d-web/src`, `crates/games3d-web/src`,
    and `site/prerender/src`.
  - `scripts/game-fun-playtest.sh`: `bash -n`, `shellcheck -S error`, `bashrs lint` (`0` errors,
    `0` warnings), and `--self-test` (`PASS`), alongside `deploy/deploy.sh` and
    `scripts/verify-solutions.sh` self-tests.
  - Note on repo-level `pmat comply check`: `CB-1650` (`effort: high` on `SKILL.md`) passes and
    `scripts/game_fun_cdp.py` is Grade A (removed from `CB-200`), leaving `5` pre-existing
    repo-level failures (`CB-200` on untouched functions e.g. `quant-web` / `site/gates`,
    `CB-1400` `CLAUDE.md`, `CB-1700` branch protection, `CB-1701` missing `deny.toml` + branch
    protection, `CB-2100` gate reachability).

## Cycle 2 Future Opportunities

- Add destructible pixel bunkers to `space-invaders` and saucer bonus passes in `asteroids`.
- Wire on-screen mobile touch D-pad / Fire buttons for smartphone play without external keyboard.
- Author `dracula-boss-3d` showcase page once merged to `main`.
