---
status: accepted
decided_on: "2026-12-05"
sources:
  - "[Source-first clarification](<../design/Initial Design Discussion.md#clarifications>)"
  - "[Formal-method comparison](<../design/Initial Design Research.md#formal-methods>)"
  - "[Engineering influences](<../design/Initial Design Research.md#engineering-philosophy>)"
---

Authored intent and domain meaning lead to an executable formal definition.
Derive behavior and readable contracts from that definition so separately maintained prose, code, and proofs do not drift.

The [formal-method comparison](<../design/Initial Design Research.md#formal-methods>) distinguishes Lean proof validation, TLA+ refinement, and candidate Rust extraction and generation paths.
The source-first ordering and small initial contract were the operator's choices, informed by that comparison rather than supplied by one framework.

## Choice (2026-12-05)

Use the [primitive meanings](<../Company Vocabulary.yaml>) as vocabulary and review criteria; natural-language YAML does not itself provide formal semantics.
Lean defines executable behavior and its properties; TLA+ models relevant concurrency and environmental assumptions against real transaction boundaries.
Use a small intermediate language when it reduces the total implementation and verification burden.
As verified implementation coverage grows, remove gates that only repeat established guarantees.
Retain verification of assumptions, generated correspondence, and external boundaries that the proof does not cover.

Review derived behavior against intent using allowed cases, rejected cases, and assumptions.
Rejecting every operation is not a valid substitute for allowing the intended progress.
Connect proofs, generated code, and readable contracts to the same source revision.

Begin with an actual contract consumed by ac: [ADR metadata validation](<../../crates/ac-cli/src/docs/Document Contract.md>).
Compare existing tools and own only the missing capability; broader extraction candidates remain in the [research record](<../design/Initial Design Research.md#formal-methods>).
Use repository paths and Git history instead of duplicated identity and revision fields.
Keep decision metadata consumed by the checker, and render its readable rules on demand so changes do not require a second document edit.

## Alternatives

| Alternative | Reason not selected as the primary direction |
|---|---|
| Handwrite code and documents, then prove them | Leaves separate behavioral sources to keep aligned. |
| Start with Rust and extract Lean | Useful for supported boundaries, but does not alone provide specification-first development. |
| Build a general compiler first | Expands the project before a real contract demonstrates the need. |

## Consequences

Check that changed conditions reach every derived artifact and deliberately broken guards fail verification.
Distinguish proofs of stated properties, bounded model checking, generator preservation, and real adapter behavior.
Retain tests for uncovered storage, serialization, effects, restarts, UI, and performance boundaries.
Revisit the generator when required behavior or measured cost exceeds its supported subset.

## Later choice (2026-12-18)

The [issue review](https://github.com/spilist/agent-company/issues/885#issuecomment-7841023110) records the discussion and the later direction.

The original source-first choice remains, including the requirement to reduce total burden and the rejection of a general compiler first.
The later direction changes the conditional use of an intermediate language: make a readable one-way intermediate language (IL) the source of all claims people judge, including decision tables, transition tables, invariants, and the modeled events and failures.
Generate Lean definitions and theorem statements, TLA+ skeletons and invariants, and Rust from it; keep proof scripts outside the IL.
Begin with tables, transitions and invariants, then count rules they cannot express before choosing the scope of an expression language.
Show people examples and changed rows instead of expressions.

This is a target, not a description of the current implementation: the existing [Lean translator](<../design/Proofs Replace Tests.md>) generates Rust from Lean and compares samples, with the limits recorded there.
Until migration establishes correspondence, keep the existing definitions, checks and independent human intent review.
Extend verification toward fact computation and adapter event order, retaining tests for assumptions and external boundaries not covered by a connected proof.
The [verification prompt](<../Lean and TLA+ Verification Prompt.md>) records the defect checks and the [roadmap](../Roadmap.md) orders qualification.
