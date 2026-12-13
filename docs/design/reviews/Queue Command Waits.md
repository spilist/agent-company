Within the [Rust verification job](<../CI Speed.md>), the [automatic queue test](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) spent most of two minutes waiting for observable state changes.
One source of delay was the fixed wait after launching each short Git or GitHub command.

## Diagnosis

Verify run 49127179230 reported the test still running after 60 seconds.
Given the same reports and approval holds, the controller should observe each completed command promptly while retaining its normal retry schedule.
At aac9b034, the test's wait loop (serial_queue.rs:10) observed the controller, which called [publication](../../../crates/ac-cli/src/workspace/landing/github_publish.rs) at github_publish.rs:32 through the [bounded child runner](../../../crates/ac-cli/src/workspace/landing/bounded.rs).
The runner checked the pipe and child once and then slept for 20 ms at bounded.rs:111 even if the command finished immediately afterward.
Counting those sleeps through the first handoff found 271 in one diagnostic run.
That is 5.42 seconds of scheduled sleep, some of which overlaps useful child work.

The competing explanation was controller backoff alone.
Timing the existing wait helper with a monotonic clock and changing only the child wait isolated the effect below.
The queue still polls twice during the late question and still exercises the failed builds, failed drivers, changed Verify result, restart and installation.
The [controller clock](../../../crates/ac-cli/src/workspace/server/clock.rs) and [serial retry](../../../crates/ac-cli/src/workspace/landing/supervisor.rs) remain intentional boundaries.

## Evidence

Warm Linux runs used `cargo xtask rust-test --test workspace-command` with the filter `automatic_queue_reviews_only` for independent repeats and no filter for the six-thread group.
Both versions had the same temporary timing around the 30 waits, removed after measurement.
Wall time below is the Rust harness duration in seconds, and CPU is the sum of user and system seconds for the command and its children.

| Run | Before wall | After wall | Before CPU | After CPU |
| --- | ---: | ---: | ---: | ---: |
| First | 126.93 | 121.39 | 4.30 | 4.29 |
| Second | 126.10 | 123.47 | 4.04 | 4.39 |
| Workspace command | 294.26 | 290.24 | 38.88 | 36.14 |

Both groups passed 320 tests with the same three daemon cases assigned to native observers.
The queue's waits summed to 122.63 and 119.50 seconds in those groups.
The independent runs saved about four seconds on average with slightly higher CPU use.
One paired group observation cannot establish a repeatable CI improvement.
The remaining delay includes about 12 seconds for two real polls and 14 seconds for the last installation in the changed independent runs.

## Failure boundaries

Pipe readiness means data may be available.
Only a successful child status and bounded final drain can produce success.
On Linux a process descriptor also signals exit when a descendant still holds stdout open.
A closed pipe leaves only that exit signal to await.
Unsupported systems retain the original wait.
The [process cases](../../../crates/ac-cli/src/workspace/landing/tests.rs) check both event orders, the output limit and timeout cleanup.
These are operating system observations outside the queue proofs.

The 60-second warning hid the distribution of waits.
Temporary phase timings at serial_queue.rs:10 distinguish late work from repeated idle time without a machine-dependent speed gate.
The shared runner covers nested GitHub calls, publication, screen capture and the browser driver.
The test observer interval and server clock serve separate retry contracts and were left intact.
