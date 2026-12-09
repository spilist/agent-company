---
profile: design
---

Work on a journal task starts today only when a person or main opens a terminal, starts an agent CLI and registers it by hand.
The commander's picture, stated on 2026-12-09, is that ac starts tmux sessions automatically from a timer, each running a coding-agent CLI for as long as its work needs and spawning its own subagents, that what is said in a terminal is a thread of that terminal session, and that logic which already works in the legacy orchestration is ported and not discarded (conversation `036fee75-d4c8-4406-a018-c8bf51aee459`, event `31d7071d-c96d-4cb0-9e0f-b91244d71ae3`).
This note is therefore a port for main and the commander: each mechanism names the legacy line it comes from, each departure gives its reason, it implements nothing, and it does not port the seat rest gates, the charter hash, job admission, self-landing or the main-watch feed.

## Existing practice

The legacy runtime runs this picture as experiment d663 in four files of 195 lines with no tests and no model: `bin/d663_common.py`, `goal_pick.py`, `goal_claim.py` and `goal_watch.py`, with two user timers of 15 and 2 minutes.
Read on 2026-12-09 at 21:20 KST, 291 starts had left 293 session folders, 257 with `done.md` and 36 with only `prompt.txt`; the last 32 starts in a row, from 13:34 KST on, left nothing and no record said so, because the watcher looks only at live sessions (`goal_watch.py:36`).
Their cause is not established: the carrier is fixed (`goal_pick.py:42`), and overlord showed 17 percent of Codex's weekly window left at that time.

| Legacy | What it does | ac piece | Departure and reason |
|---|---|---|---|
| `d663_common.py:47-54` `start` | Makes a folder, writes `prompt.txt`, runs `tmux new-session -d` whose command is the CLI's argv with the prompt read from the file | `ac worker start`: claims a [slot](<../../crates/ac-cli/src/slots/Slot Contract.md>) labelled with the session name, writes the prompt and a start record in its scratch folder, then runs the same `tmux new-session -d` in the slot's tree | The folder is a slot, because slots are ac's bounded working copies; the record precedes tmux so that a start that leaves nothing is still a record. |
| `d663_common.py:52` `-a never -s workspace-write`, network on | Never stops at an approval prompt; wake log: a session sat at one until main killed it | One adapter method, below | None. |
| `d663_common.py:27-33` `sessions` | Lists tmux sessions with their activity | Overlord's `GET /api/sessions`, and `tmux has-session` for the names ac started | Overlord already reports agent, state, question and session id for each pane. |
| `goal_pick.py:16,33` | At most two live `goal-` sessions | `AC_WORKERS`, two by default, counted as held worker slots | A failed start keeps its slot, so repeated failures fill the capacity and stop further starts; the legacy counted live sessions and started 32 times. |
| `goal_pick.py:21-27` | Lists open issues with a `Next:` line, no `Hold:` line and no claim file | Tasks in phase ready, of an open goal, not [undecided](<Goal Conditions.md>), whose conversation is routed to nobody | Main offers a task with `assign` to no session, as it wrote `Next:`; a waiting task is not ready, as `Hold:`; a task is a leaf and a goal is never listed. |
| `goal_pick.py:29-32` focus goals | Lets a session pick a whole goal | Not ported | A goal is not claimable; `work` adds the task first. |
| `goal_pick.py:41` prompt | Read the rules, choose one item, claim it, write the worktree, pull requests and a landing sheet | The same prompt: read `AGENTS.md`, choose one listed task, `take` it and choose another when refused, work in this tree, `report` with evidence before stopping | The report's evidence carries what `worktree.txt`, `pr.txt` and `done.md` held; the seven-check landing sheet is not ported. |
| `goal_claim.py:18` | Exclusive-create claim file, never released | `take` in the [journal](<../../crates/ac-cli/src/journal/Journal Contract.md>): one grant per generation, released by a rejected report, `revise` or `assign` | None; the file is deleted. |
| `goal_pick.py:48` `wakes.jsonl`; `goal_pick.py:17` `active` file | One line per wake: list size, alive, started, reason; a file whose absence stops starts | One JSON line per pass on standard output, kept by the unit's journal; disabling the timer | No second log file and no second switch. |
| `goal_watch.py:40-47` | On `done.md` types `/exit`, and kills the tmux session on the next pass | On a report or wait of the session's sortie, the pass records the exit, types the adapter's exit text through overlord's `POST /api/keys`, and runs `tmux kill-session` on the next pass | Typing needs the pane guard, so overlord types; the mark is recorded before typing, as [delivery](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) does. |
| `goal_watch.py:10-32` transcript binding | Finds the Codex rollout by working directory and prompt text | Overlord's `session_id` for the pane ac started | Overlord owns that observation. |
| `goal_watch.py:52-57` | Logs a session idle past 1200 s, and only when it has commits | `ac worker check` reports it | Shown on the board, not only logged. |
| `seats/run.sh:223-251`, `bin/job.sh:109` | Kills a headless carrier after 1200 s without output; ends a unit after 21600 s | The same two bounds, reported by the check and never acted on | The legacy never killed an interactive session without `done.md`, and a pane may hold uncommitted work. |
| Kernel lock dropped at process exit ([slots](<Slots Less.md>)) | Returns the worktree | The pass releases the slot when the tmux session is gone | ac gave this up only for want of a process to observe; a starter has one. |
| `tool_policy.py:186-222`, `design/carrier-policy.md:29-36` | Ordered carriers per role; skip one until its recorded reset; never guess a reset; unknown quota attempts | Step 3 below | One list, since there is one role; ac keeps no quota record, so no older success can clear a newer exhaustion. |

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| ac starts the tmux session itself from one timer, records in slots, the journal and the workspace, and overlord observes and types | The legacy form on existing records; adds a starter of about 250 handwritten lines and one adapter method. | d663 ran 291 starts this way; overlord lists every pane of the default server (`src/tmux.rs:75` at `6da38ea`). |
| Overlord creates the pane and ac types the command into it | No tmux call in ac. `POST /api/terminal-create` takes a request id, kind, target and working directory and makes an empty shell (`src/viewport/layout.rs:48-53,121-133`); the command line would be typed into a shell that has no session id to guard the paste, with the prompt quoted for a shell. | The legacy passes the prompt as one argv element so that nothing is quoted (`d663_common.py:54`). |
| The [duty run](<Duty Run.md>)'s noninteractive `run` for every task | Confined and already designed. A single run cannot be typed into, opened from overlord or continued by a delivery, and it is bounded at twenty minutes. | The commander's picture names interactive sessions that run as long as needed. |

