---
profile: design
---

The number of test lines shrank by counting lines, which is a proxy.
The commander said the number is a proxy and asked whether a better method exists, and approved running a mutation test once a day.
Mutation replaces counting with a direct observation: break each translated rule once, run the check, and record whether anything noticed.
Survivors are rules that nothing guards.
Tests that catch no mutant alone are dead weight.
The daily run must not slow `make verify`, and its result must reach the board.

## Existing practice

The legacy runtime at `~/.cache/ceal-orchestration` has no Lean or TLA+ source.
A `find` for `*.lean` and `*.tla` there returns nothing.
It therefore has no model to mutate, and no mutation mechanism is taken from it.
Ceal runs a scheduled deeper check outside per-commit verification.
Its [coverage floor workflow](../../../.github/workflows/coverage-floor.yml) uses a daily cron (`17 3 * * *`) declared as a scheduled deeper check exempt from per-commit parity, with the schedule recorded in `.agents/quality-adapter.yaml`.
That separation is taken from it: the mutation run is a scheduled deeper check, not part of `make verify`.
Ac does not adopt the workflow shape, because the board lives on the loopback workspace and a hosted run cannot post its readings there.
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
| The survivor registry, the scheduled mutation job, and its `observe` readings | Handwritten | Mutant enumeration, file writes, and process execution are outside the model | The job itself: it refuses a stale report, any unregistered survivor, and a registry row whose mutant no longer survives; `make mutation` exits nonzero for each |

This design introduces or changes no decision, transition, or selection.

## Recommendation

Run `make mutation` once a day with a systemd timer on the controller host.
The job runs under `flock` with one daily instance, restores every mutated file, and publishes a bounded report with a hash and an enumerated count.
The daily command ends by applying its observe request through the same authorized session, so the board shows the result.
The systemd service does this inside one flocked shell: it runs the reporter, applies the observe JSON with the unit's endpoint and credential, and exits with the apply or runner status.
No new slot claim is taken: the run is its own one-shot unit, unlike a work claim.
Survivors must appear in `tools/mutation/registry.json` with a reason; an unregistered survivor fails the job.
Main installs the units, not this change; worker here ships script, registry, docs, units, and the timer only.
Installation is `systemctl --user link` of `deploy/agent-company-mutation.service` and `deploy/agent-company-mutation.timer` from the worktree, plus a registered session with the `session` capability whose credential is given in the environment file, plus `systemctl --user enable --now agent-company-mutation.timer`.
The unit runs with `WorkingDirectory=%h/code/agent-company`; place the checkout there. Timeout is 4 hours; the runner and apply share one flock.
Because registration and grants need the commander, the timer is registered by main after merge.
Translated rules keep no dedicated tests: the shared compare per spec already names each rule, and daily mutants only prove the compare is intact.
Handwritten tests that only restate a translated output are deleted; the ones kept name their boundary in the registry.
Reconsider a Cargo-level mutation tool only if the operator set here misses a class of survivors for a full cycle.

## Acceptance

`make verify` stays unchanged: no diff in the `verify` target or in `.github/workflows/verify.yml` triggers.
`make mutation` runs once and publishes a report; daily result appears under `conditions` on the board after `ac workspace apply` of the generated observe request.
The registry names every surviving mutant with a reason, and every handwritten test that catches no mutant alone with its verdict; tests named for deletion are removed, and the affected suites pass without them.

## Measured acceptance

First full run (this change): 500 mutants attempted across 269 rules from 8 specs, 500 killed, 0 survived, 0 errors, exit 0, distributed journal 385, workspace/duty 28, issues 26, conversations 19, docs 16, slots 14, workspace/schedule 9, company 3.
Per-mutant rebuild+test costs seconds, so a full daily run completes well below the 24-hour budget, while the per-commit `make verify` is untouched.
The audit measured solo kills for the four duplicated tests before deletion and all are 0; after deletion `audit-result.json` records the outcomes as 0 without repeating the retired probes, while the preserved registry records the pre-deletion measurement and comparisons.
The registry (`tools/mutation/registry.json`) names every handwritten test that catches no mutant alone with its verdict; tests named for deletion are deleted in this change (seat_act tests, schedule emitted-rules differential, landing tails, issues check coverage), and the affected domains pass without them.
