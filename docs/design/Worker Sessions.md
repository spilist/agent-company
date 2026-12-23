---
profile: design
---

Work on a journal task starts today only when a person or main opens a terminal, starts an agent CLI and registers it by hand.
The commander's picture, stated on 2026-12-09, is that ac starts tmux sessions automatically from a timer, each running a coding-agent CLI for as long as its work needs and spawning its own subagents, that logic which already works in the legacy orchestration is ported and not discarded, and that ac uses what overlord provides (conversation `036fee75-d4c8-4406-a018-c8bf51aee459`, event `31d7071d-c96d-4cb0-9e0f-b91244d71ae3`).
This note is a port for main and the commander: each mechanism names its legacy line, what overlord provides and what ac adds; it implements nothing, its [review record](<reviews/Worker Sessions.md>) holds what reshaped it, and the seat rest gates, charter hash, job admission, self-landing and main-watch feed are not ported.
The [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md#conversations-and-work>) covers the verdict on a retake and the gate on a report.

## Existing practice

The legacy runtime runs this picture as experiment d663: `bin/d663_common.py`, `goal_pick.py`, `goal_claim.py` and `goal_watch.py`, 195 lines with no tests and no model, on two user timers of 15 and 2 minutes.
Its starting mechanism worked and its scheduling mostly spun: read on 2026-12-09 at 21:20 KST, 291 starts had left 257 folders with `done.md`, whose sessions ran a median of 1.2 minutes (90th percentile 7.8, longest 14.2) and of which 232 opened no pull request; sampled sheets say no issue was taken, and the recent wakes show a list of 6 to 8 items with nothing alive, so an untakeable list bought a new session every 15 minutes.
The last 32 starts in a row, from 13:34 KST on, left only `prompt.txt` and no record said so, because the watcher looks only at live sessions (`goal_watch.py:36`); their cause is not established.
So the start, the end and the bounds are ported and the schedule is not; overlord was read at `2f38b7d` and from its running daemon.

| Legacy | Overlord provides | ac adds | Departure and reason |
|---|---|---|---|
| `d663_common.py:47-54` `start`: a folder, `prompt.txt`, `tmux new-session -d` with the CLI's argv | `POST /api/terminal-create` makes a window in a given directory and returns its pane (`src/viewport/layout.rs:48-53,146-174`); `POST /api/keys` types into a pane, once per `id` | Before asking: a [slot](<../../crates/ac-cli/src/slots/Slot Contract.md>) claim labelled with the session name and, in its scratch folder, the prompt and a start record with host, task list, agent, request id and pane, and never a credential or a key path; then one line, the absolute path of the running `ac` with `worker enter NAME` | ac runs no tmux and types nothing long or quoted; the pane's shell resolves names through its own startup files, so the path is absolute. |
| `d663_common.py:52-53`: `-a never -s workspace-write`, network on, three `--add-dir` | `pending_questions` and state `needs_you` show a prompt that still appears | One adapter method, below, whose argv starts the CLI in its no-ask mode with no sandbox | Decided by the commander (workspace comment `fb12748a-e941-4059-9ee3-2649983791fd`): a worker is never asked and is not confined, and raises what cannot be undone. |
| `d663_common.py:27-33` `sessions`; `goal_watch.py:10-32` transcript binding | `GET /api/sessions`: every pane, also a shell, with `pane`, `pid`, `started`, `cwd`, `agent`, `state`, `state_at`, `pending_questions`, `session_id` (`src/daemon/scan.rs:286-300`) | The pane's `pid`, `started` and `cwd` in the start record, required to match before a line is typed without a session id and before a close | Both legacy functions are deleted; pane ids restart with the tmux server, so an id alone could name the commander's pane. |
| `goal_pick.py:16,33`: at most two live sessions | Nothing used; the legacy had no resource bound, so `/api/metrics` is left out | `AC_WORKERS`, two by default, counted as held worker slots, and no start while more than two reports await assessment | A failed start keeps its slot, so failures stop further starts; of 25 tasks today 15 are accepted, 5 ready, 3 cancelled, 1 running and 1 reported, so assessment and supply bound the work, not doing. |
| `goal_pick.py:21-27`: open issues with a `Next:` line, no `Hold:` line and no claim file | Nothing; work is ac's | Tasks in phase ready, of an open goal, not [undecided](<Goal Conditions.md>), whose conversation is routed to nobody; main offers one with `assign` to no session | A task is a leaf and a goal is never listed, so the focus goals of `goal_pick.py:29-32` are not ported. |
| `goal_pick.py:41` prompt; `goal_claim.py:18` claim file, never released | Nothing | The same prompt: read `AGENTS.md`, choose one listed task, `take` it, commit on a branch in this tree, `report` with evidence, and when nothing can be taken say why and stop | `take` in the [journal](<../../crates/ac-cli/src/journal/Journal Contract.md>) grants one sortie per generation and routes the conversation to the worker (`workspace/operations.rs:259-270`); the claim file, `worktree.txt`, `pr.txt` and the landing sheet are not ported. |
| `goal_pick.py:48` `wakes.jsonl`; `goal_pick.py:17` `active` file | Nothing | One JSON line per pass on standard output; disabling the timer | No second log and no second switch. |
| 15-minute timer that starts whenever capacity allows; the seats' idle rest doubling from 120 s to 2 h (`design/idle-structure-observations.md`) | Nothing | A session that ends having taken nothing makes that offered list ineligible until the list changes; a start is tried at most every 15 minutes or when the list changed | No clock to tune: the doubling approximated "nothing changed", and ac can compare the list. |
| `goal_watch.py:40-47`: on `done.md` types `/exit`, kills the tmux session on the next pass | `/api/keys` with `expect_session_id`; its prefix command `x` closes a pane (`src/daemon/input.rs:110-117,226`, `src/tmux.rs:305`) | On a report or wait of its sortie, or when its turn ended with no sortie: the exit mark, then the adapter's exit text; on the next pass the transcript is imported once, the pane closed, the grant revoked, the credential removed and the slot released unless it holds uncommitted work | The mark precedes typing, as in [delivery](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>); the kernel lock the legacy relied on is the pane's absence here. |
| `goal_watch.py:52-57`, `seats/run.sh:223-251`, `bin/job.sh:109`: idle past 1200 s logged or killed, a unit ended after 21600 s | `state` and `state_at` | `ac worker check` reports both bounds and ends nothing | Decided: reported, never ended; a pane may hold uncommitted work. |
| `tool_policy.py:186-222`, `carrier_quota.py`, `design/carrier-policy.md:29-36` | `GET /api/quotas`: windows with `remaining` and `resets_at` per account | Step 3: one ordered list and the choice | ac keeps no quota record, so no older success can clear a newer exhaustion. |

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| ac decides and records; overlord creates the terminal, types, reports the session and closes the pane | The legacy start and end with no tmux, listing, quota or activity code in ac. Costs, until overlord's create takes a command, one typed line that no session id guards, in a window that joins the tmux session of its `target`. | A shell pane is listed with agent `shell`; the create takes `request_id`, `kind`, `target` and `cwd`. |
| ac runs `tmux new-session` itself, as the legacy does | A named session and no typed line. Repeats what overlord has, against the commander's constraint. | `d663_common.py:54`. |
| The [duty run](<Duty Run.md>)'s noninteractive `run` for every task | Confined and designed, but it cannot be typed into, opened or continued by a delivery, and ends at twenty minutes; it stays what it is and shares only the adapter crate and the occurrence record. | The commander's picture names interactive sessions. |

## Smaller alternative

Considered: only the check, with sessions still started by hand; dropped because the commander asked for automatic starts, and a hand start has no record before it.
Considered: only agents whose session id can be chosen before the start, as Claude Code's `--session-id` allows; dropped because registering what overlord reports is one path for every agent.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Which tasks are offered: ready, goal open, not undecided, routed to nobody; and which need main: ready but routed to a session that has ended | Lean | | |
| Whether a pass may start: held worker slots under capacity, reports awaiting assessment within the bound, a list that is not empty and not the one a session last left untaken, and fifteen minutes or a changed list since the last try | Lean | | |
| Which agent a start takes, from the order and each quota reading: exhausted until a reported reset, else attempted | Lean | | |
| What a pass does for one session, from its marker, exit status, pane facts, registration, sortie, report and exit mark: wait, register, type exit, close, release or keep | Lean | | |
| What the check says: never started, died before a session id, registered and then died leaving its shell, pane gone without a report, question open, idle or age past its bound, work left in the slot, a task routed to an ended session, a grant to a worker that no held slot accounts for | Lean | | |
| A start is recorded before overlord is asked, each line is typed at most once, a pane is closed only after its exit mark, and a slot is released only after its pane is gone, with a hand pass, a timer pass, a killed pass and a restarted overlord or tmux server in any order | TLA+ | | |
| Interactive shortcut for a reviewed draft on a working CLI | Handwritten | The operator chooses the intent and verifies the live draft, queue and bindings. The worker adapter owns terminal bytes. This adds no automatic delivery transition. | Exercise the interactive command against a changing Overlord session and check the exact bytes and absence of a second submission. |
| Calling overlord, reading slots and the workspace snapshot, matching pane facts, and the time arithmetic | Handwritten | HTTP, files and the clock are outside the model. | One process test with the delivery tests' stand-in overlord through each state the check names. |

## Recommendation

Adopt the first option as `ac worker start`, `enter`, `pass` and `check`, with one host file beside the slots for the last try and the last untaken list; no daemon, no tmux call and no occurrence rule is added.

- Who starts: by principle 6 of the [extension structure](<Extension Structure.md>), ac decides and records before anything exists and overlord, which owns creating terminals and typing, acts; the pane is one its page shows and the commander opens.
- Hosts: each machine runs its own pass against one workspace endpoint, the start record names its host and capacity is per host; `/api/peers` gives only names and addresses, and the slot, prompt and credential are files on the deciding host.
- Upstream: one overlord pull request gives `terminal-create` an optional tmux session name, so that workers gather in one session; until then a window joins the session of the first listed pane, possibly the commander's, so ac passes an explicit `target`; a `command` parameter is optional, since the typed line fails closed.
- `enter` fails closed, since overlord's `id` and request receipts die with its daemon: it refuses unless `$TMUX_PANE` is the recorded pane, creates an `entered` mark with its own pid exclusively and refuses when one exists, changes to the slot tree, exports nothing from the store, runs the CLI as its child and writes the exit status; no mark means the line never ran, a mark with a dead pid and no status means it died, and before a second create ac looks for a shell pane whose `cwd` is the slot tree.
- The CLI is a child and not `exec`ed because the exit status matters more than being the pane's own process: overlord finds a built-in agent three levels below the pane's process and an external one two (`src/procs.rs:112-128`, `src/ext/agent.rs:94-104`), and the pass reads the pane's last lines through `GET /api/screen`, which a full-screen CLI erases on exit, so Codex runs inline.
- Registration: `start` reads `/api/sessions` for at most 90 seconds until the pane shows an agent with a certain session id, then registers it, writes its credential and grants it `work` on the offered tasks only; its checkout is the slot tree and its kind interactive by construction, written in the start record, so neither `checkout` nor `session_kind` is asked.
- Authority: register and grant are [administration](<Workspace Authority.md>) under the store's key; until the administration identity exists the requests are made as commander and name no acting session, and a new registered session per start is accepted.
- Trust boundary: a worker runs as the same user with no permission prompts and no sandbox and can read the store's key, so these rules bound mistakes and not a hostile worker; a separate user or a sandbox that hides the store is the only real fix and is not in these steps.
- Permissions: the commander decided that a worker's CLI always starts in its no-ask mode and that anything unrecoverable is raised as the commander's decision, and that in a product only the commander uses anything else goes (workspace comment `fb12748a-e941-4059-9ee3-2649983791fd`). The guard that went away is the Codex sandbox, which confined a worker's writes to its slot directory and the Git directories a commit needs; what remains is the allowlisted environment, the task-scoped grant and the member skill's rule.
- Re-offer: only `assign` unroutes a conversation, so a rejected or revised task stays routed to its ended worker until main assigns it again, and the check reports it.
- The pass: every two minutes it reads the held worker slots and `/api/sessions`, and exits before reading the workspace when no worker slot is held and no start is due.
- What main hears: one [occurrence](<../../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) while the check, one of the host's [standing checks](<../../web/Workspace.md#show-standing-conditions>), needs attention, and each report for assessment; nothing on a start, a take or an exit, and a second failure inside an open occurrence only changes its summary.
- Long-lived means until the report; subagents are the CLI's own and ac starts none; the adapter method is the only cost per CLI.

Marks: V read in `--help` here (Claude Code 2.1.340, Codex 0.174.0, Muse Code 1.4.28), L ran in the legacy, D public documentation and source; nothing was started, so each row must be observed, and the OpenCode row is from docs and source only, never observed on a binary, while `agy` has no method yet.

| Agent | Argv before the prompt | First start in a slot | Ends with |
|---|---|---|---|
| Codex | `codex --no-daemon --no-alt-screen --dangerously-bypass-approvals-and-sandbox` V, observed 2026-12-10, and the title option of the [operations guide](<../../web/Workspace.md#deliver-input-through-overlord>) | `--trust` exists only under `exec` V; a person accepts each slot path once, since slots are fixed paths | `/exit` L |
| Claude Code | `claude --dangerously-skip-permissions` V, observed 2026-12-10; the user's `skipDangerousModePermissionPrompt` setting answers the mode's own confirmation | The trust dialog is skipped only in print mode V and not by this mode; accepted once per slot path | `/exit` |
| Muse Code | `muse --approval-mode never --trust-workspace --sandbox-network enabled` V; writable directories unverified | `--trust-workspace` V | Unverified |
| OpenCode | `opencode --auto --prompt "Read the file PROMPT and do what it says."` D, in the slot tree | No folder trust dialog appears in the docs or the source | `exit` D |

| Step | What is usable after it | Expected lines |
|---|---|---|
| 1 | By hand: `ac worker start TASK` starts one session for one named task in a slot and `ac worker pass` follows it to a report, closes it and releases the slot | rust 150, lean 30, rust-test 50, docs 30; measured rust 377, lean 112, rust-test 290, docs 32 |
| 2 | The timer, the offered list, both capacity rules, the untaken-list rule, the check with its occurrence, and the import at exit | rust 100, lean 50, tla 60, rust-test 50, deploy 15, web 10 |
| 3 | Superseded by [automatic rotation](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>), which requires fresh, positive usage evidence | rust 30, lean 15 |

Step 1 is built as the [worker contract](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) states, and what it observed corrects this note in three places.
Overlord lists the agent's pid and start time while an agent runs in a pane, so the recorded shell facts match only before and after it, and `enter` records its child's pid for the time between.
Codex kept a worktree's own Git directory read-only when it started in the tree, so it starts in the slot directory; the directories added for its sandbox went away with the sandbox, and the slot directory stays because the start without a trust dialog was observed there.
Claude Code stops at a trust dialog for an added folder outside the checkout, and overlord shows no question for it, so nothing is added and the worker's files live in a self-ignoring folder inside the tree; its start in a slot's tree is unobserved.

Handwritten Rust is about 280 lines against the legacy's 195, of which the listing, the claim file and the transcript binding, 58 lines, are deleted by reuse; the models and tests have no legacy counterpart.
The assumption most likely to change this is that overlord reports a certain session id within 90 seconds for an agent that `ac worker enter` runs as its child; if not, registration moves to the next pass and the prompt waits for the credential.

Questions only the commander can answer:

1. May the scheduled pass act with the store's key to register and grant, which widens administration from a person at a keyboard to a timer?
2. What should the board show of a long terminal session, which is not one thread that completes?

## Acceptance

- Step 1: a session started by hand appears in overlord's page in its slot's directory without sitting at a dialog, takes the named task, makes a commit on a branch in its slot, reports, is typed its exit text and closed, and its slot is released with its grant revoked, with no tmux command run by ac.
- Step 2: a start whose CLI exits at once leaves a held slot and one occurrence naming the exit status, and a second `enter` for the same name or in another pane is refused; a pane closed by hand before a report is shown as gone; a session that takes nothing is closed and the same list starts no second one.
- Step 2: with two worker slots held or three reports unassessed a pass starts nothing and says why; two sessions offered one task end with one sortie; a rejected task is reported as routed to an ended session.
- The process test and the models pass in `make verify`, with a broken variant that asks overlord before the record and one that types exit twice, each rejected.
