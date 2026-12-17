The [push plan](../../../tools/xtask/ci.rs) reuses a green pull request's verification for the same merged tree.
Even on a match, the plan and aggregate run on separate fresh runners.

## Matching the evidence

The plan for a push found the latest run for the pull request, then read the job named `verify` and looked for two successful steps.
The code checked their tree, base and pull request number.
It assumed the response held the complete job list for that run.
The Lean reuse rule receives those observations as booleans, so it cannot detect a missing page or a step copied from another job.

Using the job response for pull request 831 on its merged checkout, a local GitHub stand-in returned just the aggregate with the original total count.
The old `ci-plan` printed `skip=true`.
It also skipped with only the job head, run ID or attempt changed.
Changing the tree stamp alone made it run the suites.
The tests had exercised that last fault, while their successful job fixture lacked all four identity fields.

The original push plan for Lean cache seeding already required a complete list and one successful matching job.
Both readers now require one completed, successful job for the observed run, attempt and head.
Repeating each of the four faults gave `run=true`, while the original response still gave `skip=true`.
The [landing check](../../../crates/ac-cli/src/workspace/landing/verify.rs) separately checks the tested pair before merging.
A timing file grants no reuse.

## Choosing the latest run

A complete job list can still describe an older success.
At `963682e0`, a local stand-in returned one green run with a total count of two.
It then returned both runs but omitted the ID of the newer failure.
Both times `ci-plan` wrote `skip=true` to the workflow output.
The [planner](../../../tools/xtask/ci.rs) ignored the run count and ranked a missing ID below every valid ID.
The [scope cases](../../../tools/xtask/ci_tests.rs) supplied only complete rows and no count.

Run and job lists now share one count check.
If either list exceeds one page of 100, the push runs the suites.
Each run must identify the requested workflow, event and head and have a distinct positive ID.
Only an explicit association with other pull requests allows the planner to look past a newer run.
The [two successful steps](<Build Commands.md#matching-the-merged-pull-request>) still identify a merged pull request whose link disappeared.

With a temporary home and the stand-in and system tools on the search path, both faults now gave `run=true` in the JSON and workflow output.
Matching second attempts still gave `skip=true`.
The replay tests inconsistent inputs locally and makes no claim about their frequency on GitHub.

## Completed steps

At `0191ecea`, changing just the status of either receipt step to `in_progress` while keeping its successful conclusion still produced `skip=true`.
The run and job checks covered both fields, but `unique_step` in `ci.rs:97–106` read only the conclusion.
The successful fixtures in `ci_tests.rs:66–83` omitted step status entirely.
Adding the contradictory step to the seed cases exposed the same gap in the reader shared by all three markers.

Each marker must be unique, completed and successful.
In the same local replay, an unfinished or absent status on either receipt step produced `run=true` in both outputs, and on the seed step it produced `seed=false`.
Completed successes retained reuse and seeding.

## Before merge

The [landing reader](../../../crates/ac-cli/src/workspace/landing/verify.rs) checked the run and head but used job identity mainly for timing.
It filtered out unsuccessful steps before testing uniqueness.
The manual fixture even treated a docs job from a future attempt as a reason to omit timings and proceed.
The CI planner checked the same fields separately.

In an isolated manual submission with a fake GitHub executable, ten malformed replies reached the simulated merge and left a reservation.
These included an active or missing step status, a different job run or attempt, and a failed second marker beside a successful one.
Truncating the list and changing the head already stopped submission.
The [shared reader](../../../crates/ac-cli/src/workspace/landing/verify_job.rs) now checks the complete job list, job identity and both markers.
All twelve malformed replies stopped before reservation and send.
An ordinary success and a retry retaining earlier docs both reached the simulated merge.
These were constructed responses. No invalid live merge was observed.

The [retry rule](../../../crates/ac-cli/src/journal/spec/Landing/Review.lean) allows a docs attempt between one and the current attempt, inclusive.
GitHub [retains outputs of jobs omitted from a retry](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/re-run-workflows-and-jobs).
The [manual cases](../../../crates/ac-cli/src/workspace/landing/manual_tests.rs) separate a missing timestamp from a conflicting attempt.
The current aggregate still needs the exact attempt.
Push recovery still checks the original attempt and any later rerun, and Lean seeding still reads attempt one.
The planner selects from a run history. Landing asks for one latest run. Only job lists share the completeness check across both readers.

The old missing-docs case failed on an incomplete aggregate even when a deliberately modified reader made docs optional.
The manual cases now keep each valid job in turn and check that the missing job stops submission before reservation.

## Reading the tree markers

Sharing the step check still left each caller to interpret the object IDs.
At `90bf84fa`, [landing](../../../crates/ac-cli/src/workspace/landing/verify.rs) accepted either hash length and an all-zero value.
The [planner](../../../tools/xtask/ci.rs) rejected both a null ID and a 64-digit ID on a 40-digit head, but accepted an uppercase merge ID that landing rejected.
The [shared reader](../../../crates/ac-cli/src/workspace/landing/verify_job.rs) now extracts the tested base, merge and tree as nonzero lowercase hexadecimal IDs of the same length as the head.
The caller still compares the result with the expected base and, where available, the actual tree.

In a private test home, changing just the merge or tree marker to a null ID or the other hash length produced four reservations and four merge requests at the GitHub double.
The replay now produces none, and the uppercase merge makes the planner run the suites.
Consistent 40- and 64-digit examples still pass the landing parser.
These checks establish the format of the receipt without querying Git for object existence.

Two deliberately broken readers passed the previous tests.
Discarding failed steps before counting duplicates allowed both reuse and seeding, and applying the docs retry rule to the aggregate allowed submission with a stale job.
The [seed cases](../../../tools/xtask/ci_tests.rs) now catch the first change and the [submission cases](../../../crates/ac-cli/src/workspace/landing/manual_tests.rs) catch the second.

## Cost of a match

In the push run for 831 the plan and aggregate commands took 30 and 33 seconds even with all four suites skipped.
Both commands built the downloader's TLS dependencies.
The [metadata profile](../../../tools/Cargo.toml) omits them.
The default tool still builds them for downloads and operator commands.
The [workflow](../../../.github/workflows/verify.yml) retains the plan self-test and both receipt steps.
The [source check](../../../crates/ac-cli/src/docs/sources.rs) permits the short build only for those four commands.

On Linux with four CPUs, a warm registry and empty targets, two successful local aggregate calls took 11.20 and 10.50 seconds by default, 9.75 and 9.21 without debug information and incremental compilation, and 4.45 and 4.37 with the TLS feature also excluded.
Repeating the last two builds with the committed Cargo profile took 4.22 and 6.41 seconds.
All times include compilation and exclude hosted queue time.
