Muse's local peer-message path is a candidate provider adapter for the [shared interactive runtime](<Interactive Runtime Migration.md>), not yet an installed ac delivery path.
It must compose with other providers through shared delivery state, while preserving Muse-specific admission and session semantics.

## Real boundary and consumer result

A participant adds workspace input routed to an existing enrolled Muse CLI in a tmux pane.
The controller records one immutable batch and one permission to attempt delivery, the Muse adapter sends a notification to that exact existing session, and the receiver reads and acknowledges the batch through ac before responding or performing work within existing authority.
The operator can still use the same terminal, and their unsent composer text and approval questions remain intact.
The pending, accepted, received and uncertain states must be visible without presenting an old linked task's Complete state as completion of the new input.

On local Linux, Muse Code `1.4.25-R9361.1` reported an ordinary TUI as `attachable: false`; `attach --stdio` refused with exit 4 while that same process remained alive.
`session-message send --target UUID --json` instead admitted an external message into the existing TUI, and a real Meta-backed model returned the requested marker in the same process.
A separate deterministic echo probe preserved an occupied draft; two identical sends created two distinct message IDs, two admissions and two runs.
An actual approval prompt stayed unanswered when a peer message was admitted to the next-turn queue; that test did not establish eventual delivery after approval.
A busy echo turn showed the peer message queued, but the receiver was stopped before eventual completion was observed.
A stopped target returned `target_gone` and did not restart a session.
These are bounded local observations, not proofs of concurrent safety, SSH behavior or all provider versions.

An isolated session transcript recorded session metadata and `runtime.session.route_facts`, including PID, tmux socket and pane; its PID matched the observed TUI pane process.
Those historical facts can help enrollment, but are not by themselves proof that a later sender reaches the same live process.
The send receipt reports `verified_linux_registered_process` and exact target session ID, but the experiments have not shown an atomic fence tying that receipt to an enrolled tmux pane incarnation.

## Queue observation

Five further isolated echo probes used the pinned local Muse binary and private temporary XDG and tmux state.
The first did not submit its initial composer draft and therefore did not establish a busy-turn case; the second showed a queued notification but stopped before observing its removal.
In the third, the first turn was active when the peer notification was accepted; after a longer wait, the same session transcript recorded an `inbox_item_drained` event whose message ID and inbox item ID matched its earlier admission and whose target was a later run.
A fourth probe stopped its isolated tmux server after acceptance, resumed the same provider UUID with a different PID, and still showed that notification queued 50 seconds after resumption; no drain event for it appeared in the captured transcript.
In a separate fifth probe, the same interrupted-and-resumed setup showed the queued notification before a new human-like tmux input was entered.
After that distinct input, the captured transcript contained an `inbox_item_drained` event matching the earlier accepted message and item ID, and the echo session responded to the new input.
This manual action is an observation, not a safe automated wake policy or proof that the receiver understood the queued message.
These are observed windows, not proof of eventual delivery, permanent loss or general restart behavior.
The provider's `session-message list --json` returned the same session-only list before, during and after; it did not expose the notification's queue state in these probes.
The retained [private evidence](<reviews/Muse Peer Delivery Specification.md>) binds all five probes, including the unsuccessful first attempt.
This single local log observation suggests a way to correlate queue removal, but does not establish log completeness, durability, authentication, behavior after restart or receiver comprehension.
In particular, it is not yet an authoritative release signal for the shared admission slot.

## Shared ownership and adapter boundary

The shared controller owns source messages, occurrence identity, route generation, one-shot submission permission, uncertainty, explicit receiver acknowledgement and authority.
It must not infer that provider acceptance means a model read or completed the work.
The connector owns a configured provider-specific adapter and reports observed facts, not authority; browser input cannot choose an executable, endpoint or shell command.
Provider kind, binary version, host and transport must match enrollment, and unsupported combinations remain visibly unavailable without selecting a different provider or mode.

