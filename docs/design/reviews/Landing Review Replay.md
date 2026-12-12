The [serial queue](<Serial Landing.md>) must retain one review under its original author when the next main observes the same integration.
A wait before merge reservation must release the installation fence while the decision remains open.

## Reproduction

The reported failure was a repeated request conflict after a main handoff during an unanswered installation question.
At revision `4a7ae463` the old [server test](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) restarted with the same main and passed.
To challenge the handoff explanation, keep the same report, integration, review and outstanding question and change only the main binding and corresponding test credential.
With this additional ordering, `cargo xtask rust-test --test workspace-command serial_queue` reproduced the failure twice.
The successor logged `decision clear=false` and “The request key already identifies different input; recover the original or use a new key for new work.”
The database still had a fence for the waiting task.
The [isolated launcher](../../../tools/isolated.rs) sets HOME to a private `/tmp/home` and PATH to `/guard:/usr/bin:/bin`.
The server uses its temporary fixture root as HOME and prepends the fixture binaries to PATH.
It uses local Git and doubles for GitHub and the installer.
After the repair, the successor saw one comment under the original author and the fence cleared.
Withdrawing the question allowed the queue to complete both installations.
Live recovery remains unverified.

## Cause and detection

Line references describe the original revision.

| Surface | Missing observation | Prevention |
|---|---|---|
| [Review writer](../../../crates/ac-cli/src/workspace/landing/repair.rs) lines 79–99 | The key identifies task, report, commit and detail, while the serialized author changed on handoff. | Recover only the original main's authenticated comment and receipt by key. |
| [Storage](../../../crates/ac-cli/src/storage.rs) lines 175–193 | Byte comparison correctly refused changed input. The writer had rebuilt an old request under a new identity. | Retain exact comparison, including verdict, and test a worker posting the same text before becoming main. |
| [Supervisor](../../../crates/ac-cli/src/workspace/landing/supervisor.rs) lines 295–310 and 427–441 | The supervisor committed the fence before polling. The conflict aborted the transaction that would release it. A hold message alone could still look correct. | Read the fence after the successor reaches the same wait, check the original comment and no merge, withdraw the question and require both installations. |

## Rule placement and scope

[Landing.lean](../../../crates/ac-cli/src/journal/spec/Landing.lean) decides replay eligibility and fence release, including retention for uncertain effects.
The Rust adapter reads the [write-time main flag](../../../crates/ac-cli/src/workspace/operations/support.rs), compares the stored request bytes and supplies the receipt observations to the generated rule.
The [negative fixture](../../../crates/ac-cli/src/workspace/landing/tests.rs) covers changed verdict, worker provenance and a mismatched thread in a stored receipt.
Independent review blocked `e12945dc` because the adapter also decided eligibility.
The [design](<../Automatic Worker Continuation.md#rule-placement>) now assigns that decision to Lean.
Using one key per main would repeat the visible comment.
Ignoring the actor on public workspace requests would weaken the request contract.
The supervisor still authenticates the current main before acting and only that actor can submit new work.
Critique is warranted at the handoff boundary because a premature release can expose an in-flight installation.

## Missing or inconsistent history

At `e8da5998` the review lookup at lines 91–99 of the [writer](../../../crates/ac-cli/src/workspace/landing/repair.rs) used only the comment ID.
If the comment was absent, line 116 fell back to ordinary submission, where an exact same-author request and any parseable receipt sufficed.
The earlier receipt test kept the comment intact.
In the isolated `review_replay` fixture, deleting only the original comment returned success for the same main, even after replacing its receipt with an empty object.
Changing only the stored body or thread also returned success for both authors.
These are synthetic inconsistent rows, with no evidence that ordinary transactions produce them.

The adapter now looks up the original comment by ID, thread and body before checking the recorded request and receipt.
The fixture requires a conflict on either missing row or a mismatched original and checks that a legitimate [amendment](../../../crates/ac-cli/src/workspace/amendments.rs) remains visible after replay.

## Related paths

The adjacent repair comment commits with terminal retry status, which excludes that report on the next pass.
The public workspace replay path retains actor identity.
The serial integration label repeats across waits, so the same review must remain recoverable.
The generic provider's red-main reading belongs to its reporting session and its key currently omits that session.
That collision remains unproven and the serial queue skips the reading.
As a follow-up, the generic provider maintainer should exercise a rotation during a red main before qualifying that provider.
