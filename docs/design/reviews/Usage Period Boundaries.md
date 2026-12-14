A missing cache reading must not move yesterday's input or output into today's usage.

In the initial implementation at `173230dd`, the two-record test in `usage/logs.rs` observed `(Some(80), 9)` instead of `(None, 2)` in the event table.
The older record had 100 inputs and 7 outputs without a cache reading.
The current record had 140 inputs, 60 cache reads and 9 outputs.
The current reading subtracted zero because the early return at `usage/logs.rs:352` discarded every baseline when any required field was absent.
A single complete-vector test could never detect that gap.
The missing invariant was comparability per counter across the period boundary.

The [counter rule](../../../crates/ac-cli/src/journal/spec/Rotation.lean) rules out charging a delta when its prior baseline is missing.
Updating known baselines even outside the displayed period made the same test return two outputs and unknown net input.
The test checks the stored observation, while the browser checks presentation and changing periods with separate fixtures.
The replay and partial-line tests cover repeated readings and delayed completion separately.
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
