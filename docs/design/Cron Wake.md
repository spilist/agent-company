---
profile: design
---

The commander's picture, 2026-12-20: "각 머신에서 크론으로 cli를 켜고 'members 스킬 이용해 목표에 따라 팀을 전진시켜라' 같은 것만 띄우면 됨" (task `ws-main-1219-wake`, comment `main-0b96-wake-cron-design`).
A machine's timer wakes one CLI with one line; the controller assigns nothing, opens no window, reads no screen and types nothing.

## Existing practice

Today the seat loop reserves a task for a name, `ac worker start` claims a slot and types a prompt into a new window, and `pass` reads the window to decide when to type an exit ([Worker Turns](<Worker Turns.md>), [Worker Contract](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md>)).
Taken here: the slot claim and release, `take` with its generation check, the member skill, and the four CLIs' non-interactive runs measured in Worker Turns.
Also read: `tools/isolated.rs`, whose lesson (output to a file and a bound on waiting, never an unbounded pipe join) the wake follows; the turn executor of PR #984 is not on main and is not reused.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| A. `ac worker cron STATE ENDPOINT KEY REPOSITORY CLI[,CLI...]` run by a systemd timer (proposal) | Recover an abandoned slot, then select an owned stopped task or ready work, claim one slot, run the next installed CLI non-interactively, and release the slot after the process group ends; a wake is one short command and a unit file | `cron.rs` tests; the real run in the task report |
| B. A shell wrapper around the same steps | Shortest to write | The repository counts scripts and allows only `install.sh` ([Development](<../Development.md>)); `ac docs sources` rejects it |
| C. Make the seat loop non-interactive | Keeps assignment by the controller and the name reservation | Keeps the pane reading, restart allowance and resume machinery this removes |

Each wake obtains the slot-root wake lock and reconciles recorded abandoned cron slots before reading the board. Right after that it applies the peer's network admission to STATE (the `network-hold` entry, and on macOS a missing, unsatisfied, expensive or constrained path): a held network ends the wake as `network_hold` with its reason, before the board is read or a slot claimed, so a laptop on a metered line takes no work. A running task owned by the standing session takes priority; a waiting task is eligible when its routed conversation has a new or amended unread message. The next CLI reads and acknowledges the task conversation and uses the existing sortie. This starts a fresh CLI context, not an exact provider-session resume. A slot whose observed holders all began before the wake that claimed it, or whose recorded wake belongs to a different boot (for example an orphaned test server whose working directory was the slot tree), is held as `unrelated`, never signalled, and counted as neither `live` nor `unknown`, so a member that died before reporting still has its stopped task resumed. With no stopped or ready work, and no uncovered goal condition it may open (below), the wake ends. Otherwise it rotates the CLI, claims a slot, and starts a bounded non-interactive turn. Output remains in STATE after release. The wake line tells members to publish only through the queue handoff (no pull request, report with the `ac:queue` row) and to push only the handoff branch their take receipt names. The slot is released only after its process group is absent, no child still holds the inherited wake lock, and the ordinary slot checks preserve dirty or unreachable work. A per-slot owner records the boot and start time; before invoking the CLI, a small waiting bootstrap records its process group while holding the wake lock. A later wake can reconcile a claim interrupted before registration as well as a finished group. A slot that cannot be released safely stays held and is reported in `held` with its reason and a `state`: `live` for a live process, `kept` for a dirty or unreachable tree whose processes are proven absent, and `unknown` when absence could not be established (a corrupt or inconsistent marker or unreadable process state). It is never discarded or signalled and never stops the wake, which continues with the other slots and says `no_slot` when none is free. A `live` or `unknown` slot may still be working on an owned sortie, so while one exists the wake continues no running or waiting sortie and its turn's prompt allows only ready work. A marker whose boot or start differs from its owner is inconsistent, not a reboot. Process observation requires Linux `/proc`; on any other host every observation fails, so recorded cron slots stay `unknown` and a wake that needs a new owner reports `unobservable` with its `held` slots instead of claiming one. A native observer for other hosts belongs to the macOS cron rollout. A detached descendant that closes the inherited lock and escapes the recorded group after its direct parent exits is not proven absent by this mechanism; the real run must not be represented as establishing that case.
When the turn ends, and again at the start of the next wake, the wake returns to the main role each task conversation still routed to the standing session unless its task is running or waiting, because such a sortie keeps its route so the next wake can continue it or answer the wait; the standing session may return only a route it holds itself, which its company `work` grant allows without `manage`.
The member takes one task with `take`, which already checks the task's generation and revision, so two machines cannot hold one task.
When every ready and stopped task is already covered by a live member, the wake opens the board's `uncovered` goal condition (a condition of a goal whose work is exhausted that no task covers) as work with its own credential, through the ordinary `work` request with the projected goal thread, basis and fixed key, then reads the board again and hands the new ready task to the member it starts. The key and the basis make a second machine's request replay or be refused, and the `work` operation rechecks coverage at commit for a `next-` key, so a condition becomes one task even when main opens it meanwhile under another key. `work` needs `create` on the goal and on its interpretation thread's target, and the board shows a condition only to a reader holding both, so a wake without `create` sees none and opens nothing while main's board still shows it; `opened` records an opened task, or the error of a race or lost reply, which the next wake's identical request replays.

