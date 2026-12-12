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
