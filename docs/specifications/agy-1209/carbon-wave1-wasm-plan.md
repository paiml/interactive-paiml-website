---
epic: null
status: historical
vendors: []
# These seven lines were added on 2026-12-09 so the repository's spec front-matter check can
# read this file. Everything after the closing line is the original, byte for byte (SHA-256 in SPEC-LEDGER.md).
---
# Carbon Architecture Plan — Wave 1 & Wave 2 Rust+WASM Expansions

Locked via **Carbon (`pro` Architect Reviewer)** + `/grill-me` (2026-12-06).

## Locked Design Rulings

1. **Wave-1 Scope (Tier-S Trio — Flagship on both `interactive.paiml.com` and `noahgift.com` + 10s 1080p `sim-video` reels)**:
   - **3D Agentic Coding** (`agents_web`, ~50 KB gz WebGL2): live 3D multi-agent orchestration graph (coordinator, subagents, tool calls, Hydrogen review gate, CI pipeline flow). Provable invariant: DAG acyclicity + gate FSM transitions.
   - **Model Zoo `.apr` WASM** (`apr_rt_web`, <= 50 KB gz): single deterministic inference runtime fetching external SHA-256-verified `.apr` blobs (`5–80 KB` each, never `include_bytes!` in `.wasm`). Launches on **3 flagship models** first: **OLS Linear Regression**, **K-Means Clustering**, and **Tiny-MLP Classifier**, before expanding across all 55 Model Zoo cards.
   - **3D AWS Load Balancer** (`cloud_web`, ~48 KB gz WebGL2): live 3D ALB/NLB packet routing, AZ failover, circuit breaker, and queue depth. Provable invariant: Little's Law ($L = \lambda W$).
2. **Per-Domain Lazy WASM Bundles (`<= 65 KB` gz each)**:
   - `agents_web`, `cloud_web`, `apr_rt_web`, `thermo_web`, `bio_web` — each stored in `vendor/<domain>/` with `MANIFEST.toml` + `bundle.tar.gz`, sharing a thin internal math/WebGL2 helper crate. Zero hand-written JS (`wasm-bindgen` glue only).
3. **Crate Home**:
   - New web WASM crates live in `paiml/interactive-paiml-website/crates/` (zero upstream `aprender` push friction) and are vendored into `paiml/noahgift-website/site/vendor/` for Tier-S flagship pages.
4. **Wave-2 Scope (Tier-A — `interactive.paiml.com`)**:
   1. **`energy_web` (`<= 55 KB` gz — Energy & Power Systems, 6 sims)**: Nuclear Reactor (Keepin/Duderstadt point kinetics), Photosynthesis (Farquhar–von Caemmerer–Berry 1980 $C_3$), Solar+Battery Microgrid (Duffie–Beckman + SoC balance), Internal Combustion Engine (Heywood Otto + P–V), PHEV (Guzzella–Sciarretta ECMS + regen), Stirling Engine (Schmidt 1871 + Carnot bound).
   2. **Multi-Stage Rocket** (3D WebGL2 orbital ascent & staging; Tsiolkovsky $\Delta v$, RK4)
   3. **Fluid** (2D Canvas vortex shedding, capped at `128×128` CPU `f32` zero-alloc; $\nabla \cdot u = 0$ bound)
   4. **Swarm** (3D WebGL2 Boids flocking upgrading static `ant-colony-routing`)
   5. **`bio_web` (`<= 50 KB` gz — Bioinformatics & Drug Discovery)**:
      - **DNA Sequence Alignment & Codon Translation** (*Smith–Waterman 1981; Gotoh 1982*; synthetic/public-domain reference sequences only)
      - **2-Compartment PK/PD Drug Dosing & Therapeutic Window** (*Gibaldi & Perrier 1982; Hill 1910*; exact mass balance `< 1e-9`)
      - **Enzyme Inhibition Kinetics** (*Michaelis–Menten 1913; Lineweaver–Burk 1934*)
      - All framed strictly as deterministic educational/in-silico models with canonical citations and `"Educational in-silico model — not medical advice"` notice.
5. **`/math/` Breakthroughs, Proofs & Interactive Simulations (`math_web`, `<= 50 KB` gz)**:
   - **Wave 1 (3 Flagships on `interactive.paiml.com` + `noahgift.com`)**: Aperiodic Monotile ("Hat"/"Spectre", Smith et al. 2023), Polynomial Freiman–Ruzsa (Gowers–Green–Manners–Tao 2023 + Tao Lean 4), 5th Busy Beaver $BB(5) = 47,176,870$ (bbchallenge Coq 2024).
   - **Wave 2**: $E_8$ Optimal Sphere Packing (Viazovska 2016/2022), AlphaTensor $R(4,4,4)=47$ (Fawzi et al. 2022), Score-Based Diffusion SDEs & OT (Song et al. / De Bortoli 2021–2024).
   - **Proof Presentation & Verification**: Native `<math>` MathML (zero MathJax/KaTeX JS), structured proof-tree + Lean 4 / Coq formal excerpt citing upstream repos, AND local `pv`/Rust executable invariant receipt locked in `receipts.lock.toml` (zero heavy Lean/Coq toolchain in CI).
6. **`/solutions/` Content Marketing Conversion Upgrade**:
   - **Dual Funnel**: Lead with Solo-Dev hands-on pain (`before_code` + `benchmark_delta`) → newsletter + 140 courses, while surfacing SHA-256 CLI receipts + `paiml.com` CTA for Platform/Eng Leaders (B2B). Cross-link `/solutions/` directly from `noahgift.com` nav & homepage.
   - **Before → Contract → Receipt Carousel Cards**: Enforce `before_code` + `benchmark_delta` across all 24 `/solutions/` TOMLs and auto-generate `<= 4 KB` SVG carousel cards for LinkedIn.
   - **First Live WASM Tool Playground**: `bashrs_web` (`<= 45 KB` gz) live shell lint-breaker in the browser!
7. **Wave-3 / Deferred (Tier-B)**:
   - 3D Ligand–Pocket Docking (*Lennard-Jones 1924; Trott & Olson 2010*), Krebs Cycle Metabolic Flux (*Cortassa et al. 2003*), 2D Verlet Fur (3D shell shaders cut), and 3D Bouncing Ball.

## Execution Sequence
1. Finish PR #3 Hydrogen Re-Review → 100.00% CI → Merge → **Live cutover of `https://interactive.paiml.com/`**.
2. Execute **Wave 1 (Tier-S Trio)** in `paiml/interactive-paiml-website/crates/` → build & verify on `gx10` (`wasm32`, `<= 65 KB` gz, `clippy -D warnings`) → wire into `interactive.paiml.com` + flagship `noahgift.com` → record 10s 1080p LinkedIn reels via `sim-video`.
