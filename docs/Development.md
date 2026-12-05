The Rust CLI validates ADR metadata, preserves conversations, and admits GitHub issues using Lean-defined contracts.
The [document](<../crates/ac-cli/src/docs/Document Contract.md>), [conversation](<../crates/ac-cli/src/conversations/Conversation Contract.md>), and [issue](<../crates/ac-cli/src/issues/Issue Contract.md>) contracts describe proof and execution boundaries; awiki checks documentation.

## Setup

Install rustup, then run `make bootstrap` with Make, curl, tar, and shasum available.
The [tool archive recipes](../tools.mk) pin versions and SHA-256 digests; binaries install under `.tools/bin` and elan uses its standard user directory without changing shell profiles.
Rust and Lean versions come from their repository toolchain files.
Linux and macOS archive recipes cover x86_64 and ARM64; the verified host and CI runner for this bootstrap are Linux x86_64.
The [CI workflow](../.github/workflows/verify.yml) runs the same bootstrap and verification commands.

## Commands

Run these from the repository root.

| Command | Purpose |
|---|---|
| `make bootstrap` | Install the pinned development tools and toolchains. |
| `make doctor` | Check the tool versions used by the gates. |
| `make verify` | Build proofs, check generated freshness, run Rust checks and tests, validate ADRs, lint documentation, and run structural checks. |
| `make generate` | Regenerate Rust predicates after changing the Lean contracts. |
| `make rules` | Render the current ADR metadata contract from those same rules. |
| `make format-docs` | Apply awiki formatting. |
| `make structural` | Check new duplication against the reviewed baseline and inspect unused or misplaced dependencies. |
| `cargo run --locked -- docs check --json docs/adr` | Inspect structured ADR diagnostics. |
| `cargo run --locked -- conversations import-codex STORE LOG...` | Preserve explicit Codex logs and print committed snapshot receipts. |
| `cargo run --locked -- conversations select-codex STORE EXPECTED_HEAD_OR_none HEAD_LOG ANCESTOR_LOG...` | Import sources and select the conversation declared by the head's retained-history boundaries. |
| `cargo run --locked -- conversations show STORE SESSION [EVENT_ID]` | Read the selected snapshot as JSON, or the archive if no head is selected; an event ID includes up to two neighbors on either side. |
| `cargo run --locked -- conversations history STORE SESSION [EVENT_ID]` | Read all preserved versions, including messages excluded after an edit. |
| `cargo run --locked -- conversations export STORE SESSION [--history]` | Render the selected or historical Markdown view to stdout. |
| `cargo run --locked -- issues template work` | Start an issue draft using the work template; `design` includes the generated comparison table. |
| `cargo run --locked -- issues check DRAFT` | Check a Markdown draft with YAML `key`, `title`, and `labels`. |
| `cargo run --locked -- issues create STORE OWNER/REPO DRAFT` | Check and register an issue, retaining the write intent and receipt. |
| `cargo run --locked -- issues inspect OWNER/REPO NUMBER` | Read an issue and the fingerprint required for an update. |
| `cargo run --locked -- issues update STORE OWNER/REPO NUMBER DRAFT` | Check the complete desired issue; set `expected` in its frontmatter from inspection. |
| `cargo run --locked -- issues reconcile STORE OWNER/REPO KEY NUMBER` | Recover an uncertain write from an exact matching issue. |

Exit status distinguishes valid documents, invalid documents, and unavailable input.
The [roadmap](Roadmap.md) owns tools and product capabilities still to be integrated.
Choose a dedicated `STORE` directory outside the source repository, such as `$HOME/.local/share/agent-company`.
The importer reports unconsumed trailing bytes; rerun the same command after the source writer completes the record.
For `select-codex`, supply the previous `head` digest or `none` initially, followed by the selected log and every ancestor it references.
Read the selected log path from Codex's thread state; filenames and import order alone do not identify its live head.
The [conversation contract](<../crates/ac-cli/src/conversations/Conversation Contract.md#codex-prompt-edits>) describes retained boundaries and supported sources.
Issue commands use the installed, authenticated `gh` CLI and require an explicit repository.
Choose a unique draft key for each intended write and reuse that key when recovering it.

## Writing work

The prompts in `.github/ISSUE_TEMPLATE/` and `.github/PULL_REQUEST_TEMPLATE.md` connect intent, evidence, and consumer acceptance.
Scale detail to the decision; link existing rationale instead of repeating it.
The [admission adapter](<../crates/ac-cli/src/issues/Issue Contract.md>) checks writes made through ac; it does not prevent external GitHub edits.
The design template is generated with its checks; update the Lean source and run `make generate`.

## Structural review

Nose's [configuration](../nose.toml) selects syntax and semantic comparison and identifies generated Rust sources.
The gate rejects new findings on Nose's default surface; use `.tools/bin/nose query crates/ac-cli/src all` to inspect additional hints, including shallow similarities between test scenarios.
Its [baseline](../nose-baseline.json) starts empty; new findings require judgment, not automatic extraction.
When retaining a finding is justified, include that reason in the PR and review the baseline change alongside the code.
Cargo-shear checks dependency declarations without rewriting them; it does not establish architecture boundaries between future crates.
