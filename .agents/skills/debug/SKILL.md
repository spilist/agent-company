---
name: debug
description: Diagnose a bug, flake, recurrence or false-green report to its structural cause before fixing it, and preserve what was learned.
---

Use when the work is finding a cause: an intermittent or recurring failure, an observed false-green verdict, or "why was this possible".
`debug` is diagnosis before repair; without a durable record an investigation only solves the current incident.
A reported review finding reaches `debug` through the [adversarial-evidence-review](../critique/references/adversarial-evidence-review.md) dispositions first.
Do not jump to a fix before a falsifiable hypothesis exists.

## Workflow

1. Define the problem.
   One line; the capability that failed when it matters; the exact symptom, error text or failing behavior verbatim.
2. Define correct behavior.
   What should happen in given/when/then form, and the capability it restores.
   Separate observed facts from assumptions.
   Search the exact error text first.
   For async or scheduled work, separate pre-worker acknowledgement, worker execution and post-worker side effects.
3. Disconfirmer first.
   Before any absence, attribution, liveness or frequency claim, run the cheapest falsifier; until then it is a candidate.
   See [disconfirmer-first](references/disconfirmer-first.md).
4. Build the smallest honest reproduction.
   Isolate the smallest input, path or environment that still fails.
   If local reproduction fails, gather stronger observation instead of pretending the problem disappeared.
5. Enumerate causes proportionate to the evidence.
   Record at least one evidence-backed cause before verifying it.
   When causes compete, run a check that distinguishes them and record its result; if the check cannot distinguish them, keep the diagnosis unresolved.
   Include environment, dependency, state and control flow; when the symptom is a verdict, include the verifier.
   Walk symptom to structural cause in about three to seven whys with `file:line` evidence.
   A bottom counts only if it names a missing invariant, contract, gate or observability surface.
   "Human error", "race condition" and "edge case" keep the chain going.
6. Test a falsifiable hypothesis.
   State what should change if it is true; make the smallest change or observation that can verify or falsify it.
7. Resolve and preserve the learning.
   Record the root cause with confirming evidence.
   Name one invariant: when the producer emits the signal, the final consumer must act on it before success is claimed.
   Record producer proof and final-consumer proof separately, plus non-claims.
   Before acting on an operator-named target (instance, service, branch, store path, PATH binary), probe what the name resolves to live and record it.
   Walk the detection surface per [detection-gap](references/detection-gap.md) and name the smallest change that would have fired it.
   Scan siblings on four axes: same layer, abstraction up, specialization down, mental-model siblings.
   Start from the mental model, not keywords.
   One symptom is not a pattern until a second boundary shows the same interface shape; otherwise mark it `unproven`.
   The four sibling decisions are: same bug fix now, same class diagnostic-only, intentional boundary, valid follow-up outside the slice.
   The last one needs a `follow-up:` owner, or closeout is blocked.
   A single-file typo or rename may record `n/a — trivial fix` in the detection-gap and sibling sections; nothing else may.
8. Record and hand off.
   Write the record to `docs/design/reviews/` as plain Markdown; it holds analysis and short observations only.
   Raw bytes (full logs, captures, listings) go to the workspace store's `evidence` folder (`$STORE/evidence`, outside the repo) and are cited by name and SHA-256.
   Before closing task-completing repair work, decide whether a critique is worth running for the repair risk, and record it.

A defect gets the full climb on its first occurrence.
Friction (slow or awkward, no wrong result) is repaired structurally at the pattern on its second occurrence.
When evidence cannot locate the cause, repair the observation path first.

## Guardrails

No fix before a falsifiable hypothesis.
No plausible explanation closes a diagnosis while a cheap falsifier is unrun.
A keyword match is not a sibling.
Producer proof is not end-to-end workflow proof.
