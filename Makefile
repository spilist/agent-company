export PATH := $(HOME)/.elan/bin:$(PATH)
SPEC_DIR := crates/ac-cli/src/docs/spec
DOCSPEC := $(SPEC_DIR)/.lake/build/bin/docspec
CONVERSATION_SPEC_DIR := crates/ac-cli/src/conversations/spec
CONVERSATIONSPEC := $(CONVERSATION_SPEC_DIR)/.lake/build/bin/conversationspec
ISSUE_SPEC_DIR := crates/ac-cli/src/issues/spec
ISSUESPEC := $(ISSUE_SPEC_DIR)/.lake/build/bin/issuespec

.PHONY: formal generate rules format-docs verify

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

verify: formal
	$(DOCSPEC) check-generated
	$(CONVERSATIONSPEC) check-generated
	$(ISSUESPEC) check-generated
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked
	cargo run --locked --quiet -- docs check docs/adr
	awiki lint -root . -recursive
