Step 7 of the [debug skill](../SKILL.md) walks the structural cause through the existing detection surface to find which gate did not fire and the smallest change that would have fired it.

Record each surface as `surface | what did not fire | smallest change to fire it`, with `file:line` evidence.
Name the prevention move it maps to in the debug record.

## Classify

- missing invariant: a single-line assertion change would have caught it.
- missing scope: a fixture or input class was not sampled.
- noisy observability: the signal existed but was buried in noise.
- human-only detection: the failure is judgment-bound and an automated gate would over-fire; say so honestly.

## The verifier that did fire

When the symptom is a verifier's verdict — a red gate, a failing check, a blocking review — treat the verifier as a candidate cause before the subject.
Check its logic (does it implement the rule it states), its scope over this subject (did the delta drag in a universe the rule was never meant to read), and whether it guards a consumer at all.
Classify as `scope-too-broad`, `verifier-defect` or `subject-defect`, and repair the subject only under `subject-defect`.
A crash inside a gate is a verifier defect, not a red subject; a right gate that guards nothing is a deletion candidate, not a reason to satisfy it.

A detection gap that cannot name the smallest change to fire it is usually over-reach.
The `n/a — trivial fix` escape exists only per the debug skill.
