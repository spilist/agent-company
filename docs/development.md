The Rust CLI validates ADR metadata, preserves conversations, and admits GitHub issues using Lean-defined contracts.
The [document](../crates/ac-cli/src/docs/contract.md), [conversation](../crates/ac-cli/src/conversations/contract.md), and [issue](../crates/ac-cli/src/issues/contract.md) contracts describe proof and execution boundaries; awiki checks documentation.

## Setup

Install Rust through rustup and Lean through elan; their repository toolchain files pin the versions.
Install awiki with `brew install corca-ai/tap/awiki`; the lint configuration is qualified against version 0.7.1.
The Makefile includes elan's standard user bin directory without modifying shell profiles.

## Commands

Run these from the repository root.

| Command | Purpose |
|---|---|
| `make verify` | Build proofs, check generated freshness, run Rust checks and tests, validate ADRs, and lint documentation. |
| `make generate` | Regenerate Rust predicates after changing the Lean contracts. |
| `make rules` | Render the current ADR metadata contract from those same rules. |
| `make format-docs` | Apply awiki formatting. |
| `cargo run --locked -- docs check --json docs/adr` | Inspect structured ADR diagnostics. |
| `cargo run --locked -- conversations import-codex STORE LOG...` | Preserve explicit Codex logs and print committed snapshot receipts. |
| `cargo run --locked -- conversations show STORE SESSION [EVENT_ID]` | Read preserved events as JSON; an event ID selects it and up to two neighbors on either side. |
| `cargo run --locked -- conversations export STORE SESSION` | Render a Markdown conversation view to stdout. |
| `cargo run --locked -- issues template work` | Start an issue draft using the work template; `design` includes the generated comparison table. |
| `cargo run --locked -- issues check DRAFT` | Check a Markdown draft with YAML `key`, `title`, and `labels`. |
| `cargo run --locked -- issues create STORE OWNER/REPO DRAFT` | Check and register an issue, retaining the write intent and receipt. |
| `cargo run --locked -- issues inspect OWNER/REPO NUMBER` | Read an issue and the fingerprint required for an update. |
| `cargo run --locked -- issues update STORE OWNER/REPO NUMBER DRAFT` | Check the complete desired issue; set `expected` in its frontmatter from inspection. |
| `cargo run --locked -- issues reconcile STORE OWNER/REPO KEY NUMBER` | Recover an uncertain write from an exact matching issue. |

Exit status distinguishes valid documents, invalid documents, and unavailable input.
The [roadmap](roadmap.md) owns tools and product capabilities still to be integrated.
Choose a dedicated `STORE` directory outside the source repository, such as `$HOME/.local/share/agent-company`.
The importer reports unconsumed trailing bytes; rerun the same command after the source writer completes the record.
Issue commands use the installed, authenticated `gh` CLI and require an explicit repository.
Choose a unique draft key for each intended write and reuse that key when recovering it.

## Writing work

The prompts in `.github/ISSUE_TEMPLATE/` and `.github/PULL_REQUEST_TEMPLATE.md` connect intent, evidence, and consumer acceptance.
Scale detail to the decision; link existing rationale instead of repeating it.
The [admission adapter](../crates/ac-cli/src/issues/contract.md) checks writes made through ac; it does not prevent external GitHub edits.
The design template is generated with its checks; update the Lean source and run `make generate`.