## Smaller alternative

Considered: only the check, with sessions still started by hand; dropped because the commander asked for automatic starts, and a hand start has no record before tmux.
Considered: only agents whose session id can be chosen before the start, which Claude Code's `--session-id` allows; dropped because Codex was the legacy carrier and registering what overlord reports is one path for every agent.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Which tasks are offered: ready, goal open, not undecided, routed to nobody | Lean | | |
| Whether a pass may start a session, from held worker slots, capacity and the list, and which agent it takes from the order and each agent's quota reading: exhausted until a reported reset, else attempted | Lean | | |
| What a pass does for one started session, from whether it was observed, registered, reported, marked for exit, gone, and whether its slot is clean: wait, register, type exit, kill, release or keep | Lean | | |
| What the check says of a session: never observed, gone without a report, question open, idle past its bound, older than its bound, work left in its slot | Lean | | |
| A start is recorded before tmux runs, exit is typed at most once, a session is killed only after its exit was recorded, and a slot is released only after its session is gone, with a pass by hand, a timer pass and a killed pass in any order | TLA+ | | |
| Running tmux, reading overlord, slots and the workspace snapshot, and the time arithmetic that supplies those facts | Handwritten | Processes, HTTP and the clock are outside the model. | One process test with a stand-in tmux and overlord through a start that is observed, one that leaves nothing, a report, a refusal to type, a vanished session and a dirty slot. |

## Recommendation

Adopt the first option, as `ac worker start`, `ac worker pass` and `ac worker check`; this note adds no record kind, no daemon and no occurrence rule.

