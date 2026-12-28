The concept map shows what the company's core concepts are, what each one owns, which ones it needs and how they act on each other.
It is generated from [Concepts.lean](../crates/ac-cli/src/workspace/spec/Concepts.lean), so edit that file and run `cargo xtask generate`; a hand edit fails the generated-file check.
In the synchronization map, green concepts cite Lean definitions whose names the compiler resolves, which shows the names exist and does not prove the described behavior; grey concepts cite no Lean definition.
An arrow there is a synchronization: when its source action happens, its target is constrained or follows.
The last column of the synchronization table says how far each arrow is checked.

Computed from Lean: the task phases, actions, transitions and mission closure examples, which come from Contract.lean, the terminal phases from Board/Work.lean, the area lookup examples from Board.lean, the Cron wake conditions with its route and resume phases from Worker/Observation.lean, the receipt examples from Delivery.lean, the receiver examples from Delivery/Hold.lean, the smallest set and indirect needs, and the list of cited names.
Written by hand: the needs and their reasons, how the wake observes processes, locks and routes, the remaining principle text, purposes and synchronization sentences, and the remaining state and action descriptions, which are not checked against code.
Not covered yet: the product apps, and vocabulary entries for Area, Landing, Cron wake, Correction across channels, Request replay.

## Dependencies

An arrow points from a concept to one it cannot do without in this product, after the dependency diagram in Daniel Jackson’s *The Essence of Software*.
Rounded concepts need no other: Mission, Request replay, Conversation. That does not make them enough alone; a mission closes only once it has work.
Thick blue concepts are the smallest set that carries work to a judged end: Mission, Task, Report, Verdict.
People judged the needs, their reasons and the choice of Verdict. Lean checks their form: names exist, no need is circular and none is repeated or already implied.

```mermaid
%%{init: {"flowchart": {"rankSpacing": 50}}}%%
flowchart TD
    conversation(["Conversation"])
    memory["Correction<br/>across<br/>channels"]
    relief["Relief"]
    session["Session"]
    wake["Cron<br/>wake"]
    landing["Landing"]
    verdict["Verdict"]
    report["Report"]
    task["Task"]
    area["Area"]
    mission(["Mission"])
    area --> mission
    task --> mission
    report --> task
    verdict --> report
    landing --> report
    landing --> conversation
    wake --> task
    wake --> session
    session --> conversation
    relief --> session
    memory --> session
    replay(["Request<br/>replay"])
    classDef smallest fill:#d8e6f7,stroke:#2f5d8d,stroke-width:3px
    class mission,task,report,verdict smallest
```

The synchronization map below answers a different question: what follows or is constrained when an action happens.
Two concepts can move together without a need: a retry after a lost reply synchronizes Correction across channels with Request replay, yet neither needs the other.
A need can also have no synchronization, as Session needs Conversation.

- Mission needs no other concept.
- Area needs Mission. An area is read through the goals placed in it; with no goals it sorts nothing.
- Task needs Mission. Every task here is a contribution to a recorded goal, and its changes name that goal’s revision.
- Report needs Task (indirectly Mission). A report is the evidence for one sortie of a task.
- Verdict needs Report (indirectly Mission, Task). A verdict judges a delivered report; with none there is nothing to accept or reject.
- Landing needs Report, Conversation (indirectly Mission, Task). It publishes the commit that a report names. Every landing needs main’s review decision, recorded as a conversation comment; any install choice is recorded there too.
- Cron wake needs Task, Session (indirectly Mission, Conversation). A wake looks for tasks that can move. The CLI it starts works as the machine’s registered standing session.
- Session needs Conversation. The identity is for receiving messages, which conversations hold.
- Relief needs Session (indirectly Conversation). The main role passes from one registered session to another.
- Correction across channels needs Session (indirectly Conversation). What is due depends on the text a session already holds. Relief extends this to a successor, but it works with one fixed main.
- Request replay needs no other concept.
- Conversation needs no other concept.

