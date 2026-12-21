The [inbox board test](../../../crates/ac-cli/src/workspace/command_test/conversation/inbox_board_test.rs#a_session_inbox_reads_the_same_board_as_the_whole_workspace) sometimes rejected a valid observation because it checked the main session for a field hidden only from peers.
The [delivery contract](<../../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) permits main to see its own receiver.

## Reproduction and diagnosis

On df3d84cd, the isolated test passed.
Adding a four-second sleep immediately before the first inbox call made the original null assertion at line 54 fail.
Printing both CLI responses showed an unconfigured receiver for worker-a and null for worker-b, ruling out a peer leak in this reproduction.
The timing of individual CI runs remains unknown.

- [start](../../../crates/ac-cli/src/workspace/command_test/conversation.rs#start) binds worker-a as main at line 41.
- With no configured host, [serve](../../../crates/ac-cli/src/workspace/delivery/store.rs#serve) selects unconfigured at line 327 and the [observation writer](../../../crates/ac-cli/src/workspace/delivery/store/observation.rs) stores it at line 33.
- [Delivery projection](../../../crates/ac-cli/src/workspace/delivery/store.rs#project) filters observations by session at line 63.
  [Brief projection](../../../crates/ac-cli/src/workspace/brief.rs#project) permits a matching observation in whole and main reads at lines 344–350.

## Detection gap

The test already checks both actors for pending message visibility, but its receiver assertion depended on reading main before the background write.
Without a recorded observation, even a broken peer filter could return null.
The test now uses [until](../../../crates/ac-cli/src/workspace/command_test/delivery.rs#until) to wait for worker-a’s own receiver in the main inbox before checking worker-b.
The existing watchdog bounds the wait.
The [delivery test](../../../crates/ac-cli/src/workspace/command_test/delivery_pending.rs#approximate_main_shows_pending_originals_reason_and_action_and_recovers_by_manual_reads) checks a known observation and a peer read with an explicit cursor at lines 111–158.
Whole reads and the stalled board summary intentionally show main information.
Two independent design reviews checked actor selection and whether a missing observation could mask a leak.

Run `cargo test --locked --test workspace-command -- a_session_inbox_reads approximate_main_shows`.
Three delayed runs passed with the corrected assertion and an observed main receiver.
Temporarily projecting main's observations for both actors and bypassing the receiver visibility guard returned worker-a's receiver to worker-b and failed the corrected assertion.
The delay, logging and mutation were removed.
With the observation required, the same mutation failed even without the delay.
Three unmodified runs took 2.52–2.61 seconds each, compared with 1.49 seconds for the original isolated run.
