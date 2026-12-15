An isolated [workspace controller](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) reproduced a watcher exit under SQLite contention and redundant schedule reads on an unchanged response.
Independent design review identified two gaps in the checks, since eventual publication can hide a missed round and a 304 can hide projection work.

## Watch recovery

A second writer held an immediate transaction past the existing busy timeout.
The [server](../../../crates/ac-cli/src/workspace/server.rs) at line 409 classified every error except an uncertain receipt as a conflict.
The [client](../../../crates/ac-cli/src/workspace/client.rs) at line 174 treated that as rejection, so the continuous [watcher](../../../crates/ac-cli/src/workspace/watch.rs) at line 252 exited with “Workspace request rejected: database is locked”.
The missing invariant was that transient storage contention must reach the reporter as unavailable.

The controller now returns 503 for SQLite busy and locked errors through the same path as uncertain receipts.
The probe observed uncertainty, released the lock and saw a fresh reading.
A second probe started with a successful reading, changed it to attention under contention, then held that input steady.
The same process published attention on the first check after release, measured by counting check executions.
A refused observation from an actor lacking authority still terminated continuous reporting.
One-shot reports still surface failures, and pending occurrence posts retain their own replay keys.
The probe exercised writer contention and did not separately force a shared-cache lock.

## Conditional reads

The [state handler](../../../crates/ac-cli/src/workspace/server/state.rs) at line 42 asks for a tag before checking for a match.
The [tag](../../../crates/ac-cli/src/workspace/store.rs) at line 408 previously projected schedules even though their stored values already contribute to the [journal revision](../../../crates/ac-cli/src/storage.rs).
A temporary marker in the schedule projection fired on a matching request before the change and stayed absent afterward.
The initial full response exercised that marker in both runs.

Changing only the visible schedule result returned 200 with a new tag and the new result.
Changing only a completed run result also changed the tag.
Both unchanged repeats returned 304.
Time-dependent inputs and the fallback for an unavailable revision remain separate.
This check measures skipped work in the normal journal mode and makes no latency claim.
