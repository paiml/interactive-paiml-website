.PHONY: build gate test clean

MANIFEST := site/Cargo.toml

build:
	cargo run --manifest-path $(MANIFEST) -p site-prerender -- site site/public

gate: build
	cargo run --manifest-path $(MANIFEST) -p site-gates -- site site/public

test:
	cargo fmt --manifest-path $(MANIFEST) -- --check
	cargo clippy --manifest-path $(MANIFEST) --workspace --all-targets -- -D warnings
	cargo test --manifest-path $(MANIFEST) --workspace
	$(MAKE) gate

clean:
	rm -rf site/public site/target
