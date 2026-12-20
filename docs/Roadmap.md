One commander can speak once, correct course from another conversation and see the result in the product without chasing a session.
This page owns the end picture and the order of missions.
The [live board](../web/Workspace.md) owns current assignments, waits, observations and decisions.
The [decisions](Decisions.md) own the constraints on how we get there.

## Smallest company

Company means a military unit under [commander’s intent](<adr/Company and Conversations.md>).
The human commander sets direction, decides exceptions and can inspect or correct what the unit understood.
One replaceable operations officer (main) keeps the whole picture, resolves conflicts and accounts for the outcome across products.
Members see the same situation, choose useful work and methods within their authority, and report what changed for the consumer.
The controller preserves evidence, runs routine checks and recovers interrupted work.
Main may be closed; judge progress by verified consumer results while it is closed, not by uptime, wake count or reports without judgment, and still measure response delay and idle cost to reduce them.
Relief changes the officer, never the unit’s memory or the scope of an order.

Set priorities once across products.
A product has enduring [areas of responsibility](Areas.yaml), a mission has a finish, and a task runs in the repository that can contribute to that finish.
A quiet product needs no invented activity.
Count an outcome once even when several repositories deliver it.

To qualify [delivery](<design/Live CLI Delivery Qualification.md>), follow local and remote input through busy sessions, interactive questions, disconnection during submission and reassignment of main.
Before retiring a hook, timer or service, verify the new owner, delivery and recovery, then confirm the old trigger stops.

## One memory across conversations

Grok Bot is the intended first daily conversation.
AC keeps the record and coordinates action, and the web board shows the whole situation and supports detailed decisions.
The commander can instead start in a terminal, a side conversation or the board and continue elsewhere without a handoff ritual.

For example, the commander asks for a link to a presentation, then corrects which edition to use while main is busy.
A member on another machine sees the correction before reporting.
A successor can open the original words, see the precise edition delivered, and follow the link to the right slide.
The commander need never choose a free session or repeat the correction.

Preserve speaker, order, source, revisions and gaps.
Keep the latest interpretation next to the original, expected effect, evidence, remaining difference and next action.
Name who can act now, or the condition for resuming, separately from who will judge the result.
Distinguish capture, delivery, reading, application and consumer verification.
An agent interprets meaning in context, while explicit records govern authority, freshness and duplicate effects.

## Next missions in order

Start with one real request and improve the weakest step that prevents its completion.
Work on independent steps in parallel when capacity permits.
The order below guides investment, without imposing a serial release train.

