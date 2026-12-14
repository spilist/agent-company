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
