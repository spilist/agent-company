The [push plan](../../../tools/xtask/ci.rs) reuses a green pull request's verification for the same merged tree. Even on a match, the plan and aggregate run on separate fresh runners.

## Matching the evidence

The plan for a push found the latest run for the pull request, then read the job named `verify` and looked for two successful steps.
The code checked their tree, base and pull request number. It assumed the response held the complete job list for that run.
The Lean reuse rule receives those observations as booleans, so it cannot detect a missing page or a step copied from another job.

Using the job response for pull request 831 on its merged checkout, a local GitHub stand-in returned just the aggregate with the original total count.
The old `ci-plan` printed `skip=true`. It also skipped with only the job head, run ID or attempt changed.
Changing the tree stamp alone made it run the suites. The tests had exercised that last fault, while their successful job fixture lacked all four identity fields.

The original push plan for Lean cache seeding already required a complete list and one successful matching job.
Both readers now use that check. Repeating each of the four faults gave `run=true`, while the original response still gave `skip=true`.
The [landing check](../../../crates/ac-cli/src/workspace/landing/verify.rs) separately checks the tested pair before merging. A timing file grants no reuse.
The replay demonstrates a possible false skip on inconsistent input. It does not show that GitHub sent such a response in production.

## Cost of a match

In the push run for 831 the plan and aggregate commands took 30 and 33 seconds even with all four suites skipped.
Both commands built the downloader's TLS dependencies. The [metadata profile](../../../tools/Cargo.toml) omits them. The default tool still builds them for downloads and operator commands.
The [workflow](../../../.github/workflows/verify.yml) retains the plan self-test and both receipt steps. The [source check](../../../crates/ac-cli/src/docs/sources.rs) permits the short build only for those four commands.

On Linux with four CPUs, a warm registry and empty targets, two successful local aggregate calls took 11.20 and 10.50 seconds by default, 9.75 and 9.21 without debug information and incremental compilation, and 4.45 and 4.37 with the TLS feature also excluded.
Repeating the last two builds with the committed Cargo profile took 4.22 and 6.41 seconds. All times include compilation and exclude hosted queue time.
