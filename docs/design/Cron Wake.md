---
profile: design
---

The commander's picture, 2026-12-20: "각 머신에서 크론으로 cli를 켜고 'members 스킬 이용해 목표에 따라 팀을 전진시켜라' 같은 것만 띄우면 됨" (task `ws-main-1219-wake`, comment `main-0b96-wake-cron-design`).
A machine's timer wakes one CLI with one line; the controller assigns nothing, opens no window, reads no screen and types nothing.

## Existing practice

`ac worker start` claims a slot and types a prompt into a new window, and `pass` reads the window to decide when to type an exit ([Worker Contract](<../../crates/ac-worker/src/worker/Worker Contract.md>)).
Taken here: the slot claim and release, `take` with its generation check, the member skill, and the four CLIs' non-interactive runs.
Also read: `tools/isolated.rs`, whose lesson (output to a file and a bound on waiting, never an unbounded pipe join) the wake follows; the turn executor of PR #984 is not on main and is not reused.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| A. `ac worker cron STATE ENDPOINT KEY REPOSITORY CLI[,CLI...]` run by a systemd timer (proposal) | Recover an abandoned slot, then select an owned stopped task or ready work, claim one slot, run the next installed CLI non-interactively, and release the slot after the process group ends; a wake is one short command and a unit file | `cron.rs` tests; the real run in the task report |
| B. A shell wrapper around the same steps | Shortest to write | The repository counts scripts and allows only `install.sh` ([Development](<../Development.md>)); `ac docs sources` rejects it |
| C. Only the timer line, with the existing `ac worker peer` tick unchanged | Smallest change; reuses the peer tick | It still starts a window and reads it, which is the cost the commander named | `peer.rs` |

