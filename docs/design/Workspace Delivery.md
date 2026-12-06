The next delivery slice connects persisted workspace input to an already-running local Codex session and records its authenticated receipt.
The implemented [delivery contract](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) and [qualification record](<Workspace Delivery Qualification.md>) own the runtime boundary and observed scope of this result in the [roadmap](../Roadmap.md#smallest-company).
It builds on the [live CLI qualification](<Live CLI Delivery Qualification.md>) and existing [workspace](<../../crates/ac-cli/src/workspace/Workspace Contract.md>).
Implementation is tracked in [issue 28](https://github.com/spilist/agent-company/issues/28); the [independent specification review](<reviews/Workspace Delivery Specification.md>) retains the initial block and its dispositions.
It does not replace the earlier runtime or claim that a wake grants authority, starts a separate turn, completes work, or incorporates an opinion into a conclusion.

## Consumer outcome

A participant posts a request or comment to a conversation assigned to an enrolled, already-running Codex session.
Without keyboard input, that same provider session receives a notification, reads the current conversation through ac, and records receipt.
The shared workspace distinguishes input awaiting delivery, submission accepted by the provider, receipt by the authenticated session, stale routing, and an uncertain attempt.
An unsent terminal draft and an interactive approval remain untouched.

Implement one local Codex path first.
Claude's native channel has independently started a response in an isolated live CLI, but its production adapter, SSH, scheduling, stable-main handoff, and legacy-trigger retirement remain subsequent work.
The existing main role and installed legacy runtime are not rebound by this slice.

## Transport choice

Use the existing orchestration's native `turn/start` path with an explicit local Unix app-server endpoint and the registered provider session UUID.
Do not resolve a mutable display name, start a second conversation, resume an unloaded session, alter its model or permissions, or send terminal keystrokes.
Require a matching, loaded thread at that endpoint before attempting delivery; unavailable authentication or an unsupported provider API is a pending condition.
The adapter must query the provider over its native app-server protocol rather than infer availability from the terminal display.
The endpoint carries JSON-RPC over WebSocket; use the maintained Tungstenite implementation for framing rather than inventing a socket protocol.
Keep preflight and turn submission on the same connection, and bound reads, message sizes, and timeouts.
Only an observed idle session permits a new claim; busy, question and unavailable sessions retain their input for a later tool poll.

The installed Codex 0.174.0 source at `9f2b87495bf979f6c1953cf00c98143981664914` exposes `thread/read`, `thread/queue/add`, and thread-scoped queued submissions.
The queue implementation inserts a fresh queue row on every call; `clientUserMessageId` is payload metadata, not an idempotency constraint.
Consequently an uncertain native submission must not be retried automatically.
The initial implementation used that queue for idle sessions too, but the [recovery attempt](<Conversation Pilot Recovery Qualification.md>) observed queued input remain unstarted after interruption.
The direct-start correction follows `main_codex.py`'s existing `dispatch_comment` and `start_turn` operations instead of introducing a queue-restart supervisor.
Already submitted or uncertain attempts retain their original state and are never converted into another direct submission.
Provider acceptance alone does not prove that a model saw the message.
The [initial native observations](evidence/2026-12-05-native-queue.json) preserve the isolated session identities and results; they do not qualify the ac adapter.

Existing tmux/SSH and noninteractive execution remain usable mechanisms with different conversation and input boundaries.
An actual tmux injection into the retained interactive receiver completed a source diagnosis in the same process; that observation is separate from the installed connector's fresh-message acceptance criterion.
The local connector uses the native direct-start path to preserve the existing thread without editing its terminal composer.
Building an interchangeable transport framework now would add an unqualified mechanism inventory; keep the local provider adapter small and explicit.

## Ownership and identity

The workspace controller owns delivery selection and durable state in the journal database.
A local connector owns only observation of the explicit native endpoint and submission of a notification.
It uses the existing private session credential and authenticated HTTP boundary; it never opens the workspace database or assumes commander's authority.
Running a connector is explicit enrollment for that session, with the registered provider UUID checked on every claim.
Registration alone does not imply liveness or enrollment.
The connector can be run under a user service; restart does not create a new session identity or change a previous attempt.
The shared view shows the connector's last observation and time, rather than treating a heartbeat as proof of current liveness.
An observed native approval or user-input question leaves input pending; the adapter never answers it.

Each delivery identifies its workspace session, immutable provider UUID, conversation, routing generation, and exact ordered set of previously unacknowledged messages from other actors.
The selection includes message IDs and source digests; the notification carries the delivery ID and instructions to fetch its content, not executable instructions copied from a comment.
The server selects a finite prefix under the same transaction that records the attempt.
Messages appended later remain eligible for the next delivery.
Acknowledgements written by another mechanism remain valid input receipts; receipt is distinct from knowledge coverage and technical assessment.

The server permits only one unresolved delivery per session, conversation, and routing generation.
Two connectors may race, but only one can obtain permission to submit that batch.
Different conversations can make independent progress.
Reassignment changes the generation and fences the old batch; old attempts remain inspectable.
No delivery operation changes a task's executor, grant, report, or assessment.

## Attempt and recovery

The controller records `uncertain` before issuing one permission to perform external I/O.
That state means the native effect might or might not have happened, including a crash before the connector sends anything.
A claim replay returns the retained record without permission to send again.
The connector does not retry a claim whose HTTP result was lost, and restarting it never reuses a past permission.
An acknowledged native result moves the attempt to `submitted` and records its provider turn ID; historical queue submission IDs remain unchanged.
A result arriving after receiver acknowledgement or route closure records the native identity without undoing the stronger receipt or stale state.
A late acceptance contradicting a retry assertion remains visible as a recovery conflict; it is not silently discarded.
A timeout, process loss, ambiguous response, or controller restart preserves `uncertain`; absence from a transcript is not evidence of non-submission.

The generated delivery rules govern begin, submitted, receive, stale-route invalidation, and deliberate retry.
Only the authenticated intended session can report submission or receipt.
A receipt after routing changed closes the old attempt as `stale` and acknowledges no messages.
A read-only delivery fetch first returns the exact selected messages, their batch digest, and the current conversation and task basis, including later input.
Only after reading that tool result does the receiver explicitly acknowledge the delivery ID and digest.
The connector does not acknowledge on the model's behalf; successful HTTP response delivery alone is not a model-read receipt.
A current acknowledgement marks only the selected messages received.
A lost read response changes nothing; a lost acknowledgement response can be retried idempotently.
This receipt is the authenticated receiver's assertion that it read the batch, not cryptographic evidence of model comprehension.
The receiver must use current bases for any work; the existing authority and journal guards remain authoritative.

An uncertain attempt can later receive a native submission observation or the receiver's receipt without resending.
An actor with existing manage authority for the conversation may explicitly authorize a retry only after establishing both definitive non-submission and permanent quiescence of the old sender's permission and any in-flight native effect.
Require a separate nonblank evidence reference and observation for each assertion; a paused claimant remains capable of submitting and does not satisfy quiescence.
Stopping the connector or closing its socket alone does not establish non-submission of already-buffered work.
This is a recorded operator assertion, not a proof produced by the JSON schema.
The original attempt and resolution are retained; a subsequent attempt gets a new identity.
Never infer non-submission from elapsed time, a missing response, a disconnected socket, or an empty transcript alone.
If non-submission cannot be established, leave the attempt uncertain and show the actor and observation needed for recovery.
This contract does not promise exactly-once business execution or eventual delivery through an unavailable provider.

## Authentication and local configuration

Only a registered session credential can poll its own delivery queue, and its provider identity must match the registry.
Neither the HTTP body nor a connector argument can select another workspace actor.
The credential is read from its private file; the notification includes the file path needed for receipt, never its contents.
Provider endpoint and executable configuration belong to the explicit local connector command, not a workspace comment or browser-supplied executable string.
Accept only a local Unix endpoint in this slice; do not silently fall back to a default daemon, SSH, direct database writes, or a different provider.
The OS account remains trusted, matching the existing workspace credential boundary.

## Verification before shipment

Prove that a new native attempt requires current routing and the intended identity; a submitted or uncertain attempt cannot begin again; receipt cannot acknowledge a stale generation; and retry requires authority plus separate non-submission and quiescence assertions.
Derive the executable predicates from that definition, and model the crash windows around native submission and database receipt.
The model must distinguish permission to submit, provider acceptance, and receiver observation.
It does not prove the native CLI implementation, operator evidence, or model compliance.
The current Lean definition proves the named transition properties; the bounded one-batch model explores 30 states with two invariants.
Removing the begin-state check produces a duplicate native acceptance, and removing the receive-routing check produces a stale acknowledgement.
Those negative probes qualify the chosen model checks; separate Rust fact-assembly mutations and HTTP observations qualify the adapter in the qualification record.

At the actual HTTP and process boundaries, qualify concurrent connectors, lost claim responses, crash before and after provider acceptance, identical request replay, wrong credentials, changed routing, new comments during a flight, a paused old claimant during attempted recovery, and recovery without automatic duplicate submission.
Deliberately remove the uncertain-state or routing guard and require the corresponding negative checks to fail.
Preserve schema-4 journal, conversation, grant, publication, and acknowledgement records during migration; qualify restoration with the previous installed release.

With the real installed CLI, observe two separate workspace inputs and autonomous receipts in the same provider session and terminal process.
Observe a busy session, an occupied draft, and a pending native question without modifying or answering the question through the delivery adapter.
Count provider messages by delivery identity and distinguish queued, seen, and completed evidence.
Confirm desktop and mobile presentation of pending, submitted, received, uncertain, and stale states.
Publish the tested source revision, installed service configuration, recovery observation, and remaining limits with the shipment review.
