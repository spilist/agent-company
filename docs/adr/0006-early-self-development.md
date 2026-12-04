---
schema: ac.document/v1
id: adr-0006
kind: decision
title: Early self-development
revision: 1
sources:
  - ../../design/2026-12-04-proposal.md#설계-대화의-합의-기록
decision:
  status: accepted
  decided_on: "2026-12-05"
  discussion_decisions: [3]
  supersedes: []
---

# Early self-development

## Context

ac is a program that must improve through its own use from an early stage.
A large orchestration framework built before real use would postpone feedback on its central assumptions.

## Decision

Begin with reproducible development tools, structural checks, and one actual specification-to-execution contract.
Then connect one machine, one member, and a small web interface through goal and comment intake, work, verification evidence, acceptance, and wiki resolution.
Complete one real improvement to ac through that flow and use ac for subsequent development.
Add multiple members, hosts, CI resource coordination, and richer terminal interaction after the initial flow works.

Rust owns ac's CLI, daemon, server, and operating behavior; SvelteKit owns the web interface.
External tools can use other languages when reusing them is the better choice.
Development tools and formal methods are part of the first working foundation.
The follow-up implementation starts with a Lean-defined document-rule IL, generated Rust validation, and a CLI that checks this repository's own ADRs.
TLA+ enters where concurrent state transitions require it, rather than as a ritual for a pure document predicate.

Running ac and a candidate development build have distinct state and processes.
Retain a way to read state and restart the prior version without depending on a healthy candidate.
Migration from another operating system requires explicit transfer of ownership, trigger shutdown, handling of unfinished effects, and recovery evidence.

## Alternatives considered

| Alternative | Why it was not selected |
|---|---|
| Build all distributed orchestration and terminal features first | Delays direct feedback and expands unvalidated assumptions. |
| Deliver only a skill collection | Does not own durable state, admission, execution, or the shared operating view. |
| Defer formal methods until the implementation is complete | Misses the intended opportunity for specifications to shape the first real contracts. |

## Consequences and verification

The first CLI contributes to ac development but does not by itself establish the entire self-development loop.
Each stage needs a consumer-visible result and evidence at its real boundaries.
The [roadmap](../development-roadmap.md) records current implementation and remaining stages.
Revisit the sequence when a demonstrated dependency prevents the next small usable result.
