For ac, follow the [landing guide](../../../../../docs/Landing.md).
With the built-in GitHub provider and `spilist/agent-company`, the [supervisor](supervisor.rs) selects the [serial queue](serial.rs) in process.
Only explicit queue reports enter it.
It uses the external Ready review or the [queue silence interval](../../../../../docs/Landing.md#queue-silence-interval) on the integration.
Both paths use the manual Verify and screen gates and the primary checkout with a detached installer.
On a main handoff the supervisor recovers an existing review only when its author was main at write time and the exact request and authenticated receipt agree.
A verified integration waiting solely for a missing main installation choice produces one main-only report notice for the task, report, head and base.
The [installation notice investigation](<../../../../../docs/design/reviews/Installation Notice.md>) records the evidence required at selection and delivery.
The [handoff test](<../../../../../docs/design/reviews/Landing Review Replay.md>) checks duplicate comments and fence release during an open decision.
The [queue review](<../../../../../docs/design/reviews/Serial Landing.md>) covers ordering and recovery.

## Order and lanes of the ac queue

The [Lean rules](../../journal/spec/Landing.lean) own these choices and the [queue review](<../../../../../docs/design/reviews/Serial Landing.md>) explains them.

- Up to two integrations are published at once, each on the current base. One merges at a time, and a merge or installation in flight pauses the other. After it, the other report is integrated, checked and reviewed again on the new main. `AC_LANDING_LANES=1` allows one.
- A ready report goes first, then one recheck for an explicit installation choice whose review and base are current, then the rest in journal order. A claim moves a report behind the current waiters.
- For 90 seconds after an installation request to main, fresh starts wait, so that main can decide before another merge invalidates the integration.
- A finished step can cause one immediate second pass. Otherwise the queue looks every five seconds.

### When a lane is kept or freed

- A run, merge, installation, uncertain publication, incomplete external review or explicit `unknown` verdict keeps its lane.
- A report that waits for an installation choice, for repair, or for main's decision on a complete and stable external review frees it. A new pass or blocker makes the queue read that discussion once more, and counts only if it names what was read.
- When main records a blocker or main moves past an integration, the queue asks GitHub to cancel its Verify run and frees the lane. It keeps the lane while GitHub refuses, has not listed the run, or has not shown a rerun the queue requested. The hold log names which.
- A report withdrawn before its PR was seen is checked on every pass. A listed PR has its run stopped first. A requested PR that is still not listed after half an hour frees the lane, and its `landing-github-pr-create-*` file stays for inspection.
- A publication recorded without its integration identity needs reconciliation before the queue publishes again.

### Reports waiting on an old base

- A decision waits on the base its integration was built on. Once main has moved past that base, the report is integrated again if main's missing choice is its only blocker. No earlier approval carries over.
- At most one such report awaits main's choice per base, and each leaves a superseded PR.
- A commander hold, an unanswered commander question, a recorded refusal, any pending question or an unknown base keeps the original wait.
- The queue knows main only from the primary checkout's last fetch, so it notices an outside move at its next publication. An unreadable fetched main keeps every wait and is logged.

### Reruns and limits

- A failed or cancelled integration run gets [one rerun](rerun.rs) of its failed jobs. The queue remembers the run and attempt and never asks twice for one integration. A rerun unseen after half an hour is spent, and only then is repair requested.
- Each Cargo or npm step of a comparison has fifteen minutes and each browser run five. A shortage of comparison slots records nothing and is tried again.
- The [silence sample](absence.rs) lives in `.git/ac-review-wait-*` and is bound to the boot, repository, task, report, commit, PR, head and base. A failed read, any entry, a pending Verify run or a lost sample starts the interval again.

### Closing a superseded integration

The [sweep](retire.rs) closes an open integration PR only when all of these hold:

- The branch name, both parents and the rebuilt integration commit match a report of this workspace on that base.
- The report's commit is an ancestor of the fetched main.
- The report is installed, or is no longer the latest report of an unfinished task, and no fence or merge hold names it.

It reads the PR again just before closing and requires the same head, state and target. GitHub cannot close conditionally, so an outside edit in between can still be overwritten.
A sweep reads at most 500 open PRs and closes at most ten per pass. It waits during a merge hold, an installation or a red main, and retries a failure after ten minutes.

## Turn the ac queue on

Only main does this, once per installation, from the primary checkout.

First establish these conditions:

- One trusted local checkout is shared with workers, and there is one writer to main.
- Manual landings are finished, and existing holds, reservations and old provider attempts are resolved.
- The service can run Git, authenticated gh, Cargo, Node, npm and the user service manager with its configured PATH.
- Only trusted changes will be queued, since the service builds both revisions locally for web comparisons.
- The [browser dependencies](../../../../../docs/Development.md#looking-at-the-installed-build) are in the primary checkout, or `AC_LOOK_WEB_DIR` in the service environment names a trusted driver directory.
- The repository's external reviewer covers ready PRs from `ac-report-*` branches.

Then run [Start or resume](../../../../../docs/Landing.md#start-or-resume) through the board check and this block once, with the standard service and settings files.
It refuses existing holds or queue settings, a dirty or non-main checkout, and paths with characters outside ASCII letters, digits, slash, dot, underscore and hyphen.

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
Start with one trusted routine worker and check that its prompt names the automatic queue handoff.

### Install a version older than two lanes

That version stops on a second lane.

1. Set `AC_LANDING_LANES=1` in the service settings and let the queue drain to one.
2. Move aside any `landing-github-pr-create-*` file whose report was withdrawn and whose lane is free. The older version reads it as a merge in progress.

## Other repositories and external providers

The following protocol describes the generic adapters.
The [automatic continuation design](<../../../../../docs/design/Automatic Worker Continuation.md>) describes the controller's landing lane. The controller supplies a delivered, current report's task, report ID and explicit commit object ID. Missing report commits are ineligible; neither a checkout's HEAD nor prose is evidence of the report's commit. Merges for different reports run concurrently and installations keep one lane. The built-in GitHub adapter is disabled by default and has not been qualified against an operating repository or systemd installation.

A provider is an executable accepting one JSON request on standard input and returning one JSON object on standard output. Observations run without the database writer lock; the supervisor rechecks the current report, reservation and main authority before acting on them. `AC_LANDING_PROVIDER_SECONDS` sets a bounded provider timeout from 1 to 60 seconds (default 30). `AC_LANDING_PASS_MILLIS` can only shorten the two seconds between passes, down to 100 milliseconds; the landing queue tests set it. Unknown outcomes are re-observed; a repeat is allowed only when the provider proves it is safe. It identifies a pull request and its branch by the report ID, and verifies and publishes exactly the supplied commit. `observe` returns `exists`, `head`, `base`, `tested_head`, `tested_base`, `tested_merge`, `ci`, `conflict`, `merged_commit`, `installed_commit`, `main_ci`, `main_head`, `run_id`, `failed_jobs`, `already_failing`, `review`, `review_detail`, `review_commit`, and `review_receipt`; unavailable object IDs or CI are null. Object IDs are lowercase full SHA-1 or SHA-256. `ci` is `pending`, `success`, `failure`, `cancelled`, `startup_failure`, `timed_out`, or null. The tested merge ID identifies the exact integration result whose CI ran, with its corresponding tested head and base. `main_ci` is the last on-main push conclusion, `run_id` is the failing run identity, `failed_jobs` are its failing job names, `already_failing` is true when every failing job already fails on main, and `review` is `pass`, `blocker`, `unknown`, or null. `review_detail` carries the reviewer's per-condition verdicts and one-line bases for the task conversation. Only an explicit `pass` may merge; `blocker` retries at most twice, and `unknown` or missing waits and never counts as a pass. An observation may also carry `review_commit` and `review_receipt`, the exact head an independent review names and its unique pointer; landing carries both into its result without letting them change the merge decision, and a missing receipt means unknown elsewhere and never authorises a merge by itself.

`open` creates or recovers the report's PR without duplicating it. `merge` atomically compares the current head and base with `expected_head` and `expected_base`, and merges only that exact head whose current CI passed. A mere client-side comparison or a head-only conditional merge does not satisfy this protocol. `rerun` reruns the failed jobs of `run_id` once on the same head. `install` installs the exact `merged_commit` using `./install.sh` and records the installed revision. Each effect returns `{ "ok": true }` only when confirmed. An unknown outcome is recovered through `observe` on the next pass. No provider may act on a superseded, cancelled or no-longer-authorized report; this requires a workspace mutation fence coordinated with the controller, not just the runner's per-store lock.

The supervisor progresses every current report concurrently and, immediately before merge, persists a per-task database fence that prevents changes to that task and its mission through installation. The installation job rechecks the current report and fence immediately before `./install.sh`; only one installation is launched at a time. A retry, confirmed installation, or wait before merge releases that task's fence. An uncertain installation keeps the fence and requires reconciliation. A `rerun` records one infra rerun on the same head without a worker restart. A `retry` result requires an idempotent report-specific main-authored re-instruction and restart, preserving the prior commit for the worker: a conflict names the owner's copy and resumes at most three times, a review blocker resumes at most twice, a test failure names the failing jobs and run with no rerun, and an exhausted infra failure reports the run. A spent conflict or review bound posts one notice for that report instead, which restarts nothing.
For a current delivered report with a stored retry and neither notice nor repair request, [progress](repair.rs#progress) records the missing notice once with the checkpoint and a reference to any matching independent review.
The [historical retry fixture](<../../../../../docs/design/reviews/Legacy Landing Retry.md>) checks that grace starts at reconciliation. When no worker resumes a repair request or bound notice within five minutes (Lean `repairHandoff`), the supervisor reopens the task as the current main: in one transaction it returns each task conversation not routed to main and rejects the report with the request text, the checkpoint commit and where it can be fetched as the summary. Before opening that transaction, with no journal write held, it fetches and prunes origin's worker refs once per repository checkout for the reports due then, then takes the same worker launch lock every worker start holds before claiming a slot and reads worker holders again under that lock; it keeps the lock through the journal transaction so a restart that claimed a slot appears in the holder read instead of after it. It names the reporter's per-task handoff ref (`report_commit::handoff_branch`) only when origin's freshly fetched tip there is the checkpoint; when another freshly fetched origin worker ref contains the checkpoint it hands off by commit ID and says the per-task ref is not it; when none does it says the checkpoint may exist only on the reporter's machine and to rebuild from current main; a missing checkout, a failed fetch or an unreadable containment check is said as unchecked, and a report that became due after the observation waits for the next pass. It never names the session-wide `worker/<session>` ref, which members sharing a session name can move for another task. A slot recorded for the task or held by its sortie owner extends the wait to an hour, and an automatic resume named for the task, or an unread holder record, to three hours (Lean `repairGraceMs`). An automatic restart for the task that began under five minutes ago, by its slot's start or reservation time, defers the handoff however old the request is, so a restart that acquires a slot just before the three hours end is not displaced (Lean `isRestarting`); an unrecorded start is not recent. Landing still pursuing the report, a queue attempt or an installation fence holds it, and a refused rejection changes nothing and becomes a hold reason. `wait` means no effect was taken; in particular stale CI, a changed head, and unknown status never authorize a merge. A red main freezes merges and is reported to the board as `red main`. Acceptance remains the consumer's decision.

GitHub's [direct merge endpoint](https://docs.github.com/en/rest/pulls/pulls#merge-a-pull-request) accepts a head SHA precondition, not a base SHA precondition, so it does not implement this protocol's atomic merge by itself. Its [merge queue](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue) tests a merge group against the current base, but is asynchronous and can merge after enqueue. Enqueueing alone is not evidence of a merge or installation.

For explicitly enabled managed installation (`AC_LANDING_MANAGED_INSTALL=1`), the observation also supplies `checkout`, the path to an isolated, clean checkout of the exact merged commit. If the checkout is absent after the verified merge, the controller requests idempotent `prepare_install` under the report fence, and the provider retains the prepared slot through confirmation. The controller records an installation reservation before submitting a transient `ac-landing-*` user unit. The job rechecks the checkout and runs `./install.sh`; it is outside the `agent-company-*` units stopped by the upgrade. A successful unit and matching installed runtime revision permit the idempotent `confirm_install` provider operation, which must durably record `installed_commit`; the reservation is removed only after this confirmation. A missing unit or uncertain result is left for operator reconciliation. The reservation does not establish that a checkout is protected from concurrent modification; the provider must exclusively own it for the job's duration.

A queue provider declares `mode: "queue"`, `queue_policy_verified`, `queue_state`, and `merged_commit_checks_verified`. It may report `unqueued` only with positive evidence that no earlier submission remains outstanding, `failed` only with positive removal or failure evidence, and `merged` only with the actual merged object and verified required checks. The supervisor persists the task fence before enqueue and commits an attempt marker before sending it once. A lost response, missing entry, or restart retains the fence; an `unqueued` observation after an attempt is treated as unknown and is never blindly resent. Once the provider verifies a merged commit, the fence is updated to that object before installation. The direct-CAS and queue contracts remain distinct.

The built-in GitHub adapter is opt-in: set `AC_LANDING_PROVIDER=builtin:github`, `AC_LANDING_GITHUB_REPO=OWNER/REPOSITORY`, `AC_LANDING_GITHUB_SLUG`, `AC_LANDING_GITHUB_CHECKOUT`, `AC_LANDING_MANAGED_INSTALL=1`, and `AC_LANDING_REVIEW_CMD`, alongside the current main credential and workspace store. `AC_LANDING_REVIEW_CMD` names one non-interactive reviewer executable (for example a `muse`/`codex exec` wrapper); it receives requirements, evidence and diff as JSON on stdin, has up to 55 seconds, and returns `{"verdict":"pass"|"blocker"|"unknown","detail":...,"conditions":[{"condition":...,"verdict":...,"basis":...}]}` on stdout. Set `AC_LANDING_PROVIDER_SECONDS=60` when the reviewer needs more than the default 30 seconds. Without it the adapter reports `unknown` (검토 없음) and never merges. The `main_state` operation returns the red-main reading without a report, and the supervisor refreshes that reading every cycle. The adapter also requires the [main review decision](../../../../../docs/Landing.md#review-decision) for the exact GitHub discussion.
It checks the latest report-bound main comment against fresh evidence on observation and again before merge.
A missing review or an unreadable response [holds the merge](<../../../../../docs/design/reviews/Unanswered Reviews.md>) even after the other reviewer passes.
An outstanding decision produces a `review_request` report notice for main.
Either blocker wins, and both reviewers must pass.
It merges the exact reported head without an update round and reads workflow runs for that exact head plus the last on-main push. A changed head waits for reconciliation. Cancelled, startup and timeout runs rerun once on the same head; test failures report without a rerun; a failure only on already-failing-on-main jobs waits for main to go green. Conflicts and confirmed merge rejections name the owner's copy at most three times; a review blocker names the needed observed claim at most twice. A red main freezes merges. Merge is conditional on the head, and installation uses the observed merged commit. An uncertain merge or install retains the fence for reconciliation. Tests use fake GitHub and an isolated installation; production must be reviewed before enabling it.

GitHub's direct merge API does not provide an atomic base precondition. The adapter checks the base just before requesting a head-fenced merge, but another actor can advance main between that check and the merge. Nor does a successful workflow run list prove every required check was present. The direct approach therefore does not establish that the actual merged result passed all required CI on the latest main under concurrent external updates. Repository protection and operating conditions must be independently qualified before use; fake tests cannot establish them.

The configured slug must resolve to the same checkout as `AC_LANDING_GITHUB_CHECKOUT`; a registered remote, when present, must agree with the GitHub repository. Other repositories are skipped, and the built-in adapter independently verifies the checkout origin. The transient installation unit receives the recorded `AC_STORE`, `AC_SETTINGS` and `PATH` from the launching service. While a merge or queue effect is fenced, changes to the task, mission, main binding, and current main’s authority grants or commissions are deferred; this keeps authority stable for the detached install. If the effect is uncertain, the fence remains and must be reconciled before those authority changes can proceed.

## Arrival review for the managed ac queue

A queue that has never opted in keeps its existing serial review, CI and installation checks.
Any service environment variable starting with `AC_LANDING_ARRIVAL_` opts the store in when the managed queue runs, including an empty or unknown setting.
The [queue](arrival.rs#required) records this in `arrival-required` so a service restart with missing settings cannot release a deferred report.
Keep this marker with the private store across restarts and restores.
After opt-in a missing or unusable route holds new reviews.
Restore the approved settings to resume them.
To opt in, configure trusted noninteractive review executables in the service environment.
Set absolute paths in `AC_LANDING_ARRIVAL_CODEX`, `AC_LANDING_ARRIVAL_CLAUDE`, `AC_LANDING_ARRIVAL_PI`, `AC_LANDING_ARRIVAL_OPENCODE` and `AC_LANDING_ARRIVAL_AGY`.
Use at least two independent routes so each author has an alternative.
Each executable is a trusted adapter for that exact provider. Approve its access to private task requirements and report evidence, model, credentials and cost ceiling first.
Do not alias another provider or run candidate code. Run in the foreground without detaching. Enforce read-only tools, disable project configuration and keep credentials outside the checkout.
The adapter receives only HOME, PATH and LANG from the controller. Its arguments are a private prompt file, the integration commit and the provider name.
Its working directory is a temporary detached checkout of that integration. Read the prompt file as input to a fresh session. It contains the critique question, requirements, report and merged diff.
Return a single JSON object on stdout with `head`, `provider`, `verdict` (pass, block or defer) and `detail` (concrete evidence up to 2000 bytes).
An adapter must return defer for unread scope that can change the verdict.

[Arrival](arrival.rs) rotates the starting route by integration hash and skips the registered report author's engine.
Up to two reports run concurrently outside the publication lane. Shared Git fetches take the landing lock, released during the provider call. Each configured alternative gets up to 90 seconds. Failure, defer or invalid output advances to the next independent route.
Requests over 512 KiB of diff and task data defer before any provider call. Split oversized changes.
Exhaustion holds the report without automatic repeat calls on that base. After correcting the cause and approving another attempt, stop the supervisor, move only the matching defer receipt to a private archive, then resume it. Preparation errors yield both slots to other reports for one minute. A missing route holds the report until configuration changes.
Inspect the private store's `arrival-*.json` for the report, commit, base, tree, reviewer attempts and result.
A blocker takes the existing bounded repair path before creating a branch or pull request. A pass still requires a match on the freshly fetched integration and all existing external checks.
Moving main invalidates the review. Installation already in flight retains its fence and recovery path.
