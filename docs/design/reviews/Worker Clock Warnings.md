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
