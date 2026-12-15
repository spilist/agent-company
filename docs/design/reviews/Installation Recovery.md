The [installation fixture](../../../crates/ac-cli/src/workspace/command_test/performance.rs) delays a locked read, but the delay cannot bound the elapsed measurement.
A 175 ms hold produced a 452.703846 ms sample against a 300 ms baseline.
Replaying those values with the [performance origin](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) unset left only the opening in the queue.
The [sample rule](../../../crates/ac-cli/src/workspace/duty/spec/Perf.lean) correctly skips a slow unset sample.
The elapsed time alone cannot identify the cause of the extra delay.

The [fixed measurements](../../../crates/ac-cli/src/workspace/perf/incident/tests.rs) check what becomes deliverable after correction.
An opening uses its origin and a recovery uses its baseline ID as the [publication destination](../../../crates/ac-cli/src/workspace/perf/incident.rs).
Substituting the recovery sample ID broke the ownership assertion even with the correct origin.
Keeping the completed queue paused hid its head.
The installation fixture still checks actual publication and replay after main rotation.
Its separate invalid-origin backlog case now stores the earlier opening and recovery as fixed measurements, as [Performance Origin Recovery](<Performance Origin Recovery.md>) records, so no hold there must stay short.
The rotation case still expects an undelayed upgrade to measure as a recovery, below 450 ms.
It measured 35.6 and 43.5 ms here, and #5598's load added about 230–280 ms, so the margin under that load is about 1.6x.
It stays because it is the only check that a real measured upgrade is classified as a recovery.
