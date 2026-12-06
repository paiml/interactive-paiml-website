# interactive.paiml.com — The Sovereign AI Stack

Pure-Rust deterministic website showcasing **173 reproducible `.apr` machine learning models, WebGL2/WASM simulations, formal math explorers, classic 2D & 3D arcade WASM games, and receipt-backed Sovereign Stack solutions & cheat sheets** (`aprender`, `forjar`, `xpile`, `pmat`, `bashrs`, `depyler`).

## Highlights
- **55 Live `.apr` Models** across 7 families (`linear`, `trees`, `clustering`, `neural`, `timeseries`, `bayesian`, `nlp`), each with a canonical `/models/<slug>/` page running deterministic SHA-256-verified `APR1` inference in Rust+WASM, deterministic SVG architecture poster (`<= 4 KB`), Presentation MathML equation, numerical contract, and `apr run` / `apr inspect` commands.
- **68 Live Rust+WASM Simulations** across 9 domains (`orbital`, `queueing`, `optimization`, `montecarlo`, `dynamical`, `labs`, `energy`, `bio`, `aero`) running interactive WebGL2 and HiDPI Canvas2D simulations with deterministic seeds, scenario presets, and falsifiable EMC contracts.
- **7 Classic 2D Arcade WASM Games** (`pong`, `breakout`, `lunar-lander`, `asteroids`, `space-invaders`, `snake`, `tetris`) with deterministic seeded AI attract mode, phosphor-vector HiDPI rendering, scoped keyboard focus, and exact conservation/physics contracts.
- **3 Classic 3D WebGL2 Vector Arcade Games** (`battlezone-3d`, `tempest-3d`, `star-raiders-3d`) with SE(2)/SO(3) kinematics, pre-divide clip-space near-plane clipping, swept-lane collisions, dynamic token palettes, and deterministic AI attract mode.
- **24 Verified Open Source Solutions + 10 Cheat Sheets + 6 Formal Math Explorers** across 6 Sovereign Stack tools (`bashrs`, `pmat`, `aprender-contracts`, `depyler`, `xpile`, `forjar`), each with runnable code, verification contract, CLI output, and deterministic SHA-256 build receipt.
- **Machine-Readable Content Marketing Feed** at `/marketing-feed.json` listing all 173 canonical items with 64-hex `receipt_sha256` digests, share intent URLs, and the 6 enforced PAIML CTAs.
- **Zero Hand-Written JavaScript**: Strictly Rust-generated WASM loaders on live pages; `0` `<script>` tags everywhere else.
- **100.00% Line Coverage** & pure-Rust conformance gate (`site/gates`) verifying all 180 canonical URLs, design tokens, S-A11Y, page transfer budgets, 6-element PAIML share template, `marketing-feed.json`, and byte-identical determinism.

## Usage
```bash
make build   # Generate site/public/
make gate    # Build + run site-gates conformance verification
make test    # rustfmt + clippy + cargo test + site-gates
```