## Map

```mermaid
flowchart TD
    mission["Mission"]:::named
    area["Area"]:::named
    task["Task"]:::named
    report["Report"]:::named
    verdict["Verdict"]:::named
    landing["Landing"]:::named
    wake["Cron wake"]:::named
    session["Session"]:::named
    relief["Relief"]:::named
    memory["Correction across channels"]:::named
    replay["Request replay"]:::named
    conversation["Conversation"]:::named
    task -->|"accepted-work"| mission
    task -->|"dropped-work"| mission
    mission -->|"goal-placement"| area
    mission -->|"lasting-area"| area
    relief -->|"binding-fences"| session
    relief -->|"main-route-follows"| conversation
    conversation -->|"reply-survives"| relief
    conversation -->|"receipts-survive"| relief
    report -->|"report-names-latest"| verdict
    verdict -->|"accept-completes"| task
    verdict -->|"reject-reopens"| task
    task -->|"revision-voids-report"| verdict
    report -->|"report-names-head"| landing
    landing -->|"install-asks"| conversation
    wake -->|"wake-claims"| task
    landing -->|"merge-never-completes"| verdict
    wake -->|"wake-returns-route"| conversation
    conversation -->|"message-wakes"| wake
    memory -->|"relay-enters-thread"| conversation
    memory -->|"web-follow-up"| conversation
    memory -->|"missing-return-link"| memory
    conversation -->|"amendment-reaches-receiver"| memory
    memory -->|"retry-after-loss"| replay
    memory -->|"correction-changes-result"| report
    replay -->|"one-effect"| memory
    conversation -->|"ack-before-report"| report
    classDef named fill:#d8f0dc,stroke:#2f7d3f
    classDef prose fill:#eeeeee,stroke:#777777
```

## Task phases

The transitions are read from [Contract.lean](../crates/ac-journal/src/journal/spec/Contract.lean), not retyped.

```mermaid
stateDiagram-v2
    [*] --> ready
    ready --> running : claim
    running --> reported : report
    waiting --> reported : report
    reported --> reported : report
    running --> waiting : wait
    waiting --> waiting : wait
    reported --> waiting : wait
    running --> ready : handback
    waiting --> ready : handback
    reported --> accepted : accept
    reported --> ready : reject
    waiting --> running : resume
```

Rules open from many phases are not drawn:

- Cancel moves a task from ready, running, waiting, reported to cancelled.
- Revise moves a task from ready, running, waiting, reported, accepted, cancelled to ready.

## Synchronizations

