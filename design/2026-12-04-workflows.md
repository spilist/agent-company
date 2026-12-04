The initial workflow design explored how parallel conversations and execution could preserve source messages, ownership, authority, and evidence.
These are implementation hypotheses beneath the [accepted decisions](../docs/decisions.md), not claims that the runtime already exists.

## Conversation lifecycle

A conversation attaches to a stable target, such as a goal, document section, session, or main role.
Persist the original before acknowledging receipt, then attach processing coverage and the relevant decision revisions.
An existing owner continues the conversation when possible; otherwise an eligible session claims it.

The owner receives intent, authority, sources, accepted decisions, and changes since the previous read.
Replies stay in the original thread; questions requiring human judgment appear in the operator's view.
A resolution identifies its covered messages, evidence, conclusion, and remaining uncertainty.
Adoption rechecks authority, applicability, and base revisions before publishing knowledge and notifying affected work.

Preserve a proposal when its assumptions conflict with newer state rather than overwriting the accepted decision.
Messages arriving during resolution remain visibly unprocessed unless included in that resolution's coverage.
Received, assigned, answered, summarized, and adopted are distinct states.

## Conflicts and handoff

If conversations A and B both read decision revision 4, A's adoption of revision 5 invalidates B's unchanged base.
Preserve B's proposal and expose what changed so it can be reconsidered.
Changes to different files may still conflict semantically; affected contract IDs help reveal this without claiming to detect every semantic conflict.

A conversation owner is independent of the provider session lifetime.
Handoff includes source references, accepted facts, rejected alternatives, current questions, read revisions, and unfinished external effects.
A summary helps locate evidence but does not replace the original.
Provider forks are optional capabilities, not a requirement to copy all main-session context.

The main role points to one assigned session and generation.
Manual reassignment delivers goals, decisions, pending questions, and unfinished responsibilities to the new owner.
The stable target retains conversations, and delivery failures preserve pending messages.
A late response from the previous owner cannot complete the new owner's assignment.
Controller failure requires service recovery separately from changing the main assignment.

## Work execution

Machine observations identify available executors, resources, accounts, and required capabilities.
Eligible work follows the goal's priorities, dependencies, authority, and resource reservations.
Atomic claims create an attempt and generation before execution in an isolated worktree and session.
Submit artifacts and evidence against the same revision, then complete the required review, integration, delivery, and consumer acceptance.

A model judges value and ambiguity; deterministic code handles readiness, ownership, authority, and reservations.
No useful candidate can mean no model wake.
Blocked and unobservable results record reasons and resumption conditions rather than appearing successful.

Verification follows owned units and declared dependencies, including specification, generator, and consumer relationships.
Ambiguous impact broadens checks; repeated selector exceptions indicate a structural problem.
The [admission decision](../docs/adr/0004-issue-admission-and-structure.md) owns formal issue registration requirements.

## Durability and effects

Check attempt and generation when accepting results after lease expiry, cancellation, or reassignment.
That check cannot undo an external write already performed.
Track effect identity, intent, target, and observed outcome, reusing provider idempotency where available.
Reconcile uncertain effects instead of cloning them into fresh work.

File publication and ledger commit are separate durability boundaries.
Connect content hash, intended revision, adoption, and pending notification so interruption can be recovered without inventing a completed operation.
A notification failure does not erase adoption, and writing a file alone does not adopt policy.
Direct edits can be validated and indexed separately from operational adoption.

Watch events are change hints; rescan and revision checks address missed or duplicated events.
Git push and filesystem synchronization do not serve as a multi-host ownership protocol.
Detailed file layout and transaction boundaries remain to be tested with a small implementation.

## Shared views

Human and agent queries select the same objects, revision range, and evidence.
Expose knowledge revision, execution cursor, and resource observation time rather than implying simultaneous updates across all sources.
A mutation based on an old snapshot rechecks current state.
Truncation reports omitted scope and continuation, and must not hide authority or material conflicts.

The operator sees goals, shared commitments, conversation boards, and progressive disclosure.
Agent views compress the same sources for the needed decision.
The inbox and wiki are projections of existing records rather than duplicate stores.
Read receipts do not grant authority or establish agreement.

## Host and terminal boundaries

Connect provider sessions, terminal sessions, and attempts explicitly.
Record machine instructions and operator messages with their source and order; terminal bytes are not all wiki messages.
Log observations retain identity, offsets, and rotation information so reconnection can identify gaps.
Execution continues on the host, and returning views recover through snapshots and cursors.
A mobile worker is not the execution owner.

The [roadmap](../docs/roadmap.md) owns file viewing, terminal integration, and mobile keyboard work.

## Failure models

| Failure | Formal concern | Real boundary |
|---|---|---|
| Concurrent claim | One owner and generation ordering | Storage transaction and competing executors |
| Late completion after cancellation | Cancellation remains effective | Result submission |
| Adoption from old evidence | Read/write revision relationship | Decision API and persistence |
| New message during resolution | Covered versus pending messages | Message and resolution race |
| Interruption around persistence | Recoverable intermediate states | File write, commit, notification |
| Repeated uncertain effect | Delivery and effect uncertainty | External mutation adapter |
| Permanent waiting after recovery | Progress under explicit fairness assumptions | Wake, retry, rescan |
| Acceptance from partial or stale checks | Evidence scope and revision | Review, CI, consumer observation |

Use deliberately broken variants to confirm that forbidden states are detectable.
Distinguish model scope, theorem assumptions, generator trust, and remaining runtime checks.

## Improvement loop

Collect successful results and friction, then compare a bounded experiment against a baseline and a consumer outcome.
Separate incidents, goals, and time periods across learning and evaluation data.
An experiment cannot silently weaken its own evaluation criteria, authority boundaries, or core principles.
Retain improvements with evidence of value and cost; remove ineffective machinery.