The 4-hour wall bound is separate and stops a turn whatever its evidence; the stall bound never stops a turn on silence alone (see Rule placement).
Each wake obtains the slot-root wake lock and reconciles recorded abandoned cron slots right after reading the board. The board read is the narrow wake read (`GET /api/state?wake=true`) described in the [Worker Contract](<../../crates/ac-worker/src/worker/Worker Contract.md>): the shared selection rows, the goal condition this session may open and the standing session's own task routes and sorties, never the full snapshot. A read that fails or carries no selection rows ends the wake as `unreadable` and starts and continues nothing; the ready phase alone never wakes a member. When returning at least one finished conversation succeeded, the wake reads again before choosing ready work, while the stopped work still comes from the first read. A running task owned by the standing session takes priority; a waiting task is eligible when its routed conversation has an unread message from anyone but the session itself that was posted or amended after the take, unless a wait of that sortie names prerequisite tasks in `after` that are not all accepted with the requirements, consumer and mission revision they had when named. Once the session acknowledges the message, the task is no longer eligible. A message the turn never read before its wait still reaches the next wake. An unread message is offered to at most three turns, which STATE counts before each launch, so a killed wake counts; a turn that wrote a new report or wait ends the offers at once. After that only a new or amended message wakes that task again; the selection still shows the old one as unread. The count of a turn whose CLI failed is taken back. The server decides this and sends each waiting task’s `unread` messages. A wait whose latest report names prerequisites is never continued on its old sortie. Once they are accepted, the shared selection offers it like ready work and any member, its old owner included, takes it under the journal's generation fence. A wait or a repair that another session left behind and that main or the commander answered, or a waiting sortie's own question whose answer or closure was recorded, comes back as ready work through the controller's [resume tick](<../../crates/ac-worker/src/worker/Worker Contract.md#whose-authority>); other waits of a session with its own wakes stay with those wakes, while a question wait returns to ready for any member. The server marks work that its session has no current grant to do, and the wake never continues it. Its take receipt [names the saved commit](<../../crates/ac-worker/src/worker/Worker Contract.md#whose-authority>) to fetch and continue from. The wake hands one stopped or answered task to each turn, starting after the one it handed last, and the turn is told to leave every other running or waiting task alone. The next CLI reads and acknowledges the task conversation and uses the existing sortie. This starts a fresh CLI context, not an exact provider-session resume. With no stopped or takeable work, and no uncovered goal condition it may open (below), the wake ends. The turn's prompt names takeable work best first with its ground and repository, the ready work not takeable now with its blocked codes, and tells the member to read `ac workspace select` again after a refused take. Otherwise it rotates the CLI, claims a slot, and starts a bounded non-interactive turn. Output remains in STATE after release. The slot is released only after its process group is absent, no child still holds the inherited wake lock, and the ordinary slot checks preserve dirty or unreachable work. A per-slot owner records the boot and start time; before invoking the CLI, a small waiting bootstrap records its process group while holding the wake lock. A later wake can reconcile a claim interrupted before registration as well as a finished group. A slot that cannot be released safely stays held and is reported in `held` with its reason and a `state`: `live` for a live process, `kept` for a dirty or unreachable tree whose processes are proven absent, and `unknown` when absence could not be established (a corrupt or inconsistent marker or unreadable process state). It is never discarded or signalled and never stops the wake, which continues with the other slots and says `no_slot` when none is free. An `unknown` slot may be working on any owned sortie, so while one exists the wake continues none. A `live` slot [covers only what its turn may be on](#what-a-live-slot-covers). A marker whose boot or start differs from its owner is inconsistent, not a reboot. Process observation requires Linux `/proc`; on any other host every observation fails, so recorded cron slots stay `unknown` and a wake that needs a new owner reports `unobservable` with its `held` slots instead of claiming one. A native observer for other hosts belongs to the macOS cron rollout. A detached descendant that closes the inherited lock and escapes the recorded group after its direct parent exits is not proven absent by this mechanism; the real run must not be represented as establishing that case.
When the turn ends, and again at the start of the next wake, the wake returns to the main role each task conversation still routed to the standing session unless its task is running or waiting, because such a sortie keeps its route so the next wake can continue it or answer the wait; the standing session may return only a route it holds itself, which its company `work` grant allows without `manage`. At most five are returned before a slot is claimed; the [Worker Contract](<../../crates/ac-worker/src/worker/Worker Contract.md#coordinating-active-work>) says when the rest follow.
The member takes one task with `take`, which already checks the task's generation and revision, so two machines cannot hold one task.
When every ready and stopped task is already covered by a live member, and no ready task is withheld from this session, the wake opens the board's `uncovered` goal condition (a condition of a goal whose work is exhausted that no task covers) as work with its own credential, through the ordinary `work` request with the projected goal thread, basis and fixed key, then makes the selection read again and hands the new ready task to the member it starts. The key and the basis make a second machine's request replay or be refused, and the `work` operation rechecks coverage at commit for a `next-` key, so a condition becomes one task even when main opens it meanwhile under another key. `work` needs `create` on the goal and on its interpretation thread's target, and the board shows a condition only to a reader holding both, so a wake without `create` sees none and opens nothing while main's board still shows it; `opened` records an opened task, or the error of a race or lost reply, which the next wake's identical request replays.

## Whether a wake may start a turn

One [judgment](../../crates/ac-worker/src/worker/admission.rs) decides whether a CLI may start work on this machine now.
It reads the commander's start switch and skip list, which arrive with the wake read as `starts`, and this machine's load. Every wake judges once more after its slot is ready, right before it starts the CLI; a stop there frees the slot.
With the switch off, with a load over the limit or with settings that cannot be read, a wake starts nothing, continues no stopped work and opens no goal condition.
It still recovers finished slots and returns finished conversations, and its `act` is `off`, `skipped`, `overloaded` or `unreadable` with the `reason`. `skipped` means that Settings skips every worker CLI on this machine: a setting, not a fault.
A skipped CLI is passed over in the rotation, and so is one absent from an existing `worker-agents.json` of this machine (that file only names accounts; Settings holds the switch). When no other CLI is usable the act is `no_cli` and `skipped` names the skipped ones.
A turn that is already running is left to finish, whatever the switch says.
A skip entry that names a machine needs `AC_OVERLORD` in the wake's environment to learn this machine's own name. Without it the settings count as unread.
A load that this host cannot report does not stop a start.
The switch is off until the commander turns it on, and a controller that sends no `starts` leaves the wake `unreadable`, so update the controller first.

## What a live slot covers

A process that was running before the slot's owner started is not the turn's and does not hold the slot.
A process whose working directory cannot be read may be working in the slot, so it holds it as `unknown`, unless its `NoNewPrivs` is 0.
The wake asks this of `/proc/PID/status` and keeps the slot held when the line is missing or cannot be read.
Every turn starts with that bit set and no descendant can clear it, so a login's `gpg-agent` is none of the turn's, while a sandboxed child still holds the slot.
Two cases stay weak: a non-dumpable process that an already running daemon (systemd, tmux) started for a turn is not seen, and one with the bit set that is unrelated to any turn, or a turn's own `gpg-agent` until the unit ends, holds the slot.
A turn that an earlier build launched by hand has no bit, so its detached non-dumpable child is not seen either.
An untracked `.worker` folder does not keep a release from succeeding, as the [slot contract](<../../crates/ac-sessions/src/slots/Slot Contract.md>) already drops it.
Once the turn's process group is proven empty, a process it left behind still holds the slot but covers no sortie.
While the group may be alive, the slot covers the task it was handed and every task `ac workspace apply` recorded from inside the turn before sending it (`AC_CRON_TASKS`).
A request the server clearly refused is taken back from that record, so a member who lost a take does not hold the task; a lost reply or a server error keeps it.
It also covers the task whose handoff branch is checked out in its tree, or is being rebased there by a rebase begun after the turn's launch.
When no such rebase is found the wake reads `HEAD` again, because Git restores the branch before it removes its rebase state.
Until the turn has been seen recording, the slot also covers a sortie that did not exist when it was launched, but only until 20 minutes after that sortie's take, so a turn that lost the variable or runs an older `ac` has time to reach its handoff branch and a silent member does not hold back a task cut off elsewhere.
On one machine the first checkout after a first take came after about 16 seconds in the median and 898 seconds at most (2026-12-22).
A take time that cannot be read counts as recent, and a tree whose branch cannot be read covers everything.
A marker written by an earlier controller covers everything.
The wake reads the board before the slot records, because a turn records a task before its take can appear on the board.

A CLI (or for `agy`, its Gemini or Claude/GPT allowance group) whose failed turn reported a usage limit in its own events is skipped for an hour, then tried again.
The reset it named is not kept, because a changed account or bought credits can end the refusal days earlier.
Delete `cron-limit-CLI` (or `cron-limit-agy-gemini` / `cron-limit-agy-other` for `agy`) in STATE to try it sooner.

Remaining limits: one wake hands over one stopped task, so several orphans take several wakes, and a turn that writes to the workspace without `ac workspace apply` after its first recorded write is not seen.
A turn that never recorded its take and is on no handoff branch 20 minutes later, because it works without one or on a detached `HEAD` outside a rebase, can be overtaken.
A slot with a process that cannot be read and may be a turn's stays `unknown` and covers everything, even when its turn's group is already gone.

## Smaller alternative

Only the timer line, with the existing `ac worker peer` tick unchanged.
Dropped because it still starts a window and reads it, which is the cost the commander named.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Whether slot observations permit continuation (`AcWorker.cron_quiet_exact`) | Lean | `cronQuiet` generates the Rust predicate and the concept map condition | `cron.rs` checks the observation inputs and prompt |
| Which sorties a live slot covers (`AcWorker.cron_covers_exact`) | Lean | `cronCovers` generates the Rust predicate | `cron_recovery` tests for the record and branch it reads; `cron_work` test for the 20 minutes; `command_test::cron_orphan` for the next wake |
| Reading a CLI's limit refusal | Handwritten | Parses another program's event stream | `ac_agents::limit` test for rejected, warning, quoted and unrelated events |
| How long admission waits for group registration, when stopped or ready work permits another launch and when an observed slot can be released | Lean | `cron_hold_exact`, `cron_admit_exact` and `cron_release_exact` constrain the generated guards. Rust observes the deadline and processes and performs locking and cleanup. | `wake-command` exercises overlapping launches and `cron_recovery` observes surviving children |
| Which phases return a route or resume on an answered wait | Lean | `cron_route_partition` covers the phase guards. The server reads messages, acknowledgements and prerequisites and sends `unread`; the wake reads ownership and routes. | `cron_work` tests routes and the `unread` messages; `selection_tests.rs` tests who and what answers a wait |
| Which ready tasks exist and which CLI runs next | Handwritten | Reads the clock, the PATH and child processes | `cron_work` test for ready selection; `cron.rs` unit tests for continuation behind a live or unknown slot, rotation, the wall limit and no surviving child |
| The stall bound (`turnStop`, theorem `a_stopped_turn_was_a_quiet_stall_candidate`) stops a turn only when its log, own processes' CPU and HEAD stayed the same for 30 minutes and no process of its own besides the agent is alive, confirmed by a fresh sample at the deadline | Lean | Reading the evidence is handwritten ([member progress](<../../crates/ac-worker/src/worker/Worker Contract.md#member-progress>)) | `cron.rs` tests: a silent agent alone is stopped, a busy or waiting child is left to the wall bound |
| A recorded cron slot not proven idle stays held as `unknown` and is never released or signalled | Handwritten | Its input is an operating-system process observation | `cron_recovery` test with an injected failing, partly failing and corrupt-marker observer, runnable on every host |
| A wake with nothing to take opens one uncovered goal condition, once across machines | Handwritten | The wake reads the board over HTTP and calls the ordinary `work` request; coverage reads journal text no model holds | `next_create` unit tests for coverage and the request; `command_test::next_result` opening and taking it in an isolated store |
| Which takeable work goes first (`selectionRank` in [Board.lean](../../crates/ac-board/src/board/spec/Board.lean); a row is takeable when it carries no blocked code): commander spoke on the task's conversation after its latest report and the latest change of its requirements or consumer, then work returning from a report or rejection, then open goal work, then the rest; oldest wait and task id break ties. New `ac` work goes last while more than two landings wait (Rust sort key) | Lean | | Translated-rule comparison and `worker/selection_tests.rs` |
| Selection rows, route as `take` judges it for the reader, blocked codes, the reader's own slice and the wake's use of them | Handwritten | Reads SQLite rows and the HTTP answer | `selection_tests.rs`, `command_test/selection_read.rs` (member read, board look JSON, `ac workspace look` text and a refused take agree), `cron.rs` tests and the unreadable-answer wake in `cron_concurrent_test.rs` |
| A standing session may take a ready task routed to main | Handwritten | The grant check is outside any model: it is the `Company` scope of a `work` grant, which the workspace already enforces and audits by session name | A real run by a `cron-HOST` session; its take of an unrelated task is refused without the grant |

The journal retains its generation and ownership checks; workspace take additionally permits a company-granted member to claim ready work routed to the current main role and transfers the route in the claim transaction.

## Authority

Today main grants a worker `work` on one task.
A wake has no task yet, so each machine needs one standing session (`cron-HOST`) with a `Company`-scope `work` grant, and `create` on the goals whose uncovered conditions it should open; the take operation permits main-role routes only with that grant, while explicitly assigned routes remain protected. The grant is audited by session name and revocable.
Registering and granting need `manage`, so main or the commander does it once per machine.

## Recommendation

Adopt A, first on one machine with Claude, then the same command on the other machines.
What could change it: a CLI whose exit status cannot tell a limit from a failure (not yet provoked). The full board read grew to 25 MB gzip and 12 s on the production store by 2026-12-21, so the wake now uses the narrow selection read instead.
Once real wakes have run, delete for the served CLIs: the input-field judgement and typed exit in `pass.rs`, the receiver busy inference and the name reservation. Nothing is deleted in the first piece.

## Acceptance

A result that meets the written task and still violates the commander's words: wakes that run but leave a window, a process or a slot, or an agent that still needs main to assign it work.
Observable: a ready task is taken, worked and reported with no human input, and afterwards `ac slot list` shows the slot free, no process of the turn remains and no window was opened.
A mid-turn correction waits for the next wake, which is a loss against starting the next turn when a message arrives and is accepted by the commander's picture.
Only Claude and Codex are served; Pi, OpenCode and agy follow once the first piece holds.
agy needs `-p='PROMPT'`; `codex exec resume` does not carry the sandbox mode and has no `-s`, so pass it every turn with `-c sandbox_mode=MODE`.
