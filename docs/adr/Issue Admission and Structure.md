---
status: accepted
decided_on: "2026-12-05"
sources:
  - "[Admission clarification](<../design/Initial Design Discussion.md#clarifications>)"
  - "[Structural engineering influences](<../design/Initial Design Research.md#engineering-philosophy>)"
relations:
  - kind: refines
    target: "[State ownership](<State Ownership.md>)"
    scope: formal-issue-ownership
  - kind: depends_on
    target: "[Specification origin](<Specification Origin.md>)"
    scope: contract-derivation
---

GitHub owns formal issues and PRs; ac owns assignments, execution, conversations, and knowledge.
Shared admission rules and clear domain boundaries concentrate checks at the contracts they protect.

The [engineering comparison](<../design/Initial Design Research.md#engineering-philosophy>) connects Lauren Tan's structural guidance and the public Dune method's visible ownership to these boundaries.
The operator chose design-issue admission, rather than a per-commit alternatives gate, in the [clarifications](<../design/Initial Design Discussion.md#clarifications>).

## Choice

Register and update formal issues through ac CLI and one shared GitHub adapter.
A design issue needs its proposal, at least two other alternatives, and comparison evidence before registration.
Apply the same condition when adding the label or editing the issue; review judges the alternatives' substance.
Keep core principles in working context and use templates to elicit intent, evidence, and acceptance before review.
Derive checks and repair guidance from the shared rule; failures identify the problem, the required action, and relevant documentation.
Implementation commits refer to the existing decision while its assumptions remain valid.

Colocate behavior, specifications, and direct verification by domain.
Select checks through ownership and declared dependencies, including generated outputs; unknown impact broadens verification.
Repair ambiguous structure before accumulating selector exceptions.

Use authored source size as a design signal, not a uniform failure threshold; LLM-written code is still authored source.
Judge generated output by reproducibility and build/runtime cost.

Owned code uses names, structure, contracts, and necessary machine annotations instead of explanatory comments.
Preserve legal notices and upstream attribution, and reuse proven tools, SDKs, libraries, and operating-system facilities.

## Alternatives

| Alternative | Reason not selected |
|---|---|
| Length limits or alternatives in every commit | Encourages arbitrary splitting or repeated justification rather than design review. |
| Own the entire issue and PR platform | Adds infrastructure beyond ac's distinct responsibility. |
| Skill instructions alone | Leaves the actual admission boundary unenforced. |

## Consequences

Design credentials, supported write paths, and reconciliation before claiming CLI-only enforcement over external edits.
An administrator's GitHub change must not silently become an admitted ac decision.
The [local ADR checker](<../../crates/ac-cli/src/docs/Document Contract.md>) does not enforce external issue admission.
Revisit adapter choices when observed API cost, capability gaps, or maintenance burden warrants it.
