---
epic: null
status: historical
vendors: []
# These seven lines were added on 2026-12-09 so the repository's spec front-matter check can
# read this file. Everything after the closing line is the original, byte for byte (SHA-256 in SPEC-LEDGER.md).
---
# Rebuild Plan: `interactive.paiml.com` (`paiml/interactive-paiml-website`)

## Approved Architecture (Noah, 2026-12-06)
1. **Repository**: Standalone `paiml/interactive-paiml-website` (`/home/noah/src/interactive-paiml-website`), following the exact Sovereign Stack site architecture:
   - Pure-Rust deterministic prerender (`site/prerender`)
   - `pv` SHACL Core conformance gate (`site/gates`, `shapes.yaml`, R19 fact-extraction/shape-judgment split)
   - **100.00% line coverage** (`cargo llvm-cov --fail-under-lines 100`)
   - **Zero hand-written JavaScript** (`CLAUDE.md`; only Rust-generated WASM loaders)
   - PMAT complexity (`Cyclomatic <= 30`, `Cognitive <= 25`, `0 SATD`) + `bashrs lint` + Hydrogen Adversarial Review **PASS** on every PR
2. **Distinct Visual Identity (Sovereign AI Stack Terminal Aesthetic)**:
   - Ground `#0a0a0a`, surface `#101010`, elevated `#161616`, rule `#2e2b24`, primary text `#ebe7dd`, muted `#9a958a`, amber-gold accent `#ffb000`, green `#6bd968`, blue `#7cc4ff`, coral `#ff5d3b`, `JetBrains Mono` typography — unmistakably distinct from `noahgift.com`'s navy `#0c1224` palette while sharing the same engineering rigor, accessible contrast (`>= 4.5:1`), `44px` tap targets, and zero-JS `<details>` share menus & collapsible topic/domain catalogs.
3. **100+ `.apr` Models & Simulations Inventory (TOML-driven, `<= 800 KB` per page)**:
   - **`/models/` (55+ `.apr` Models across 7 families)**:
     - Linear & Generalized Models (OLS, Ridge, Lasso, ElasticNet, Logistic, Softmax, Poisson, Quantile, Huber, RANSAC)
     - Trees & Ensembles (CART, Random Forest, Extra Trees, Gradient Boosting, LightGBM-style HistGBM, AdaBoost, Isolation Forest)
     - Clustering & Manifold (K-Means, K-Means++, DBSCAN, HDBSCAN, Hierarchical, GMM, Spectral, PCA, SVD, t-SNE, UMAP)
     - Neural & Transformer (MLP, CNN-MNIST, Tiny-Transformer, LoRA Fine-Tune, Q4K/Q8_0 Quantized Llama/Qwen, Whisper Tiny, BPE Tokenizer, Embedding)
     - Time Series & Signal (ARIMA, Exponential Smoothing, Kalman Filter, FFT Spectral, Brown Noise Generator, Wavelet Denoiser)
     - Probabilistic & Bayesian (Naive Bayes, Gaussian Process, Thompson Sampling, UCB1 Bandit, HMM Viterbi, MCMC Metropolis-Hastings)
     - NLP & Shell ML (Sentiment Classifier, TF-IDF Search, BM25 Ranker, Shell Command Predictor, NER Tagger, N-gram LM)
   - **`/simulations/` (50+ Reproducible Simulations across 6 domains)**:
     - Orbital & Astrodynamics (all 8 Yoshida-4 presets + Hohmann, Lagrange, Binary Star, Trojan Swarm, Keplerian perturbations)
     - Queueing & Operations Research (M/M/1, M/M/c, Kingman's Hockey Stick, Little's Law Factory, Jackson Network, Kanban WIP)
     - Combinatorial Optimization (TSP GRASP + 2-opt, Simulated Annealing, Ant Colony, Knapsack DP, Graph Coloring, Max-Flow)
     - Monte Carlo & Quantitative Finance (Monte Carlo Pi + Antithetic, S&P 500 Geometric Brownian Motion, Black-Scholes Greeks, Importance Sampling, Bootstrap CI)
     - Dynamical Systems & Physics (SIR/SEIR Epidemic, Lotka-Volterra Predator-Prey, Lorenz Attractor, Double Pendulum, Harmonic Oscillator, Wave Equation, Heat Diffusion)
     - Sovereign Stack Interactive Labs (WOS WebAssembly OS, Ruchy REPL, APR Explorer, Shell ML, Pong RL, Deterministic Agents)
   - **Total: 105+ catalog items** (55 `.apr` models + 50 simulations), EVERY item with its own canonical shareable `/models/<slug>/` or `/simulations/<slug>/` page, deterministic per-item SVG poster (`<= 4 KB`), `.apr` / EMC contract metadata, MathML equation, Share menu, and live Rust+WASM interactive canvas where bundled (`sim` WebGL2 + `demos` Canvas2D, both `<= 65 KB` gz)!
4. **Cross-Linking with `noahgift.com`**:
   - `interactive.paiml.com` links cleanly to `https://noahgift.com/courses/` and `https://noahgift.com/simulations/`.
   - `noahgift.com` links to `https://interactive.paiml.com/` (`models` & `simulations` hub) on `/simulations/` (verified in `links.lock.toml`).
5. **Hosting & Deploy**:
   - S3 origin `interactive.paiml.com-production-mces4cme` + CloudFront `ELY820FVFXAFF`.
   - **Gated cutover (`/grill-me` Branch 5)**: Deploy live ONLY after Hydrogen Adversarial Review **PASS**, GitHub Actions CI green (100.00% coverage), and Noah's explicit final OK.

---

## `/grill-me` Locked Rulings (Noah, 2026-12-06)
1. **Marketing Bot Mode**: Automated daily/scheduled posting queue with human-in-the-loop approval; writes ready-to-post LinkedIn/X/Substack drafts + 10s MP4s from `/marketing-feed.json` into `marketing-queue/` inside `interactive-paiml-website`.
2. **Solutions Proof Strictness**: Live-verified on build host / CI — every `/solutions/` command runs against its pinned tool binary and stdout must match `result_output` + `receipt_sha256`, failing CI on drift.
3. **Marketing Copy Template**: Technical proof-first (concrete metric/contract/receipt SHA, zero hype/zero `"proven"`), always ending with the 6-element CTA block (PAIML logo/video, `aprender`, newsletter, courses, site URL, `paiml.com`).
4. **Dual-Site Canonical Split**: `noahgift.com` owns personal brand, 140+ Courses, Books, Newsletter, & Flagship Simulations (12 live across 5 domains); `interactive.paiml.com` owns the 100+ Sovereign Stack `.apr` Models, Full Simulations Lab, & Open Source Solutions Gallery (cross-linked, distinct OG cards & palettes).
5. **Deploy Cutover**: No S3/CloudFront sync on `interactive.paiml.com` until Hydrogen Review PASS + CI green + Noah's explicit final OK.
