An ending must remove only the report a workspace manager saw.
Two observations with identical readings in the same millisecond are still separate reports under the [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>).

## Reproduction and cause

At `569e03ae`, a local controller accepted two identical reports with distinct keys and request sequences 5 and 6.
The fixture used a temporary store and home in a worker slot with PATH limited to system binaries.
After setting the second reading's observation time equal to the first, applying the first ending returned the subject as removed and `show` returned zero readings.
The same experiment with the sequence guard refused the ending and left sequence 6 on the board.

1. At that revision `workspace/store.rs:69` sampled a wall clock with millisecond precision inside the transaction.
2. `workspace/readings.rs:160–181` replaced the readings even for unchanged levels, and lines 85–97 accepted any set carrying the specified time.
3. `workspace/duty/spec/Outage.tla:101–121` advanced the version for every report, but the process test spaced reports apart and never checked that distinct reports had distinct versions.

## Repair and detection

The [process test](../../../crates/ac-cli/src/workspace/command_test/reporter_end.rs) now forces that collision, checks the displayed sequence against the stored request and exercises refusal and receipt replay across restart.
The extra lines expose the existing request order at both boundaries and test the gap between the clock and the model.
A content digest would collide too, and copying keys into every reading would require backfilling old reports and maintaining both update paths.
The latest committed observation for the actor already identifies the entire set.
A partial index lets the board look up that number once per reporter in the same snapshot.
The ending reads it again inside the write transaction.
Authorization stays in Lean and the ordering rule stays in the outage model.

Retraction leaves the remaining subjects on their original report.
The controller still uses time for freshness and silence, and synthetic upgrade conditions have no report to end.
The receipt also needs identity when clocks coincide, so it captures just the reporter's open occurrences before settlement instead of selecting historical rows by end time.
Review focused on preserving a newer report and on recovery from a stored ending.
This fixture does not establish that any live reporter should be ended.
