.PHONY: build gate marketing-queue test clean

MANIFEST := site/Cargo.toml
QUEUE_DATE ?= $(shell date -u +%Y-%m-%d)

build:
	cargo run --manifest-path $(MANIFEST) -p site-prerender -- site site/public

gate: build
	cargo run --manifest-path $(MANIFEST) -p site-gates -- site site/public

marketing-queue:
	cargo run --manifest-path $(MANIFEST) -p site-prerender -- --queue site marketing-queue $(QUEUE_DATE)

test:
	cargo fmt --manifest-path $(MANIFEST) --all -- --check
	cargo clippy --manifest-path $(MANIFEST) --workspace --all-targets -- -D warnings
	cargo test --manifest-path $(MANIFEST) --workspace
	cargo fmt --manifest-path crates/games2d-web/Cargo.toml -- --check
	cargo clippy --manifest-path crates/games2d-web/Cargo.toml --all-targets -- -D warnings
	cargo test --manifest-path crates/games2d-web/Cargo.toml
	cargo fmt --manifest-path crates/dracula3d-web/Cargo.toml -- --check
	cargo clippy --manifest-path crates/dracula3d-web/Cargo.toml --all-targets -- -D warnings
	cargo clippy --manifest-path crates/dracula3d-web/Cargo.toml --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path crates/dracula3d-web/Cargo.toml
	cargo fmt --manifest-path crates/games3d-web/Cargo.toml -- --check
	cargo clippy --manifest-path crates/games3d-web/Cargo.toml --all-targets -- -D warnings
	cargo clippy --manifest-path crates/games3d-web/Cargo.toml --target wasm32-unknown-unknown --all-targets -- -D warnings
	cargo test --manifest-path crates/games3d-web/Cargo.toml
	cargo fmt --manifest-path crates/gamestudio-web/Cargo.toml -- --check
	cargo clippy --manifest-path crates/gamestudio-web/Cargo.toml --all-targets -- -D warnings
	cargo test --manifest-path crates/gamestudio-web/Cargo.toml
	$(MAKE) gate

clean:
	rm -rf site/public site/target
