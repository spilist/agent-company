The peer start process test grew from 480 lines on the integration base to 503 in the candidate for PR #476.
The [file length check](../../Development.md) limits this source to 500 lines.
The earlier worker branch omitted the intervening OpenCode acknowledgement, so counting lines there missed the failure.

The [process scenario](../../../crates/ac-cli/src/workspace/command_test/peer_start.rs) keeps the acknowledgement before the report.
Its [route fixture](../../../crates/ac-cli/src/workspace/command_test/peer_routes.rs) checks the same delivered task with and without available quota.
Both readings must retain the automatic origin and leave the current timer unconfirmed.
The [browser test](../../../web/tests/seat-loop.spec.ts) checks both facts together on an enabled peer at both widths.
Run the length check on the integrated tree to include changes to the process scenario made during review.

## Claimed input after cancellation

A cancelled peer kept its live window while a second worker started.
After a separate grant and assignment, the third task reached the first window even though that worker could no longer take it.
The same defect appeared as a changed acknowledgement during a rejected take and as one unexpected typed submission.
An isolated three-second observation on the integration base captured the third opening message, its session and a matching delivery attempt.

- The window remained registered to protect its draft and slot. Its idle state satisfied the terminal delivery rules.
- The original grant determined work authority in worker/machines/host/retire.rs, while delivery/store.rs selected the newly assigned thread.
- The peer follow decision held the window but the separate delivery transaction never checked retirement.
- The last assertion in [peer retirement](../../../crates/ac-cli/src/workspace/command_test/peer_retire.rs) ran before the delivery loop on a fast pass.

After committed cancellation since reservation or revocation of the original grant, neither hook nor pane may claim new input.
The controller now checks the original reservation in the same transaction that would record an attempt.
The waiting pane reports the hold. The test observes that decision and checks both the attempt list and the terminal request, without a fixed sleep.
Removing the guard failed on the third task reaching the worker.
The control is scoped to automatic peer reservations. A reported worker without cancellation or revocation can still receive follow-up.
The test covers the pane. The hook shares the transaction. This cannot retract earlier committed attempts or stop an existing process.
Review the ledger lookup and its transaction ordering independently before release.

Private workspace evidence by SHA-256:

- ret-base 0448ba4ed7c3d789f33d5906c1e510ddf0554e61e8df8bee2c395411eafef7cc
- ret-mut 7ad8198019d942593b7210469780e692e3489585c78d0c284ac4d5f727a671e5
- ret-final 0b609017fc27107be2b3bc1fcf8658b90d4b05fe6c742833087e64d827c6c386
