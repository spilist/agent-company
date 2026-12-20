A stopped test can keep a verification lane busy even when the tracer has already printed a diagnostic.
The [launcher](../../../tools/isolated.rs) needs a deadline independent of trace events.

## Diagnosis

At revision `7e8aa4ec`, the audit in `tools/isolated.rs` at line 396 notified the launcher only on a traced leader exit.
At line 442 the launcher waited for that notification or trace closure before starting its cleanup timer.
Even after trace closure, line 451 waited indefinitely for Bubblewrap.
Meanwhile the [verification runner](../../../tools/xtask/verify.rs#run) held its reservation until the phase returned.
A diagnostic on standard error does not change either wait.

A shell printing a simulated PTRACE_LISTEN error and stopping itself inside the real namespace still held the launcher after four seconds, past the existing three-second grace period.
This isolates the missing deadline without establishing why the original ptrace operation failed.
The [existing leftover check](../../../tools/isolated/tests.rs#leftover_cannot_hold_the_output_pipe_open) had a leader that exited first, so it could only detect a failure of the shorter grace period.

## Boundary checks

The [supervisor](../../../tools/isolated.rs#supervise) bounds both waits and fails even if the trace closes without the sandbox exiting.
With a one-second limit in a disposable build, the same stopped shell produced a nonzero timeout and its inherited error stream reached EOF.
The runner's lock probe on a private inherited lock changed from busy to acquired while a concurrent isolated command finished normally.
A simulated permission error on kill reached the caller without an unbounded wait.
The lock alone cannot prove cleanup because the launcher closes the lease descriptor before executing Bubblewrap.

The [stopped leader](../../../tools/isolated/tests.rs#stopped_leader_releases_the_sandbox_and_its_output) and [early EOF](../../../tools/isolated/tests.rs#trace_eof_cannot_hide_a_live_sandbox) regressions exercise opposite pipe states.
Local Rust, browser, native and hook tests share the launcher.
Direct hosted execution and cancellation of the entire runner have separate owners and remain unchanged.
