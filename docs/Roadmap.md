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
Measure response delays and idle cost before changing whether main is continuously staffed.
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
   The [HTTP entry](<../crates/ac-cli/src/workspace/Workspace Contract.md#connected-conversation-over-http>) answers that surface on this machine and is not yet opened to it: no Grok Bot connection and no request from another machine has been observed.
   The first real connection must show which protocol version the client requests, whether it accepts a port other than 443 and whether its model can supply stable conversation and message identifiers.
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

## Formal verification outcomes

The [verification prompt](<Lean and TLA+ Verification Prompt.md#connect-the-proof-to-observed-defects>) owns the six defect targets and their present gaps.
The delivery receipt target has a connected sampled check recorded in [Delivery Receipt Facts](<design/reviews/Delivery Receipt Facts.md>); the other targets are planned outcomes, not evidence that those defects are already detected.
Keep the existing [Lean translator and sample comparison](<design/Proofs Replace Tests.md>) until a connected replacement is qualified.

1. Reduce non-annotation code comments first, judged by the linter rejecting them so general, documentation and module comments are 0.
2. Build the reading side: compare each existing rule's generated sample rows before and after and attach only changed rows as a Korean table to the installation decision.
   Pilot the judge-seat rule; the entire Korean changed-row table must fit on one phone screen, and overflow fails the check.
   A person must recognize the changed seat.
3. Extend proof through fact computation, starting with delivery receipt evidence: the receipt source, generated sample rows, Lean theorem and stored-record SQL correspondence are connected and recorded in [Delivery Receipt Facts](<design/reviews/Delivery Receipt Facts.md>).
   Its proof boundary still excludes arbitrary-list SQL equivalence, SQLite execution and the real HTTP/overlord path; apply the same connection to another product with the prompt's [small reproduction](<Lean and TLA+ Verification Prompt.md#apply-the-connection-to-another-product>).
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

These are interpretations of the commander’s recorded corrections from December 9–16, 2026, in order.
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

When a correction changes the destination or mission order, update this page and align the board.
Keep the source and superseded choice discoverable.
Preserve accepted work and active task contracts when rearranging the display.
A changed requirement needs its own revision and fresh evidence.

The [coverage map](<Operating Coverage.md>) tracks narrower responsibilities.
The [development guide](Development.md) and [tool qualifications](<design/Development Tool Qualification.md>) record implementation constraints.
Check the Aside CLI separately from its browser host on Linux and macOS.
Compare Aside, Playwright and agent-browser on the same task before retiring a harness.
The [workspace delivery observations](<design/Workspace Delivery Qualification.md>), [session recovery design](<design/Session Recovery.md>) and [Overlord adoption](<design/Overlord Adoption.md>) document earlier boundaries.
