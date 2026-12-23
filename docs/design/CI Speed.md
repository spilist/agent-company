---
profile: design
---

A single CI job runs all of verification in one wall clock, while ceal already splits scope classification, parallel shards and one stable aggregate.

## Existing practice

Ceal classifies a pull request by its changed paths before heavy work, runs unit shards in parallel matrices, aggregates them under one `unit` check, refuses branch dispatches a pull request already covers, and skips draft work. Agent Company runs one `verify` job for pull requests, merge queue and main pushes alike.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Split jobs with one aggregate, scope classification and duplicate skip | Retains every check and the `verify` check name; each job pays its own setup; docs-only pull requests run one job. | Hosted run 48588404226: one job, 6m38s wall; cache restore 46s, bootstrap 46s, verify 4m50s. |
| Keep the serial job | No setup duplication. | Same run: TLC 57s, Rust tests 104s and web 93s run back to back. |
| Bigger runners | Shorter wall clock, but each extra vCPU costs hosted minutes. | Not measured; left for the commander. |

## Hosted measurement

The hosted run 48588404226 (commit 2ad1b05, pull request, one job) measured these phases inside the verify step: doctor under a second, Lean proofs 12s, hook build under a second, generated freshness inside the same window, TLC models and broken variants 57s, format and clippy 6s, Rust tests 104s, Python observers under a second, documentation 1s, structural checks 1s, web builds 5s, web lint and check 3s, Playwright 86s. Cache restore took 46s and bootstrap 46s. The whole job was 6m38s.

Locally, the same commit measured 309s for a cold serial `make verify` (36-core host, mostly single-thread phases). Running the four job groups at once measured 116s for the slowest group (formal plus Rust plus docs) and 46s for web, and a warm serial run measured 147s. The local host hides part of the serial cost, so the hosted table stays the reference for the before-and-after judgment.

