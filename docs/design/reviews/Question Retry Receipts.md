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

The [command test](../../../crates/ac-cli/src/workspace/reply_command.rs) compares the first receipt and the alias on each retry.
It checks the original alias key, the question it names and the exact commission and generation.
Two receipts with the same missing authority, a null value or the wrong question would otherwise compare equal.
The same scenario checks the first key before and after an answer and a separate key after a revision.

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
The [server](../../../crates/ac-cli/src/workspace/conversation.rs) supplies the comparison and persists the links.
The command test asks twice without specifying a key, checks two distinct receipts for one live decision and then asks again after an answer.
The fresh question must have no replacement link.
An explicit correction then replaces that fresh question with identical content and links both directions.
Another case checks the first live options and swaps only their order, first under the original key and then under a new one.

In the isolated suite on `82627e2a`, reversing the options, ignoring their order, generating a constant key, replacing an answered question, or storing a null authority or the wrong alias target each passed.
The revised cases caught each change and still caught implicit reuse after an answer, forced replacement of a live duplicate and ignoring explicit correction.
Two further changes exposed gaps in the first reduction. Hiding the initial options or requiring a prior replacement link for explicit correction now fails as it did on the baseline.
