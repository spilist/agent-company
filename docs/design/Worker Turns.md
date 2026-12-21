---
profile: design
---

A worker holds a tmux window and a work slot from its start until someone types an exit into the window, and a CLI whose composer ac cannot read (OpenCode, agy, Pi) was never exited by ac before the narrow close described under Smaller alternative.
The commander asked, in the words the task's requirements quote, on 2026-12-19 07:00 KST "지금 보니 tmux 가 켜지기만 하고 꺼지지 않는 것 같은데 내 착각인가? 대원들 깨우는 구조가 최적인가?" and earlier "non interactive mode 로 뜨든가 해야 하는 거 아닌가? 냄새 나네" (task `ws-main-1219-wake`, requirement 2).
Required outcome: a worker that has reported or is waiting holds no window, no process and no slot, and the commander sees a worker's screen only when they ask for it; what must survive is delivery and `seen` of mid-work messages, resuming the same conversation, the web Terminal view, rotation and account choices, slot isolation and the member workflow.
This note is the design and the measured per-CLI evidence; its one code change is the narrow close of an unreadable-composer pane after a report or wait (see Smaller alternative). At the CLI level, a Codex task was done in two turns with a correction between them and no process left behind, and the other three CLIs were shown to remember turn 1 in turn 2 (none was given a correction); nothing runs through ac, and the after-count is unmeasured until step 2 ships.

## Existing practice

`ac worker start` claims a slot, writes a prompt and types one `enter` line into a new overlord pane; the CLI then lives until `pass` types its exit text ([Worker Sessions](<Worker Sessions.md>), [Worker Contract](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md>)).
Exit is refused where the composer's state is unknown, and for OpenCode the contract says guarded typing, nudges and shortcuts stay unavailable and "its pane is still quit by a person".
A wait or a report therefore keeps window and slot until a person acts.
Read on 2026-12-19 about 09:00 KST: 17 windows in the tmux session `ac-workers` (window 0 a shell, windows 1 to 16 the agents) and 16 held slots in `~/.cache/agent-company/slots/state.json`; by the journal the 16 holders are 11 `running` (this worker among them), 2 `reported` (`ws-main-1218-freelimit`, `ws-main-1219-reviewers`), 1 `ready` with no running sortie (`ws-main-1219-fleet`) and 2 that match no task, so 3 to 5 of 16 slots (19 to 31 percent) are held by workers with nothing to do; the commander's 07:00 count was 4 of 18 windows. The two unmatched holders are unresolved, which is why this is a range.
Reusable: the adapter crate that names each CLI's argv, the slot claim and release, the credential and grant lifecycle, rotation, profile and account choice, and the reviewer run of `ws-main-1219-reviewers` (reported at `08ca10bf`, not yet in `main`), which already starts a CLI once non-interactively and records session, model, tokens and result in the ledger.
That run is the same mechanism for one turn; this design adds the continuation across turns and the work-session lifecycle, and does not add a second adapter.

## The four CLIs, run for real on 2026-12-19

Each row was executed in a scratch directory with a two-turn exchange in which turn 2 asked what turn 1 said.

| CLI (version) | One turn | Next turn on the same conversation | Observed |
|---|---|---|---|
| Codex 0.177.4 | `codex exec --json -s workspace-write PROMPT`; thread id in the first event `thread_id` | `codex exec resume --json THREAD PROMPT` | Process exits at the turn's end. Turn 2 remembered turn 1 and read 92 341 of 106 435 input tokens from cache. A resume does not carry the sandbox: with no flag it stayed read-only and its write failed ("Write approval failed"), so every turn must pass the mode again (`-c sandbox_mode="workspace-write"` made it write). `resume` also lacks `-s`. |
| Claude Code 2.1.353 | `claude -p --output-format json --permission-mode acceptEdits PROMPT`; `session_id` in the JSON | `claude -p --resume SESSION PROMPT` | Remembered the word; 22 439 cache-read tokens on the second turn. |
| OpenCode 2.6.3 | `opencode run --format json --auto PROMPT`; `sessionID` in every event | `opencode run --session SESSION PROMPT` | Remembered the word. `--auto` approves what is not denied. |
| agy 1.6.1 | `agy --output-format json -p='PROMPT'` (the prompt must be attached with `=`; `-p PROMPT --output-format json` consumed the flag as the prompt and exited 2); `conversation_id` in the JSON | `agy --conversation ID -p='PROMPT'` | Remembered the word; 8 109 cache-read tokens. |

