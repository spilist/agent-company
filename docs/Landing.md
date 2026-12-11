A newly relieved main can launch, follow, merge and install a task in `spilist/agent-company` from the primary checkout.
The worker publishes its own pull request.
Use one main and one checkout for all merges and installations, including after relief.
Leave the [automatic provider](../crates/ac-cli/src/workspace/landing/Provider.md) off.

## Start or resume

Use the [development setup](Development.md#setup), Git, jq and an authenticated gh with access to the repository and Actions.
In Bash, set `ME` to the registered main session, `TASK` to a ready ac task ID, `NAME` to a fresh worker name, `AGENT` to an available CLI and `TARGET` to the pane beside which to start it.
Use the controller's slot count and Overlord settings.

```sh
set -euo pipefail
export AC_SETTINGS="${AC_SETTINGS:-$HOME/.config/agent-company/workspace.env}"
set -a
. "$AC_SETTINGS"
set +a
STORE="$AC_STORE"
ENDPOINT="http://$AC_BIND/agent-company"
KEY="$STORE/credentials/$ME.key"
AC="$STORE/runtime/current/ac"
"$AC" workspace look "$ENDPOINT" "$KEY"
for hold in .git/ac-landing-pending{,.red}; do if test -e "$hold"; then cat "$hold"; fi; done
```

Resolve any pending merge under **Installation and recovery** before starting another landing.
Use `ac workspace show` to inspect existing reports, questions, assignments and worker names.
For new work run start once, then follow until release.
For an existing worker run only the loop with its registered name, once per worker.

```sh
"$AC" worker start "$STORE" "$ENDPOINT" "$KEY" "$NAME" "$TASK" "$AGENT" "$TARGET"
while true; do
  result=$("$AC" worker pass "$STORE" "$ENDPOINT" "$KEY" "$NAME")
  jq '{standing,act,says}' <<<"$result"
  if jq -e '.act=="release"' <<<"$result" >/dev/null; then break; fi
  if jq -e '.registered' <<<"$result" >/dev/null; then sleep 15; else sleep 1; fi
done
```

Pass registers, grants, assigns, follows the report and releases the slot.
On refusal inspect the [worker standing](<../crates/ac-cli/src/workspace/worker/Worker Contract.md>) and `ac slot list`, fix the reported condition and resume pass.
A lost reply may already have released the slot.
Check the delivered report separately.

## Worker publication

Every ac worker CLI has permission for its own branch, PR and review replies unless the task explicitly restricts publication.
Keep internal details out of public artifacts.
Use the checks in `.agents/skills/member/SKILL.md`, a clean new branch named `worker/NAME` and a PR description in `.worker/pr.md` following `.github/PULL_REQUEST_TEMPLATE.md`.
Use the executable from the worker prompt as `AC`.
Check that origin has one fetch and push URL for this repository.
Run from the worker checkout in Bash.

```sh
set -euo pipefail
repo=spilist/agent-company
branch=$(git branch --show-current)
test "$branch" = "worker/$NAME"
test -z "$(git status --porcelain)"
head=$(git rev-parse HEAD)
git push origin "$head:refs/heads/$branch"
gh pr create --repo "$repo" --base main --head "$branch" \
  --title "$(git log -1 --format=%s)" --body-file .worker/pr.md
```

After a lost response inspect `git ls-remote origin "refs/heads/$branch"` and `gh pr list --repo "$repo" --head "$branch" --state all` before retrying.
Reuse the open PR for fixes.
With its number as `PR`, run the following check on each new head.

```sh
"$AC" worker review "$PR" "$head" > .worker/review.json
cat .worker/review.json
```

Recheck every 30 seconds for up to 15 minutes while waiting for an independent review.
The command reads the latest complete Ready review for that full head from the repository's reviewer account (`spilist`).
This account also publishes PRs, so main must check provenance and the substance of answers during review.
Treat a missing review, timeout or read failure as unknown.
For each **Blocker** in review order, fix and push a new commit or give evidence in a subsequent PR author comment, one numbered answer per line.

```sh
gh pr comment "$PR" --repo "$repo" --body-file .worker/answers.md
```

For example, `External answered: #1 The linked test exercises the stopped path and verifies zero writes.`
Only use an answer that the evidence supports.
Repeat the check and append its successful JSON object unchanged to the report evidence.
It binds the PR comment, reviewed head, blocker count and answers to the report commit.
Use `wait` with the commit on a real block, including unavailable publication or review, and give main the PR and missing evidence.
An older report without this evidence needs a new worker report.

## Decision and merge

Main reads the latest delivered report, inspects the change and independent review and checks the consumer conditions before merging.
Keep the task in `reported` through installation.
Use `MODE=decision` for any screen effect or other judgment reserved to the commander, including changes outside the web tree.
Only use `MODE=routine` after ruling those out.
The command also detects files in or moved out of `web/`.
For a decision, supply grounds, captures and the exact install option on the report's task conversation.

```sh
head=$("$AC" workspace show "$ENDPOINT" "$KEY" | jq -er --arg t "$TASK" \
  '.journal.tasks[] | select(.id==$t and .state.phase=="reported") | .reports[-1].commit')
AC_WORKSPACE_ENDPOINT="$ENDPOINT" AC_SESSION_CREDENTIAL="$KEY" \
  "$AC" workspace ask "$TASK" "Install this change?" --grounds-file "$GROUNDS" \
  --image-file "$BEFORE" --image-file "$AFTER" --option "Install $head" --option "Hold"
```

Wait for the commander's affirmative option on that report.
A refusal, an outstanding related question or a changed report stops the attempt.
Resolve further commander instructions before proceeding.
Use the report's PR number as `PR`.

```sh
gh pr checks "$PR" --watch
"$AC" worker land "$ENDPOINT" "$KEY" "$TASK" "$PR" "$MODE"
```

Land rechecks the main identity, reported commit and passing local gate, PR identity, exact review evidence, decisions, green latest main push and the PR head's [Verify](../.github/workflows/verify.yml) run.
It requires the successful verify aggregate and a successful docs job on the PR to exclude a skipped draft build.
It writes one durable hold before requesting a merge with GitHub's head SHA precondition and reads the actual merge commit back.
Main must serialize changes to the report, decisions and base through the operation.
GitHub's merge API cannot atomically guard those alongside the head.
Repeat the full process for dependent branches in order.
Resolve conflicts in the worker branch, regenerate with `make generate` when needed and obtain fresh checks, review and report.

## Installation and recovery

A hold in `.git/ac-landing-pending` names the task, report, PR and attempted head.
On an uncertain result, leave it in place, record the stop and evidence on the workspace task and run `"$AC" worker merged` to recheck the PR and the latest Verify push for that merge.
This command never sends a merge.
If the merge was conclusively rejected, reconcile with GitHub and remove the hold only after confirming no merge is outstanding.
A failed main push observed by land or merged creates `.git/ac-landing-pending.red`.
Open a broken-main task using **Open work**, notify the commander and retain the hold until human clearance even if a rerun goes green.
Only after recording that clearance remove the red marker and repeat verification.
For a runner failure on PR CI, inspect `gh run view "$RUN" --log-failed` and rerun failed jobs once with `gh run rerun "$RUN" --failed`.
Return test failures to the worker.

After successful push verification, install from the clean primary checkout.
On any failure preserve the hold and inspect the [upgrade and rollback instructions](../web/Workspace.md).

```sh
merged=$("$AC" worker merged | jq -er .merged)
test "$(git branch --show-current)" = main
test -z "$(git status --porcelain)"
git fetch origin main
test "$(git rev-parse FETCH_HEAD)" = "$merged"
git merge --ff-only "$merged"
test "$(git rev-parse HEAD)" = "$merged"
make formal
cargo build --locked
make context-hook-build
make upgrade
test "$(cat "$STORE/runtime/current/revision")" = "$merged"
"$AC" workspace look "$STORE" "$CAPTURES"
```

Set `CAPTURES` to a fresh temporary directory before running the block.
Inspect the [installed photographs](Development.md#looking-at-the-installed-build) and confirm the consumer outcome.
Use `"$AC" workspace describe assess` and the [workspace request procedure](../web/Workspace.md#use-a-delegated-cli) with the current task expectation, report ID, verdict, summary and observed evidence.
Only the named consumer assesses.
After recording the confirmed installation and resolving any stop, run `rm .git/ac-landing-pending` and follow [branch and temporary file cleanup](Development.md#working).

## Open work

For work in an existing mission, set `THREAD` to the originating conversation, `MISSION` to the goal ID, `TITLE` to the task title and `REQUIREMENTS` to the file with original words, problem, evidence and desired result.
Use a fresh stable `REQUEST` and a new file `FILE` outside the checkout.
Review the resulting request before sending, keeping it for exact replay on uncertainty.

```sh
"$AC" workspace show "$ENDPOINT" "$KEY" |
  jq -e --arg id "$REQUEST" --arg t "$THREAD" --arg m "$MISSION" --arg title "$TITLE" \
    --rawfile requirements "$REQUIREMENTS" '
    (.journal.missions[] | select(.id==$m) | .revisions[-1].revision) as $revision |
    .actor as $main | .threads[] | select(.id==$t) |
    {key:$id,command:{operation:"work",thread:$t,basis:.basis,mission:$m,
      mission_revision:$revision,title:$title,requirements:$requirements,
      consumer:$main,session:null,repository:"ac"}}' > "$FILE"
"$AC" workspace apply "$ENDPOINT" "$KEY" "$FILE"
```

The receipt's `result.object` is the new task ID.