| Name | When | Then | Meaning | Evidence | Status |
|---|---|---|---|---|---|
| accepted-work | task.accept | mission.check | Accepted work contributes to closure alongside any dropped work. | Lean `AcJournal.goalClosed` | Lean name resolves |
| dropped-work | task.cancel | mission.check | A cancellation can close the mission when it finishes the last outstanding task. | Lean `AcJournal.finished` | Lean name resolves |
| goal-placement | mission.group | area.lookup | A task inherits its goal’s recorded area. Missing placement stays visible. | Lean `AcBoard.areaOf` | Lean name resolves |
| lasting-area | mission.check | area.place | Closing a mission leaves its area available for future goals. | Design [docs/design/Areas.md](<../docs/design/Areas.md>) | cited, unchecked |
| binding-fences | relief.bind | session.act | Only a current binding can exercise the commission within its delegated scope. | Lean `AcWorkspace.commissioned` | Lean name resolves |
| main-route-follows | relief.bind | conversation.assign | Binding reroutes every conversation that follows main to the new holder and advances its route generation. Existing sorties keep their owners. | Code [crates/ac-threads/src/threads/lifecycle.rs](<../crates/ac-threads/src/threads/lifecycle.rs>) | cited, unchecked |
| reply-survives | conversation.comment | relief.inherit | On a main route a valid reply still counts after relief because the author held main when writing it. | Lean `AcWorkspace.responder_exactly` | Lean name resolves |
| receipts-survive | conversation.acknowledge | relief.inherit | On main duty an exact receipt keeps that version in history without presenting it again as incoming. | Lean `AcDelivery.incoming_exactly` | Lean name resolves |
| report-names-latest | report.report | verdict.accept | A verdict must name the latest delivered report of the current sortie. | Lean `AcJournal.Guard.report` | Lean name resolves |
| accept-completes | verdict.accept | task.accept | Accepting moves a reported task to accepted; no other path completes it. | Lean `AcJournal.Action.rule` | Lean name resolves |
| reject-reopens | verdict.reject | task.claim | Rejecting returns the task to ready and clears the sortie, so the next claim starts a new generation. | Lean `AcJournal.Action.rule` | Lean name resolves |
| revision-voids-report | task.revise | verdict.accept | A command naming an older revision or generation is refused. | Lean `AcJournal.tokensMatch` | Lean name resolves |
| report-names-head | report.report | landing.merge | The report pins the source commit; the automatic queue, when on, merges a verified integration commit built from that commit and the current base, and checks its head and tested tree. | Lean `AcLanding.currentTest` | Lean name resolves |
| install-asks | landing.install | conversation.comment | A change that needs a choice is not clear to install until the commander or main has chosen on the conversation. | Lean `AcLanding.installClear` | Lean name resolves |
| wake-claims | wake.run | task.claim | For new work the woken CLI takes a task through the journal, which allows a claim only from ready and a resume only from a wait whose prerequisites are accepted, so a second take of the same work is refused. | Lean `AcJournal.Action.rule` | Lean name resolves |
| merge-never-completes | landing.merge | verdict.accept | A merge or green CI is not an input of accept; only the verdict of the holder of the [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) completes the task. | Lean `AcJournal.Action.rule` | Lean name resolves |
| wake-returns-route | wake.release | conversation.return | Before choosing work and after a turn, the wake tries to return each task conversation the session still holds whose task is ready, reported, accepted, cancelled. | Lean `AcWorker.cronReturn` | Lean name resolves |
| message-wakes | conversation.comment | wake.select | An unread message from anyone but the session, written or amended after the take, lets the wake continue the session’s own task in these phases: running, waiting. A message offered in three resumed turns wakes a waiting task no more. Open prerequisites that a wait names still hold it. Without such a message the phases are: running. | Lean `AcWorker.cronResume` | Lean name resolves |
| relay-enters-thread | memory.relay | conversation.comment | A new dedicated relay posts a reply request. AC includes requested peer replies in main’s obligations. | Code [crates/ac-threads/src/threads/owed_messages.rs](<../crates/ac-threads/src/threads/owed_messages.rs>) | cited, unchecked |
| web-follow-up | memory.correct | conversation.comment | A different author posts a new message because only the author can amend the original. | Lean `AcWorkspace.only_its_author_amends_a_message` | Lean name resolves |
| missing-return-link | memory.correct | memory.return | AC still needs to connect the web follow-up to the original relay so Grok Bot can retrieve the corrected result. | Intended, not verified | intended, unverified |
| amendment-reaches-receiver | conversation.amend | memory.deliver | A receiver holding older text is due a correction. A receiver holding nothing is due the latest text as its first delivery. | Lean `AcDelivery.a_correction_goes_exactly_to_a_receiver_that_holds_an_older_text` | Lean name resolves |
| retry-after-loss | memory.relay | replay.retry | After a lost reply, identical input under the same key returns the receipt without another post. | Code [crates/ac-threads/src/threads/commands/replay.rs](<../crates/ac-threads/src/threads/commands/replay.rs>) | cited, unchecked |
| correction-changes-result | memory.correct | report.report | Even if main was busy, the member should check the corrected request and report the remaining difference. | Intended, not verified | intended, unverified |
| one-effect | replay.retry | memory.return | The web board and Grok Bot should point to one request and one authorized effect with the original evidence. | Intended, not verified | intended, unverified |
| ack-before-report | conversation.acknowledge | report.report | The workspace refuses a report until its member acknowledges the selected messages written or amended after its take by main or commander. OpenCode must acknowledge every selected message, including earlier ones by main or commander or peer. | Lean `AcDelivery.needsReadReceipt` | Lean name resolves |

