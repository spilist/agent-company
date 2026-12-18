The conversation workspace implements the accepted [company redesign](<Conversation Company.md>) through existing CLI execution, source records and a shared board projection.
The consumer outcome is an ordinary utterance becoming visible conversation, agent-owned work and an inspectable result without a request form or per-case operator dispatch.

## Product boundary

The normal browser exposes a persistent text composer, parent whiteboards and conversation post-its, with overview, working and evidence depth.
It does not require the human to write titles, acceptance fields, provider identifiers, grants or publication metadata.
The initial main board exists as a view even before any messages or goals exist.
Every new post-it creates a distinct thread under its selected stable target; there may be many threads under the same target.
Existing task thread IDs and all old records remain unchanged.

Agent-authored frames supply readable titles, summaries, the next condition and explicit attention ownership against an exact thread basis.
A later message makes a frame visibly stale; a summary never conceals new input or changes the original message.
Frame presentation also checks journal changes to its target, explicit task/mission links and interpreted work, including the work's mission.
A relevant journal receipt recorded at or after the frame makes its interpretation and next condition visibly earlier, even when the conversation basis is unchanged; equal or unreadable timestamps cannot establish that the frame considered that change.
Unrelated work does not invalidate the frame, and a later interpretation can become current after the agent rereads the changed context.
This uses existing journal evidence for display and does not change authorization, publication checks or consumer acceptance.
Board arrangement, zoom, selection and draft text are local view state; they cannot confer authority, reparent source messages or mark work complete.
Acknowledging a submitted message clears only its unchanged draft; text or attachments added while awaiting that receipt survive the response and reload.
Goals and work remain the existing journal objects; agent commands link their interpretation back to the original thread and considered basis.
An ordinary discussion does not manufacture a task.

Questions are explicit assistant proposals in the conversation, with a named respondent, alternatives and an immutable subject.
An inline choice or written response preserves an actor-derived message bound to that subject: commander answers are user-origin and registered-session answers remain assistant-origin.
Answering records the response; it does not itself publish knowledge, execute arbitrary commands or imply acceptance of unrelated work.
An answered, superseded or changed question cannot accept another decision through an old UI.
The agent interprets free conversation and uses the existing authenticated operations for actual authorized work.

Thread and wiki modes share sources; adopted conclusions, unresolved input, current agent interpretation and actual consumer assessments stay distinct.
The first implementation compares the existing native-CLI and Markdown workflow before adding a second knowledge engine.
Canonical authored knowledge may be reused by reference with a new coverage-bound frame and retained explanation that its body did not change; that frame is not a new policy adoption or an assertion that the legacy publication is current.
Changed policy still requires the existing reviewed adoption boundary, and all consumers must see outstanding input before relying on it.
New knowledge semantics are warranted only by an observed limitation of this simpler path.

## Main and standing authority

A commission is an explicit source-backed standing delegation for a stable role, initially main.
It names a finite set of already registered real provider sessions, capabilities, scope and rationale; at most one session is bound to that role at a time.
This is the smallest local lifecycle envelope: it authorizes bounded replacement among enrolled sessions, not arbitrary host, account or provider creation.
Only the commander creates or revokes a commission, and session enrollment remains an explicit initial administration action.
Neither a role label nor registration grants business authority.

An authenticated enrolled successor or current owner may bind a permitted session using the commission's expected generation and retained reason/evidence.
The transaction checks the original active commission, increments its generation, fences the prior binding and reroutes main-owned conversations while preserving their identities and pending messages.
Concurrent bindings have one winner; a lost response replays the same receipt rather than creating a new binding.
The commission permits replacement within this exact enrolled set; a replacement outside it needs a separate authorized change.
An explicit per-thread receiver remains distinct from main routing and is not changed by main replacement.
Main-routing provenance is stored separately from the effective receiver; matching a session ID is never sufficient to infer it.
New conversations without an explicit receiver follow main, except a session board naturally addresses that session; historical routes remain unchanged.

Commission authority records its original commission ID and binding generation in each effect's authority evidence.
Every new authorized mutation checks current membership, capability and scope; revocation applies across all bindings.
An old session cannot act under the replaced generation, and an old prepared publication cannot be legalized with its successor's authority.
The successor must reconstruct and reconcile unfinished responsibilities, but cannot convert uncertain submission into permission to repeat an effect.
Rerouting does not transfer a journal sortie: the successor inspects retained work and uncertain effects, uses an authorized requirement revision to fence the old sortie, then makes a fresh claim with the current basis.
The old sortie, reports and effects remain retrievable; a delayed report against its old basis is rejected.
An explicit scoped reconciliation command resolves a prepared publication without the original publisher's credential.
It checks the original publisher, authority and generation and preserves the original receipt and existing file bytes; an invalid old binding can make the attempt terminally superseded but cannot permit a write or adoption.
Once terminal reconciliation removes the pending barrier, the successor can prepare a new proposal under its own current authority.
Existing direct session grants retain their historical semantics and are not silently migrated into commissions.

