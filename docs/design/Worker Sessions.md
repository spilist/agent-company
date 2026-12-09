---
profile: design
---

Work on a journal task starts today only when a person or main opens a terminal, starts an agent CLI and registers it by hand.
The commander's picture, stated on 2026-12-09, is that ac starts tmux sessions automatically from a timer, each running a coding-agent CLI for as long as its work needs and spawning its own subagents, that what is said in a terminal is a thread of that terminal session, and that logic which already works in the legacy orchestration is ported and not discarded (conversation `036fee75-d4c8-4406-a018-c8bf51aee459`, event `31d7071d-c96d-4cb0-9e0f-b91244d71ae3`).
The commander added that the design must use what overlord already provides, so this note is a port for main and the commander: each mechanism names the legacy line it comes from, what overlord already provides for it and what ac adds; it implements nothing, and it does not port the seat rest gates, the charter hash, job admission, self-landing or the main-watch feed.

## Existing practice

The legacy runtime runs this picture as experiment d663 in four files of 195 lines with no tests and no model: `bin/d663_common.py`, `goal_pick.py`, `goal_claim.py` and `goal_watch.py`, with two user timers of 15 and 2 minutes.
Read on 2026-12-09 at 21:20 KST, 291 starts had left 293 session folders, 257 with `done.md` and 36 with only `prompt.txt`; the last 32 starts in a row, from 13:34 KST on, left nothing and no record said so, because the watcher looks only at live sessions (`goal_watch.py:36`).
Their cause is not established: the carrier is fixed (`goal_pick.py:42`), overlord showed 17 percent of Codex's weekly window left, and a session that exits takes its screen with it.
Overlord was read at `2f38b7d` on its `ac` branch, and its answers below were also read from the running daemon on this host.

| Legacy | Overlord provides | ac adds | Departure and reason |
|---|---|---|---|
| `d663_common.py:47-54` `start`: a folder, `prompt.txt`, `tmux new-session -d` with the CLI's argv and the prompt read from the file | `POST /api/terminal-create` makes a window in a given working directory on the default server, returns its pane and repeats nothing for a repeated request id (`src/viewport/layout.rs:48-53,146-174`); `POST /api/keys` types into that pane and types nothing twice for a repeated `id` | Before asking: a [slot](<../../crates/ac-cli/src/slots/Slot Contract.md>) claim labelled with the session name, and in its scratch folder the prompt and the start record with task, agent and request id; then one typed line, `ac worker enter NAME`, which reads the record and `exec`s the adapter's argv with the prompt | ac runs no tmux, and nothing long or quoted is typed. No agent runs yet, so `expect_session_id` cannot guard the line; the pane id that the create returned and the `id` do. The shell stays under the CLI, so a failed start leaves a screen that says why. |
| `d663_common.py:52` `-a never -s workspace-write`, network on; a session once sat at an approval prompt until main killed it | `pending_questions` and state `needs_you` show such a prompt | One adapter method, below | None. |
| `d663_common.py:27-33` `sessions`: tmux names and activity | `GET /api/sessions`: every pane, also a shell, with `pane`, `agent`, `cwd`, `state`, `state_at`, `pending_questions`, `session_id` | Nothing | The legacy listing is deleted. |
| `goal_pick.py:16,33`: at most two live `goal-` sessions | `GET /api/metrics` gives processor and memory samples | `AC_WORKERS`, two by default, counted as held worker slots | A failed start keeps its slot, so failures fill the capacity and stop further starts, where the legacy started 32 times; the metrics are left out because the legacy had no resource bound. |
| `goal_pick.py:21-27`: open issues with a `Next:` line, no `Hold:` line and no claim file | Nothing; work is ac's | Tasks in phase ready, of an open goal, not [undecided](<Goal Conditions.md>), whose conversation is routed to nobody | Main offers a task with `assign` to no session, as it wrote `Next:`; a waiting task is not ready, as `Hold:`; a task is a leaf, and a goal is never listed, so the focus goals of `goal_pick.py:29-32` are not ported. |
| `goal_pick.py:41` prompt: read the rules, choose one item, claim it, write the worktree, pull requests and a landing sheet | Nothing | The same prompt: read `AGENTS.md`, choose one listed task, `take` it and choose another when refused, work in this tree, `report` with evidence before stopping | The report's evidence carries what `worktree.txt`, `pr.txt` and `done.md` held; the seven-check landing sheet is not ported. |
| `goal_claim.py:18`: exclusive-create claim file, never released | Nothing | `take` in the [journal](<../../crates/ac-cli/src/journal/Journal Contract.md>): one grant per generation, released by a rejected report, `revise` or `assign` | The file is deleted. |
| `goal_pick.py:48` `wakes.jsonl`; `goal_pick.py:17` `active` file | Nothing | One JSON line per pass on standard output, kept by the unit's journal; disabling the timer | No second log and no second switch. |
| `goal_watch.py:40-47`: on `done.md` types `/exit`, and kills the tmux session on the next pass | `/api/keys` with `expect_session_id` types only into that session; its prefix command `x` closes a pane (`src/daemon/input.rs:110-117,226`, `src/tmux.rs:305`) | On a report or wait of the session's sortie: the exit mark, then the adapter's exit text; on the next pass `exit` to the shell that remains, or the prefix command when the agent is still there | The mark is recorded before typing, as [delivery](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) does. |
| `goal_watch.py:10-32`: finds the Codex rollout by working directory and prompt text | `session_id` of the pane | Nothing | Deleted. |
| `goal_watch.py:52-57` logs a session idle past 1200 s that has commits; `seats/run.sh:223-251` kills a headless carrier after 1200 s without output; `bin/job.sh:109` ends a unit after 21600 s | `state` and `state_at` give how long a pane has been idle | `ac worker check` reports idle past 1200 s and age past 21600 s from the start record, and acts on neither | ac keeps no activity clock. The legacy never killed an interactive session without `done.md`, and a pane may hold uncommitted work. |
| A start that leaves nothing: not handled | `GET /api/screen` reads the last lines of the pane | The check reports a start whose pane shows no agent session within its bound, with those lines | New; the lesson of the 32 starts. |
| Kernel lock dropped at process exit ([slots](<Slots Less.md>)) | The pane is gone from `/api/sessions` | The pass releases the slot then, unless it holds uncommitted work, by the existing slot rule | ac gave this up only for want of a process to observe. |
| `tool_policy.py:186-222`, `carrier_quota.py`, `design/carrier-policy.md:29-36`: ordered carriers per role, skipped until a recorded reset, never a guessed reset, unknown quota attempts | `GET /api/quotas`: per account and provider, windows with `remaining` and `resets_at`, refreshed by overlord | Step 3: one ordered list and the choice | The legacy quota reader and its state file are not ported; ac keeps no quota record, so no older success can clear a newer exhaustion. |

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| ac decides and records; overlord creates the terminal, types the start line, reports the session, types the exit and closes the pane | The legacy loop with no tmux, listing, quota or activity code in ac; about 240 handwritten lines and one adapter method. The same two requests sent to a peer from `GET /api/peers` start a terminal on another host with no ssh or tmux code in ac. Costs one short typed line that no session id guards, and a window that has no name and joins the tmux session of `target` or of the first listed pane. | A shell pane is listed with agent `shell`; `terminal-create` takes `request_id`, `kind`, `target` and `cwd` and returns the pane. |
| ac runs `tmux new-session` itself, as the legacy does | The prompt stays one argv element and the session has a name. Repeats creation and closing that overlord has, against the commander's constraint. | `d663_common.py:54`. |
| The [duty run](<Duty Run.md>)'s noninteractive `run` for every task | Confined and already designed. A single run cannot be typed into, opened from overlord or continued by a delivery, and it is bounded at twenty minutes; it stays what it is, for an ownerless occurrence, and shares only the adapter crate and the occurrence record with a worker session. | The commander's picture names interactive sessions that run as long as needed. |

