---
profile: design
---

One person directs work across repositories, machines and agents through a single organization.
The commander can think aloud, decide and correct course from any connected conversation without checking which session is free or carrying a summary between them.
ac preserves the evidence and coordinates the work.
The web workspace gives the whole picture and room for detailed decisions.

## One memory across conversations

The destination is continuity across interchangeable clients.
The first intended daily conversation is with Grok Bot, with ac operating behind it.
Start with Codex and the web workspace, which already have real consumers.
An adapter can expose status, evidence, recorded statements, goal proposals and decisions through the existing authority rules.
Which operations to offer through MCP and how to reach the service privately remain open.

This updates the operating assumptions behind S9–S16 below.

- **S11 and S14.** Preserve the original speaker, source, order, revisions and gaps as input arrives, even while main is busy.
  Distinguish a user's words from a client's summary, an interpretation from a decision, and permission from execution.
  Show what was recorded, delivered, read and acted on separately.
  A correction should reach the affected work with its evidence, without sending every transcript to every worker.
  The commander can inspect and correct the current understanding.
  Ordinary conversation requires no handoff command.
- **S12, S15 and S16.** Keep one point of accountability across the company.
  [Relief](Relief.md) changes the holder of a role.
  It does not transfer ownership of the organization's memory.
  Move routine observation and retries to the controller, implementation and review to workers, and exceptional judgment to the responsible person or officer.
  Measure delays and idle cost before changing whether main is continuously staffed.
