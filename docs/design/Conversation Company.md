The operator accepted this conversation-and-whiteboard direction on December 6, 2026 and authorized implementation with an inspectable running result.
The 100x ambition remains a measurable target, not a claim of observed performance.
The design baseline is `3f919aacf4588447a9a0461f5728c4a62e8b1ca5`; the inspected legacy source is [b1fd90c](https://github.com/spilist/agent-company-old/tree/b1fd90c327860022d221605249d894c5d80b7d96).

## Intent and evidence

The user initially requested a software factory plus operating system for a company of agents, with cognitive load for both human and main as the central concern.
The preserved December 4 original explicitly requires every web utterance to be a comment on a parent node, one whiteboard per parent, one post-it per conversation thread, multiple whiteboards visible together, semantic zoom, goals above the boards, and thread/wiki modes over shared evidence.
It also requires real interactive provider CLI sessions, decentralization within intent, and a replaceable main.
On December 6 the user rejected the implemented form-based UI, reaffirmed conversation-first work and whiteboards/post-its, and then explicitly clarified that the current request is comprehensive design, not immediate implementation, and that 100x must be taken seriously.

The source is the user's preserved provider messages at 2026-12-04T10:24:47.290Z and the current corrections at 2026-12-05T21:42:26.597Z and the immediately subsequent 100x clarification.
The selected provider archive remains in the operational store; the [discussion summary](<Initial Design Discussion.md>) preserves the earlier interpretation and the correction below supersedes its narrowed interface direction.
The selected messages are source authority; repository summaries cannot narrow their meaning against the user's current correction.

Slack was read directly through ceal, including the thread: https://corcaai.slack.com/archives/C09EGR5P422/p1796474352286659.
Its stable-document/reuse argument motivates reducing repeated interpretation and update amplification.
Addy Osmani's X article was inaccessible directly; attributed reproductions were read at https://threadnavigator.com/thread/2128026328871952420/ and https://www.techtwitter.com/articles/your-ambition-is-your-agent-s-bottleneck-2128026328871952420.
The essay motivates changing the work and organization when production gets cheaper, and treating verification, selection and abandonment as first-class constraints; its multipliers are thought experiments, not measured performance claims.
The design below is our proposed application, not a claim that either source prescribes this architecture.

## What went wrong

The historical workspace concept page, kept in Git history, already contains parent boards, conversation cards, goal context and thread/wiki views.
The shipped `web/src/routes/+page.svelte` instead centers a task request form with title, acceptance criteria, receiver and consumer, then a list/detail view.
`NewDiscussion.svelte` asks the user to supply logical IDs, observed versions and routing.
The workspace contract and schema allow only one thread per stable target, blocking the original multiple-post-it structure at the data layer too.
The current tests exercise those implemented forms and currentness guards; their green results do not establish the original interaction model.

Legacy source already provides contextual comments, a persistent text/image composer, explicit decision alternatives with free-text replies and revised editions, source-linked promises, and observed session/wake history.
Inspected owners include `analyze/orch-web/src/lib/ui/Composer.svelte`, `DecisionCard.svelte`, `Words.svelte`, `Board.svelte`, `analyze/report_comments_http.py`, and the original operator excerpts in `design/orch-timeline.md`.
The legacy application is not itself the requested unified whiteboard; its working interaction contracts and original requested synthesis are the reuse basis.
This is read-only source examination, not fresh end-to-end qualification of the legacy deployment.

The drift came from using backend command/state shapes as the user workflow and reducing a company outcome to independently qualified component increments.
That was a design choice by the assistant, not an inevitable limit of Svelte, Rust or formal methods.

## The 100x wager

The desired product lets one human sustain a much larger set of useful responsibilities after stating intent and reserved choices once.
An agent company owns continuing outcomes, identifies and tests approaches, completes authorized work, remembers reusable conclusions, and brings back only consequential unresolved decisions and inspectable results.
The user should not become the dispatcher for every task, the context courier between sessions, the editor of every status page or the repeated approver of routine work already delegated.

The 100x claim is a target for accepted useful outcome per active operator minute within a declared resource envelope and comparable quality.
Define the acceptance unit and workload class before measuring; splitting one result into 100 tickets cannot increase it.
For illustration only, reducing 20 minutes of coordination per comparable result to 12 seconds amortized across the work is a 100x change; those are not observed measurements.
Report raw outcome counts, operator time and interruptions, end-to-end time, defects/reverts, inference/tool/CI cost and maintained surface separately.
An approach that spends 100x more compute or hides unresolved work cannot silently claim a 100x efficiency improvement.

Several structural changes can make that ambition plausible, but their hypothesized gains must not be multiplied into a fictional result:
- One standing intent governs many relevant cases without repeated task dispatch.
- One verified reusable judgment serves many later cases within its stated applicability.
- One correction to an owned fact or rule updates its consumers instead of many manually edited copies.
- Many cheap alternative solutions are eliminated before scarce human judgment is used.
- Fixing a recurring failure class can remove future work altogether.

The company is allowed to conclude that work is unnecessary, defer it with a trigger, or delete an unsuccessful experiment.
More agent activity is not itself progress.

## One product through three connected views

The human sees whiteboards and conversations; agents query the same targets, revisions, messages, decisions and evidence; execution uses deterministic authority and effect boundaries.
These are views and responsibilities over existing primitives, not three new ledgers or competing truths.

The top of the human workspace shows current goals, commitments and the small set of decisions that need the human.
Below it, several parent whiteboards remain visible together: a mission, a document/section, a session, main, or a shared commitment.
A post-it is a conversation thread, not a task form and not an arbitrary note copied into a second store.
Multiple threads may attach to one parent; one thread may refer to other targets while retaining a stable home and identity.
Changing a visual arrangement does not silently reassign work, change authority or move the authoritative conversation.

Semantic zoom changes information, not only pixel size:
- At a distance: goals, board relationships, unanswered material questions, conflicts and results needing attention.
- At working scale: the issue being discussed, current conclusion, accountable owner, next condition, and unread additions.
- In close view: the exact conversation, proposed action and its evidence, with a switch to adopted knowledge and back to its sources.

Opening a post-it preserves the surrounding board position; closing it returns to the same place.
Updates do not shuffle the user's spatial map.
Search and filters are alternate views over the same objects, and a filtered view states omitted scope.
Mobile uses the same board identities, with overview-to-board-to-thread navigation and pinch/zoom where useful, rather than a desktop canvas shrunk into illegible text.
Critical conflicts and missing data remain visible at overview level; semantic zoom cannot hide a required warning behind a reassuring summary.

## All ordinary work starts as conversation

The user points at the relevant board, document passage or session and writes or pastes an image.
An unanchored message goes to the stable main conversation context.
The system already knows the selected parent; the user does not type its ID, revision, assignment, task category or acceptance schema.
The same original message is visible from terminal and web contexts without relabeling an agent interpretation as the human's words.

Cold start must require no prebuilt board or user-entered taxonomy.
The user can simply tell main, “Make this product's first use work without my help.”
The original main-thread utterance retains its identity; the agent derives a proposed goal and relevant parent boards from it, creates them within existing authority, and links the resulting work back to that same source.
Reserved scope or spending choices are presented in that conversation; routine organization is not another approval gate.
If the user says “This is about installation, not onboarding,” the interpretation and view relations change with recorded rationale, while the original message and earlier interpretation remain retrievable.
The user can also ask to combine or separate views conversationally without altering source identity or erasing genuinely different decisions.
This is agent-maintained navigation over shared records, not a second taxonomy form.

Example journey:
1. The user comments on an onboarding board: “People are getting stuck here; make this journey usable without me intervening.”
2. The owner reads existing decisions and real failure evidence, proposes the meaningful outcome and uncertain choices in the same thread, and acts within existing authority.
3. Work decomposition and candidate variants appear as linked evidence or subwork when useful; the user need not create them.
4. If a reserved choice is needed, a post-it shows the exact proposal, alternatives, consequence and what it unblocks; the user replies or chooses inline.
5. The result includes the observed user path and remaining limits; accepted reusable knowledge is available to other goals without repeating the whole conversation.
6. A later correction reopens the relevant discussion and invalidates affected uses until resolved, preserving previous conclusions and the original utterance.

Replying “yes” must refer to an identifiable current proposal; ambiguity is surfaced rather than converted to blanket permission.
A simple inline approval is an explicit act against that proposal's revision, not a generic approval form.
Registration, routing, authority and consumer acceptance remain distinct, but their required metadata is assembled and explained by the agent instead of demanded as human clerical work.
Unavailability of a receiver leaves a durable pending message with a visible owner/resumption condition; it must not appear as an answered conversation.

## Durable, reusable knowledge

A stable topic document owns reusable meaning independently of its discovery thread.
Its adopted body revision, source/decision evidence, applicability and conversation review coverage are distinct.
Several threads can support one topic; closing a thread need not create another document, and a new acknowledgement need not rewrite a stable body.
An authorized “reviewed; no content change” resolution records the exact complete new prefix, subject, rationale and dependencies while preserving the body bytes.
That resolution is a new judgment, not approval inherited from an equal body hash.

The single controller owns declared supporting conversations and dependency revisions.
New unreviewed input conservatively blocks action through all topics supported by that conversation and their dependent uses until an authorized retained scope judgment narrows the impact.
A consequential untagged message in a conversation supporting topics A and B blocks both; an unrelated conversation does not invalidate them globally.
Undeclared semantic dependencies remain a discovery limitation, not proof of global currentness.
Context used for action exposes source versions and unknown scope, and authority/applicability is checked again when committing effects.

Original messages, adopted Markdown revisions, review subjects, decisions and effect records are durable.
Search indexes, rendered views and regenerable reading summaries can be cached or rebuilt.
Source reception and authoritative adoption cannot be delayed behind a cache flush after acknowledging them as durable.
Start retrieval with ordinary Markdown, rg and owned SQLite queries; introduce more indexing only against measured misses or latency.

Document current status once at its owner, generate projections and link historical evidence.
Do not maintain the same current claim in Roadmap, coverage tables, PR prose and a new hand-written status catalogue.
Preserve historical reviews unchanged; they describe their exact earlier subjects.

## Execution as ownership of an outcome

The mission contains the desired outcome, priority, boundaries, resource envelope, reserved decisions, consumer and observation that can establish success.
This is an agent-maintained interpretation of conversation and existing authority, not a mandatory form presented to the user.
Workers pull useful contributions; alternatives are isolated attempts on the same outcome, and integration is serialized at the actual state owner.
The main role handles cross-goal choices and exceptions and is replaceable from durable records.
A replacement receives intent, adopted knowledge, unread input, rejected alternatives, open decisions and unfinished effects; it must retain reconciliation responsibility rather than merely display an old status.

The present session-bound grant model must be changed explicitly to support that promise.
A standing delegation may authorize session registration and replacement for a stable accountable member or role within a stated lifecycle envelope: allowed hosts/providers, capabilities, target scope, resource limits and expiry/revocation conditions.
The lifecycle owner may authenticate and bind a new real provider session only inside that original envelope; a role label or copied context grants no authority by itself.
Binding a replacement advances its ownership generation and fences the previous session without expanding delegated scope or manufacturing a fresh grant.
Existing session-specific grants are not silently converted into transferable grants during migration.
Revocation remains effective for the stable delegation and all its session bindings; a replacement cannot revive it.
An unfinished external effect retains its original identity, original acting session, original grant and observed uncertainty.
The replacement may take responsibility for reconciliation under the authorized envelope, but cannot use replacement as justification to retry or legalize an effect that the original authority cannot support.
If a required host/provider/scope falls outside the original envelope, the resulting operator decision is explicit and counted in the attention measurement.
Minimum observation includes both continuation after a coordinator exits without fresh dispatch and refusal to continue after the standing delegation is revoked.

Use existing real Codex and Claude Code CLIs on their hosts, their actual provider identity and terminal continuity, OS scheduling and SSH/Tailscale facilities.
Ac owns the missing delivery, authority, reconciliation and shared-context contracts; it does not recreate a model runtime or operating system scheduler.
Wake a model for new information or useful eligible work, and batch low-value repeated notifications.
Do not wake or spawn agents simply to produce fresh-looking activity.
Reserve capacity for verification and integration; increase parallel work only while those queues and total cost remain bounded.

## Attention and escalation are operating contracts

Every conversation and unresolved matter has an accountable owner or is explicitly unowned.
That owner resolves routine interpretation, no-change judgments and execution choices within delegation, with retained evidence.
A shared cause has one canonical current decision and links to its affected responsibilities; it is not copied into a separate human approval on every board.
The linked responsibilities still expose their local state and exceptions.
Only choices with the same real decision, compatible authority and applicable bases may be grouped; genuinely independent tradeoffs remain separately visible.

Main receives unresolved cross-owner priorities and dependencies.
The human receives reserved choices, authority gaps and tradeoffs that cannot be resolved within the standing intent.
Intermediate events update shared evidence without automatically becoming notifications or requests for approval.
The human and main have explicit attention and decision-work budgets as well as compute budgets.
When independent decisions exceed available attention, reduce admission or concurrency of dependent work and continue only independent authorized work.
The backlog, paused scope, oldest unresolved item and impact remain visible; a smaller notification count cannot hide unresolved work or claim completion.

Portfolio journey: one deployment rule supports 100 in-flight responsibilities and receives a proposed correction.
The owning conversation creates one revision-bound investigation/decision with the impact set; affected unsafe actions pause while unrelated work continues.
Local owners check applicability and resolve routine cases against the shared evidence.
Main sees only exceptions requiring cross-owner tradeoffs, and the human sees any genuinely reserved choice with the affected responsibilities and alternatives attached.
Adopting the corrected rule triggers local revalidation against its new revision; it does not claim every dependent outcome is already complete.
At overview, the user sees the common cause, affected scope, unresolved exceptions and one relevant choice, rather than 100 copied questions.
If the responsibilities actually require 100 independent decisions, the system must expose that constraint and throttle work rather than pretend compression is possible.

Test the same frequently used topic with both innocuous continuing replies and a consequential correction.
Measure blocked-work duration, scoped no-change judgments, main reading/decision time, human interruptions and model cost, while checking that the consequential input cannot be cleared as chatter.
The 100-responsibility scenario can be a synthetic fanout stress test; only actual comparable consumer outcomes support a real 100x productivity claim.

## Verification and selective adoption

Keep the formal core for permissions, single ownership, revision validity, original-source preservation and uncertain effects.
Use executable behavioral examples to challenge whether that core actually allows the user's intended progress, including many threads per parent and a conversation with no fabricated task.
Fresh independent critique challenges important framing, specifications and shipment; it does not become an obligatory ceremony for every utterance.
Actual consumer observations challenge both candidate and checker; an agent cannot improve its score by editing the acceptance criteria, hiding a failed case or assigning itself human acceptance.

For uncertain product choices, build disposable competing experiences in isolation and compare actual tasks, not only design documents.
Reuse established tests/evidence when their exact subject and assumptions remain valid, and rerun the relevant affected boundaries when they change.
Promote a candidate only with current scope-specific evidence and a named decision owner.
Record an expiry or stop condition for experiments; keep their learning while deleting machinery that does not earn its maintenance cost.

## Reorganize the plan around three large demonstrations

Demonstration 1: conversation is the complete operating interface.
The human can express an outcome, correct it, inspect a decision, approve or delegate, and see useful progress entirely through parent whiteboards and threads.
Cold start from a bare main utterance, conversational correction of its organization, several threads on the same target, multiple boards visible together, semantic zoom, no title/criteria/receiver form, retained drafts and source identity are explicit observations.
A simple existing-tools agent path behind the required interaction is a serious candidate, not automatically inferior to a new orchestrator.

Demonstration 2: a standing goal produces sustained useful work without per-case dispatch.
Proposed concrete goal: own the first-use journey of a real product, find and eliminate recurring causes of user failure, and continue handling newly arriving cases within the delegated envelope.
Use a real repository and a named consumer; ac is one possible first environment, but a claim of general company capability requires a second actual product.
The work includes observing the journey, selecting the root problem, testing different fixes, delivering the selected result, and checking the next arriving case.
The operator states intent and reserved choices once, and does not become the issue writer or next-step selector for each case.
First-use failures in mobile references and asset packaging are available historical replay inputs, not new production achievements.

Demonstration 3: prior judgment and successful methods compound across a portfolio.
Apply a shared decision across many related cases/products, introduce a change to it, and verify that affected consumers update without hand-editing duplicated facts.
Replace a coordinator during unfinished work inside the original lifecycle envelope, introduce a conflicting proposal and an uncertain external effect, and verify useful continuation without the operator rebuilding context; revoke that delegation and verify replacement cannot continue.
Run the explicit 100-responsibility shared-cause journey and the continuing-conversation progress case, including main attention and blocked-work time.
This is where a 100x attention claim must ultimately be tested on comparable real outcomes, rather than declared after one attractive UI or two receipts.

These are concurrent design questions, not a mandate to finish an infrastructure layer before trying a useful product outcome.
Select the cheapest discriminating experiment for each using the existing core and isolated data.
The first decision deadline should be short and bounded; it yields continue/change/stop evidence, not an invented promise that a whole company will be finished in 48 hours.
Before execution, set the actual model/tool/CI and human-attention budget, comparable baseline, acceptance unit, measurement protocol and decision owner.
The subsequent operator approval authorizes implementing and showing this direction; operational effects still follow the recorded authority and migration boundaries.

## Serious alternatives and falsification

A: retain the current component-led workflow as the measured baseline.
B: honor the required conversation/whiteboard experience while using a broadly delegated native CLI, existing Markdown and current durable journal/effect tools, with minimal new persistent semantics.
C: add the new topic/coverage and outcome coordination mechanisms where B demonstrably loses context, repeats judgment, amplifies edits or requires human dispatch.
The architecture and even much of ac are allowed to lose to B; the user's required interaction and durable authority boundaries are not optional scoring preferences.

Common evaluation concerns the actual consumer job, correctness, recoverability, operator attention and cost; it must not demand that B reproduce C's internal schema.
Freeze eligible inputs and report selected, rejected and unanswered cases, so the system cannot win by choosing only easy work.
Include a new real input after starting, a deliberately conflicting case, and a reviewer-selected unseen variation.
Historical replay, fixtures and new actual consumer outcomes remain separate evidence classes.
A small pilot may reject a mechanism or justify expansion; it cannot establish general 100x performance by extrapolation.
Correctness failures block promotion; unknown states stay unknown; a total cost increase is a visible tradeoff for the owner rather than silent success.

## Retain, replace and migrate

Retain the proven Rust/SQLite/Markdown/Svelte substrate, original records, authorization, fencing, receipts, independent judgment and recovery evidence.
Replace normal task-creation/assessment/publication forms, a single-thread-per-parent restriction, manually replicated current-status prose, monolithic main-context copying and undifferentiated notification-driven busywork.
Reuse the legacy interaction contracts and exception handling, with source and adverse cases; do not blindly port machine-specific scripts or competing state stores.
Main/Claude/SSH/legacy retirement remain explicit obligations, pulled into the outcome that needs them rather than silently dropped.
Keep the old running system until the selected replacement has actual caller evidence, reconciled pending effects, a tested rollback and confirmed single ownership.

The proposed architectural bet is a company whose useful responsibility and reusable judgment grow much faster than the human's coordination burden.
The whiteboard is the human's map of that company, conversation is its ordinary input, durable knowledge is how it stops relearning, and selective verification/adoption is how greater production becomes greater value.
