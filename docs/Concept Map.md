The concept map shows what the company's core concepts are, what each one owns and how they depend on each other.
It is generated from [Concepts.lean](../crates/ac-cli/src/journal/spec/Concepts.lean), so edit that file and run `cargo xtask generate`; a hand edit fails the generated-file check.
Green concepts cite Lean definitions whose names the compiler resolves, which shows the names exist and does not prove the described behavior; grey concepts cite no Lean definition.
An arrow is a synchronization: when its source action happens, its target is constrained or follows.
The last column of the synchronization table says how far each arrow is checked.

Computed from Lean: the task phases, actions and transitions, which come from Contract.lean, the Cron wake conditions and sample counts from Worker/Observation.lean, route and resume phase lists, receipt examples from Delivery.lean, and the list of cited names.
Written by hand: process and lock observations, route ownership, SQL selection and digest checks, the remaining principle text, purposes and synchronization sentences, and the state and actions of the other concepts, which are not checked against code.
Not covered yet: the product apps, the mission and session concepts, and vocabulary entries for landing and cron wake.

## Map

```mermaid
flowchart TD
    task["Task"]:::named
    report["Report"]:::named
    verdict["Verdict"]:::named
    landing["Landing"]:::named
    wake["Cron wake"]:::named
    conversation["Conversation"]:::named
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
    conversation -->|"ack-before-report"| report
    classDef named fill:#d8f0dc,stroke:#2f7d3f
    classDef prose fill:#eeeeee,stroke:#777777
```

## Task phases

The transitions are read from [Contract.lean](../crates/ac-cli/src/journal/spec/Contract.lean), not retyped.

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
    reported --> accepted : accept
    reported --> ready : reject