## Mission

Purpose: Give one consumer outcome a finish even when tasks in several repositories contribute.
Code names: goal, mission.
Vocabulary entry: `goal` in the [company vocabulary](<Company Vocabulary.yaml>).
Status: cites Lean names that resolve.

### State

- revision: The current statement of the goal.
- work: The tasks belonging to this mission and their phases.
- outcome: A manager's record that the reviewed work achieved the goal or that it was stopped.

### Actions

- group: Keep contributions to the same outcome under one goal.
- conclude: Record achieved or stopped with evidence against the exact finished work.
- check: Recompute closure from the recorded outcome and all current task phases.

### Operational principle

Finished work alone leaves the mission open. It is closed while a recorded outcome applies and every task is in one of these phases: accepted, cancelled. A mission without tasks is closed once it is recorded as stopped. The [roadmap](Roadmap.md) asks us to count the outcome once across repositories. This is a planning rule.

### Evidence

- Lean `AcJournal.goalClosed`
- Lean `AcBoard.finishedPhases`
- Lean `AcBoard.a_goal_closes_exactly_when_an_outcome_is_recorded_and_met_and_dropped_account_for_all_its_work`
- Code [crates/ac-board/src/board/mod.rs](<../crates/ac-board/src/board/mod.rs>)

## Area

Purpose: Keep responsibility for a product concern visible across successive missions.
Code names: area, goal placement.
Vocabulary entry: none yet.
Status: cites Lean names that resolve.

### State

- standard: What good means for this concern and what evidence shows its current quality.
- placements: The goals assigned to the area.

### Actions

- place: Use the first matching question in the [area catalogue](Areas.yaml) to choose one area for a goal.
- lookup: Read the recorded placement through the goal. Work whose goal has no placement has no area.

### Operational principle

The area persists after its missions close. For example, placing the launch goal in correctness gives its work the area correctness. With only the other goal placed it is unplaced.

### Evidence

- Lean `AcBoard.areaOf`
- Lean `AcBoard.a_conversation_outside_a_goal_has_no_area`
- Lean `AcBoard.no_area_is_found_where_no_goal_names_one`
- Design [docs/design/Areas.md](<../docs/design/Areas.md>)

## Task

Purpose: Let one worker at a time advance a bounded contribution to a mission until a consumer accepts it.
Code names: work, sortie, claim.
Vocabulary entry: `work` in the [company vocabulary](<Company Vocabulary.yaml>).
Status: cites Lean names that resolve.

### State

- phase Ready: Nobody owns it; a worker may claim it.
- phase Running: One sortie owns it and works.
- phase Waiting: The owner named a blocker and the condition to resume.
- phase Reported: A report awaits the consumer's verdict.
- phase Accepted: The consumer accepted the outcome; nothing remains.
- phase Cancelled: It was withdrawn.
- revision: Counts changes of the requirements; a command must name the current one.
- generation: Counts claims; only the current sortie may report.
- consumer: The holder of the [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>): the actor named in each revision, unless that actor held main, when the current main holds the seat; a main that inherits the seat never judges a report it delivered itself.

### Actions

- Claim: A worker takes a ready task; the sortie generation advances.
- Report: The owner delivers evidence, asked for each condition.
- Wait: The owner records what blocks it and what permits resuming.
- Handback: The owner lays hands off without a recorded counterpart; the task is ready and its route open for another member.
- Accept: The consumer accepts, naming a ruled-out counterexample.
- Reject: The consumer returns the task to ready and clears the sortie.
- Cancel: The task is withdrawn and the sortie cleared.
- Revise: The requirements change; the revision advances and the task is ready again.
- Resume: A worker takes a waiting task once all recorded prerequisites are accepted with the requirements, consumer and mission revision they had when named. The sortie generation advances.

