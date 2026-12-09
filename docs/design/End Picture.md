---
profile: design
---

On 2026-12-09 the commander wrote the end picture of ac as one web product with a status board and overlord's terminal, in workspace comment `3c5c0b99-0015-452e-a456-65c325e8db3c` (Korean, kept verbatim in the store); every "S" number below is a statement of that comment.
Today the board and overlord are two pages joined by one file link, the board has no addresses, and several parts of the picture exist under other names while others are missing.
This note restates the picture, maps each element to what exists and to its owner under [principle 6](<Extension Structure.md>), chooses how the board uses overlord's page, and orders the smallest steps the commander can judge on a phone; it implements nothing.
Main's reply `reply-end-picture-20261210` is read as an opinion, and three of its claims are corrected below.
Overlord was read at `fe53c9c` and the legacy runtime and ceal's atlas were read by delegated readers; the frame headers, the theme file, the keyboard's props and the atlas were rechecked here, every other overlord or legacy line number is theirs, and each size is an estimate.

## Existing practice

The picture, in the commander's order; a statement he marked as unsure keeps his doubt.

- S1: the web UI has a terminal mode and a board mode; terminal mode is overlord almost as it is.
- S2: the board follows Tufte and Few strictly as the legacy board did, in overlord's style, using the design atlas concept of ceal so that overlord's design system serves the board; that system may be sent to overlord as an atlas pull request.
- S3: the board uses the good parts of terminal mode too: the mobile keyboard, the file explorer, the preview.
- S4: terminal mode may be the board zoomed in, so zoom instead of modes; "if joining them is forced, separate them", and later "can terminal mode be level 3 or 4? It feels like a different layer".
- S5: use the company metaphor as far as possible; progressive disclosure, giving commands that find context instead of context; dragging anywhere to comment was very good, but "I do not know whether it suits ac plus overlord".
- S6, level 0 at `<tailscale-url>/<repo-slug>`: decisions I must make, goals, areas and other whiteboards; a goal opens its whiteboard; a new conversation moves by itself to a whiteboard or opens one; a decision is a rich post-it inside a goal.
- S7, level 1 at `/<repo-slug>/<whiteboard slug or id>`: post-its; a goal's board also shows its completion conditions, what is being done for each and recent results; completing a thread creates one wiki page of its conclusion, which may raise decisions or issues.
- S8, level 2 at `/<repo-slug>/<whiteboard>/<thread-id>`: almost all his communication; when a post-it asks him to type in a terminal (`aws login`, `sudo`), one press opens an overlord temporary terminal and returning is easy.
- S9: an index of the company's parts (organisation, statistics, retrospectives, prompts, automatic devices, perhaps ADRs), "maybe on level 0, or a sidebar"; and every product always runs e2e and collects self-feedback where Lean and TLA+ do not reach, asked as a question for ac.
- S10: machines share one tailnet; a machine's usable CLIs and accounts are described on that machine, "a settings file? a Rust daemon?"; every agent is a CLI in tmux that starts its own subagents inside that machine's slots and sees level 0 as a person does.
- S11: every statement of his is recorded and main reacts; comment handling "is still my biggest worry" and he wants to discuss it again; main starts a session for what he wants at once, perhaps on any free slot of the farm, with results delivered well.
- S12: a cron job managed by ac starts, when a slot is free, a very simple prompt that uses a "company member" skill (state, communication, like the legacy charter), and the session says on the board why it does what; "I do not know yet whether this is best".
- S13: started sessions rotate over the machine's CLIs, and skipping one on exhausted credit or by setting is very easy.
- S14: agents on different machines talk by mail, delivered periodically; main may phone instead, operating tmux over ssh to give a goal or exit a session.
- S15: periodic devices need thought, all periods adaptive; "should the n-hourly self-check really hang on main? I do not know"; a daily retrospective at nine, design and critique before work, outside and perhaps inside reviewers.
- S16: all sessions interactive "may not be best"; leave that choice to each agent through a very simple skill.
- S17: statistics shown: wasted sessions, token efficiency, CI wait and run time, code growth; and "sad" that the send shortcut and more from the legacy page do not work.

