The [local runner](../../../tools/xtask/main.rs) used to wait for all model checks before starting the hook tests, context build, Clippy and web checks.
One Linux run spent 38 seconds on models followed by 49 seconds on those checks. The Rust and browser suites were already concurrent.

## Ordering and failure

The [model workers](../../../tools/xtask/formal.rs) read checked-in inputs. Each JVM owns its temporary files and state directory.
Running them alongside Lean delayed rejection of stale generated output until the last JVM exited.
Adding a newline to a generated model gave a freshness failure in 0.29 seconds, but the run took 59 seconds.
Starting the models after freshness cut that failure path to 24 seconds on the same checkout, with no JVM started.

The existing ten-CPU threshold and explicit thread override now also govern the overlap between models and later preparation.
Both sides join before the Rust and browser suites. A wrong expected invariant in the no-readback case failed after the build checks passed.
A Clippy violation alone also failed the run, while all 24 models and 63 expected violations completed.
Neither failure reached the suites or recorded a successful duration. Wall time depends on available CPU and build caches.

## An inherited output path

The [installation timing fixture](../../../crates/ac-cli/src/workspace/command_test/performance.rs) waits for the upgrade process to open its journal by inspecting file descriptors.
With a test log under a protected directory, the [isolation audit](../../../tools/isolated.rs) refused the log path returned by `readlink` on descriptor 1, even though the test passed.
Moving only the log to scratch passed. The fixture now discards unused child stdout and still collects stderr and exit status.
The original log destination then passed the same isolated installation test. The audit remains unchanged.

## Stable rejection snapshots

