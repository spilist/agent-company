Local Codex delivery turns persisted workspace input into a native queue notification and a separate authenticated receipt.
The [design](<../../../../../docs/design/Workspace Delivery.md>) records alternatives and the [specification review](<../../../../../docs/design/reviews/Workspace Delivery Specification.md>) retains the original blocks and repair passes.
The [Lean definition](../../journal/spec/Delivery.lean) generates transition and batch-exclusion predicates; `ac workspace rules` renders their reference.

## Controller and connector

The controller selects immutable message IDs and digests from another actor's unacknowledged input, under the assigned session and current route generation.
The database transaction records uncertainty before returning one permission to send.
A replay returns the original claim without another permission; a lost claim response is not retried by the connector.
An unresolved current batch blocks another batch for that route, while other conversations progress independently.
Existing authenticated message acknowledgements allow later input to progress without asserting that this particular native notification was received.
Old notifications expose that distinction and must not execute an already acknowledged batch again.

The local connector uses its private session credential and an explicit Unix endpoint.
It queries the exact registered provider identity, loaded status and native authentication observation over WebSocket, then submits through the same connection.
It uses Tungstenite 0.30.0 with bounded frames, messages and request timeouts.
Native queue insertion is not idempotent, so an uncertain send is never repeated automatically.
The connector does not resume a session, alter its model, answer a question, edit a composer or open the workspace database.
Its last observation and timestamp are evidence of a check, not proof of current liveness.

## Reading and recovery

The notification contains a delivery identity and a read-only ac command, without copying comment text into executable instructions.
The read returns the exact batch and its digest, the current conversation, current task basis, and an acknowledgement command when applicable.
The model reads that tool result before explicitly acknowledging the batch.
Fetching alone changes nothing; a receipt is the intended authenticated session's reading assertion, not proof of comprehension, work completion or knowledge incorporation.
Receipt checks current routing and acknowledges only the selected messages.
Later input remains eligible for another batch; stale routing acknowledges none.

Native submission observations can arrive after receipt or route closure without undoing that stronger state.
An interrupted attempt can receive its acknowledgement later without resending.
Deliberate retry requires current manage authority and separate non-submission and quiescence evidence, each with a reference and observation.
The old sender and any in-flight native effect must be permanently unable to submit.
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

Exhaustive differential checks compare all transition and batch-exclusion inputs with Lean.
The bounded model checks one batch's crash, delayed sender, reassignment and receipt orderings; its operator assertions are assumptions and its submission action does not model late-result preservation.
Lean and direct evaluation cover preservation of received and stale states after late submission observations.
[HTTP and native-protocol process tests](command_test.rs) cover competing claims, lost claim bodies, provider acceptance with a lost response, restart, wrong identity, stale routing, later input, read-before-ack and recovery evidence.
Synthetic provider fixtures establish adapter behavior, not a live model's receipt.
The [operations guide](../../../../../web/Workspace.md) owns setup and recovery commands.
