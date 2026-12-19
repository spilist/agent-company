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
Here the [slot contract](<../../crates/ac-cli/src/slots/Slot Contract.md>) owns checkout selection and release.
Ceal runs a scheduled deeper check outside per-commit verification.
Its coverage floor workflow (`ceal/.github/workflows/coverage-floor.yml`, line 10) uses a daily cron (`17 3 * * *`) declared as a scheduled deeper check exempt from per-commit parity, with the schedule recorded in `.agents/quality-adapter.yaml`.
That separation is taken from it: the mutation run is a scheduled deeper check, not part of `cargo xtask verify`.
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
| The survivor registry and mutation runner | Handwritten | Mutation and Cargo require file and process access | Check the runner status on unregistered survivors and stale registry entries |
| Publication of a completed run and propagation of failures | Handwritten | The launcher handles atomic file replacement and process exit codes around the existing slot and workspace commands | [Service and board probes](<reviews/Mutation Publication.md>) and `many_survivors_keep_the_test_review_and_its_unknown_never_fails_the_run` |
| Whether the daily test review reads clear and whether its reviewed commit may advance | Lean | | `testReviewClear` and `testReviewAdvances` in the shared compare |
| Counting carried candidates, whose line presence and recorded disposition decide whether each still counts | Handwritten | The count reads the file at the checked revision and the registry; the Lean rule only receives the sum | `a_carried_candidate_outlives_the_review_that_moved_past_it_until_a_disposition_is_recorded` |
| Listing test candidates, selecting a repeated source path and recording an advance in the registry | Handwritten | Reading git objects and writing the registry need file and process access | `each_day_shows_changed_test_files_until_a_reasoned_review_moves_the_reviewed_commit` and the retro command test |

## Recommendation