## Smaller alternative

Considered: only the check, with sessions still started by hand; dropped because the commander asked for automatic starts, and a hand start has no record before it.
Considered: only agents whose session id can be chosen before the start, which Claude Code's `--session-id` allows; dropped because Codex was the legacy carrier and registering what overlord reports is one path for every agent.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Which tasks are offered: ready, goal open, not undecided, routed to nobody | Lean | | |
| Whether a pass may start a session, from held worker slots, capacity and the list, and which agent it takes from the order and each agent's quota reading: exhausted until a reported reset, else attempted | Lean | | |
| What a pass does for one started session, from whether its pane exists, shows an agent session, is registered, reported, marked for exit, and whether its slot is clean: wait, register, type exit, close, release or keep | Lean | | |
| What the check says of a session: never observed, gone without a report, question open, idle past its bound, older than its bound, work left in its slot | Lean | | |
| A start is recorded before overlord is asked, the start line and the exit are each typed at most once, a pane is closed only after its exit was recorded, and a slot is released only after its pane is gone, with a pass by hand, a timer pass, a killed pass and a restarted overlord in any order | TLA+ | | |
| Calling overlord, reading slots and the workspace snapshot, and the time arithmetic that supplies those facts | Handwritten | HTTP, files and the clock are outside the model. | One process test with the stand-in overlord of the delivery tests through a start that is observed, one that leaves a shell, a report, a refusal to type, a vanished pane and a dirty slot. |

## Recommendation

Adopt the first option, as `ac worker start`, `ac worker enter`, `ac worker pass` and `ac worker check`; this note adds no record kind, no daemon, no occurrence rule and no tmux call.

