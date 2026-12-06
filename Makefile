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
	cargo fmt --manifest-path $(MANIFEST) -- --check
	cargo clippy --manifest-path $(MANIFEST) --workspace --all-targets -- -D warnings
	cargo test --manifest-path $(MANIFEST) --workspace
	$(MAKE) gate

clean:
	rm -rf site/public site/target
