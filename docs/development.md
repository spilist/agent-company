The Rust CLI validates ADR metadata using predicates generated from a Lean rule IL.
awiki checks the repository's document structure and links; the [contract](../crates/ac-cli/src/docs/contract.md) describes the proof and execution boundaries.

## Setup

Install Rust through rustup and Lean through elan; their repository toolchain files pin the versions.
Install awiki with `brew install corca-ai/tap/awiki`; the lint configuration is qualified against version 0.7.1.
The Makefile includes elan's standard user bin directory without modifying shell profiles.

## Commands

Run these from the repository root.

| Command | Purpose |
|---|---|
| `make verify` | Build proofs, check generated freshness, run Rust checks and tests, validate ADRs, and lint documentation. |
| `make generate` | Regenerate Rust predicates after changing the Lean rules. |
| `make rules` | Render the current ADR metadata contract from those same rules. |
| `make format-docs` | Apply awiki formatting. |
| `cargo run --locked -- docs check --json docs/adr` | Inspect structured ADR diagnostics. |

Exit status distinguishes valid documents, invalid documents, and unavailable input.
The [roadmap](roadmap.md) owns tools and product capabilities still to be integrated.

## Writing work

The prompts in `.github/ISSUE_TEMPLATE/` and `.github/PULL_REQUEST_TEMPLATE.md` connect intent, evidence, and consumer acceptance.
Scale detail to the decision; link existing rationale instead of repeating it.
These templates guide authors; the [admission adapter](adr/0004-issue-admission-and-structure.md) remains planned work.
