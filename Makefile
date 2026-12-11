.DEFAULT_GOAL := verify
include tools.mk
NPM := npm exec --yes --package=npm@$(NPM_VERSION) -- npm
export PATH := $(CURDIR)/.tools/bin:$(HOME)/.elan/bin:$(PATH)
SPEC_DIR := crates/ac-cli/src/docs/spec
DOCSPEC := $(SPEC_DIR)/.lake/build/bin/docspec
CONVERSATION_SPEC_DIR := crates/ac-cli/src/conversations/spec
CONVERSATIONSPEC := $(CONVERSATION_SPEC_DIR)/.lake/build/bin/conversationspec
ISSUE_SPEC_DIR := crates/ac-cli/src/issues/spec
ISSUESPEC := $(ISSUE_SPEC_DIR)/.lake/build/bin/issuespec
COMPANY_SPEC_DIR := crates/ac-cli/src/company/spec
COMPANYSPEC := $(COMPANY_SPEC_DIR)/.lake/build/bin/companyspec
RUST_VERSION := $(shell sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
LEAN_VERSION := $(shell sed 's/.*:v//' lean-toolchain)
JOURNAL_SPEC_DIR := crates/ac-cli/src/journal/spec
JOURNALSPEC := $(JOURNAL_SPEC_DIR)/.lake/build/bin/journalspec
SLOT_SPEC_DIR := crates/ac-cli/src/slots/spec
SLOTSPEC := $(SLOT_SPEC_DIR)/.lake/build/bin/slotspec
DUTY_SPEC_DIR := crates/ac-cli/src/workspace/duty/spec
DUTYSPEC := $(DUTY_SPEC_DIR)/.lake/build/bin/dutyspec
SCHEDULE_SPEC_DIR := crates/ac-cli/src/workspace/schedule/spec
SCHEDULESPEC := $(SCHEDULE_SPEC_DIR)/.lake/build/bin/schedulespec
# TLC reads the generated rule modules from the library folder only when the model path is absolute.
TLC = mkdir -p target/tlc-tmp-$(2) && java -Djava.io.tmpdir=$(CURDIR)/target/tlc-tmp-$(2) -XX:+UseParallelGC -Xmx512m -DTLA-Library=$(CURDIR)/$(1)/generated -cp .tools/lib/tla2tools.jar tlc2.TLC -workers 2 -metadir target/tlc-$(2) $(CURDIR)/$(1)/$(3).tla
COMPANY_SOURCE ?= docs/Company Vocabulary.yaml

.PHONY: broken-models upgrade bootstrap install hooks hook-test context-hook-build doctor structural formal generate rules format-docs docs-verify verify web-bootstrap web-share web-own tools-share tools-own web-browser web-browser-deps company-view web-verify model-check test journal-view workspace-view

bootstrap: hooks .tools/bin/awiki .tools/bin/nose .tools/bin/cargo-shear .tools/bin/cargo-deny .tools/bin/elan-init .tools/lib/tla2tools.jar
	@command -v rustup >/dev/null || { echo 'Install rustup before make bootstrap. See docs/Development.md#setup.' >&2; exit 1; }
	rustup toolchain install --no-self-update
	@case "$$(elan --version 2>/dev/null)" in 'elan $(ELAN_VERSION) '*) ;; *) .tools/bin/elan-init -y --default-toolchain none --no-modify-path ;; esac
	elan toolchain install "$$(cat lean-toolchain)"
	$(MAKE) doctor
	$(MAKE) web-bootstrap web-browser
	$(MAKE) context-hook-build

hooks:
	@current="$$(git config --get core.hooksPath || :)"; \
	if [ -z "$$current" ]; then git config --local core.hooksPath .githooks; \
	elif [ "$$current" != .githooks ]; then echo "Existing core.hooksPath '$$current' was preserved; integrate .githooks/pre-commit before committing." >&2; exit 1; fi

hook-test:
	sh .githooks/test-pre-commit