- Who starts: by principle 6 of the [extension structure](<Extension Structure.md>), ac decides and records the task, the agent and the slot before anything exists, and overlord, which already owns creating terminals and typing, creates one in that directory and types the line; its page shows the pane and the commander opens it like any other.
- Upstream: one overlord pull request gives `terminal-create` an optional tmux session name, so that worker windows gather in one session; until it merges ac passes the pane of a live worker as `target`, and nothing in ac works around it.
- The adapter: one method, `interactive`, gives for a working directory and a prompt file the argv and the text that ends the CLI, and names overlord's quota provider; a started session's checkout is the slot tree and its kind is interactive by construction, both written in the start record and the registration label, so the starter asks neither `checkout` nor `session_kind`.
- Registration: `start` reads `/api/sessions` for at most 90 seconds until the pane shows an agent with a certain session id, then registers the session with that id and its engine under the store's key as [administration](<Workspace Authority.md>), writes its credential and grants it `work`, citing the event above; the prompt tells the session where the credential will appear.
- Pick: the session chooses from the list in its prompt and claims with `take`, which the workspace accepts from any session holding `work` when the conversation is routed to nobody (`workspace/operations.rs:51-73`, `threads.rs:124-132`).
- The failure the legacy misses: `ac worker check` is one check in the host's [standing checks](<../../web/Workspace.md#show-standing-conditions>), so a start never observed, a pane gone without a report, an open question, and either bound become one condition and one [occurrence](<../../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) that reaches main once; the cost is that a second failure inside an open occurrence changes the summary and posts nothing.
- Schedule: one user timer every two minutes runs `ac worker pass`, which follows every started session and then starts at most one; the 15-minute timer is not kept because capacity and held slots bound the starts, and a pass that cannot reach overlord does nothing and says so.
- Transcript: each pass imports the transcript of each session it started through `locate` and [`import`](<../../crates/ac-cli/src/conversations/Conversation Contract.md>), and the session's row links to that archived conversation by its `provider_session`; the session is not modelled as a thread, because one long session never completes as one, and subagent transcripts stay outside the adapters.

Marks: V flag read in `--help` here (Claude Code 2.1.340, Codex 0.174.0, Muse Code 1.4.28), L ran in the legacy; no interactive session was started, and opencode and `agy` are not installed and unverified.

| Agent | Argv before the prompt | Ends with | Session id |
|---|---|---|---|
| Codex | `codex -a never -s workspace-write -c sandbox_workspace_write.network_access=true` V L, with `--no-daemon` V and the title option that the [operations guide](<../../web/Workspace.md#deliver-input-through-overlord>) requires | `/exit` L | At its first turn, from the title |
| Claude Code | `claude --permission-mode dontAsk` V | `/exit` | About two seconds after start |
| Muse Code | `muse --approval-mode never` V | Unverified | From the external overlord adapter |

| Step | What is usable after it | Expected lines |
|---|---|---|
| 1 | By hand: `ac worker start TASK` starts one session for one named task in a slot, and `ac worker pass` follows it to a report, ends it and releases the slot; the check is installed | rust 160, lean 50, tla 60, rust-test 80, docs 40 |
| 2 | The timer, the offered list, capacity and the import; the overlord pull request for a session name | rust 50, lean 20, deploy 15, web 10 |
| 3 | An ordered list `AC_WORKER_AGENTS`; an agent whose account in `/api/quotas` has a window with nothing remaining is skipped until that window's `resets_at`, and an absent or failed reading is attempted | rust 30, lean 15 |

Handwritten Rust is about 240 lines against the legacy's 195, of which the tmux listing, the claim file and the transcript binding, 58 lines, are deleted by reuse; the 85 lines of Lean, 60 of TLA+ and 80 of tests have no legacy counterpart.
The assumption most likely to change this is that overlord reports a certain session id for every started agent within 90 seconds; if Codex does not, its registration moves to the next pass and its prompt must wait for the credential; a known cost is that each start adds a registered session that nothing removes, since an identity cannot be rebound.

Questions only the commander can answer:

1. May the timer use the store's key to register each started session and grant it `work`, citing your statement above as the source?
2. For Claude Code, is never-ask `dontAsk`, which denies what the checkout's settings do not allow, or `bypassPermissions`, which allows everything without a sandbox?
3. What should the board show of a long terminal session, given that it is not one thread that completes?
4. Should a session past six hours or idle past twenty minutes be ended by the pass, or only reported as proposed?

## Acceptance

- Step 1: a started session appears in overlord's page in its slot's directory, takes the named task, and after its report is typed `/exit`, its pane is closed on the next pass and its slot released, with no tmux command run by ac.
- A start whose CLI exits at once leaves a shell pane and a held slot, and turns the worker condition to needs attention with the pane's last lines within the check's period.
- A pane closed by hand before a report is shown as gone without a report, and its slot stays held until someone releases it.
- Step 2: with two worker slots held, a pass starts nothing and its line says capacity; with an empty list it says empty; two sessions offered the same task end with one sortie.
- The process test and both models pass in `make verify`, with a broken variant that asks overlord before the record and one that types exit twice, each rejected.
