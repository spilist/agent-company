A [workspace](../../../web/Workspace.md) comment edit spanning a hidden interval must leave the foreground sample count unchanged.

## Observation

The first [browser test](../../../web/tests/company-stats.spec.ts) showed two samples after an interrupted input and a foreground input.
Moving the interruption from the target listener to the first animation callback yielded one.
The target listener can hide and restore the document before the delegated [composer handler](../../../web/src/Composer.svelte) starts measuring.
Invalidating queued callbacks covers the frame case but misses the earlier event timestamp.

## Guard

[Browser timings](../../../web/src/browserTimings.svelte.ts) checks native event time against the last hide and invalidates pending frame callbacks on hide or identity change.
The test exercises both interruption orders, then verifies one foreground sample at Company index even when the storage write fails.
A final visibility check alone would miss both orders.
Virtual previews start at the edit callback, so only subsequent intervals are observable there.
A hidden launch disqualifies the board opening, while sign-in and return navigation are separate exclusions.
These browser tests exercise scheduling and the displayed result without measuring physical paint.
Independent review covers input scope and lifecycle ordering.

## Expiry during a visit

Advancing the clock two days after loading a six-day-old board sample reproduced a stale row in the next comment batch.
Filtering only on account load, index open and edit of the same series missed that ordering.
The batch flush now checks both series before writing.
The disconnect test checks the stored rows before loading the other account, so a later read cannot conceal a stale write.
