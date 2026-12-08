---
name: Design
about: Compare a proposal with alternatives against a concrete outcome.
labels: design
---

Describe the problem, affected consumer, and constraints that make this decision necessary.

## Existing practice

Say how the legacy runtime or an existing tool already handles this problem and what is taken from it.
When none was found, say so and where you looked.

## Comparison

Compare the proposal with at least 2 other alternatives using relevant evidence and costs; consider reuse or a manual approach where useful.

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Proposal | | |
| Alternative 1 | | |
| Alternative 2 | | |

## Smaller alternative

Name the smaller approach that was tried or considered and why it was dropped.

## Rule placement

Give one row per decision, transition or selection this design introduces or changes.
Decisions live in Lean and concurrency in TLA+; a Handwritten row says why a model cannot hold the rule and which test remains.
When there is none, replace the table with the line `This design introduces or changes no decision, transition or selection.`

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| | Lean, TLA+ or Handwritten | | |

## Recommendation

Explain the choice and the assumption most likely to change it; link the original request and relevant decisions.

## Acceptance

Describe the smallest observation or experiment that can validate the choice for its consumer.