context-hook-build: tools-own
	sh .codex/build-context-hook.sh

install:
	cargo install --locked --path crates/ac-cli $(if $(PREFIX),--root "$(PREFIX)",)

# Installs the checked-out revision on this host's workspace; see web/Workspace.md.
upgrade:
	@test -z "$$(git status --porcelain)" || { echo 'Commit or discard changes before installing.' >&2; exit 1; }
	cargo build --release --locked -p ac-cli
	$(MAKE) workspace-view
	target/release/ac workspace upgrade "$${AC_STORE:-$$HOME/.local/share/agent-company}" "$${AC_SETTINGS:-$$HOME/.config/agent-company/workspace.env}" web/dist/workspace "$$(git rev-parse HEAD)"

doctor: tools-own
	@command -v java >/dev/null || { echo 'Install Java 11 or newer for TLC. See docs/Development.md#setup.' >&2; exit 1; }
	@test "$$(awiki --version)" = '$(AWIKI_VERSION)' || { echo 'awiki must match tools.mk; run make bootstrap.' >&2; exit 1; }
	@test "$$(nose --version)" = 'nose $(NOSE_VERSION)' || { echo 'nose must match tools.mk; run make bootstrap.' >&2; exit 1; }
	@test "$$(cargo-shear --version)" = 'Version: $(SHEAR_VERSION)' || { echo 'cargo-shear must match tools.mk; run make bootstrap.' >&2; exit 1; }
	@test "$$(cargo-deny --version)" = 'cargo-deny $(DENY_VERSION)' || { echo 'cargo-deny must match tools.mk; run make bootstrap.' >&2; exit 1; }
	@case "$$(rustc --version)" in 'rustc $(RUST_VERSION) '*) ;; *) echo 'rustc must match rust-toolchain.toml; inspect rustup overrides.' >&2; exit 1 ;; esac
	@case "$$(lean --version)" in 'Lean (version $(LEAN_VERSION),'*) ;; *) echo 'Lean must match lean-toolchain; run make bootstrap.' >&2; exit 1 ;; esac
	@rustc --version
	@lean --version
	@test "$$(node --version)" = "v$$(cat .node-version)" || { echo 'Install the Node.js version in .node-version.' >&2; exit 1; }

web-bootstrap:
	$(NPM) --prefix web ci --ignore-scripts

