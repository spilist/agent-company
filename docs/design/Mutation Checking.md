---
profile: design
---

The number of test lines shrank by counting lines, which is a proxy.
The commander said the number is a proxy and asked whether a better method exists, and approved running a mutation test once a day.
Mutation replaces counting with a direct observation: break each translated rule once, run the check, and record whether anything noticed.
Survivors are rules that nothing guards.
Tests that catch no mutant alone are dead weight.
The daily run must not slow `cargo xtask verify`, and its result must reach the board.

## Existing practice

The legacy runtime at `~/.cache/ceal-orchestration` has no Lean or TLA+ source.
A `find` for `*.lean` and `*.tla` there returns nothing.
Its `bin/deploy-now.sh` lines 82–93 isolate a revision in a detached checkout.
Here the [slot contract](<../../crates/ac-sessions/src/slots/Slot Contract.md>) owns checkout selection and release.
Ceal runs a scheduled deeper check outside per-commit verification.
Its coverage floor workflow (`ceal/.github/workflows/coverage-floor.yml`, line 10) uses a daily cron (`17 3 * * *`) declared as a scheduled deeper check exempt from per-commit parity, with the schedule recorded in `.agents/quality-adapter.yaml`.
That separation is taken from it: the mutation run is a scheduled deeper check, not part of `cargo xtask verify`.
Ac does not adopt the hosted workflow: the whole check [ends in minutes here](#one-build-for-every-mutant), the board lives on the loopback workspace, and no credential of the workspace goes to GitHub.
The daily job runs on the host that runs the controller, inside a disposable claimed work slot pinned to the merged revision, and posts `observe` readings itself.

In this repository, reviewers already ran ad-hoc mutants in scratch copies and recorded survivors as findings.
Those runs are the first evidence this design codifies; the table below cites them by file and line.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| A scheduled host job that mutates each translated rule body once, runs the owning compare, records survivors against a registry, and posts `observe` readings | One command per rule with named survivors, board subjects under `conditions`, zero cost on per-commit verification, registry rows are the reason survivors remain | `crates/ac-cli/src/testing/lean.rs` compares every translated rule over enumerated samples by rule name; running one domain compare after one mutation takes seconds (measured in this task: `docs` compare under 3 seconds compile+test, `workspace` compare 4.3 seconds pre-built) |
| Mutate on every pull request | Immediate feedback per change | It taxes every change's verification time, exactly the quantity condition 4 protects; the commander named once a day as the cadence |
| Aeneas, Rust to Lean | Proves properties of running Rust with no translator to trust | Rejected in [Proofs Replace Tests](<Proofs Replace Tests.md>): it goes from code to model, the direction the commander rejected, and the theorems would be restated over monadic output |
| Keep counting lines | Cheap | A proxy, as the commander said; it never says which rule is unguarded or which test is redundant |

## Smaller alternative

Considered: the single one-off audit that this task performs anyway, recorded in the registry with no daily job.
Dropped because the judge is a daily result seen on the board; a one-off audit cannot see tomorrow's regressions.
The daily job is the smallest form of that audit that can run every day.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| The survivor registry and mutation runner | Handwritten | Mutation and Cargo require file and process access | Check the runner status on unregistered survivors and stale registry entries |
| Publication of a completed run and propagation of failures | Handwritten | The launcher handles atomic file replacement and process exit codes around the existing slot and workspace commands | `published_report_and_fresh_request_preserve_failure_and_registry_state` |

## One build for every mutant

Until 2026-12-23 each mutant changed one line, rebuilt the library test and ran one test, one after another.
The [switch](../../crates/ac-docs/src/mutation/switch.rs) now writes every mutant into the slot's generated files, builds once and starts one test process per mutant. `AC_MUTANT` chooses the mutant when the process starts.

Measured on the same 36-core machine with other work running:

| Way | Mutants | Wall | CPU |
|---|---|---|---|
| One build per mutant, 2026-12-22 run | 1,036 | 3 h 14 min | 4.5 h |
| One build per mutant, 2026-12-23 run | 1,075 | 5 h 41 min | 8.8 h |
| Two workers with their own targets | 8 | 17 s each | 43 s each |
| One build, prototype, 8 jobs | 1,074 | 46 s build and 745 s of tests | 1.6 h |
| One build, this command, 8 jobs, load 44 to 90 | 1,073 | 17 min 25 s in all | 2.0 h |
| One build, this command, 8 jobs, load 28 to 45 | 1,075 | 13 min 28 s in all | 1.6 h |

The last run gave every one of the 1,075 mutants the same result as the 2026-12-23 run: 1,074 killed and one that does not compile.
More workers divide the wall time only, and each needs its own tree and 1.6 GB of build output.
A remote run or reuse of earlier kills would add a result to fetch or a record to trust, and a run of minutes needs neither.
Most of the remaining time is each process reading the 40 MB of journal samples. Mutants do not share a process, so one cannot leave state for the next.

- A process that never reached its mutant is `error:inactive`, not a survivor or a kill.
- Each test must first pass without a mutant.
- Before the build, the switched files without their `#[cfg(test)]` items must equal the original files without theirs, so no mutant is in a release build. The originals are restored when the run ends.
- When the build fails, the compiler names the place, and the run finds the mutant there, records the compiler's reason and builds again without it. If no error lies inside a mutant, the whole run fails with the compiler output.
- A mutant that does not compile fails the run unless `invalid` in the registry names it with a reason. A listed one that compiles again is a stale row and also fails the run.
- The run fails when fewer mutants were judged than generated.

## Recommendation

The [timer](../../deploy/agent-company-mutation.timer) starts the [service](../../deploy/agent-company-mutation.service) daily on the controller host.
It and `cargo xtask mutation` share a nonblocking lock and [Rust launcher](../../crates/ac-docs/src/mutation/daily.rs).
Each run claims a disposable slot as `daily-mutation` at the local merged `main` revision for the service or committed `HEAD` for a manual check.
The launcher builds the Lean specs there with `cargo xtask formal`, runs that revision’s `ac mutation run` with Cargo and releases that claim even on failure.
The installed service and manual launcher both take the existing runtime file lock from Rust.
For the first switch, main stops the timer, lets any running service finish and holds the shared lock during the checkout and runtime upgrade.
With the new runtime installed, refresh any copied service file or retain the existing link, run `systemctl --user daemon-reload` and confirm the loaded `ExecStart` runs `ac mutation daily` with `--ac %h/.local/share/agent-company/runtime/current/ac` expanded to the installed path.
This lets publication and slot release follow runtime upgrades while the check runs.
Release the lock and restart the timer.
For rollback repeat the drain and restore the previous checkout, runtime and unit together before reloading.
An abrupt stop such as the one-hour timeout can leave a claim held.
Before the next run main holds the shared lock with `flock -n "$XDG_RUNTIME_DIR/agent-company-mutation.lock" sh` and confirms the unit, manual runs and their children have stopped.
In that shell main identifies the abandoned claim in `ac slot list`, runs `ac slot release TOKEN --discard` for that disposable claim only, then exits the shell to unlock.

The service retains `mutation-report.json` and `mutation-observe.json` under `~/.config/agent-company`.
A manual run saves both under the invoking checkout’s `.worker` and does not publish.
Each run writes a fresh request key and publishes the request file atomically in a temporary directory.
Only a completed request from this run can replace the saved request and reach the board.
An unregistered survivor is published and fails the unit even if applying the readings succeeds.
A failed apply or slot release also fails the unit. The last line names each cause.
A release whose cleanup is incomplete still succeeds and says so on its own line.
Retry an uncertain apply with the saved request unchanged before the next run.
Use `ac mutation list` to inspect the probes after `cargo xtask formal`.
Survivors must appear in `tools/mutation/registry.json` with a reason.

After merge main registers a dedicated session for mutation readings because each observe replaces the session’s previous set.
Set `AC_WORKSPACE_ENDPOINT` and `AC_SESSION_CREDENTIAL` (the absolute path to its credential file) in `~/.config/agent-company/mutation.env` and match the host’s slot settings.
The unit assumes the checkout at `~/codes/agent-company`, the installed workspace runtime, and working Cargo and Lean toolchains.
From the checkout, main runs `systemctl --user link "$PWD/deploy/agent-company-mutation.service" "$PWD/deploy/agent-company-mutation.timer"`, then `systemctl --user daemon-reload` and `systemctl --user enable --now agent-company-mutation.timer`.
Translated rules keep no dedicated tests: the shared compare per spec already names each rule, and daily mutants only prove the compare is intact.
Handwritten tests that only restate a translated output are deleted.
Reconsider a Cargo-level mutation tool only if the operator set here misses a class of survivors for a full cycle.

## Acceptance

`cargo xtask verify` stays unchanged: no diff in the `verify` target or in `.github/workflows/verify.yml` triggers.
`cargo xtask mutation` runs once and publishes a report; daily result appears under `conditions` on the board after `ac workspace apply` of the generated observe request.
The registry names every surviving mutant with a reason.

## Measured acceptance

First full run (this change): 500 mutants attempted across 269 rules from 8 specs, 500 killed, 0 survived, 0 errors, exit 0, distributed journal 385, workspace/duty 28, issues 26, conversations 19, docs 16, slots 14, workspace/schedule 9, company 3.
Per-mutant rebuild+test costs seconds, so a full daily run completes well below the 24-hour budget, while the per-commit `cargo xtask verify` is untouched.
The audit measured solo kills for the four duplicated tests before deletion and all are 0.
The tests that caught no mutant alone are deleted in this change (seat_act tests, schedule emitted-rules differential, landing tails, issues check coverage), and the affected domains pass without them.