The hosted run 48600751959 (commit f1b8b20, pull request, six jobs, PR https://github.com/spilist/agent-company/pull/146) is the after measurement (the before commit 2ad1b05 and the after commit f1b8b20 differ by the CI change itself and a merge of main that adds an 8-line skill; the verified code subject is otherwise the same):

| Measure | Before 48588404226 (2ad1b05) | After 48600751959 (f1b8b20) |
|---|---|---|
| Wall clock of jobs | 398s (6m38s) | 225s (3m45s): plan 10s, then formal 131s, docs 102s, rust 197s, web 208s in parallel, verify 2s |
| Runner minutes (sum of job durations) | 398s | 650s (6 jobs; each job restores the tool cache and installs its toolchain) |

Wall clock fell by 43% while runner minutes rose by 63% because four jobs each pay setup (cache restore, Lean toolchain, Node). A bigger runner would cut wall clock further, but costs hosted minutes and is left for the commander: the split was measured only.

The first two hosted runs of the split (48597215796, 48597496355) failed and fixed three breaks before the green run: the `elan` case pattern quoting, Rust tests needing `make formal` first (the Lean comparison tests fail without specs), and `make structural` needing the Lean toolchain for `doctor`.

## Merged trees are verified, not just heads

Main commit efaaf3f (merges #149, #150, #156 in a row) was green while `crates/ac-cli/src/workspace/board/generated.rs` and `crates/ac-cli/src/workspace/wiki/generated.rs` disagreed with their specs. Each pull-request run verified the merge it saw against the main of its day, and the push run then skipped on any green run with the same PR head (`pull_request_already_verified`), so the tree actually merged to main was never verified and a red main never showed.

Ceal avoids the hole by verifying the merge itself and running nothing on merge: its scope action resolves the checked-out merge pair and verification subject (ceal `.github/actions/ci-scope/action.yml:23-45`, status description must match the verified tree), and its CI has no push-to-main trigger at all (ceal `.github/workflows/ci.yml:4-6`, merging to main runs nothing). The legacy orchestration landed only when the merge tree equaled the verified candidate tree (legacy `seats/wake-key.mjs:101,110`, `git merge-tree --write-tree` compared with `main^{tree}`). Agent Company cannot drop the push trigger the same way, because merges arrive through GitHub without a landing gate, so it compares trees instead.

The [Rust plan](../../tools/xtask/ci.rs) finds the merged pull request and the latest Verify run for its head after excluding runs assigned to other pull requests.
A successful aggregate records the tree hash in the step name after checking the required jobs.
A second step binds the PR number, base and merge for landing and checks the plan tree against the checkout.
The same successful aggregate must identify the merged pull request and match the push's starting commit and resulting tree.
A [missing run association](<reviews/Build Commands.md#matching-the-merged-pull-request>) can occur after merge, so the plan still considers that run and requires both steps before skipping.
A missing proof, including a run from before this change, runs full CI.
The [scope cases](../../tools/xtask/ci_tests.rs) cover the consecutive-merge replay, missing proof, a later failure, Lean cache seeding and a skipped required job.
The [receipt check](<reviews/CI Receipt.md>) binds each successful job to the observed run, attempt and head before reusing its steps.
The workflow needs only read access for that comparison.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
| --- | --- | --- | --- |
| Scope, duplicate push, Lean seed, required job results, cache retention | [Lean](../../crates/ac-cli/src/docs/spec/Contract.lean) | The docs translator emits [checked Rust](../../tools/xtask/generated.rs) for use before setting up Lean | Translation comparison |
| Direct Cargo dispatch and installation shell permission | [Lean](../../crates/ac-cli/src/docs/spec/Contract.lean) | The [scanner](../../crates/ac-cli/src/docs/sources.rs) observes YAML fields, file modes, paths and executable bytes | Source inventory fixtures and translation comparison |
| Paths, Git ancestry, job evidence, observed run identity and cache metadata | Handwritten | Git and hosted API observations and diagnostics | Scope and [landing fixtures](../../crates/ac-cli/src/workspace/landing/manual_tests.rs), hosted workflow |
| Documentation executable and scan batches | Handwritten | Cargo reports the path and available host parallelism bounds independent file scans | [Serial equivalence and history tests](../../crates/ac-cli/src/docs/public/tests.rs), focused timings |
| Dashboard index size | [Lean](../../crates/ac-cli/src/docs/spec/Contract.lean) | The existing compressed bundle limit is checked against bytes measured by [Rust](../../tools/xtask/overlord.rs) | Translation comparison, missing bundle and limit cases |
| Rust parts | Handwritten | The [part count](../../tools/xtask/rust_parts.rs) must match the workflow matrix, and the [helper](../../tools/test-output.rs) reads test names from the built binary | Plan case, launcher tests and hosted Rust logs |
| Dashboard build and native observer test dispatch | Handwritten | npm, Cargo and local namespace setup within the first Rust part | `cargo xtask worker-observers` and hosted Rust log |
| Target execution, hook dispatch, tool downloads, sharing, isolation and TLC scheduling | Handwritten | Operating system process, filesystem and archive behavior | Local gate and temporary repository tests |
| Pending marker, staging and installation | Handwritten | The shell must record a pending upgrade even if the Rust tool cannot compile | [Disposable upgrade tests](../../crates/ac-cli/src/workspace/command_test/upgrade_build.rs) |

## Rust parts

Eleven successful pull-request runs on 2026-12-21 and 2026-12-22 took 593 to 959 seconds in the Rust job, with a median of 699, against a median of 390 for web and at most 203 for the other suites.
The workspace command binary alone ran for 333 to 635 of those seconds, growing from 522 to 593 tests over the period. Building the tests took 90 to 145 seconds and the remaining test binaries 45 to 87.

| Finding | Evidence | Change |
|---|---|---|
| One runner ran all tests | The workspace command binary was 56 to 66 percent of the job | Three parts on separate runners |
| The workspace archive gave no build output | Its 1.77 GB took 24 to 58 seconds to restore, yet each run compiled the same 399 crates. It was saved before the build and its key had not matched since a dependency change | Removed. Lean installs in 11 seconds in the Formal job, which never used the archive |

Replaying the test times in those logs through eight workers per part gives a slowest part of 136 to 227 seconds for the workspace command binary, with a median of 169. That includes running the six origin and retry cases of the [installation tests](../../crates/ac-cli/src/workspace/command_test/performance.rs) as separate tests; as two tests holding three cases each, the median was 191 and the slowest 289.
Adding each run's build time, its other test binaries and about a minute of setup predicts a Rust job of 328 to 492 seconds, with a median of 376 against 699, for about 370 more runner seconds. No hosted run has measured this yet, and web would then usually finish last.
A fourth part would lower the median by 2 seconds, because single queue tests take 160 seconds.
Dealing tests out in turn separates slow neighbours, such as the three screen capture failures of the serial queue. It needs no list of test times to maintain.
Building once and sharing the result would make every part wait for that build and its upload, while a repeated build runs in parallel with the others.
The [landing queue](../../crates/ac-cli/src/workspace/landing/github.rs) compares the parts as one `rust` job when it asks whether a failure is already on main, because added tests move a test between parts.
Nothing restores the stored workspace archive now; GitHub evicts it once it goes unused.

## Recommendation

Classify the change in a plan job; run formal proofs with model checks, Rust with native observers, documentation, and web in parallel jobs; aggregate them under the same `verify` check name; run only the documentation job for docs-only pull requests; skip draft pull requests; never cancel main runs; skip a main push only when its merged tree equals the tree its green pull-request run verified and run full CI otherwise; cache Playwright browsers by the package lock, installing only system libraries on a hit.

The first hosted Rust part runs its AC tests alongside the dashboard build, daemon tests and daemon build in the separate Overlord workspace. Both must succeed before the seat tests launch that daemon. Local verification keeps the daemon work after the browser and Rust suites to avoid a third concurrent build.

On full runs the documentation job checks Rust formatting and Clippy after its structural checks. Both jobs already build the CLI and xtask, so the move lets tests start earlier without another build of either binary.

## Acceptance

A full `cargo xtask verify` succeeds locally; each job group's commands pass in an isolated run; a docs-only diff classifies as docs-only and a code diff as full in the runner's scope cases; an intentionally failing test fails its job group (verified locally: an injected failure in the docs test module produced one failed test and the test run exited non-zero; reverting restored green); the hosted before-and-after table above, from the old and new workflows (verification subject differing only by the CI change and a main merge).

## Smaller alternative

Timing steps alone. Dropped because observation would not reduce the serial wall clock the commander asked to cut.
