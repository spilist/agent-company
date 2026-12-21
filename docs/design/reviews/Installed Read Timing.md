A `state-build: regression` can start work even when the next installation recovers.
The [installation series](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) needs to retain enough evidence from the slow read itself to locate the extra time.
An earlier total alone cannot explain its cause.

## What the clock covers

1. The board compares consecutive measurements, while an open incident keeps its original baseline in [the incident recorder](../../../crates/ac-cli/src/workspace/perf/incident.rs), lines 234–301.
   A later fast read can establish recovery against that baseline without explaining the first delay.
2. The [installer](../../../crates/ac-cli/src/workspace/upgrade.rs), lines 262–298, waits for services and then measures five full local snapshots.
   A concurrent network error or the CPU total of the entire build and installation does not identify time spent inside this read.
3. The [recorder](../../../crates/ac-cli/src/workspace/perf.rs), lines 218–258 and 284–309, validates the origin, looks up build timings and locks the series before setting `at`.
   Subtracting `ms` from that second-resolution append timestamp can select the wrong interval.
4. The old read supplied only elapsed time.
   Both work on a sibling hardware thread and a deliberately held journal lock increased the same elapsed measurement in controlled runs.
   Repeating the read after the fact cannot distinguish them for the original sample.

Given a successful read, the [timer](../../../crates/ac-cli/src/workspace/perf/timing.rs), lines 62–112, starts before opening the database and stops when the view returns.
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

The invariant is that diagnostics follow the sample across the atomic series rewrite and stay out of public history, ETags and incident decisions.
The existing [model](../../../crates/ac-cli/src/workspace/duty/spec/Perf.lean) reaches the recorder through the [generated rules](../../../crates/ac-cli/src/workspace/duty/generated.rs) for baseline, action and retention.
It cannot establish clock placement, JSON compatibility or visibility.
The [installation check](../../../crates/ac-cli/src/workspace/command_test/performance.rs), lines 93–123 and 159–188, reads the produced sample, waits for delivery, checks the rewritten row and observes the board for the same revision.

| Surface | Missed fault | Smallest discriminating check |
| --- | --- | --- |
| Elapsed milliseconds alone | Ending `open` before opening SQLite still passed the old delay threshold | Require the held interval in excess of thread CPU in `open` |
| Numeric CPU fields | Replacing every CPU interval with zero still passed the lock check | Require a positive total on the Linux fixture, allowing short phases to round to zero |
| Sum of available intervals | Omitting `delivery` moved its cost into `finish` and preserved the sum | Sum the named intervals and compare to elapsed time within rounding error |
| Series write | A rewrite could drop evidence or a board could expose it | Check persistence after the controller drains the event and absence on the board |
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
The board’s moving ratio and [incident recovery](<Performance Origin Recovery.md>) serve different decisions.
Neither establishes historical attribution.

## Confirmation before opening work

A single 4567 ms read following 2867 ms crossed the 1.5× threshold and opened work despite repeat readings clustering around 2800 ms.
The [producer](../../../crates/ac-cli/src/workspace/perf.rs) handed one wall time to both consumers, and each correctly classified the supplied ratio.
No step checked that the slowdown persisted.
The incident and board still share one row per install.
The producer now spends four additional full reads per install to tolerate two outliers on either side of the comparison.
Three slow reads can still trigger, and cache warming can hide a cold start.
Old rows remain as recorded.

The handwritten median pairs real clock readings with private diagnostics before the generated incident decision.
The model cannot observe scheduling or attribute clock intervals.
The [timing tests](../../../crates/ac-cli/src/workspace/perf/timing/tests.rs) replay rounded historical first readings in order, including both attempts at the same revision.
Each replay adds four simulated readings, one repeat of the first value and three around the observed repeat median.
Historical rows alone cannot establish the result of reads never taken.
The lock check exercises one snapshot separately because one delayed open should disappear from an install median.
The [installation fixture](../../../crates/ac-cli/src/workspace/command_test/performance/delay.rs) holds the upgrade marker read in the inputs phase for 850 ms twice or throughout the install.
Only the sustained delay should open work, and a later fast install should record recovery against the original baseline.

A transition check starts with an active incident lacking a measurement method and delays only the first read of the next install.
The median is fast but the first read still exceeds the original threshold.
Using that median for the old incident would send a false recovery.
The recorder selects the compatible elapsed time before invoking the existing incident decision and retains that time in the event.
The installation check requires a persistence comment, then a single recovery after an undelayed install.

A legacy baseline also uses the current median for a new opening: with a 550 ms legacy baseline and first and median readings of 800 ms and 950 ms, the first read is 1.45× while the median is 1.73×.
The opening records the 950 ms median instead of silently making it the next baseline and hiding the sustained slowdown.
The incident unit check covers that decision directly, and the variable-delay installation fixture reproduces it through an install whose first read is held 500 ms and remaining four reads 1000 ms, asserting that the recorded median opens and delivers work against the legacy baseline.

How the baseline was measured does not say which measure opened the incident.
With that same 550 ms legacy baseline, an install reading 500 ms first and 1000 ms by median opens on the median, and judging the next identical install by its first read would record a false recovery while the median stayed slow.
The active baseline therefore records whether a median opened it, and only a single-read opening keeps first-read recovery; stored incidents lack the record and keep their original behaviour.
A consecutive-install unit check opens, persists and recovers on medians with every first read below the threshold, and fails on the earlier recorder at the second install.
The installation fixture repeats the held install and then an undelayed one, requiring one persistence comment and one recovery, while the legacy fixture removes both records to keep exercising stored incidents.