The full run and the third isolated replay of the [source-link test](../../../crates/ac-cli/src/workspace/command_test/promise_tests.rs) failed at `command_test.rs:367`.
The only new comment between the rejection snapshots was the controller's overdue reminder.
Checking the [author's last comment](<Promise Delivery.md#proof-boundary>) protected the earlier read but left the later comparison exposed.

The [scheduler](../../../crates/ac-cli/src/workspace/schedule/mod.rs) posts the notice and sets `notified_at` in one transaction for this unbound promise.
The test now waits for that marker before comparing the journal entries, tasks, missions, comments and threads around each rejection.
The overdue bound promise in the rebinding test already records the marker during a write.
Twelve isolated replays passed, and the separate [schedule test](../../../crates/ac-cli/src/workspace/command_test/schedule.rs) still checked actual delivery to a test pane.

## Local test threads

Once ten CPUs were available, the [runner](../../../tools/xtask/main.rs) overlapped tests but still gave the Rust harness six threads on larger machines.
The browser workers then finished long before the Rust suite.
Raising the global thread setting also disabled both overlaps, so it could not remove that wait.

To compare widths, build the same revision and run its two local suite calls together with an unchanged four-worker Playwright command.
Vary only the child Rust thread setting. Compare the time to the later finish, including failures.
In an isolated Linux checkout with sixteen logical CPUs available, the pair took 394 seconds with six Rust threads, 320 with eight and 273 with twelve.
At twelve threads Rust took 252 seconds and Playwright took 273. The browser suite therefore set the elapsed time in that run.
With twelve logical CPUs, running in reverse order gave 322 seconds at eight threads and 396 at six.
All five runs passed the 390 workspace command tests and 256 browser tests.
These are single observations on a shared host. They exclude preparation and the native observers.

The [Lean rule](../../../crates/ac-cli/src/docs/spec/Contract.lean) proves when overlap is enabled and that the Rust allocation uses the remaining capacity up to its cap.
Keeping six threads on every eligible host, allowing thirteen, or ignoring an explicit setting each broke the proof.
The existing translation comparison covers the generated functions. It cannot observe OS affinity, harness concurrency or child exit status.

A temporary fixture replaced unrelated phases with markers and held the first wave of sixteen isolated Rust tests at a barrier.
With CPU affinity set to ten, twelve and sixteen, six, eight and twelve tests respectively entered before release alongside four Playwright workers.
Nine CPUs, an injected CPU query error and an explicit setting of three kept the suites serial. The explicit run had three Rust tests in the first wave.
A failing Rust test and a failing browser test in separate runs each let the other suite finish and stopped before the daemon and successful timing markers.
The restored fixture reached both markers. The hosted command, targeted runs and native observers keep their previous settings.

## Where the time goes

Three passing gates on 2026-12-22 took 812, 930 and 879 seconds without lane waits, each in an eleven-CPU lane.

| Work | Seconds | Cause |
| --- | --- | --- |
| Rust tests | 654 to 739 | The workspace command binary is about 600 of them |
| Playwright, beside them | 281 to 334 | 328 tests on four workers |
| Models | 44 to 70 | About 340 CPU seconds for unchanged specifications |
| Documentation and structure | 31 to 45 | Ran before anything else could start |
| Reading the installed browser for the reuse marker | 38 to 43 | SHA-256 without optimization, once before the run and twice after |
| Native daemon and observers | 30 to 35 | Ran after both suites |

Replaying three hosted logs gives the process tests about 4,200 thread seconds.
The 22 longest of about 600 tests hold a third of it, and most of those follow a landing queue.
Each of its steps waits for the server's [two-second pass](../../../crates/ac-cli/src/workspace/server/clock.rs#landing) and starts several Git processes: one such test started 1,119 processes and threads and made 95,000 traced calls.
Over 40 tests spread across the suite, half the elapsed time was CPU time, and tracing was 41 percent of that CPU time.

## One launcher for each check

Each launcher sends every file and connection call through one strace process, so all tests inside it wait on a single tracer.
[Local verification](../../../tools/xtask/rust_parts.rs#checks) therefore starts each process test in its own launcher, and each [spec file](../../../tools/xtask/web.rs#spec_checks) in its own launcher with two browser workers.
Unit tests take milliseconds, so [eight launchers](../../../tools/test-output.rs) share each unit test binary.
The [checks that took longest last time](../../../tools/xtask/suites.rs#run) start first, and a check without a known time comes before them.
The times are kept beside the lane locks for every checkout on the machine: in a run without them, two long tests started last and held the lane for its final two minutes.
Every check runs even after another failed. A failed one prints its whole output.
A successful exit is not enough. Each spec file must [report a test under its own path](../../../tools/xtask/suites.rs#reported), and the names all parts of a Rust binary report must cover its full list.
The run fails and names whatever is missing. A spec file named `theme+.spec.ts` once matched `theme.spec.ts` as a pattern, so its own test never ran and both checks passed.
The hosted jobs keep their parts.

Local test builds also [optimize the few libraries](../../../tools/test-profile.toml) that take the most time in process tests, which cut the CPU time of the 40 tests by 18 percent.
It costs about 180 CPU seconds once for each checkout, so the hosted jobs, which compile every library again, do not use it.

The same 328 workspace command tests ran in one eleven-CPU lane, without browser tests beside them, on 2026-12-22 with every change on this page applied only to the last two rows.

| Arrangement | Seconds | Load average, start to end |
| --- | ---: | --- |
| Two launchers with seven threads | 651 | 45 to 61 |
| One launcher for each test, fourteen at once, without known times | 359 | 92 to 45 |
| The same with known times | 187 | 32 to 72 |

One of the two launchers finished after 488 seconds, so an even split would have taken about 560.
These are single runs. The last two rows used the smaller fixture folder that was [later withdrawn](#fixtures-keep-this-checkout).

## Landing passes in tests

The landing queue tests ask their server for a pass every half second through `AC_LANDING_PASS_MILLIS`.
The setting can only shorten the interval, and an installed service keeps two seconds.
A test that proves something did not happen counts passes or polls, so a shorter interval leaves it the same evidence.
Run beside each other in one lane, the four longest tests took 831 seconds together with the normal pass and 532 with the short one, and the longest fell from 234 to 159.
Nine shorter tests fell from 208 to 179 seconds with the same CPU time.

## Shares of a lane

The proven rule counts one busy worker for each CPU.
A process test waits for half its time, so it takes half a worker's place, and an eleven-CPU lane runs fourteen of them beside four browser workers.
Hosted jobs run four test threads for each CPU.
Browser tests missed their 10 and 30 second limits when ten browser workers ran at once on a busy machine.
They keep to the proven four while any other test waits, and [take up to eight](../../../tools/xtask/suites.rs#Queue::next) once only they are left.

## Fixtures keep this checkout

Giving fixtures a folder with only this checkout's areas saved 5 percent of the time of 20 process tests.
It also emptied the Files screen that the capture rules inspect, so a file row 24 pixels high passed them.
Fixtures therefore map `ac` to this checkout, and tests see what the company sees.

## Kept model results

A model gives the same answer for the same inputs, and all of them can be [declared](../../../tools/xtask/formal.rs#Checker::inputs).
They are every file in its specification folder, any module or configuration at the root of the checkout, the checker command with its bounds and options, the TLC archive, the Java program, version and option variables, and this runner.
Local verification reuses a pass under a day old while those are [unchanged](../../../tools/xtask/passed.rs#Book). For all 89 models that takes about a second instead of 80.

- A rerun, forced or not, drops the kept pass before it starts.
- A failure replaces the kept pass. The same inputs are never kept again, even after another version passed in between.
- Inputs that change during the run leave nothing kept.
- A lock covers each read and write of a record.
- A tree on which a model failed and then passed gets no whole-tree marker.
- A run removes its own tree and scope's marker before it starts and writes one only when it passes. A failed or killed run leaves none.
- A failed verification, documentation run, `cargo xtask suites` or `cargo xtask rust-test` also removes any marker its tree has by then, so a run that overlapped it and passed is not reused. Other commands do not.
- The marker of a full verification counts only while every model's pass still stands, even if that run reused none. A later failure, a missing or damaged record and a pass over a day old all make verification run again.
- A damaged record counts as no pass, the output names its model, and the next pass replaces it. The failures it held are forgotten.
- The marker of a documentation-only pass does not depend on the models.
- The last line and the marker say how many models ran and how many were reused. A run that reused any records no verification time.
- `AC_VERIFY_NO_REUSE=1` runs them all. `cargo xtask model-check` always does.

Hosted jobs call `model-check`, and a run with `CI` or `GITHUB_ACTIONS` set neither reads nor keeps a pass. A model that starts in such a run still drops its kept pass.

Rust and browser tests always run.
A prototype traced the files each test read and kept its pass while they were unchanged. It missed a file opened folder by folder, which gave a false pass.
Almost every Rust change also builds a new `ac`, which every process and browser test reads, so there was little to reuse.
