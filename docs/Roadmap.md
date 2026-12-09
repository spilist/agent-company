Build a usable company through small consumer-visible results, starting with development tools and one real formal contract.
The sequence follows the [accepted decisions](Decisions.md); runnable commands belong to [development](Development.md).
The [operating coverage map](<Operating Coverage.md>) tracks narrowed behavior and unmigrated responsibilities against original intent.
The [intent-restoration flow](<design/Intent Restoration.md>) is qualified for delegated decisions and conversation-based knowledge; its [record](<design/Delegated Workspace Qualification.md>) preserves the observed limits.

The [growth gate research](<design/Growth Gate.md>) records the legacy size checks and the unresolved measurement decisions for the requested new gate.

## Development foundation

Use actual owned inputs and representative violations to qualify each tool before treating its gate as complete.

| Area | Remaining work |
|---|---|
| Structure | Extend the existing duplication and dependency-use checks with boundaries when new owned crates or packages require them. |
| Rust | Cargo-deny now checks advisories and sources; reconsider nextest and build/cache tools when a measured bottleneck justifies them. |
| Web | Oxlint and rev-dep complement type, accessibility and browser checks; qualify tsrs when stable and useful for the Svelte integration. |
| Formal methods | Extend the rule IL for demonstrated needs; expand the bounded journal model when distributed adoption and ownership are introduced; move the remaining domains to the [translated rules and single comparison](<design/Proofs Replace Tests.md>). |
| Issue admission | Extend the [local admission adapter](<../crates/ac-cli/src/issues/Issue Contract.md>) with credential boundaries and reconciliation of external edits. |
| CI and machines | Extend the hosted verification workflow with shared resource budgets and queue/latency measurements for self-hosted runners. |

Here, tsrs is the Rust implementation of the TypeScript compiler, not the Rust-to-TypeScript type exporter.
The [tool qualification](<design/Development Tool Qualification.md>) records adopted gates, failure probes and deferral reasons.
Compare tool correctness and cold, warm, no-op, and small-edit cost on the same revision and host.
Judge scheduling by observed user waiting time, including agent and CI contention.

## Smallest company

