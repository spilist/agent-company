Local Codex and Claude Code delivery turns persisted workspace input into typed input for the idle CLI open in a terminal pane and a separate authenticated receipt.
The [design](<../../../../../docs/design/Workspace Delivery.md>) records alternatives and the [specification review](<../../../../../docs/design/reviews/Workspace Delivery Specification.md>) retains the original blocks and repair passes.
The [Lean definition](../../journal/spec/Delivery.lean) generates transition and batch-exclusion predicates; `ac workspace rules` renders their reference.

## Controller and connector

The controller selects immutable message IDs and digests from another actor's unacknowledged input, under the assigned session and current route generation.
The database transaction records uncertainty before returning one permission to send.
A replay returns the original claim without another permission; a lost claim response is not retried by the connector.
An unresolved current batch blocks another batch for that route, while other conversations progress independently.
Existing authenticated message acknowledgements allow later input to progress without asserting that this particular notification was received.
Old notifications expose that distinction and must not execute an already acknowledged batch again.

The local connector uses its private session credential.
Only an observed idle provider permits a new claim; busy, question and unavailable states retain the input for a later poll without invoking a model.
Submission is not assumed idempotent, so an uncertain send is never repeated automatically.
The connector does not resume a session, alter its model, answer a question or open the workspace database.
Its last observation and timestamp are evidence of a check, not proof of current liveness.
The adapter does not treat provider acceptance as a receiver's receipt.
The Codex app-server connector and its `delivery watch` command are removed; a session that was served only by it has no connector and its input stays pending.

## Delivery class

A conversation carries a hold, zero by default, set by the manage-level `hold` operation; the [proposal](<../../../../../docs/design/Delivery Class.md>) records its basis, alternatives and review.
A claim needs an observed idle receiver and a due conversation.
A conversation is due when the commander or a session of a provider engine, currently Codex and Claude Code, wrote any of its unread input, or when its oldest unread message is at least as old as its hold.
Input from an identity registered with any other engine waits, so a new agent engine must join that list before its input is treated as direct.
A conversation without a hold, and a stored time that cannot be read, are due: the rule fails toward delivering.
New arrivals do not move the oldest message, so steady input cannot postpone a batch, and everything that arrived meanwhile leaves in that batch.
Among due conversations those without a hold or with direct input are claimed first, then the one whose unread input is oldest.
Each poll claims one conversation, so held input can wait longer than its hold behind steady unheld input.
Due is computed from the controller's clock when a connector polls; a poll that finds nothing due records its observation and claims nothing.
Setting a hold leaves the route generation alone, so a delivery in flight stays current and reassignment or a successor's binding keeps the hold.
Pending input reports `due_at` while it is held, and a blocking attempt is reported beside it.
Each attempt in the snapshot and in a delivery read carries a `label`, its display wording, and a `note` of `paused`, `unread`, `read`, `acknowledged` or `none`; an attempt left uncertain or submitted on a replaced route is labelled stale.
A batch holds at most fifty messages, oldest first.
A delivery read of a task conversation returns every comment.
A read of any other conversation returns its first comment, marked as the standing instruction, the selected messages and up to twenty comments before them, with the numbers of earlier and later comments not shown.
Its receipt instruction says that the batch is to be considered together, that automated sources report observations and not the commander's instructions, and that the conversation's coverage describes more than was shown.
A rollback from schema 9 needs the backup taken before the upgrade, because the earlier build refuses the store.
An urgent claim does not carry another conversation's held input, input cannot reach a receiver inside a turn, and no message supersedes another.

## Terminal connector