All four end their process when the turn ends and print a session id, so a turn is one process whose exit status and final text ac can read, and nothing is typed into any composer.
Each turn is ac's own call, so it carries the account, profile, model and no-ask mode that today's `enter` line carries; that is one more place the adapter's flags must be right on every turn, as the Codex sandbox shows.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| A. Keep interactive panes; type exit reliably, give OpenCode a composer probe | Smallest code change; keeps live view and queue shortcuts. The waiting worker still holds window and slot, start failures stay inside the window, and a probe depends on each TUI's internals. | The contract names the OpenCode gap; the 07:00 observation. |
| B. Turns: one non-interactive process per turn; the session id is the worker's identity; a message or an end of wait makes ac start the next turn on the same session; a pane is opened only when the commander asks | A finished or waiting worker holds no process, window or slot; a start failure is an exit status and a line of stderr in the record; mid-work corrections become the next turn's input. Loses: a message does not reach a turn already running (it waits for the turn to end), the live view of a running turn is a log tail and not the TUI, tool approval is the no-ask mode of each CLI, and a subagent lives and dies inside the turn. | The table above; the Codex sandbox carry-over fault. |
| D. One long-lived headless process per worker that reads turns from stdin (`agy --input-format stream-json`, Claude `--input-format stream-json`, OpenCode's private `serve --stdio` channel that already delivers to idle sessions) | Keeps mid-turn delivery and drops the window; Codex has no such mode in `exec`. It still holds a process and a slot while the worker waits, which is the leak, so it fixes the window and not the wait. Not measured here. | `agy --help`, `claude --help`, Worker Contract line on OpenCode delivery. |
| C. B for waiting and ended workers only; a worker keeps a pane while it is running a turn | Closes the leak without changing what the commander sees during work. Two paths to maintain. | Every leak observed was a worker not running a turn (reported, waiting, never started, shell). |

Option C is B with a view, and the main's proposal in the task, "tmux 창은 사령관이 보려 할 때만 연다", is B.
A slot is released at the end of the turn that reports or waits and re-claimed, in a worktree at the same branch, when work resumes; a worker with uncommitted work keeps its slot as `pass` does today.

## What B loses and what it costs

- Mid-turn delivery: a correction waits for the end of the running turn; `seen` is recorded by the next turn's reading, as today for a worker that reads only at checkpoints. Queue and steer shortcuts (Contract, working shortcuts) have no turn to act on and are retired for turn workers; OpenCode's `delivery: prompt` pane channel and the rotation preference for delivery-capable CLIs become moot, since delivery is the start of the next turn.
- Approval: a turn runs in the CLI's no-ask mode, as workers do today (decision of 2026-12-09, [Worker Sessions](<Worker Sessions.md>)), but per-CLI strength differs and was not compared: `--auto` (OpenCode, approves what is not denied), `-c sandbox_mode` (Codex, must be repeated on resume), `--permission-mode acceptEdits` (Claude, which does not cover shell commands, so a shell-heavy worker needs a stronger mode), `--dangerously-skip-permissions` (agy). Trust dialogs and the commander-question path of the Contract do not exist without a pane and need a start-failure record instead.
- Subagents live and die inside one turn; cold start, MCP set-up and cache re-read happen per turn. Latency and cost per turn were not measured; only token cache reads on resume were (Codex 92 341 of 106 435, Claude 22 439, agy 8 109).
- Exit status: no limit or login failure was provoked, so whether each CLI's status separates them from a task failure is unknown and is the first thing step 2 must read.

## Integration with today's pass, which the first review found

Today's `pass` derives every fact from an overlord pane (`pass.rs:16-30`); a gone pane with no exit mark is `Vanished` and a pane without a session id is `Unseen` (`generated.rs:239-282`), and `Release` returns the threads, revokes `{name}-grant` and deletes `credentials/NAME.key` (`pass.rs:344-371`), while acknowledgement of mid-work texts uses that credential (`window.rs:152`).
So a paneless turn needs its own facts (process status and the session id from the CLI's output) and a resume must re-register, re-grant and re-assign under the same name, or acknowledgement of a message that arrived after release fails; today's `resume.rs` instead reserves a new name `ar-DIGEST-N` and a new CLI session (`resume.rs:24-27,176-178`), so a turn resume is a different path from it and the two must be merged or kept apart on purpose.
A slot claim resets to a detached `HEAD` and a release refuses unreachable commits (`slots/mod.rs:24-37`), so re-claiming means choosing a slot, checking out the worker branch, and losing build output left in the old one.
The web Terminal's pane today is the one `start` creates and `pass` matches by pid and start time; a pane that appears on request must be recorded as the commander's view so `pass` does not read it as `Foreign` or `Vanished`.
This is why step 2 is the Lean state change and not an adapter addition, and why this note does not claim a first piece integrated in ac.

## Smaller alternative

Only the exit: have `pass` end an OpenCode pane through overlord's process kill instead of typed text.
Dropped as the whole answer because it leaves waiting workers holding slots and start failures hidden in windows, which are two of the three leaks the commander listed; main's 09:15 correction on the task thread asked for it first, and it is built in the same change: `pass` closes a pane whose composer overlord cannot read once the report or wait is recorded (`pass.rs`, test `a_pane_whose_composer_cannot_be_read_is_closed_after_the_report_not_typed_into`). It covers local workers of the CLIs whose composer overlord cannot read (OpenCode, agy, Pi) once the task is reported or its sortie rested untaken, and loses unsent composer text there; Codex, Claude and Muse still need a clear composer, a peer worker or exact restart still waits for a person, a worker idle with taken but unreported work keeps its pane, and a dirty slot stays held, so waiting workers keep their slot until step 2.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Whether a worker holds a window, process and slot, by its state: in a turn, between turns with a message or an ended wait pending, waiting, reported, failed to start | Lean | A pure function of decoded state, to sit in `Worker.lean` beside the pass | Proposed theorem `held_iff_in_turn_or_dirty` (not yet written): a state holds a window, process and slot only in a turn or with uncommitted work. |
| Which next turn follows: pending message, end of wait, or none, and that a delivered message is acknowledged before it is dropped from the pending set | Lean | A pure function of the pending set | Proposed theorem `next_turn_exact` (not yet written) over decoded pending sets. |
| Each turn starts at most once for one message set and a restart or a second pass in any order does not start two on one session | TLA+ | Interleaving of passes and restarts is concurrency | Proposed property `OneTurnPerMessageSet` (not yet written) with two passes, one restart and three messages. |
| How a turn's exit status is classified as done, waiting, limit, login failure or task failure | Handwritten | The statuses and messages are the CLIs' and unverified here. | Provoke a limit and a logged-out start for each CLI once and record the status and text. |
| Re-claiming a slot on resume checks out the worker branch and re-registers, re-grants and re-assigns under the same name before the turn starts | Handwritten | Git and the credential store are outside the model. | One process test with a stand-in overlord that releases and resumes a worker with a message pending, and checks the acknowledgement after resume. |
| The argv of one turn per CLI, including the sandbox and approval flags that resume does not carry | Handwritten | The flags are the CLIs' own and change with their releases. | Run each adapter's argv against a fake CLI that records its argv, and on release run one real two-turn exchange per CLI, which is what exposed the Codex sandbox and the agy prompt flag here. |
| Reading the session id and result from each CLI's output | Handwritten | The output formats are the CLIs'. | The same real exchange. |

## Recommendation

Adopt B, in four steps, each of which keeps today's path until the next replaces it: (1) the reviewer run's launcher gains a turn that takes a session id and resumes; (2) a work turn for one CLI, Codex first because it is measured and has a cache hit above 80 percent on resume, ending its process and releasing its slot on report or wait; (3) the other three adapters; (4) the web Terminal's open-on-demand view, which attaches to the session's log while a turn runs and opens a read-write pane on resume only on request.
Overlap with the sibling tasks: `ws-main-1219-reviewers` owns the one-shot launcher and ledger, which step 1 extends and does not copy; `ws-main-1219-fleet` owns which machine, profile and login a turn uses and is read by step 2 and not changed; `ws-main-1218-freelimit` owns the free-to-Go switch, which in B is a different `--model` on the next turn, so a limit stop is an exit status the next turn can act on instead of a frozen screen.
The assumption most likely to change this is a CLI whose resume cannot take the mode flags of its first turn, or a cache that expires between a long wait and its resume; Codex's 87 percent hit in the measured exchange was seconds apart and a wait of hours is unmeasured.

## Acceptance

A result that meets the written task and still violates the commander's words: turns that end cleanly while the commander can no longer see a worker's screen or send a correction. B delivers a correction at the start of the next turn and not to a running one; whether that meets "작업 중 교정" is the commander's decision, and this note asks it as one: accept next-turn delivery, or require mid-turn delivery, which means option D's channel for the turn's duration. Until answered, step 2 must not retire the queue and steer shortcuts.
The view is in step 4 and a worker's screen during a turn is a log tail until then; a worker served by step 2 without step 4 fails the viewing half of this acceptance.
Before and after, same hour: held slots whose worker has nothing to do over held slots (today 3 to 5 of 16), and open `ac-workers` windows whose worker reported or waits (today 4 of 18 by the commander's count and at least 3 of 17 now); the target is zero for both for every CLI whose turn step 2 or 3 has shipped, counting a worker that keeps its slot for uncommitted work as held, and a worker "has nothing to do" when its task is reported or its sortie waits.
Existing checks stay until the Lean transition replaces the pass tests; no test is removed by this note.

The simpler picture the commander drew on 2026-12-20, a timer that wakes a CLI with one line, is in [Cron Wake](<Cron Wake.md>).