- Who starts: ac, by principle 6 of the [extension structure](<Extension Structure.md>), because a start creates the slot claim, the registration and the grant, and overlord has no call that starts a command; overlord then observes the pane and types into it, and its page shows and opens the session because it runs on the default tmux server under the name in the record.
- The adapter: one method, `interactive`, gives for a working directory and a prompt file the argv and the text that ends the CLI, and names overlord's quota provider for step 3; a started session's checkout is the slot tree and its kind is interactive by construction, both written in the start record and the registration label, so the starter asks neither `checkout` nor `session_kind`.
- Registration: `start` waits at most 90 seconds for overlord to report a session id for the pane that tmux printed, then registers the session with that id and its engine under the store's key as [administration](<Workspace Authority.md>), writes its credential and grants it `work`, citing the event above; the prompt tells the session where the credential will appear.
- Pick: the session chooses from the list in its prompt and claims with `take`, which the workspace accepts from any session holding `work` when the conversation is routed to nobody (`workspace/operations.rs:51-73`, `threads.rs:124-132`).
- End: as the table says; a slot with uncommitted work is not released and stays visible, by the existing slot rule.
- The failure the legacy misses: `ac worker check` is one check in the host's [standing checks](<../../web/Workspace.md#show-standing-conditions>), so a start never observed, a session gone without a report, an open question, and either bound become one condition and one [occurrence](<../../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) that reaches main once; the cost is that a second failure inside an open occurrence changes the summary and posts nothing.
- Schedule: one user timer every two minutes runs `ac worker pass`, which follows every started session and then starts at most one; the 15-minute timer is not kept because capacity and held slots bound the starts.
- Terminal thread: each pass imports the transcript of each session it started through `locate` and [`import`](<../../crates/ac-cli/src/conversations/Conversation Contract.md>), and the session's row on the board links to the archived conversation whose session is its `provider_session`, so the parent is the registered session and no record is added; subagent transcripts stay outside the adapters.
- The duty run stays what it is, one confined noninteractive run for an ownerless occurrence; a worker session is interactive, works a journal task, and shares only the adapter crate and the occurrence record.

Marks: V flag read in `--help` here (Claude Code 2.1.340, Codex 0.174.0, Muse Code 1.4.28), L ran in the legacy; no interactive session was started, and opencode and `agy` are not installed and unverified.

| Agent | Argv before the prompt | Ends with | Session id |
|---|---|---|---|
| Codex | `codex --no-daemon -a never -s workspace-write -c sandbox_workspace_write.network_access=true` V L, and the title option that the [operations guide](<../../web/Workspace.md#deliver-input-through-overlord>) requires | `/exit` L | At its first turn, from the title |
| Claude Code | `claude --permission-mode dontAsk` V | `/exit` | About two seconds after start; `--session-id` V could fix it earlier |
| Muse Code | `muse --approval-mode never` V | Unverified | From the external overlord adapter |

| Step | What is usable after it | Expected lines |
|---|---|---|
| 1 | By hand: `ac worker start TASK` starts one session for one named task in a slot, and `ac worker pass` follows it to a report, ends it and releases the slot; the check is installed | rust 190, lean 50, tla 60, rust-test 90, docs 40 |
| 2 | The timer, the offered list, capacity and the import | rust 60, lean 20, deploy 15, web 10 |
| 3 | An ordered list `AC_WORKER_AGENTS`; an agent whose account in overlord's `GET /api/quotas` has a window with nothing remaining is skipped until that window's `resets_at`, and an absent or failed reading is attempted | rust 40, lean 15 |

Handwritten Rust is about 290 lines against the legacy's 195, with 51 legacy lines, the claim file and the transcript binding, deleted by reuse; the 85 lines of Lean, 60 of TLA+ and 90 of tests have no legacy counterpart, and the unobserved start and three CLIs are new.
The assumption most likely to change this is that overlord reports a session id for every started agent within 90 seconds; if Codex does not, its registration moves to the next pass and its prompt must wait for the credential.

Questions only the commander can answer:

1. May the timer use the store's key to register each started session and grant it `work`, citing your statement above as the source?
2. For Claude Code, is never-ask `dontAsk`, which denies what the checkout's settings do not allow, or `bypassPermissions`, which allows everything without a sandbox?
3. Each start adds a registered session that is never removed; is that acceptable, or should a host have fixed worker identities, which needs a rebind operation?
4. Should a session past six hours or idle past twenty minutes be ended by the pass, or only reported as proposed?

## Acceptance

- Step 1: a started session appears in overlord's page under its name, takes the named task, and after its report is typed `/exit`, killed on the next pass and its slot released; a start whose command exits at once leaves a held slot and turns the worker condition to needs attention within the check's period.
- A session killed by hand before reporting is shown as gone without a report, and its slot stays held until someone releases it.
- Step 2: with two worker slots held, a pass starts nothing and its line says capacity; with an empty list it says empty; two sessions offered the same task end with one sortie.
- The process test and both models pass in `make verify`, with a broken variant that runs tmux before the record and one that types exit twice, each rejected.
