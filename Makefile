.SUFFIXES:
.DELETE_ON_ERROR:
.ONESHELL:
.SHELLFLAGS := -eu -c

.PHONY: build gate cloud-bundle-check site-contracts e2e-probar e2e-games bashrs-lint comply coverage marketing-queue dds-c1-gate dds-c1-e2e dds-c2-gate dds-c2-e2e dds-c3-gate dds-c3-e2e dds-c4-gate dds-c4-e2e dds-c5-gate dds-c5-e2e dds-c6-gate dds-c6-e2e test sovereign-gate clean

MANIFEST := site/Cargo.toml
# The prerenderer takes the build stamp (real commit and committer time) as input and
# reads no clock; the gate checks sim-index.json against the commit it runs at.
SITE_COMMIT ?= $(shell git rev-parse HEAD)
SITE_COMMIT_TIME ?= $(shell git show -s --format=%cI HEAD)
export SITE_COMMIT SITE_COMMIT_TIME
E2E_MANIFEST := site/e2e/Cargo.toml
G2D_MANIFEST := crates/games2d-web/Cargo.toml
G3D_MANIFEST := crates/games3d-web/Cargo.toml
DRAC_MANIFEST := crates/dracula3d-web/Cargo.toml
GS_MANIFEST := crates/gamestudio-web/Cargo.toml
AP01_MANIFEST := crates/arcade-pack-01-web/Cargo.toml
SP01_MANIFEST := crates/sim-pack-01-web/Cargo.toml
AP02_MANIFEST := crates/arcade-pack-02-web/Cargo.toml
SP02_MANIFEST := crates/sim-pack-02-web/Cargo.toml
AP03_MANIFEST := crates/arcade-pack-03-web/Cargo.toml
SP03_MANIFEST := crates/sim-pack-03-web/Cargo.toml
AP04_MANIFEST := crates/arcade-pack-04-web/Cargo.toml
SP04_MANIFEST := crates/sim-pack-04-web/Cargo.toml
MAPS_MANIFEST := crates/maps-web/Cargo.toml
FP01_MANIFEST := crates/finance-pack-01-web/Cargo.toml
FP02_MANIFEST := crates/finance-pack-02-web/Cargo.toml
FP03_MANIFEST := crates/finance-pack-03-web/Cargo.toml
FP04_MANIFEST := crates/finance-pack-04-web/Cargo.toml
FP05_MANIFEST := crates/finance-pack-05-web/Cargo.toml
FP06_MANIFEST := crates/finance-pack-06-web/Cargo.toml
FP07_MANIFEST := crates/finance-pack-07-web/Cargo.toml
FP08_MANIFEST := crates/finance-pack-08-web/Cargo.toml
FP09_MANIFEST := crates/finance-pack-09-web/Cargo.toml
FP10_MANIFEST := crates/finance-pack-10-web/Cargo.toml
FP11_MANIFEST := crates/finance-pack-11-web/Cargo.toml
FP12_MANIFEST := crates/finance-pack-12-web/Cargo.toml
GG_MANIFEST := crates/gg-core/Cargo.toml
NB_CORE_MANIFEST := crates/nb-core/Cargo.toml
NB01_MANIFEST := crates/nb-pack-01-web/Cargo.toml
NB02_MANIFEST := crates/nb-pack-02-web/Cargo.toml
NB03_MANIFEST := crates/nb-pack-03-web/Cargo.toml
NB04_MANIFEST := crates/nb-pack-04-web/Cargo.toml
NB05_MANIFEST := crates/nb-pack-05-web/Cargo.toml
NB06_MANIFEST := crates/nb-pack-06-web/Cargo.toml
NB07_MANIFEST := crates/nb-pack-07-web/Cargo.toml
NB08_MANIFEST := crates/nb-pack-08-web/Cargo.toml
NB09_MANIFEST := crates/nb-pack-09-web/Cargo.toml
NB10_MANIFEST := crates/nb-pack-10-web/Cargo.toml
NB11_MANIFEST := crates/nb-pack-11-web/Cargo.toml
NB12_MANIFEST := crates/nb-pack-12-web/Cargo.toml
NB13_MANIFEST := crates/nb-pack-13-web/Cargo.toml
NB14_MANIFEST := crates/nb-pack-14-web/Cargo.toml
NB15_MANIFEST := crates/nb-pack-15-web/Cargo.toml
NB16_MANIFEST := crates/nb-pack-16-web/Cargo.toml
NB17_MANIFEST := crates/nb-pack-17-web/Cargo.toml
NB18_MANIFEST := crates/nb-pack-18-web/Cargo.toml
MP4_MANIFEST := crates/mp4-export-web/Cargo.toml
DDS_CORE_MANIFEST := crates/dds-sim-core/Cargo.toml
DDS_C1_MANIFEST := crates/dds-c1-web/Cargo.toml
DDS_C2_MANIFEST := crates/dds-c2-web/Cargo.toml
DDS_C3_MANIFEST := crates/dds-c3-web/Cargo.toml
DDS_C4_MANIFEST := crates/dds-c4-web/Cargo.toml
DDS_C5_MANIFEST := crates/dds-c5-web/Cargo.toml
SIM_CONTRACT_MANIFEST := crates/sim-contract-core/Cargo.toml
WEBOS_CORE_MANIFEST := crates/webos-core/Cargo.toml
K8S_CORE_MANIFEST := crates/k8s-core/Cargo.toml
MLOPS_CORE_MANIFEST := crates/mlops-core/Cargo.toml
WEBOS_WEB_MANIFEST := crates/webos-web/Cargo.toml
K8S_WEB_MANIFEST := crates/k8s-web/Cargo.toml
MLOPS_WEB_MANIFEST := crates/mlops-web/Cargo.toml
# The vendored cloud bundle is reproducible with exactly these tools.
CLOUD_MANIFEST := crates/cloud-web/Cargo.toml
CLOUD_RUSTC := 1.100.1
CLOUD_WASM_BINDGEN := 0.2.118
CLOUD_BUNDLE_MANIFEST ?= site/vendor/cloud/MANIFEST.toml
DDS_C6_MANIFEST := crates/dds-c6-web/Cargo.toml
QUEUE_DATE ?= $(shell date -u +%Y-%m-%d)
SITE_NT ?= /tmp/interactive-paiml-site.nt
export PROPTEST_CASES ?= 64
export RUST_MIN_STACK ?= 8388608

