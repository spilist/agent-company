---
profile: design
---

Work piles up and becomes late because placement ignores machine load, gate-failed reports are invisible and stuck, verification repeats work, and starts lack a visible-result priority; the commander and main need outcomes and reasons visible without manual chasing, as described in [development](../Development.md) and the [design meta-patterns](<../Design Meta-Patterns.md>).

## Existing practice

`worker/machines/facts.rs` already reads host facts for the machine board, `board/waiting.rs` and `row.rs` already compute reported work standing, `landing/repair.rs` already emits replay-keyed main repair comments that `worker/resume.rs` restarts on, `tools/xtask/verify.rs` already records a passing clean tree under `.git/ac-verify/`, and `worker/seat.rs` plus `host/offers.rs` already share candidate ordering and free-slot capacity. `docs/Development.md` states that macOS verification stops at the Linux isolation check, which leaves macOS-hosted reports with `gate: not_run`.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Reuse existing facts, board, repair, verify stamp and seat order; add fresh host-load admission, gate-fail standing with one bounded retry per task+commit, tree+environment verify reuse, screen-result priority and a documented macOS verification scope, platform capability and commit-location placement | Smallest structural change; no new service, credential or transport; each decision is Lean and translated; gate honesty stays | Generated rules plus boundary fixtures whose restored old fault fails |
| Central load-aware dispatcher pushing tasks to peers over SSH | Stronger placement but duplicates pull protocol, adds keys and transport state | Existing peer tick and pull already work |
| Move all verification to CI and drop the local gate | Fewer local seconds but loses offline gate evidence and depends on network | `serial::gate_passed` and the landing review lane require a passing gate |

## Smaller alternative

Only adding load to the machine board or a `gate_fail` text line was dropped: neither changes a start decision nor clears a gate failure, so the counterexample still passes.

## Next unmet condition

`worker/next.rs` reads goals and the generated pulse in the same read transaction as `show`. `next` selects one unfinished task's latest numbered condition, routes `take`, `assess` (to the reviewer the pulse uses), `resume` or `work`, skips blocked candidates for later actionable ones, and otherwise names an uncovered condition, an open goal without work, a fresh state-build degradation or the closed-goal summary, in that order. `uncovered` names the first condition of a goal whose work is exhausted that no task covers and the viewer may open, with the goal thread, basis and fixed request key a `work` request needs. A cron wake that finds every ready and stopped task covered opens it with its own credential and reads the board again, so the new task wakes a member in the same wake ([Cron Wake](<Cron Wake.md>)); the seat loop, which is off and scheduled for deletion, is not extended. A task quoting a condition covers only it; a task in main's own words covers the revision it was planned against, and a goal revision reopens every task against the new revision (`revise_mission`), so added conditions become ready reassessment rather than new tasks: on the board of 2026-12-21 a text match alone would have reopened four closed goals, and this rule opens none of them, while a task the wake opened for one condition hides no other.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| `loadAdmits`, `loadFresh` | Lean | Defined in [Worker.lean](../../crates/ac-cli/src/journal/spec/Worker.lean) and translated to [worker/generated.rs](../../crates/ac-cli/src/workspace/worker/generated.rs); TLC cannot read OS load | Translation comparison, `machines/tests.rs` and peer/seat boundary tests |
| `gateRetryAllowed` | Lean | Worker.lean translated; bounds a stored retry counter while comment and worker execution are external | Unit fixture in `landing/repair.rs` plus supervisor scan |
| `verifyReuse` | Lean | [Contract.lean](../../crates/ac-cli/src/docs/spec/Contract.lean) translated to [xtask/generated.rs](../../tools/xtask/generated.rs); OS file and process execution is outside the model | `tools/xtask/reuse.rs` cases and a real reused `cargo xtask verify` run |
| `platformAdmits` | Lean | Worker.lean translated; requires Linux only for tasks naming Linux-only checks | seat policy tests and peer offer capability fixture |
| `taskPriority`, `priorityBefore` | Lean | Worker.lean translated; pure ordering over task metadata | `seat_policy_tests.rs` and seat/offers boundary checks |
| Board gate-fail standing, repair comment/counter transaction, verify marker I/O, macOS scope command list, worker commit sharing | Handwritten | Reads SQLite/files and runs OS commands in `board/row.rs`, `board_time.rs`, `landing/repair.rs`, `landing/supervisor.rs`, `landing/share.rs`, `worker/window.rs`, `tools/xtask/reuse.rs` | `report_gate_test.rs`, `landing/tests.rs`, `landing/repair_tests.rs`, `landing/supervisor_tests.rs`, `landing/share_tests.rs`, `verify.rs` cases, `machine_facts.rs`, seat/peer command tests |

## Recommendation

Adopt the smallest option. The load threshold, freshness window and visible-screen tokens are single rules and easy to revisit from samples. A macOS scoped pass records `GateStatus::Pass` with the excluded Linux-only suites named in the observation; the queue's existing Verify CI still runs the full gate on the integrated merge tree before merge.

## Acceptance

- Restoring ignore-load lets a fresh overloaded host reserve/start work and fails the placement fixtures; stale or unknown load stays allowed and never blocks a start.
- Removing gate-fail standing hides the reason; removing the retry cap or per-task+commit counter retries again the same commit or loses the single comment replay; fixtures fail.
- Removing fingerprint, mode or dirty-tree checks reuses evidence under a changed environment and fails the reuse cases.
- Raw substring priority or reversed ordering starts `build`/`require`/`guide` tasks first and fails the ordering test; ties keep task id order.
- Failed or unrun gates stay out of the queue; a macOS scoped pass enters it, and full Linux/CI verification remains required for publication.
- A report's commit must equal the tip of the task's handoff branch `worker/<actor>@<task>`, or of `worker/<actor>` while that branch does not exist (report is refused otherwise), and a queue head whose commit cannot be resolved releases the lane so the next report proceeds while the Board shows `Queue blocked · <reason>`.
- A commit pushed on a worker handoff ref is fetched by another machine's resumed worker or the queue; a manual copy is not required.
- A Linux-only task is not offered to a macOS peer, a task with a report commit unavailable on a host is skipped there, and CI checks non-Linux `tools/xtask` compilation.
- Each machine's latest peer request stores and shows its act, reason and task on Machines; `worker-pull.json` is optional so an idle peer session with a work grant can take ready work without a hand-written policy.
