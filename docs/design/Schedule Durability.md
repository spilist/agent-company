---
profile: design
---

A periodic device (9시 회고, 당직, 감시 등) must survive a controller restart exactly once or show as uncertain, must not run twice for the same due time, and must show its next due and last result on the company index.
The legacy runtime lost deploy wakes on ingest failure and scheduled ten timers for two deploys that needed manual stopping, as ranked in [Legacy Priorities](../<Legacy Priorities.md>).
The end picture of periodic devices running separately without waking main is in [End Picture](<End Picture.md>), and the gap is tracked in [Operating Coverage](../<Operating Coverage.md>).
The later [progress while main is closed](../Roadmap.md#progress-while-main-is-closed) correction supersedes the non-waking choice below: goal premortem, daily retro and similar scheduled notices are tasks meant to wake main, while current code can only post them to a main conversation and cannot start a closed main; the scheduler's once-only record remains valid.
This design is the durable record and the once-only rule behind it, beside the [duty run](<Duty Run.md>) one-run rule.

## Existing practice

The legacy runtime at `~/.cache/ceal-orchestration` (read only, not run for this design) recorded five wake ingestion failures with deploy wakes lost (`legacy:state/check.log:6176`) and a snapshot implementation scheduled ten timers for two deploys, six of which needed manual stopping (`:11097`).
Its scheduled and event wakes were `legacy:bin/main_watch_runner.py` calling `main_scheduled.py`, `main-watch.sh` and `wake_gate.py`, with systemd tick timers; the observed scheduled task file was empty.
Taken from it: a wake that is recorded before it is delivered, and one timer per deploy rather than one per attempt.
Not taken: its gate kept an outdated list of kinds and lines that matched no kind went to a reject log nobody read.
In ac today, `ac workspace watch` checks report standing readings with occurrences, and the controller runs `duty::tick` every second; neither records a next due or a last run, and the company index automatic-device list (`web/src/Links.svelte`, `web/src/company-stats.json`) is a static snapshot with no next or last field.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Proposal | One durable schedule row per device (interval, next due) and one run row per (device, due) written before execution; a started-but-unfinished run is shown as uncertain and never refires; duplicate due records collide on the run key and create no second run; the company index shows next due, last result and uncertain live from the store beside the snapshot inventory | Legacy wake loss and timer duplication above; duty occurrence once-only pattern in `Duty Run.md` |
| systemd timers per device, mirrored into the store | The host already fires periodic work, but host timers die with the host file and cannot show uncertain across a controller restart without a second record | The snapshot already lists host timers as inventory; they are not the company devices (End Picture S15 table) |
| In-memory controller timers, persisted by copying on shutdown | Cheaper, but a crash between due and shutdown copy loses the run and shows nothing, which is the legacy failure | Legacy deploy wakes lost on ingest failure |

## Smaller alternative

Considered: recording only next due and last result, with no started marker.
Dropped because a crash mid-run then looks identical to a run that never fired, and the judge cannot tell “once or uncertain” from silence.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A due time has arrived when now reaches next due | Lean | | |
| A due run starts only when no run for that device is dangling (started without finished) | Lean | | |
| A dangling run is shown as uncertain and is never refired | Lean | | |
| The next due after a finished run is its finish time plus the stored interval | Lean | | |
| At most one finished run per (device, due) with restarts and duplicate records in any order | TLA+ | | |
| No run starts outside its due time | TLA+ | | |
| A dangling run stays visible across a controller restart | TLA+ | | |
| Ordering an uncertain device ahead of a waiting one, and formatting next and last for the index | Handwritten | It is one ordering over stored rows with no branch to prove. | The process test that a dangling device shows uncertain first in the snapshot and the index line |
| How old a due is and how the next due is computed in stored time formats, which SQL date arithmetic supplies | Handwritten | It is date arithmetic that supplies the facts the Lean rules decide on. | The process tests for due, duplicate and restart |
| When nothing starts, the controller rests until the earliest due of a device not yet due, or until a journal change when none is; a due device whose run dangles ends no rest, and only a due device reads its run history | Handwritten | Lean decides one device and TLA+ has no sleep or wake, so no model checks that the clock never sleeps past a due that can start. | `a_due_device_whose_run_dangles_ends_no_rest`, which also reads rows from a store without a run table; the rest until a journal change rests on reading `rest` and the clock |
| Writing the run row before execution and advancing the due in the same transaction | Handwritten | Transaction and file behavior is outside the model. | The process test that a crash after start but before finish leaves an uncertain row and no second run |

## Recommendation

Build the record first: `workspace_schedules` (one row per device) and `workspace_schedule_runs` (one row per device and due, unique), with the started marker written before execution.
The controller tick fires a due device once, advances its next due by the stored interval, and on restart fires a missed due once when no dangling run exists, or shows uncertain when one does.
A schedule run writes to the store and the board-visible snapshot only; it posts no per-run comment to main, per S15.
The assumption most likely to change this is that recording start and finish is the execution itself; when a real action (retro, duty run, watch) plugs in, it registers as the run body and keeps the same once-only rule.

## Acceptance

With a schedule registered for a due time in the past, a controller restart produces exactly one finished run for that due; a run crashed after start shows uncertain and produces no second run after restart.
Registering the same (device, due) twice produces one run.
The company index automatic-device list shows next due, last result and uncertain live from the store.
`make verify` passes.
