A missing cache reading must not move yesterday's input or output into today's usage.

In the initial implementation at `173230dd`, the two-record test in `usage/logs.rs` observed `(Some(80), 9)` instead of `(None, 2)` in the event table.
The older record had 100 inputs and 7 outputs without a cache reading.
The current record had 140 inputs, 60 cache reads and 9 outputs.
The current reading subtracted zero because the early return at `usage/logs.rs:352` discarded every baseline when any required field was absent.
A single complete-vector test could never detect that gap.
The missing invariant was comparability per counter across the period boundary.

The [counter rule](../../../crates/ac-cli/src/journal/spec/Rotation/Usage.lean) rules out charging a delta when its prior baseline is missing.
Updating known baselines even outside the displayed period made the same test return two outputs and unknown net input.
The test checks the stored observation, while the browser checks presentation and changing periods with separate fixtures.
The replay and partial-line tests cover repeated readings and delayed completion separately.
A skipped cumulative record also breaks comparison, even when the preceding counters were complete.
With an undated reading between 9 and 39 outputs, the period ending at 42 counted 33 instead of the known 3.
Invalidating the baselines across that gap and unreadable lines also reduced the replay fixture’s reported fresh input from 123 to 85.
The next dated reading restores each present baseline without charging the unknown interval.
A reading equal to the high mark could still restore those baselines, because a replayed record looks like one whose counters did not move.
Replaying 42 after an undated 60 made the following 70 charge 28 more, so the period read 31 instead of 3.
An equal reading now leaves every unknown baseline unknown, and the next higher reading starts a new baseline without a charge.
The cursor transition remains handwritten in the reader; only the comparison it feeds is modeled.
Claude and OpenCode report per-message quantities, so they do not subtract a prior counter.
Weekly account changes have their own reset boundary and require two readings.
None of these checks establishes coverage for missing remote records.

The product ratio also needs observations from different owners.
A synthetic task with an embedded gate passed the unit test while both browser widths showed “Gate unconfirmed” for an installed result.
The [journal contract](<../../../crates/ac-cli/src/journal/Journal Contract.md>) stores verification separately.
The report now shares the landing gate lookup and the fixture uses the separate table.
After this correction the desktop showed the evidence link, while the phone's limited first read lacked the accepted task.
Opening usage requests the full board through the existing sidebar callback.
The browser checks the task link on both screens.

The initial navigation assertion checked only the destination URL.
Giving the assessment its own observation and following the link exposed a second gap at both widths.
The conversation showed the report and the assessment summary but omitted the consumer evidence used to qualify the result.
The revised test requires the consumer observation at the destination.
A Codex fixture without a cache-write field also checks that the known input including writes remains visible when the split is unknown.

On the phone, comparing the quota panel above two editors caught one differing row of pixels in light and dark mode.
At a measured height of 201.1875 pixels the capture extended beyond the last painted row of the panel.
Changing the background behind it left the difference in place.
Setting the disclosure summary line height to 20 pixels kept both captures equal without cropping either screenshot.
The toolbar test checks local usage without a quota connection.
The terminal layout test waits for the Terminals control because Tokens alone no longer proves that the terminal rail has arrived.

The phone fixture once failed at the landing table creation with “database is locked”.
It wrote directly to the journal while the workspace server was using it.
The test now stops the server before seeding installation and quota facts and restarts it before the next read.
Six repeated browser runs across both widths completed with the same results after restart.
This exercises persistence without assuming a quiet interval between server writes.

Two external reviews of the integration found that the role split used enrollment, not binding.
An executed query on the integrated SQL classified a standby enrolled for main but working under a grant as main, and counted revoked grants and commissions.
Relabeling by current role instead would have moved most finished work to unknown, because the store revokes each worker's grant when its session ends and relief replaces the main commission.
Roles therefore follow the [held span rule](../../../crates/ac-cli/src/journal/spec/Rotation/Usage.lean) at each event's time, using the delivery bind history for main tenure and grant records for work.
They are computed at read time, so a bind committed after its receipt time or a later revocation cannot leave a stale stored role.
The fixture writes real commission, bind, grant and revocation requests, and making spans ignore time changed main from 23 to 77 tokens in that test.

## Registered descendants and overlapping periods

Two isolated probes at `859d8b83` reproduced incorrect results despite the existing replay and period checks.
The Rust test launcher used a temporary home and a restricted executable path.

Removing the parent bind while keeping a registered child's work grant returned a worker owner.
The provider traversal in `ac-agents/src/usage.rs:38` merged spans into each child.
The owner lookup in `usage/logs.rs:83` then cleared the child flag while evaluating the merged spans.
The main bind in the old fixture masked that leak through main precedence.
Checking the child role alone could never distinguish the two owners.
Codex and OpenCode now discover a graph before following the parent chain, and Claude supplies a starter from its directory layout.
The [owner rule](../../../crates/ac-cli/src/journal/spec/Rotation/Usage.lean) excludes direct child authority.
The [journal fixture](../../../crates/ac-cli/src/workspace/worker/usage/tests.rs) checks an unbound root, a working intermediate session and a bound leaf.
It observes 20 tokens of unknown ownership and another 12 under worker after the root receives a grant.
The same test exercises conflicting parents, a cycle and a missing edge table.

After a 24-hour read, holding an immediate write transaction made a one-hour read fail with SQLite error 5.
Releasing the writer restored that same read.
The report in `usage.rs:180` required a writer even to read stored events, with zero wait at line 37.
Quota sampling also needed a writer before the period query.
The sequential test waited for each report and never held a write lock across the next request.
Aborting a browser fetch leaves the server free to complete its transaction.

Local requests now serialize the index update, including any on-demand quota sample.
A separate writer can prevent that update.
The saved read then recomputes roles and filters committed events and samples by the selected period.
The fixture checks a corrected grant during the lock, an unchanged cursor and one catch-up after release.
The periodic sampler remains best effort.
The [browser test](../../../web/tests/seat-loop.spec.ts) checks the saved-reading warning, then stalls a provider read until the server holds the writer, switches periods and releases the older response last.
Both widths kept the one-hour subtotal of 111 instead of the day subtotal of 143.
These fixtures cover local observations and simulated quota replies.
They cannot establish completeness of live provider data.

## Integration check

The usage and rotation changes each fit the file limit on their own.
Combining the 459-line usage branch with the 423-line rotation branch produced a 511-line module and failed the [length check](../../../crates/ac-cli/src/docs/length.rs).
The [usage module](../../../crates/ac-cli/src/journal/spec/Rotation/Usage.lean) now owns its definitions and proofs.
[Rotation](../../../crates/ac-cli/src/journal/spec/Rotation.lean) still emits the same rules in the same order.
Check the combined tree with `ac docs check --profile files --lengths docs` and compare the generated worker rules against that tree before the split.
