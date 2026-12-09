---
profile: design
---

On 2026-12-09 the commander wrote the end picture of ac as one web product with a status board and overlord's terminal, in workspace comment `3c5c0b99-0015-452e-a456-65c325e8db3c` (Korean, kept verbatim in the store); every "S" number below is a statement of that comment.
He asked for an embed twice more: in comment `15bb4063-8a3f-448f-93eb-1e4132db912c`, written when the file link already existed, "왜 오버로드의 좋은 UI (모바일 키보드 포함) 은 전혀 안보이는 거지? 그게 핵심 중 하나인데", and in the terminal that day, "나는 오버로드 ui를 ac가 내장해서 하나로 다 통합하고 싶은데", which main relayed and no workspace record holds.
Today the board and overlord are two pages joined by one file link, the board has no addresses, and parts of the picture exist under other names while others are missing.
This note restates the picture, maps each element to what exists and to its owner under [principle 6](<Extension Structure.md>), chooses how the board embeds overlord's page, and orders the smallest steps he can judge on a phone; it implements nothing, and its [review record](<reviews/End Picture.md>) holds what reshaped it.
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

What each element has today; "O" is overlord, and the owner follows principle 6.

| Element | Exists | Missing | Owner |
|---|---|---|---|
| Level 0 (S6) | One page at `/agent-company/`: Conditions line, Goals line, a board per target, **Needs me** filter, and a three-depth switch labelled "Semantic zoom" (`web/src/routes/+page.svelte:22,182`) | Decisions first; areas | ac |
| Whiteboard (S6, S7) | A board is a thread's `Target`: `main`, `mission`, `task`, `session`, `document` (`workspace/types.rs:31`); a goal's row has `met`, `work`, `standing` ([goal conditions](<Goal Conditions.md>)) | A board for a free topic or an area; recent results on a goal's board; an operation that moves a thread to another target (none in the operation list) | ac |
| Post-it (S7, S8) | A thread with `comment`, `frame`, `interpret`; 36 threads on 2026-12-10 | An address; selection lives in `localStorage` key `ac.canvas` | ac |
| Decision (S6) | `question` and `answer` records with options, respondent and `affects`, drawn by `QuestionCard.svelte` inside the thread; one is waiting today | Listed first on level 0 with age and grounds, as the legacy `DecisionCard` did | ac |
| Wiki on completion (S7) | `propose`, `review`, `dispose`, `publish` under the [wiki contract](<../../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>); three publications | A decisions section; a proposal asked for when a thread completes | ac |
| Terminal from a post-it (S8) | O: `POST /api/terminal-create`, `/t/<host>/<pane>`; ac calls the first for [workers](<Worker Sessions.md>) | The button, a session's pane in the snapshot ([adoption](<Overlord Adoption.md#page>), not built), the terminal on the post-it's screen | O acts, ac asks |
| Files, preview, keyboard (S3) | O: `/f/<host>?file=`, linked from stored paths ([guide](<../../web/Workspace.md#open-a-stored-path>)); the explorer inside a pane's page; the keyboard in `VirtualKeyboard.svelte` | Any of them visible on the board | O |
| Company metaphor, index (S5, S9) | The [vocabulary](<../Company Vocabulary.yaml>) and `web/dist/company.html`, opened in the page; O renders Markdown, so an ADR opens at `/f/` | Links to devices, statistics, retrospectives, prompts | ac |
| Addresses (S6 to S8) | None below the slug, which `server.rs:116` fixes | Routes, a server fallback for deep paths | ac |
| Machines, CLIs, accounts (S10, S13) | O: `/api/sessions` names the agent per pane, `/api/quotas` gives windows per hashed account, `/api/peers` the machines | The ordered list `AC_WORKER_AGENTS` (worker step 3); a skip a phone can set; account names, which O hashes | O observes, ac chooses |
| Level 0 for agents (S10, S5) | `ac workspace show` and `inbox`; the snapshot was 1,048,249 bytes today | A short text of level 0 with the commands that open each part, as the legacy `radiator.txt` | ac |
| Cron sessions, member skill (S12) | `ac worker start` and `pass` by hand (step 1 merged); skills `relieve` and `critique` | The timer (step 2); the skill; the legacy charter is 17 lines | ac decides, O starts |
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
| A frame of overlord inside the board | A post-it and its terminal, file preview and overlord's keyboard on one screen; two origins kept, so the board cannot script the frame or send it keys. Costs a configured ancestor in overlord's frame rule, one `frame-src` in ac's policy, and one phone test of the keyboard inside a frame. | The rule is two lines (`http_util.rs:129-130`) and overlord already emits `frame-ancestors 'self' <origins>` for `/view/` and `/ext/` (`files_api.rs:179`); on a narrow screen `/t/` should show no list, an inference the spike must observe; its keyboard sets `inputmode="none"` (`Detail.svelte:569`), so the system keyboard should not disturb the frame, untested. |
| Two origins joined by links | No overlord change for the link itself. It is not an embed: it is what he was looking at when he wrote that overlord's UI is not visible at all, and on a phone a direct load of `/t/` replaces the entry with `/` and pushes the terminal (`App.svelte:414-418`), so the first back shows overlord's list and only the second returns. | Kept as the fallback where the frame is refused, with an explicit return link. |
| A same-origin proxy of overlord under ac | One origin and one address bar. Breaks on absolute paths, the Host and Origin allow-lists, absolute peer addresses and the service worker scope, and lets the board's origin send raw keys. | The tailnet login rule holds "only where the origin serves nothing but the workspace". |
| Overlord's terminal as components or custom elements in ac | A native board terminal. `Detail.svelte` takes about 35 props from its `App`, and its calls would come from ac's origin, which must then be in `allowed_origins` and so may call `/api/keys`. | Overlord has no library entry. |

The frame changes the adoption's "links only" and keeps its "two origins".
The board's origin can already make an agent act: a comment posted there is typed into the receiver's pane by ac's server, and the page holds the commander's bearer token.
What it cannot do, with links or a frame, is send raw keys or reach a shell with no agent in between, because the ancestor is allowed only for framing and is never added to `allowed_origins`, whose members may call `/api/keys` (`routes.rs:131-147`).
The one added risk is that a compromised board page draws over the frame to steer his taps into a terminal.
That needs script running in the board first, which the page's escaping prevents and its policy does not (`script-src 'self' 'unsafe-inline'`, `server.rs:287`), so step 1 also removes `'unsafe-inline'` from that policy.
Such a script can already post as the commander; with the frame it can also point the frame at any pane, and after step 4 it can ask ac's server for a shell, which it still cannot type into.
`X-Frame-Options` has no allow-list, so overlord drops that header when an ancestor is configured and relies on `frame-ancestors`.
Overlord's narrow-screen route pushes its list into the history it shares with the board (`App.svelte:414-418`; reasoned, not run), so a framed page must skip that push or back leaves the post-it's terminal for the list.

Terminal is a separate axis, not a zoom level.
Levels 0 to 2 contain each other: a project holds boards and a board holds threads, so one address nests in the next.
A pane is not contained in a thread: main's pane serves every thread on main, a shell pane serves none, and a thread outlives the pane that worked on it.
The two axes meet at the session, so a post-it frames its session's pane and a record's address never contains a pane; for a worker, which holds one task until its report, that behaves as a zoom, and the board may draw it so.
The address levels replace the page's depth switch: level 0 draws boards as **Overview** does, a board address as **Working**, and a thread keeps its own evidence sections.

## Smaller alternative

Considered: links with shared tokens and the keyboard shared as source, the first revision of this note.
Dropped because it embeds nothing, which he named as core, and its return fails on the phone as shown above.
Considered: a new whiteboard record for free topics now.
Left to question 2, since the main board holds such conversations today.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Which board a thread's address names, and that a stale board segment resolves by the thread id to the current board | Lean | | |
| Which questions level 0 lists first: current, waiting, with the connected identity as respondent | Lean | | |
| Who may open a terminal from a post-it: the commander | Lean | | |
| Who may make a phone call, step 13: a session holding main's commission, through its own credential; the page's token reaches no route that sends keys, so the commander orders main | Lean | | |
| Reading the address, calling overlord and placing the frame | Handwritten | The browser and HTTP are outside the model. | The browser suite opens each address and the process test's stand-in overlord answers the create. |

## Recommendation

Adopt the frame.

1. The spike comes first, since it carries the riskiest assumption and his core request: overlord's frame rule, ac's `frame-src`, then one test on his phone of overlord's keyboard and of back inside the frame.
2. Overlord stays its own origin and is framed where a record meets a live pane or a file: a post-it's session, its terminal, a stored path.
3. The board becomes addressable, and a board segment is the target's id with its kind, since titles change.
4. The board then takes overlord's tokens, shows its own specimens in an atlas page beside `/design`, and puts overlord's keyboard under its composer.
5. Every other element he asked for has a step or a question below.

Steps, each judged on the phone; steps 2 and 3 depend on nothing and are built beside the spike, and steps 4 and 6 need the spike's result.

| Step | What the commander sees | Size | Deletes |
|---|---|---|---|
| 1 | A post-it with a live session shows that pane framed under it, with overlord's keyboard; he types with it and presses back once on his phone | overlord 30 (the configured ancestor, no `X-Frame-Options` then, no list push when framed), rust 40 with the script policy, web 30 | Nothing |
| 2 | `/agent-company/<board>/<thread>` opens that post-it, reload stays there and a link can be sent; the thread id alone finds its board | web 60, rust 15, lean 15 | `selected` and `target` in `ac.canvas` |
| 3 | Level 0 starts with the decisions waiting for him, each answerable in place with its age and goal, and boards drawn by address level; the composer sits inside the post-it it writes to and a board has only a separate "new post-it" entry, judged on desktop and phone | web 90, lean 10 | The **Needs me** filter, the depth switch, `depth` in `ac.canvas` and the page-wide composer row |
| 4 | A post-it's terminal button opens a shell in that frame; a stored path opens its preview there, and the pane's drawer is the file explorer | rust 60, web 20 | The new-tab file link |
| 5 | The board in overlord's tokens, and `/agent-company/design/` with post-it, decision and goal row from the test fixture | web 400, mostly replacing 220 colour literals | Those literals and the sizes typed into the page's styles |
| 6 | Overlord's keyboard under the composer on a touch screen | overlord pull request for a package entry and its own variables, web 150 for caret, `inputmode` and Hangul glue | Nothing |
| 7 | Comments written first and sent together, the page-wide send shortcut, and a selection quoted into a new post-it on levels 0 to 2 | web 80 | Nothing; replaces 704 legacy lines |
| 8 | A goal's board lists its recent reports and publications; completing a thread asks its receiver to propose the conclusion with a "Decisions made" section | rust 40, web 30, lean 10 | Nothing |
| 9 | The company view links devices, retrospectives, prompts, wiki and, through `/f/`, ADRs | web 30 | Nothing |
| 10 | `ac workspace show` gains a short text of level 0 with the command that opens each part | rust 40 | Nothing |
| 11 | A new conversation files itself: main moves it to a board, or opens an area or free-topic board, after question 2 | rust 40, lean 20, web 20 | Nothing |
| 12 | Worker steps 2 and 3 as [designed](<Worker Sessions.md>), with the member skill as the prompt, after question 3 | as designed | The fixed prompt text |
| 13 | A phone call is recorded: main types into a session through overlord, on another machine over its peer or ssh, and the post-it shows who typed what | rust 40, lean 10 | Nothing |
| 14 | Statistics from worker and journal records on the index | not sized | Nothing |
| 15 | The browser suite at phone width against the installed build with a throwaway store, as a standing check | not sized | Nothing |

Step 3 moves the composer because he found the comment UI "very strange" in comment `4d2ded4c-f79b-48ed-8d74-0d7d3ab0c512`: on desktop he could not find where a comment goes, and did not imagine that the one composer row writes to whatever is open in the side pane.
Steps 1 and 4 pass the session's pane and `/api/terminal-create` through ac's server, so their Rust serves the link fallback too.
Step 5 ends the white dashboard look of the [visual language](<Workspace Visual Language.md>) he asked for on 2026-12-08, since "the style itself is overlord's" and overlord is dark only; Tufte's and Few's rules stay, as rules about ink and not palette.
Step 5 takes the 13 variables of `/ext/theme.css`; the keyboard also reads `--accent-fg`, `--accent-strong`, the safe-area variables and its own sizes from `web/src/app.css`, which step 6 brings.
Step 7 puts the quote in the comment's body, so no record changes; inside the frame he copies text and writes on the post-it beside it.
Step 15 differs from main's proposal of a worker driving the real store: the visual language rules "do not create a new user message merely to inspect the installed real thread", and a check costs no session.

Questions only the commander can answer:

1. "하나로 다 통합": what must one product mean on the phone: the terminal on the post-it's screen (recommended, steps 1 and 4), one address bar, or one look? One address bar is the proxy, which is not recommended; with the frame you accept that a board page whose escaping fails could draw over the terminal to steer your taps, point it at any pane or open a shell, though never type by itself.
2. Areas and free-topic whiteboards: now, or when a conversation fits no goal, session, document or main? Recommended: later; the main board holds them today.
3. Is the cron with a member skill the best form, as you doubted? Recommended: yes with one change: of 257 legacy timer-started sessions 232 opened no pull request, so a session starts only when the offered list changed.
4. Comment handling, which you want to discuss again: should main or each receiver handle a comment? You said in `4d2ded4c-f79b-48ed-8d74-0d7d3ab0c512` that you do not know yet, so it stays open; showing on each of your comments what became of it, from existing records (answered, became a condition, became work, declined with a reason), serves either answer and is recommended.

Closed by the same comment: periodic devices run separately and only let main and the team know the situation, and do not always notify main; so the n-hourly self-check of S15 is a task or a separate run that leaves its result on the board, and main is not woken.

The assumption most likely to change this is that overlord's keyboard works inside a frame on his phone; if it does not, steps 1 and 4 open overlord by link with a return link, and the rest stands.

## Acceptance

- On the phone the commander opens a sent address of a post-it, answers a decision from level 0, opens the terminal on the post-it's screen, types a command with overlord's keyboard, presses back without landing on overlord's list, and sees the post-it throughout.
- After step 5 the board and overlord read as one product to him, and the atlas page shows each board specimen from the fixture.
- No request from ac's origin reaches overlord's `/api/` routes, the frame's own document load being the only request to overlord, and overlord's allowed origins do not contain ac's, checked by the browser suite's network log and overlord's own test.
