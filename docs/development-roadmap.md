---
schema: ac.document/v1
id: development-roadmap
kind: plan
title: Development roadmap
revision: 2
sources:
  - adr/README.md
---

# Development roadmap

## First usable foundation

The first implementation is a Rust document checker generated from a small Lean rule IL.
It consumes this repository's ADRs, so the initial formal contract already contributes to ac development.
The [contract boundary](../crates/ac-cli/src/docs/README.md) names the proved properties, real-input verification, and remaining trust assumptions.
This is an initial bootstrap, not the completed company runtime or full development environment.

| Entry point | Result |
|---|---|
| `cargo run --locked -- docs check docs` | Validate the repository's Markdown frontmatter and selected-file ID uniqueness. |
| `cargo run --locked -- docs check --json docs/adr` | Return structured diagnostics for the selected ADR directory. |
| `make generate` | Build the Lean source and regenerate Rust predicates, rule JSON, and format documentation. |
| `make verify` | Check formal build, generated freshness, formatting, Clippy, boundary tests, and actual documents. |

Install Rust through rustup and Lean through elan; repository toolchain files pin the required versions.
The Makefile accepts the normal tool PATH and includes elan's standard user bin directory.
Cargo.lock and the Lean manifest record the dependency resolution.
No global default toolchain or shell-profile change is required.

## Next development tools

Connect each tool to actual owned inputs and demonstrate a representative violation before calling its gate complete.
Local and CI entry points must use the same verification definition.

| Area | Next work |
|---|---|
| Documentation | Integrate awiki for navigation and document maintenance; keep its responsibilities distinct from metadata admission. |
| Duplication and structure | Integrate nose and enforce real dependency boundaries without source-length caps. |
| Rust | Evaluate nextest, cargo-deny, dependency-use checks, and build/cache options against the actual workspace. |
| Web | At the first SvelteKit package, connect Oxc, tsrs, Svelte-specific checks, and rev-dep to the files they support. |
| Formal methods | Expand the rule contract only for demonstrated requirements; introduce TLA+ for concurrent adoption and execution ownership. |
| CI and machines | Reuse official runner behavior, declare shared resource budgets, and measure queue and execution latency. |

`tsrs` here denotes the TypeScript compiler implemented in Rust, not the Rust-to-TypeScript type-export crate `ts-rs`.
Candidate tool versions and integration choices remain to be verified during their setup.
Speed experiments compare correctness and cold, warm, no-op, and small-edit costs on the same revision and host.

## Smallest company loop

After the foundation, connect one machine, one member, and a small SvelteKit view to one goal and parent conversation.
Complete one real ac improvement through intake, work, evidence, acceptance, and wiki publication before widening orchestration.
Then verify two competing owners, main handoff, interruption and restart, and conflicting decision revisions.
Multi-host execution, shared CI budgets, product adapters, and terminal/mobile integration follow that working loop.
Each expansion requires observed consumer value and a clear owner for state, authority, and verification.

## Machine files and direct viewing

Include a machine file browser in the web tool: choose a machine and exposed root, navigate its directory tree, and open files directly.
Use the browser's existing display and playback capabilities for supported formats, and add dedicated renderers for selected formats such as Markdown.
Markdown offers rendered and source views, with relative links and images resolved against the same filesystem context.
Unsupported formats retain an open or download path to the original file.
The machine daemon supplies directory and file observations; the view identifies their host, path, and observed version and handles changes or disconnection explicitly.
Start with one host and read-only navigation alongside the first web workspace, then extend the same contract to other hosts.
Use established libraries for the additional renderers, and load directory entries incrementally so large trees do not require full scans.
The accepted interaction direction and its verification boundary are recorded in [shared views](adr/0005-shared-views.md).