build:
	cargo run --locked --manifest-path $(MANIFEST) -p site-prerender -- site site/public

gate: build
	cargo run --locked --manifest-path $(MANIFEST) -p site-gates -- site site/public

site-contracts: build
	pv validate contracts/site
	pv lint --gate sigma contracts/site
	pv extract --check contracts/site
	cargo run --locked --manifest-path $(MANIFEST) -p site-gates -- --emit-nt "$(SITE_NT)" site site/public
	pv shape-validate --shapes site/gates/shapes.yaml "$(SITE_NT)"
	rm -f "$(SITE_NT)"

e2e-probar: build
	probador playbook playbooks/site-e2e.yaml --fail-fast --mutate -o target/probar/playbooks
	cargo fmt --manifest-path $(E2E_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(E2E_MANIFEST) --all-targets -- -D warnings
	cargo test --locked --manifest-path $(E2E_MANIFEST)

bashrs-lint:
	bash -n deploy/deploy.sh scripts/verify-solutions.sh scripts/capture-term-transcript.sh scripts/canary-mutate-artifacts.sh scripts/export-preview-board.sh
	shellcheck -S error deploy/deploy.sh scripts/verify-solutions.sh scripts/capture-term-transcript.sh scripts/canary-mutate-artifacts.sh scripts/export-preview-board.sh
	bashrs lint --level warning --fail-on warning deploy/deploy.sh scripts/verify-solutions.sh scripts/capture-term-transcript.sh scripts/canary-mutate-artifacts.sh scripts/export-preview-board.sh Makefile
	bash deploy/deploy.sh --self-test
	bash scripts/verify-solutions.sh --self-test
	bash scripts/capture-term-transcript.sh --self-test
	bash scripts/export-preview-board.sh --self-test
	bash scripts/canary-mutate-artifacts.sh --self-test

coverage:
	cargo llvm-cov --locked --manifest-path $(MANIFEST) --workspace --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --manifest-path $(G2D_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --manifest-path $(G3D_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --manifest-path $(DRAC_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --manifest-path $(GS_MANIFEST) --lib --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(AP01_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(SP01_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(AP02_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(SP02_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(AP03_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(SP03_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(AP04_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(SP04_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --manifest-path $(MAPS_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP01_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP02_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP03_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP04_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP05_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP06_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP07_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP08_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP09_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP10_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP11_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(FP12_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --manifest-path $(GG_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB_CORE_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB01_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB02_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB03_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB04_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB05_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB06_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB07_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB08_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB09_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB10_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB11_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB12_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB13_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB14_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB15_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB16_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB17_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(NB18_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --manifest-path $(MP4_MANIFEST) --show-missing-lines --fail-under-lines 100
	cargo llvm-cov --locked --lib --manifest-path $(DDS_CORE_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --locked --lib --manifest-path $(DDS_C1_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --locked --lib --manifest-path $(DDS_C2_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --locked --lib --manifest-path $(DDS_C3_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --locked --lib --manifest-path $(DDS_C4_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --locked --lib --manifest-path $(DDS_C5_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --lib --manifest-path $(SIM_CONTRACT_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --lib --manifest-path $(WEBOS_CORE_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --lib --manifest-path $(K8S_CORE_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --lib --manifest-path $(MLOPS_CORE_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --locked --lib --manifest-path $(WEBOS_WEB_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --locked --lib --manifest-path $(K8S_WEB_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --locked --lib --manifest-path $(MLOPS_WEB_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100
	cargo llvm-cov --locked --lib --manifest-path $(DDS_C6_MANIFEST) --show-missing-lines --fail-under-lines 100 --fail-under-functions 100

comply:
	pmat comply check

marketing-queue:
	cargo run --locked --manifest-path $(MANIFEST) -p site-prerender -- --queue site marketing-queue $(QUEUE_DATE)

e2e-games: build
	pv validate contracts/games/game-played-v1.yaml
	pv lint contracts/games/game-played-v1.yaml
	pv lint --gate sigma contracts/games
	cargo run --locked --manifest-path $(MANIFEST) -p game-e2e -- --self-test
	mkdir -p site/target
	cargo run --locked --manifest-path $(MANIFEST) -p game-e2e -- --site site --public site/public --shapes contracts/games/game-played.shapes.yaml --out-nt site/target/game-played.nt

# Opt-in: rebuild cloud_boot.js, cloud_web.js and cloud_web_bg.wasm from source into
# <target>/cloud-pkg and fail unless each matches its SHA-256 in CLOUD_BUNDLE_MANIFEST.
# Panic messages carry dependency paths, so the cargo home is remapped to a fixed name.
cloud-bundle-check:
	bash -c 'set -euo pipefail; \
	  unset CARGO_ENCODED_RUSTFLAGS; \
	  export RUSTFLAGS="--remap-path-prefix=$${CARGO_HOME:-$$HOME/.cargo}=/cargo"; \
	  have=$$(rustc --version | cut -d" " -f2); \
	  if [ "$$have" != "$(CLOUD_RUSTC)" ]; then echo "need rustc $(CLOUD_RUSTC), have $$have" >&2; exit 1; fi; \
	  have=$$(wasm-bindgen --version | cut -d" " -f2); \
	  if [ "$$have" != "$(CLOUD_WASM_BINDGEN)" ]; then echo "need wasm-bindgen $(CLOUD_WASM_BINDGEN), have $$have" >&2; exit 1; fi; \
	  target_dir="$${CARGO_TARGET_DIR:-crates/cloud-web/target}"; \
	  pkg_dir="$${target_dir}/cloud-pkg"; \
	  mkdir -p "$$pkg_dir"; \
	  cargo build --locked --manifest-path $(CLOUD_MANIFEST) --target wasm32-unknown-unknown --release; \
	  wasm-bindgen --target web --no-typescript --out-dir "$$pkg_dir" "$${target_dir}/wasm32-unknown-unknown/release/cloud_web.wasm"; \
	  cargo run --quiet --locked --manifest-path $(CLOUD_MANIFEST) --example cloud_boot > "$${pkg_dir}/cloud_boot.js"; \
	  for f in cloud_boot.js cloud_web.js cloud_web_bg.wasm; do \
	    grep -E "^\"$${f}\" = \"[0-9a-f]{64}\"\$$" "$(CLOUD_BUNDLE_MANIFEST)" | cut -d\" -f4 | xargs -I{} printf "%s  %s\n" {} "$$f"; \
	  done > "$${pkg_dir}/SHA256SUMS"; \
	  test "$$(wc -l < "$${pkg_dir}/SHA256SUMS")" -eq 3; \
	  cd "$$pkg_dir" && sha256sum --strict --check SHA256SUMS'

# LAB (#83, owner: course-builder): opt-in byte-ceiling & wasm-bindgen 0.2.118 check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c1-gate:
	cargo fmt --manifest-path $(DDS_CORE_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_CORE_MANIFEST)
	cargo fmt --manifest-path $(DDS_C1_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C1_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C1_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C1_MANIFEST)
	cargo build --locked --manifest-path $(DDS_C1_MANIFEST) --target wasm32-unknown-unknown --release
	bash -c 'set -euo pipefail; \
	  wb_ver=$$(wasm-bindgen --version); \
	  test "$$wb_ver" = "wasm-bindgen 0.2.118"; \
	  target_dir="$${CARGO_TARGET_DIR:-crates/dds-c1-web/target}"; \
	  pkg_dir="$${target_dir}/dds-c1-pkg"; \
	  wasm_in="$${target_dir}/wasm32-unknown-unknown/release/dds_c1_web.wasm"; \
	  boot_out=$$(cargo run --locked --manifest-path crates/dds-c1-web/Cargo.toml --example dds_c1_boot); \
	  expected_boot=$$(printf "import init from \"./dds_c1_web.js\";\nvoid init();"); \
	  test "$$boot_out" = "$$expected_boot"; \
	  boot_lines=$$(printf "%s\n" "$$boot_out" | wc -l); \
	  test "$$boot_lines" -eq 2; \
	  rm -rf "$$pkg_dir"; \
	  wasm-bindgen --target web --no-typescript --out-dir "$$pkg_dir" "$$wasm_in"; \
	  test -s "$${pkg_dir}/dds_c1_web.js"; \
	  grep -q "export function start()" "$${pkg_dir}/dds_c1_web.js"; \
	  grep -q "__wbg_init as default" "$${pkg_dir}/dds_c1_web.js"; \
	  grep -a -q "__paimlSim" "$${pkg_dir}/dds_c1_web_bg.wasm"; \
	  for slug in c1-globe-leagues c1-two-engines c1-schema-graph c1-parquet-columns c1-where-filter-cloud c1-normalize-explode c1-join-particles c1-fanout-check c1-group-bars c1-season-team-terrain c1-points-race; do \
	    grep -a -q "$$slug" "$${pkg_dir}/dds_c1_web_bg.wasm"; \
	  done; \
	  wasm_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c1_web_bg.wasm" | wc -c); \
	  js_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c1_web.js" | wc -c); \
	  combined_gz=$$((wasm_gz + js_gz)); \
	  echo "dds-c1-web post-bindgen wasm gz: $${wasm_gz} B (<= 58368 B), combined gz: $${combined_gz} B (<= 65000 B)"; \
	  rm -rf "$$pkg_dir"; \
	  test "$$wasm_gz" -gt 0; \
	  test "$$wasm_gz" -le 58368; \
	  test "$$combined_gz" -le 65000'

# LAB (#83, owner: course-builder): opt-in live headless-Chrome WebGL2 E2E check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c1-e2e:
	cargo fmt --manifest-path $(E2E_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(E2E_MANIFEST) --all-targets -- -D warnings
	cargo test --locked --manifest-path $(E2E_MANIFEST) --test dds_c1_e2e -- --ignored

# LAB (#83, owner: course-builder): opt-in byte-ceiling & wasm-bindgen 0.2.118 check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c2-gate:
	cargo fmt --manifest-path $(DDS_C2_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C2_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C2_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C2_MANIFEST)
	cargo build --locked --manifest-path $(DDS_C2_MANIFEST) --target wasm32-unknown-unknown --release
	bash -c 'set -euo pipefail; \
	  wb_ver=$$(wasm-bindgen --version); \
	  test "$$wb_ver" = "wasm-bindgen 0.2.118"; \
	  target_dir="$${CARGO_TARGET_DIR:-crates/dds-c2-web/target}"; \
	  pkg_dir="$${target_dir}/dds-c2-pkg"; \
	  wasm_in="$${target_dir}/wasm32-unknown-unknown/release/dds_c2_web.wasm"; \
	  boot_out=$$(cargo run --locked --manifest-path crates/dds-c2-web/Cargo.toml --example dds_c2_boot); \
	  expected_boot=$$(printf "import init from \"./dds_c2_web.js\";\nvoid init();"); \
	  test "$$boot_out" = "$$expected_boot"; \
	  boot_lines=$$(printf "%s\n" "$$boot_out" | wc -l); \
	  test "$$boot_lines" -eq 2; \
	  rm -rf "$$pkg_dir"; \
	  wasm-bindgen --target web --no-typescript --out-dir "$$pkg_dir" "$$wasm_in"; \
	  test -s "$${pkg_dir}/dds_c2_web.js"; \
	  grep -q "export function start()" "$${pkg_dir}/dds_c2_web.js"; \
	  grep -q "__wbg_init as default" "$${pkg_dir}/dds_c2_web.js"; \
	  grep -a -q "__paimlSim" "$${pkg_dir}/dds_c2_web_bg.wasm"; \
	  for slug in c2-percentile-staircase c2-skew-tails-hist c2-league-box-array c2-home-advantage-pairs c2-running-rate-ribbon c2-poisson-fit-bars c2-season-monte-carlo-cloud c2-confounder-planes c2-zscore-shelf c2-league-z-terrain c2-bootstrap-cloud; do \
	    grep -a -q "$$slug" "$${pkg_dir}/dds_c2_web_bg.wasm"; \
	  done; \
	  wasm_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c2_web_bg.wasm" | wc -c); \
	  js_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c2_web.js" | wc -c); \
	  combined_gz=$$((wasm_gz + js_gz)); \
	  echo "dds-c2-web post-bindgen wasm gz: $${wasm_gz} B (<= 58368 B), combined gz: $${combined_gz} B (<= 65000 B)"; \
	  rm -rf "$$pkg_dir"; \
	  test "$$wasm_gz" -gt 0; \
	  test "$$wasm_gz" -le 58368; \
	  test "$$combined_gz" -le 65000'

# LAB (#83, owner: course-builder): opt-in live headless-Chrome WebGL2 E2E check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c2-e2e:
	cargo fmt --manifest-path $(E2E_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(E2E_MANIFEST) --all-targets -- -D warnings
	cargo test --locked --manifest-path $(E2E_MANIFEST) --test dds_c2_e2e -- --ignored

# LAB (#83, owner: course-builder): opt-in byte-ceiling & wasm-bindgen 0.2.118 check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c3-gate:
	cargo fmt --manifest-path $(DDS_C3_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C3_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C3_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C3_MANIFEST)
	cargo build --locked --manifest-path $(DDS_C3_MANIFEST) --target wasm32-unknown-unknown --release
	bash -c 'set -euo pipefail; \
	  wb_ver=$$(wasm-bindgen --version); \
	  test "$$wb_ver" = "wasm-bindgen 0.2.118"; \
	  target_dir="$${CARGO_TARGET_DIR:-crates/dds-c3-web/target}"; \
	  pkg_dir="$${target_dir}/dds-c3-pkg"; \
	  wasm_in="$${target_dir}/wasm32-unknown-unknown/release/dds_c3_web.wasm"; \
	  boot_out=$$(cargo run --locked --manifest-path crates/dds-c3-web/Cargo.toml --example dds_c3_boot); \
	  expected_boot=$$(printf "import init from \"./dds_c3_web.js\";\nvoid init();"); \
	  test "$$boot_out" = "$$expected_boot"; \
	  boot_lines=$$(printf "%s\n" "$$boot_out" | wc -l); \
	  test "$$boot_lines" -eq 2; \
	  rm -rf "$$pkg_dir"; \
	  wasm-bindgen --target web --no-typescript --out-dir "$$pkg_dir" "$$wasm_in"; \
	  test -s "$${pkg_dir}/dds_c3_web.js"; \
	  grep -q "export function start()" "$${pkg_dir}/dds_c3_web.js"; \
	  grep -q "__wbg_init as default" "$${pkg_dir}/dds_c3_web.js"; \
	  grep -a -q "__paimlSim" "$${pkg_dir}/dds_c3_web_bg.wasm"; \
	  for slug in c3-null-voids c3-duplicate-stacks c3-form-trails c3-rest-surface c3-leakage-beams c3-random-split-conveyor c3-time-cutoff-plane c3-rating-plane-fit c3-residual-wall c3-calibration-surface c3-model-compare-bars; do \
	    grep -a -q "$$slug" "$${pkg_dir}/dds_c3_web_bg.wasm"; \
	  done; \
	  wasm_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c3_web_bg.wasm" | wc -c); \
	  js_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c3_web.js" | wc -c); \
	  combined_gz=$$((wasm_gz + js_gz)); \
	  echo "dds-c3-web post-bindgen wasm gz: $${wasm_gz} B (<= 58368 B), combined gz: $${combined_gz} B (<= 65000 B)"; \
	  rm -rf "$$pkg_dir"; \
	  test "$$wasm_gz" -gt 0; \
	  test "$$wasm_gz" -le 58368; \
	  test "$$combined_gz" -le 65000'

# LAB (#83, owner: course-builder): opt-in live headless-Chrome WebGL2 E2E check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c3-e2e:
	cargo fmt --manifest-path $(E2E_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(E2E_MANIFEST) --all-targets -- -D warnings
	cargo test --locked --manifest-path $(E2E_MANIFEST) --test dds_c3_e2e -- --ignored

# LAB (#83, owner: course-builder): opt-in byte-ceiling & wasm-bindgen 0.2.118 check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c4-gate:
	cargo fmt --manifest-path $(DDS_CORE_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_CORE_MANIFEST)
	cargo fmt --manifest-path $(DDS_C4_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C4_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C4_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C4_MANIFEST)
	cargo build --locked --manifest-path $(DDS_C4_MANIFEST) --target wasm32-unknown-unknown --release
	bash -c 'set -euo pipefail; \
	  wb_ver=$$(wasm-bindgen --version); \
	  test "$$wb_ver" = "wasm-bindgen 0.2.118"; \
	  target_dir="$${CARGO_TARGET_DIR:-crates/dds-c4-web/target}"; \
	  pkg_dir="$${target_dir}/dds-c4-pkg"; \
	  wasm_in="$${target_dir}/wasm32-unknown-unknown/release/dds_c4_web.wasm"; \
	  boot_out=$$(cargo run --locked --manifest-path crates/dds-c4-web/Cargo.toml --example dds_c4_boot); \
	  expected_boot=$$(printf "import init from \"./dds_c4_web.js\";\nvoid init();"); \
	  test "$$boot_out" = "$$expected_boot"; \
	  boot_lines=$$(printf "%s\n" "$$boot_out" | wc -l); \
	  test "$$boot_lines" -eq 2; \
	  rm -rf "$$pkg_dir"; \
	  wasm-bindgen --target web --no-typescript --out-dir "$$pkg_dir" "$$wasm_in"; \
	  test -s "$${pkg_dir}/dds_c4_web.js"; \
	  grep -q "export function start()" "$${pkg_dir}/dds_c4_web.js"; \
	  grep -q "__wbg_init as default" "$${pkg_dir}/dds_c4_web.js"; \
	  grep -a -q "__paimlSim" "$${pkg_dir}/dds_c4_web_bg.wasm"; \
	  for slug in c4-elo-trajectory c4-elo-update-vector c4-season-replay-rating-space c4-k-error-surface c4-elo-vs-points-3d c4-score-weight-plane c4-mvp-season-lollipops c4-weight-sweep-surface c4-score-vs-rating-rank c4-gap-vectors c4-pipeline-flow; do \
	    grep -a -q "$$slug" "$${pkg_dir}/dds_c4_web_bg.wasm"; \
	  done; \
	  wasm_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c4_web_bg.wasm" | wc -c); \
	  js_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c4_web.js" | wc -c); \
	  combined_gz=$$((wasm_gz + js_gz)); \
	  echo "dds-c4-web post-bindgen wasm gz: $${wasm_gz} B (<= 58368 B), combined gz: $${combined_gz} B (<= 65000 B)"; \
	  rm -rf "$$pkg_dir"; \
	  test "$$wasm_gz" -gt 0; \
	  test "$$wasm_gz" -le 58368; \
	  test "$$combined_gz" -le 65000'

# LAB (#83, owner: course-builder): opt-in live headless-Chrome WebGL2 E2E check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c4-e2e:
	cargo fmt --manifest-path $(E2E_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(E2E_MANIFEST) --all-targets -- -D warnings
	cargo test --locked --manifest-path $(E2E_MANIFEST) --test dds_c4_e2e -- --ignored

# LAB (#83, owner: course-builder): opt-in byte-ceiling & wasm-bindgen 0.2.118 check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c5-gate:
	cargo fmt --manifest-path $(DDS_CORE_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_CORE_MANIFEST)
	cargo fmt --manifest-path $(DDS_C5_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C5_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C5_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C5_MANIFEST)
	cargo fmt --manifest-path $(SIM_CONTRACT_MANIFEST) -- --check
	cargo clippy --manifest-path $(SIM_CONTRACT_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(SIM_CONTRACT_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(SIM_CONTRACT_MANIFEST)
	cargo fmt --manifest-path $(WEBOS_CORE_MANIFEST) -- --check
	cargo clippy --manifest-path $(WEBOS_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(WEBOS_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(WEBOS_CORE_MANIFEST)
	cargo fmt --manifest-path $(K8S_CORE_MANIFEST) -- --check
	cargo clippy --manifest-path $(K8S_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(K8S_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(K8S_CORE_MANIFEST)
	cargo fmt --manifest-path $(MLOPS_CORE_MANIFEST) -- --check
	cargo clippy --manifest-path $(MLOPS_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(MLOPS_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(MLOPS_CORE_MANIFEST)
	cargo fmt --manifest-path $(WEBOS_WEB_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(WEBOS_WEB_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(WEBOS_WEB_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(WEBOS_WEB_MANIFEST)
	cargo fmt --manifest-path $(K8S_WEB_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(K8S_WEB_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(K8S_WEB_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(K8S_WEB_MANIFEST)
	cargo fmt --manifest-path $(MLOPS_WEB_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(MLOPS_WEB_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(MLOPS_WEB_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(MLOPS_WEB_MANIFEST)
	cargo build --locked --manifest-path $(DDS_C5_MANIFEST) --target wasm32-unknown-unknown --release
	bash -c 'set -euo pipefail; \
	  wb_ver=$$(wasm-bindgen --version); \
	  test "$$wb_ver" = "wasm-bindgen 0.2.118"; \
	  target_dir="$${CARGO_TARGET_DIR:-crates/dds-c5-web/target}"; \
	  pkg_dir="$${target_dir}/dds-c5-pkg"; \
	  wasm_in="$${target_dir}/wasm32-unknown-unknown/release/dds_c5_web.wasm"; \
	  boot_out=$$(cargo run --locked --manifest-path crates/dds-c5-web/Cargo.toml --example dds_c5_boot); \
	  expected_boot=$$(printf "import init from \"./dds_c5_web.js\";\nvoid init();"); \
	  test "$$boot_out" = "$$expected_boot"; \
	  boot_lines=$$(printf "%s\n" "$$boot_out" | wc -l); \
	  test "$$boot_lines" -eq 2; \
	  rm -rf "$$pkg_dir"; \
	  wasm-bindgen --target web --no-typescript --out-dir "$$pkg_dir" "$$wasm_in"; \
	  test -s "$${pkg_dir}/dds_c5_web.js"; \
	  grep -q "export function start()" "$${pkg_dir}/dds_c5_web.js"; \
	  grep -q "__wbg_init as default" "$${pkg_dir}/dds_c5_web.js"; \
	  grep -a -q "__paimlSim" "$${pkg_dir}/dds_c5_web_bg.wasm"; \
	  for slug in c5-update-rule-layers c5-order-date-slots c5-recursive-cte-unroll c5-check-towers c5-sql-k-grid c5-score-floor-cut c5-team-elo-colors c5-sql-params-sweep c5-rank-ribbons c5-score-breakdown-stacks c5-view-dag; do \
	    grep -a -q "$$slug" "$${pkg_dir}/dds_c5_web_bg.wasm"; \
	  done; \
	  wasm_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c5_web_bg.wasm" | wc -c); \
	  js_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c5_web.js" | wc -c); \
	  combined_gz=$$((wasm_gz + js_gz)); \
	  echo "dds-c5-web post-bindgen wasm gz: $${wasm_gz} B (<= 58368 B), combined gz: $${combined_gz} B (<= 65000 B)"; \
	  rm -rf "$$pkg_dir"; \
	  test "$$wasm_gz" -gt 0; \
	  test "$$wasm_gz" -le 58368; \
	  test "$$combined_gz" -le 65000'

# LAB (#83, owner: course-builder): opt-in live headless-Chrome WebGL2 E2E check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c5-e2e:
	cargo fmt --manifest-path $(E2E_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(E2E_MANIFEST) --all-targets -- -D warnings
	cargo test --locked --manifest-path $(E2E_MANIFEST) --test dds_c5_e2e -- --ignored

# LAB (#83, owner: course-builder): opt-in byte-ceiling & wasm-bindgen 0.2.118 check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c6-gate:
	cargo fmt --manifest-path $(DDS_CORE_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_CORE_MANIFEST)
	cargo fmt --manifest-path $(DDS_C6_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C6_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C6_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C6_MANIFEST)
	cargo build --locked --manifest-path $(DDS_C6_MANIFEST) --target wasm32-unknown-unknown --release
	bash -c 'set -euo pipefail; \
	  wb_ver=$$(wasm-bindgen --version); \
	  test "$$wb_ver" = "wasm-bindgen 0.2.118"; \
	  target_dir="$${CARGO_TARGET_DIR:-crates/dds-c6-web/target}"; \
	  pkg_dir="$${target_dir}/dds-c6-pkg"; \
	  wasm_in="$${target_dir}/wasm32-unknown-unknown/release/dds_c6_web.wasm"; \
	  boot_out=$$(cargo run --locked --manifest-path crates/dds-c6-web/Cargo.toml --example dds_c6_boot); \
	  expected_boot=$$(printf "import init from \"./dds_c6_web.js\";\nvoid init();"); \
	  test "$$boot_out" = "$$expected_boot"; \
	  boot_lines=$$(printf "%s\n" "$$boot_out" | wc -l); \
	  test "$$boot_lines" -eq 2; \
	  rm -rf "$$pkg_dir"; \
	  wasm-bindgen --target web --no-typescript --out-dir "$$pkg_dir" "$$wasm_in"; \
	  test -s "$${pkg_dir}/dds_c6_web.js"; \
	  grep -q "export function start()" "$${pkg_dir}/dds_c6_web.js"; \
	  grep -q "__wbg_init as default" "$${pkg_dir}/dds_c6_web.js"; \
	  grep -a -q "__paimlSim" "$${pkg_dir}/dds_c6_web_bg.wasm"; \
	  for slug in c6-proposal-shells c6-permission-lattice c6-context-knee c6-stage-hold-dag c6-gate-detection-surface c6-score-vs-comply c6-receipt-fork-tree c6-andon-parallel-lines c6-nested-eval-loops c6-leakage-gap-cloud c6-baseline-beat-region c6-drift-rollback-stairs; do \
	    grep -a -q "$$slug" "$${pkg_dir}/dds_c6_web_bg.wasm"; \
	  done; \
	  wasm_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c6_web_bg.wasm" | wc -c); \
	  js_gz=$$(gzip -9 -c "$${pkg_dir}/dds_c6_web.js" | wc -c); \
	  combined_gz=$$((wasm_gz + js_gz)); \
	  echo "dds-c6-web post-bindgen wasm gz: $${wasm_gz} B (<= 58368 B), combined gz: $${combined_gz} B (<= 65000 B)"; \
	  rm -rf "$$pkg_dir"; \
	  test "$$wasm_gz" -gt 0; \
	  test "$$wasm_gz" -le 58368; \
	  test "$$combined_gz" -le 65000'

# LAB (#83, owner: course-builder): opt-in live headless-Chrome WebGL2 E2E check.
# #83 owns adding the nightly schedule; graduates after 3 green nightly runs + operator approval.
dds-c6-e2e:
	cargo fmt --manifest-path $(E2E_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(E2E_MANIFEST) --all-targets -- -D warnings
	cargo test --locked --manifest-path $(E2E_MANIFEST) --test dds_c6_e2e -- --ignored

test: build gate
	cargo fmt --manifest-path $(MANIFEST) --all -- --check
	cargo clippy --locked --manifest-path $(MANIFEST) --workspace --all-targets -- -D warnings
	cargo test --locked --manifest-path $(MANIFEST) --workspace
	cargo fmt --manifest-path $(G2D_MANIFEST) -- --check
	cargo clippy --manifest-path $(G2D_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(G2D_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(G2D_MANIFEST)
	cargo fmt --manifest-path $(G3D_MANIFEST) -- --check
	cargo clippy --manifest-path $(G3D_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(G3D_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(G3D_MANIFEST)
	cargo fmt --manifest-path $(DRAC_MANIFEST) -- --check
	cargo clippy --manifest-path $(DRAC_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(DRAC_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(DRAC_MANIFEST)
	cargo fmt --manifest-path $(GS_MANIFEST) -- --check
	cargo clippy --manifest-path $(GS_MANIFEST) --all-targets -- -D warnings
	cargo test --manifest-path $(GS_MANIFEST)
	cargo fmt --manifest-path $(AP01_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(AP01_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(AP01_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(AP01_MANIFEST)
	cargo fmt --manifest-path $(SP01_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(SP01_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(SP01_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(SP01_MANIFEST)
	cargo fmt --manifest-path $(AP02_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(AP02_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(AP02_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(AP02_MANIFEST)
	cargo fmt --manifest-path $(SP02_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(SP02_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(SP02_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(SP02_MANIFEST)
	cargo fmt --manifest-path $(AP03_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(AP03_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(AP03_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(AP03_MANIFEST)
	cargo fmt --manifest-path $(SP03_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(SP03_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(SP03_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(SP03_MANIFEST)
	cargo fmt --manifest-path $(AP04_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(AP04_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(AP04_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(AP04_MANIFEST)
	cargo fmt --manifest-path $(SP04_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(SP04_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(SP04_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(SP04_MANIFEST)
	cargo fmt --manifest-path $(MAPS_MANIFEST) -- --check
	cargo clippy --manifest-path $(MAPS_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(MAPS_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(MAPS_MANIFEST)
	cargo fmt --manifest-path $(FP01_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP01_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP01_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP01_MANIFEST)
	cargo fmt --manifest-path $(FP02_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP02_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP02_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP02_MANIFEST)
	cargo fmt --manifest-path $(FP03_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP03_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP03_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP03_MANIFEST)
	cargo fmt --manifest-path $(FP04_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP04_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP04_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP04_MANIFEST)
	cargo fmt --manifest-path $(FP05_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP05_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP05_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP05_MANIFEST)
	cargo fmt --manifest-path $(FP06_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP06_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP06_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP06_MANIFEST)
	cargo fmt --manifest-path $(FP07_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP07_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP07_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP07_MANIFEST)
	cargo fmt --manifest-path $(FP08_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP08_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP08_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP08_MANIFEST)
	cargo fmt --manifest-path $(FP09_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP09_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP09_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP09_MANIFEST)
	cargo fmt --manifest-path $(FP10_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP10_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP10_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP10_MANIFEST)
	cargo fmt --manifest-path $(FP11_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP11_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP11_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP11_MANIFEST)
	cargo fmt --manifest-path $(FP12_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(FP12_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(FP12_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(FP12_MANIFEST)
	cargo fmt --manifest-path $(GG_MANIFEST) -- --check
	cargo clippy --manifest-path $(GG_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(GG_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(GG_MANIFEST)
	cargo fmt --manifest-path $(NB_CORE_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB_CORE_MANIFEST)
	cargo fmt --manifest-path $(NB01_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB01_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB01_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB01_MANIFEST)
	cargo fmt --manifest-path $(NB02_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB02_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB02_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB02_MANIFEST)
	cargo fmt --manifest-path $(NB03_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB03_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB03_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB03_MANIFEST)
	cargo fmt --manifest-path $(NB04_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB04_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB04_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB04_MANIFEST)
	cargo fmt --manifest-path $(NB05_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB05_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB05_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB05_MANIFEST)
	cargo fmt --manifest-path $(NB06_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB06_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB06_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB06_MANIFEST)
	cargo fmt --manifest-path $(NB07_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB07_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB07_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB07_MANIFEST)
	cargo fmt --manifest-path $(NB08_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB08_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB08_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB08_MANIFEST)
	cargo fmt --manifest-path $(NB09_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB09_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB09_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB09_MANIFEST)
	cargo fmt --manifest-path $(NB10_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB10_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB10_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB10_MANIFEST)
	cargo fmt --manifest-path $(NB11_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB11_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB11_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB11_MANIFEST)
	cargo fmt --manifest-path $(NB12_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB12_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB12_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB12_MANIFEST)
	cargo fmt --manifest-path $(NB13_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB13_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB13_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB13_MANIFEST)
	cargo fmt --manifest-path $(NB14_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB14_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB14_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB14_MANIFEST)
	cargo fmt --manifest-path $(NB15_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB15_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB15_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB15_MANIFEST)
	cargo fmt --manifest-path $(NB16_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB16_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB16_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB16_MANIFEST)
	cargo fmt --manifest-path $(NB17_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB17_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB17_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB17_MANIFEST)
	cargo fmt --manifest-path $(NB18_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(NB18_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(NB18_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(NB18_MANIFEST)
	cargo fmt --manifest-path $(MP4_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(MP4_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(MP4_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(MP4_MANIFEST)
	cargo fmt --manifest-path $(DDS_CORE_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_CORE_MANIFEST)
	cargo fmt --manifest-path $(DDS_C1_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C1_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C1_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C1_MANIFEST)
	cargo fmt --manifest-path $(DDS_C2_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C2_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C2_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C2_MANIFEST)
	cargo fmt --manifest-path $(DDS_C3_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C3_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C3_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C3_MANIFEST)
	cargo fmt --manifest-path $(DDS_C4_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C4_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C4_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C4_MANIFEST)
	cargo fmt --manifest-path $(DDS_C5_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C5_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C5_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C5_MANIFEST)
	cargo fmt --manifest-path $(SIM_CONTRACT_MANIFEST) -- --check
	cargo clippy --manifest-path $(SIM_CONTRACT_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(SIM_CONTRACT_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(SIM_CONTRACT_MANIFEST)
	cargo fmt --manifest-path $(WEBOS_CORE_MANIFEST) -- --check
	cargo clippy --manifest-path $(WEBOS_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(WEBOS_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(WEBOS_CORE_MANIFEST)
	cargo fmt --manifest-path $(K8S_CORE_MANIFEST) -- --check
	cargo clippy --manifest-path $(K8S_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(K8S_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(K8S_CORE_MANIFEST)
	cargo fmt --manifest-path $(MLOPS_CORE_MANIFEST) -- --check
	cargo clippy --manifest-path $(MLOPS_CORE_MANIFEST) --all-targets -- -D warnings
	cargo clippy --manifest-path $(MLOPS_CORE_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path $(MLOPS_CORE_MANIFEST)
	cargo fmt --manifest-path $(WEBOS_WEB_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(WEBOS_WEB_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(WEBOS_WEB_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(WEBOS_WEB_MANIFEST)
	cargo fmt --manifest-path $(K8S_WEB_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(K8S_WEB_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(K8S_WEB_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(K8S_WEB_MANIFEST)
	cargo fmt --manifest-path $(MLOPS_WEB_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(MLOPS_WEB_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(MLOPS_WEB_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(MLOPS_WEB_MANIFEST)
	cargo fmt --manifest-path $(DDS_C6_MANIFEST) -- --check
	cargo clippy --locked --manifest-path $(DDS_C6_MANIFEST) --all-targets -- -D warnings
	cargo clippy --locked --manifest-path $(DDS_C6_MANIFEST) --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --locked --manifest-path $(DDS_C6_MANIFEST)

sovereign-gate: bashrs-lint test site-contracts e2e-probar e2e-games coverage comply

clean:
	rm -rf site/public site/target site/e2e/target target/probar