Codex's current adapter starts only an observed idle native turn; its status and behavior remain unchanged.
Muse peer admission can accept into a provider queue while a turn or approval is active, so it must not report that the session is idle merely to reuse the Codex guard.
Represent queue admission as its own capability and observation, with generated finite rules that grant only a single external send per current route and immutable batch.
Submitted means the provider accepted a notification and may still be queued; receipt means the authenticated receiver actually read and acknowledged the selected batch.
Do not claim eventual delivery, answer a pending approval, submit terminal input or infer that a queued notification is a completed turn.
Any persisted status or schema evolution must protect existing data and explicitly fence previous binaries; a new enum that old readers cannot decode cannot silently reuse schema 7.

Use a locally configured exact executable and argument vector with the selected provider UUID; pass notification content over stdin rather than through a shell.
A successful process exit alone is insufficient: validate the structured response, exact target identity, target verification and admission receipt before recording the provider's message ID.
A rejected, timed-out, malformed or lost result cannot be guessed as delivered or definitely unsent.
Retain uncertainty before the one external effect and never automatically resend after a possible submission, even if the adapter or controller restarts.
A late receiver acknowledgement may reconcile uncertainty through existing rules; a retry requires explicit non-submission and permanent sender-quiescence evidence.
A duplicate notification is a distinct admission in the observed provider; a prompt to deduplicate is not a fence on arbitrary external work.
Ac-owned effects must recheck current authority, the existing task generation and the source delivery's route and incarnation generation at their effect boundary.
An unchanged conversation basis or a return to the same actor after A → B → A does not make an old delivery current.
Uncertain external effects remain uncertain.

## Isolated increment and production gate

The first increment is delivery to an already-running interactive Muse process in an isolated local test workspace.
It does not transfer a real event or legacy trigger, does not spawn a noninteractive run, and does not claim a shared execution-mode fence is implemented.
The existing authorized noninteractive path remains selectable; before the same real occurrence can enter both modes, both must atomically acquire the same durable occurrence and generation ownership, including concurrent admission and uncertain-effect recovery.
Distinct occurrences remain independently eligible.
If a legacy writer or mode cannot participate in that fence, quiesce and reconcile it before reassignment, or leave the new route unavailable.

A process UUID is not a process incarnation: an observed Muse restart kept the UUID, changed the PID, and accepted an old-target send.
Record the host identity, boot and process start identity, provider session, tmux server and pane, executable digest, provider build and adapter version as enrollment evidence.
An effect-boundary mechanism must either bind the actual send to that incarnation or prevent every replacement and resumption of the target, including human or provider-initiated restart, until every old sender and in-flight request is quiescent.
A controller route lock alone cannot prevent an independently restarted provider from reusing its UUID.
A preflight check or a receipt checked after sending can detect a race but cannot undo it.
Until one of those mechanisms is demonstrated, ac-to-Muse production delivery is unavailable rather than silently falling back to UUID-only sending.
The provider launcher can update or re-execute another binary: pin and verify the actual sender and target build, reject drift, bound subprocess duration and output, and retain ambiguous effects.

The shared controller must atomically own at most one unresolved admission per provider process incarnation across all conversations, ac session aliases and execution modes.
Identity enrollment must reject or reconcile aliases that name the same incarnation; per-thread locks alone do not provide this boundary.
The admission backlog is bounded to one unresolved provider notification for the incarnation; additional source messages stay durable in their own conversations and display the blocker.
Among eligible conversations, select the next after a persisted round-robin cursor in stable conversation-ID order, then take that conversation's oldest eligible occurrence by controller sequence; advance the cursor only after durable claim.
An uncertain admission blocks all aliases for that incarnation until reconciled, so fairness applies only among eligible, unblocked conversations and does not manufacture permission to resend.
A crash or lease expiry must not turn an unresolved effect into permission for a new sender.
A receiver acknowledgement establishes its read assertion but does not establish that a previously permitted sender or request has stopped.
Keep the incarnation send slot fenced until that sender and any in-flight request have completed or are proven quiescent, even when the batch is already acknowledged; any retry additionally requires explicit non-submission.
Separately track a provider-accepted notification until authoritative provider evidence identifies it as removed from the native queue, or the old target and its queue are retired and reconciled.
A separate batch acknowledgement or sender exit does not establish queue removal, particularly when acknowledgement precedes acceptance; absent that evidence, the incarnation remains blocked and later input stays durable and waiting.
The isolated prototype may examine how to provide these guarantees but may not promote an unverified fence into production.