The [timer](../../deploy/agent-company-mutation.timer) starts the [service](../../deploy/agent-company-mutation.service) daily on the controller host.
It and `cargo xtask mutation` share a nonblocking lock and [Rust launcher](../../crates/ac-cli/src/mutation/daily.rs).
Each run claims a disposable slot as `daily-mutation` at the local merged `main` revision for the service or committed `HEAD` for a manual check.
The launcher builds the Lean specs there with `cargo xtask formal`, runs that revision’s `ac mutation run` with Cargo and releases that claim even on failure.
The installed service and manual launcher both take the existing runtime file lock from Rust.
For the first switch, main stops the timer, lets any running service finish and holds the shared lock during the checkout and runtime upgrade.
With the new runtime installed, refresh any copied service file or retain the existing link, run `systemctl --user daemon-reload` and confirm the loaded `ExecStart` runs `ac mutation daily` with `--ac %h/.local/share/agent-company/runtime/current/ac` expanded to the installed path.
This lets [publication and slot release](<reviews/Mutation Publication.md#runtime-replacement>) follow runtime upgrades while the check runs.
Release the lock and restart the timer.
For rollback repeat the drain and restore the previous checkout, runtime and unit together before reloading.
An abrupt stop such as the four-hour timeout can leave a claim held.
Before the next run main holds the shared lock with `flock -n "$XDG_RUNTIME_DIR/agent-company-mutation.lock" sh` and confirms the unit, manual runs and their children have stopped.
In that shell main identifies the abandoned claim in `ac slot list`, runs `ac slot release TOKEN --discard` for that disposable claim only, then exits the shell to unlock.

The service retains `mutation-report.json` and `mutation-observe.json` under `~/.config/agent-company`.
A manual run saves both under the invoking checkout’s `.worker` and does not publish.
Each run writes a fresh request key and publishes the request file atomically in a temporary directory.
Only a completed request from this run can replace the saved request and reach the board.
An unregistered survivor is published and fails the unit even if applying the readings succeeds.
A failed apply or slot release also fails the unit.
Retry an uncertain apply with the saved request unchanged before the next run.
Use `ac mutation list` to inspect the probes after `cargo xtask formal`, or `ac mutation audit` to repeat the test attribution audit in a disposable clean slot.
Survivors must appear in `tools/mutation/registry.json` with a reason.

After merge main registers a dedicated session for mutation readings because each observe replaces the session’s previous set.
Set `AC_WORKSPACE_ENDPOINT` and `AC_SESSION_CREDENTIAL` (the absolute path to its credential file) in `~/.config/agent-company/mutation.env` and match the host’s slot settings.
The unit assumes the checkout at `~/codes/agent-company`, the installed workspace runtime, and working Cargo and Lean toolchains.
From the checkout, main runs `systemctl --user link "$PWD/deploy/agent-company-mutation.service" "$PWD/deploy/agent-company-mutation.timer"`, then `systemctl --user daemon-reload` and `systemctl --user enable --now agent-company-mutation.timer`.
Translated rules keep no dedicated tests: the shared compare per spec already names each rule, and daily mutants only prove the compare is intact.
Handwritten tests that only restate a translated output are deleted; the ones kept name their boundary in the registry.
Reconsider a Cargo-level mutation tool only if the operator set here misses a class of survivors for a full cycle.

Mutant survival does not say whether a newly added test is needed, so the same daily run also shows the tests that changed for a person to review.
The requirements quote input 1998, whose author is not recorded: "첫화면에 입력창이 없어야 통과 이런거 완전 강결합이고 네거티브한 테스트는 다 지우는 게 맞음".
`test_review.reviewed` in the registry is the last commit through which changed tests were reviewed.
`ac mutation review` lists every file outside `vendor/` changed since then that holds tests on either side, read conservatively: any path with a `test`, `tests` or `testing` component delimited by slashes, underscores, hyphens or dots or a `_cases.rs` name (specs, fixtures, helpers, case tables) and any Rust file with a `#[test]` marker or an assertion line, such as a self-test runner or a process double, with the test markers added and removed in its diff.
Lean theorems and TLA+ invariants are not listed; their proofs and model checks guard them in `cargo xtask verify`.
The compatible fields `tests_added` and `tests_removed` count lines starting after indentation with `#[test]`, `#[tokio::test` or `test(`.
A string can contain such a marker and an inline test can escape detection.
Zero candidates leaves actual test changes unverified.
The reading `mutation test review` is attention while any listed file is not reviewed, ok only when no changed candidate was detected since the reviewed commit, and unknown when that commit is missing, unreachable or not an ancestor of the checked revision, or when git cannot read a side that exists.
Its summary names the range, the head date and the last review in the history; the cause of an unknown is cut to one line so the observe is never refused for it.
It never changes whether the run fails, and the daily retro repeats it to main, saying so when it is missing or expired.

The same reading asks which responsibility could be removed from a repeatedly edited file.
The [review](../../crates/ac-cli/src/mutation/review.rs) scans at most 40 first-parent commits ending at the selected head independently of the review date.
It counts regular-file content modifications per path against each first parent, including reversions and bulk edits.
Additions, deletions, moves and type changes reset the path, and mode changes alone contribute nothing.
The largest count of at least two wins, breaking ties by ascending path.
The summary shows the latest matching commit and an escaped path that may be shortened.
`source_edits` retains the full path and commit IDs or a read failure cause.
Frequency alone establishes neither coupling nor a defect and never affects approval, survivor reporting or the reading level.

The sample covers Lean and TLA+ sources, Rust under `src/` and crate source directories, and TypeScript and Svelte under `web/src/`.
It excludes vendor, node_modules and generated or gen path tokens by convention.
Unmarked generated files and deliberate assembly edits can rank, while older edits, other languages, prior names and history beyond a shallow checkout remain unverified.
An unreadable log leaves frequency unknown.

Review the listed diffs: a negative assertion that follows a refused action, such as a permission refusal, a rejected write or protection from loss, is a real boundary and stays; one that only pins that something is absent is rewritten as the user's outcome or deleted, as is a test whose proof and counterexample another test already makes.
Commit the deletions and rewrites, then run `ac mutation review --advance REASON [--to COMMIT]`, which moves the reviewed commit to COMMIT (HEAD by default, so what merged after the reader looked can stay listed) only when the [rule](../../crates/ac-cli/src/docs/spec/Contract.lean) `testReviewAdvances` holds for an observed range and a stated reason, and appends the range, the file count and the reason to `test_review.history`, writing the registry with sorted keys.
The command exits nonzero only when the range cannot be observed; unreviewed files are the expected daily state.
If the reviewed commit stops being an ancestor of main, as after a rewritten history, the reading stays unknown until a reviewed change sets `test_review.reviewed` by hand to the commit through which the tests were actually reviewed, with the reason in its commit message.
Candidates that a review listed but did not settle stay in `test_review.carried`, so moving the reviewed commit never drops them.
An entry names a `path`, the `needle` line it pins (`count` times, default once), its `owner` and `source`.
At the checked revision an entry is `open` while the line is present, `kept` while a `kept` reason records that it is a real boundary, `settled` only when the line is gone and a `settled` reason says why, and `changed` when the line is gone, repeated differently or its file is missing without that reason.
`open` and `changed` entries and the `carried_unlocated` count, for quoted candidates that no longer match a line verbatim, are added to the unreviewed number the Lean rule receives, so a clean range with carried candidates still reads attention.
`ac mutation review --advance` leaves the list untouched; only a reviewed commit that writes `kept` or `settled` with its reason removes an entry from the count, and a malformed list reads unknown, never zero.
Past registry rows and history are never counted in the day's reading.
The commit that records the review cannot name itself, so its own test edits are listed the next day.
The first reviewed commit is `aec3c558`, the last registry audit, because no later test was reviewed.

## Acceptance

`cargo xtask verify` stays unchanged: no diff in the `verify` target or in `.github/workflows/verify.yml` triggers.
`cargo xtask mutation` runs once and publishes a report; daily result appears under `conditions` on the board after `ac workspace apply` of the generated observe request.
The registry names every surviving mutant with a reason, and every handwritten test that catches no mutant alone with its verdict; tests named for deletion are removed, and the affected suites pass without them.

## Measured acceptance

First full run (this change): 500 mutants attempted across 269 rules from 8 specs, 500 killed, 0 survived, 0 errors, exit 0, distributed journal 385, workspace/duty 28, issues 26, conversations 19, docs 16, slots 14, workspace/schedule 9, company 3.
Per-mutant rebuild+test costs seconds, so a full daily run completes well below the 24-hour budget, while the per-commit `cargo xtask verify` is untouched.
The audit measured solo kills for the four duplicated tests before deletion and all are 0; after deletion `audit-result.json` records the outcomes as 0 without repeating the retired probes, while the preserved registry records the pre-deletion measurement and comparisons.
The registry (`tools/mutation/registry.json`) names every handwritten test that catches no mutant alone with its verdict; tests named for deletion are deleted in this change (seat_act tests, schedule emitted-rules differential, landing tails, issues check coverage), and the affected domains pass without them.
