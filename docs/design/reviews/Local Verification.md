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

## Two Rust launchers

Each launcher sends every file and connection call of its processes through one strace process, so all its test threads wait on a single tracer.
In one launcher with eight threads, that tracer used about half a CPU for as long as the tests ran.
The [runner](../../../tools/xtask/rust_parts.rs#local) divides the Rust threads between two launchers and gives each a matching share of every test binary. The thread budget is unchanged.

Over the same 150 workspace command tests with eight threads, run in the order one, two, two, one, a single launcher took 389 and 355 seconds and two launchers took 260 and 304.
The first of these started under the highest load. The later pair, 304 and 355 seconds, ran under similar load.

Each row below ran the complete suites with seven Rust threads and four browser workers on the shared host, without a reserved lane.

| Arrangement | Rust tests (s) | Playwright (s) | Load average, start to end |
| --- | ---: | ---: | --- |
| One launcher | 860 | 344 | 49 to 23 |
| Two launchers | 742 | 298 | 23 to 44 |
| Two launchers, earlier run | 897 | 484 | up to 77 |
| Two, then a third for two ninths of the tests after Playwright | 746 | 391 | 37 to 26 |

These are single runs, and machine load changes them as much as the arrangement does.
Playwright leaves four workers unused for several minutes. The third launcher used them but showed no gain over two, so it was not kept.
