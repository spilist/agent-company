The [built-in provider](../../../crates/ac-cli/src/workspace/landing/Provider.md) retries a cancelled run once even when a runner job failed.
The [process test](../../../crates/ac-cli/src/workspace/command_test/builtin_github_test.rs) checks the retry of run 20 and counts installation requests because the final revision alone cannot establish either fact.

## Cancellation with a failed job

The original test selected the cancellation and the failed runner by the same mode.
The combined test selected the cancellation by head but the job still depended on the retired mode.
That left the job list empty.
The [Lean rule](../../../crates/ac-cli/src/journal/spec/Landing.lean) assumes that the [provider](../../../crates/ac-cli/src/workspace/landing/github_provider.rs) supplies the actual run conclusion.

Changing the provider to treat cancellation with failed jobs as test failure stopped the original test before merge.
The combined test passed with the same fault.
The [GitHub fixture](../../../tools/github_cases.rs) now derives the conclusion and failed job together for run 20.
The same fault again prevented the second merge.
The green and main runs had no failed jobs, the failed runner disappeared after the rerun, and the ordinary failure case still reported its test job.

## Refusal before lookup

A foreign report must be rejected before any GitHub request.
Omitting the [repository check](../../../crates/ac-cli/src/workspace/landing/github_provider.rs) still passed the test because the [publisher](../../../crates/ac-cli/src/workspace/landing/github_publish.rs) looked up the pull request and then failed to resolve the synthetic commit.
The provider returned a generic error and the read left no saved pull request.
The fixture logs each call before reading pull requests, so the test now requires an untouched trace while the [supervisor](../../../crates/ac-cli/src/workspace/landing/supervisor.rs) is stopped to exclude its routine main checks.
The same omission failed on the first lookup.
After the server starts, the task phase and absence of landing rows independently check queue isolation.

## Installation order

Pausing the synthetic driver for 20 seconds after the second approval left both heads merged with no installed revision.
The old fixture waited for the driver inside the [two-second dispatch deadline](../../../crates/ac-cli/src/workspace/landing/bounded.rs).
The [detached launcher](../../../tools/landing_cases.rs) records each request before checking the previous receipt and pending marker.
With the same pause, the first upgrade stayed pending until both merges and both installations then completed in order.
These observations cover the isolated fixtures only.
