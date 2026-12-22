A later [member progress](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#member-progress>) observation can carry an earlier pane turn.
The [sample order rule](../../../crates/ac-cli/src/journal/spec/Worker/Observation.lean) compares local sample times and trusts the supplied change flag.
The [worker observer](../../../crates/ac-cli/src/workspace/worker/progress.rs) used to count any different turn and replace the stored timestamp.
This gave an older turn credit twice, on arrival and when the original turn reappeared.

## Reproduction

With the earlier comparisons restored, four [failed-read tests](../../../crates/ac-cli/src/workspace/worker/progress/failed_read_tests.rs) passed and two failed.
The first failure advanced a stalled record from 1,000 to 2,160,000 milliseconds when minute 36 delivered a turn from minute 5 after one from minute 10.
The second credited 5,000 lifetime CPU ticks to a process started at tick 40 when the previous listing already included a process started at tick 50.

The repaired record keeps the greatest turn timestamp.
Replaying minutes 5, 10, 9 and 10 leaves the record stalled, and one millisecond past minute 10 advances it.
For a newly attributed process, start ticks 40 and 50 contribute no historical work and 51 qualifies against that listing.
All 140 worker unit tests passed with both guards restored.

## Limits

The [idle observer](../../../crates/ac-cli/src/workspace/worker/outcome.rs) uses recent movement to close an existing alert for the same completion.
These tests exercise that input and the generated classification, without delivering a live notice.
The process test covers a sibling fault identified during design review.
The newest process start in a listing is a lower bound on the listing time.
A future pane clock can still hide subsequent turns until the clock catches up.
