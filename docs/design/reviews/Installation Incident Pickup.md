An installation investigation could remain ready until a periodic check even though only main could arrange its [manual pickup](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>).

## Diagnosis

The [seat](../../../crates/ac-cli/src/workspace/worker/seat.rs) excludes installation incidents to prevent a worker installation from starting another worker.
The former [board rule](../../../crates/ac-cli/src/journal/spec/Board/Work.lean) left every pickup unnamed.
[Work creation](../../../crates/ac-cli/src/workspace/conversation.rs) established a route, but the [periodic check](../../../crates/ac-cli/src/workspace/schedule/premortem.rs) needed two observations and sufficient age before it could post.
The missing guarantee was that opening work excluded from automatic assignment also puts its pickup in the routed main session's inbox.

## Detection and recovery

The [installation test](../../../crates/ac-cli/src/workspace/command_test/performance.rs) previously inspected the route and later measurements.
A delayed message could satisfy an inbox check made only after those measurements.
With the opening check added, the original implementation produced zero controller pickup comments where one was expected.
Run `cargo xtask rust-test --test workspace-command installed_regression_survives` to exercise both current and legacy replay.

The repaired opening records one comment before follow-up measurements.
The test observes one pending item first for the original main and then only for its successor.
Replay and periodic sampling retain the opening identity, and taking the task retires the pending item.
An ordinary ready task in the same goal stays unnamed and receives no early reminder.
Later revisions use the periodic path, and running and reported work keep their own event identities.
The board theorem covers holder selection given a route.
The fixture checks the database and pending selection through the CLI, without claiming that a human read the notice or that a recovery measurement established the cause of a slowdown.
