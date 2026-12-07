# interactive.paiml.com — The Sovereign AI Stack

Pure-Rust deterministic website showcasing **reproducible `.apr` machine learning models, WebGL2/WASM simulations, formal math explorers, classic 2D & 3D arcade WASM games, Declarative Game Studio, and receipt-backed Sovereign Stack solutions & cheat sheets** (`aprender`, `forjar`, `xpile`, `pmat`, `bashrs`, `depyler`).

## Highlights
- **Live `.apr` Models** across 7 families (`linear`, `trees`, `clustering`, `neural`, `timeseries`, `bayesian`, `nlp`), each with a canonical `/models/<slug>/` page running deterministic SHA-256-verified `APR1` inference in Rust+WASM, deterministic SVG architecture poster (`<= 4 KB`), Presentation MathML equation, numerical contract, and `apr run` / `apr inspect` commands.
- **Live Rust+WASM Simulations** across 9 domains (`orbital`, `queueing`, `optimization`, `montecarlo`, `dynamical`, `labs`, `energy`, `bio`, `aero`) running interactive WebGL2 and HiDPI Canvas2D simulations with deterministic seeds, scenario presets, and falsifiable EMC contracts.
- **Classic 2D & 3D Arcade WASM Games + Game Studio** with deterministic seeded AI attract mode, phosphor-vector HiDPI rendering, scoped keyboard focus, and exact conservation/physics contracts (`pong`, `breakout`, `lunar-lander`, `asteroids`, `space-invaders`, `snake`, `tetris`, `battlezone-3d`, `tempest-3d`, `star-raiders-3d`, plus `/games/studio/`).
- **Verified Open Source Solutions + Cheat Sheets + Formal Math Explorers** across 6 Sovereign Stack tools (`bashrs`, `pmat`, `aprender-contracts`, `depyler`, `xpile`, `forjar`), each with runnable code, verification contract, CLI output, and deterministic SHA-256 build receipt.
- **Machine-Readable Content Marketing Feed** at `/marketing-feed.json` listing all canonical items dynamically loaded from `site/content/` TOMLs with 64-hex `receipt_sha256` digests, share intent URLs, and the 6 enforced PAIML CTAs.
- **Zero Hand-Written JavaScript**: Strictly Rust-generated WASM loaders tracked by `.active-bundles` on live pages; `0` `<script>` tags everywhere else.
- **100.00% Line Coverage** & pure-Rust conformance gate (`site/gates`) verifying all canonical URLs, design tokens, S-A11Y, page transfer budgets, 6-element PAIML share template, `marketing-feed.json`, active-pack `.active-bundles`, and byte-identical determinism.

## Usage
```bash
make build   # Generate site/public/
make gate    # Build + run site-gates conformance verification
make test    # rustfmt + clippy + cargo test + site-gates
```
