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
