# interactive.paiml.com — The Sovereign AI Stack

Pure-Rust deterministic website showcasing **129 reproducible `.apr` machine learning models, WebGL2/WASM simulations, and receipt-backed Sovereign Stack solutions** (`aprender`, `forjar`, `xpile`, `pmat`, `bashrs`, `depyler`).

## Highlights
- **55 `.apr` Models** across 7 families (`linear`, `trees`, `clustering`, `neural`, `timeseries`, `bayesian`, `nlp`), each with a canonical `/models/<slug>/` page, deterministic SVG architecture poster (`<= 4 KB`), Presentation MathML equation, numerical contract, and `apr run` / `apr inspect` commands.
- **50 Reproducible Simulations** across 6 domains (`orbital`, `queueing`, `optimization`, `montecarlo`, `dynamical`, `labs`), including **12 live Rust+WASM simulations** (8 Yoshida-4 orbital WebGL2 presets + 4 interactive Canvas2D demos: M/M/1 Queue, TSP GRASP + 2-opt, Monte Carlo Pi, SIR Epidemic).
- **24 Verified Open Source Solutions** across 6 Sovereign Stack tools (`bashrs`, `pmat`, `aprender-contracts`, `depyler`, `xpile`, `forjar`) at `/solutions/<slug>/`, each with runnable code, verification contract, CLI output, and deterministic SHA-256 build receipt.
- **Machine-Readable Content Marketing Feed** at `/marketing-feed.json` listing all 129 canonical items with 64-hex `receipt_sha256` digests, share intent URLs, and the 6 enforced PAIML CTAs.
- **Zero Hand-Written JavaScript**: Strictly Rust-generated WASM loaders on the 12 live simulation pages; `0` `<script>` tags everywhere else.
- **100.00% Line Coverage** & pure-Rust conformance gate (`site/gates`) verifying all 133 canonical URLs, design tokens, S-A11Y, page transfer budgets, 6-element PAIML share template, `marketing-feed.json`, and byte-identical determinism.

## Usage
```bash
make build   # Generate site/public/
make gate    # Build + run site-gates conformance verification
make test    # rustfmt + clippy + cargo test + site-gates
```
