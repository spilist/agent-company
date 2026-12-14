A worker could exhaust a provider limit while the supervisor reported only “Look: the agent rests with taken work unreported”.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#opencode-worker-limits>) describes the evidence and the notice main receives.

## Diagnosis

A cause in the native response or either supervisor would have disproved the hypothesis that the observation lost the failure.
At revision `c7680a1`, the OpenCode query at `file_state/opencode.rs:74` selected identity and timestamps only.
The completed task at line 103 carried two times.
Local `worker/pass.rs:55` and peer `worker/machines/peer.rs:228` used the same standing from `Worker.lean:164`.
The isolated local OpenCode fixture confirmed that a completed taken turn reached the generic stalled result.
The missing invariant was that an unresolved typed limit in the current assignment must reach main even when a later routing failure is the last event.

A board reading required polling.
An ordinary wait would end the running sortie and could authorize an exit on the next idle pass.
The [notice writer](../../../crates/ac-cli/src/workspace/operations/notice.rs) reuses the existing task authority and main delivery path while preserving the running task.
A missing insert must also prevent a successful receipt.

## Detection and verification

| Surface | Gap | Smallest check |
|---|---|---|
| Native observer | The original fixture checked timestamps alone | Reopen after a limit, success and routing failure, then insert a second limit between the latter two by sequence |
| Session summary | A changed summary alone appeared to establish recovery | Require the newest event to agree with the outcome and time |
| Local and peer supervisors | An unchanged standing concealed the missing cause | Capture the dated notice typed to main after restart |
| Repeated observation | A foreign recovery could start a duplicate episode | Bind the key to the registered session's sortie, category and preceding resolution |

Run `cargo xtask worker-observers` and `cargo xtask rust-test --test workspace-command opencode`.
The [SQLite fixture](../../../vendor/overlord/src/file_state/opencode/terminal.rs) checks retry metadata, malformed data, other sessions, working turns and unsupported schema.
The [process fixture](../../../crates/ac-cli/src/workspace/command_test/worker_helpers.rs) supplies the pane response directly and exercises the supervisor, controller transaction and delivery to a stand-in main pane.
A live provider turn and daemon upgrade remain operator checks.
Other CLI observers retain their own evidence contracts.
Quota collection describes eligibility for new work and cannot establish the outcome of a particular turn.

## Peer restart fixture

A tick can return `look` for both a stalled worker and a refused reservation.
Checking only that aggregate hid which step failed.
After the first limit receipt, the isolated peer test observed “The controller refused” and a local survey naming the fixture host with no peers.
On restart the controller connects to the stand-in daemon for main delivery.
Its [startup survey](../../../crates/ac-cli/src/workspace/worker/machines.rs) then records that same host as local, so the [roster check](../../../crates/ac-cli/src/workspace/worker/machines/pull.rs) rejects its reservation.
Restoring the fixture roster before a tick still raced with that survey.

The [peer test](../../../crates/ac-cli/src/workspace/command_test/peer_start.rs) waits for each startup survey before restoring the controller roster.
It now checks the named worker and the separate busy reservation even when inserting a notice fails.
Both restarts then passed through delivery, acknowledgement and report.
Local passes have no reservation, and the [retirement test](../../../crates/ac-cli/src/workspace/command_test/peer_retire.rs) shares the named worker lookup for concurrent follows.
The production survey and reservation rules are unchanged.
