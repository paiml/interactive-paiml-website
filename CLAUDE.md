# interactive.paiml.com — Engineering Contract

## Non-Negotiable Rules
1. **Zero Hand-Written JavaScript**:
   - No `.js` files may be authored in this repository.
   - Only vendored, SHA-256-verified, Rust-generated WASM boot loaders (`/sim/sim_boot.<16hex>.js`, `/demos/demos_boot.<16hex>.js`, `/agents/agents_boot.<16hex>.js`, `/cloud/cloud_boot.<16hex>.js`, `/apr_rt/apr_rt_boot.<16hex>.js`, `/bashrs/bashrs_boot.<16hex>.js`, `/math/math_boot.<16hex>.js`, `/math2/math2_boot.<16hex>.js`, `/energy/energy_boot.<16hex>.js`, `/bio/bio_boot.<16hex>.js`, `/aero/aero_boot.<16hex>.js`, `/tierb/tierb_boot.<16hex>.js`, `/chaos/chaos_boot.<16hex>.js`, `/quant/quant_boot.<16hex>.js`, `/opt/opt_boot.<16hex>.js`, `/labs/labs_boot.<16hex>.js`, `/games2d/games2d_boot.<16hex>.js`, `/games3d/games3d_boot.<16hex>.js`, `/dracula3d/dracula3d_boot.<16hex>.js`, `/gamestudio/gamestudio_boot.<16hex>.js`) are permitted on live simulation, game, math, playground, and `.apr` inference pages.
   - All other pages (`/`, `/models/`, `/simulations/`, `/solutions/`, 23 static `/solutions/<slug>/`, `/cheatsheets/`, 10 `/cheatsheets/<slug>/`, `/math/`, `/games/`, `404.html`) MUST emit `0` `<script>` elements. All 55 `/models/<slug>/`, all 68 `/simulations/<slug>/`, all 6 `/math/<slug>/`, all 11 `/games/<slug>/`, and `/games/studio/` pages run live Rust+WASM.
   - Zero `on*` inline handlers and zero `javascript:` URLs anywhere.
2. **100.00% Line Coverage**:
   - Every line of `site/prerender/src/`, `site/gates/src/`, and pure-Rust modules in `crates/games2d-web/src/`, `crates/games3d-web/src/`, `crates/dracula3d-web/src/`, and `crates/gamestudio-web/src/` MUST be covered by automated tests (`cargo llvm-cov --fail-under-lines 100`).
3. **Sovereign AI Stack Obsidian + Amber-Gold Design Tokens (`site/content/tokens.toml`)**:
   - `bg_ground = "#0a0a0a"`, `bg_surface = "#101010"`, `bg_elev = "#161616"`, `border_subtle = "#2e2b24"`
   - `text_primary = "#ebe7dd"`, `text_secondary = "#c4bfb3"`, `text_muted = "#9a958a"`
   - `accent = "#ffb000"`, `accent_ink = "#0a0a0a"`, `green = "#6bd968"`, `blue = "#7cc4ff"`, `coral = "#ff5d3b"`
   - Every hex color in `site.css`, `favicon.svg`, and all 175 SVG posters (55 models + 68 simulations + 24 solutions + 10 cheat sheets + 6 math + 11 games + Game Studio) MUST come from `tokens.toml`.
4. **Enforced 6-Element Content Marketing Share Template**:
   - Every canonical page MUST render `<footer class="share-brand" data-share-template="v1">` containing:
     1. PAIML logo (`/img/paiml-logo.svg`)
     2. Open-source repo (`https://github.com/paiml/aprender`)
     3. Free Newsletter (`https://noahgift.com/#newsletter`)
     4. Courses (`https://noahgift.com/courses/`)
     5. Website (`https://interactive.paiml.com/` and `https://noahgift.com/`)
     6. PAIML (`https://paiml.com/`)
   - X and Email share intents MUST include `via interactive.paiml.com | aprender | paiml.com`.
5. **Accessibility, Budgets & Complexity**:
   - Strict heading hierarchy (`h1 -> h2 -> h3`, `levelJump <= 1`; `<h2>` outside `<summary>`).
   - `>= 44px` tap targets, non-empty `img[alt]`, labelled `<select>`/`<input>`.
<<<<<<< HEAD
   - `<= 800 KB` gzipped page transfer, `<= 65 KB` gzipped WASM (`<= 50 KB` gz for `apr_rt`, `math2`, `chaos`, `quant`, `opt`, `labs`; `<= 55 KB` gz WASM & `<= 65,000 B` `.js+.wasm` gz for `games2d`; `<= 57 KB` gz WASM & `<= 65,000 B` `.js+.wasm` gz for `games3d`; `<= 65,000 B` `.js+.wasm` gz for `dracula3d`), `<= 4,000 B` SVG posters, `174` canonical catalog items (+ Game Studio), `182` sitemap URLs, verified `receipts.lock.toml` (40 entries), 55 verified `.apr` model binaries, and validated `marketing-feed.json`.
=======
   - `<= 800 KB` gzipped page transfer, `<= 65 KB` gzipped WASM (`<= 50 KB` gz for `apr_rt`, `math2`, `chaos`, `quant`, `opt`, `labs`; `<= 55 KB` gz WASM & `<= 65,000 B` `.js+.wasm` gz for `games2d`; `<= 57 KB` gz WASM & `<= 65,000 B` `.js+.wasm` gz for `games3d`), `<= 4,000 B` SVG posters, `174` canonical catalog items, `181` sitemap URLs, verified `receipts.lock.toml` (40 entries), `59` verified `.apr` binaries (55 model + 4 game policy), and validated `marketing-feed.json`.
>>>>>>> origin/main
   - PMAT complexity: Cyclomatic <= 30, Cognitive <= 25, 0 SATD.
6. **Sovereign Quality Gate (`SOVEREIGN-GATE-001`) & Provable Contracts**:
   - All contract specs live in `contracts/site/*.yaml` (bound to `contracts/site/ontology.yaml`),
     validated cleanly by `pv validate`, `pv lint --gate sigma`, and `pv extract --check`.
   - `site-gates` validates built HTML, Canonical/OG metadata, `links.lock.toml`, `receipts.lock.toml`,
     and `site/gates/shapes.yaml` (SHACL Core via `aprender-contracts`, also checked via `pv shape-validate`).
   - `probador playbook` (`playbooks/site-e2e.yaml`) and `site/e2e` run headless Chrome E2E verification
     across core indexes, interactive WASM stages, and non-blank canvas rendering.
   - `pmat comply check`, unconditional `bashrs lint` across all `.sh` files and `Makefile`, and
     `cargo llvm-cov --workspace --show-missing-lines --fail-under-lines 100` are mandatory blocking gates.