### Operational principle

A worker claims a ready task and reports evidence; the consumer accepts it, or rejects it and the task is ready for another claim.

### Evidence

- Lean `AcJournal.Action.rule`
- Lean `AcJournal.step`
- Lean `AcJournal.tokensMatch`
- Code [crates/ac-journal/src/journal/spec/Contract.lean](<../crates/ac-journal/src/journal/spec/Contract.lean>)

## Report

Purpose: Let the consumer judge a sortie from evidence instead of from the worker's claim.
Code names: report.
Vocabulary entry: `report` in the [company vocabulary](<Company Vocabulary.yaml>).
Status: cites Lean names that resolve.

### State

- sortie: The generation that produced it.
- commit: The full commit of repository work, absent for workspace work.
- evidence: At least one reference and observation, none blank. Workers are asked to cover each condition; the journal does not count them.
- gate: Whether the full check passed, failed or did not run.

### Actions

- report: Deliver or replace the report; a reported task accepts another report.

### Operational principle

A report without evidence is refused, and the verdict can name only the latest report of the current sortie.

### Evidence

- Lean `AcJournal.Guard.evidence`
- Lean `AcJournal.Guard.report`
- Lean `AcJournal.Action.report`

## Verdict

Purpose: Establish completion only through the judgment of the holder of the [judging seat](<Landing.md>), as the [Workspace Contract](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) defines it.
Code names: assessment, acceptance.
Vocabulary entry: `acceptance` in the [company vocabulary](<Company Vocabulary.yaml>).
Status: cites Lean names that resolve.

### State

- consumer: The consumer named on the task revision, who judges unless the judging seat rule says otherwise.
- counterexample: A wrong result that could still pass, and what ruled it out.
- verdict: Accepted, or rejected with a summary of what stays unmet.

### Actions

- accept: Complete the task, naming a counterexample and what ruled it out.
- reject: Return the task to ready.

### Operational principle

A report, a merge or a green check never completes a task; only an accept that names the latest report and a ruled-out counterexample does.

### Evidence

- Lean `AcJournal.Guard.consumer`
- Lean `AcJournal.Guard.counterexample`
- Lean `AcJournal.counterexamplesCovered`
- Lean `AcJournal.each_counterexample_is_addressed`

## Landing

Purpose: Publish a verified commit to main so that what is merged is what was tested, and install only what the decisions allow.
Code names: queue, merge, install.
Vocabulary entry: none yet.
Status: cites Lean names that resolve.

### State

- reported head: The commit a report names.
- tested merge: The merge of that head and the base that CI ran on.
- CI result: Success, failure or still running.
- install decision: Commander and main choices, and any hold or unsettled question.

### Actions

- queue: With the automatic queue on, a worker pushes its handoff ref and reports, and the queue owns publication. With it off, the worker publishes its own pull request.
- merge: The merged commit counts only when it is the tested one and CI succeeded.
- install: Install waits for the decisions the change needs.

### Operational principle

A report names its head; CI tests the merge of that head and the base; the merge counts only when it is the tested merge; installation waits for any required decision.

### Evidence

- Lean `AcLanding.currentTest`
- Lean `AcLanding.installClear`
- Design [docs/Landing.md](<../docs/Landing.md>)

## Cron wake

Purpose: Advance the team without a controller assigning work: a timer checks for work.
Code names: wake, cron, seat.
Vocabulary entry: none yet.
Status: cites Lean names that resolve.

### State

- wake lock: Serializes slot checks, task choice, launch and settlement on one machine. Started turns can overlap.
- slot: A claimed work copy. Even after process exit, dirty or unreachable work can keep it held.
- task choice: Eligible stopped work owned by the session takes priority. Ready tasks and released waits follow, in the order the board also uses.
- CLI rotation: Which installed CLI without a recorded usage limit runs next.

### Actions

