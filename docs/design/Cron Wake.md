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
| A. `ac worker cron STATE ENDPOINT KEY REPOSITORY CLI[,CLI...]` run by a systemd timer (proposal) | Read the board, end at once when no task is ready, claim one slot, run the next installed CLI non-interactively with one line, end with the process, release the slot; a wake is one short command and a unit file | `cron.rs` tests; the real run in the task report |
| B. A shell wrapper around the same steps | Shortest to write | The repository counts scripts and allows only `install.sh` ([Development](<../Development.md>)); `ac docs sources` rejects it |
| C. Make the seat loop non-interactive | Keeps assignment by the controller and the name reservation | Keeps the pane reading, restart allowance and resume machinery this removes |

Each wake: (1) the board has no ready task, so print `idle` and end; (2) otherwise take the CLI after the last one used (a cursor in STATE), so a limit or login failure passes to another CLI at the next wake; (3) claim a slot; (4) run Claude (`-p --output-format stream-json`) or Codex (`exec --json`) in its no-ask mode in the slot's tree with a line naming the member skill, `ac`, the endpoint and the key file; (5) output goes to a file, the turn is stopped at four hours or after thirty minutes without output growth, and the whole process group is killed when the turn ends; (6) release the slot, and a refusal (uncommitted or unreachable work) is printed and leaves the slot visibly held.
The member takes one task with `take`, which already checks the task's generation and revision, so two machines cannot hold one task.

## Smaller alternative

Only the timer line, with the existing `ac worker peer` tick unchanged.
Dropped because it still starts a window and reads it, which is the cost the commander named.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A wake runs only when a task is ready; which CLI runs next; when a turn is stopped | Handwritten | Reads the clock, the PATH and child processes | `cron.rs` unit tests for ready selection, rotation, wall and stall limits and no surviving child |
| A standing session may take any ready task | Handwritten | The grant check is outside any model: it is the `Company` scope of a `work` grant, which the workspace already enforces and audits by session name | A real run by a `cron-HOST` session; its take of an unrelated task is refused without the grant |

This design adds no decision of the company's state machine: `take`, `report` and `wait` are unchanged.

## Authority

Today main grants a worker `work` on one task.
A wake has no task yet, so each machine needs one standing session (`cron-HOST`) with a `Company`-scope `work` grant; `take` has no thread to route on (`operations.rs`), so that grant is the only change in authority, audited by session name and revocable.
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
