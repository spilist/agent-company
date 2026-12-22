A newly relieved main can launch, follow, merge and install a task in `spilist/agent-company` from the primary checkout.
For public ac work, read the controller’s `seat.automatic_queue` in the task view.
With `true` the queue owns the PR. With `false` the worker publishes its own PR.
If the field is missing or invalid, keep the commit local and report with `ac:outside-queue` for main to confirm the route unless main explicitly directed a queue handoff for this task.
Local queue settings cannot establish the controller’s choice.
Use one main and one checkout for all merges and installations, including after relief.
The [automatic queue](#automatic-queue-handoff) is off by default.

## Start or resume

Complete the [development setup](Development.md#setup) once before starting workers.
Use Git, jq and an authenticated gh with access to the repository and Actions.
While workers link to the primary checkout, avoid running `cargo xtask bootstrap` or `cargo xtask web-bootstrap` there because both replace its installed packages.
For captures that need new dependencies, use `AC_LOOK_WEB_DIR` with a separately prepared slot's web directory.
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
```

If recovering while the controller is down, stop here and continue at **Recover the first switch** with the saved recovery directory.
For normal operation, check the live board and any holds.

```sh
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

## Workspace delivery

Keep wiki manuscripts, collections of the commander's words, private observations and raw evidence inside the workspace.
Deliver Markdown in a task comment or a [wiki proposal](<../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>).
For larger material an authorized operator can retain a file in the store and give its evidence name and digest on the thread.
A worker's local request files disappear when the slot is released.
Check that the consumer can retrieve the content from the workspace.

For workspace-only work, skip the branch, commit, push, PR, repository checks and landing.
Record the workspace reference and observation in the report, omit the commit on reports and waits, and record the gate as `not_run` with the reason.
A delivered draft counts as work.
Keep the independent content review.
For mixed work, deliver private material here and use [worker publication](#worker-publication) only for the public changes.

A report or assessment can supersede an in-progress proposal.
After acceptance a participant reads the latest thread basis, proposes the settled Markdown and obtains the required reviews and dispositions.
The scoped publisher uses `publish` with the proposal ID and digest and checks in `workspace show` that the resulting publication is current and the obligation has cleared.

## PR friction

For manual and queued PRs, before reporting, leave one optional private task comment per cause.
Start its body with `ac:friction:<cause>` followed by a space, the step, observed cost or failure and a reproducible check or evidence reference.
Reuse a short cause from the [daily retro](../web/Workspace.md#daily-retro), using up to 48 lowercase ASCII letters, digits or hyphens.
For example, `ac:friction:cache-wait Compare job end with the last required step. Four runs spent 185 seconds saving the cache.`
Use `ac:friction:none <step checked>` for an observed smooth run. Omission means unknown.
Keep secrets out of both places. Only the fixed prompt goes into the public PR.
A report may cite the comment ID. Never copy the observation into a repair or replacement PR.
For friction first seen after reporting, the author or main adds the same kind of comment to the original task, even after closure.

## Automatic queue handoff

Use only for a public ac change when the task view shows `seat.automatic_queue` true or main explicitly directs this handoff for an unknown route.
Workers still use a local [handoff branch](#worker-publication), a public identity, the full gate, both critiques and the privacy inspection under **Worker publication**.
Run `git fetch origin main` and `cargo run --quiet --locked -- docs public "$(git rev-parse HEAD)"`.
A gate-failed ac report with one `ac:queue` row shows `Gate failed · not queued` on its Board row with the observation, and the supervisor posts one main repair comment per task and commit asking for a same-tree verification rerun; the unchanged resume loop restarts the worker from that trigger, capped at one automatic retry per commit. Before reporting, the worker pushes only its handoff branch so another machine can continue the commit after rejection or reassignment; the queue and resumed workers fetch missing commits from those branches. A failed integration Verify run first reruns its failed jobs once on the same tree; the queue remembers the run and attempt it asked for, waits while CI still shows that attempt and never asks twice, even after an error, gives a rebuilt integration its own rerun, counts a rerun unseen after half an hour as spent, and posts the repair only then, saying what became of the rerun. A repair that no worker resumes within five minutes reopens the task for any member: the supervisor returns its conversation to main and records main's rejection naming the request and the checkpoint commit. Pull requests, merge and external review remain with the queue.
Leave the clean branch in the shared repository and report that full commit with a passing gate.
The supervisor owns the integration push, PR and external review.
Skip the manual publication steps, including the worker receipt.
Include exactly one additional evidence row in the report.

```json
{"reference":"ac:queue","observation":"routine"}
```

Use `decision` instead of `routine` for motion, interactions, states or data outside the twelve stills, other visible effects or a judgment the requirements do not settle.
Explain how to exercise them and supply the relevant evidence on the task.
When uncertain use `decision`.
`decision` asks for a recorded choice. Main makes it or asks the commander, as under [Who decides](#who-decides). Report and stop; do not wait for the commander.
Never include the row for private work or when publication is forbidden.
A recorded report without this handoff stays outside the queue, including PRs opened before activation.
While the queue is enabled, the server refuses an ac report with a passing gate and a full commit that has neither a valid row nor exactly one `{"reference":"ac:outside-queue","observation":"<why>"}` row; nothing is recorded, the take stays open and the corrected request can reuse its key.
Use the `ac:outside-queue` row for intended manual, private or unapproved delivery, never both rows; a report with both is refused whether or not the queue is enabled.
The receipt's `result.handoff.status` says `handoff_recorded`, `outside_queue`, `not_queued` or `not_applicable`.
Main's report notice names the same state before the summary.
For every `not_queued` report, read `result.handoff.next` or the same instruction in the notice.
A report with a commit whose gate is omitted or unrun and that has no handoff row requires main to return the task for verification and resubmission.
A report without a commit and without an `ac:queue` row, such as a [workspace delivery](#workspace-delivery), is `not_applicable` or keeps its declared `outside_queue` hold and asks for no verification; main returns it only if the task required a repository change.
An `ac:queue` row without a commit is `not_queued`.
For a failed gate with a commit and a single queue row, check for the same-commit retry before returning the task.
An unpassed report with a commit and one `ac:outside-queue` row keeps the declared reason and adds `unpassed` and `next`.
Main can return the task or decide manual delivery while respecting the hold.
With duplicate `ac:queue` rows, an unpassed report is accepted as `not_queued`. The receipt and notice name both problems and explain that main must return the task for correction because automatic retry requires a single row.
A recorded handoff is not yet a queue result; follow the task for it.
If an authorized handoff was missed, the consumer can return the current report with the specific gap and request fresh verification from its checkpoint.
A later comment cannot enroll an existing report.

### Enable for the first run

To opt into [independent arrival review](../crates/ac-cli/src/workspace/landing/Provider.md#arrival-review-for-the-managed-ac-queue), configure a separate systemd drop-in.
The first-run block requires a settings file without queue variables.
Only main enables this after installing a version containing the queue.
Use one trusted local checkout shared with workers and one writer to main.
Finish manual landings first and resolve existing holds, reservations and old provider attempts.
Ensure the service can run Git, authenticated gh, Cargo, Node, npm and the user service manager with its configured PATH.
Queue only trusted changes since the service builds both revisions locally for web comparisons.
Prepare the [browser dependencies](Development.md#looking-at-the-installed-build) in the primary checkout or set `AC_LOOK_WEB_DIR` in the service environment to a trusted driver directory.
Confirm the repository's external reviewer covers ready PRs from `ac-report-*` branches.
The [provider](../crates/ac-cli/src/workspace/landing/Provider.md) has only been exercised against doubles for GitHub and systemd.
Run **Start or resume** through the board check in the primary checkout.
Use absolute checkout and key paths containing only ASCII letters, digits, slash, dot, underscore and hyphen.
The settings file must load as plain assignments in both Bash and the service manager.
For the standard service file and settings, use this Bash block once.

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

On any error stop and inspect the settings and service before proceeding.
After success repeat **Start or resume** through the board check to export the new settings in the launcher shell.
Start one trusted routine worker with the exported settings.
Check its prompt names the automatic queue handoff.
New shells must repeat **Start or resume** so the worker launcher sees the same settings.
Never run manual land or install alongside the queue.

```sh
journalctl --user -u agent-company-workspace.service -f
```

The supervisor publishes and checks up to two integrations at once, each on the current base, and merges one at a time.
One that fails frees only its own lane, after the single rerun of its failed jobs. A merge or installation in flight pauses the other lane.
Once that installation finishes, the other report is integrated, checked and reviewed again on the new main. No earlier approval carries over.
When main records a blocker, or main moves past an integration, the queue asks GitHub to cancel its Verify run and frees the lane without waiting for the run or its external review. The lane stays held while GitHub refuses the request, has not listed the run yet, or has not shown a rerun the queue asked for. The hold log names which.
The same applies to a report withdrawn during Verify.
A report withdrawn before its PR was seen is checked against GitHub on every pass. If its PR is listed, its run is stopped first. If no PR was ever requested, the lane is free at once. If a requested PR is still not listed after half an hour, the lane is freed and its `landing-github-pr-create-*` file stays for inspection.
Set `AC_LANDING_LANES=1` in the service settings to claim one lane at a time. Do this and let the queue drain to one before installing a version older than the two-lane queue, which stops on a second lane.
Before that installation, also move aside any `landing-github-pr-create-*` file whose report was withdrawn and whose lane is already free. The older version reads such a file as a merge in progress.
After a changed check, a recorded screen outcome, a changed installation fence or a clean finish, it can make [one immediate follow-up](<design/reviews/Serial Landing.md#resuming-after-progress>).
The follow-up selects work again under a new lock. Pending CI and uncertain results keep the usual polling interval.
During Verify, main can judge a complete external review. A pass keeps the lane, a blocker frees it.
After a pass on a decision report, check both old and new paths for [screen inputs](#decision-and-merge).
If no comparison is needed and the evidence is complete, record the [separate installation choice](#who-decides) for that integration now.
Waiting for the installation notice can yield the turn and cost a new integration if another report advances main.
The queue checks the changed files and the current review again after Verify succeeds. A new reply invalidates the earlier judgment.
A report waiting on an installation choice or repair yields its publication lane to the next report.
A [completed external review](<design/reviews/Review Wait Investigation.md>) also yields after successful verification when its discussion is stable and main has made no decision.
While it waits, a new pass or blocker naming other evidence makes the queue read the discussion once more. It counts only if it names what was read; otherwise the report waits again.
A decision recorded during that read still counts as new. An edited decision or an unknown never starts a read.
An explicit unknown verdict, an incomplete external review, an uncertain publication or a run, merge or installation in flight keeps the lane.
Each move of main costs at most one new publication per stranded lane. Main's verdict on a superseded integration is not awaited, but a blocker already recorded on it still sends the report to repair. A superseded PR that was merged keeps the lane for reconciliation. One closed without merging frees it after its run is stopped.
A pre-upgrade publisher without a recorded integration identity requires reconciliation before the queue can publish again.
A pending decision waits on the base its integration was built on, and other reports are checked while it waits.
Once main is known to have moved past that base, a report whose only blocker is main's missing choice is integrated again on the current base, and no earlier approval carries over to it.
A stale report re-enters only while no other report awaits main's choice on the current base, so at most one re-entered report awaits that choice per base; each re-entry leaves a superseded PR.
A choice recorded after main moved past its integration costs its own new integration, as before.
A commander hold or unanswered commander question, any recorded refusal, a pending question or an unknown base keeps the original wait.
An unanswered commander question on the old head therefore needs the commander's answer or withdrawal before a new integration is asked about.
The queue knows main only from the primary checkout's last fetch, so a move made outside the queue is noticed at its next publication; until then a decision parked on the old base keeps waiting.
An unreadable fetched main keeps every such wait and appears in the logged holds.
A ready report goes first.
An explicit installation choice for the latest report with a current review and base gets one recheck before new reports.
For the first 90 seconds after a still-current installation request to main, only fresh starts yield.
Main opening its own grounded question for that report and head preserves the original deadline. Only a valid answer can grant approval.
The queue reuses the original notice time across restarts. A missing, invalid or future timestamp grants no wait.
This gives main time to inspect the comparison without starting another Verify that can invalidate it. No approval is inferred.
Within each group a new or replacement report joins in journal order.
A claim moves that report behind all current waiters and ahead of later arrivals.
Resuming a publication after restart keeps its position. Reports without a saved position start at their original delivery.
Claiming the recheck consumes the saved decision snapshot.
The supervisor repeats verification, review and approval checks under the installation fence.
Watch the task conversation and the journal for the integrated PR number and head.
Check that the PR head has current main and the report commit as parents.
The queue sends main a report notice for the integration.
[Record the review decision](#review-decision) on that head and base.
Check the Verify tree stamp against the integration tree.
For [screen inputs](#decision-and-merge) the queue fetches the PR merge after green Verify and either a complete Ready review or the [queue silence interval](#queue-silence-interval).
It checks the merge ID, parents and tree before using the same comparison as `worker screens`.
Screen comparison is evidence, not a landing gate. If both builds can be captured, the queue keeps the before/after photographs and difference sheets. If the capture environment fails, it records `capture unavailable` with the failing stage and continues to the ordinary installation decision; absence is not treated as identical pixels. A completed side remains beside that record when the later side fails, without being presented as a finished comparison; an authoritative unavailable record names that obligation with `"retained":"before"`, and the field and directory must agree. A confirmed product observation outranks later browser unavailability, so an unavailable retry cannot erase why the product failed. That retry publishes no record, so a later pass captures again and a good capture clears the observation. The installation decision and board retain the outcome. For failed build, checkout or browser commands, read the named local log under `.git/ac-screen-logs/` on the capture host; it names the file that keeps the command output in the private host-output directory. Keep command output off the board and out of comments, even if writing the log fails. The next pass checks Verify and review again, reopens the private photographs and validates every photograph and binding before installation.
With identical stills and a clear routine report, the queue continues through installation on its own.
For changed pixels, inspect the directory named in the hold and use the difference sheets and question from **Decision and merge**.
Start with `trial` set to the directory's merge ID and `head` set to the integrated PR head.
Skip the manual fetch and capture.
Identical stills cannot establish how a tap behaves or how a transition looks.
A `decision` handoff still requires a recorded choice even with no pixel changes.
Include the exercised states and observations in the grounds.
Main records its own choice or asks the commander as under [Who decides](#who-decides), and the queue rechecks the exact `Install <integrated head>` answer.
A choice that stops being clear after the merge leaves the change merged and uninstalled until it is resolved.
Stop before the manual `worker land` command.

Inspect `.git/ac-landing-pending` for both heads, base, tree, receipt and screen evidence.
If the discussion changes before launch, the queue requests a fresh main decision after Verify passes on the merge.
Read the new discussion and record the decision on the same report using the new notice.
Keep the original merge hold in place.
The installer reservation records the receipt used for launch, so later replies cannot change the installation evidence or trigger another launch.
Watch Verify on the actual merge and then `$STORE/landing-install.json` for the unit name.
Check `systemctl --user status "$unit"`, the live board, the installed revision and the task’s installation comment.
When the unit fails, the queue reports it as failed and posts one notice on the task with the failing step, its exit status and a fixed word for the kind of failure (missing file, permission, disk, memory, network) when known; the diagnostic text itself stays on the host. A failure outside the installer's child processes names the upgrade phase (checks, clearing the stage, install, cleanup); when no step was recorded, the notice carries the unit's exit status.
Use the journalctl command in the notice on the install host to read the diagnostic. Raw output and checkout paths stay on that host.
It starts the same unit again for the same merge, for at most two failed runs.
Before each start request it records the failed run and the request in the reservation, so a lost reply or a service restart never spends a second rerun on one failure, and a repeated request leaves a rerun that already began alone.
After the last rerun, or three requests that never started the unit, the report stays held and the queue posts a second notice; nothing clears that hold by hand.
Then run only the install block of [Install the held merge](#install-the-held-merge) for the same merge, not its cleanup, and do not start it while a rerun is running.
The queue confirms that install once `runtime/current/revision` names the merge, `runtime/upgrade-pending` is gone and the unit is not running, then removes its own holds, finishes the report and moves to the next.
Inspect installed captures and assess as under **Install the held merge**.
The queue removes its own holds on confirmation and may start the next report before assessment.
Only after assessment remove the local worker branch and comparison folder.
The queue closes a superseded integration PR itself once its report's commit is on the fetched main, under [Superseded integrations](#superseded-integrations).

### Hold or disable

The service logs the current set of holds when it changes.
Polling continues and a restart logs the current hold again.
A capture build or browser failure records `capture unavailable` and lets the report continue. A stale merge, damaged record, product observation or mismatched retained side still stops that attempt.
Each automatic Cargo or npm step has fifteen minutes and each browser run has five minutes.
An unavailable capture is recorded and does not hold the report. A temporary shortage of comparison slots records nothing and holds the report until a slot is free. Inspect failed or interrupted comparisons as under **Decision and merge**, including the four-running-comparison limit and any abandoned staging directory.
Pause the queue before manual recovery with `ac worker screens` on the exact trusted trial.
The queue never replaces an existing comparison.

When a decision clears, the queue checks the current base before proceeding.
A fresh main before reservation produces a fresh integration and invalidates old review and approval.
Use the new head for any required decision.
Only a Git conflict or outstanding review blocker before reservation uses the existing bounded repair path.
A conflict can precede creation of a PR.
When automatic worker resume is enabled, watch for the repair comment and restart from the reported commit.
Otherwise the supervisor reopens the task five minutes after the request by main's rejection with the evidence and full checkpoint, and the next member starts from that commit.
Resolve against current main from that checkpoint, verify and repeat the queue handoff.
Leave an uncertain merge with main even if a later review blocks it.
Main investigates failed checks and missing evidence on the integrated PR.
For an uncertain PR creation inspect the corresponding `landing-github-pr-create-*` file in the store and the remote branch before any retry.
On a lost merge reply the queue only reads back the held PR.
A mismatched merge, older push, red marker, unknown unit or failed unit cannot release the queue; only the reserved merge installed by the unit or by hand can.
Follow **Installation and recovery** for investigation.
Preserve the holds across service restarts.
GitHub can only condition the request on the head, so an outside writer during the request can require manual reconciliation.
After a confirmed rejection clear the pending file only once no merge is outstanding.
After confirmed installation and a recorded done result, remove any leftover matching reservation and hold if cleanup was interrupted.

### Superseded integrations

Each new base gives a report a new integration PR, so the earlier ones stay open behind it.
After its reports were stepped, the queue reads the open PRs whenever the fetched main or its set of waiting reports changed.
It closes a PR only when all of these hold:

- The branch name, both parents and the rebuilt integration commit match a report of this workspace on that base.
- The report's commit is an ancestor of the fetched main.
- The queue is done with that report: it is installed, or it is no longer the latest report of an unfinished task, and no fence or merge hold names it.

The queue reads the PR once more, then one request closes it and appends the reason to its description. The second read requires the PR to still be open with the same head and to still pass `pull_target` for this repository's main, so a PR retargeted to another branch is not closed. That narrows the stale read window; it is not an atomic conditional closure, and an outside edit between the read and the request can still be overwritten. The branch and the review trail stay.
A PR whose commit is not on main is never closed: it may still wait for a decision or a repair.
Nothing is read beside a merge hold, an installation or a red main.
A sweep reads at most 500 open PRs and closes at most ten, and the next pass continues. A failed read or closure is tried again after ten minutes.

The hold log names each PR the queue left open and why, as of the last sweep; a named task that changes phase starts another sweep.
A PR of a report still waiting in the queue is not named.
An accepted or cancelled task whose commit never reached main was abandoned or landed as another commit. Match the task before closing that PR by hand.
A PR the queue cannot identify, such as one whose head it cannot rebuild, also stays with main.

Run `"$AC" worker integrations "$STORE"` in the primary checkout to read the current judgement for every open integration.
It closes and fetches nothing. Rebuilding an integration writes only unreferenced Git objects.
A PR it shows as `close` over several passes means the closure keeps failing, and the hold log says why.
With `--check` it prints one line and exits 1 when a PR is left for main to close or to identify, or when more than 500 are open, which is the form a [standing condition](../web/Workspace.md#show-standing-conditions) check needs:

```json
{"subject": "Integration PR lifecycle", "command": ["sh", "-c", "cd CHECKOUT && exec ac worker integrations STORE --check"], "notify_main_if_unowned": true}
```

Replace `CHECKOUT` and `STORE` with the primary checkout and the store on that host.

To pause the queue, remove the six settings added above and restart the service.
An already launched installer runs independently, so wait for its result before making changes to the checkout or switching workflows.
Keep the same main and resume with the same settings to reconcile held effects.
For normal shutdown drain the queue before removing the settings.

```sh
sed -i '/^AC_LANDING_/d' "$AC_SETTINGS"
unset AC_LANDING_PROVIDER AC_LANDING_GITHUB_REPO AC_LANDING_GITHUB_SLUG \
  AC_LANDING_GITHUB_CHECKOUT AC_LANDING_MANAGED_INSTALL AC_LANDING_KEY
systemctl --user restart agent-company-workspace.service
```

## Worker publication

Before every push, review the branch name, author identity, outgoing commits, attachments and PR text for private names, addresses, internal paths, quotations and screenshots.
Use a public-safe Git identity.
The [public check](<../crates/ac-cli/src/docs/Document Contract.md#public-repository>) cannot recognize arbitrary quotations or personal names, inspect images, or review PR text.

The hook checks all pushed commit IDs again.
If refused, preserve workspace content privately, start a clean branch from current main and carry over only public edits.
Deleting the draft in a subsequent commit leaves the earlier version in history.
Leave already published history intact and tell main privately about any incident.

For public ac changes with `seat.automatic_queue` false, the worker has permission for its own branch, PR and review replies unless the task restricts publication.
Main alone merges and installs.
Keep the tracking ref for main current and check the full commit ID before each push, even with custom hooks.
Use the checks in `.agents/skills/member/SKILL.md`, a clean handoff branch and a PR description in `.worker/pr.md` following `.github/PULL_REQUEST_TEMPLATE.md`.
Use the executable from the worker prompt as `AC` and the `handoff` your take receipt names as `HANDOFF`.
The handoff branch is `worker/NAME@TASK` for session name NAME and task ID TASK, or a digest form when that pair has an uppercase letter or Git cannot name it.
Members sharing a session name, such as cron members of one machine, always hold different tasks, so each pushes its own branch.
A report commit must equal the handoff branch tip; the session-wide `worker/NAME` counts only while the task's handoff branch does not exist.
Never move a branch another member pushed.
If the installed CLI predates `worker review`, run `cargo build --locked` and use `target/debug/ac` for the review check.
Check that origin has one fetch and push URL for this repository.
Run from the worker checkout in Bash.

```sh
set -euo pipefail
repo=spilist/agent-company
branch=$(git branch --show-current)
test "$branch" = "$HANDOFF"
test -z "$(git status --porcelain)"
head=$(git rev-parse HEAD)
cargo run --quiet --locked -- docs public "$head"
git push origin "$head:refs/heads/$branch"
gh pr create --repo "$repo" --base main --head "$branch" \
  --title "$(git log -1 --format=%s)" --body-file .worker/pr.md
```

After a lost response inspect `git ls-remote origin "refs/heads/$branch"` and `gh pr list --repo "$repo" --head "$branch" --state all` before retrying.
Reuse the open PR for fixes.
With its number as `PR`, run the following check on each new head.

```sh
head=$(git rev-parse HEAD)
deadline=$((SECONDS + 900))
while true; do
  if "$AC" worker review "$PR" "$head" > .worker/review.json 2>.worker/review.err; then
    cat .worker/review.json
    break
  fi
  cat .worker/review.err >&2
  if ! grep -q 'No complete Independent review' .worker/review.err || (( SECONDS + 30 > deadline )); then break; fi
  sleep 30
done
```

The loop waits up to 15 minutes for a complete review.
Ready means the reviewer finished writing. Read the full body and subsequent comments before reporting.
Only a successful check produces evidence.
The command reads the latest complete Ready review for that full head and current base from the repository's reviewer account (`spilist`).
This account also publishes PRs, so main must check provenance and the substance of answers during review.
Treat a missing review, timeout or read failure as unknown.
For each blocking finding regardless of wording or formatting, fix and push a new commit or give evidence in a PR author comment created after the latest review edit, one numbered answer per line.

```sh
gh pr comment "$PR" --repo "$repo" --body-file .worker/answers.md
```

For example, `External answered: #1 The linked test exercises the stopped path and verifies zero writes.`
Only use an answer that the evidence supports.
Repeat the check and append its successful JSON object unchanged to the report evidence.
The receipt identifies the PR comment, reviewed head, base, review text digest and discussion digest.
Report the blocker count and answers separately after reading them.
A successful receipt only establishes which discussion to judge.
Use `wait` with the commit on a real block, including unavailable publication or review, and give main the PR and missing evidence.
An older report without this evidence needs a new worker report.

## Repair after release

This section applies to manual publication.

If only the base moved, first check whether the reporting main can [supply a fresh receipt](#decision-and-merge).
For other cases of a failed check, conflict, changed base or stale review, the consumer uses `ac workspace describe assess` and `ac workspace apply` with verdict `reject`, the latest report ID, current expectation, summary and evidence identifying the fault, full checkpoint commit and PR.
For a worker that used `wait`, first observe its resume condition, such as the missing review arriving.
If still waiting after release, main uses `ac workspace describe revise` and `apply` with the existing title, requirements, consumer and a reason identifying the checkpoint.
Check the task is ready.
Use a fresh worker name and include the recovery instructions on the task thread before starting it.

Manual start uses the current checkout head.
The replacement worker reads the prior report and begins with `git switch -C "$HANDOFF" "$CHECKPOINT"` using that full commit, fetching the old PR branch first if needed.
The checkpoint is that branch's reported tip, so the replacement's commits push to it fast-forward.
When Git refuses because another worktree still has the branch checked out, that worktree's slot is not released; report a `wait` naming it rather than moving the branch.
For a conflict or changed base, fetch main and merge it into this new branch.
Resolve conflicts, run `cargo xtask generate` if needed and repeat verification and publication.
When only review was missing and the exact commit is unchanged, recover the review on the original PR and report its evidence.
For changed work use a fresh PR and report, then main closes the superseded PR after confirming the replacement contains the work.

## Queue silence interval

Only the serial AC queue can request internal review after twenty minutes of observed external silence.
After Verify, the controller samples issue comments, pull reviews and inline comments.
All three must be empty at the start and on each recheck. A failed discussion read or any entry clears the sample.
A complete external review takes its usual path. Other entries keep the queue waiting.
The controller uses monotonic time on the same Linux boot for the same repository, task, report, source commit, PR, head and base.
It keeps the first sample under `.git/ac-review-wait-*`. Losing the sample starts the interval again.
A poll that finds the integration's Verify pending again clears the sample, so a rerun seen pending by a poll restarts the interval.
The receipt binds the monotonic start to the boot and revision so a repeated UTC timestamp cannot restore an old decision.
The timer starts at observation, regardless of PR age. It never authorizes a merge.

When the notice says “Internal review required after external silence”, save its exact evidence as below.
Check all three GitHub channels and obtain two independent reviews of that integration, including the diff against the named base.
Read both, check their scope, resolve every finding and retain each result under a distinct reference.
Main attests to their independence and contents. The controller checks the two references for presence and distinctness after trimming.
For this pass only, replace the inner jq object below with
`{review:.,verdict:$verdict,internal_passes:[$first,$second]}` and supply `--arg first "$FIRST" --arg second "$SECOND"`.
Use the ordinary blocker or unknown record if needed.
Review checks run again before merge and installation. A late entry invalidates the silence receipt.
Keep the separate installation decision and screen checks. Manual land and worker review still require the external review.

## Review decision

Main judges the external review independently of the worker and any installation approval.
For a manual PR use the report receipt. For the queue use the receipt in the main notice for the integration.
Save that exact JSON evidence object as `review.json` outside the checkout.
For an external review, read the linked review and all later issue comments, checking authors, edit times, each finding and whether the evidence answers it.
Independently check the diff against the task requirements, tests and worker evidence on that revision.
For an external review on ac, compare `"$AC" worker review "$PR" "$head"` with the saved object before and after reading.
If anything differs, start again from the new evidence.
Never attach a previous judgment to newly collected evidence.
Choose `pass` only if every blocking concern is resolved, `blocker` for unresolved findings and `unknown` for uncertainty.
Main makes this call without asking the commander.

Set `REPORT` to the report ID, `VERDICT` to that choice and `REQUEST` to a fresh key.
Use a new file outside the checkout for `FILE`.

```sh
jq -e --arg key "$REQUEST" --arg task "$TASK" --arg report "$REPORT" --arg verdict "$VERDICT" '
  {key:$key,command:{operation:"comment",thread:$task,report:$report,landing_review:true,
    body:({review:.,verdict:$verdict}|tojson)}}' review.json > "$FILE"
"$AC" workspace apply "$ENDPOINT" "$KEY" "$FILE"
```

The latest report-bound `landing_review` comment written as main controls this decision across handoff.
Use a new comment for corrections. Amendments, unrelated text in that slot and stale evidence hold the merge.
Ordinary report replies remain conversation. Only review records carry the flag, so a verdict cannot answer a pending commander question.
The queue sends a new notice when the evidence changes.
A manual attempt with no current decision prints the evidence needed.
Before launching installation the queue checks the recorded decision again. A later blocker keeps the hold until main resolves it.

## Decision and merge

Before forwarding a result, requesting an install decision or merging, main compares the latest report, change and independent verdicts with the original request and its corrections.
Check that the plan's counterexample tests those words and that the existing implementation was reused or shown inadequate.
Reject a contradiction, needless duplicate or missing technical observation before it reaches the commander.
Keep judgments reserved to the commander open for the decision below.
Keep the task in `reported` through installation.
Use the report's PR number as `PR`.
Resolve any open questions on or affecting the task first.
Asking a new question replaces the open question on that thread, except that only a question for the commander can replace the commander's question; `alongside` (`--alongside`) adds a current question without replacing existing ones.
Check both current and previous filenames.
The workspace builds from `web/` and imports shared components, styles and viewport logic from `vendor/overlord/web/`.
Skip Markdown documentation (`.md`) in either tree and workspace tests under `web/tests/` when selecting inputs for automatic comparison.
The [browser import boundary](../web/.rev-dep.config.json) keeps tests out of the product, and the [capture script](../web/playwright.config.ts) runs independently of the test fixtures.
Revisit this exclusion if either starts consuming tests. Verify and review still apply.
For any other file in or moved out of either tree, compare the screens **before asking**.
Main can also use the same comparison for effects outside those directories.

```sh
gh pr checks "$PR" --watch
head=$("$AC" workspace show "$ENDPOINT" "$KEY" | jq -er --arg t "$TASK" \
  '.journal.tasks[] | select(.id==$t and .state.phase=="reported") | .reports[-1].commit')
pictures=()
MODE=routine
```

For a comparison, inspect the changes first.
The command runs both revisions' Rust and web builds locally, so only run it on trusted code.
It builds both revisions in a private clone under `.git/ac-screen-work`, separate from the published evidence under `.git/ac-screens`, so it needs no free work slot, and removes the builds when it finishes or fails.
Cargo also reads the primary checkout's `.cargo/config.toml` for these builds, so keep it at the committed version.
An interrupted run can leave that private build directory, with its builds of about 2 GB. Confirm that no Cargo, npm or browser process still runs under the named `.git/ac-screen-work` directory before you remove it; do not remove published evidence from `.git/ac-screens`.
The command stops at four running comparisons to bound the disk each build needs and never replaces existing photographs.
A completed comparison keeps only its evidence, so a decision or install still waiting on it does not block the next one.
After assessment, remove completed evidence as described below.
Use the primary checkout with the [browser dependencies](Development.md#looking-at-the-installed-build) and the same trusted capture driver for both builds.

```sh
git fetch origin "refs/pull/$PR/merge"
trial=$(git rev-parse FETCH_HEAD)
test "$(git rev-parse "$trial^2")" = "$head"
test "$(git rev-parse "$trial^1")" = "$(gh api "repos/spilist/agent-company/pulls/$PR" --jq .base.sha)"
"$AC" worker screens "$trial"
dir=".git/ac-screens/$trial"
if jq -e '.outcome == "capture unavailable"' "$dir/screens.json" >/dev/null; then
  jq '{outcome, reason}' "$dir/screens.json"
  MODE=decision
else
  jq '{outcome, changes: [.photos[] | select(.changed_pixels > 0)]}' "$dir/screens.json"
  while read -r file; do
    pictures+=(--image-file "$dir/$file")
    MODE=decision
  done < <(jq -r '.images[].file' "$dir/screens.json")
fi
```

The [comparison](<design/reviews/Manual Landing.md#screen-comparison>) uses a single sample workspace, a sample repository and still images with motion disabled.
When the browser or build environment prevents capture, `worker screens` records `capture unavailable` and the error reason instead. A missing, damaged or differently bound record still stops because it establishes neither captured evidence nor why capture was unavailable. The record may contain `"retained":"before"` only when that complete, bound side is present; a directory without the field is likewise inconsistent. Installed-workspace checks fully decode every PNG rather than trusting its dimensions header. The browser captures run in an owned process group recorded by the capture wrapper, so a timed-out driver cannot leave Chromium behind.
For that outcome, explain the reason in `GROUNDS`, use `MODE=decision`, and do not add screenshot arguments; the ordinary choice below still decides whether installation continues.
For a completed photographic comparison, inspect the photographs and both rule reports.
A confirmed candidate server exit blocks installation, whether it happens before readiness or before the driver finishes.
A baseline exit, a launcher failure or an unconfirmed readiness timeout leaves capture unavailable.
A driver that exits successfully without starting capture, leaving neither a completion marker nor measurements, is environment downtime and records `capture unavailable`; one that marks completion or writes measurements and yields no usable result is invalid. A failed candidate rule blocks installation and names the rule even when baseline capture fails. A baseline rule failure alone is recorded and allows comparison. [measure](<../crates/ac-cli/src/workspace/landing/screens.rs#measure>) applies the candidate check both when saving and when reading back saved evidence, so a failed candidate cannot be recorded or reused. A fixture capture reports its failed rules without printing its staging folder as a final `Captured into` directory; a standalone look still prints its capture folder.
For `no visible change` across all twelve pairs, skip the question unless a separate judgment is needed.
A difference at either width requires a decision.
In `GROUNDS`, identify the affected screens and explain the sheets in order.
Put the legend before the first image so it is visible before choosing.
Each column shows the current screen at the top, the proposed screen in the middle and a separate change map at the bottom.
Red appears only on the map. It marks changed pixels plus three pixels around them for visibility.
A small text shift can light up a whole line. Describe the actual effect on reading or interaction.
When both widths differ, the phone is on the left.
Only changed widths appear.
Include further images as needed for other states, up to eight images in all.

Use `MODE=decision` for any other visible effect or judgment the change needs, including motion, interactions, data outside the sample and changes outside the web tree.
For these effects, when captures are available, add the relevant pictures with `pictures+=(--image-file "$BEFORE" --image-file "$AFTER")`.
When `MODE=decision`, supply the grounds on the report's task conversation and supply pictures only when the effect has available captures; unavailable capture does not require fabricated pictures.

### Who decides

Main decides a routine installation within the task's scope itself and records why.
Ask the commander only for a judgment the commander reserved, a change of scope or a case main cannot settle, and never answer that question yourself.
The commander's own work (external console or service settings, login, key registration, or a reserved choice) is a board decision opened when main says it, not a terminal sentence: use the first-class decisions API (`ac workspace ask` on CLI, MCP `ask`, or the web card) with exact `--step` entries and the pressable option `했다`. Add `--alongside` when other decisions may be open on that conversation so the new decision does not replace an existing open question; MCP `ask` does this for new questions. A vault secret is referenced with `--secret SLUG DESTINATION NAME` and revealed once on the web, never copied into a question, comment or journal. When [Decisions sending](../crates/ac-cli/src/decisions/Contract.md) is on (it is off after installation), main's Stop hook judges the main turn against open commander questions with the OpenAI Decisions API (`gpt-6-luna`, key in vault `ac decisions` as `OPENAI_API_KEY` via the shared `ac_cli::decisions` adapter) and blocks an uncovered commander action; automatic queue handoff reports `decision`. Do not push routine review or installation choices to the commander.
Never infer importance from the number of changed pixels or from wording; judge the change against the original request.
The installation choice is separate from the [review decision](#review-decision).

For main's own choice set `RESPONDENT="$ME"`; to ask the commander set `RESPONDENT=commander`.
In `GROUNDS`, say what was checked and why the change is routine or why the commander must decide. The decision history shows these grounds.
Save the question receipt in a new file `ASK` outside the checkout.

```sh
AC_WORKSPACE_ENDPOINT="$ENDPOINT" AC_SESSION_CREDENTIAL="$KEY" \
  "$AC" workspace ask "$TASK" "Install this change?" --grounds-file "$GROUNDS" \
  "${pictures[@]}" --option "Install $head" --option "Hold" --respondent "$RESPONDENT" > "$ASK"
```

For main's own choice, set `CHOICE` to `Install $head` or `Hold`, `REQUEST` to a fresh key and `FILE` to a new file outside the checkout.
Answer from the same session using the receipt's [response basis](<../crates/ac-cli/src/workspace/Workspace Contract.md>) to avoid reading the entire workspace again.
If the subject changed, read the new evidence and decide again.

```sh
jq -e --arg me "$ME" --arg key "$REQUEST" --arg t "$TASK" --arg choice "$CHOICE" '
  select(.actor==$me) | .result |
  select(.thread==$t and .actor==$me and .respondent==$me and .response_basis and (.options|index($choice))) |
  {key:$key,command:{operation:"answer",thread:$t,question:.id,basis:.response_basis,body:$choice}}' "$ASK" > "$FILE" &&
  "$AC" workspace apply "$ENDPOINT" "$KEY" "$FILE"
```

Land counts main's choice only when all of these hold:

- The same session asked and answered, and the server recorded both as written by main (`main_at_write`). A choice written as main survives relief. An answer written after relief does not count.
- The question has grounds and offers exactly `Install <head>` for this report and head. The answer is exactly that option, and the question carries every difference image.
- No commander message appeared in the task conversation after main's question. Read any such message, and later commander messages elsewhere, and decide again.
- No commander hold applies. A commander's choice on this report always wins. A commander's `Hold` or other refusal on any report of the task stands until the commander approves. Main also cannot decide while a commander question on this report is unanswered and was not settled by the commander, for example one withdrawn by main or replaced by a commander question that does not offer the same report's exact install option, or while any related commander question remains unanswered without a withdrawal.
- Commander questions on an older report that were withdrawn do not block main. Unanswered ones, even if stale, still block. An earlier commander approval of another head neither carries over nor blocks main.

Main's own question cannot replace a commander's question in the conversation, whether it is open or answered.
To clear a hold or an unsettled commander question, ask the commander `Install <head>` on this report.
Any commander answer other than the exact install option counts as a refusal until the commander approves.

For a question to the commander, wait for the commander's affirmative choice on that report.
A direct answer must be exactly `Install <head>`.
Main can also [record a commander comment](../web/Workspace.md#reply-from-a-delegated-cli) choosing that option.
For a reported task offering just `Install <head>` and `Hold`, main judges the original comment in context and records why it directs installation of that version.
No phrase automatically approves a version.
The recorded choice must still match the exact head under review, including when an integration head differs from the worker report's commit.
Send comments separately because the decision form appends any opinion to the selected option.
Leave ambiguous, conditional or retracted instructions open.
Include every later commander message in the [review](<../crates/ac-cli/src/workspace/Workspace Contract.md>) and explain why the decision still holds.
The latest unsuperseded commander question offering the exact install option on this task and report determines the commander's choice, in the order asked.
An unanswered current question on or affecting the task still holds the merge.
A refusal, an outstanding related question or a changed report stops the attempt.
Resolve further commander instructions before proceeding.

```sh
"$AC" worker land "$ENDPOINT" "$KEY" "$TASK" "$PR" "$MODE"
```

Land reads the private comparison for the exact Verify event merge automatically.
It recomputes the pixels, SHA-256 digests and difference sheets and checks the base, head and verified tree.
It requires all difference image IDs on the latest applicable approval.
Captured pixels remain evidence for the visible-change decision. An exact `capture unavailable` record uses that existing installation decision without requiring photographs and keeps its reason in the installation record; its optional retained side must match the recorded obligation. A missing record, damaged or truncated photograph, changed binding, confirmed product observation or different integration stops the merge even with approval. Reservation and restart recovery reopen the private evidence before authorizing installation.
If capture later works and evidence is wanted, inspect an existing record and move it aside before running the comparison again.
For the same merge, inspect an existing set before reuse and move it aside before recapturing.
For a different Verify stamp fetch that exact merge and check its parents first.
Record the `screens` result in the assessment and keep the private folder through installation.
Remove it after assessment and resolution of any hold.

Land rechecks the main identity, reported commit and passing local gate, PR identity, review evidence, decisions, green latest main push and the [Verify](../.github/workflows/verify.yml) run for this PR head and base.
It requires the successful verify aggregate and a successful docs job on the PR to exclude a skipped draft build.
Both jobs must be unique, completed and bound to this run and head.
The aggregate must belong to the current attempt.
When only failed jobs run again, docs may have succeeded on an earlier attempt of that run.
The [receipt reader](<design/reviews/CI Receipt.md#before-merge>) counts every matching step before requiring one completed success for each marker.
The run's PR association must match the current head and base.
The successful tree recording step must also name this PR, the event's base and a merge commit, since GitHub can update a run's PR association after it completes.
If either check fails or the run predates this step format, follow **Repair after release** and push a new head incorporating current main for fresh CI, review and report.
Rerunning an old event cannot establish a new base.
After refreshing the PR, land reads the discussion again and then refreshes the workspace to check the report and latest decision together.
Both readings must be complete Ready reviews by the recognized account for the tested head and base, except for the [queue silence interval](#queue-silence-interval).
Both live receipts must agree exactly with the evidence main judged.
A change to the PR, head, base, review identity, body or any subsequent issue comment requires a new decision.
For manual submission the worker report must also contain the exact receipt.
When only the base advanced and the same reviewer comment covers the same head, main can supply a fresh receipt for its own report after reviewing the new integration and recording a new decision.
The existing installation decision and screen checks still apply.

```sh
"$AC" worker land "$ENDPOINT" "$KEY" "$TASK" "$PR" "$MODE" --review "$REPORT" review.json
```

For other stale or legacy worker receipts follow [Repair after release](#repair-after-release).
Land writes one durable hold before requesting a merge with GitHub's head SHA precondition and reads the actual merge commit back.
Both land and merged verify the actual merge parents against the reserved base and head before installation.
For photographed changes they also require the actual tree to match the photographed tree.
Main must serialize changes to the report, decisions and base through the operation.
GitHub's merge API cannot atomically guard those alongside the head.
Reviewers can still edit their comments after the last read.
If a late blocker appears, stop installation and reconcile it with the reviewer before continuing.
Repeat the full process for dependent branches in order.
Resolve conflicts in the worker branch, regenerate with `cargo xtask generate` when needed and obtain fresh checks, review and report.

## Installation and recovery

A hold in `.git/ac-landing-pending` names the task, report, PR and attempted head.
On an uncertain result, leave it in place, record the stop and evidence on the workspace task and run `"$AC" worker merged` to recheck the PR and the latest Verify push for that merge.
This command never sends a merge.
If the merge was conclusively rejected, reconcile with GitHub and remove the hold only after confirming no merge is outstanding.
When land or merged observes failure on the latest completed Verify push to main, it creates `.git/ac-landing-pending.red`.
Open a broken-main task using **Open work**, notify the commander and retain the hold until human clearance even if a rerun goes green.
Only after recording that clearance remove the red marker and repeat verification.
The latest Verify push and its verify job must succeed.
After a rerun, land and merged also read attempt one and its jobs for that same run and commit.
A successful rerun preserves an original success but cannot replace a failed or unknown first attempt, even after clearance.
If the original push proof is unavailable, main keeps the reservation and opens a broken-main task for the commander to decide recovery.
The separate [Lean cache build](<design/reviews/Lean Cache Handoff.md>) has no release authority.
For a runner failure on PR CI, inspect `gh run view "$RUN" --log-failed` and rerun failed jobs once with `gh run rerun "$RUN" --failed`.
Return test failures to the worker.

The previous CLI can show a completed success for an older push while the merge has no result yet.
Compare `gh run list --workflow verify.yml --event push --branch main --limit 1 --json headSha,status,conclusion` with the merge and repeat `"$AC" worker merged` until it confirms that exact commit.
An older success never authorizes installation.

After successful push verification, install from the clean primary checkout.
Run `./install.sh` through the block below, including for the first upgrade from a Make-based release.
Keep the automatic provider off throughout the transition because the old service still invokes Make.
The executable [installer](../install.sh) starts `cargo xtask upgrade` from the merged checkout.
Calling Cargo directly can fail to compile the runner before it can record anything.
The installer records the pending revision before compiling the [Rust runner](../tools/xtask/main.rs), so a failed compilation also leaves the upgrade visible.
After refreshing the pinned tools, the installer runs [two pairs of independent commands](<design/reviews/Installation Preparation.md>).
It installs the locked web dependencies in a private stage while rebuilding the formal tools.
Both must succeed before the context hook rebuild.
It then builds the locked Rust release alongside the staged web application and checks the checkout again before switching.
The staged web build leaves modules linked from active workers in place.
Where `flock` exists, `./install.sh` holds `runtime/upgrade.lock` for the whole run, so a second upgrade, manual or a queue rerun, stops before it rewrites the pending marker or the stage.
The next attempt removes any interrupted stage.
The installer saves the affected units in `runtime/upgrade-units` before stopping them and includes them on retries even when they are no longer active.
The installer requires `agent-company-workspace.service` in the active list or the saved retry list before switching releases.
It checks all expected units in each readiness pass.
Restore any missing units before retrying.
The **Workspace upgrade** condition reflects `runtime/upgrade-pending` from preparation through confirmation.
If the build, service checks or revision comparison fails, the installer exits unsuccessfully and the condition remains.
Only a successful upgrade of the intended revision clears the pending marker and prints the installed revision.
An older controller first gains this board indication on installing a build that understands the marker.
On any failure preserve the hold and inspect the [upgrade and rollback instructions](../web/Workspace.md).
If the controller itself is down, restore service first and inspect `$STORE/runtime/upgrade-pending` locally.
Resolve missing units or dependencies and repeat the block for the held merge.
Never infer installation from a moved release link or a passed PR alone; the queue accepts the link only together with the cleared pending marker and a unit that is not running.

### First switch from Make

Use Bash in the primary checkout with the variables from **Start or resume**.
Keep worker checkouts in place and complete the [native observer handoff](<design/reviews/Native Worker Observations.md#installed-source-and-upgrade>) first if still outstanding.
Before this first switch, save the old release, settings, PATH executable and active unit names in a private directory.
Record its printed path with the hold in the workspace and keep it across retries.
Keep the settings and unit list stable through the switch.

```sh
set -euo pipefail
test -x "$STORE/runtime/current/ac"
test ! -e "$STORE/runtime/upgrade-units"
mkdir -p "$STORE/backups"
recovery=$(mktemp -d "$STORE/backups/build-switch.XXXXXXXX")
printf '%s\n' "$recovery"
readlink -f "$STORE/runtime/current" > "$recovery/release"
cp -p "$STORE/runtime/current/revision" "$recovery/revision"
cp -p "$AC_SETTINGS" "$recovery/workspace.env"
type -P ac > "$recovery/path"
cp -pL "$(cat "$recovery/path")" "$recovery/ac"
systemctl --user list-units --plain --no-legend --state=active 'agent-company-*' |
  awk '{print $1}' > "$recovery/units"
grep -Fxq agent-company-workspace.service "$recovery/units"
```

### Install the held merge

Run this for the first switch, for subsequent releases and for retries.
Start in a fresh Bash session with **Start or resume** if a failed command ended the previous one.

```sh
set -euo pipefail
merged=$("$AC" worker merged | jq -er .merged)
test "$(git branch --show-current)" = main
test -z "$(git status --porcelain)"
git fetch origin main
test "$(git rev-parse FETCH_HEAD)" = "$merged"
git merge --ff-only "$merged"
test "$(git rev-parse HEAD)" = "$merged"
AC_UPGRADE_REVISION="$merged" ./install.sh
test "$(cat "$STORE/runtime/current/revision")" = "$merged"
"$AC" workspace look "$ENDPOINT" "$KEY"
```

Confirm the consumer outcome on the installed revision where the change takes effect.
For visible changes, inspect the affected views at phone and desktop widths and exercise risky interactions or states.
Use the [installed photographs](Development.md#looking-at-the-installed-build) when the risk spans views or the scope is unclear.
For changes outside the UI, check the affected behavior directly without repeating the screen suite.
Use `"$AC" workspace describe assess` and the [workspace request procedure](../web/Workspace.md#use-a-delegated-cli) with the current task expectation, report ID, verdict, summary and observed evidence.
Only the holder of the [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) assesses: the named consumer; when that consumer held main, only the current main, and a main that inherits the seat not for a report it delivered itself.
To accept, use the [journal evidence convention](<../crates/ac-cli/src/journal/Journal Contract.md#consumer-assessment>) to record how the delivered behavior rules out the counterexample.
Check its substance against the originals even when the wording matches.
After recording the confirmed installation and resolving any stop, run `rm .git/ac-landing-pending` and follow [branch and temporary file cleanup](Development.md#working).
Skip that removal when the automatic queue owns the hold: the queue removes its own holds, and the file may already name the next report.

### Recover the first switch

Keep the landing hold, any red marker and the upgrade markers until their normal resolution.
In a fresh shell, set `ME` and `recovery` to the registered main session and saved directory, then run only the first block of **Start or resume** through the `AC` assignment.
Skip the live board probe until the service has restarted.
If preparation failed before unit shutdown and the old service still answers, confirm it with the following checks and retry **Install the held merge** after fixing the reported cause.

```sh
cmp "$recovery/revision" "$STORE/runtime/current/revision"
cmp "$recovery/workspace.env" "$AC_SETTINGS"
cmp "$recovery/ac" "$(cat "$recovery/path")"
"$AC" workspace look "$ENDPOINT" "$KEY"
```

If units stopped or any installed component changed, restore the previous service as follows.
This build migration changes no store schema.
Keep the live journal and newer writes in place.
For a separate data migration, reconcile later writes before any [store restoration](../web/Workspace.md).

```sh
set -euo pipefail
previous=$(cat "$recovery/release")
cmp "$recovery/revision" "$previous/revision"
test -x "$previous/ac"
mapfile -t units < "$recovery/units"
grep -Fxq agent-company-workspace.service "$recovery/units"
systemctl --user stop "${units[@]}"
dest=$(cat "$recovery/path")
tmp=$(mktemp "$dest.XXXXXXXX")
cp -p "$recovery/ac" "$tmp"
mv -Tf "$tmp" "$dest"
tmp=$(mktemp "$AC_SETTINGS.XXXXXXXX")
cp -p "$recovery/workspace.env" "$tmp"
mv -Tf "$tmp" "$AC_SETTINGS"
link=$(mktemp -d "$STORE/runtime/restore.XXXXXXXX")
ln -s "$previous" "$link/current"
mv -Tf "$link/current" "$STORE/runtime/current"
rmdir "$link"
systemctl --user start "${units[@]}"
for unit in "${units[@]}"; do systemctl --user is-active --quiet "$unit"; done
cmp "$recovery/revision" "$STORE/runtime/current/revision"
"$AC" workspace look "$ENDPOINT" "$KEY"
```

If readiness takes time, recheck each unit and the live board.
Leave the primary checkout on the held merge so the next attempt uses `./install.sh`.
After the first successful assessment, remove the private recovery directory and captures.
The normal upgrade backups have their own retention limit.

### Workers already running

The installed service version does not choose the gate in a worker checkout.
On a branch still carrying its root Makefile, keep using `make verify` with its own hooks.
To update a clean worker branch after the switch, use the following sequence in its slot.

```sh
git fetch origin main
git merge origin/main
```

Resolve any merge conflicts before running the Cargo commands.
Keep the Rust targets when porting recipe changes.
Regenerate changed contracts with `cargo xtask generate` when needed.
Run `cargo xtask verify` in the updated slot. It links missing tools from the bootstrapped primary checkout, keeps private tool directories and checks the Node pin before preparing web dependencies.
When the installed lock differs, npm installs in the slot. The primary checkout still needs its own [initial setup](Development.md).

Report the actual gate and obtain fresh review and CI for the updated head.

## Open work

For `open`, `work` and `revise`, derive a numbered completion condition from the original words and any later corrections.
Start it with `1. Counterexample: <wrong outcome>` naming a result that could meet the other conditions.
On the next line state what must be preserved and how to distinguish it, including any existing implementation to reuse.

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
