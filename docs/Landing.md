How a finished change to `spilist/agent-company` reaches main and the running service.
Usually a worker hands over a commit, main judges it, and the automatic queue publishes, merges and installs it.

Read `seat.automatic_queue` in the task view to choose the route.
Local queue settings cannot establish the controller's choice.

| `seat.automatic_queue` | Worker | Main |
|---|---|---|
| `true` | [Hand the commit to the queue](#automatic-queue-handoff) | [Judge the queued report](#land-a-queued-report) |
| `false` | [Publish its own PR](#worker-publication) | [Merge and install by hand](#decision-and-merge) |
| missing or invalid | Keep the commit local and report it with an `ac:outside-queue` row | Confirm the route |

- With a missing or invalid field, main can explicitly direct a queue handoff for the task instead.
- Work that must not be public follows [workspace delivery](#workspace-delivery).
- Use one main and one checkout for all merges and installations, including after relief.
- Never run manual land or install alongside the queue. The one exception is an [installation the queue gave up or whose unit state is unknown](#the-queue-holds-a-failed-installation).

## Automatic queue handoff

For a worker with verified public ac work that may be published.
The queue owns the PR, external review, merge and installation, so skip the manual publication steps and the worker receipt.

1. Finish the full gate and both critiques on a clean [handoff branch](#worker-publication), and make the privacy inspection described there.
2. Run `git fetch origin main` and `cargo run --quiet --locked -- docs public "$(git rev-parse HEAD)"`.
3. Push only the handoff branch, so that another machine can continue the commit.
4. Run `cargo run --quiet --locked -- workspace rule-evidence "$(git rev-parse origin/main)" "$(git rev-parse HEAD)"` and attach its row unchanged, or say why it failed.
5. Report the full commit with the passing gate and exactly one queue row.
6. Read `result.handoff` in the receipt, then stop. Do not wait for the commander.

```json
{"reference":"ac:queue","observation":"routine"}
```

- Use `decision` instead of `routine` for motion, interactions, states or data outside the twelve stills, other visible effects or a judgment the requirements do not settle. When uncertain use `decision`.
- `decision` asks for a [recorded choice](#who-decides). Explain on the task how to exercise the effect and supply the evidence.
- Never include the row for private work or when publication is forbidden. Use one `{"reference":"ac:outside-queue","observation":"<why>"}` row for intended manual, private or unapproved delivery, never both rows.
- A later comment cannot enroll an existing report. The consumer can return the report with the specific gap and request fresh verification from its checkpoint.

### What the receipt says

Main's report notice names the same state. When the receipt or notice carries `next`, follow it.

| `result.handoff.status` | Meaning | Who acts |
|---|---|---|
| `handoff_recorded` | The queue will take it. It is not yet a queue result. | Main follows the task |
| `outside_queue` | Held for the stated reason | Main delivers it by hand or returns it, respecting the hold |
| `not_queued` | The gate did not pass or the commit is missing | Main returns the task, unless the retry below applies |
| `not_applicable` | The queue does not apply; read `reason` | With the queue off, main lands the PR by hand. Without a commit, main returns it only if the task required a repository change |

A report without a commit and without an `ac:queue` row, such as a [workspace delivery](#workspace-delivery), is `not_applicable` or keeps its declared `outside_queue` hold and asks for no verification; main returns it only if the task required a repository change.

A "Report not sent" refusal records nothing and keeps the take open. Correct the rows and resend with the same key.

A failed gate with a commit and a single queue row gets one automatic verification retry for that commit. Check for that request on the task before returning it.

## Land a queued report

For main, after [Start or resume](#start-or-resume) up to the board check.

1. Wait for the queue's notice on the task. It names the integration's PR, head and base, and the exact review evidence.
2. Check that the PR head has current main and the report commit as parents.
3. [Record the review decision](#review-decision) for that evidence. You can do this while Verify still runs.
4. Check the Verify tree stamp against the integration tree.
5. Record an [installation choice](#who-decides) if the report says `decision`, the comparison found changed pixels or the capture was unavailable. For a `decision` report that changes no [screen input](#which-changes-need-a-screen-comparison) and whose evidence is complete, record it together with the review: waiting for the installation notice can cost a new integration.
6. Let the queue merge, verify main and install. A clear routine report with identical stills or no screen inputs needs no choice.
7. On the assessment notice, [check the installed result and assess](#check-and-assess-the-installed-result).

A new base makes a new integration, and no earlier approval carries over to it.
A new reply invalidates the earlier judgment.
Inspect `.git/ac-landing-pending` for both heads, base, tree, receipt and screen evidence.

If the discussion changes after the merge but before installation, the queue asks for a fresh review decision.
Read the new discussion and record the decision on the same report from the new notice. Keep the merge hold in place.
An installation choice that stops being clear at that point also leaves the change merged and uninstalled until it is resolved.

If a report does not move, see [Hold or disable](#hold-or-disable).

## Start or resume

Main runs this in Bash in the primary checkout before any command below.
It needs Git, jq, an authenticated gh with access to the repository and Actions, and the [development setup](Development.md#setup).
Set `ME` to the registered main session and `TASK` to the task ID.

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

Then check the live board and any holds.
If the controller is down, go to [The upgrade failed](#the-upgrade-failed) first.

```sh
"$AC" workspace look "$ENDPOINT" "$KEY"
for hold in .git/ac-landing-pending{,.red}; do if test -e "$hold"; then cat "$hold"; fi; done
```

- Resolve a pending merge under [Installation and recovery](#installation-and-recovery) before starting another landing.
- While workers link to the primary checkout, avoid running `cargo xtask bootstrap` or `cargo xtask web-bootstrap` there: both replace its installed packages. For captures that need new dependencies, point `AC_LOOK_WEB_DIR` at the web directory of a separately prepared slot.
- Use `ac workspace show` to inspect existing reports, questions, assignments and worker names.
- To run one worker by hand, use `"$AC" worker start` and repeat `"$AC" worker pass` every few seconds until its `act` is `release`, as `"$AC" worker --help` describes. A released slot is not a delivered report. Use the controller's slot count and Overlord settings.
- For an existing worker run only `pass` with its registered name, once per worker.
- On refusal inspect the [worker standing](<../crates/ac-worker/src/worker/Worker Contract.md>) and `ac slot list`, fix the reported condition and resume pass.
  A lost reply may already have released the slot.

## Review decision

Main judges the external review independently of the worker and of any installation approval, without asking the commander.

While main is silent, the queue uses the external review's own `Verdict: merge` or `Verdict: changes` line as this decision for queued reports.
Manual landing still needs main's recorded decision.
Silence means twenty minutes since main last wrote to the workspace.
What the landing queue or a periodic job writes under main's key does not count.
Once the queue has merged on an external review, a later post by main does not stall the install; a recorded decision by main still applies.
It applies only to a routine report without a main decision, and to an unedited comment that the `chatgpt-codex-connector` GitHub app posted, with no comment after it and no formal review or inline comment on the pull.
Workers can post under the reviewer's login, so the login alone proves nothing, and anyone using it can edit a comment.
Decision reports, installation questions and acceptance stay with main.

Before forwarding a result, requesting an install decision or merging, main compares the latest report, change and independent verdicts with the original request and its corrections.

In that comparison:

- The plan's counterexample tests those words, and the existing implementation was reused or shown inadequate.
- Reject a contradiction, needless duplicate or missing technical observation before it reaches the commander.
- Leave judgments reserved to the commander open for the installation choice.

Then judge the review:

1. Save the JSON evidence object in a file outside the checkout and set `REVIEW` to its path. The queue's is in main's notice; a manual PR's is in the worker's report.
2. Read the linked review and all later issue comments. Check authors, edit times, each finding and whether the evidence answers it. The reviewer's account also publishes PRs, so check who wrote what.
3. Check the diff yourself against the task requirements, tests and worker evidence on that revision.
4. For an external review, while the PR is open, set `PR` and `head` from the evidence and compare `"$AC" worker review "$PR" "$head"` with the saved object before and after reading. If anything differs, start again from the new evidence.
5. Choose `pass` only if every blocking concern is resolved, `blocker` for unresolved findings and `unknown` for uncertainty.

Never attach a previous judgment to newly collected evidence.

Set `REPORT` to the report ID, `VERDICT` to that choice, `REQUEST` to a fresh key and `FILE` to a new file outside the checkout.

```sh
jq -e --arg key "$REQUEST" --arg task "$TASK" --arg report "$REPORT" --arg verdict "$VERDICT" '
  {key:$key,command:{operation:"comment",thread:$task,report:$report,landing_review:true,
    body:({review:.,verdict:$verdict}|tojson)}}' "$REVIEW" > "$FILE"
"$AC" workspace apply "$ENDPOINT" "$KEY" "$FILE"
```

- The latest `landing_review` comment on the report written as main controls, also after a change of main.
- Correct it with a new comment.
- Amendments, unrelated text in that slot and stale evidence hold the merge.
- A blocker on a queued report returns the work for [repair](#a-conflict-or-blocker-returned-the-work). After the merge and before the installer launches, it stops the installation until main resolves it.
- The installer reservation records the receipt used for launch, so later replies cannot change the installation evidence or trigger another launch.

### Queue silence interval

When the notice says "Internal review required after external silence", the queue has seen no review, comment or inline comment on the PR for twenty minutes.
Only the queue offers this. It never authorizes a merge, and manual land and worker review still require the external review.

1. Check all three GitHub channels, then obtain two independent reviews of that integration, including the diff against the named base.
2. Read both, check their scope, resolve every finding and retain each result under a distinct reference. Main attests to their independence and contents.
3. Save the notice's exact evidence and record the decision as above.

For a pass only, set `FIRST` and `SECOND` to the two references, replace the inner jq object with `{review:.,verdict:$verdict,internal_passes:[$first,$second]}` and add `--arg first "$FIRST" --arg second "$SECOND"`.
A late entry on the PR invalidates this evidence. The installation decision and screen checks still apply.

## Who decides

Main decides a routine installation within the task's scope itself and records why.
Ask the commander only for a judgment the commander reserved, a change of scope or a case main cannot settle, and never answer that question yourself.
Never infer importance from the number of changed pixels or from wording; judge the change against the original request.
This choice is separate from the [review decision](#review-decision).

1. Set `head` to the exact head under review. For a queued report that is the integration's head, not the worker's commit.
2. For a comparison with changed pixels, read it and fill `pictures` as under [Read a screen comparison](#read-a-screen-comparison). Otherwise set `pictures=()`.
3. In the file `GROUNDS`, say what was checked and why the change is routine or why the commander must decide. For effects the stills cannot show, include the states you exercised and what you observed.
4. Set `RESPONDENT="$ME"` for main's own choice, or `RESPONDENT=commander`, and `ASK` to a new file outside the checkout.

```sh
AC_WORKSPACE_ENDPOINT="$ENDPOINT" AC_SESSION_CREDENTIAL="$KEY" \
  "$AC" workspace ask "$TASK" "Install this change?" --grounds-file "$GROUNDS" \
  "${pictures[@]}" --option "Install $head" --option "Hold" --respondent "$RESPONDENT" > "$ASK"
```

A question still open on that thread is replaced only with `--supersedes ID`. Only a question for the commander can replace the commander's question, whether it is open or answered.

### Record main's own choice

Set `CHOICE` to `Install $head` or `Hold`, `REQUEST` to a fresh key and `FILE` to a new file outside the checkout.
Answer from the same session. If the subject changed, read the new evidence and decide again.

```sh
jq -e --arg me "$ME" --arg key "$REQUEST" --arg t "$TASK" --arg choice "$CHOICE" '
  select(.actor==$me) | .result |
  select(.thread==$t and .actor==$me and .respondent==$me and .response_basis and (.options|index($choice))) |
  {key:$key,command:{operation:"answer",thread:$t,question:.id,basis:.response_basis,body:$choice}}' "$ASK" > "$FILE" &&
  "$AC" workspace apply "$ENDPOINT" "$KEY" "$FILE"
```

Main's choice counts only when all of these hold:

- The same session asked and answered, and the server recorded both as written by main. A choice written as main survives relief. An answer written after relief does not count.
- The question has grounds and offers exactly `Install <head>` for this report and head. The answer is exactly that option, and the question carries every difference image.
- No commander message appeared in the task conversation after main's question. Read any such message, and later commander messages elsewhere, and decide again.
- No commander hold applies, as below.

### When the commander's word holds

- A commander's choice on this report always wins.
- A commander's `Hold` or other refusal on any report of the task stands until the commander approves. Any answer other than the exact install option counts as a refusal.
- An unanswered commander question on this report blocks main unless the commander settled it. A withdrawal by main, or a replacement that does not offer the same report's exact install option, does not settle it.
- An unanswered commander question on an older report, even if stale, still blocks unless it was withdrawn. So does one in another conversation that affects the task.
- An earlier commander approval of another head neither carries over nor blocks main.

To clear a hold or an unsettled question, ask the commander `Install <head>` on this report. A question in another conversation must be answered or withdrawn there.

### Read the commander's answer

Wait for the commander's affirmative choice on that report.
A direct answer must be exactly `Install <head>`.
Main can also [record a commander comment](../web/Workspace.md#reply-from-a-delegated-cli) choosing that option:

- Judge the original comment in context and record why it directs installation of that version. No phrase automatically approves a version.
- List every later commander message in that procedure's `REVIEWED`, resolve any further instruction and explain why the decision still holds.
- Send comments separately because the decision form appends any opinion to the selected option.
- Leave ambiguous, conditional or retracted instructions open.

The latest unreplaced commander question offering the exact install option on this report decides.

## Read a screen comparison

The comparison photographs six views at phone and desktop width on a sample workspace, with motion disabled, before and after the change.
The queue makes it after Verify. For a manual PR main [runs it](#decision-and-merge).
Its evidence is in `.git/ac-screens/MERGE`, where `MERGE` is Verify's merge ID.

### Which changes need a screen comparison

Any file in or moved out of `web/` or `vendor/overlord/web/`, and the root `package.json`, `pnpm-lock.yaml` and `pnpm-workspace.yaml`, is a screen input, except Markdown and `web/tests/`.
The [browser import boundary](../web/.rev-dep.config.json) keeps tests out of the product, and the [capture script](../web/playwright.config.ts) runs independently of the test fixtures.
Revisit this exclusion if either starts consuming tests.
Main can also use the same comparison for effects outside those directories.
Check both current and previous filenames.
Identical stills cannot establish how a tap behaves or how a transition looks.

### What each outcome means

| `outcome` in `screens.json` | What to do |
|---|---|
| `no visible change` | No choice is needed unless a separate judgment is. |
| `visible change` | Record a choice that carries every difference image. |
| `capture unavailable` | Explain the reason in `GROUNDS` and record a choice without pictures. Never treat it as identical pixels. |

For a completed photographic comparison, inspect the photographs and both rule reports.
Dynamic content or an unsettled render can still produce a difference: inspect the cause before asking and never discard differing pixels.

- A failed rule or a confirmed server exit on the candidate side stops the landing, even with approval. So does a missing or damaged record, or one for another integration.
- A baseline that cannot be built or photographed makes the capture unavailable. A failed rule on the baseline alone is only recorded.
- To diagnose a failure, read the named `host-output-*.log` in the [host output directory](<../crates/ac-cli/src/workspace/Workspace Contract.md#host-output>) on the capture host. Keep command output off the board and out of comments, even if writing the log fails.

### Show the difference to the decider

Each sheet has the current screen at the top, the proposed one in the middle and a change map at the bottom. The phone is on the left when both widths differ.
Red on the map marks changed pixels plus three pixels around them, so a small text shift can light up a whole line.

In `GROUNDS`, identify the affected screens and explain the sheets in order.
Put this legend before the first image and describe the actual effect on reading or interaction.
For effects outside the stills, add pictures with `pictures+=(--image-file "$BEFORE" --image-file "$AFTER")` when captures exist, up to eight images in all.

For a queued report, before adding other pictures, set `pictures=()` and `trial` to the merge ID the hold names, then run the block under [Compare the screens](#compare-the-screens) from its `dir=` line. The queue already fetched and captured.

## Hold or disable

The service logs the current holds when they change. If the hold line is not shown, raise `-n`:

```sh
journalctl --user -u agent-company-workspace.service -n 200 --no-pager
```

Preserve every hold across service restarts. Most clear by themselves; act on the ones below.

| The hold says | Do this |
|---|---|
| Main review required | [Record the review decision](#review-decision) |
| Installation decision required, or `decision clear=false` | [Record the choice](#who-decides) |
| Landing held, or Main was red | [Installation and recovery](#installation-and-recovery) |
| Installer failed and is held | [The queue holds a failed installation](#the-queue-holds-a-failed-installation) |
| Screen comparison failed, or no comparison slot | [A comparison is stuck](#a-comparison-is-stuck) |
| Publication not listed or needs reconciliation | [A publication is uncertain](#a-publication-is-uncertain) |
| Integration PR stays open | [Superseded integrations](#superseded-integrations) |

The [queue contract](../crates/ac-landing/src/landing/Provider.md#order-and-lanes-of-the-ac-queue) describes order, lanes, reruns and when a waiting report gives way.

### A conflict or blocker returned the work

The queue posts one repair comment with the full reported commit.
A failed Verify run gets one rerun of its failed jobs first. Main investigates other failed checks and missing evidence on the integration PR.

If no worker resumes within five minutes, the supervisor returns the task to ready; it waits longer while a worker still holds or is starting it.

The next worker continues from that commit. In its slot it sets `CHECKPOINT` to that full commit, runs `git fetch origin "$CHECKPOINT"` and then the `git switch` of [Repair after release](#repair-after-release), merges current main, resolves, verifies and repeats the handoff.

After three conflict repairs or two review repairs on a task, the queue posts one last comment on the task instead, and the task still reopens if no worker resumes.

Leave an uncertain merge with main even if a later review blocks it.

### A comparison is stuck

- The queue never replaces an existing comparison. To capture the same merge again, inspect the set and move it out of `.git/ac-screens` first. A renamed copy left there counts as a running comparison.
- A failure of the candidate stays recorded until a good capture of the same merge clears it.
- At most four comparisons run at once. The hold names the unfinished directories.
- An interrupted run can leave its builds in `.git/ac-screen-work`. Confirm that no Cargo, pnpm or browser process still runs under that directory before you remove it. Do not remove published evidence from `.git/ac-screens`.
- An interrupted run also leaves an unfinished directory in `.git/ac-screens`: any name but a bare merge ID, or no `screens.json`. Every comparison works under `.git/ac-screen-work`, so move the directory out only once no Cargo, pnpm or browser process runs there and no `ac worker screens` is running.
- Pause the queue before running `ac worker screens` by hand on the exact trusted merge.

### A publication is uncertain

Before any retry, inspect the matching `landing-github-pr-create-ID.json` file in the store and the remote branch `ac-report-ID`.
If the PR exists, leave the file: the queue clears it.
If half an hour after the request `gh pr list --repo spilist/agent-company --head ac-report-ID --state all` still shows none:

1. Stop the queue with `systemctl --user stop agent-company-workspace.service`.
2. Confirm again that no PR exists, then move that one file to a private folder. Do not delete it.
3. Start the service. The queue creates the PR.

After a confirmed rejection of a merge, clear the pending file only once no merge is outstanding.
If cleanup was interrupted after a confirmed installation and a recorded done result, remove the leftover matching reservation and hold.

### Superseded integrations

Each new base gives a report a new integration PR.
The queue [closes an earlier one](../crates/ac-landing/src/landing/Provider.md#closing-a-superseded-integration) once the report's commit is on main and it is done with the report.
A PR whose commit is not on main is never closed: it may still wait for a decision or a repair.
The branch and the review trail stay.

The hold log names a PR the queue could not close.
A PR it left open is listed only by the command below; when its task changes phase another sweep starts.

An accepted or cancelled task whose commit never reached main was abandoned or landed as another commit. Match the task before closing that PR by hand.

A PR the queue cannot identify, such as one whose head it cannot rebuild, also stays with main.
`"$AC" worker integrations "$STORE"` in the primary checkout lists each open integration with its reason. It closes nothing.
A PR it shows as `close` over several passes means the closure keeps failing, and the hold log says why.
`--check` below does not report such a PR.

As a [standing condition](../web/Workspace.md#show-standing-conditions), `--check` exits 1 when a PR is left for main. Replace `CHECKOUT` and `STORE` with that host's paths:

```json
{"subject": "Integration PR lifecycle", "command": ["sh", "-c", "cd CHECKOUT && exec ac worker integrations STORE --check"], "notify_main_if_unowned": true}
```

The watch automatically adds a read-only `External contributions` check for `spilist/agent-company` when its configuration contains `Integration PR lifecycle`. It uses the same running ac executable and does not change the checks file. A correctly configured check with that subject is not added again; an unrelated check using the same subject is reported as an unknown external monitor. One free subject and enough validity for another ten-second check are required; otherwise its current integration result remains visible and Home says the external monitor is unknown; an otherwise fine integration reading becomes unknown. The added check starts when the upgraded reporter next starts; changing the installed binary alone does not restart an already running reporter.

Home shows the current count and as many newest titles as fit, with a link to the complete open PR list. Main receives the first observation and a followup when the open-list summary changes. An incomplete, changing, timed-out or failed listing is unknown, not an empty list; the last titles are no longer displayed during unknown. The check does not write to GitHub. Changes between polls, a PR closed before observation, same-list returns and other repositories are outside this initial monitor. Confirm the reporter's actual start and Home after installation.

An open same-repository PR using an automatic-queue branch name from an author who is not an owner or member is ambiguous. When confirmed external contributions also exist, Home shows them and names the uncertain count; if no confirmed contribution exists, the check reports unknown instead of silently excluding it.

On macOS, the existing watch timeout stops the check process but does not stop its whole process group; a nested `gh` may outlive the ten-second check. The check remains unknown. This child lifetime has not been verified on a Mac.

After setting that condition, verify on the board that the current main received it, and confirm recovery on the next complete reading.
`--check` looks only for PRs left or unknown and an incomplete listing, so its success does not replace the inspection below.

Main owns this check of open publications:

- Run it independently of the queue on handoff, after a base change and whenever runs multiply. A partial listing or missing parent means unknown.
- A stale base, several PRs with one source commit or overlapping pending CI warrants inspection. An open count alone cannot distinguish a parked decision from a duplicate.
- If work is multiplying, [pause publication](#pause-or-stop-the-queue) before waiting for a queue repair, and preserve any merge or installation hold.
- Match the report, repository, exact head and both parents before retiring an obsolete, unmerged PR, and only while no merge or installation is in flight. To free a lane whose Verify run never appeared, first confirm that it cannot appear.
- The queue never reopens a closed integration. Main can reopen the PR on the same base to resume. A later base creates another integration while the report is eligible, so reject the report to retire the work itself.
- After resuming, compare distinct reports integrated and installed with PRs and CI runs per report, and check the oldest waiting report. A quiet queue that installs nothing still needs attention.
- Keep the review trail and source branch.

### Pause or stop the queue

For normal shutdown drain the queue before removing the settings.
The block below deletes every `AC_LANDING_` line, so save those lines first; to resume, put the same lines back and restart the service, because the first-time block refuses while a hold exists.
A launched installer runs independently, so wait for its result before changing the checkout or switching workflows.
Keep the same main, so that resuming reconciles held effects.

```sh
sed -i '/^AC_LANDING_/d' "$AC_SETTINGS"
unset AC_LANDING_PROVIDER AC_LANDING_GITHUB_REPO AC_LANDING_GITHUB_SLUG \
  AC_LANDING_GITHUB_CHECKOUT AC_LANDING_MANAGED_INSTALL
systemctl --user restart agent-company-workspace.service
```

The [queue contract](../crates/ac-landing/src/landing/Provider.md#turn-the-ac-queue-on) covers turning it on for the first time, a single lane and installing an older version. The queue is off by default.

## Worker publication

For a worker when `seat.automatic_queue` is false. The branch and privacy rules also apply to a queue handoff.
For public ac changes, that worker has permission for its own branch, PR and review replies unless the task restricts publication.
Main alone merges and installs.

### Before every push

- Review the branch name, author identity, outgoing commits, attachments and PR text for private names, addresses, internal paths, quotations and screenshots. The [public check](<../crates/ac-docs/src/docs/Document Contract.md#public-repository>) cannot recognize arbitrary quotations or personal names, inspect images, or review PR text.
- Use a public-safe Git identity, and check that origin has one fetch and push URL for this repository.
- Keep the tracking ref for main current and check the full commit ID before each push, even with custom hooks.
- If the hook refuses, preserve workspace content privately, start a clean branch from current main and carry over only public edits. Deleting the draft in a later commit leaves it in history.
- Leave already published history intact and tell main privately about any incident.
- Push the [handoff branch](<../crates/ac-cli/src/workspace/Workspace Contract.md>) your take receipt names, normally `worker/NAME@TASK`; create it with `git switch -c` before committing. The reported commit must be its tip. Never move a branch another member pushed.

### Open the PR

If `.worker/.gitignore` is missing, run `mkdir -p .worker && echo '*' > .worker/.gitignore`.
Write `.worker/pr.md` following `.github/PULL_REQUEST_TEMPLATE.md`.
Set `AC` to the executable from the worker prompt and `HANDOFF` to the receipt's `handoff`, and run in Bash from the worker checkout:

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

### Answer the review

Run this check on each new head, with `AC` as above and the PR number as `PR`. It waits up to 15 minutes for a complete review.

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

1. Ready means the reviewer finished writing. Read the full body and subsequent comments before reporting.
2. For each blocking finding, regardless of wording or formatting, fix and push a new commit, or give evidence in a PR author comment created after the latest review edit, one numbered answer per line. Only use an answer that the evidence supports.

   ```sh
   gh pr comment "$PR" --repo spilist/agent-company --body-file .worker/answers.md
   ```

3. Repeat the check and append its successful JSON object unchanged to the report evidence. Report the blocker count and answers separately.

An older report without this evidence needs a new worker report.
For manual submission the worker report must also contain the exact receipt.

- Treat a missing review, timeout or read failure as unknown. A successful receipt only establishes which discussion to judge.
- Use `wait` with the commit on a real block, including unavailable publication or review, and give main the PR and missing evidence.

## Decision and merge

For main landing a manual PR with the queue off.
Keep the task in `reported` through installation, and resolve any open questions on or affecting the task first.

First set `PR` to the report's PR number and read the reported head:

```sh
gh pr checks "$PR" --watch
head=$("$AC" workspace show "$ENDPOINT" "$KEY" | jq -er --arg t "$TASK" \
  '.journal.tasks[] | select(.id==$t and .state.phase=="reported") | .reports[-1].commit')
pictures=()
MODE=routine
```

1. [Compare the screens](#compare-the-screens) **before asking** if the PR changes a [screen input](#which-changes-need-a-screen-comparison).
2. Set `MODE=decision` for any other visible effect or judgment the change needs, including motion, interactions, data outside the sample and changes outside the web tree.
3. [Record the review decision](#review-decision) and, with `MODE=decision`, the [installation choice](#who-decides).
4. Land with the command below, then [install the held merge](#install-the-held-merge).

```sh
"$AC" worker land "$ENDPOINT" "$KEY" "$TASK" "$PR" "$MODE"
```

Land rechecks everything before it reserves the merge, and names what is missing when it refuses.
GitHub's merge API guards only the head, so main must serialize changes to the report, decisions and base through the operation.
Reviewers can still edit their comments after the last read. If a late blocker appears, stop installation and reconcile it with the reviewer before continuing.

Land dependent branches in order, repeating the full process for each.

### Compare the screens

The command runs both revisions' builds locally, so inspect the changes first and only run it on trusted code.
Run it in the primary checkout with its [browser dependencies](Development.md#looking-at-the-installed-build), and keep `.cargo/config.toml` there at the committed version.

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

For a different Verify stamp fetch that exact merge and check its parents first.
Then [read the comparison](#read-a-screen-comparison).
Keep the folder through installation, record its result in the assessment, and remove it after assessment and resolution of any hold.

### Only the base moved

If the same reviewer comment covers the same head, main can supply a fresh receipt for its own report after reviewing the new integration and recording a new decision.
The existing installation decision and screen checks still apply.

```sh
"$AC" worker land "$ENDPOINT" "$KEY" "$TASK" "$PR" "$MODE" --review "$REPORT" "$REVIEW"
```

For any other stale receipt, follow the next section.

### Repair after release

For a failed check, conflict, changed base or stale review on a manual PR.
Rerunning an old event cannot establish a new base: push a new head that includes current main for fresh CI, review and report.

The consumer returns the task:

1. While the task is `reported`, send `assess` with verdict `reject` and evidence identifying the fault, the full checkpoint commit and the PR.
2. If the worker used `wait` instead, first observe its resume condition. If the task still waits after release, main sends `revise` with its existing contents and a reason identifying the checkpoint.
3. Check that the task is ready, put the recovery instructions on its thread, and start a worker under a fresh name.

The replacement worker reads the prior report and begins with the steps below.
It continues from the checkpoint:

1. Fetch the old PR branch if needed and run `git switch -C "$HANDOFF" "$CHECKPOINT"` with the receipt's `handoff` and that full commit. When Git refuses because another worktree has the branch checked out, report a `wait` naming it rather than moving the branch.
2. For a conflict or changed base, [merge main](#workers-already-running).
3. Open a fresh PR and report. Main closes the superseded PR after confirming the replacement contains the work. When only the review was missing and the commit is unchanged, recover the review on the original PR and report its evidence.

For a runner failure on PR CI, set `RUN` to its run ID, inspect `gh run view "$RUN" --log-failed` and rerun failed jobs once with `gh run rerun "$RUN" --failed`. Return test failures to the worker.

## Installation and recovery

`.git/ac-landing-pending` holds the merge from its reservation through installation. It names the task, report, PR and heads.
Never infer installation from a moved release link or a passed PR alone.

### Install the held merge

Install only from the clean primary checkout and only after the push Verify run for that exact merge succeeded. An older success never authorizes installation.
Use `./install.sh`, not Cargo directly, so that a failed compile also leaves the upgrade visible.
After the build it checks for a clean checkout at the same revision, but it cannot distinguish a checkout that moved away and back.
Start in a fresh Bash session with [Start or resume](#start-or-resume). The same block serves a retry.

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

### Check and assess the installed result

Check the live board, the installed revision and the task’s installation comment.
While the queue is installing, `$STORE/landing-install.json` names the unit for `systemctl --user status`.

1. Confirm the consumer outcome on the installed revision where the change takes effect. For visible changes, inspect the affected views at phone and desktop widths and exercise risky interactions or states. Use the [installed photographs](Development.md#looking-at-the-installed-build) when the risk spans views or the scope is unclear.
2. Check the substance against the originals, even when the wording matches.
3. Send `assess` through the [workspace request procedure](../web/Workspace.md#use-a-delegated-cli) with the current task expectation, report ID, verdict, summary and observed evidence. To accept, record how the delivered behavior rules out the counterexample in the [journal's form](<../crates/ac-journal/src/journal/Journal Contract.md#consumer-assessment>).
4. After a manual landing only, once the installation is recorded and any stop resolved, run `rm .git/ac-landing-pending`. The queue removes its own holds, and the file may already name the next report.
5. Remove the comparison folder, and follow [branch and temporary file cleanup](Development.md#working).

Only the holder of the [judging seat](<../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) assesses: the named consumer; when that consumer held main, only the current main, and a main that inherits the seat not for a report it delivered itself.

### The merge is uncertain

1. Leave the hold in place and record the stop and evidence on the workspace task.
2. Run `"$AC" worker merged`. It never sends a merge; it rechecks the PR, the merge's parents and tree, and that commit's Verify push. Repeat it until it confirms that exact commit.
3. If the merge was conclusively rejected, reconcile with GitHub and remove the hold only after confirming no merge is outstanding.

A merge whose parents or tree differ from the hold stays held for main to reconcile. Another writer to main during the request can cause this.

### Main is red

When land, `worker merged` or the queue sees that the merge's Verify push failed, it creates `.git/ac-landing-pending.red`.

1. Open a broken-main task under [Open work](#open-work) and notify the commander.
2. Retain the hold until human clearance, even if a rerun goes green.
3. Only after recording that clearance remove the red marker and repeat verification.

A successful rerun cannot replace a failed or unknown first attempt, even after clearance.
If the original push proof is failed or unavailable, main keeps the reservation and opens a broken-main task for the commander to decide recovery.
The separate [Lean cache build](../.github/workflows/lean-seed.yml) has no release authority.

### The queue holds a failed installation

The queue reruns the same failed installation at most twice, and a notice on the task says so. Do not start a manual install while a rerun is running.

When a notice says the installation is held:

1. Use the notice's journalctl command on the install host to read the diagnostic. Raw output and checkout paths stay on that host.
2. Fix the cause, then run only the block under [Install the held merge](#install-the-held-merge) for the same merge, not its cleanup.
3. Leave the holds alone; nothing clears them by hand. The queue confirms the installation once `runtime/current/revision` names the merge, `runtime/upgrade-pending` is gone and the unit is not running.

`$STORE/landing-install.json` names the unit for `systemctl --user status`. For a unit in an unknown state no notice comes: confirm that no installer is running, then run the same block, and the queue confirms it the same way.

### The upgrade failed

The **Workspace upgrade** condition follows `runtime/upgrade-pending` until an upgrade of the intended revision succeeds.

1. Preserve the hold.
2. If the controller itself is down, inspect `$STORE/runtime/upgrade-pending` locally.
   - Absent: no upgrade failed, so do not roll back. Read `journalctl --user -u agent-company-workspace.service -n 100 --no-pager`, fix the cause and run `systemctl --user restart agent-company-workspace.service`.
   - Present: an upgrade failed or is still running. Run `flock -n "$STORE/runtime/upgrade.lock" true || echo "upgrade running"`; without `flock`, look for a running `install.sh` or `ac workspace upgrade` process. While one runs, wait and touch nothing.
   - Present and none runs: restore service with the rollback below, or with the install block when a merge is held and `runtime/upgrade-units` names the service.
3. Resolve missing units or dependencies. The installer refuses to switch unless `agent-company-workspace.service` is active or in its saved list `runtime/upgrade-units`.
4. Repeat the block for the held merge. Leave the primary checkout on that merge.

To go back to the previous release, follow the [rollback steps](../web/Workspace.md#run-behind-tailscale), which keep the live journal and everything written since. Keep the landing hold, any red marker and the upgrade markers until their normal resolution.

### Workers already running

The installed service version does not choose the gate in a worker checkout. To bring a clean worker branch up to date, run in its slot:

```sh
git fetch origin main
git merge origin/main
```

Resolve conflicts, run `cargo xtask generate` if contracts changed, then `cargo xtask verify`. In a slot it links missing tools from the primary checkout.
Report the actual gate and obtain fresh review and CI for the updated head.

## Workspace delivery

Keep wiki manuscripts, collections of the commander's words, private observations and raw evidence inside the workspace.

1. Deliver Markdown in a task comment or a [wiki proposal](<../crates/ac-threads/src/threads/wiki/Wiki Contract.md>). For larger material an authorized operator can retain a file in the store and give its evidence name and digest on the thread.
2. Check that the consumer can retrieve the content from the workspace. A worker's local request files disappear when the slot is released.
3. Skip the branch, commit, push, PR, repository checks and landing. Keep the independent content review.
4. Report the workspace reference and observation, omit the commit on reports and waits, and record the gate as `not_run` with the reason. A delivered draft counts as work.

For mixed work, deliver private material here and publish only the public changes.
After acceptance, [publish the settled conclusion](../web/Workspace.md#publish-a-conclusion).
Check in `workspace show` that the resulting publication is current and the obligation has cleared.

## PR friction

Before reporting a manual or queued PR, optionally leave one private task comment per cause of delay:

`ac:friction:cache-wait Compare job end with the last required step. Four runs spent 185 seconds saving the cache.`

- After `ac:friction:<cause>` and a space, give the step, the observed cost or failure and a reproducible check or evidence reference.
- Reuse a short cause from the [daily retro](../web/Workspace.md#daily-retro): up to 48 lowercase ASCII letters, digits or hyphens.
- Use `ac:friction:none <step checked>` for an observed smooth run. Omission means unknown.
- Keep secrets out. Only the template's fixed prompt goes into the public PR. A report may cite the comment ID; never copy the observation into a repair or replacement PR.
- For friction first seen after reporting, the author or main adds the same kind of comment to the original task, even after closure.

## Open work

For `open`, `work` and `revise`, derive a numbered completion condition from the original words and any later corrections.

1. Start it with `1. Counterexample: <wrong outcome>`, naming a result that could meet the other conditions.
2. On the next line state what must be preserved and how to distinguish it, including any existing implementation to reuse.
3. Send it through the [workspace request procedure](../web/Workspace.md#use-a-delegated-cli); `"$AC" workspace describe work` gives the shape.
   Keep the request file, and after an uncertain result replay it exactly.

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
