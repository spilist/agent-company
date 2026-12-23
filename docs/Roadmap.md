One commander can speak once, correct course from another conversation and see the result in the product without chasing a session.
This page owns that end picture and the order of missions.
The [live board](../web/Workspace.md) owns assignments, waits, observations and status, and the [decisions](Decisions.md) own the constraints on how we get there.

## Smallest company

Company means a military unit under [commander's intent](<adr/Company and Conversations.md>).

- The human commander sets direction, decides exceptions, and can inspect or correct what the unit understood.
- One replaceable operations officer, called main, keeps the whole picture, resolves conflicts and accounts for the outcome across products.
- Members see the same situation, choose useful work within their authority, and report what changed for the consumer.
- The controller preserves evidence, runs routine checks and recovers interrupted work.
- Changing the officer never changes the unit's memory or the scope of an order.

Set priorities once across products.
A product has enduring [areas of responsibility](Areas.yaml), a mission has a finish, and a task runs in the repository that can contribute to that finish.
Count an outcome once even when several repositories deliver it.
A quiet product needs no invented activity.

To qualify [delivery](<design/Live CLI Delivery Qualification.md>), follow local and remote input through busy sessions, interactive questions, disconnection during submission and a change of main.
Before retiring a hook, timer or service, verify the new owner, delivery and recovery, then confirm that the old trigger stops.

## One memory across conversations

Grok Bot is the intended first daily conversation.
ac keeps the record and coordinates action, and the web board shows the whole situation.
The commander can also start in a terminal, a side conversation or the board and continue elsewhere without a handoff ritual.

For example, the commander asks for a link to a presentation, then corrects which edition to use while main is busy.
A member on another machine sees the correction before reporting.
A successor can open the original words, see the edition delivered and follow the link to the right slide.

- Preserve speaker, order, source, revisions and gaps.
- Keep the latest interpretation beside the original, with the expected effect, evidence, remaining difference and next action.
- Name who can act now, or the condition for resuming, apart from who will judge the result.
- Distinguish capture, delivery, reading, application and consumer verification.
- Let an agent interpret meaning in context, while explicit records govern authority, freshness and duplicate effects.

## Missions in order

Start with one real request and improve the weakest step that prevents its completion.
Work on independent steps in parallel; the order guides investment and is not a release train.

| Mission | It is done when |
|---|---|
| 1. Carry a correction from Grok Bot to the product | The commander asks in Grok Bot, corrects from the web while main is busy, and gets the result and original evidence in Grok Bot after a change of officer. A lost reply and a retry leave one request and one authorized effect. |
| 2. Finish a real request across products | After the deck is edited, the commander reopens an audience question and gets the exact slide, assets and spoken answer of that session through the supported entry point. |
| 3. See and steer the unit from a phone | From a cold open, the commander can say what changed, what is stuck and who acts next, send one correction, see its effect, open the right terminal and return with drafts intact. |
| 4. Let the right machine take and finish the work | A capable machine claims once, resumes after disconnection and frees a clean slot without guessing that a draft is empty. A second machine can release and verify the deployed version before any retry. |
| 5. Keep the unit progressing while main is closed | Two machines finish and independently review one task with main's window closed, under the [conditions below](#progress-while-main-is-closed). |
| 6. Recover without a reminder | One incident is followed through detection, ownership, action and verified recovery, with one warning while it lasts and a new one after a fresh failure. A missing check is itself detected. |
| 7. Spend less for the next comparable outcome | A measured source of waiting or repeated work is gone, a real failing case is still caught, and the wait has not moved elsewhere. |

## First conversation to qualify

A client may propose work without gaining command authority.
The [remote conversation entry](<../web/Workspace.md#remote-conversation-entry>) owns the connection, its limits and its security.

1. Trace one request, its correction and a status lookup through the [conversation records](<../crates/ac-cli/src/conversations/Conversation Contract.md>) and the [journal](<../crates/ac-cli/src/journal/Journal Contract.md>), and record where somebody had to forward something by hand.
   Rehearse with Codex and the board when the intended client is unavailable.
2. Find out what the client preserves: sender, message identity, edits, reply destination and private connectivity.
   Check which protocol version it requests, which ports it accepts and whether it can supply stable conversation and message identifiers.
3. Read the status and grounds of that request first.
   Then admit one scoped write, replay it after losing the acknowledgement, and check the original speaker and scope on the board.
4. Repeat in Grok Bot with nobody forwarding messages, losing the acknowledgement before [relief](<design/Relief.md>) and retrying after it.
   The successor must show, without a briefing, who corrected what, in which order, and how the result changed.

An unresolved identity, a missing interval or a changed scope must be visible before action.
A simulation qualifies only the boundary it exercised.

## Progress while main is closed

Main may be closed and the unit must still progress.
Judge that by verified consumer results, not by how long main was open, how often members woke or how many reports wait without a judgment.
Response delay and idle cost still count as costs to reduce.

| Part of the picture | Standing |
|---|---|
| Members wake by themselves | Adopted: [timed wakes](<Install.md#wake-members-on-a-timer>), the [seat loop](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>) and [peer starts](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#peer-starts>). Real unattended starts on other machines, physical peer operation and two-device operation with main closed are unqualified. |
| A comment or a scheduled notice wakes main | Wanted. Delivery reaches an open, idle main; nothing starts or resumes a closed one. |
| Goal checks and the daily retro wake main | Wanted. Their results are records and messages, and wait while main is closed. |
| Goal check results appear on the board | Wanted for all results, not only the latest sample. |
| Grok Bot acts as officer while main is closed | Wanted, not adopted. |

Waking a closed main, or handing its duty to Grok Bot, needs a separate decision of the commander and a safe trial.
The [end picture design](<design/End Picture.md>) and [schedule durability](<design/Schedule Durability.md>) hold the present choice that periodic devices do not wake main.

A wake takes at most one task that completes an open goal, removes a bottleneck or continues interrupted work.
When none is useful, performance or code quality work is allowed only inside an open goal.
The session ends after its result, or at once when nothing useful remains.

### Boundary of a closed main

These four states look alike from outside and permit different acts.
The [authority rules](<../crates/ac-cli/src/workspace/Workspace Contract.md#delegation-and-consumer-authority>), the [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) and [delivery](<../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) own the exact rules.

| State | Who may act | Never do |
|---|---|---|
| Main's window is closed | The same holder still has the role and the seat; its input waits. | Reroute its judgments or start a replacement because a reading found the window closed. |
| The receiver cannot be reached | The operator repairs the named host, pane, question or draft. | Count waiting as delivery, type over a draft or question, or start another worker for the same task. |
| No main is bound | Only the commander creates a commission; an enrolled session may then bind it. Reports that main must judge stay unjudged. | Let a member answer for main or judge those reports. |
| Authority is delegated | The member acts only inside its recorded capabilities and scope. Assessment also requires the current [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>), and the task's named consumer keeps outcome authority, except that a consumer that held main passes it to the current main. Independent critique is review evidence. | Treat a work grant as permission to manage, assess or publish (each needs its own recorded grant), or any grant by itself as a main commission or as permission to start another worker. |

A named consumer that never held main keeps the seat on its own task in every state.
No step here changes a grant, commission, seat or publication right; a check that would need such a change stops and becomes a decision.

### Order of verification

Go from models and fixtures outward, and never let a fixture stand for an observation that has not run.

1. **Authority.** Reading, waiting or finding a closed window creates no main authority, seat or worker start in any of the four states.
2. **Wake and choice, on each machine.** Try a usable CLI, an exhausted balance, an unusable login, an unknown trust dialog and full slots.
   A duplicate timer creates no second start.
3. **Correction and duplicates.** An amended message reaches a receiver that held the earlier text as one correction, and a repeated request leaves one effect.
4. **Handoff, exit and stall.** The seat moves with the role, a former owner's late report is refused, and a stopped member raises one notice.
5. **Two machines without main.** One member takes a task whose judge is not the closed main, the other reviews it, the first reworks it, and the named consumer accepts.
   The next wake takes at most one further useful task or stops.
   Record the main, role, receiver and seat facts, commands, receipts and consumer result.
   Count neither reports, wakes, session starts nor main uptime as acceptance.
6. **Grok Bot absent, then connected.** Absent, input stays on the board with its reason and next actor.
   Connected, under the appropriate authorization and safe test conditions, verify through Grok Bot itself that one message becomes one task, edits and replies reach the right conversation, and retries wake nobody twice.
7. **Screens.** Capture each state at phone and desktop widths from the installed page.
   The words must tell a closed window, an unreachable receiver and a vacant role apart.

Reuse the existing clocks, delivery and relief; this direction adds no scheduler, queue or notification store.
Record the baseline before claiming a reduction, then compare wakes that ended without work, notices for each event, repeated checks, time from ready to report, and cost where it is recorded.
Do not count a new notice, retry or verification run as a saving.

## How the unit operates

- **Board and terminal.** Show changes and exceptions first, then goals, conditions, conversations and evidence on demand.
  Reuse Overlord's input and terminal controls inside ac, with a way back.
  Report an emulated phone, desktop WebKit and a physical phone as different evidence.
  Report headless runs separately from authenticated desktop sessions.
  Measure first useful action and visible input delay on the intended device.
- **Independent members.** Each machine weighs its connection, quota, load, free disk, tools and permissions before pulling work.
  A mobile machine on a metered link defers large transfers.
- **Shared environments.** An authorized member can request a repository, file, browser or release credential from any suitable machine.
  Keep secrets out of conversations, and test a disconnect and a lost acknowledgement on a disposable target first.
- **Product stewardship.** Onboard a repository by comparing its rules with shared principles and proposing the smallest useful change within its owner's scope.
  Managing a repository grants no deployment permission.
- **Initiative.** Routine recovery belongs to the unit; escalate real choices with evidence, options and consequences.
  Recheck the exact revision, review, replies and authority before integration, under the [landing rules](Landing.md).
  Keep looking ahead for failures, removing unneeded tests and learning from pull request friction.

## Directions from the commander

These directions shaped the picture above and still bind it.
These are interpretations of the commander's corrections; the original conversations hold the exact words and permission limits.

- Show the command structure, visual order and details on demand, and organize the board by outcomes across products.
- Keep a small, adjustable limit on [open goals](<../web/Workspace.md#open-goal-limit>).
- Preserve original speech before interpreting it, and ask once for a real decision.
- Give feedback at once and distinguish receipt from completion.
- Require no special handoff skill in normal use.
- Keep the ac context when a terminal opens; a link that leads away is not enough.
- Show what moved even when no decision is owed.
- Let access follow authorized use across machines, while publication and credentials stay separately scoped.
- Run coordination through ac so that a direction outlives the session that received it.

When a correction changes the destination or the order, update this page and align the board.
A changed requirement needs its own revision and fresh evidence.
Keep the source and the replaced choice findable, and preserve accepted work and active task contracts.

## Formal verification outcomes

The [verification prompt](<Lean and TLA+ Verification Prompt.md#connect-the-proof-to-observed-defects>) owns the target defects and what each check covers.
Keep the existing [Lean translator and sample comparison](<design/Proofs Replace Tests.md>) until a connected replacement is qualified.

1. Remove explanatory code comments; the [comment rule](<adr/Issue Admission and Structure.md#comments>) already refuses new ones.
2. Let a person judge a changed rule from its changed sample rows, in one phone-sized table attached to the installation decision, starting with the judging seat.
3. Extend proof into how facts are computed, beyond the [delivery receipt](<design/reviews/Delivery Receipt Facts.md>), then apply it to [another product](<Lean and TLA+ Verification Prompt.md#apply-the-connection-to-another-product>).
4. Model the order of adapter events, starting with a token checked again after a wait and progress when a machine stops.
   Limit model-to-implementation correspondence pilots to those two event-order defects before considering other models.
5. Reuse model-check results only when every input, imported modules included, is unchanged, and prove that a wrong reuse is detected.
6. Move one domain to the [one-way source](<adr/Specification Origin.md#intermediate-language>), judged by handwritten lines, verification time and missed defects.

Beside these, collect real provider logs that include a changed format, and bring the peer timer's script into the repository with a test of its path and behavior.
Keep tests where proofs do not reach: real formats, files, processes, HTTP and browsers.
Do not narrow the CI run before merge any further until selective execution is shown safe for proofs and irrelevant to process tests.
Qualify ac first, then apply the approach to the other products under the same checks.

## Checks inside the missions

- **Presentation.** On a slow connection, compare first view, direct entry in mid-deck, advance and return, with media loaded on demand or up front.
  Keep public comments apart from private feedback, and follow a change through reordering, comparison and export.
- **Conversation recovery.** Have a person judge a handoff in both directions between providers.
  Cover human origin, rewound branches, another machine and conflicting decisions across relief.
  The [session recovery design](<design/Session Recovery.md>) is a proposal, not a working path.
- **Board.** Check the [page review](<design/reviews/Page Renders.md>) against current records, and that comments composed on several pages reach main together with their author.
- **Operations.** Connect the [structure view](../web/Structure.md) to observed machines and members, and review a week of ownerless [occurrences](<../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) before automating them.
- **Verification.** Check [issue admission](<../crates/ac-cli/src/issues/Issue Contract.md>) across credential boundaries, shared runners under contention, and the journal model under distributed ownership.
- **Browser tools.** Compare Aside, Playwright and agent-browser on the same task before retiring a harness.

The [coverage page](<Operating Coverage.md>) lists what the earlier system did that ac still lacks.

## What 100 times better means

For the same consumer outcome, compare the commander's extra interventions, time from request to use, machine and token cost, repeated verification, handwritten code, false alarms and missed failures.

- Pair each cost with an observable quality result.
- Separate queue time from execution, local from remote use, and measured values from missing data.
- Keep the baseline, scope and counterexample with the report.
- Compare the same workload; a faster step is evidence about that step alone.

Remove a duplicate path or assertion when its failure mode is covered elsewhere, and keep the smallest check of each real boundary.
Keep evidence that future consumers will need.
