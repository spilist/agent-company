The [source inventory](../../Development.md#implementation-language) must reject a new literal shell command even when a Rust build helper launches the process.

## Observation and cause

At `90e13db0`, a probe of `rust_calls` counted a direct shell constructor once and a Git command zero times.
It counted zero for each shell call through `command`, `suite` and `run`.
These were synthetic inputs from review.
No live shell execution was required.

The [runner](../../../tools/xtask/main.rs) passes the program name to a common constructor.
The call site names the shell while the constructor receives a variable.
At that revision, `crates/ac-cli/src/docs/sources.rs:72–87` skipped inputs without a literal constructor or command flag, then checked only a literal constructor and an adjacent argument pair.
Even adding the flag in a separate argument call left the count at zero.
The inventory rule compares the counts it receives and cannot reject an invocation the scanner missed.

## Detection and repair

| Surface | Missed case | Smallest check |
| --- | --- | --- |
| [Rust scanner](../../../crates/ac-cli/src/docs/sources.rs), lines 72–89 | Helpers separate program selection from construction | Count literal shell names at the three helper boundaries before the fast return |
| [Process fixture](../../../crates/ac-cli/src/docs/command_test.rs), lines 294–322 | Only a direct constructor exercised the gate | Require three findings on the temporary runner file and success after replacing them with Git |

The process fixture exercises the final command and checks the reported path, count and exit status.
The [CI rule table](<../CI Speed.md#rule-placement>) assigns workflow and installer recognition to the same boundary.
Direct Rust constructors retain their checks, and the workflow parser checks direct Cargo invocations and shell overrides separately.
A computed program name still needs human review.
The review finding concerned recognition of literal shell names, so the focused process test and integrated gate cover the repair.

## Matching the merged pull request

[Review of 31ad6e28](https://github.com/spilist/agent-company/pull/272#issuecomment-7643897059) raised a possible false skip.
Given a failed Verify for the merged pull request and a newer green run for another pull request on the same head and tree, a main push must still run.
The [scope fixture](../../../tools/xtask/ci_tests.rs) reproduced the skip with `cargo xtask ci-test` in a temporary repository with a private home and a search path limited to Cargo and system binaries.
The negative assertion on the final planner output failed with exit 101.

The [planner](../../../tools/xtask/ci.rs) found the merged pull request, then discarded its number.
At that revision lines 46–55 selected the newest run by head alone and lines 58–72 accepted its generic tree step.
Two pull requests can compare the same head against different bases and select different jobs.
The workflow already wrote the number, base and trial merge in a second step.
The manual landing check consumed that step, but the duplicate push check never did.
The old fixture varied the tree and run result while keeping only one pull request.

The repaired planner excludes runs attributed to other pull requests and checks both successful steps in the same aggregate.
[Run 48926818012](https://github.com/spilist/agent-company/actions/runs/48926818012) had an empty pull request list after merge and retained the step naming the pull request.
An unassigned newer run therefore needs the same proof, and a pending or failed one forces full CI.
The fixture now passes for the false skip, pending run, missing association, wrong stamp, changed base and matching controls.
Manual landing still checks the current pair before merging.
Job selection still uses the translated rule, and cache seeding only follows a proved skip.
The fixture covers the planner with recorded response shapes.
Only a future main push can demonstrate the hosted skip after this change.

## Waiting for the merge run

With a confirmed merge and an older green push, the previous `ac worker merged` reported `needs success, observed "completed" "success"`.
The [fixture](../../../tools/landing-fixture.rs) supplied the merge parents and the previous push to the CLI in a slot with a temporary HOME and PATH limited to the fixture and system binaries.
At `22ebf3d5`, [manual verification](../../../crates/ac-cli/src/workspace/landing/manual.rs) lines 141–166 fetched the latest main push, combined identity and completion into one input to the success rule, then printed just the status and conclusion on rejection.
The refusal was correct.
Its diagnostic omitted which commit had passed.
The red-main test started with a matching failure, missing the earlier interval.

[The test](../../../crates/ac-cli/src/workspace/landing/manual_tests.rs) now starts with a stale success, no run and an unfinished matching run before testing failure and recovery.
An unrelated success must identify both commits and retain the hold without setting the red marker.
The repaired CLI showed the expected and observed commits separately, an empty result as missing and a queued run with its own status.
The same formatter covers pre-merge observations.
PR association and aggregate failures have separate diagnostics and the [planner](../../../tools/xtask/ci.rs) falls back to full verification.
The fixture establishes the message and hold behavior locally, independently of when GitHub schedules the push.

## Focused verification time

The earlier 1.95 second measurement at `2fd04df8` predates the public history and worktree scan added by `1d075599`.
On the integrated checkout, timing the [source inventory](../../../crates/ac-cli/src/docs/sources.rs) and the two [public scans](../../../crates/ac-cli/src/docs/public/mod.rs) separately gave 0.51, 3.93 and 3.20 seconds respectively.
Other documentation checks through five Cargo launches and awiki took 1.34 seconds and starting a warm runner took 0.09 seconds.
This accounts for a substantial additional cost even on an unchanged tree.
The earlier 15.84 second run has no phase trace, so its exact split is unknown.

Alternating direct Cargo with the nested command revealed a separate conditional cost.
Cargo verbose output identified changes to `CARGO_MANIFEST_DIR` and then `CARGO_PKG_NAME` as reasons to rebuild ring and its dependents.
The rebuild took 10.55 seconds on one transition.
A repeated invocation alone missed the problem.
The [runner](../../../tools/xtask/main.rs) strips its own package metadata from child commands and asks Cargo once for the freshly built CLI path.
A subsequent direct Cargo build finished in 0.11 seconds without rebuilding ring.

Each file has independent matches for a given settings snapshot.
The [scanner](../../../crates/ac-cli/src/docs/public/scan.rs) distributes these reads of file contents across at most sixteen threads, retaining input order, per-file line numbers and configured labels.
The worktree scan flushes batches at 2,048 files or eight MiB of input.
Both history and worktree still run, including the per-parent inventory checks and cleaned-up commits.
Pre-push shares the history implementation and keeps its existing scope.
Instrumented history and worktree scans took 0.88 and 0.34 seconds.
Two warm runs of `cargo xtask docs-verify` with one build took 2.43 and 2.53 seconds.
A missing base revision, an extra executable copy of the installer under another name and a workflow shell command each failed the source check.

## First switch and isolation review

Two independent reviewers of `c4c0a154` found a remaining shell in the local test path and a recovery step that depended on a live controller.
The negative script probe covered a new file but missed the existing inventory entry for the [launcher](../../../tools/isolated.rs).
Lines 129–132 used a shell to reserve the trace pipe and redirect test output.
The tracer now writes to its own standard output pipe.
Inside the namespace the [Rust helper](../../../tools/test-output.rs) redirects test output to standard error and replaces itself with the requested program.
The [isolation tests](../../../tools/isolated/tests.rs) also use Rust for their probes.
The five tests passed including stream separation, refusal of ignored child errors and termination of leftover descendants.
Both launcher inventory entries were removed.

An initial rehearsal supplied the settings variables in advance.
In a fresh shell the first live board call stopped the sequence with `Workspace service unavailable`.
[Recovery](../../Landing.md#recover-the-first-switch) now loads the variables independently.
The rehearsed commands restored the previous release, settings and PATH binary after a simulated readiness failure and retained a newer journal write and pending marker.
A compiler failure left the previous files in place.
These checks used disposable files, simulated service control and a stand-in for the restored board.
Live installation and confirmation remain with the operator.

## Dashboard dependency

The native observer baseline printed an explicit shell command for the gzip limit in the [vendored build script](../../../vendor/overlord/package.json).
The source inventory counts that package as legacy code.
A passing inventory therefore could not establish which of its scripts the new ac build actually invoked.
The [dashboard runner](../../../tools/xtask/overlord.rs) now installs locked dependencies with scripts disabled and starts the Svelte checker, TypeScript compiler, Vite and gzip directly.
It checks the gzip exit status and applies the [translated limit](../../../crates/ac-cli/src/docs/spec/Contract.lean).
The local dashboard build measured 36,897 compressed bytes.
The CI cases cover a missing index, a small bundle and both sides of the 102,400 byte boundary.
The independent vendored commands remain in the legacy inventory.
