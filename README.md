---
schema: ac.document/v1
id: agent-company
kind: guide
title: agent-company
revision: 1
sources:
  - docs/adr/README.md
  - docs/development-roadmap.md
---

# agent-company

ac is a software factory and operating system for an agent company: a military company whose members act within commander's intent.
Humans and agents share goals, conversations, decisions, and evidence through views suited to each reader.

## Read the design

- [Architecture decisions](docs/adr/README.md): ten agreed choices grouped into six ADRs.
- [Core operating principles](docs/core-operating-principles.md): the criteria governing changes.
- [Primitives](docs/primitives.yaml): domain meaning, contracts, and existing implementation bindings.
- [Development roadmap](docs/development-roadmap.md): the current foundation and next working results.
- [Machine files and shared views](docs/adr/0005-shared-views.md): a planned file tree with direct browser-native file viewing and additional renderers for selected formats.

## Current implementation

A small Lean rule IL defines document metadata validation and generates Rust predicates, actionable diagnostics, and the [format reference](docs/document-format.md).
The Rust CLI checks this repository's own documents.
The [verification boundary](crates/ac-cli/src/docs/README.md) distinguishes the proved properties from checks of generated execution and real file inputs.
The company runtime, web workspace, and machine file browser remain planned work.

Install Rust through rustup and Lean through elan; the repository pins their versions.
From the repository root:

```sh
cargo run --locked -- docs check README.md docs
make verify
```

After changing the Lean rules, run `make generate` and then `make verify`.
The [research and discussion](design/2026-12-04-proposal.md) preserve the original design process; accepted ADRs govern current choices.