| Mission | Starting evidence and gap on 16 December 2026 | Observation that closes the gap |
|---|---|---|
| Carry a correction from Grok Bot to the product | [Codex and Claude recovery](<design/Context Recovery Qualification.md#cross-provider-handoff>) and web conversations exercise parts of the path. A live Grok Bot round trip is outstanding. | Ask in Grok Bot, correct from the web while main is busy, change officer, then retrieve the result and original evidence in Grok Bot. A lost reply and retry leave one request and one authorized effect. |
| Finish a real request across products | A site and its presentation tool preserved a stable slide reference after insertion. A synthetic recording exposed a risk of mixing old material with current images. | Reopen the audience question after editing the deck. Recover the exact slide, assets and spoken answer for that session. Verify through the supported entry point and distinguish local evidence from publication. |
| See and steer the unit from a phone | Goals, decisions, product links and [terminal controls](../web/Workspace.md#the-terminal-inside-the-page) exist. Even with an empty decision inbox, reports can be waiting on main. | From a cold open, identify what changed, what is stuck and who acts next. Send a correction once, see its effect, open the right terminal when needed and return with context and drafts intact. |
| Let the right machine take and finish the work | Peers can select from shared work. A connected machine can still have every slot held by a reported session. | A capable peer claims once, resumes after disconnection and frees a clean slot without guessing that a draft is empty. A second eligible machine can use the permitted release environment and verify the deployed version before retry. |
| Keep the unit progressing while main is closed | On 20 December 2026, seat-loop and peer timers, automatic rotation, goal premortem, daily retro, delivery receipts, relief/handoff and exit/stall checks have model and process evidence, with isolated browser checks only where they exist (seat-loop controls, input status and first-screen behavior). No two-device run with main closed or per-condition screens are verified; an authenticated Grok Bot contact was observed, but autonomous handling remains unverified. | On two installed devices with main's window closed, members wake through the existing rotation, finish one task with independent review and rework, report the consumer result and, after the first work tranche is exhausted, check at most one next useful result in the open goal and stop. Original correction, ownership handoff, member exit or stall, Grok Bot absent or connected, duplicate retry and each condition's screen are observed separately, with no authority or judging-seat change. |
| Recover without a reminder | The three-hour check has identified stalled reports. Other tasks finishing tells us little about their recovery. | Follow the same incident through detection, ownership, action and verified recovery. Warn once while unresolved, reopen on a fresh failure and detect a missing check. A successor can explain any remaining delay. |
| Spend less for the next comparable outcome | Review can overlap CI, yet moving bases still generate repeat integrations. Some browser and process checks duplicate formal rules. | Remove a measured source of waiting or repeated work. Show that a real failing case is still detected and the next result costs less without moving the wait elsewhere. |

## First conversation to qualify

1. Trace one request, follow-up correction and status lookup through the existing [conversation records](<../crates/ac-cli/src/conversations/Conversation Contract.md>) and [journal](<../crates/ac-cli/src/journal/Journal Contract.md>).
   Rehearse with Codex and the board if the intended client is unavailable.
   Record exactly where manual transfer remains.
2. Establish which Grok Bot surface can preserve sender, message identity, edits, reply destination and private connectivity.
   Identify the first unsupported action before choosing an adapter or MCP.
   A client may propose work without acquiring command authority.
   The [custom connector](https://docs.grok.com/grok-bot/mcp) is the surface examined so far: a remote HTTPS server with a fixed header over Streamable HTTP, called from the provider's servers, or through the member's device once that device joins the tailnet.
   Its documentation describes no sender or message identity, the server cannot call it, and it exposes no prompts, sampling or subscriptions; an address that only the tailnet reaches is the first unsupported action for a call from the provider's servers.
   The [HTTP entry](<../crates/ac-cli/src/workspace/Workspace Contract.md#connected-conversation-over-http>) answers that surface on this machine and had not been opened to it in the earlier qualification; that observation does not rule out the later authenticated contact on a separate Grok Bot route.
   A qualification of that HTTP entry must show which protocol version the client requests, whether it accepts a port other than 443 and whether its model can supply stable conversation and message identifiers.
3. Start with reading the status and grounds of that request.
   Then admit a scoped write, replay it after losing the acknowledgement and check the original speaker and scope on the board.
   An unresolved identity, missing interval or changed scope must be visible before action.
4. Repeat with Grok Bot without anyone forwarding messages.
   Lose the acknowledgement before [relief](<design/Relief.md>) and retry the same write after relief.
   Verify one request and one authorized effect under the original speaker and scope, then return the product evidence in Grok Bot.
   Without a briefing, the successor must show who corrected what, in which order, and how the correction changed the delivered result.
   A simulation qualifies only the boundary it exercised.

## How the unit operates

- **Board and terminal.** Show changes and exceptions first, then goals, conditions, conversations and evidence on demand.
  Reuse Overlord’s input, preview and terminal controls within AC, preserving its authority boundary and the way back.
  Measure first useful action and visible input delay on the intended device.
  Distinguish an emulated viewport, desktop WebKit and a physical phone, and report headless runs separately from authenticated desktop sessions.
- **Independent members.** Each host considers its stable capabilities and current connection, quota, load, free disk, tools and permissions before pulling work.
  A mobile host on a metered link defers large transfers.
  Reserve work once and show host readiness, actual start, delivered report and consumer acceptance separately.
  Transfer the exact candidate to a capable host when verification requires it.
- **Shared environments.** Let an authorized member request the capability to use a repository, file, browser or release credential from any suitable host.
  Keep secrets out of conversation history.
  Reuse an existing provider when it meets the need.
  Test disconnect and lost acknowledgement against a disposable target before a live effect.
- **Product stewardship.** Onboard a repository by comparing its local rules with shared principles, proposing the smallest useful change and respecting its owner’s scope.
  Check a second visit and a product needing no changes.
  Management of a repository grants no blanket deployment permission.
- **Initiative.** Routine recovery belongs to the unit.
  Escalate genuine choices with evidence, options and consequences.
  Recheck the exact revision, review, replies and authority before integration.
  Apply the [landing rules](Landing.md) to reviewer silence and preserve hard stops.
  Capture recurring PR friction, review unnecessary tests daily and verify the fix on the next occurrence.

## Progress while main is closed

The latest recorded correction (December 20, 2026 KST) leaves the earlier direction in place: one memory across conversations, replaceable main, members who choose useful work within their authority, independent review, and no invented activity.
Main confirmed that the private terminal original and the task's transcription agree. The task's creation conversation itself contains no commander words; the nearest captured input alone has unknown authorship and relevance.
The confirmed user outcome is that main may be closed and the unit must still progress. This outcome does not itself adopt a new wake mechanism or change authority.
The desired operations officer is the live main session when one is on and Grok Bot when it is off.
The desired outcome is that a commander comment or spoken message wakes the officer, and goal premortem, the 09:00 daily retro and similar scheduled notices wake the main session.
The commander also expects goal premortem results to appear on the situation board.
The current code posts goal-premortem notices into the main conversation when one can be ensured and writes daily-retro posts on a main-target thread; delivery can reach an idle bound main, but neither starts, resumes nor binds a closed main, and an authenticated Grok Bot contact delivered one quotation and main replied. The quotation’s author and autonomous delegation, starting and replies with main absent remain unverified.
The company index shows a schedule's last result and `workspace show` carries a structured premortem sample, but all goal-premortem results appearing on the situation board is not verified.
The private original remains in the task conversation; this page records the interpretation without quoting or copying it.
[End Picture](<design/End Picture.md>) and [Schedule Durability](<design/Schedule Durability.md>) retain the earlier non-waking decision. Adopting periodic waking or an off-session fallback requires a separate authorized decision and safe verification.

| Earlier picture or decision | Current direction |
|---|---|
| [End Picture](<design/End Picture.md>) kept periodic devices as notices that did not wake main, and [Schedule Durability](<design/Schedule Durability.md>) recorded board-only runs with no per-run main comment. | The desired outcome includes goal premortem and daily retro as wake tasks. Adoption of scheduled waking and the off-session fallback is not established; current code can post to a main conversation and deliver to an idle bound main, but does not start a closed main. |
| [Smallest company](#smallest-company) said to measure response delays and idle cost before changing whether main is continuously staffed. | Main may be closed. Qualify progress by verified consumer results while it is closed, not by main uptime, wake count, session starts or a backlog of reports without judgments; still measure response delay and idle cost to reduce them. |
| The [worker sessions design](<design/Worker Sessions.md>) had main start a session by hand; the operations officer's off-session route was unspecified. | Each machine wakes up to its free-seat count from the existing controller seat clock or peer timer, uses [automatic rotation](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>), skips unusable logins or exhausted balances before creating a session, and checks stall from recorded activity, not elapsed time alone. When main's session is off, Grok Bot is the intended officer; one authenticated contact is observed, but its speaker identity and autonomous wake and delegation are not established. |
| Members choose useful work and a quiet product needs no invented activity. | A wake reads the board efficiently and takes one task that completes an open goal or removes a bottleneck, or continues interrupted work. If no task is useful, performance or code-quality work is eligible only inside an open goal; the session ends after its result or when nothing useful remains, without spinning. |
| Main judges reports, and main-only decisions stay with main. | Unchanged. Report and wait notices reach main and take-time rejection verdicts reach the next taker under existing delivery rules, while landing-review records stay on the board; the commander's direction that review results are delivered automatically is an intended outcome still to verify. A report awaiting judgment is not an accepted result. A closed window, unreachable receiver, vacant role and delegated work authority stay distinct, and no member takes the judging seat or main authority. |

### Boundary of a closed main

| State | What exists | Permitted action and who acts | What must not follow from it |
|---|---|---|---|
| Main window closed | A bound main commission keeps its session bound; the session has no live provider pane, so its route waits or the delivery reading says the session id changed or its pane closed, or that Overlord did not answer. The judging seat still belongs to that main where the consumer held main. | Input waits for the same holder. The current holder returns, or the commander, current holder or enrolled successor may bind when the unrevoked commission, expected generation and enrolled session match under the [workspace rules](<../crates/ac-cli/src/workspace/Workspace Contract.md#delegation-and-consumer-authority>); only the commander creates or revokes the commission. A task whose named consumer never held main keeps its own seat under the [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>). | It is not a vacant role. Do not reroute judging, let a member assess a main-seat report, or start a replacement or Grok Bot because a read found the window closed. |
| Receiver unreachable | The bound receiver is unconfigured, unanswered, unmatched, ambiguous, approximate, busy, holding a question or another attempt; [delivery](<../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) gives each condition its own waiting label. A nonzero draft is an Overlord refusal condition that repeats one record/removal per reading, not a waiting label. | The same holder remains; the operator repairs the named host, pane, question or draft, and the controller takes back a refused attempt on a 409 under the delivery rules. Waiting input stays visible for the next ready receiver. | Waiting is not delivery. Do not type into a nonzero draft or open question, record an attempt before a ready receiver, clear the block to make room, or start another worker for the same task. |
| Role vacant | No unrevoked main commission is bound. Main-following input stays unassigned; a former main loses the judging seat and shows as former, and no one judges a report whose consumer held main. A task whose named consumer never held main keeps that named consumer's seat. | Only the commander creates or revokes a main commission; bind requires the unrevoked commission, expected generation and enrolled session, and the incoming enrolled session can bind itself under its own credential. A task's named consumer that never held main (the commander or another session that never held main) keeps its seat and may judge its own task under the existing seat rules. | A member with only a work grant cannot answer for main, judge a report whose seat is main, or open a replacement role. |
| Authority delegated | A registered member has a scoped grant and route for a named task; the grant records named capabilities and scope among create, work, manage, assess and publish. | The member acts only inside its recorded capabilities and scope; a work grant permits take, work, report or wait; independent critique is review evidence; assessment also requires the current judging seat; the task's named consumer keeps outcome authority. | A work grant alone confers no manage, assess or publish authority; another capability needs its own recorded grant, assessment needs the seat, and no grant is a main commission by itself or permission to start another worker. Existing grants and main-only decisions are unchanged. |

### Reuse and cost

This direction adds no scheduler, daemon, queue or notification store.
It reuses the controller clock and the [goal premortem](<design/reviews/Goal Premortem.md>)'s once-only schedule and run records; the [daily retro](../web/Workspace.md#daily-retro)'s own stored schedule, due window and retro rows; promise notices driven from recorded deadlines and notification marks with no schedule row per promise; the seat loop and peer timer with [automatic rotation](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>); the member skill and worker take/report path; and the existing delivery, relief and exit/stall rules.
Measure the same workload before and after from stored records: wakes or sessions that ended without a taken task or report, delivery attempts or notices per event, repeated checks, time from ready to take and take to report, and token or machine cost where recorded.
Starts avoided because a CLI had no usable login or balance are not currently recorded as a counter; measure them separately during a trial or report that count unknown.
Record the baseline before claiming a reduction; do not count a new notice, retry or verification run as a saving.
The intended savings are fewer sessions by skipping unusable CLIs before a window exists, at most one task per wake, one notice per event or due run, and ending a session when no useful result remains; no speedup is claimed until the paired workload is compared, and the [100 times better](#what-100-times-better-means) measures apply.

### Verification order

Verify from the existing model and fixture boundary outward. Do not let a fixture result stand for an observation that has not run, and stop at the authority boundary each step names.

1. **Boundary and authority first.** Test the four states above separately against the [workspace](<../crates/ac-cli/src/workspace/Workspace Contract.md>) and [delivery](<../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) rules and their Lean models: reading or waiting creates no main authority, judging seat or worker start; a closed window keeps main's seat; a vacant role leaves main-seat reports unjudged; delegation stays inside its grant. Existing evidence is the rules and process/browser fixtures below; per-state screens and a live two-device observation remain.
2. **Wake, rotation and one-task selection on each device.** Exercise the existing seat loop or peer timer and automatic rotation with a usable CLI, an exhausted balance, an unusable login, an unfamiliar folder-trust dialog and a full seat count. A wake takes at most one task, a duplicate timer creates no second reservation or start, and no-work ends without invented activity. Existing evidence is the rotation and peer-start process fixtures; real unattended starts on other machines and actual two-device operation with main closed remain.
3. **Original correction and duplicate delivery.** Check that an amended message keeps its original and reaches a receiver that held the earlier text as one correction, a refusal restores eligibility without retyping another text, and a lost or repeated request leaves one effect. Existing evidence is the [delivery contract](<../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>), Lean/TLA+ rules and process fixtures; an installed two-device correction changing work, interactive terminal handoff and a real Grok Bot retry remain.
4. **Ownership handoff and member exit or stall.** Check relief/commission/bind rules, the judging seat's move to the current main, a former owner's late report refusal, a member's report and exit, and one notice when a running sortie or ready task passes its check. Existing evidence includes one-host controlled completion, provider recovery observations and process fixtures; arbitrary crash, a second-device successor, Claude/SSH adapters and automatic takeover while main is closed remain.
5. **Two-device result without main (closing observation).** On the installed build with main's window closed, let two devices wake through the existing rotation. One takes one task whose consumer or named judge rule allows assessment without the closed main; if its seat belongs to main, stop at the delivered report and leave judgment pending. An independent reviewer on the other device inspects the result, the implementer finishes rework and reports, and only an authorized named consumer accepts. After the first work tranche is exhausted, the next wake checks the open goal and either takes at most one next useful result or stops. Record the main, role, receiver and seat facts, commands, receipts and consumer result. Count neither reports, wakes, session starts nor main uptime as acceptance.
6. **Grok Bot unavailable and connected.** Verify the unavailable case: input for a closed main stays visibly on the board with its waiting or unassigned reason and next actor, and members still progress. Under the appropriate authorization and safe test conditions, verify through Grok Bot itself that a commander comment or spoken message becomes one task, sender and message identity are preserved, edits reach the same conversation, replies return to the right destination, duplicate retries create no second wake, and the screen shows receipt and pending state. The observed authenticated contact and main reply do not establish this connected workflow or automatic handling.
7. **Screen for each condition.** Capture the installed page with `ac workspace look` and browser checks at 390x844 and desktop for a closed main window, each unreachable-receiver reason, a vacant role, delegated work, an original correction, a handoff, member exit or stall, Grok Bot absent or present, a retry or duplicate, and the full goal-premortem board display. Today one phone-width fixture checks a single "missing company lead" line and separate input-state labels; the per-condition screens and installed captures remain to be seen.

### Verified now and still needed

| Condition | Actually verified now | Still needed |
|---|---|---|
| Original correction | [Delivery](../crates/ac-cli/src/workspace/delivery/Delivery Contract.md) rules and process fixtures keep the original on an amendment, deliver one correction to a receiver that held the earlier text, send a text amended while refused as a first text, and require an acknowledgement for the read text. Browser fixtures cover the receipt, later reply and renewed waiting after an edit; local provider observations cover prompt-edit and compact/resume recovery. | Installed two-device delivery with main closed where amended text reaches an active member, is acknowledged by digest and changes work; interactive terminal handoff, a rewound Claude conversation, an interactive Codex terminal start, a person's judgment of recovered context, arbitrary queue depth and long human drafts remain unobserved. |
| Ownership handoff | [Relief](<design/Relief.md>) dry run on a throwaway store (224 ms vacancy), process fixtures for removal/bind/uncertain attempts/route and reply history, the judging seat moving to the current main and former-owner refusal, and the one-host [completion qualification](<design/Conversation Completion Qualification.md>) with controlled idle-claim takeover and independent repair. Provider recovery observations cover local prompt-edit and compact/resume behavior. | Arbitrary provider restart or host lifecycle, a successor or service reload on a second device, Claude/SSH adapters, sustained autonomy, installed assignment while main is closed, and a Grok Bot handoff. The [session recovery](<design/Session Recovery.md>) boundary is still a design. |
| Member exit or stall | Process fixtures for exit warnings, pane close and slot release, a reported worker held while a draft or unread pane exists, idle/working observations and a stale assignment; [goal premortem](<design/reviews/Goal Premortem.md>) records one notice to main for a report, ready task or running sortie past its check. [Worker Contract](<../crates/ac-cli/src/workspace/worker/Worker Contract.md>) states which CLIs close after report and which wait for a clear composer or person. | A live two-device member exit or stall while main is closed, automatic continuation or takeover there, and a stall test based on recorded activity such as last log time. Codex, Claude and Muse draft or unclear-composer exits still wait for a person or exact restart; real unattended starts on other machines and physical peer operation remain unqualified; live terminals and independent provider scans were not observed. |
| Grok Bot connected or not | One authenticated contact on a Grok Bot route delivered a quotation and main replied. The quotation’s author is unverified. The earlier [HTTP entry qualification](<#first-conversation-to-qualify>) did not observe a connection on that entry. Board delivery states distinguish unassigned and waiting input. | The disconnected screen and next-actor behavior for a closed main, and then an authorized connected round trip: a commander comment or spoken message becoming one task, sender and message identity, edits, reply destination, duplicate suppression, receipt, and a per-condition screen. |
| Duplicate handling | Lean/TLA+ models and process fixtures cover repeated request keys, duplicate due runs, one reservation per start, duplicate ticks and restarts, one typed attempt per acknowledgement and refusal undo; the OpenCode limit qualification observed one idempotent repeat against a synthetic provider. | A real duplicate retry across two devices or through Grok Bot, and real external effects after a lost reply. Existing continuation and provider tests use stand-ins; production adapters remain unqualified, and fixture/TLA+ observations do not establish installed delivery. |
| User screen per condition | `first-screen.spec.ts` checks one phone-width home with WIP and standing-check lines and a "no company lead is connected" line; `input-status.spec.ts` checks written, waiting, delivered-not-seen and seen labels per receiver and configured/refused delivery reasons; `ac workspace look` checks the installed rules; the company index lists each schedule's last result and `workspace show` carries the latest premortem sample. The default browser run is headless Chromium; WebKit phone tests are a separate run. | The first-screen line is driven by `main_missing` = no bound main role, so it covers role vacancy only and does not distinguish a closed window, unreachable receiver or delegated authority. The unassigned label `Posted; no receiver assigned` exists in generated labels but no browser test asserts it. The input-status checks are fixture observations without a claim about installed delivery, arbitrary queue depth or a long human draft. Full goal-premortem results on the situation board and separate fixtures, installed captures and reviewed wording for each condition, plus any needed WebKit checks, remain missing. |

Nothing in this section changes a grant, commission, judging seat, publication right or other main-only decision. A verification that would need such a change stops and is raised as a commander or main decision instead.
The private original, credentials, account names, machine addresses and other personal or commercial material stay outside the repository.

## Formal verification outcomes

The [verification prompt](<Lean and TLA+ Verification Prompt.md#connect-the-proof-to-observed-defects>) owns the six defect targets and their present gaps.
The delivery receipt target has a connected sampled check recorded in [Delivery Receipt Facts](<design/reviews/Delivery Receipt Facts.md>); the other targets are planned outcomes, not evidence that those defects are already detected.
Keep the existing [Lean translator and sample comparison](<design/Proofs Replace Tests.md>) until a connected replacement is qualified.

1. Reduce non-annotation code comments first, judged by the linter rejecting them so general, documentation and module comments are 0.
2. Build the reading side: compare each existing rule's generated sample rows before and after and attach only changed rows as a Korean table to the installation decision.
   Pilot the judge-seat rule; the entire Korean changed-row table must fit on one phone screen, and overflow fails the check.
   A person must recognize the changed seat.
3. Extend proof through fact computation beyond the delivered delivery receipt step: the receipt source, generated sample rows, Lean theorem and stored-record SQL correspondence are connected and recorded in [Delivery Receipt Facts](<design/reviews/Delivery Receipt Facts.md>), which owns the current proof boundary and remaining measurements.
   Apply the same connection to another product with the prompt's [small reproduction](<Lean and TLA+ Verification Prompt.md#apply-the-connection-to-another-product>).
4. Model adapter event order in TLA+, starting with token revalidation around wait and execution and stopped-machine progress.
   Reintroduce each defect and check the model property and its correspondence to the actual adapter, with fairness and failure assumptions stated.
5. Cache TLC results by the hashes of the model, configuration, tool version and every transitive module input, including generated modules imported by the model.
   Check that changing only an imported module invalidates the cache, deliberately cause an invalid cache hit and demonstrate its detection, and retain the full pre-merge CI run until selective execution is shown safe for proofs and irrelevant to process tests.
6. Migrate a domain to the [one-way IL source](<adr/Specification Origin.md#later-choice-2026-12-18>).
   Judge by handwritten Lean lines as well as the same-workload comparison of verification time per change, handwritten lines and missed defects.

The [issue review](https://github.com/spilist/agent-company/issues/885) accepts a compact rule and change table in place of a comprehensive claim-to-evidence table.
Record whether each comparison is exhaustive or sampled after the higher-priority steps, and inventory handwritten wrappers with the tests or mutations that expose their faults as candidates for proof expansion.
Limit model-to-implementation correspondence pilots to the two event-order defects above before considering other models.

In parallel with proof qualification, collect representative real slash-log samples, including the changed format, and check that the decoder catches the reintroduced regression.
Bring the external peer-tick script into the repository and exercise its path and key behavior, including the original fault; moving the script alone is not a passing check.
Retain boundary tests where proofs do not cover real formats, files, processes, HTTP or browsers.
After ac is qualified, apply the approach to jangpyo, spkaloud, stdy.blog and slide.stdy.blog, judged by the same outcomes and checks in each repository; start with the prompt's [small reproduction](<Lean and TLA+ Verification Prompt.md#apply-the-connection-to-another-product>) for one transition and screen side effect.

A recorded CI run measured Rust at 449 seconds, web at 404, docs at 167 and formal at 139; proof was not the bottleneck in that run.
Do not infer a speedup from proof alone: compare the same workload and count checks actually replaced.

## Remaining checks within missions

- **Presentation.** On a slow connection, compare first view, direct entry mid-deck, advance and return before and after loading media on demand.
  Separate public comments and moderation from private editing and anchored feedback.
  Follow a change through reordering, side-by-side comparison and HTML and PDF export.
- **Conversation recovery.** Have a person judge interactive handoff in both directions between providers and trace the result to archived event identities.
  Check human origin for both providers, rewound branches, cross-machine recovery and conflicting decisions across relief.
  For [stored sources](<../crates/ac-cli/src/conversations/Conversation Contract.md#stored-sources>), check restore at log length three, tie Lean agreement to the recorded digest and model migration, rebuild and container numbering.
- **Board.** Recheck the [page review](<design/reviews/Page Renders.md>) against current server records, especially whether an answered request still appears under Needs me.
  Verify that comments composed across pages reach main together and that the original author and posting authority survive delivery.
- **Operations.** Connect the [structure view](../web/Structure.md) to observed host and member state.
  Review a week of ownerless [occurrences](<../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) before deciding how to handle them automatically.
  Trace review findings through disposition to the result.
- **Verification.** Check [issue admission](<../crates/ac-cli/src/issues/Issue Contract.md>) across credential boundaries and reconcile external edits.
  Qualify shared runner budgets under contention and extend the journal model to distributed ownership.
  Trace input through receipt, uncertainty and recovery with explicit timing and suspension assumptions.

## What 100 times better means

For the same consumer outcome, compare additional commander interventions, elapsed time from request to use, machine and token cost, repeated verification and publication, handwritten code, false alarms and missed failures.
Pair each cost with an observable quality result.
Separate queue time from execution, local from remote usage, and measured values from missing data.
Keep the baseline, scope and counterexample with the report.
A faster step is evidence about that step alone.

Use [Lean and TLA+](<design/Proofs Replace Tests.md>) to derive decisions and explore interleavings under stated assumptions.
Retire duplicate paths and assertions when their failure modes are covered.
Keep the smallest checks of real boundaries such as browser persistence, process exit, network loss and delivery.
Use temporary faults and screenshots to resolve a specific uncertainty.
Keep evidence that future consumers will need.

## Decisions that changed the picture

These are interpretations of the commander’s recorded corrections from December 9–20, 2026, in order.
The original conversations retain exact words, attachments and permission boundaries.

| Earlier proposal or failure | Governing direction |
|---|---|
| December 9–10 · [Board proposal](<design/End Picture.md#original-board-proposal>) and early phone use | Use the command structure, visual hierarchy and progressive disclosure. A product has lasting concerns. Keep a small adjustable limit on open missions. |
| December 11–12 · Repeated prompts, stale decisions and device failures | Preserve original speech before interpreting it. Show feedback immediately and distinguish receipt from completion. Ask once for a real decision, preserve the answer and test the return path. |
| December 13 · A side conversation had to brief a busy officer | One memory across clients is the destination. Grok Bot is the first intended daily route. Codex and web let us start now. No special handoff skill should be required in normal use. |
| December 14 · Product progress was hidden by work on AC itself | Structure the board around outcomes across products. Keep product ownership and a single chain of responsibility even when work runs elsewhere. |
| December 15 · A link opened a separate terminal, and silence hid stalled work | A link alone failed the control-and-return job. Preserve the AC context. Show what moved even when no decision is owed. Restore periodic anticipation of failure, daily test pruning and learning from PR friction. |
| December 15–16 · A mobile peer changed networks and work crossed repositories | Members pull from shared intent under current constraints. Access should follow authorized use across hosts. Later permission for distributed development leaves publication and credentials separately scoped. |
| December 16 · Direction must outlive a chat goal | Run coordination through AC. Judge success by fewer repeated corrections and stronger consumer results, even after the initiating session stops. |
| December 19–20 · Main closed while reports accumulated without judgment | The desired outcome is that members wake on existing timers and rotation, take at most one useful task and stop when none remains; goal premortem and daily retro are intended wake tasks and Grok Bot the intended off-session officer. Scheduled waking and fallback mechanisms need separate adoption and safe verification. Keep closed window, unreachable receiver, vacant role and delegated authority distinct, and judge by verified consumer results rather than main uptime or report counts. |

When a correction changes the destination or mission order, update this page and align the board.
Keep the source and superseded choice discoverable.
Preserve accepted work and active task contracts when rearranging the display.
A changed requirement needs its own revision and fresh evidence.

The [coverage map](<Operating Coverage.md>) tracks narrower responsibilities.
The [development guide](Development.md) and [tool qualifications](<design/Development Tool Qualification.md>) record implementation constraints.
Check the Aside CLI separately from its browser host on Linux and macOS.
Compare Aside, Playwright and agent-browser on the same task before retiring a harness.
The [workspace delivery observations](<design/Workspace Delivery Qualification.md>), [session recovery design](<design/Session Recovery.md>) and [Overlord adoption](<design/Overlord Adoption.md>) document earlier boundaries.
