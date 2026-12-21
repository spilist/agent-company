Clearing Skip enabled a disabled replacement profile with the same account because the [mirror](../../../crates/ac-cli/src/workspace/worker/seat_skip.rs#mirror) treated a unique current account match as evidence of past consent.

## Reproduction and diagnosis

With the ambient Codex profile set to `work`, skip an enabled bare entry, replace it with disabled explicit `alt` on the same account and clear Skip.
The file contained `enabled=true` before the repair even though the account replacement test passed.
The old bare writer omitted the ambient profile and the reader fell back to that account key for a unique match.
The previous explicit-to-explicit fixture never exercised this fallback.
A retry while skipped could even copy the value to an explicit key, so the recovery review ruled out migrating either old format.

## Evidence and limits

The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) defines the identity required at restoration.
The profile replacement test reads the rewritten file and now observes false on replacement in both directions and true for unchanged workers.
The old-key test checks both committed and pending maps including a null profile and a previously copied explicit value.
The pending setting test changes only the ambient binding and observes restoration only on a match.
These tests exercise persistence around the generated enablement decision, including retries, without starting a worker.
The mirror cannot distinguish an independent edit that leaves the same identity and the same disabled bit in place during Skip.
