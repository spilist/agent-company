The [built-in GitHub provider](../../../crates/ac-cli/src/workspace/landing/Provider.md#other-repositories-and-external-providers) must keep a report waiting when the internal reviewer fails and main approves the external review.
The provider must pass the unanswered verdict to the supervisor and allow a fresh review of the same report.

## Reproduction

At `ac354046`, changing only an internal `unknown` to `pass` after `run_reviewer` and before `cache_review` left the [process test](../../../crates/ac-cli/src/workspace/landing/review_tests.rs) and all ten built-in flows green.
Restoring the two omitted cases from `3f59ed78` exposed merge requests for both a failed process and invalid JSON.
The [GitHub double](../../../tools/github_cases.rs) records each request before accepting or rejecting it.
The unmodified provider passed both cases.
These observations used the [isolated launcher](../../../tools/isolated.rs) with private HOME `/tmp/home`, PATH `/guard:/usr/bin:/bin`, local Git and synthetic reviews.

At `087fdca1`, switching from a failed process to malformed output after approval still missed two ways to cache a false pass.
One mutation promoted malformed output only before the PR existed.
The other stored a pass only while the PR awaited a decision from main.
Both sent merge requests when malformed output was the first response.
The review cache uses the task, report and commit as its key, so a pass can survive both transitions.

## Detection

| Boundary at `ac354046` | What escaped | Check |
|---|---|---|
| [Reviewer](../../../crates/ac-cli/src/workspace/landing/github_provider.rs) lines 144–176 | The process test ends before the caller can cache or change the verdict. | Exercise a failed review through the caller with an approved external review. |
| [Observation and merge](../../../crates/ac-cli/src/workspace/landing/github_provider.rs) lines 502–507 and 558–563 | Both reads could reuse the same wrong pass. The internal blocker and missing external review exercise different inputs. | Once the PR exists, require a single review comment to name the failure and the other side’s pass. Check the request log. |
| [Supervisor](../../../crates/ac-cli/src/workspace/landing/step.rs) lines 145–276 | A comment can commit with a merge fence or a retry while the task remains reported. | Check active progress, no fence and no repair on the single-report thread. |

The [verdict rules](../../../crates/ac-cli/src/journal/spec/Landing/Review.lean) and [action theorems](../../../crates/ac-cli/src/journal/spec/Landing/ReviewAction.lean) rely on the facts supplied to the generated code.
Exchanging the two verdicts preserves the action for the same facts.
The [integration tests](../../../crates/ac-cli/src/workspace/command_test/builtin_github_test.rs) check how the facts change and whose evidence reaches the repair.

- Start once with a failed process and once with malformed output. Both must hold after approval. Change the failed process to malformed output on the same approved report to require a fresh review.
- With the internal review passed, observe the missing external review before supplying an external blocker. Main's decision must trigger repair with the external reason. Sharing this PR saves one workspace, server restart, repository and remote. A blocker already visible on the first lookup of the PR is no longer a separate case.
- Keep the [internal blocker](../../../crates/ac-cli/src/workspace/command_test/builtin_cases.rs) independent. It must trigger repair without waiting for main to approve the external review.

The [serial queue](../../Landing.md#automatic-queue-handoff) uses its own review path.

## Replay

Run `cargo xtask rust-test --test workspace-command -- ::builtin_reviewer_ ::builtin_external_`.
The two internal paths caught the original mutation and a narrower version that changed only the invalid JSON verdict.
Starting with invalid JSON also caught both early cache mutations.
Allowing the cache to store and return `unknown` passed the two separate cases but left the retry waiting for the second cause until its watchdog failed.
Treating an absent external review as a pass failed the shared external case before the blocker arrived.
Treating the blocker as a pass failed it after main's decision.
Independent design review identified the gap between a review comment and a committed wait.
Forcing a premature fence, an erroneous repair and a retry without a repair comment each failed the case at the corresponding check.
The observations cover the committed steps in the fixture and leave live GitHub behavior unverified.
