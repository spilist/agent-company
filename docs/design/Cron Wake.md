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

Each wake obtains the slot-root wake lock and reconciles recorded abandoned cron slots before reading the board. Right after that it applies the peer's network admission to STATE (the `network-hold` entry, and on macOS a missing, unsatisfied, expensive or constrained path): a held network ends the wake as `network_hold` with its reason, before the board is read or a slot claimed, so a laptop on a metered line takes no work. A running task owned by the standing session takes priority; a waiting task is eligible when its routed conversation has a new or amended unread message. The next CLI reads and acknowledges the task conversation and uses the existing sortie. This starts a fresh CLI context, not an exact provider-session resume. With no stopped or ready work the wake ends. Otherwise it rotates the CLI, claims a slot, and starts a bounded non-interactive turn. Output remains in STATE after release. The slot is released only after its process group is absent, no child still holds the inherited wake lock, and the ordinary slot checks preserve dirty or unreachable work. A per-slot owner records the boot and start time; before invoking the CLI, a small waiting bootstrap records its process group while holding the wake lock. A later wake can reconcile a claim interrupted before registration as well as a finished group. A slot that cannot be released safely (a dirty tree, a corrupt or inconsistent marker or unreadable process state) stays held and is reported as `held` with its reason in every wake's result; it is never discarded and never stops the wake, which continues with the other slots and says `no_slot` when none is free. A slot whose process is still running is counted in `live`, not `held` (except an unrelated holder, below); `pending` counts the live members that have not yet taken any task they were woken for (their marker lists up to eight ready IDs and is under five minutes old; a member woken only for stopped work is never pending; a listed task that left the ready list clears only the oldest wake that listed it, so the other wakes keep waiting for what remains ready). A wake that cannot get the lock within a minute says `lock_busy` and ends; every other result carries the `stopped` count. A slot whose only holder started before the wake that claimed it (for example an orphaned test server whose working directory was the slot tree) is listed under `unrelated` with its pid, name and start time, stays held and is never killed, but is not counted in `live` and holds no `pending` charge, so stopped work is resumed while the orphan keeps its slot. The wake line tells members to publish only through the queue handoff (no pull request, report with the `ac:queue` row) and to push the handoff ref as `worker/<session>-<task id>`, because every member of a machine shares one session name. Process observation currently requires Linux `/proc`. A detached descendant that closes the inherited lock and escapes the recorded group after its direct parent exits is not proven absent by this mechanism; the real run must not be represented as establishing that case.
When the turn ends, and again at the start of the next wake, the wake returns to the main role each task conversation still routed to the standing session unless its task is running or waiting, because such a sortie keeps its route so the next wake can continue it or answer the wait; the standing session may return only a route it holds itself, which its company `work` grant allows without `manage`.
The member takes one task with `take`, which already checks the task's generation and revision, so two machines cannot hold one task.

## Smaller alternative

Only the timer line, with the existing `ac worker peer` tick unchanged.
Dropped because it still starts a window and reads it, which is the cost the commander named.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A wake runs for ready work or an owned stopped sortie; which CLI runs next; when a turn is stopped | Handwritten | Reads the clock, the PATH and child processes | `cron.rs` unit tests for ready selection, rotation, wall and stall limits and no surviving child |
| A standing session may take a ready task routed to main | Handwritten | The grant check is outside any model: it is the `Company` scope of a `work` grant, which the workspace already enforces and audits by session name | A real run by a `cron-HOST` session; its take of an unrelated task is refused without the grant |

The journal retains its generation and ownership checks; workspace take additionally permits a company-granted member to claim ready work routed to the current main role and transfers the route in the claim transaction.

## Authority

Today main grants a worker `work` on one task.
A wake has no task yet, so each machine needs one standing session (`cron-HOST`) with a `Company`-scope `work` grant; the take operation permits main-role routes only with that grant, while explicitly assigned routes remain protected. The grant is audited by session name and revocable.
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
