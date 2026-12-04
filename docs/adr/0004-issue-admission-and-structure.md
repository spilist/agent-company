---
status: accepted
decided_on: "2026-12-05"
sources:
  - "[Design discussion](../../design/2026-12-04-proposal.md#decisions)"
---

GitHub owns formal issues and PRs; ac owns assignments, execution, conversations, and knowledge.
Shared admission rules and clear domain boundaries concentrate checks at the contracts they protect.

## Choice

Register and update formal issues through ac CLI and one shared GitHub adapter.
A design issue needs its proposal, at least two other alternatives, and comparison evidence before registration.
Apply the same condition when adding the label or editing the issue; review judges the alternatives' substance.
Derive checks, actionable “must” diagnostics, and skill guidance from the shared rule.
Implementation commits refer to the existing decision while its assumptions remain valid.

Colocate behavior, specifications, and direct verification by domain.
Select checks through ownership and declared dependencies, including generated outputs; unknown impact broadens verification.
Repair ambiguous structure before accumulating selector exceptions.

Use authored source size as a reason to reconsider design, without a uniform failure threshold.
Mechanically generated output has no quality length cap; reproducibility and build/runtime cost still matter.
Code maintained by hand remains authored source even when an LLM wrote it.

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
The [local ADR checker](../../crates/ac-cli/src/docs/contract.md) does not enforce external issue admission.
Revisit adapter choices when observed API cost, capability gaps, or maintenance burden warrants it.
