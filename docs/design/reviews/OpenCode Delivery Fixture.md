The Linux [Overlord](<Native Worker Observations.md>) [delivery test](../../../vendor/overlord/src/daemon/tests.rs#opencode_delivery_distinguishes_a_real_non_standalone_process_from_unknown) sometimes observed `unknown` where it expected `none`.
A live child can still have an empty command line when its parent returns from spawning it.

## Diagnosis

The original test passed 2,432 isolated invocations locally.
Moving session construction ahead of spawning the child shortened the interval before observation and reproduced the failure in both repeated trials.
In a separate Rust probe, 7 of 512 immediate reads of the sleep process's command line returned zero bytes.
In all seven cases the child was still running and the same process showed its expected arguments a millisecond later.
This distinguishes premature observation from early exit or persistent access denial.
The experiment cannot identify the exact kernel state during an earlier CI failure.

Linux [argv](../../../vendor/overlord/src/procs/linux.rs#argv) at line 176 treats empty input as unavailable.
Then [prompt_server](../../../vendor/overlord/src/file_state/opencode.rs#prompt_server) at line 72 returns unknown and [delivery_mode](../../../vendor/overlord/src/daemon/scan.rs#delivery_mode) at line 281 preserves it.
The missing invariant was in fixture setup at daemon/tests.rs line 285.
The assertion detected the wrong result but could not distinguish a premature read from a classification defect.

## Prevention and scope

The parent sends one byte to `/bin/cat` through a private pipe and keeps its input open.
The parent reads the echoed byte before serializing one session for the live PID.
Waiting on the child closes its input and reaps it, including during unwinding.
A forced panic under a catch boundary left no child process entry in 16 trials.
Replacing the impossible PID with a readable one failed the unknown assertion.

The [large argument test](../../../vendor/overlord/src/procs.rs#tests::argv_survives_arguments_larger_than_the_usual_buffer) at line 209 independently handles startup by polling for its argument shape.
That diagnostic precedent would obscure the one observation needed here.
At the session layer, typed delivery and the default shell case bypass the OpenCode probe.
The unreadable PID intentionally exercises the unknown branch.
The readiness guarantee belongs to the controlled test child and makes no guarantee about arbitrary processes observed by the daemon.