# SvelteKit writes a checkout's generated config and types into web/node_modules/$$app, so a worktree
# links each installed package of the main checkout and never the folder itself.
web-share:
	@main="$$(dirname "$$(git rev-parse --path-format=absolute --git-common-dir)")/web"; \
	if [ -L web/node_modules ]; then unlink web/node_modules; fi; \
	if [ "$$main" -ef web ]; then echo 'This is the main checkout; run make web-bootstrap.' >&2; exit 1; fi; \
	test -d "$$main/node_modules/.bin" || { echo "Run make web-bootstrap in $$main first." >&2; exit 1; }; \
	cmp -s "$$main/package-lock.json" web/package-lock.json || { echo "$$main installs other packages; run make web-bootstrap here." >&2; exit 1; }; \
	if [ -d web/node_modules/.bin ] && [ ! -L web/node_modules/.bin ]; then echo 'web/node_modules is already its own install.' >&2; exit 1; fi; \
	mkdir -p web/node_modules; \
	for entry in "$$main"/node_modules/* "$$main"/node_modules/.bin; do name="$$(basename "$$entry")"; \
		case "$$name" in '$$app'|node_modules) continue ;; esac; ln -sfn "$$entry" "web/node_modules/$$name"; done

web-own:
	@test ! -L web/node_modules || { echo 'web/node_modules links to another checkout, so checks would read that checkout'"'"'s sources. Run make web-share.' >&2; exit 1; }

# A hook build writes its generations into .tools and selects one there, so a worktree links the
# main checkout's bin and lib and never the folder itself.
tools-share:
	@main="$$(dirname "$$(git rev-parse --path-format=absolute --git-common-dir)")/.tools"; \
	if [ -L .tools ]; then unlink .tools; fi; \
	if [ "$$main" -ef .tools ]; then echo 'This is the main checkout; run make bootstrap.' >&2; exit 1; fi; \
	test -d "$$main/bin" || { echo "Run make bootstrap in $$(dirname "$$main") first." >&2; exit 1; }; \
	if [ -d .tools/bin ] && [ ! -L .tools/bin ]; then echo '.tools is already its own install.' >&2; exit 1; fi; \
	mkdir -p .tools; ln -sfn "$$main/bin" .tools/bin; ln -sfn "$$main/lib" .tools/lib

tools-own:
	@test ! -L .tools || { echo '.tools links to another checkout, so a hook build would replace that checkout'"'"'s hook. Run make tools-share.' >&2; exit 1; }

web-browser:
	cd web && $(NPM) exec -- playwright install $(PLAYWRIGHT_INSTALL_FLAGS) chromium

# System libraries only, for a run whose browsers come from the cache.
web-browser-deps:
	cd web && $(NPM) exec -- playwright install-deps chromium

company-view: web-own
	@mkdir -p web/build
	cargo run --locked --quiet -- company describe --json "$(COMPANY_SOURCE)" > web/build/company.json.new
	mv web/build/company.json.new web/build/company.json
	$(NPM) --prefix web run build

journal-view: web-own
	@test -n "$(STORE)" || { echo 'Set STORE to the persistent journal directory.' >&2; exit 1; }
	@mkdir -p web/build
	cargo run --locked --quiet -- journal show "$(STORE)" $(if $(TASK),"$(TASK)",) > web/build/journal.json.new
	mv web/build/journal.json.new web/build/journal.json
	$(NPM) --prefix web run journal

workspace-view: web-own
	$(NPM) --prefix web run workspace

web-verify:
	@echo "== Web builds =="; time $(MAKE) company-view workspace-view
	@echo "== Web lint and check =="; time $(NPM) --prefix web run lint
	@time $(NPM) --prefix web run check
	@echo "== Playwright =="; time $(NPM) --prefix web test

structural: doctor
	@# Advisory only: duplicate findings are printed for review and never fail.
	nose query crates all
	cargo shear --locked --deny-warnings .
	cargo deny --locked --all-features check advisories sources

formal:
	cd $(SPEC_DIR) && lake build
	cd $(CONVERSATION_SPEC_DIR) && lake build
	cd $(ISSUE_SPEC_DIR) && lake build
	cd $(COMPANY_SPEC_DIR) && lake build
	cd $(JOURNAL_SPEC_DIR) && lake build
	cd $(SLOT_SPEC_DIR) && lake build
	cd $(DUTY_SPEC_DIR) && lake build
	cd $(SCHEDULE_SPEC_DIR) && lake build

# Parallel formal: the eight specs all require the shared Translate library,
# so running them fully parallel races on its build directory. Build the
# shared library once first, then the eight specs at once. On hosts with
# fewer than 4 cores (hosted runners) parallel contention is slower than
# serial, so fall back to serial there.
formal-parallel: formal-shared-first
	@if [ "$$(nproc 2>/dev/null || echo 2)" -lt 4 ]; then \
		$(MAKE) formal; \
	else \
		set -e; \
		cd $(SPEC_DIR) && lake build & p1=$$!; \
		cd $(CONVERSATION_SPEC_DIR) && lake build & p2=$$!; \
		cd $(ISSUE_SPEC_DIR) && lake build & p3=$$!; \
		cd $(COMPANY_SPEC_DIR) && lake build & p4=$$!; \
		cd $(JOURNAL_SPEC_DIR) && lake build & p5=$$!; \
		cd $(SLOT_SPEC_DIR) && lake build & p6=$$!; \
		cd $(DUTY_SPEC_DIR) && lake build & p7=$$!; \
		cd $(SCHEDULE_SPEC_DIR) && lake build & p8=$$!; \
		for p in $$p1 $$p2 $$p3 $$p4 $$p5 $$p6 $$p7 $$p8; do wait $$p; done; \
	fi

formal-shared-first:
	cd crates/ac-cli/spec && lake build

generate: formal
	$(DOCSPEC) generate
	$(CONVERSATIONSPEC) generate
	$(ISSUESPEC) generate
	$(COMPANYSPEC) generate
	$(JOURNALSPEC) generate
	$(SLOTSPEC) generate
	$(DUTYSPEC) generate
	$(SCHEDULESPEC) generate

rules: formal
	$(DOCSPEC) rules

format-docs:
	awiki format -root . -recursive

docs-verify:
	cargo run --locked --quiet -- docs check docs .github .agents AGENTS.md README.md crates/ac-cli/src
	cargo run --locked --quiet -- docs check --profile adr docs/adr
	cargo run --locked --quiet -- docs check --profile design docs/design
	cargo run --locked --quiet -- docs check --profile files --lengths docs
	cargo run --locked --quiet -- docs graph docs .github AGENTS.md README.md crates/ac-cli/src
	awiki lint -root . -recursive

model-check: .tools/lib/tla2tools.jar
	$(MAKE) -j4 model-journal model-duty model-conversations model-push model-schedule

.PHONY: model-journal model-duty model-conversations model-push model-schedule
model-push:
	$(call TLC,crates/ac-cli/src/workspace/push/spec,push-route,PushRoute)
	$(MAKE) broken-models SPECS="crates/ac-cli/src/workspace/push/spec"

model-journal:
	$(call TLC,$(JOURNAL_SPEC_DIR),journal,Journal)
	$(call TLC,$(JOURNAL_SPEC_DIR),publication,Publication)
	$(call TLC,$(JOURNAL_SPEC_DIR),delivery,Delivery)
	$(call TLC,$(JOURNAL_SPEC_DIR),rotation,Rotation)
	$(call TLC,$(JOURNAL_SPEC_DIR),continuation,Continuation)
	$(call TLC,$(JOURNAL_SPEC_DIR),terminal-open,TerminalOpen)
	$(call TLC,$(SLOT_SPEC_DIR),slots,Slots)
	$(MAKE) broken-models SPECS="$(JOURNAL_SPEC_DIR) $(SLOT_SPEC_DIR)"

model-duty:
	$(call TLC,$(DUTY_SPEC_DIR),duty,Duty)
	$(call TLC,$(DUTY_SPEC_DIR),outage,Outage)
	$(MAKE) broken-models SPECS="$(DUTY_SPEC_DIR)"

model-conversations:
	$(call TLC,$(CONVERSATION_SPEC_DIR),containers,Containers)
	$(call TLC,$(CONVERSATION_SPEC_DIR),restore,Restore)
	$(MAKE) broken-models SPECS="$(CONVERSATION_SPEC_DIR)"

model-schedule:
	$(call TLC,$(SCHEDULE_SPEC_DIR),schedule,Schedule)
	$(MAKE) broken-models SPECS="$(SCHEDULE_SPEC_DIR)"

# A broken variant is a config named MODEL-VARIANT.cfg whose first line is `\* violates INVARIANT`;
# the gate fails unless TLC reports exactly that invariant violated for it.
broken-models: .tools/lib/tla2tools.jar
	@set -e; for spec in $(SPECS); do for config in "$$spec"/*-*.cfg; do [ -e "$$config" ] || continue; \
		name="$$(basename "$$config" .cfg)"; model="$${name%%-*}"; \
		expected="$$(sed -n '1s/^\\\* violates //p' "$$config")"; \
		[ -n "$$expected" ] || { echo "$$config: the first line must be '\* violates INVARIANT'." >&2; exit 1; }; \
		mkdir -p "target/tlc-tmp-$$name"; \
		if java -Djava.io.tmpdir="$(CURDIR)/target/tlc-tmp-$$name" -XX:+UseParallelGC -Xmx512m -DTLA-Library="$(CURDIR)/$$spec/generated" -cp .tools/lib/tla2tools.jar tlc2.TLC -workers 2 -metadir "target/tlc-$$name" -config "$$name.cfg" "$(CURDIR)/$$spec/$$model.tla" 2>&1 | grep -q "Invariant $$expected is violated"; \
		then echo "$$name: $$expected is violated, as its broken variant requires."; \
		else echo "$$config: TLC did not report $$expected violated; the invariant no longer rejects this variant." >&2; exit 1; fi; \
	done; done

# Runs one domain's proofs, generated-freshness check, models and Rust tests: make test D=slots.
# A nested domain is named by its path, as in D=workspace/duty.
test: .tools/lib/tla2tools.jar
	@test -d "crates/ac-cli/src/$(D)" || { echo 'Set D to a folder of crates/ac-cli/src, such as D=slots.' >&2; exit 1; }
	@spec="crates/ac-cli/src/$(D)/spec"; if [ -d "$$spec" ]; then set -e; \
		(cd "$$spec" && lake build); \
		"$$spec"/.lake/build/bin/*spec check-generated; \
		for model in "$$spec"/*.tla; do [ -e "$$model" ] || continue; name="$$(basename "$$model" .tla)"; \
			java -XX:+UseParallelGC -Xmx512m -DTLA-Library="$(CURDIR)/$$spec/generated" -cp .tools/lib/tla2tools.jar tlc2.TLC -workers 2 -metadir "target/tlc-$$name" "$(CURDIR)/$$model"; \
		done; $(MAKE) --no-print-directory broken-models SPECS="$$spec"; fi
	@$(MAKE) --no-print-directory formal
	cargo test --locked --lib $(subst /,::,$(D))::
	cargo test --locked --lib every_translated_rule
	@if grep -q '^name = "$(D)-command"$$' crates/ac-cli/Cargo.toml; then set -x; cargo test --locked --test $(D)-command; fi

verify:
	@mkdir -p target; printf '{"at":"%s","start_unix":%s}\n' "$$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$$(date +%s)" > target/.perf-verify-start.json
	@echo "== Doctor =="; time $(MAKE) doctor
	@echo "== Lean =="; time $(MAKE) formal-parallel
	@echo "== Hooks and cargo build =="; time $(MAKE) hook-test context-hook-build
	$(DOCSPEC) check-generated
	$(CONVERSATIONSPEC) check-generated
	$(ISSUESPEC) check-generated
	$(COMPANYSPEC) check-generated
	$(JOURNALSPEC) check-generated
	$(SLOTSPEC) check-generated
	$(DUTYSPEC) check-generated
	$(SCHEDULESPEC) check-generated
	@echo "== TLC models and broken variants =="; time $(MAKE) model-check
	@echo "== Rust format and Clippy =="; time cargo fmt --all -- --check
	@time cargo clippy --locked --all-targets -- -D warnings
	@echo "== Rust tests =="; time cargo test --locked
	@echo "== Muse observer =="; PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s extensions/muse
	@echo "== Muse quota =="; PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s extensions/muse-quota
	@echo "== OpenCode observer =="; PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s extensions/opencode
	@echo "== Documentation =="; time $(MAKE) docs-verify
	cargo run --locked --quiet -- company describe --json > /dev/null
	@echo "== Structural checks =="; time $(MAKE) structural
	@echo "== Web verification =="; time $(MAKE) web-verify
	@mkdir -p target; start=$$(python3 -c "import json; print(json.load(open('target/.perf-verify-start.json'))['start_unix'])" 2>/dev/null || echo 0); now=$$(date +%s); wall=$$((now - start)); end=$$(date -u +%Y-%m-%dT%H:%M:%SZ); printf '{"at":"%s","wall_s":%s,"verify_wall_s":%s}\n' "$$end" "$$wall" "$$wall" > target/perf-verify.json; echo "verify wall $${wall}s -> target/perf-verify.json"