Use the [conversation importer and context reader](<../crates/ac-cli/src/conversations/Conversation Contract.md>) to trace implementation work back to preserved intent.
The [operations journal](<../crates/ac-cli/src/journal/Journal Contract.md>) now connects preserved requests to missions, tasks, sorties, reports and consumer assessments through CLI operations, with a [shared snapshot view](../web/Journal.md).
The [live workspace](../web/Workspace.md) adds native request and comment intake, explicit session assignment, a durable CLI inbox and source-backed delegated technical assessment.
Its receiver contract supports existing Codex and Claude sessions without claiming that registration proves liveness or that inbox reads start a turn.
The [wiki publication boundary](<../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>) adds reviewed Markdown conclusions from general conversations, complete message coverage, original-grant recovery and visible invalidation after new input, requirements or file changes.
The [workspace delivery contract](<design/Workspace Delivery.md>) now has an [installed local Codex qualification](<design/Workspace Delivery Qualification.md>) for autonomous content reads and receipts, with uncertainty and routing fences.
The [conversation workspace](<design/Conversation Completion Qualification.md>) now has an actual local Codex observation from ordinary input through claimed work, same-task successor takeover and an independently discovered repair under standing responsibility.
The earlier [pilot](<design/Conversation Workspace Qualification.md>) and [recovery attempt](<design/Conversation Pilot Recovery Qualification.md>) remain failed windows; the later [direct-start correction](<design/Workspace Delivery Qualification.md#direct-start-correction>) reused the established native path.
Extend this bounded result to sustained operation and provider recovery, measure aggregate coordination cost, and add MCP only for a demonstrated consumer need.
The [session recovery design](<design/Session Recovery.md>) and [long-session scaling work](<design/Conversation Scaling.md>) record the current recovery boundary, measurements and remaining work.
The stored-source models are narrower than their [contract](<../crates/ac-cli/src/conversations/Conversation Contract.md#stored-sources>): check the restore model at a log length of three, tie Lean's agreement to the recorded digest, and model migration, rebuild and container numbering.
The checkout hook captures Codex and Claude Code input, supports compact/resume recovery for both, and gives a new session of either CLI the latest other session in the same checkout; the [qualification](<design/Context Recovery Qualification.md#cross-provider-handoff>) records the observed bounds.
A new session is offered the latest predecessor whose provider records interactive use, and the measured hook costs on the actual long Main source are recorded there.
The archive now imports Claude Code transcripts with the same snapshot digests and event identities as Codex logs, observed on the actual first Claude session in an isolated store.
It does not yet hand off across checkouts or machines, select among rewound Claude branches, or activate recovery for a separately running Main.
Next have a person judge an interactive handoff in each direction, then have the handoff name archived event identities, and migrate journal source admission for Codex events to the established-human-origin rule that Claude Code events already follow.
The [structure view](../web/Structure.md) already renders the authored operating model; connect its authored structure to observed garrison and member state as those adapters become available.
Use the journal for real ac improvements and qualify each new operating boundary before expanding orchestration.
The local journal qualifies competing claims, interruption, restart and requirement changes; extend this to main handoff, disconnected hosts and conflicting decision adoption.
Add multiple hosts, CI resource coordination, and product adapters through the same contracts.

Before replacing runtime behavior, trace each existing trigger through its state owner, delivery path, receiver, and recovery evidence.
The [runtime research](<design/Initial Design Research.md#live-session-delivery>) records inspected paths; the [isolated CLI qualification](<design/Live CLI Delivery Qualification.md>) establishes local autonomous responses from both engines and records the remote authentication limit.
The Codex app-server connector is removed under the [overlord adoption](<design/Overlord Adoption.md>).
A [terminal connector](<design/Workspace Delivery Qualification.md#terminal-panes>) now types isolated input into Claude Code and Codex CLIs open in tmux panes, holding back for a draft.
The installed workspace has delivered once each to one enrolled Claude Code pane and one enrolled Codex pane.
Next deliver over SSH to an authorized host, and check OpenCode and Muse screens.
A conversation can carry a [hold](<design/Delivery Class.md>): automated input waits and leaves as one batch, while input from a person or an agent and conversations without a hold start a turn at once.
The installed workspace held three probe events for a minute and delivered them to an enrolled Codex pane as one batch.
The page opens from the commander's [tailnet identity](<design/reviews/Tailnet Identity.md>) without a typed access key.
The commander set the direction for the legacy watch loop on 2026-12-08: main's first duty is conversation with the commander, and most of what that loop sends to main is not an event that needs a turn.
In its last seven days the loop passed 2,570 lines to main, of which 207 were the commander's comments.
Answers to a request return to the conversation that asked; standing conditions such as a stalled queue, a red main or a stalled deployment appear on the board without waking a session; an event with no owner gets one noninteractive run that fixes it, hands it to an owner or raises it to main.
The line that asks main to supply missing Korean titles is not migrated.
Review-round findings stay with main, and the open question is how to make them more useful input, not fewer.
A probe that posted failed systemd units as comments and a Claude Code wake hook were built and removed under this direction.
[Standing conditions](<design/Board Conditions.md>) can now appear above the boards as current levels reported by host checks, and turn unknown when their reporter goes quiet.
The first step of the [duty run](<design/Duty Run.md>) is built and not yet installed: each [occurrence](<../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) of a condition is recorded, posted once to the owner its check names or to main, shown with who was told, and counted per week, and a silent reporter is one outage that the controller raises to main.
The installed workspace shows nine such conditions for the legacy runtime on one host, and the legacy loop still wakes main for them.
Each machine now keeps a fixed number of [work slots](<../crates/ac-cli/src/slots/Slot Contract.md>), reused by one claim after another, for reviews, probes and implementation.
Their rules were then [reduced](<design/Slots Less.md>) to claims that last until released, after a claim lapsed unnoticed while its work waited for review.
Next install that step, name owners in the host's checks and read a week of ownerless occurrences before deciding on the provider run, keep [original statements](<design/Original Statements.md>) once and readable alone, then trace review-round findings from finding to disposition to result.
A session takes the main role by [relief](<design/Relief.md>), a skill over the existing commission requests; the first relief on the installed workspace, from the Codex main to the Claude Code session of this checkout, is next.
Before main's conversation moves here, settle [who may write under which name and where](<design/Workspace Authority.md>): agents have written as the commander, and any registered identity can comment anywhere.
The page now shows what the server reads and decides little itself; its [review](<design/reviews/Page Renders.md>) leaves open that an outdated interpretation still counts under **Needs me**, that currency compares wall-clock times, and that the latest-input status, the pane's related work, the knowledge panel's selection and the commander's name are still decided in the page.
Carry over two behaviours of the legacy page when main's conversation moves here: comments are written first and sent together, and sent comments from every page reach main in one turn.
The commander decided on 2026-12-09 that panes, agent state, typing, the live terminal and push belong to overlord; the [adoption design](<design/Overlord Adoption.md>) fixes the boundary, what ac deletes and the order of work, beginning with the Linux port and one delivery by hand.
Cover local tmux and SSH delivery, busy sessions, interactive questions, disconnection, uncertain submission, and main reassignment.
Migrate the existing watch loops, cron jobs, hooks, and services with explicit ownership and old-trigger shutdown; live input delivery does not depend on the later web terminal renderer.

## Machine files

The [read-only machine browser](<design/Machine Files Qualification.md>) is installed for one Linux host, with the original report → screenshot → source → conversation journey observed on desktop and mobile emulation.
The [specification](<design/Machine Files.md>) and [runtime contract](<../crates/ac-cli/src/workspace/files/Files Contract.md>) own exposure, native browser authority and observation meaning.
Choose a machine and exposed root, navigate its directory tree, and open files directly in the web workspace.
Use browser-native display and playback, with additional renderers for selected formats such as Markdown.
Keep Markdown source and rendered views connected to the original file, with relative links and assets resolved in that filesystem context.
Offer opening or downloading formats the browser cannot display.

Retain read-only browsing, load directory contents as needed and preserve navigation position when extending the qualified host boundary.
Show the host, path, and observed version, and handle changed files and disconnected hosts explicitly.
Keep active file content isolated from the application context and reuse established renderers.
The initial qualification covers bounded large-directory work, native playback, relative links and reconnect; qualify physical mobile browsers and other hosts separately before extending those claims.

## Terminal integration

Reuse the incoming terminal and mobile keyboard implementation when available.
That implementation is overlord, and the page links to it instead of drawing a terminal, as the [adoption design](<design/Overlord Adoption.md#page>) describes.
Keep terminal sessions connected to their goals and conversations without blocking the earlier company or file-browser work.

The [growth gate](<design/Growth Gate.md>) limits individual handwritten source files and reports category totals.
