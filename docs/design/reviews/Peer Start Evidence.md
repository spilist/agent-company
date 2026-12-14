The peer start process test grew from 480 lines on the integration base to 503 in the candidate for PR #476.
The [file length check](../../Development.md) limits this source to 500 lines.
The earlier worker branch omitted the intervening OpenCode acknowledgement, so counting lines there missed the failure.

The [process scenario](../../../crates/ac-cli/src/workspace/command_test/peer_start.rs) keeps the acknowledgement before the report.
Its [route fixture](../../../crates/ac-cli/src/workspace/command_test/peer_routes.rs) checks the same delivered task with and without available quota.
Both readings must retain the automatic origin and leave the current timer unconfirmed.
The [browser test](../../../web/tests/seat-loop.spec.ts) checks both facts together on an enabled peer at both widths.
Run the length check on the integrated tree to include changes to the process scenario made during review.
