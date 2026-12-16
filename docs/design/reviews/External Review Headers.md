A complete external review could leave the [landing queue](../../Landing.md) waiting or leave a stale receipt available.

## Reproduction and repair

The manual merge test used the same plain header for every review.
With a code-formatted `Head` and `Base` alone the reader returned `ReviewPending`.
After a plain review, a code-formatted review for the same head and another base instead left the earlier review selected.
The [reader](../../../crates/ac-cli/src/workspace/landing/external.rs) only recognized `Reviewed head`, so both inputs skipped the Rust selection and discussion reset before the base check.

Both header forms now reach that same reset.
Only comparisons remove paired backticks.
The [manual test](../../../crates/ac-cli/src/workspace/landing/manual_review_tests.rs) checks the pending error and changes only header formatting under an existing decision to exercise raw receipt identity.
Manual, serial and provider paths share the reader, so the fix leaves their verdict rules unchanged.
