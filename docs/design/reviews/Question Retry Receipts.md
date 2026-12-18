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

The [retry test](../../../crates/ac-cli/src/workspace/ask_keys_test.rs) parses the existing CLI responses and compares each replay to the receipt from the first use of that key.
This catches a changed key even when the question stays the same.
The first alias receipt must also name the supplied key, since two consistently mislabeled receipts compare equal.
Checking for `authority` on the replayed alias catches a field missing from both responses, which equality alone would miss.
The same procedure checks the original key after an answer and a separate key after a revision, without another server or command.
The [reply and resolve tests](../../../crates/ac-cli/src/workspace/reply_command.rs) already compare their own original and repeated receipts.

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