The existing workspace schema and already-open browsers are a separate compatibility boundary.
The first prototype must keep new internal provider facts out of the existing public availability enum and use provider-neutral acceptance wording.
Do not map queueability to a fabricated idle, busy, question or unavailable observation; omit an unrepresentable connector observation or use an explicitly neutral compatible projection, without claiming liveness.
Before any incompatible projection or schema is deployed, specify version negotiation or an old-client-compatible projection and exercise an old authenticated tab through upgrade, reconnect and rollback.
Old binaries must not operate on an incompatible upgraded store; retain the existing schema gate and explicit reconciliation on rollback.

The consumer journey is the [input visibility contract](<Input Delivery Visibility.md>): the old work result remains separate from the specific latest input's waiting, accepted, read and separately posted reply states.
An accepted notification, busy observation or queued item is not a reply or evidence of completed work.
Exercise the completed-task/new-comment case, reload and desktop and mobile views against the exact provider path before deployment.

A bounded isolated prototype and its independent specification review may proceed before actual ac-to-Muse delivery has been demonstrated.
Actual delivery, identity, delayed old sender, recovery and installed consumer evidence are promotion requirements, not prerequisites for writing the prototype.
No legacy cutover is implied by the prototype.

## Blocking questions before implementation release

1. Establish how the target session UUID, provider binary, OS process start identity, tmux server and pane incarnation are bound at the actual send boundary, including target exit and restart between observation and submission.
   A point-in-time registry lookup or historical `route_facts` alone does not fence a resumed session or reused PID.
2. Establish how provider queue admission interacts with a pending approval, an active turn, session shutdown, process crash and reconnect, including whether an accepted message can be lost, replayed or redirected.
   The recorded approval and busy probes stop before eventual completion.
3. Define schema, old-client compatibility, adapter selection, permissions and receipt semantics concretely; derive finite ownership and transition rules from Lean and check concurrent claims at the real database and provider boundaries.
   Exercise duplicate aliases, round-robin selection, an uncertain owner, acknowledgement before delayed send, and recovery without automatically releasing its fence.
   Delay a receiver across A → B → A routing and reject its stale ac effect even if actor and conversation basis match again.
4. Demonstrate actual ac input → adapter → receiver `read` → `received` → useful reply in the same real Muse session and pane, with no parent wake, using a new isolated workspace and no production mutation.
   Include duplicate events, unread drafts, approval races, provider replacement, lost send response, safe stop and recovery.
5. Exercise a different provider through the same core before claiming the adapter interface is generally reusable; OpenCode and Claude remain unqualified here.

The existing services and legacy triggers remain active; no provider is migrated and no scheduler is retired by this proposal.


## Evidence and independent review

The retained local probe manifest `muse-peer-probe-manifest.json` has SHA-256 `aa9484456d9b606abb16e214bc5b32d1aee14c8bc10284e5e76aee60149c4c8d` and binds 22 files in the private `provider-runtime-20261206` evidence directory.
The manifest and all 22 file hashes were checked before this revision; the evidence covers the recorded local experiments, not a production adapter.
The additional queue probes are bound by `muse-queue-probe-manifest-v4.json`, SHA-256 `f512c9fd2dc1f2413c2ba97a4dc276bb90be30a104bb6fe238f32a7d3b2af2d9`, covering 65 files and a recorded binary hash.
That hash does not independently attest which bytes executed during the probes.
The [independent review record](<reviews/Muse Peer Delivery Specification.md>) preserves the original blocks and their dispositions.
