The [supervisor](supervisor.rs) lands delivered reports through a configured provider.
For `spilist/agent-company` it runs the [ac queue](serial.rs) in process; operators follow the [landing guide](../../../../../docs/Landing.md).
Other repositories use the [provider protocol](#other-repositories-and-external-providers).
On a main handoff the supervisor recovers an existing review only when its author was main at write time and the exact request and authenticated receipt agree.

On every path the supervisor lands only the explicit commit of a current, delivered report.
A checkout's HEAD or prose is never evidence of that commit.
While a merge or installation is fenced, changes to the task, its mission, the main role and main's own authority are refused.
An uncertain effect keeps its fence until it is reconciled.
Landing never accepts the work: acceptance remains the consumer's decision.

## Order and lanes of the ac queue

The [Lean rules](../../journal/spec/Landing.lean) own these choices.

- Up to two integrations are published at once, each on the current base. One merges at a time, and a merge or installation in flight pauses the other, which is then integrated, checked and reviewed again on the new main. `AC_LANDING_LANES=1` allows one. If main's verdicts regularly take longer than Verify, return to `AC_LANDING_LANES=1`. In a simulation fed with measured failure times, a third lane added few merges for much more CI and review. Building the second integration on the first was rejected because more than half of the first ones failed, which discards the second.
- Known defect: when a withdrawn report's commit is reported again on the same base, both PRs share one head. Verification reads only the newest run of that head, so the new report can wait until main moves.
- Closing a PR before GitHub lists its run frees the lane at once, so that run can start unowned. It can never merge.
- A creation file's age is its modification time. A time in the future holds the lane until half an hour after the clock passes it.
- A screen comparison runs inside the supervisor pass, so a slow build delays both lanes.
- A ready report goes first, then one recheck for an explicit installation choice whose review and base are current, then the rest in journal order. A claim moves a report behind the current waiters.
- For 90 seconds after an installation request to main, fresh starts wait, so that main can decide before another merge invalidates the integration.

### When a lane is kept or freed

- A run, merge, installation, uncertain publication, incomplete external review or explicit `unknown` verdict keeps its lane.
- A report that waits for an installation choice, for repair, or for main's decision on a complete and stable external review frees it. A new pass or blocker makes the queue read that discussion once more, and counts only if it names what was read.
- When main records a blocker or main moves past an integration, the queue asks GitHub to cancel its Verify run and frees the lane. GitHub may still be stopping that run, so more than two can run for a short time. It keeps the lane while GitHub refuses, has not listed the run, or has not shown a rerun the queue requested. The hold log names which.
- A withdrawn report whose PR was requested keeps its lane until that PR is listed and its run stopped. A PR that is still not listed after half an hour frees the lane, and its `landing-github-pr-create-*` file stays for inspection. If that PR appears later, its run is unowned but can never merge. The half-hour limit is only for a PR never confirmed; a confirmed PR that leaves the listing keeps the lane for reconciliation. A listed PR that has had no Verify run half an hour after its creation is treated as having none, which frees the lane.
- A publication recorded without its integration identity needs reconciliation before the queue publishes again.
- A superseded PR that was merged keeps the lane for reconciliation.

### Reports waiting on an old base

- Once main has moved past the base of a waiting decision, the report is integrated again if main's missing choice is its only blocker. At most one such report awaits that choice per base.
- A commander hold, an unanswered commander question, a recorded refusal, any pending question or an unknown base keeps the original wait.
- The queue knows main only from the primary checkout's last fetch, so it notices an outside move at its next publication. An unreadable fetched main keeps every wait and is logged.

### Reruns and limits

- A failed or cancelled integration run gets [one rerun](rerun.rs) of its failed jobs. A rerun unseen after half an hour is spent, and only then is repair requested.
- After that rerun the `docs` job may come from an earlier attempt of the same run, while `verify` must come from the current one, so the older `docs` result is not stale evidence.
- Each Cargo or npm step of a screen comparison has fifteen minutes and each browser run five.
- The screen check stops a PR with more than 3,000 changed files, or with a page of 100 file names whose output exceeds 65,536 bytes, however green CI is.
- The [silence sample](absence.rs) lives in `.git/ac-review-wait-*`. A failed read, any entry, a pending Verify run, another revision, a reboot or a lost sample starts the interval again.

### Closing a superseded integration

The [sweep](retire.rs) closes an open integration PR only when all of these hold:

- The branch name, both parents and the rebuilt integration commit match a report of this workspace on that base.
- The report's commit is an ancestor of the fetched main.
- The report is installed, or is no longer the latest report of an unfinished task, and no fence or merge hold names it.

It reads the PR again just before closing. GitHub cannot close conditionally, so an outside edit in between can still be overwritten.
A sweep reads at most 500 open PRs and closes at most ten. It waits during a merge hold, an installation or a red main, and retries a failure after ten minutes.

## Turn the ac queue on

Only main enables this after installing a version containing the queue.
It is done once per installation, from the primary checkout.
The provider has only been exercised against doubles for GitHub and systemd.

First establish these conditions:

- One trusted local checkout is shared with workers, and there is one writer to main.
- Manual landings are finished, and existing holds, reservations and old provider attempts are resolved.
- The service can run Git, authenticated gh, Cargo, Node, npm and the user service manager with its configured PATH.
- Only trusted changes will be queued, since the service builds both revisions locally for web comparisons.
- The [browser dependencies](../../../../../docs/Development.md#looking-at-the-installed-build) are in the primary checkout, or `AC_LOOK_WEB_DIR` in the service environment names a trusted driver directory.
- The repository's external reviewer covers ready PRs from `ac-report-*` branches.
  The PR body holds only the report ID, the commit and the friction notice, not the original request.

Then run [Start or resume](../../../../../docs/Landing.md#start-or-resume) through the board check and this block once, with the standard service and settings files.
It refuses existing holds or queue settings, a dirty or non-main checkout, and paths with characters outside ASCII letters, digits, slash, dot, underscore and hyphen.
The settings file must load as plain assignments in both Bash and the service manager.

```sh
(
  set -euo pipefail
  test -d .git || exit 1
  test "$(git branch --show-current)" = main || exit 1
  changes=$(git status --porcelain) || exit 1
  test -z "$changes" || exit 1

  for hold in .git/ac-landing-pending{,.red} "$STORE/landing-install.json"; do
    test ! -e "$hold" && test ! -L "$hold" || exit 1
  done
  test "$AC_SETTINGS" = "$HOME/.config/agent-company/workspace.env" || exit 1
  test -f "$AC_SETTINGS" && test -w "$AC_SETTINGS" && test -s "$KEY" || exit 1

  LC_ALL=C
  for path in "$PWD" "$KEY"; do
    [[ "$path" =~ ^/[a-zA-Z0-9._/-]+$ ]] || exit 1
  done

  if grep -Eq '^[[:space:]]*(export[[:space:]]+)?AC_LANDING_' "$AC_SETTINGS"; then
    exit 1
  else
    test "$?" = 1 || exit 1
  fi

  printf '%s\n' '' AC_LANDING_PROVIDER=builtin:github AC_LANDING_GITHUB_REPO=spilist/agent-company \
    AC_LANDING_GITHUB_SLUG=ac "AC_LANDING_GITHUB_CHECKOUT=$PWD" AC_LANDING_MANAGED_INSTALL=1 \
    "AC_LANDING_KEY=$KEY" >> "$AC_SETTINGS" || exit 1

  systemctl --user restart agent-company-workspace.service || exit 1
  "$AC" workspace look "$ENDPOINT" "$KEY"
)
```

On any error stop and inspect the settings and service.
After success repeat [Start or resume](../../../../../docs/Landing.md#start-or-resume) through the board check to export the new settings in the launcher shell.

Start one trusted routine worker with the exported settings.
Check that its prompt names the automatic queue handoff.

### Install a version older than two lanes

That version stops on a second lane.

1. Set `AC_LANDING_LANES=1` in the service settings, run `systemctl --user restart agent-company-workspace.service` and let the queue drain to one.
2. Move aside any `landing-github-pr-create-*` file whose report was withdrawn and whose lane is free. The older version reads it as a merge in progress.

## When no worker resumes a repair

A repair request names the reported commit. A conflict is sent back at most three times per task and a review blocker twice; after that the queue posts one last comment on the task instead, and the task still reopens as below.
A stored retry with neither gets its [missing comment](repair.rs#progress), and its wait [starts then](<../../../../../docs/design/reviews/Legacy Landing Retry.md>).

The [handoff](handoff.rs) then reopens the task as the current main, by rejecting the report with the request and the checkpoint commit. It waits longer while someone may still be working:

| Holder of the task | Wait after the request |
|---|---|
| None | Five minutes |
| A recorded slot, or one held by the report's worker | One hour |
| A named automatic resume, or holders that cannot be read | Three hours |

A restart that began under five minutes ago, or landing still pursuing the report, delays this however old the request is.

The rejection says whether a freshly fetched origin ref holds the checkpoint.
It never names the session-wide `worker/<session>` ref, which members sharing a session name can move for another task.

## Other repositories and external providers

A provider is an executable that reads one JSON request on standard input and writes one JSON object on standard output.
Set it in `AC_LANDING_PROVIDER`. `AC_LANDING_PROVIDER_SECONDS` limits each call to 1 to 60 seconds, 30 by default.

Reports progress independently, and only one installation runs at a time.
A provider that installs inside the call delays the reports after it.
For every provider except the ac queue, a step error in one report skips the reports after it in that pass.

### What an observation says

[Observation](mod.rs#Observation) lists the fields of the `observe` answer. An unavailable value is null.

- Object IDs are full and lowercase. `tested_merge` is the integration whose CI ran, for `tested_head` and `tested_base`.
- `ci` is `pending`, `success`, `failure`, `cancelled`, `startup_failure` or `timed_out`.
- `main_ci` is the last on-main push conclusion, `run_id` is the failing run identity, `failed_jobs` are its failing job names, `already_failing` is true when every failing job already fails on main, and `review` is `pass`, `blocker`, `unknown`, or null.
- `review_detail` carries the verdict per condition for the task conversation.
- `review_commit` and `review_receipt` are carried into the result. They never authorize a merge.

Every observation declares `mode: "sha"`; the supervisor refuses any other mode, so no provider can merge without a passed review and a main that is not red.
Stale CI, a changed head or an unknown status never authorizes a merge.
A review that is `unknown` or missing waits and never counts as a pass.

### What each effect must guarantee

An effect returns `{ "ok": true }` only when confirmed. An unknown outcome is observed again; repeat it only when that is proven safe.
No provider may act on a superseded, cancelled or no-longer-authorized report; this requires a workspace mutation fence coordinated with the controller, not just the runner's per-store lock.

- `open` creates or recovers the report's PR without duplicating it. The report ID identifies the PR and its branch, and the provider verifies and publishes exactly the supplied commit.
- `merge` atomically compares head and base with `expected_head` and `expected_base`. It merges only that exact head whose current CI passed. A mere client-side comparison or a head-only conditional merge does not satisfy this protocol.
- `rerun` reruns the failed jobs once on the same head.
- `install` runs `./install.sh` for the exact `merged_commit` and records the installed revision.

### Managed installation

With `AC_LANDING_MANAGED_INSTALL=1` the [installer](installer.rs) runs in its own `ac-landing-*` user unit, outside the units the upgrade stops.

- The observation supplies `checkout`, an isolated clean checkout of the exact merged commit. If it is absent, the supervisor asks for an idempotent `prepare_install`.
- The provider must exclusively own that checkout until `confirm_install`, which durably records `installed_commit`. The reservation does not protect it from others.
- A missing unit or uncertain result is left for an operator.

### Built-in GitHub adapter

The [adapter](github_provider.rs) is off by default.
Set `AC_LANDING_PROVIDER=builtin:github`, `AC_LANDING_GITHUB_REPO=OWNER/REPOSITORY`, `AC_LANDING_GITHUB_SLUG`, `AC_LANDING_GITHUB_CHECKOUT`, `AC_LANDING_MANAGED_INSTALL=1`, `AC_LANDING_KEY` and `AC_LANDING_REVIEW_CMD`.
The configured slug must resolve to the same checkout as `AC_LANDING_GITHUB_CHECKOUT`; a registered remote, when present, must agree with the GitHub repository.
Other repositories are skipped, and the built-in adapter independently verifies the checkout origin.

`AC_LANDING_REVIEW_CMD` names one non-interactive reviewer executable (for example a `muse`/`codex exec` wrapper); it receives requirements, evidence and diff as JSON on stdin, has up to 55 seconds, and returns `{"verdict":"pass"|"blocker"|"unknown","detail":...,"conditions":[{"condition":...,"verdict":...,"basis":...}]}` on stdout.
Raise `AC_LANDING_PROVIDER_SECONDS` to 60 for a slow one.

- Both this reviewer and main's [review decision](../../../../../docs/Landing.md#review-decision) on the exact GitHub discussion must pass, and either blocker wins. A missing or unreadable review [holds the merge](<../../../../../docs/design/reviews/Unanswered Reviews.md>).
- A cancelled, failed-to-start or timed-out run is rerun once. A test failure is not, and one that also fails on main waits for main.
- A changed head waits for reconciliation.

GitHub's [merge API](https://docs.github.com/en/rest/pulls/pulls#merge-a-pull-request) conditions a merge on the head only, so another writer can move main between the adapter's base check and the merge. A successful run also does not prove that every required check was present.
The adapter therefore does not establish that the merged result passed all required CI on the latest main.
Qualify repository protection and operating conditions before enabling it; the tests use a fake GitHub.

## Arrival review for the managed ac queue

An opt-in independent review of each integration before it is published.
Neither its return rate nor live coverage of all providers has been measured.
All existing external checks still apply.

To opt in, set absolute paths to trusted, noninteractive review executables in a separate systemd drop-in, not the settings file: `AC_LANDING_ARRIVAL_CODEX`, `AC_LANDING_ARRIVAL_CLAUDE`, `AC_LANDING_ARRIVAL_PI`, `AC_LANDING_ARRIVAL_OPENCODE` and `AC_LANDING_ARRIVAL_AGY`.

- Set at least two, because the report author's own engine is skipped.
- Any variable starting with `AC_LANDING_ARRIVAL_` opts the store in for good through its `arrival-required` file. Keep that file across restarts and restores. A missing or unusable route then holds new reviews until the settings are restored.

### What an adapter must do

- Approve its access to private task requirements and report evidence, model, credentials and cost ceiling first.
- Run exactly the named provider, never an alias for another, in a fresh foreground session.
- Enforce read-only tools, disable project configuration, keep credentials outside the checkout and never run candidate code.
- Take three arguments: a private prompt file, the integration commit and the provider name. The working directory is a temporary checkout of that integration, and only HOME, PATH and LANG are passed on.
- Print one JSON object with `head`, `provider`, `verdict` (`pass`, `block` or `defer`) and `detail`, concrete evidence of at most 2000 bytes. Return `defer` for unread scope that can change the verdict.

### When a review does not pass

[Arrival](arrival.rs) reviews two reports at a time and gives each route 90 seconds before trying the next.

- A block takes the ordinary repair path before any branch or PR exists.
- When every route fails or defers, the report is held on that base without another call. Read the attempts in the store's `arrival-*.json`, correct the cause and approve another attempt. Then stop the supervisor, move only that defer receipt to a private archive and resume it.
- More than 512 KiB of diff and task data defers before any call. Split the change.
- Moving main invalidates the review.
