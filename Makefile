export PATH := $(HOME)/.elan/bin:$(PATH)
SPEC_DIR := crates/ac-cli/src/docs/spec
DOCSPEC := $(SPEC_DIR)/.lake/build/bin/docspec

.PHONY: formal generate rules format-docs verify

formal:
	cd $(SPEC_DIR) && lake build

generate: formal
	$(DOCSPEC) generate

rules: formal
	$(DOCSPEC) rules

format-docs:
	awiki format -root . -recursive

verify: formal
	$(DOCSPEC) check-generated
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked
	cargo run --locked --quiet -- docs check docs/adr
	awiki lint -root . -recursive
