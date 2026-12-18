---
name: Design
about: Compare a proposal with alternatives against a concrete outcome.
labels: design
---

State the required consumer outcome, constraints and proof obligation. Even for test-only changes, trace the rule to execution through generation or checked correspondence.

## Existing practice

Start with the existing implementation, what you can reuse and what that lets you delete.
If reuse fails, show the gap or where you looked and found nothing.

## Comparison

Compare the proposal with at least 2 other alternatives on evidence and cost, evaluating reuse first.

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Proposal | | |
| Alternative 1 | | |
| Alternative 2 | | |

## Smaller alternative

Name the smaller approach that was tried or considered and why it was dropped.

## Rule placement

Give one row per new or changed decision, transition or selection.
Name the Lean theorem for a decision or the TLA+ property and bounds for concurrency. For Handwritten, explain the model gap and name the test.
When there is none, replace the table with the line `This design introduces or changes no decision, transition or selection.`

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| | Lean, TLA+ or Handwritten | | |

## Recommendation

Explain the choice and the assumption most likely to change it. Link the original request and relevant decisions.

## Acceptance

Which violation of the original request could still pass? Remove covered checks and show what catches the same fault before and after.
For each retained or new handwritten test, show the smallest real execution that exposes a fault the others miss.
