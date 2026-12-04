---
schema: ac.document/v1
id: adr-0002
kind: decision
title: Specification as the behavioral source
revision: 1
sources:
  - ../../design/2026-12-04-proposal.md#설계-대화의-합의-기록
decision:
  status: accepted
  decided_on: "2026-12-05"
  discussion_decisions: [2]
  supersedes: []
---

# Specification as the behavioral source

## Context

Separately maintained prose, code, and proof can express different intentions while each looks internally consistent.
The operator wants formal methods to shape implementation from the beginning and reduce redundant test code.
Domain meaning must nevertheless be authored before it can be formalized.

## Decision

Intent and the [primitive meanings](../primitives.yaml) are authored inputs.
An executable formal definition and properties over that definition become the source of formalized behavior.
Supported generators derive Rust code and a human-readable behavioral document from that same source.
Proof and model-checking results identify the formal revision they verify.

```text
intent + primitive meanings
  → executable formal definition + properties
      → Lean proofs and TLA+ environment models
      → readable conditions, outcomes, invariants, and assumptions
      → generated Rust behavior → real adapters → consumer evidence
```

Natural-language descriptions in YAML establish vocabulary and review criteria; they do not by themselves supply formal semantics.
Review the derived document against intent, using allowed and rejected examples and relevant counterexamples.
An implementation that rejects every operation must not satisfy the intended contract merely because it prevents forbidden operations.
LLM explanations can help the reader but do not replace traceable renderings of the formal definition.

Lean supplies executable definitions and proofs of their stated properties.
TLA+ models relevant concurrency, interruption, retries, and environmental assumptions, with transitions tied to the implementation's transaction boundaries.
Shared transition semantics and additional environment assumptions must be explicit when both are used.
An intermediate language is allowed when it reduces the total implementation and verification burden; its relation to the source also needs a preservation argument.

Start with one small contract that the initial ac runtime actually consumes.
Compare existing generation tools on that contract, then adapt or build only the missing capability.
The first selected contract is repository document validation, using a small typed rule IL to generate Rust predicates and the metadata reference.
This lets the first CLI check ac's own ADRs before the company runtime exists.
Stale decision adoption and execution ownership follow when their real state boundaries exist.

## Alternatives considered

| Alternative | Why it was not selected as the primary direction |
|---|---|
| Handwrite code and documentation, then add tests and proofs | Keeps separate behavioral sources whose agreement becomes an ongoing obligation. |
| Begin with Rust and extract a Lean model | Useful for checking supported handwritten boundaries, but does not alone deliver the chosen specification-first development direction. |
| Build a general compiler and universal intermediate language first | Expands the project before evidence that a small real contract needs that machinery. |

Aeneas remains a candidate for checking supported Rust boundaries against the intended specification.
The [research record](../../design/2026-12-04-research.md#형식-명세와-생성-도구) lists broader extraction candidates and their observed limits.
The first experiment uses only the rule constructs required by document metadata; it does not adopt a general Lean-to-Rust compiler.

## Consequences and verification

The first experiment must link the same formal revision to generated documents, generated code, and verification results, and show a changed condition reaching every derived artifact.
Deliberately broken guards or generated behavior must be detected at the relevant verification boundary.
Record the assumptions left in generators, integer representations, foreign functions, runtimes, compilers, and I/O adapters.
Proofs of Lean statements and finite TLA+ model checks do not automatically establish the behavior of the entire Rust system.

Reduce tests that duplicate established guarantees, while retaining real-boundary verification of storage, serialization, external effects, restarts, UI, and performance not covered by those guarantees.
The [first implementation boundary](../../crates/ac-cli/src/docs/README.md) records the selected subset and what is checked rather than proved.
Broader generation remains open; revisit the small emitter when a required contract, failed preservation check, or measured cost invalidates it.
