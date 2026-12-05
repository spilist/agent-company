.DEFAULT_GOAL := verify
include tools.mk
export PATH := $(CURDIR)/.tools/bin:$(HOME)/.elan/bin:$(PATH)
SPEC_DIR := crates/ac-cli/src/docs/spec
DOCSPEC := $(SPEC_DIR)/.lake/build/bin/docspec
CONVERSATION_SPEC_DIR := crates/ac-cli/src/conversations/spec
CONVERSATIONSPEC := $(CONVERSATION_SPEC_DIR)/.lake/build/bin/conversationspec
ISSUE_SPEC_DIR := crates/ac-cli/src/issues/spec
ISSUESPEC := $(ISSUE_SPEC_DIR)/.lake/build/bin/issuespec
RUST_VERSION := $(shell sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
LEAN_VERSION := $(shell sed 's/.*:v//' lean-toolchain)

.PHONY: bootstrap install doctor structural formal generate rules format-docs verify

bootstrap: .tools/bin/awiki .tools/bin/nose .tools/bin/cargo-shear .tools/bin/elan-init
	@command -v rustup >/dev/null || { echo 'Install rustup before make bootstrap. See docs/Development.md#setup.' >&2; exit 1; }
	rustup toolchain install --no-self-update
	@case "$$(elan --version 2>/dev/null)" in 'elan $(ELAN_VERSION) '*) ;; *) .tools/bin/elan-init -y --default-toolchain none --no-modify-path ;; esac
	elan toolchain install "$$(cat lean-toolchain)"
	$(MAKE) doctor

install:
	cargo install --locked --path crates/ac-cli $(if $(PREFIX),--root "$(PREFIX)",)

doctor:
	@test "$$(awiki --version)" = '$(AWIKI_VERSION)' || { echo 'awiki must match tools.mk; run make bootstrap.' >&2; exit 1; }
	@test "$$(nose --version)" = 'nose $(NOSE_VERSION)' || { echo 'nose must match tools.mk; run make bootstrap.' >&2; exit 1; }
	@test "$$(cargo-shear --version)" = 'Version: $(SHEAR_VERSION)' || { echo 'cargo-shear must match tools.mk; run make bootstrap.' >&2; exit 1; }
	@case "$$(rustc --version)" in 'rustc $(RUST_VERSION) '*) ;; *) echo 'rustc must match rust-toolchain.toml; inspect rustup overrides.' >&2; exit 1 ;; esac
	@case "$$(lean --version)" in 'Lean (version $(LEAN_VERSION),'*) ;; *) echo 'Lean must match lean-toolchain; run make bootstrap.' >&2; exit 1 ;; esac
	@rustc --version
	@lean --version

structural: doctor
	nose query crates/ac-cli/src --baseline nose-baseline.json --fail-on new
	cargo shear --locked --deny-warnings .

formal:
	cd $(SPEC_DIR) && lake build
	cd $(CONVERSATION_SPEC_DIR) && lake build
	cd $(ISSUE_SPEC_DIR) && lake build

generate: formal
	$(DOCSPEC) generate
	$(CONVERSATIONSPEC) generate
	$(ISSUESPEC) generate

rules: formal
	$(DOCSPEC) rules

format-docs:
	awiki format -root . -recursive

verify: doctor formal
	$(DOCSPEC) check-generated
	$(CONVERSATIONSPEC) check-generated
	$(ISSUESPEC) check-generated
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked
	cargo run --locked --quiet -- docs check docs .github AGENTS.md README.md crates/ac-cli/src
	cargo run --locked --quiet -- docs check --profile adr docs/adr
	cargo run --locked --quiet -- docs graph docs .github AGENTS.md README.md crates/ac-cli/src
	awiki lint -root . -recursive
	$(MAKE) structural
