A `state-build: regression` can start work even when the next installation recovers.
The [installation series](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) needs to retain enough evidence from the slow read itself to locate the extra time.
An earlier total alone cannot explain its cause.

## What the clock covers

1. The board compares consecutive measurements.
2. The [installer](../../../crates/ac-cli/src/workspace/upgrade.rs) waits for services and then measures five full local snapshots.
   A concurrent network error or the CPU total of the entire build and installation does not identify time spent inside this read.
3. The [recorder](../../../crates/ac-cli/src/workspace/perf.rs) looks up build timings and locks the series before setting `at`.
   Subtracting `ms` from that second-resolution append timestamp can select the wrong interval.
4. The old read supplied only elapsed time.
   Both work on a sibling hardware thread and a deliberately held journal lock increased the same elapsed measurement in controlled runs.
   Repeating the read after the fact cannot distinguish them for the original sample.

Given a successful read, the [timer](../../../crates/ac-cli/src/workspace/perf/timing.rs) starts before opening the database and stops when the view returns.
The [snapshot](../../../crates/ac-cli/src/workspace/store/snapshot.rs) marks the end of each interval on the same thread.
Ordinary reads supply an empty callback.
The timer never serializes the view or includes the cost of dropping it.

| Interval | Work ending at this boundary |
| --- | --- |
| `open` | Database open, transaction and schema checks |
| `inputs` | Shared conditions, occurrences, installed performance, devices and repository registrations |
| `journal` | Journal projection |
| `conversations` | Sessions, threads and comments |
| `wiki` | Wiki projection |
| `board` | Frames, interpretations, questions and goals, with the observed conditions and performance |
| `history` | Reply and source history |
| `delivery` | Delivery projection including unread selections |
| `finish` | Thread status, remaining board assembly and return of the view |

Compare the same phase across samples with similar input counts.
For example, if `build.wall_us.open` grows while `build.thread_cpu_us.open` stays flat, inspect the whole-read `build.run_queue_us` delta and look for blocking during database setup.
In controlled runs, sharing one logical CPU increased reported scheduling delay, while holding the journal increased elapsed time in `open` with little CPU use there.
If both clocks grow together, check work volume, query cost and CPU sharing.
These signals narrow an investigation without identifying a lock owner or proving a specific source of contention.
The clocks are read separately and each interval discards fractional microseconds.
The wall-clock start and Linux scheduling counters bracket the monotonic measurement only approximately.
Hiding the scheduler file left a usable sample with a null counter.

## Detection and boundaries

The invariant is that diagnostics follow the sample across the atomic series rewrite and stay out of public history, ETags and the decision to open work.
The existing [model](../../../crates/ac-cli/src/workspace/duty/spec/Perf.lean) reaches the recorder through the [generated rules](../../../crates/ac-cli/src/workspace/duty/generated.rs) for retention.
It cannot establish clock placement, JSON compatibility or visibility.
The [installation check](../../../crates/ac-cli/src/workspace/command_test/performance.rs) reads the produced sample and observes the board for the same revision.

| Surface | Missed fault | Smallest discriminating check |
| --- | --- | --- |
| Elapsed milliseconds alone | Ending `open` before opening SQLite still passed the old delay threshold | Require the held interval in excess of thread CPU in `open` |
| Numeric CPU fields | Replacing every CPU interval with zero still passed the lock check | Require a positive total on the Linux fixture, allowing short phases to round to zero |
| Sum of available intervals | Omitting `delivery` moved its cost into `finish` and preserved the sum | Sum the named intervals and compare to elapsed time within rounding error |
| Series write | A rewrite could drop evidence or a board could expose it | Check absence on the board |
| Optional fields | An unrecognized build shape could invalidate a good sample | Extend the [malformed optional field case](../../../crates/ac-cli/src/workspace/perf/tests.rs) |

The board check originally compared exact JSON duration numbers across a floating-point round trip.
Different final decimal digits tripped that check even though the installation matched.
The fixture assigns distinct revisions, so the check uses the revision for identity.
Removing the privacy filter still fails it.

Status and tag reads use the same observation in [the state reader](../../../crates/ac-cli/src/workspace/store/snapshot.rs).
The series reader keeps the diagnostic object as raw JSON across rewrites to avoid rebuilding every phase map.
It also parses optional CI and local timings directly from their JSON slices.
For 500 synthetic rows, 32 alternating batches of 30 release status reads per arm gave median batch means of 0.43 ms without diagnostics and 1.04 ms with them.
The fixture grew from 101172 to 299172 bytes and projected identical public JSON.
This measures status alone on one host.

The adjacent local verification and CI timings describe different jobs and retain their existing clocks.
At the installer level, service startup and origin validation stay outside the snapshot.
Inside the read, the timer reuses the original per-recipient delivery queries in the same transaction.

## Confirmation before opening work

A single 4567 ms read following 2867 ms crossed the 1.5× threshold and opened work despite repeat readings clustering around 2800 ms.
The [producer](../../../crates/ac-cli/src/workspace/perf.rs) handed one wall time to both consumers, and each correctly classified the supplied ratio.
No step checked that the slowdown persisted.
The producer now takes the median of five full reads per install, so two outliers cannot dominate it.
Three slow reads can still raise it, so only the [same-host comparison](../../../crates/ac-cli/src/workspace/perf/confirmation.rs) opens work.
Cache warming can hide a cold start.
Old rows remain as recorded.