The connector still talks to the actual provider's native delivery boundary.
Receiving or answering a message never implies that a task was completed or that the human accepted a result.
The provider may be unavailable; the board shows preserved pending input and the last actual observation.
Installed autonomous conversation must be observed with a real enrolled CLI, not a fixture that invents a reply.

## Agent interpretation and work

The new commands extend the existing workspace protocol and are derived from the Lean workspace definition.
A frame or proposed question requires manage authority and the exact current thread basis/coverage.
Mission interpretation requires create authority, the exact originating thread basis and a preserved user source in that conversation or the original creation delegation.
Revising an existing mission also requires manage authority on that mission; creating related work requires create authority on the destination mission.
Creating related work names the current mission revision, consumer, requirements, receiver and source thread; the agent supplies these fields.
These changes append the existing journal and immutable interpretation links rather than building another task store.
Old interpretation records remain retrievable after correction.

Only the intended respondent may answer a question, with its exact question identity and coverage.
Creating a question appends its assistant proposal to the conversation and retains the post-question basis required by the response.
New unrelated conversation threads do not invalidate it; a new message in its own thread requires re-reading before a bound response.
General comments remain permitted when a bound question has become stale.
The API rejects spoofed actor fields and all ordinary clients use the same controller.

The lifecycle and interpretation predicates must have positive delegated witnesses as well as rejection cases.
The runtime must prove its input assembly at the authenticated HTTP boundary with deliberately broken variants; generated agreement alone is insufficient.

## Attention and continuation

Frames can identify owner, main or commander attention and explain the next condition; they are recorded interpretations with visible currency, not implicit grants.
One shared question can reference multiple affected responsibilities without copying its answer into independent decisions.
The overview exposes its affected count and opens an inspectable list of each identity, observed context and board; interpretation links use the same navigation.
Independent choices remain separate, and filters report omitted work.
Attention membership comes from the current respondent and the holder of the [judging seat](<../../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>), independently of display wording, so a reported result awaiting the human remains in the human's attention view.
The main operating instructions enforce attention-aware admission: resolve routine matters locally, escalate cross-owner conflicts, and preserve visible waiting when reserved choices exceed the available attention.
This implementation does not claim a proven autonomous priority optimizer or a measured 100x gain.

## Qualification

Observe cold start by sending only text, then an actual CLI reply and agent-created goal/work linked to the original message.
Open two threads under one parent, correct one interpretation, and verify both source identity and unaffected sibling state.
Observe several boards together, all three semantic depths, desktop/mobile, stable navigation, drafts, disconnect and lost-response replay.
Reject the original form-driven journey as a negative product control.

Observe a current and then stale question through the browser, including a new message between display and answer.
Observe publication/review evidence through the new thread/wiki view without weakening original currentness checks.
Use two enrolled actual sessions to replace main after the old coordinator exits with an already-claimed task; observe successor reconstruction, authorized revision and a fresh claim without operator redispatch, reject the old owner's delayed report, and observe useful continuation and then refusal after revocation.
Preserve old delivery uncertainty and publication authority, and challenge the role-generation fact assembly with a failing control.
Exercise pending publication both before and after file creation: the unavailable old publisher is replaced, the successor reconciles the attempt to a terminal state without the old credential, and a new valid publication proceeds.
Reject using a registered session's answer as preserved human intent or human acceptance.

Use a real ac improvement as initial authorized work, retain the named technical assessment separately from human acceptance, and make the installed result directly inspectable by the operator.
Compare canonical-document reuse and unchanged body bytes after a no-change explanation; keep the scope of that observation narrower than a new knowledge-adoption protocol.
The 100-responsibility shared-cause scenario is a synthetic attention/fanout stress observation and cannot establish actual 100x productivity.
General multi-product performance and a second-product consumer result remain separately observable claims.
The [frozen pilot protocol](<Conversation Company Pilot.md>) defines the eligible next case, outcome unit, baseline, decision owner, intervention accounting, resource envelope and stop condition before installed execution.
Qualification requires an independently selected new real eligible input after the initial result under the same standing goal, with no operator-created next task or instruction selecting its next step.

Migration must preserve every old row and persistent file, migrate the target uniqueness restriction without broken foreign keys, and retain the previous release with a tested complete-store restore.
Review the exact implementation and installed observations independently before merging and expose an actual HTTPS browser result at the existing workspace URL.