`delivery pane` serves the original delivery shape: a CLI left open in a tmux pane receives typed input.
The engine-specific part is one [screen reader](pane.rs); claim, uncertainty, receipt and recovery are the controller rules above.
At start it resolves the operator's target once to tmux's own pane id and the pane's foreground program, and refuses a shell.
Every later call addresses that id, and a closed pane or a different foreground program is an unavailable observation, so a renumbered window, a changed focus or a CLI that exited to its shell cannot redirect typing.
It reads a styled capture of the pane and reports idle only for an empty input prompt at the foot of a screen that shows neither work in progress nor a question and did not change between two reads.
Dim placeholder text and the blank cursor cell are not input; any other text on the input line is a person's draft, and a draft, a dialog, a running turn, a pane in tmux copy mode and an unrecognized screen all leave input pending.
After the claim it reads the screen again, loads the notification as one line into a named buffer, pastes it as a bracketed paste, and sends Enter as a separate key only when the input line now shows text, because a CLI can ignore an Enter that arrives inside a paste and a paste can go unseen.
Acceptance is recorded with the pane and process identity once the text has left the input line.
Every failure after the claim is uncertain, names the step reached, and is never typed again, including a failure before anything was typed.
Screen observation and typing are not atomic: a keystroke between them joins the same input line, and the provider owns that ordering.
The pane names a terminal, not a provider session; the binding between the two is an operator assertion that this adapter does not verify beyond the program name.
A draft that starts on a continuation line under an empty first line is not recognized.
Over SSH each tmux call is one quoted remote command with a five-second connection limit and a ten-second run limit; an unreachable host is an unavailable observation.
The SSH path is implemented and undemonstrated: the notification names the connector host's executable, endpoint and credential path, which the remote host must also provide.
The connector serves engines whose screens have been checked, currently Codex and Claude Code, and it checks the registered engine label, not the program in the pane.

## Reading and recovery

The notification contains a delivery identity and a read-only ac command, without copying comment text into executable instructions.
The read returns the exact batch and its digest, the current conversation, current task basis, and an acknowledgement command when applicable.
The model reads that tool result before explicitly acknowledging the batch.
Fetching alone changes nothing; a receipt is the intended authenticated session's reading assertion, not proof of comprehension, work completion or knowledge incorporation.
Receipt checks current routing and acknowledges only the selected messages.
Later input remains eligible for another batch; stale routing acknowledges none.

Submission observations can arrive after receipt or route closure without undoing that stronger state.
An interrupted attempt can receive its acknowledgement later without resending.
Deliberate retry requires current manage authority and separate non-submission and quiescence evidence, each with a reference and observation.
The old sender and any in-flight effect must be permanently unable to submit.
An elapsed timeout, missing transcript, stopped process or closed socket alone cannot establish both assertions.
The schema records operator assertions; it does not prove their truth.
A late acceptance contradicting recovery evidence is retained visibly and blocks further batches for the current route.

Business authority, task generation and sortie checks remain in the [workspace contract](<../Workspace Contract.md>).
A wake adds no authority.
No claim of exactly-once business execution or eventual delivery through an unavailable provider is made.

## Persistence and verification

Schema 5 adds delivery attempts, command receipts and connector observations without rewriting schema-4 rows.
Idle polling updates one observation per session rather than growing an idle command ledger.
The controller retains its existing writer lock and commits delivery decisions through the same authenticated HTTP boundary.
Restore the consistent prior store and matching release when rolling back a schema upgrade.

The transition, batch-exclusion, due and reading rules are translated from their Lean definitions and compared with them over every input by the workspace's single rule comparison.
The availability predicate is also generated and compared across all four observations.
The bounded model checks one batch's crash, delayed sender, reassignment and receipt orderings; its operator assertions are assumptions and its submission action does not model late-result preservation.
Lean and direct evaluation cover preservation of received and stale states after late submission observations.
A process test drives the terminal connector through stand-in `ssh` and `tmux` commands: a draft leaves input pending, an empty prompt receives one bracketed paste and a separate Enter with the target quoted through the remote shell, and an unacknowledged batch is not typed again.
[HTTP process tests](../command_test/delivery.rs) cover competing claims, claim replay, wrong identity, stale routing, later input, read-before-ack and recovery evidence.
Synthetic provider fixtures establish adapter behavior, not a live model's receipt.
The earlier failed operating windows remain closed; this observation does not establish successor takeover or sustained company autonomy.
The [operations guide](../../../../../web/Workspace.md) owns setup and recovery commands.
