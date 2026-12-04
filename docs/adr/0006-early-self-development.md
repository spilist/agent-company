---
status: accepted
decided_on: "2026-12-05"
sources:
  - "[Design discussion](../../design/2026-12-04-proposal.md#decisions)"
---

Use ac to improve itself as soon as one real company workflow can run end to end.
Early use should expose operating friction before a large orchestration framework embeds untested assumptions.

## Choice

Begin with reproducible development tools, structural checks, and a specification-to-execution contract.
Connect one machine, one member, and a small web interface through goal intake, work, evidence, acceptance, and wiki resolution.
Complete a real ac improvement through that flow, then use it for subsequent development.
The [roadmap](../roadmap.md) owns later expansion.

Rust owns the CLI, daemon, server, and operating behavior; SvelteKit owns the web interface.
Reuse suitable external tools regardless of their implementation language.
Introduce formal methods with the first real contract rather than adding them after implementation.

Separate the running system from development candidates and retain an independent recovery path.
Migration requires explicit ownership transfer, old-trigger shutdown, unfinished-effect reconciliation, and recovery evidence.

## Alternatives

| Alternative | Reason not selected |
|---|---|
| Build distributed orchestration and terminals first | Delays direct feedback and expands unvalidated assumptions. |
| Deliver only skills | Does not own durable state, admission, execution, or shared views. |
| Defer formal methods | Misses their opportunity to shape the initial contracts. |

## Consequences

A bootstrap CLI contributes to development without establishing the complete company loop.
Qualify each expansion with a consumer-visible result and evidence at its real boundaries.
Revisit the sequence when a demonstrated dependency prevents the next usable result.
