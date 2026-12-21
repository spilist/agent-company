[Recent](../../../web/Workspace.md) used the last agent post as the response even when the agent answered an earlier request.
An intermediate repair treated proximity as an answer and hid conversations while someone was still typing.

## Evidence and correction

A plain acknowledgment after two requests cannot identify which message it answers.
Even a recorded answer may be a promise whose work is still open.
The [store](../../../crates/ac-cli/src/workspace/promises.rs#outcomes) reads explicit links and the digest supplied by the reply, resolution or promise.
The [board](../../../crates/ac-cli/src/workspace/board/complete.rs#Completion::finished) requires settlement for every request before folding.
The [display](../../../web/src/outcomes.ts#messageHandling) uses the same generated outcome predicate and keeps superseded answers visible as earlier text.
Task creation receipts identify openings because a discussion can also target an already accepted task.
Acceptance describes the task and leaves later questions open.

## Detection

The [input delivery check](../../../web/tests/input-status.spec.ts) originally expected a plain post to settle a question on accepted work.
It now checks visibility after an acknowledgment and refolding after an explicit answer.
The [process cases](../../../crates/ac-cli/src/workspace/command_test/conversation_fold.rs) distinguish reading, task acceptance, an edited source, an open promise and two requests with one answer.
The [phone cases](../../../web/tests/conversation-fold.spec.ts) check which row shows the answer and whether completed conversations remain searchable.
The generated predicate cannot establish that the selected message is the intended one.
Terminal citations keep their separate archive checks and convey only the recorded relationship.
