---
profile: design
---

A machine timer runs one CLI on one journal sortie without opening a window, reading a screen or typing a command.
The commander can check the current owner on the board and see when the machine releases the slot.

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

## From selection to release

1. Under the slot root's wake lock, read [the narrow wake view](<../../crates/ac-worker/src/worker/Worker Contract.md#coordinating-active-work>) and recover finished slots even if the read failed.
   An invalid read ends the wake as `unreadable`.
   Return up to five finished conversation routes to main, ready tasks first, then read again after a successful return.
2. Find stopped running sorties and eligible waits of this session that [no other turn covers](#what-a-live-slot-covers).
   The server supplies unread messages, including corrections, and checks [prerequisites and grants](<../../crates/ac-worker/src/worker/Worker Contract.md#whose-authority>).
   An ordinary message does not wake a question wait: its recorded answer or closure returns the task to ready and main's route for a member with company `work` authority. A wait without a recorded counterpart returns the task to ready at once as a handback; a second handback at the same revision goes to main.
   Each unread version can start up to three resumed turns. The wake counts it before launch so an interrupted wake counts.
   A new report observed on the same sortie exhausts the offered versions even if the CLI then exits with an error.
   A failed CLI exit without that evidence restores the attempt.
   Acknowledging a version ends its eligibility. New messages and corrections have their own counts.
   A confirmation can start another turn even when it adds no evidence.
   The local cursor rotates among eligible sorties and reserves one place in each rotation for ready work when available.
   A released prerequisite wait goes through selection for a new take.
3. With no work to continue or take and no withheld work, an admitted wake can open one `uncovered` goal condition.
   This requires `create` on the goal and its interpretation thread's target.
   The ordinary `work` request uses the projected goal thread, basis and a fixed `next-` key.
   The controller rechecks coverage at commit even if main used another key.
   The wake records success or uncertainty in `opened` and refreshes selection after success.
4. Choose an available CLI, claim a slot and read again before launch.
   Recheck admission and require a continuation to remain eligible on the same sortie.
   Otherwise, when ready work was available, use the first free candidate's `expected` basis for [take](../../crates/ac-worker/src/worker/cron_work.rs#take).
   After a take, reread the wake view and require the same running sortie, actor, route and permission before launching.
   Recheck start settings on that read. A stop releases the slot and leaves the committed sortie for the next admitted wake.
   A failed, superseded or uncertain take starts no CLI and returns `take_failed`.
   The next wake reads the journal to discover whether the take committed.
5. Record the handed task, sortie, session and launch snapshot in the [slot marker](<Worker Records.md#inventory>).
   The bootstrap registers its process group before starting the CLI.
   The wake waits for registration or a ten-second deadline before releasing its lock.
   The CLI uses a fresh context and reads this task's conversation before fetching the handoff.
   The saved commit must be reachable from a local branch or checkpoint in the authorized repository or from a freshly pruned origin handoff; another repository, new clone, or stale remote-tracking value is not a checkpoint.
   On an unchanged wait with no further work possible, it acknowledges the versions it read, keeps the existing wait and ends the turn.
   Otherwise it works on that sortie and reports the result or a changed blocker without taking again.
6. Bound the turn by four hours and apply the stall rule below.
   Output stays in STATE outside the slot root.
   At exit, check the slot again and return finished routes to main.
   Running and waiting tasks retain their routes.

Recovery checks boot identity, process group and worktree use before attempting release.
Under the slot lock it verifies the current token, [preserves dirty or unreachable work](../../crates/ac-sessions/src/slots/preserve.rs#preserve) on a local `saved/*` branch and rechecks release conditions.
If the index differs from HEAD, the first commit preserves the staged version before any separate worktree version.
Recovery never pushes that branch.
A slot stays held as `live` while in use, `kept` when preservation or release fails, or `unknown` when the evidence is unreadable or inconsistent.
An unknown slot prevents the wake from assuming a sortie is unattended.
The process observer requires Linux `/proc`.
On other systems recorded cron slots remain unknown and a wake needing a new owner reports `unobservable`.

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
While the group may be alive the marker covers its exact journal sortie and later takes carrying this turn's request-key prefix.
A task name alone cannot extend that coverage to a new generation.
For an unprefixed take by the same session absent from the launch snapshot, defer continuation for twenty minutes after the take.
An unreadable take time counts as recent.
This fallback covers a client that lost the marker environment or uses an older build.
On one machine the first checkout after a first take came after about 16 seconds in the median and 898 seconds at most.
A live marker without a sortie and an unknown observation conservatively cover every sortie.
A wake hands over at most one sortie, so several abandoned turns need several wakes.

## Smaller alternative

Only the timer line, with the existing `ac worker peer` tick unchanged.
Dropped because it still starts a window and reads it, which is the cost the commander named.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Whether slot observations permit continuation (`AcWorker.cron_quiet_exact`) | Lean | `cronQuiet` generates the Rust predicate and the concept map condition | `cron.rs` checks the observation inputs and prompt |
| Which sorties a live slot covers (`AcWorker.cron_covers_exact`) | Lean | `cronCovers` generates the Rust predicate | `cron_recovery` tests for a journal-named marker, a conservative old marker and an ended process; `cron_work` test for the twenty-minute fresh bound; `command_test::cron_orphan` for the next wake |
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

Use the timer and keep the window launcher until real wakes have been observed on both Linux and macOS.
The narrow read avoids a full board transfer measured at 25 MB compressed and 12 seconds.
Keep [CLI rotation and local limit deadlines](<Worker Records.md#inventory>) so a typed refusal leaves another CLI eligible.

## Acceptance

A ready task is taken, worked and reported without a human or a window.
After the turn, check that no turn process remains, `ac slot list` shows a free slot and any saved work is recoverable locally.
A correction can wait for the next wake.
Exercise each [supported CLI](../../crates/ac-agents/src/agents/worker.rs#turn) before claiming coverage for it.
