---
name: critique
description: Independently critique a consequential design, specification, implementation or shipment before it locks in, and resolve the findings against the intended consumer outcome.
---

Use independent judgment at meaningful risk boundaries, not every small edit.
The practice is two fresh perspectives and a disposition by the parent; it depends on no worker script or machine configuration.
The [adapter](../../critique-adapter.yaml) selects native agents with fresh contexts and inherited model settings.

## Select the judgment

Ask first, before reading the task's interpretation or the author's rationale, “From the original words, what wrong result could still pass, and what existing implementation should serve instead of a rebuild?”
Compare your answer with the plan and the current request, including later corrections.
At design, block a proposal that permits that result or skips reuse without a demonstrated gap.
At shipment, lead the verdict with what ruled it out and where reuse or the gap is visible.
Block a contradiction or needless duplicate and defer if the necessary observation is missing.
Identify the pending choice, consumer outcome, concrete revision or digest, evidence, exclusions and minimum observation.
Preserve retrievable reviewed bytes: use a reachable commit or retain an immutable input snapshot whose digest is verified; a hash alone is not a retrievable subject.
Challenge framing and alternatives at design, the specification before implementation, and integration and recovery at shipment.
At design, derive the proof obligation from the outcome. Challenge omitted rules, avoidable Handwritten rows and dismissed smaller designs.
Even for test-only changes, trace the theorem or bounded property to the executed code. Which checks does that justify deleting?
At shipment, challenge gaps in that trace, covered tests left behind and new or retained handwritten checks without a unique boundary fault.
Require the smallest real witness for each gap and the same fault caught before and after deletion.
Choose perspectives that can provide different evidence, such as intent and first-use behavior versus state ownership and failure ordering.
Do not use diff size, labels or a universal phase checklist as a substitute for choosing the consequential boundary.

## Evidence-led mode

When the input contains an observed failure, a false-green finding, a repeated symptom or a report, do not debate the repair before the report is verified.
Use [adversarial-evidence-review](references/adversarial-evidence-review.md):
preserve each claim's expected behavior and smallest disconfirming stimulus, then type it `reproduced`, `disconfirmed`, `unproven` or `not-applicable`.
A claim that can be run is run, not read; what cannot be run is not a pass. Only `reproduced` or `disconfirmed` with an observed final-consumer output is evidence; anything else is `unproven`, a non-claim that cannot support approval.
Stimuli run in a claimed slot with a temporary `HOME` and sandboxed `PATH` (see the reference), by the parent, never by the read-only reviewer; hand reproduced and repeated findings to `debug`.

## Obtain fresh evidence

When ac's non-interactive reviewer path is available (`ac worker reviewer`, see the member skill), launch both bounded read-only reviews through it rather than a CLI's native subagent, giving each separate fresh read-only context the pending artifact and relevant source material; keep its recorded result or failure comment and never substitute self-review.
Tell each reviewer to spend at most half its budget reading, name unread scope, question the verifier, and propose the smallest change that closes a finding.
Do not provide the other reviewer's conclusions or ask either to agree with a preferred answer.
One reviewer is an explicit exception only when a second perspective cannot supply independent evidence; explain it in the record.
When native delegation is unavailable, retain that observation as unavailable and continue independent preparation; do not replace independent review with self-review or approve the affected boundary.

Each delivered result identifies its context, lens, exact subject (for code, the full commit read), the originals it compared against by message or revision ID with whether the commander's words are known, verdict (`pass`, `block`, or `defer`), completeness, unread scope and findings with source evidence.
Retain failed, interrupted and incomplete attempts; they are evidence, not approval.
Record `Fresh-Eye Satisfaction: parent-delegated` only after the independent result reached the parent and was read.
That describes delivery; record the verdict separately.

## Decide and close

The parent integrates both results and assigns every finding one disposition with a reason and evidence:

- **Act Before Ship:** the stated outcome fails or this change introduces the defect; repair it before the affected boundary.
- **Bundle Anyway:** a real, inexpensive improvement in the touched surface.
- **Over-Worry:** unsupported, hypothetical or aesthetic relative to the maintenance cost; record recurring rejected concerns in the design.
- **Valid but Defer:** real but outside the stated outcome; name impact, owner or tracked next step, and the condition for revisiting it.

Preserve the original verdict when a repair or disposition resolves a concern.
Write change-affecting findings into the owning contract, not only chat or a second backlog.
A materially changed risk may warrant one bounded follow-up review of the repair; repeat reviews only for new evidence or an uncovered risk.
Before relying on a review, verify that the implementation or proposal still matches its reviewed subject and that required validation is for that revision.
Review evidence does not grant authority or establish consumer acceptance.
