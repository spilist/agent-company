The [worker pass](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) warning reports CLI idle and a missing report.
Background work can continue while the CLI waits.

[Local observations](../../../crates/ac-cli/src/workspace/worker/pass.rs) and [peer observations](../../../crates/ac-cli/src/workspace/worker/machines/peer.rs) supply the same idle fact.
[Worker.lean](../../../crates/ac-cli/src/journal/spec/Worker.lean) lines 157–160 keep taken work without a report under inspection.
The exit proof protects that work but cannot check the operator’s interpretation of “the agent rests”.
Reviewing the generated message against an idle CLI with background verification exposed that gap.

[Resume](../../../crates/ac-cli/src/workspace/worker/resume.rs) collects each worker’s reason into one error.
Previously [the clock](../../../crates/ac-cli/src/workspace/server/clock.rs) printed every failure without remembering the preceding result.
Two consecutive synthetic failures with the same text produced two lines on stderr.
Following the [landing hold](../../../crates/ac-cli/src/workspace/landing/supervisor.rs) precedent, each clock loop compares the entire displayed error independently.
A changed worker list therefore warrants a new line.
Any successful pass clears the comparison, even a pass that skipped a busy lock.
This says nothing about whether a worker recovered.

The smallest check for repeated warnings captures stderr across consecutive passes.
A local probe ran two clock loops with a fixed revision, zero interval, temporary home and system-only search path.
Each ran A, A, B, A, success without delay, A, C, success with a zero delay, C.
Each printed A, B, A, A, C, C in order across ten runs.
The probe exercises scheduling and printing with synthetic results and makes no claim about production incident counts.

## Integration check for peer retirement

In [run 49204664684](https://github.com/spilist/agent-company/actions/runs/49204664684), the Rust test failed at the first two-worker ledger assertion.
Both workers were registered, but the names appeared in reverse order.
[Reservations](../../../crates/ac-cli/src/workspace/worker/machines/host.rs) use whole seconds at line 302.
The [test ledger](../../../crates/ac-cli/src/workspace/command_test/peer_start.rs) orders ties by name at line 122.
The registration and release assertions both assumed reservation order.
The run did not capture the timestamps.

An isolated SQLite fixture used the ledger query with names z then a, a temporary home and only system directories on PATH.
The original registration assertion passed with consecutive seconds and failed with equal seconds.
The [peer retirement test](../../../crates/ac-cli/src/workspace/command_test/peer_retire.rs) now compares all name and state pairs in sorted order.
Both orders passed registration and release in the fixture, and swapping the finished and registered states failed in both orders.
Named tick entries still check the sequence of actions.
The other peer ledger checks use counts or predicates, and the primary key already enforces unique names.
No production timing change is needed.