```

Rules open from many phases are not drawn:

- Cancel moves a task from ready, running, waiting, reported to cancelled.
- Revise moves a task from ready, running, waiting, reported, accepted, cancelled to ready.

## Synchronizations

| Name | When | Then | Meaning | Evidence | Status |
|---|---|---|---|---|---|
| report-names-latest | report.report | verdict.accept | A verdict must name the latest delivered report of the current sortie. | Lean `AcJournal.Guard.report` | Lean name resolves |
| accept-completes | verdict.accept | task.accept | Accepting moves a reported task to accepted; no other path completes it. | Lean `AcJournal.Action.rule` | Lean name resolves |
| reject-reopens | verdict.reject | task.claim | Rejecting returns the task to ready and clears the sortie, so the next claim starts a new generation. | Lean `AcJournal.Action.rule` | Lean name resolves |
| revision-voids-report | task.revise | verdict.accept | A command naming an older revision or generation is refused. | Lean `AcJournal.tokensMatch` | Lean name resolves |
| report-names-head | report.report | landing.merge | The report pins the source commit; the queue merges a verified integration commit built from that commit and the current base, and checks its head and tested tree. | Lean `AcLanding.headMatches` | Lean name resolves |
| install-asks | landing.install | conversation.comment | A change that needs a choice is not clear to install until the commander or main has chosen on the conversation. | Lean `AcLanding.installClear` | Lean name resolves |
| wake-claims | wake.run | task.claim | For new work the woken CLI claims through the journal, which allows a claim only from ready, so a second claim of a taken task is refused. | Lean `AcJournal.Action.rule` | Lean name resolves |
| merge-never-completes | landing.merge | verdict.accept | A merge or green CI is not an input of accept; only the verdict of the holder of the [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) completes the task. | Lean `AcJournal.Action.rule` | Lean name resolves |
| wake-returns-route | wake.release | conversation.return | Before selection and after a turn, try to return task routes still held by the session for phases Ready, Reported, Accepted, Cancelled. | Lean `AcWorker.cronReturn` | Lean name resolves |
| message-wakes | conversation.comment | wake.select | When continuation is allowed, consider owned routed work with an unread message from another actor in phases Running, Waiting. Without one, consider only Running. | Lean `AcWorker.cronResume` | Lean name resolves |
| ack-before-report | conversation.acknowledge | report.report | Before reporting, acknowledge selected posts or edits after take from main or commander for all engines except OpenCode. OpenCode requires all selected messages, including earlier ones from main or commander or peer. | Lean `AcDelivery.needsReadReceipt` | Lean name resolves |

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
- Report: The owner delivers evidence for each condition.
- Wait: The owner records what blocks it and what permits resuming.
- Accept: The consumer accepts, naming a ruled-out counterexample.
- Reject: The consumer returns the task to ready and clears the sortie.
- Cancel: The task is withdrawn and the sortie cleared.
- Revise: The requirements change; the revision advances and the task is ready again.

### Operational principle

A worker claims a ready task and reports evidence for each condition; the consumer accepts it, or rejects it and the task is ready for another claim.

### Evidence

- Lean `AcJournal.Action.rule`
- Lean `AcJournal.step`
- Lean `AcJournal.tokensMatch`
- Code [crates/ac-cli/src/journal/spec/Contract.lean](<../crates/ac-cli/src/journal/spec/Contract.lean>)

## Report

Purpose: Let the consumer judge a sortie from evidence instead of from the worker's claim.
Code names: report.
Vocabulary entry: `report` in the [company vocabulary](<Company Vocabulary.yaml>).
Status: cites Lean names that resolve.

### State

- sortie: The generation that produced it.
- commit: The full commit of repository work, absent for workspace work.
- evidence: One reference and observation per condition, none blank.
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

- queue: A worker pushes its handoff ref and reports; the queue owns publication.
- merge: The merged commit counts only when it is the tested one and CI succeeded.
- install: Install waits for the decisions the change needs.

### Operational principle

A report names its head; CI tests the merge of that head and the base; the merge counts only when it is the tested merge; installation waits for any required decision.

### Evidence

- Lean `AcLanding.headMatches`
- Lean `AcLanding.currentTest`
- Lean `AcLanding.mergeProven`
- Lean `AcLanding.installClear`
- Design [docs/Landing.md](<../docs/Landing.md>)

## Cron wake

Purpose: Advance the team without a controller assigning work: a timer checks for work.
Code names: wake, cron, seat.
Vocabulary entry: none yet.
Status: cites Lean names that resolve.

### State

- wake lock: Serializes admission and settlement on one machine.
- slot: A claimed work copy. Even after process exit, dirty or unreachable work can keep it held.
- task choice: Eligible stopped work owned by the session takes priority over ready work.
- CLI rotation: Which installed CLI runs next.

### Actions

- reconcile: Check abandoned slots and record why any stay held.
- select: Look for eligible work.
- run: Run the next CLI non-interactively in one slot.
- release: Attempt safe slot cleanup and return eligible conversation routes.

### Operational principle

The wake locks admission and recovery. After launch it keeps waiting under lock while registration is pending within the deadline. It reacquires the lock for settlement. With a validated slot record, release can be attempted when both process group and work tree are idle. Failed observations keep the slot held. A wake can resume owned stopped work only when no cron slot is live or unknown. Otherwise it considers only ready work. Eligible tasks must outnumber pending launches. With one launch pending, a second eligible task permits another launch. One task alone does not. A wake starts at most one CLI.

### Evidence

- Lean `AcWorker.cronQuiet`
- Lean `AcWorker.cronHold`
- Lean `AcWorker.cronRelease`
- Lean `AcWorker.cronAdmit`
- Code [crates/ac-cli/src/workspace/worker/cron.rs](<../crates/ac-cli/src/workspace/worker/cron.rs>)
- Code [crates/ac-cli/src/workspace/worker/cron_recovery.rs](<../crates/ac-cli/src/workspace/worker/cron_recovery.rs>)
- Code [crates/ac-cli/src/workspace/worker/cron_work.rs](<../crates/ac-cli/src/workspace/worker/cron_work.rs>)
- Design [docs/design/Cron Wake.md](<../docs/design/Cron Wake.md>)

## Conversation

Purpose: Keep the original messages on a stable target so a summary never replaces or hides what was said.
Code names: thread, comment, inbox.
Vocabulary entry: `thread` in the [company vocabulary](<Company Vocabulary.yaml>).
Status: cites Lean names that resolve.

### State

- target: A task, mission, session or main role.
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