- reconcile: Check abandoned slots and record why any stay held.
- select: Look for eligible work. With none left that a live turn does not cover, and no ready work withheld, a wake with the right to create may open one uncovered condition of a finished goal as a ready task.
- run: Run the next CLI non-interactively in one slot.
- release: Attempt safe slot cleanup and return eligible conversation routes.

### Operational principle

A wake can continue owned stopped work only when it finds neither a live slot nor an unknown slot that may be on the task. It may launch when such work exists or takeable tasks outnumber pending launches, and starts at most one CLI. After launch it keeps the lock while it finds neither a registered process group nor a passed deadline. It tries to release a slot when it finds neither a busy process group nor a busy work tree; a failed observation keeps the slot held.

### Evidence

- Lean `AcWorker.cronQuiet`
- Lean `AcWorker.cronCovers`
- Lean `AcWorker.cronAdmit`
- Lean `AcWorker.cronHold`
- Lean `AcWorker.cronRelease`
- Lean `AcBoard.selectionRank`
- Code [crates/ac-worker/src/worker/cron.rs](<../crates/ac-worker/src/worker/cron.rs>)
- Code [crates/ac-worker/src/worker/cron_recovery.rs](<../crates/ac-worker/src/worker/cron_recovery.rs>)
- Code [crates/ac-worker/src/worker/cron_work.rs](<../crates/ac-worker/src/worker/cron_work.rs>)
- Design [docs/design/Cron Wake.md](<../docs/design/Cron Wake.md>)

## Session

Purpose: Give one CLI context an identity for receiving messages and acting on delegated work.
Code names: registered session.
Vocabulary entry: `session` in the [company vocabulary](<Company Vocabulary.yaml>).
Status: cites Lean names that resolve.

### State

- identity: The registered provider session and its host.
- receiver: Evidence of which running context can receive input.

### Actions

- register: Record the session identity.
- resume: Check the receiver and recover pending work from original records.
- act: Request an operation under the applicable grant or commission.

### Operational principle

Ending a session leaves shared work and conversation history intact. A local checkpoint helps locate originals. Recovery after arbitrary interruption and sustained operation remain unverified.

### Evidence

- Lean `AcWorkspace.Action.register`
- Design [docs/Operating Coverage.md](<../docs/Operating Coverage.md>)

## Relief

Purpose: Replace the operations officer while preserving the main role, unit memory and scope of each order.
Code names: main, commission, binding generation.
Vocabulary entry: `main` in the [company vocabulary](<Company Vocabulary.yaml>).
Status: cites Lean names that resolve.

### State

- commission: The delegated scope, capabilities and enrolled sessions.
- binding: The current holder and generation.
- memory: The stable main conversation retains orders, pending messages and exact receipts.

### Actions

- bind: Select an enrolled successor at the expected generation and advance the generation.
- inherit: Read outstanding orders and messages on the existing main route.

### Operational principle

Binding changes who may exercise the commission. It cannot widen an order or confer new capabilities. Delivery can remain pending after authority transfers.

### Evidence

- Lean `AcWorkspace.Action.bind`
- Lean `AcWorkspace.replaced_binding_denied`
- Lean `AcWorkspace.a_commission_holds_exactly_for_a_grant_at_the_current_generation_of_an_enrolled_session`
- Design [docs/design/Relief.md](<../docs/design/Relief.md>)

## Correction across channels

Purpose: Let someone ask in Grok Bot, correct the request on the web board and find the result in Grok Bot after a change of officer.
Code names: record_statement, relay, amendment.
Vocabulary entry: none yet.
Status: cites Lean names that resolve.

### State

- source: AC keeps the original words and their provenance. A dedicated relay identifies the conversation, event and opaque revision. A session quote remains unverified and grants no authority.
- request: The intended shared view keeps the latest interpretation, expected effect and remaining difference beside the original and links the result to evidence.
- receiver: For local amendment 1, what the receiver holds determines what is due. Nothing → first delivery, the original → correction, the latest text → nothing due.

