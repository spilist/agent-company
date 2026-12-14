A review result can supply one perspective per proposal.
Both a draft and its publication must compare a reviewed commit against the same task report.

## Reproduction and cause

In a worker slot the [isolated launcher](../../../tools/isolated.rs) supplied a private home and restricted path for both fixtures.
The [command test](../../../crates/ac-cli/src/workspace/command_test/review_head.rs) initially returned eligible and ready for a second perspective using the first receipt surrounded by a tab, a space and an em space.
The write query in [reviews.rs](../../../crates/ac-cli/src/workspace/wiki/reviews.rs) compared raw JSON strings while blank detection trimmed them.
The credit calculation assumed storage already guaranteed uniqueness and the report card filtered out earlier heads before counting.
An exact duplicate test missed both padded writes and old rows.

The [browser test](../../../web/tests/review-bound.spec.ts) initially showed “not the reported head” for a matching commit under Adoption evidence.
Only the draft supplied the commit, and [ReviewEvidence](../../../web/src/ReviewEvidence.svelte) treated missing information as a mismatch.
The original test opened only the draft.

## Verification

Run `cargo xtask rust-test --test workspace-command review_head` and the review-bound browser test in `cargo xtask web-verify`.
The Rust fixture checks refused writes, historical duplication across heads, readiness and the card after a distinct replacement.
The browser fixture checks the same two commits in both views with and without a reported commit.
The shared comparison also serves the standalone article reader.
The [wiki contract](<../../../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>) limits the identity check to the pointer.
It cannot attest to the contents behind two distinct pointers.
