With the [automatic queue](../../Landing.md#automatic-queue-handoff) enabled, a report with a commit, one routine queue row and an unrun gate closed the take with only “gate not run”.
Both readers needed to know that main must return the task for verification.

## Evidence

The [report check](../../../crates/ac-cli/src/workspace/report_handoff.rs#check) returned early for a single queue row.
The notice rendered that reason alone.
The [supervisor](../../../crates/ac-cli/src/workspace/landing/supervisor.rs#request_gate_retry) requires a recorded failure, so waiting for a retry could leave the report idle.
The old process test required the incomplete receipt.

Requiring the receipt action in the [queue tests](../../../crates/ac-cli/src/workspace/command_test/queue_pass.rs) failed on the merged baseline for both an unrun gate and a declared hold.
The hold already explained recovery to main but omitted it from the receipt.
The tests now require the action to reach the recorded notice and check replay of the queue decision.

## Scope

Every accepted unpassed handoff for the active queue must explain recovery to both readers.
An absent gate or commit cannot trigger a retry.
A single malformed mode still allows a failed gate to request verification, although the mode needs correction for publication.
Duplicate rows prevent retry.
The [retry test](../../../crates/ac-cli/src/workspace/landing/supervisor_tests.rs#a_stored_failed_gate_gets_one_retry_per_task_and_commit) checks the request boundary separately from the receipt.
These checks establish neither live supervisor availability nor publication.
Disabled queues and other repositories retain their existing delivery rules.
