A [reported worker](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#native-observation>) can still own its conversation while the agent holds an unsent draft.
Conversation ownership cannot establish that the agent exited.

## Reproduction

The [pane listing](../../../vendor/overlord/src/tmux.rs) returns an empty list when tmux fails.
The [peer](../../../crates/ac-cli/src/workspace/worker/machines/peer.rs) then sees a missing pane and its live occupant check can see the same empty list.
At `c46f1322`, assignment alone authorized release even after a report.
The earlier proof assumed the assignment had ended, and the test always returned the conversation before losing sight of the pane.

Running the [two-route fixture](../../../crates/ac-cli/src/workspace/command_test/peer_exit_draft.rs) from `1c18b486` against that earlier rule reproduced the failure with `cargo xtask rust-test --test workspace-command a_reported_opencode_worker_keeps_its_slot_until_a_person_quits_it`.
After two refused exits the assigned worker showed `reported=true`, `status=null` and `act=release` on the first empty listing.

## Recovery boundary

For a spawned agent, [enter](../../../crates/ac-cli/src/workspace/worker/mod.rs) waits for the child before writing its status.
The peer and [local pass](../../../crates/ac-cli/src/workspace/worker/pass.rs) both use [stand](../../../crates/ac-cli/src/journal/spec/Worker.lean).
For an unmarked report, a missing pane now needs that status on either route.
The separate rules for an exit mark and for an assigned worker before reporting remain unchanged.

Two independent design reviewers asked for explicit route checks.
The fixture checks the owner before the listing disappears, then checks the report and missing status in the peer response.
The ledger must stay registered through listing loss and through an exit with uncommitted work, then finish on a clean tick.
The fixture supplies the refusal and status itself.
The [daemon test](../../../vendor/overlord/src/daemon/tests.rs) checks refusal separately.
Neither test observes a live user draft or authorizes automatic input.