### Actions

- relay: The dedicated Grok Bot bridge requests a reply from main on the connected main thread. Only the original relay session can amend that event, naming its current revision as the predecessor.
- correct: On the web, authors can amend their own messages. A web correction to a relay authored by another session is a separate follow-up.
- deliver: Select the latest outstanding text for the receiver. Delivery alone cannot show that a member read it or changed the result.
- return: The dedicated evidence query returns the session’s relays in the configured conversation and outcomes for each current digest. A separate web follow-up does not revise the relay or automatically appear as its outcome.

### Operational principle

When the requested edition changes, the successor should see the correction before reporting and the requester should be able to check the edition received. The link from a separate web correction to the original relay and its corrected result in Grok Bot is missing. The live round trip remains unverified.

### Evidence

- Lean `AcDelivery.outstanding`
- Lean `AcDelivery.correction`
- Lean `AcDelivery.a_correction_stays_owed_after_acknowledging_an_earlier_text`
- Code [web/src/threads/Conversation.svelte](<../web/src/threads/Conversation.svelte>)
- Code [crates/ac-cli/src/workspace/mcp.rs](<../crates/ac-cli/src/workspace/mcp.rs>)
- Code [crates/ac-threads/src/threads/owed_messages.rs](<../crates/ac-threads/src/threads/owed_messages.rs>)
- Code [crates/ac-delivery/src/delivery/store/selection.rs](<../crates/ac-delivery/src/delivery/store/selection.rs>)
- Code [crates/ac-delivery/src/delivery/unread.rs](<../crates/ac-delivery/src/delivery/unread.rs>)
- Design [docs/Roadmap.md](<../docs/Roadmap.md>)

## Request replay

Purpose: Recover a lost AC reply without applying the same workspace command twice.
Code names: workspace_requests, replay.
Vocabulary entry: none yet.
Status: cites Lean names that resolve.

### State

- key: Chosen by the caller for one request. A relay binds it to the thread, tool, source conversation, event and revision.
- receipt: AC stores the encoded request and its result under the request key.

### Actions

- retry: Reuse the key and identical request to recover the stored receipt. A relay gives a new source revision a different key.
- refuse: Refuse changed input under a used key. Only a question can replay changed bytes when request fields match and command differences are confined to basis and supersedes.

### Operational principle

Repeating a request under its key returns the stored receipt instead of applying it again. A workspace receipt alone cannot establish that an external product change happened exactly once.

### Evidence

- Lean `AcWorkspace.replays`
- Lean `AcWorkspace.a_changed_decision_never_replays`
- Code [crates/ac-threads/src/threads/commands/replay.rs](<../crates/ac-threads/src/threads/commands/replay.rs>)

## Conversation

Purpose: Keep the original messages on a stable target so a summary never replaces or hides what was said.
Code names: thread, comment, inbox.
Vocabulary entry: `thread` in the [company vocabulary](<Company Vocabulary.yaml>).
Status: cites Lean names that resolve.

### State

- target: A task, mission, session, document or main role.
- messages: Authored, ordered, with each amendment's digest.
- route: The session that currently holds the thread.
- acknowledgement: A reader's record of the exact version it read.

### Actions

- comment: Add a message.
- amend: Only the author changes a message, which changes its digest.
- assign: Route the thread to a session.
- return: Give a route back, unless a later assignment replaced it.
- acknowledge: Record that a version was read.

### Operational principle

A message is recorded once on its thread; a reader acknowledges the exact version it read, and an amendment must be read again.

### Evidence

- Lean `AcWorkspace.Action.comment`
- Lean `AcWorkspace.Action.amend`
- Lean `AcWorkspace.Action.assign`
- Lean `AcWorkspace.Action.returnThread`
- Lean `AcWorkspace.Action.acknowledge`
- Lean `AcWorkspace.only_its_author_amends_a_message`
- Lean `AcWorkspace.return_never_overrides_a_changed_route`