## Smaller alternative

Only the timer line, with the existing `ac worker peer` tick unchanged.
Dropped because it still starts a window and reads it, which is the cost the commander named.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Whether slot observations permit continuation (`AcWorker.cron_quiet_exact`) | Lean | `cronQuiet` generates the Rust predicate and the concept map condition | `cron.rs` checks the observation inputs and prompt |
| Which work is available, which CLI runs next and when a turn is stopped | Handwritten | Reads the clock, the PATH and child processes | `cron.rs` unit tests for ready selection, continuation behind a live or unknown slot, rotation, wall and stall limits and no surviving child |
| A recorded cron slot not proven idle stays held as `unknown` and is never released or signalled | Handwritten | Its input is an operating-system process observation | `cron_recovery` test with an injected failing, partly failing and corrupt-marker observer, runnable on every host |
| A wake with nothing to take opens one uncovered goal condition, once across machines | Handwritten | The wake reads the board over HTTP and calls the ordinary `work` request; coverage reads journal text no model holds | `next_create` unit tests for coverage and the request; `command_test::next_result` opening and taking it in an isolated store |
| A standing session may take a ready task routed to main | Handwritten | The grant check is outside any model: it is the `Company` scope of a `work` grant, which the workspace already enforces and audits by session name | A real run by a `cron-HOST` session; its take of an unrelated task is refused without the grant |

The journal retains its generation and ownership checks; workspace take additionally permits a company-granted member to claim ready work routed to the current main role and transfers the route in the claim transaction.

## Authority

Today main grants a worker `work` on one task.
A wake has no task yet, so each machine needs one standing session (`cron-HOST`) with a `Company`-scope `work` grant, and `create` on the goals whose uncovered conditions it should open; the take operation permits main-role routes only with that grant, while explicitly assigned routes remain protected. The grant is audited by session name and revocable.
Registering and granting need `manage`, so main or the commander does it once per machine.

## Recommendation

Adopt A, first on one machine with Claude, then the same command on the other machines.
What could change it: a CLI whose exit status cannot tell a limit from a failure (not yet provoked), or a board read that is too heavy for a ten-minute timer (it is about 14 MB and under a second locally; a narrower read is the next change).
Once real wakes have run, delete for the served CLIs: the input-field judgement and typed exit in `seat_idle.rs` and `pass.rs`, window-based resume in `resume.rs`, the receiver busy inference and the seat loop's name reservation. Nothing is deleted in the first piece.

## Acceptance

A result that meets the written task and still violates the commander's words: wakes that run but leave a window, a process or a slot, or an agent that still needs main to assign it work.
Observable: a ready task is taken, worked and reported with no human input, and afterwards `ac slot list` shows the slot free, no process of the turn remains and no window was opened.
A mid-turn correction waits for the next wake, which is a loss against option B of Worker Turns and is accepted by the commander's picture.
Only Claude and Codex are served; Pi, OpenCode and agy follow once the first piece holds.
