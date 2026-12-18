Two keys can share a question while each has its own receipt.
After the answer, a retry must still print the original receipt for the key the caller supplied.

## What the test missed

The [store](../../../crates/ac-cli/src/workspace/store.rs) records the authority and result together.
The [replay rule](../../../crates/ac-cli/src/journal/spec/Workspace/Requests.lean) decides whether the stored request matches, given accurate field differences.
Neither step observes what [the CLI prints](../../../crates/ac-cli/src/workspace/ask_command.rs).
An early version of the combined test discarded stdout, so a successful exit and an unchanged question list could hide a damaged receipt.

I ran the [isolated tests](../../Development.md#isolated-tests) with synthetic questions, `HOME=/tmp/home` and `PATH=/guard:/usr/bin:/bin`.
Removing only the top-level `authority` from the printed JSON failed the original alias test at `3f59ed78` but passed the combined test that discarded stdout.
Replacing the alias key with the question ID on replay passed both versions.
Printing the question ID as the key on both calls also passed a comparison of the two receipts.

## What catches each fault

The [command test](../../../crates/ac-cli/src/workspace/reply_command.rs) checks the supplied key, expected question ID, commission and generation on each newly issued receipt in the keyed retry scenario.
It then compares each replay with that key's original receipt.
The first key is retried before and after an answer, the alias after the answer and another key after a revision.
At `fe240086`, checking only the alias against those expected fields let a null authority on direct creation pass.
Direct receipts with a supplied key also passed when the CLI consistently printed a null key or question ID.

The [adapter tests](../../../crates/ac-cli/src/workspace/store/replay/tests.rs) separately exercise changes to and from empty lists.
The CLI case that adds an option after an answer checks the refusal and the surviving question, while the reverse change is covered by the adapter.

## Why both keys need a sender check

[Creating the question](../../../crates/ac-cli/src/workspace/conversation.rs) appends a message, so a second session retrying the first key reads a new basis.
Reusing the open question under an alias leaves the conversation unchanged.
The same retry on that alias changes only the sender.

In the isolated fixture, returning a receipt early when only the command's basis changed escaped the alias check.
Returning early for an identical command escaped the first-key check.
Both faults bypassed the [adapter](../../../crates/ac-cli/src/workspace/store/replay.rs) and its generated rule.
The test now checks the conflict message and surviving question for each key before an answer or revision can change the comparison.

## Fresh keys and corrections

[Question replacement](../../../crates/ac-cli/src/journal/spec/Board/Questions.lean) takes a content comparison and the latest question's state as inputs.
It proves exactly when a question is reused, when an implicit ask opens a fresh question, and how an explicit correction depends on its target.
[Board](../../../crates/ac-cli/src/journal/spec/Board.lean) emits `replacement` and [Workspace](../../../crates/ac-cli/src/journal/spec/Workspace.lean) emits `replays`.
The [comparison](../../../crates/ac-cli/src/testing/lean.rs) runs the generated Rust against `journalspec cases`, covering all 56 combinations of three flags and seven question states for replacement and a sample of field lists for replay.
The [server](../../../crates/ac-cli/src/workspace/conversation.rs) supplies the comparison and persists the links.
The command test asks twice without specifying a key, checks two distinct receipts for one live decision and then asks again after an answer.
The fresh question must have no replacement link.
An explicit correction then replaces that fresh question with identical content and links both directions.
The [question view](../../../crates/ac-cli/src/workspace/conversation/questions.rs) projects the answer ID separately from the state and links.
The test checks that the original answer ID survives both the fresh ask and its correction.
Another case checks the first live options and swaps only their order, first under the original key and then under a new one.
At `ea0a605f`, clearing the options in either printed receipt passed the test while the board still showed both options in order.
The test now checks the expected order in each receipt and on the board.

In the isolated `reply_command` suite on `82627e2a`, reversing the options, ignoring their order, generating a constant key, replacing an answered question, or storing a null authority or the wrong alias target each passed.
The revised cases caught each change and still caught implicit reuse after an answer, forced replacement of a live duplicate and ignoring explicit correction.
Hiding the initial options or requiring a prior replacement link for explicit correction fails as it did on the baseline.

## Why the order matters

A fresh question after an answer has no predecessor link, but its thread already has a question.
Refusing to correct the first live question with identical content failed the baseline and passed the reduced suite at `fe240086`.
The validation test now corrects the first valid question after verifying that the invalid requests left the thread empty.
Putting the correction in the subject test masked a different error.
That test needs an unlinked question to catch a server that ignores the subject only on questions without a predecessor.
Both corrections use the response basis from the original receipt.

In the same isolated comparison, returning the next question ID in place of the earlier answer passed at `fe240086` when restricted to repeated text and respondent.
Changing the projection only while that next question was open and changing it only after correction exposed different gaps.
Both observations use the snapshots already needed for the links.
