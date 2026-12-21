A stored retry needs a dated repair request before the [landing supervisor](../../../crates/ac-cli/src/workspace/landing/Provider.md) can return the task to members.

## Detection gap

At the previous base, [retry](../../../crates/ac-cli/src/workspace/landing/step.rs#retry) could exhaust a review or conflict allowance and retire the report without posting a comment.
The [queue](../../../crates/ac-cli/src/workspace/landing/supervisor.rs#pending) skips retired reports and [handoff](../../../crates/ac-cli/src/workspace/landing/handoff.rs#due) requires a comment to measure grace.
Testing a new exhausted conflict missed the historical state because the updated producer already writes a notice.
Two design reviewers checked worker safety and evidence recovery.

## Replay

The [fixture](../../../crates/ac-cli/src/workspace/landing/handoff_tests.rs#legacy_retry_without_a_request_gets_one_grace_period_and_keeps_available_evidence) starts with only a retry row for the current report.
Before reconciliation the update that ages the expected notice matched zero rows.
With reconciliation it matches one, the report stays reported initially and a repeat scan preserves its age.
At 310 seconds with no holders the task becomes ready with its checkpoint.
A review for a similarly named report stays out of the summary.
A missing review leaves the failure cause unknown.
The same handoff handles new notices and ordinary repair comments.
Gate retries already have a separate request path and active installations remain fenced.
The fixture does not measure pickup after installation.

## Launch lock during verification

The full Rust suite once failed the [release check](../../../crates/ac-cli/src/workspace/landing/handoff_tests.rs#the_final_holder_read_holds_the_launch_lock_and_spares_a_fresh_restart) after the transaction.
A separate descriptor probe reproduced contention after closing the original with a duplicate still open.
Explicit unlock allowed immediate acquisition in the same ordering.
The run did not identify which process held a duplicate.
The handoff now uses the existing [landing guard](../../../crates/ac-cli/src/workspace/landing/mod.rs#LandingLock) to unlock on every return after the transaction ends.