What each element has today; "O" is overlord, and the owner follows principle 6.

| Element | Exists | Missing | Owner |
|---|---|---|---|
| Level 0 (S6) | One page at `/agent-company/`: Conditions line, Goals line, a board per target, **Needs me** filter (`web/src/routes/+page.svelte`) | Decisions first; a second project, since `server.rs:116` fixes the slug; areas | ac |
| Whiteboard (S6, S7) | A board is a thread's `Target`: `main`, `mission`, `task`, `session`, `document` (`workspace/types.rs:31`); a goal's row has `met`, `work`, `standing` ([goal conditions](<Goal Conditions.md>)) | No board for a free topic or an area; no operation moves a thread to another target (unverified beyond the operation list) | ac |
| Post-it (S7, S8) | A thread with `comment`, `frame`, `interpret`; 36 threads on 2026-12-10 | An address; selection lives in `localStorage` key `ac.canvas` | ac |
| Decision (S6) | `question` and `answer` records with options, respondent and `affects`, drawn by `QuestionCard.svelte` inside the thread; one is waiting today | Listed first on level 0 with age and grounds, as the legacy `DecisionCard` did | ac |
| Wiki on completion (S7) | `propose`, `review`, `dispose`, `publish` under the [wiki contract](<../../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>); three publications | A decisions section; publication is an agent's act, not automatic | ac |
| Terminal from a post-it (S8) | O: `POST /api/terminal-create`, `/t/<host>/<pane>`; ac calls the first for [workers](<Worker Sessions.md>) | The button, a session's pane link ([adoption](<Overlord Adoption.md#page>), not built), a way back | O acts, ac asks |
| Files, preview (S3) | O: `/f/<host>?file=`; the page links stored paths to it ([guide](<../../web/Workspace.md#open-a-stored-path>)) | The explorer needs a pane, so it opens from a session's pane link | O |
| Index (S9) | `web/dist/company.html` from the [vocabulary](<../Company Vocabulary.yaml>), opened in the page; O renders Markdown, so an ADR opens at `/f/` | Links to devices, statistics, retrospectives, prompts | ac |
| Addresses (S6 to S8) | None below the slug | Routes, a server fallback for deep paths | ac |
| Machines, CLIs, accounts (S10, S13) | O: `/api/sessions` names the agent per pane, `/api/quotas` gives windows per hashed account, `/api/peers` the machines | The ordered list `AC_WORKER_AGENTS` (worker step 3); a skip a phone can set; account names, which O hashes | O observes, ac chooses |
| Level 0 for agents (S10, S5) | `ac workspace show` and `inbox`; the snapshot was 1,048,249 bytes today | A short text of level 0 with the commands that open each part, as the legacy `radiator.txt` | ac |
| Cron sessions, member skill (S12) | `ac worker start` and `pass` by hand (step 1 merged); skills `relieve` and `critique` | The timer (step 2); the skill; the legacy charter is 17 lines | ac decides, O starts |
| Mail and phone (S14) | A comment is typed when its receiver is idle; the [hook channel](<Reaching A Busy Receiver.md>) carries the commander's words into a turn | Other hosts (adoption step 5); phone as a recorded ac act | ac records, O types |
| Periodic devices (S15) | Controller, `ac workspace watch` checks with occurrences, [duty run](<Duty Run.md>) step 1; the legacy ran 15 timers and 12 kinds of wake | A list of what runs here; retrospective; pre-mortem | ac; O has none |
| Statistics (S17) | `occurrences` per week; the [growth gate](<Growth Gate.md>) totals; O: `/api/metrics`, quotas | Wasted sessions from worker records, tokens (the legacy never measured them), CI times | ac for records, O for machines |
| e2e self-feedback (S9) | Playwright on fixtures in `make web-verify` | A run against the installed build | ac |
| Legacy page (S5, S17) | The composer sends on Ctrl or Cmd with Enter (`Composer.svelte`) | Write first and send together, the page-wide Ctrl or Cmd with Shift and Enter, comment from a selection (`report_comments_web/client.js`, about 700 lines) | ac |

Three corrections to main's reply.

- "A whiteboard, the threads' parent, is new": the parent exists as `Target`, and a goal is already a board kind; what is missing is the address and, perhaps, a free topic.
- "Mail is the existing batch delivery": a [hold](<Delivery Class.md>) batches only reporter engines, and an agent's comment "never waits" ([guide](<../../web/Workspace.md#hold-automated-input>)); mail today means typed when idle, on one host.
- "Overlord's design system as an atlas" needs no pull request: overlord has served `/design`, an atlas of its real components from fixtures, since its first commit (`web/src/DesignAtlas.svelte`); what is missing is the board's own specimens.

## Comparison

How the board uses overlord's page, from its frontend: Svelte 5 with Vite and no SvelteKit, 86 files and about 19,900 lines embedded in the daemon, one hand-written router, root-absolute paths throughout and no base path.

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Two origins joined by addresses, with shared tokens and the keyboard shared as source | Terminal mode is overlord untouched; the board opens `/t/` and `/f/` in the same tab and the phone's back returns; tokens and keyboard are read from the pinned overlord commit at build time. Costs one overlord pull request for a package entry, and the terminal never sits inside a board page. | The keyboard takes only props and `localStorage` (`VirtualKeyboard.svelte:31-44`, 4,110 lines with Hangul); tokens are 13 variables in `/ext/theme.css`; both sides are Svelte 5. |
| A frame of overlord inside the board | A post-it and its terminal on one screen, origins still separate. Costs an overlord change to its frame rule and a mode without its list, a change to ac's content policy, and the keyboard's viewport handling inside a frame on iOS, unverified. | `http_util.rs:129-130` sends `X-Frame-Options: DENY` with the comment "it must never run inside another site's frame"; ac's policy is `default-src 'self'` (`server.rs:287`). |
| A same-origin proxy of overlord under ac | One origin and one address bar. Breaks on absolute paths, the Host and Origin allow-lists, absolute peer addresses and the service worker scope, and gives a page that renders agents' text the power to type into agents. | The adoption settled two origins for that reason; the tailnet login rule holds "only where the origin serves nothing but the workspace". |
| Overlord's terminal as components or custom elements in ac | A native board terminal. `Detail.svelte` takes about 35 props from its `App`, and its calls would come from ac's origin, which must then be allowed to type. | Same reason as the proxy; overlord has no library entry and forbids unused exports. |

Terminal is a separate axis, not a zoom level.
Levels 0 to 2 contain each other: a project holds boards and a board holds threads, so one address nests in the next.
A pane is not contained in a thread: main's pane serves every thread on main, a shell pane serves none, and a thread outlives the pane that worked on it.
The two axes meet at the session, so a post-it shows its session's pane and a record's address never contains a pane; for a worker, which holds one task until its report, that link behaves as a zoom, and the board may draw it so.

## Smaller alternative

Considered: only the pane link and the terminal button, with no addresses and no shared style.
Dropped because the picture's first request is that level 0, a board and a post-it each have an address, and it depends on nothing undecided.
Considered: a new whiteboard record for free topics now.
Dropped until a conversation is observed that fits no goal, session, document or main; the main board is that place today.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Which board a thread's address names, and that a stale board segment resolves by the thread id to the current board | Lean | | |
| Which questions level 0 lists first: current, waiting, with the connected identity as respondent | Lean | | |
| Who may open a terminal from a post-it and in which directory: the commander, on the host of the thread's receiver | Lean | | |
| Reading the address, calling overlord and navigating | Handwritten | The browser and HTTP are outside the model. | The browser suite opens each address and the process test's stand-in overlord answers the create. |

## Recommendation

Adopt the first option.

1. Overlord stays its own origin and is terminal mode unchanged; nothing in ac's origin can type into an agent.
2. The board becomes addressable and every session, path and terminal request on it is a link into overlord, opened in the same tab.
3. The board takes overlord's tokens and keyboard as source from the pinned commit, and shows its own specimens in an atlas page beside overlord's `/design`.
4. A frame is built only if the commander judges on the phone that leaving the post-it to type is too costly.
5. No board record is added; areas, free topics and the member skill wait for an observed need or his answer.

Steps, each judged on the phone; the first four depend on no open question.

| Step | What the commander sees | Size | Deletes |
|---|---|---|---|
| 1 | `/agent-company/<board>/<thread>` opens that post-it, reload stays there and a link can be sent; the thread id alone finds its board | web 60, rust 15, lean 15 | `selected` and `target` in `ac.canvas` |
| 2 | Level 0 starts with the decisions waiting for him, each answerable in place with its age and its goal | web 40, lean 10 | The **Needs me** filter, if the list covers it |
| 3 | A post-it shows its session's state word and opens its pane; a stored path opens in the same tab | rust 30, web 10 | The new-tab file link |
| 4 | A post-it's terminal button opens a shell on its receiver's host and back returns; the pane is his to close | rust 60, web 10 | Nothing |
| 5 | The board in overlord's tokens, and `/agent-company/design/` with post-it, decision and goal row from the test fixture | web 150 | The colours and sizes typed into the page's styles |
| 6 | Comments written first and sent together, the page-wide send shortcut, and a selection quoted into a new post-it on levels 0 to 2 | web 80 | Nothing; replaces about 700 legacy lines |
| 7 | The company view links devices, wiki, ADRs through `/f/`, and a text level 0 for agents | web 30, rust 40 | Nothing |
| 8 | Overlord's keyboard under the composer on a touch screen | overlord pull request, web 40 | Nothing |
| 9 | Worker steps 2 and 3 as designed, with the member skill as the prompt | as [designed](<Worker Sessions.md>) | The fixed prompt text |
| 10 | Statistics from worker and journal records; the browser suite at phone width against the installed build with a throwaway store, as a standing check | not sized | Nothing |

Step 5 reverses the white dashboard look of the [visual language](<Workspace Visual Language.md>), since overlord is dark only; Tufte's and Few's rules stay, as rules about ink and not palette.
Step 6 puts the quote in the comment's body, so no record changes; in terminal mode the commander copies text and writes on the post-it, and main's "this screen as a post-it" is not built because nobody asked for it.
Step 10 differs from main's proposal of a worker driving the real store: the visual language already rules "do not create a new user message merely to inspect the installed real thread", and a check costs no session.
On S12 the evidence is the legacy experiment: of 257 timer-started sessions 232 opened no pull request, so step 9 starts a session only when the offered list changed.
On S14, phone is an ac act that is recorded and then typed or handed through the hook, never main driving tmux, because logs cannot tell ac's input from a person's.

Questions only the commander can answer:

1. May the board go dark with overlord's palette, replacing the white look you asked for on 2026-12-08? Recommended: yes, judged at step 5.
2. After step 4, is going to the terminal and back enough, or must the terminal sit inside the post-it, which reopens "two origins, links only"? Recommended: decide after using step 4.
3. Comment handling, which you want to discuss again: should each of your comments show what became of it, from existing records (answered, became a condition, became work, declined with a reason)? Recommended: yes, with no new record.
4. The n-hourly self-check: on main, or as a task a worker takes? Recommended: a task; main is not woken, as decided on 2026-12-08.
5. Is one project per store and per slug right, so a second repository is a second service? Recommended: yes until a second repository is in use.

The assumption most likely to change this is that same-tab navigation and back are comfortable on the phone; if not, the frame and its overlord change come next.

## Acceptance

- On the phone the commander opens a sent address of a post-it, answers a decision from level 0, opens the terminal from a post-it, types a command and returns to the same post-it, without a second tab.
- After step 5 the board and overlord read as one product to him, and the atlas page shows each board specimen from the fixture.
- No request from ac's origin reaches an overlord route that types, checked by the browser suite's network log.