- **S10 and S13.** A worker asks for the capability needed, such as an authenticated browser, a particular device or a permitted release environment.
  Recheck the host, tools, quota and free capacity at assignment and reserve the work once.
  Show readiness, actual start, delivered report and acceptance separately.
  The current [worker contract](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md#peer-readings>) limits automatic starts to the controller's host.
- **S9 and S17.** Set daily priorities once for the person.
  Keep [work in different repositories](<Several Repositories.md#one-goal-across-repositories>) under the goal it serves.
  Leave quiet projects alone until a request or an observation warrants work.
  Count lost and duplicate instructions, time the person spent waiting, idle checks, tokens, CI time and redundant code removed.

## Original board proposal

On 2026-12-09 the commander wrote the end picture of ac as one web product with a status board and overlord's terminal, in workspace comment `3c5c0b99-0015-452e-a456-65c325e8db3c` (Korean, kept verbatim in the store); every "S" number below is a statement of that comment.
He asked for an embed twice more: in comment `15bb4063-8a3f-448f-93eb-1e4132db912c`, written when the file link already existed, "왜 오버로드의 좋은 UI (모바일 키보드 포함) 은 전혀 안보이는 거지? 그게 핵심 중 하나인데", and in the terminal that day, "나는 오버로드 ui를 ac가 내장해서 하나로 다 통합하고 싶은데", which main relayed and no workspace record holds.
Main read that as drawing overlord inside the board, and on 2026-12-09 he corrected it in comment `fb12748a-e941-4059-9ee3-2649983791fd`: no overlord screen under a post-it, a link is enough, and ac should still feel like one product with overlord fully integrated; the decisions he has made since the first revision are listed under the recommendation.
The inventory, estimates and numbered steps below describe that earlier baseline.
See the [workspace guide](../../web/Workspace.md) for the current product.
This note restates the picture, maps each element to what exists and to its owner under [principle 6](<Extension Structure.md>), chooses how the board joins overlord's page, and orders the smallest steps he can judge on a phone; it implements nothing, and its [review record](<reviews/End Picture.md>) holds what reshaped it.
Overlord was read at `fe53c9c` and the legacy runtime and ceal's atlas by delegated readers; the reviewer confirmed at `c0ddd1c` the overlord facts its record lists, the other overlord line numbers and the legacy counts are unchecked, and each size is an estimate.

## Existing practice

The picture, in the commander's order; a statement he marked as unsure keeps his doubt.

- S1: the web UI has a terminal mode and a board mode; terminal mode is overlord almost as it is.
- S2: the board follows Tufte and Few strictly as the legacy board did, in overlord's style, using the design atlas concept of ceal so that overlord's design system serves the board; that system may be sent to overlord as an atlas pull request.
- S3: the board uses the good parts of terminal mode too: the mobile keyboard, the file explorer, the preview.
- S4: terminal mode may be the board zoomed in, so zoom instead of modes; "if joining them is forced, separate them", and later "can terminal mode be level 3 or 4? It feels like a different layer".
- S5: use the company metaphor as far as possible, with the legacy structure chart as reference; progressive disclosure, giving commands that find context instead of context; dragging anywhere to comment was very good, but "I do not know whether it suits ac plus overlord".
- S6, level 0 at `<tailscale-url>/<repo-slug>`: decisions I must make, goals, areas and other whiteboards; a goal opens its whiteboard; a new conversation moves by itself to a whiteboard or opens one; a decision is a rich post-it inside a goal.
- S7, level 1 at `/<repo-slug>/<whiteboard slug? id?>`: post-its; a goal's board also shows its completion conditions, what is being done for each and recent results; completing a thread creates one wiki page of its conclusion, which may raise decisions or issues, "a Decisions Made section?".
- S8, level 2 at `/<repo-slug>/<whiteboard>/<thread-id>`: almost all his communication; when a post-it asks him to type in a terminal (`aws login`, `sudo`), one press opens an overlord temporary terminal and returning is easy.
- S9: an index of the company's parts (organisation, statistics, retrospectives, prompts, automatic devices, perhaps ADRs), "maybe on level 0, or a sidebar"; and every product always runs e2e and collects self-feedback where Lean and TLA+ do not reach, asked as a question for ac.
- S10: machines share one tailnet; a machine's usable CLIs and accounts are described on that machine, "a settings file? a Rust daemon?"; every agent is a CLI in tmux that starts its own subagents inside that machine's slots and sees level 0 as a person does.
- S11: every statement of his is recorded and main reacts, by a skill for reacting to comments, and sets goals, completion conditions and priorities; comment handling "is still my biggest worry" and he wants to discuss it again; main starts a session for what he wants at once, perhaps on any free slot of the farm, with results delivered well.
- S12: a cron job managed by ac starts, when a slot is free, a very simple prompt that uses a "company member" skill (state, communication, like the legacy charter), and the session says on the board why it does what, "probably through GitHub"; "I do not know yet whether this is best".
- S13: started sessions rotate over the machine's CLIs, and skipping one on exhausted credit or by setting is very easy.
- S14: agents on different machines talk by mail, delivered periodically; main, by its own judgement or his order, phones instead, "tmux ssh 를 직접 조작", to give a running session a goal or exit it.
- S15: periodic devices need thought, all periods adaptive; "what was the duty officer to handle?"; "should the n-hourly self-check really hang on main? I do not know"; a daily retrospective at nine, design and critique before work, outside and perhaps inside reviewers.
- S16: all sessions interactive "may not be best"; leave that choice to each agent through a very simple skill.
- S17: statistics shown: wasted sessions, token efficiency, CI wait and run time, code growth; and "sad" that the send shortcut and more from the legacy page do not work.

The original inventory uses "O" for overlord and assigns each owner under principle 6.

| Element | Exists | Missing | Owner |
|---|---|---|---|
| Level 0 (S6) | One page at `/agent-company/`: Conditions line, Goals line, the decisions waiting for the viewer first, a board per target, and a three-depth switch labelled "Semantic zoom" (`web/src/routes/+page.svelte:22,182`) | The [areas](../Areas.yaml), which are named and not yet drawn | ac |
| Whiteboard (S6, S7) | A board is a thread's `Target`: `main`, `mission`, `task`, `session`, `document` (`workspace/types.rs:31`); a goal's row has `met`, `work`, `standing` ([goal conditions](<Goal Conditions.md>)) | A board for a free topic; recent results on a goal's board; an operation that moves a thread to another target (none in the operation list) | ac |
| Post-it (S7, S8) | A thread with `comment`, `frame`, `interpret`; 36 threads on 2026-12-10 | An address; selection lives in `localStorage` key `ac.canvas` | ac |
| Decision (S6) | `question` and `answer` records with options, respondent and `affects`, drawn by `QuestionCard.svelte` inside the thread and listed first on level 0 by `Decisions.svelte` with age, goal and a link to the post-it; one is waiting today | The separate grounds page with pictures that the legacy `DecisionCard` opened | ac |
| Wiki on completion (S7) | `propose`, `review`, `dispose`, `publish` under the [wiki contract](<../../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>); three publications | A decisions section; a proposal asked for when a thread completes | ac |
| Terminal from a post-it (S8) | O: `POST /api/terminal-create`, `/t/<host>/<pane>`; ac calls the first for [workers](<Worker Sessions.md>) | The button, a session's pane in the snapshot ([adoption](<Overlord Adoption.md#page>), not built), the way back from overlord to the post-it | O acts, ac asks |
| Files, preview, keyboard (S3) | O: `/f/<host>?file=`, linked from stored paths ([guide](<../../web/Workspace.md#open-a-stored-path>)); the explorer inside a pane's page; the keyboard in `VirtualKeyboard.svelte` | Any of them visible on the board | O |
| Company metaphor, index (S5, S9) | The [vocabulary](<../Company Vocabulary.yaml>) and `web/dist/company.html`, opened in the page; O renders Markdown, so an ADR opens at `/f/` | Links to devices, statistics, retrospectives, prompts | ac |
| Addresses (S6 to S8) | None below the slug, which `server.rs:116` fixes | Routes, a server fallback for deep paths | ac |
| Machines, CLIs, accounts (S10, S13) | O: `/api/sessions` names the agent per pane, `/api/quotas` gives windows per hashed account, `/api/peers` the machines | The ordered list `AC_WORKER_AGENTS` (worker step 3); a skip a phone can set; account names, which O hashes | O observes, ac chooses |
| Level 0 for agents (S10, S5) | `ac workspace show` and `inbox`; the snapshot was 1,048,249 bytes today | A short text of level 0 with the commands that open each part, as the legacy `radiator.txt` | ac |
| Cron sessions, member skill (S12) | `ac worker start` and `pass` by hand (step 1 merged); skills `relieve`, `critique` and `member` | A session main starts with one line (step 12); the timer (worker step 2) | ac decides, O starts |
| Mail and phone (S14) | A comment is typed when its receiver is idle; the [hook channel](<Reaching A Busy Receiver.md>) carries the commander's words into a turn; O types keys into a pane | Other hosts (adoption step 5); a record of a phone call | ac records, O types |
| Periodic devices (S15) | Controller, `ac workspace watch` checks with occurrences, [duty run](<Duty Run.md>) step 1; the legacy ran 15 timers and 12 kinds of wake | A list of what runs here; retrospective; pre-mortem | ac; O has none |
| Statistics (S17) | `occurrences` per week; the [growth gate](<Growth Gate.md>) totals; O: `/api/metrics`, quotas | Wasted sessions from worker records, tokens (the legacy never measured them), CI times | ac for records, O for machines |
| e2e self-feedback (S9) | Playwright on fixtures in `make web-verify` | A run against the installed build | ac |
| Legacy page (S5, S17) | The composer sends on Ctrl or Cmd with Enter (`Composer.svelte:37`) | Write first and send together, the page-wide Ctrl or Cmd with Shift and Enter, comment from a selection (`report_comments_web/client.js`, 704 lines) | ac |

The duty officer he asks about in S15 is the duty run: it handles an occurrence of a standing condition that nobody owns, by one noninteractive run of at most twenty minutes that fixes it, hands it to an owner or raises it to main; today only its first step exists, which records the occurrence and posts it once to the owner or to main.

Three corrections to main's reply `reply-end-picture-20261210`, read as an opinion.

- "A whiteboard, the threads' parent, is new": the parent exists as `Target`, and a goal is already a board kind; what is missing is the address and a free topic.
- "Mail is the existing batch delivery": a [hold](<Delivery Class.md>) batches only reporter engines, and an agent's comment "never waits" ([guide](<../../web/Workspace.md#hold-automated-input>)); mail today means typed when idle, on one host.
- "Overlord's design system as an atlas" needs no pull request: overlord serves `/design`, an atlas of its real components from fixtures (`web/src/DesignAtlas.svelte`); what is missing is the board's own specimens.

## Comparison

Overlord's frontend is Svelte 5 with Vite and no SvelteKit, 86 files and about 19,900 lines embedded in the daemon, with one hand-written router, root-absolute paths throughout and no base path.

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Two origins joined by same-tab links, with a way back and one look | Nothing is drawn twice and ac's page gains no terminal. Costs a board entry in overlord's sidebar, kept on our branch, the phone back repair there, and the board in overlord's tokens. | His decision in `fb12748a`. Unrepaired, a direct load of `/t/` on a phone replaces the entry with `/` and pushes the terminal (`App.svelte:414-418`), so the first back shows overlord's list. |
| A frame of overlord inside the board | A post-it and its terminal on one screen, two origins kept. Considered, built as a spike and dropped by his decision, not by a defect. | The spike worked in headless Chromium at a phone's width with touch and on a desktop: overlord's keyboard typed a command inside the frame, and one back left without overlord's list once overlord skipped its list push when framed; no real phone, iOS or WebKit was observed. It needed a configured ancestor in overlord's frame rule (`http_util.rs:129-130`), a `frame-src` in ac's policy and no list push when framed. |
| A same-origin proxy of overlord under ac | One origin and one address bar. Breaks on absolute paths, the Host and Origin allow-lists, absolute peer addresses and the service worker scope, and lets the board's origin send raw keys. | The tailnet login rule holds "only where the origin serves nothing but the workspace". |
| Overlord's terminal as components or custom elements in ac | A native board terminal. `Detail.svelte` takes about 35 props from its `App`, and its calls would come from ac's origin, which must then be in `allowed_origins` and so may call `/api/keys`. | Overlord has no library entry. |

The link keeps the adoption's "two origins, links only".
The board's origin can already make an agent act: a comment posted there is typed into the receiver's pane by ac's server, and the page holds the commander's bearer token.
What it cannot do is send raw keys or reach a shell with no agent in between, because ac's origin is never added to `allowed_origins`, whose members may call `/api/keys` (`routes.rs:131-147`).
With no frame, overlord keeps `X-Frame-Options: DENY` and its frame rule unchanged, and the frame's one added risk, a compromised board page drawing over the terminal to steer his taps, does not arise.
A script in the board page could still post as the commander, and after step 4 ask ac's server for a shell that it cannot type into; the page's escaping prevents such a script and its policy does not (`script-src 'self' 'unsafe-inline'`, `server.rs:287`), so removing `'unsafe-inline'` stays worth doing, is not part of step 1 and leaves ac's policy as it is.
The way back is the one new surface: overlord is started with the board's address, a link from the board names the post-it it came from, and overlord's board entry follows that name only when it lies under the configured address with its origin, and otherwise goes to the configured address.

One product is a feeling made of four things, none of which draws overlord inside ac.
The link opens in the same tab, so nothing appears beside what he was reading.
Overlord's sidebar, the rail on a phone, has an entry for the board, which returns to the post-it he came from; ac's header has a "Terminals" entry in the same place.
On a phone one back press returns, because our overlord branch does not push its list for a visit that came from the board.
Both pages use overlord's tokens, which is why that step moves up: the same look is what stops a page from "suddenly appearing".
The sidebar and the back repair stay on our overlord branch; he wrote that they need not go upstream.

Terminal is a separate axis, not a zoom level.
Levels 0 to 2 contain each other: a project holds boards and a board holds threads, so one address nests in the next.
A pane is not contained in a thread: main's pane serves every thread on main, a shell pane serves none, and a thread outlives the pane that worked on it.
The two axes meet at the session, so a post-it links to its session's pane and a record's address never contains a pane.
The address levels replace the page's depth switch: level 0 draws boards as **Overview** does, a board address as **Working**, and a thread keeps its own evidence sections.

## Smaller alternative

Considered: the link as it is today, in a new tab, with no way back and two looks.
Dropped because he wants nothing to appear suddenly, and its return fails on the phone as shown above.
Considered: a new whiteboard record for free topics now.
Left to step 11, since the main board holds such conversations today.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Which board a thread's address names, and that a stale board segment resolves by the thread id to the current board | Lean | | |
| Which questions level 0 lists first: current, waiting, with the connected identity as respondent | Lean | | |
| Who may open a terminal from a post-it: the commander | Lean | | |
| Who may make a phone call, step 13: a session holding main's commission, through its own credential; the page's token reaches no route that sends keys, so the commander orders main | Lean | | |
| Reading the address, calling overlord and building the link and its way back | Handwritten | The browser and HTTP are outside the model. | The browser suite opens each address and the process test's stand-in overlord answers the create. |

## Recommendation

Adopt the link, and make the two pages one product by the way back, the header entry and the shared look.

1. A record that meets a live pane or a file links to overlord in the same tab: a post-it's session, its terminal, a stored path.
2. Overlord stays its own origin and its own product; what it lacks goes to it, and only its sidebar and back behaviour are adjusted on our branch.
3. The board takes overlord's tokens next, then becomes addressable, with a board segment that is the target's id with its kind, since titles change.
4. The product's [areas](../Areas.yaml) are named in the repository and level 0 later shows them beside the goals.
5. Every other element he asked for has a step or a question below.
6. Several repositories and the company level above them are designed in [several repositories](<Several Repositories.md>), which shifts these levels down by one.

Steps, each judged on the phone; the numbers are kept from the first revision because work in flight cites them, and the order is now 1, 5, 2, 3, 4 and then as numbered.

| Step | What the commander sees | Size | Deletes |
|---|---|---|---|
| 1 | A post-it with a live session shows that session's state and a same-tab link to its pane; overlord's sidebar or rail brings him back to that post-it, one back press does too on his phone, and ac's header has "Terminals" | being reworked from the spike; not sized again | The spike's frame, its "larger" button and the frame settings |
| 2 | `/agent-company/<board>/<thread>` opens that post-it, reload stays there and a link can be sent; the thread id alone finds its board | web 60, rust 15, lean 15 | `selected` and `target` in `ac.canvas` |
| 3 | Level 0 starts with the decisions waiting for him, each answerable in place with its age and goal, and boards drawn by address level; the composer sits inside the post-it it writes to and a board has only a separate "new post-it" entry, judged on desktop and phone | web 90, lean 10 | The **Needs me** filter, the depth switch, `depth` in `ac.canvas` and the page-wide composer row |
| 4 | A post-it's terminal button opens a shell in overlord by the same link; a stored path opens its preview there, and the pane's drawer is the file explorer | rust 60, web 20 | The new-tab file link |
| 5 | The board in overlord's tokens, and `/agent-company/design/` with post-it, decision and goal row from the test fixture | web 400, mostly replacing 220 colour literals | Those literals and the sizes typed into the page's styles |
| 6 | Overlord's keyboard under the composer on a touch screen | overlord pull request for a package entry and its own variables, web 150 for caret, `inputmode` and Hangul glue | Nothing |
| 7 | Comments written first and sent together, the page-wide send shortcut, and a selection quoted into a new post-it on levels 0 to 2 | web 80 | Nothing; replaces 704 legacy lines |
| 8 | A goal's board lists its recent reports and publications; completing a thread asks its receiver to propose the conclusion with a "Decisions made" section | rust 40, web 30, lean 10 | Nothing |
| 9 | The company view links devices, retrospectives, prompts, wiki and, through `/f/`, ADRs | web 30 | Nothing |
| 10 | `ac workspace show` gains a short text of level 0 with the command that opens each part | rust 40 | Nothing |
| 11 | A new conversation files itself: main moves it to a board, or opens a free-topic board when it fits none | rust 40, lean 20, web 20 | Nothing |
| 12 | Main starts a session, with no timer, by one line that names the member skill and a goal's condition; the timer of [worker](<Worker Sessions.md>) step 2 waits for what this experiment shows | as designed | The fixed prompt text |
| 13 | A phone call is recorded: main types into a session through overlord, on another machine over its peer or ssh, and the post-it shows who typed what | rust 40, lean 10 | Nothing |
| 14 | Statistics from worker and journal records on the index | not sized | Nothing |
| 15 | The browser suite at phone width against the installed build with a throwaway store, as a standing check | not sized | Nothing |
| 16 | Level 0 lists the five areas beside the goals, each with its present readings and open goals, as the [areas design](<Areas.md>) says | not sized; one field on a goal | Nothing |

Step 3 moves the composer because he found the comment UI "very strange" in comment `4d2ded4c-f79b-48ed-8d74-0d7d3ab0c512`: on desktop he could not find where a comment goes, and did not imagine that the one composer row writes to whatever is open in the side pane.
Steps 1 and 4 pass the session's pane and `/api/terminal-create` through ac's server.
Step 5 ends the white dashboard look of the [visual language](<Workspace Visual Language.md>) he asked for on 2026-12-08, since "the style itself is overlord's" and overlord is dark only; Tufte's and Few's rules stay, as rules about ink and not palette.
Step 5 takes the 13 variables of `/ext/theme.css`; the keyboard also reads `--accent-fg`, `--accent-strong`, the safe-area variables and its own sizes from `web/src/app.css`, which step 6 brings.
Step 7 puts the quote in the comment's body, so no record changes.
Step 15 differs from main's proposal of a worker driving the real store: the visual language rules "do not create a new user message merely to inspect the installed real thread", and a check costs no session.

Decided by the commander since the first revision, in comments `2fe22124-73ff-4a1d-b4d5-cb637258f366` and `fb12748a-e941-4059-9ee3-2649983791fd`; the [review record](<reviews/End Picture.md#decisions-since>) keeps the trace.

- One product: "'제품' = 리포를 뜻했던 것. 지금은 agent-company. (overlord가 해야 하는 영역은 그쪽에 맡김. 우리가 주요 컨트리뷰터이긴 하지만)". The product is this repository and overlord's domain stays overlord's; the question is closed.
- No frame: "'포스트잇 아래에' 오버로드 화면을 그리는 걸 원치 않음. 그냥 링크로 이동하면 됨. 이것도 레스 벗 베터.", and yet "ac는 오버로드를 완전히 통합한 한 제품처럼 느껴지면 좋겠음. 갑자기 새로 뭔가 뜨는 게 아니라."
- Areas: every product has them, and ac starts with main's five, as disjoint as possible; the question of when is closed for areas, and a free-topic board waits in step 11.
- Onboarding (`55e02f5c-aa04-49e9-9a04-3ea5ccce4e6b`): the names stay for now, and the fifth area includes how a new developer in a new repository gets with ac to operating a software factory, what is asked of that person first, and whether that needs "ac init 같은 명령어" or an install page; nothing of it exists and no step here builds it.
- Worker CLIs: "cli는 무조건 yolo로 띄운다. 다만 복구 불가능한 무언가는 내 결정으로 올려주길 바라는데". Every worker CLI starts in its no-ask mode, and what cannot be undone is raised to him as his decision before it is done; for a product only he uses, such as ac developing ac, nearly everything may proceed, and main named rewriting pushed history, deleting the installed store and anything that leaves for the outside as what still goes to him.
- This removes the confinement of a Codex worker to its slot's folder, which main stated when accepting it.
- Deployed products: for one with users he expects one-way and two-way decisions, feature flags and rolling deployment to be possible, doubts that ac should support them natively, and prefers extension points as overlord has. Main's position: ac holds only the judgement that an act cannot be undone and its record, a product's extension says what is irreversible and how it deploys, and no extension point is built until a second product needs one.
- Sessions, an experiment in his words ("모든 건 실험임"): main, without cron, starts a session and gives it one line such as "중대원 스킬을 사용해서 목표 5의 조건 x를 수행하라". He judges it by the weekly token limits being spent meaningfully while the product really advances, and main counts for each session what it received and what it left.
- The earlier recommendation argued from 257 legacy timer-started sessions of which 232 opened no pull request; those were non-interactive runs, and an interactive session under a member skill had never been tried there, so the count says nothing about this experiment and the condition drawn from it is withdrawn.
- Periodic devices run separately and only let main and the team know the situation (`4d2ded4c-f79b-48ed-8d74-0d7d3ab0c512`); the n-hourly self-check of S15 is a task or a separate run that leaves its result on the board, and main is not woken.

- The board's look and structure, on 2026-12-09 and 10 in `adfea0b9-6538-4a6d-9d82-3d205176b0a7`, `b2a73086-e3da-4fa8-b4c7-9bb356b8025a`, `02d723d7-d7c3-4a77-a86f-25e5610671a1` and `34ad7a2a-dd9c-4b56-ad50-65610453201d`, after he judged the first themed board "전반적으로 안 좋음":
  - the layout is overlord's: a left sidebar with decisions, goals, areas and other boards, collapsible and a rail on a phone, and the chosen whiteboard on the right; a post-it does not cover the sidebar;
  - a whiteboard is a large rectangle with its threads inside it; choosing one zooms into it at its own address, and a thread opens its post-it;
  - Overview and Working, the goal expansion and the Work & evidence tab go; a thread with work shows one line of it;
  - a condition is one small square, filled when met, as on the legacy board;
  - colour is as sparing as overlord's, kept for attention and for what needs him; light and dark modes exist in both products, and each atlas shows both by address;
  - the font is overlord's file at overlord's address, not a copy in this repository;
  - no update time is shown, a refresh moves nothing on the page, and the access key form never flashes before the tailnet identity answers;
  - a "main links" page is built from the repository's documents, the wiki and the boards, like an encyclopedia of ac;
  - a recent view lists threads by their last message, and every thread shows the first line of that message;
  - a decision can be answered with an image.

One question stays his: should main or each receiver handle a comment?
He said in `4d2ded4c-f79b-48ed-8d74-0d7d3ab0c512` that he does not know yet; showing on each of his comments what became of it, from existing records (answered, became a condition, became work, declined with a reason), serves either answer and is recommended.

The assumption most likely to change this is that a same look and a way back are enough to feel like one product; if he still meets a seam on the phone, name it and repair that joint before considering the frame again.

## Acceptance

- Leave main occupied while a side conversation proposes an action, revises it and settles on a different direction.
  A successor finds the latest intent and original evidence from the relevant goal, explains the change and identifies the next work without asking for a recap.
  Replay the same input and verify no second task starts.
  A question about retiring a role leaves it in place, and permission to propose changes leaves the target untouched.
  A manually imported example qualifies only recovery.
  Automatic intake needs a separate observation without a person forwarding the conversation.

- On the phone the commander opens a sent address of a post-it, answers a decision from level 0, follows the post-it's link to its terminal in the same tab, types a command with overlord's keyboard, and returns to that post-it by overlord's board entry and by one back press, without landing on overlord's list.
- After step 5 the board and overlord read as one product to him, with no new tab and nothing drawn twice, and the atlas page shows each board specimen from the fixture.
- No request from ac's origin reaches overlord's `/api/` routes, overlord's allowed origins do not contain ac's, and overlord still refuses to be framed, checked by the browser suite's network log and overlord's own test.
