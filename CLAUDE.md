# interactive.paiml.com — Engineering Contract

## Non-Negotiable Rules
1. **Zero Hand-Written JavaScript**:
   - No `.js` files may be authored in this repository.
   - Only vendored, SHA-256-verified, Rust-generated WASM boot loaders listed in the active-pack registry (`site/public/.active-bundles`, format `/<pack>/<prefix>_boot.<16hex>.js`) are permitted on live simulation, game, game studio, math, playground, `.apr` inference, and `/replay/<slug>/` pages. A `/replay/<slug>/` page is a live Rust+WASM page whose loader is a generated, SHA-256-verified boot loader listed in `.active-bundles`; its contract is `contracts/site/site-routes-v1.yaml`.
   - All other pages (`/`, `/models/`, `/simulations/`, `/solutions/`, static `/solutions/<slug>/`, `/cheatsheets/`, `/cheatsheets/<slug>/`, `/math/`, `/games/`, `404.html`) MUST emit `0` `<script>` elements. All `/models/<slug>/`, `/simulations/<slug>/`, `/math/<slug>/`, `/games/<slug>/`, `/games/studio/`, and `/solutions/bashrs-strict-ci-gate/` pages run live Rust+WASM. Every route not named above as a loader-bearing page class emits `0` `<script>` elements, including `/replay/` (no slug), `/replay-foo/` and `/replay/<slug>/extra/`.
   - Zero `on*` inline handlers and zero `javascript:` URLs anywhere.
2. **100.00% Line Coverage**:
   - Every line of `site/prerender/src/`, `site/gates/src/`, and pure-Rust modules in `crates/games2d-web/src/`, `crates/games3d-web/src/`, `crates/dracula3d-web/src/`, and `crates/gamestudio-web/src/` MUST be covered by automated tests (`cargo llvm-cov --fail-under-lines 100`).
3. **Sovereign AI Stack Obsidian + Amber-Gold Design Tokens (`site/content/tokens.toml`)**:
   - `bg_ground = "#0a0a0a"`, `bg_surface = "#101010"`, `bg_elev = "#161616"`, `border_subtle = "#2e2b24"`
   - `text_primary = "#ebe7dd"`, `text_secondary = "#c4bfb3"`, `text_muted = "#9a958a"`
   - `accent = "#ffb000"`, `accent_ink = "#0a0a0a"`, `green = "#6bd968"`, `blue = "#7cc4ff"`, `coral = "#ff5d3b"`
   - Every hex color in `site.css`, `favicon.svg`, and all generated SVG posters (models, simulations, solutions, cheat sheets, math, games, and game studio) MUST come from `tokens.toml`.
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
   - `>= 44px` tap targets, non-empty `img[alt]`, labelled `<select>`/`<input>`/`<textarea>`.
   - `<= 800 KB` gzipped page transfer, `<= 65 KB` gzipped WASM (`<= 50 KB` gz for `math2`, `chaos`, `quant`, `opt`, `labs`; `<= 55 KB` gz WASM & `<= 65,000 B` `.js+.wasm` gz for `games2d`; `<= 57 KB` gz WASM (`58,368 B`) & `<= 65,000 B` `.js+.wasm` gz for `apr_rt`, `games3d`, `arcade-pack-*`, and `sim-pack-*`; `<= 65,000 B` `.js+.wasm` gz for `dracula3d`), `<= 4,000 B` SVG posters, dynamic catalog counts computed from loaded TOMLs (`site/content/pareto-backlog-100.toml` holds unshipped Pareto Wave queue), matching sitemap URLs, verified `receipts.lock.toml`, SHA-256-verified `.apr` model/game binaries, active-pack manifest `.active-bundles` (zero orphan packs in `site/vendor/`), and validated `marketing-feed.json`.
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
