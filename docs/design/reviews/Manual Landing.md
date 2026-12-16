Manual landing uses a single operator and the repository's existing worker and GitHub commands.
The [guide](../../Landing.md) owns the procedure.
The [Lean rules](../../../crates/ac-cli/src/journal/spec/Landing.lean) require a current review decision, choose the latest applicable decision in workspace order and require all six observed merge conditions.
The GitHub and workspace adapters own the wire formats, effect requests, durable hold and recovery observations.

## Review meaning

At `372bc343`, replaying the GitHub issue comments for PRs 368, 371 and 374 through `ac worker review` returned zero blockers despite unresolved findings.
PR 373 stopped with one blocker.
The isolated worker slot used a temporary HOME, PATH limited to the fixture directory and system binaries, and a simulated open PR matching each recorded head and base.
This reproduced the wrong receipt without issuing a live merge.

The reviewer supplied a completed document.
At that revision `external.rs` lines 28–63 counted a bold marker and compared the count to numbered answers.
The zero case passed without any evidence of a judgment.
The tests varied negation and numbering within the assumed grammar.
The manual and serial adapters shared that receipt and the other built-in GitHub path used the same count through a separate verdict adapter.
No later gate required an agent to read the findings.
The old digest exception described [below](#refreshing-an-edited-review) also allowed new findings to inherit an earlier decision.

The [current procedure](../../Landing.md#review-decision) supersedes the counting and refresh rules in the historical investigations below.
The CLI collects a receipt, including a digest over the review and all following issue comments.
Only an explicit main decision on that evidence can authorize submission.
A new main can rely on a recorded decision made as main.
A worker comment cannot become a decision through promotion.
The latest main review record bound to that report takes precedence even if malformed or amended.
The separate installation decision still applies.

[PR 376 review](https://github.com/spilist/agent-company/pull/376#issuecomment-7677103500) identified a recovery gap at `5a96777b`.
Leaving a reply in the [isolated serial fixture](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) stopped the queue at `Integrated review changed after reservation` before it checked the push.
Merge confirmation compared the discussion to the immutable hold on every poll, so even a new decision could never reach the installer.
The earlier fixture removed the late finding.
The queue now confirms the reserved merge independently, checks the current discussion before launch and saves the approved receipt with the installer reservation.
The fixture keeps the reply, requires a fresh notice and pass, adds another reply after launch and checks the installed revision and recorded receipt.
A final workspace read after collecting the GitHub comments catches a correction made while the last request was in flight.
Before installation the queue checks main’s decision again.
An ordinary main reply clears an outstanding question in the conversation.
The original comment adapter also made an automatic review or JSON verdict look like a reply.
The generated comment field marks a separate landing record so the shared message selector excludes both from conversation coverage and reply accounting.
The workspace fixture keeps a question owed through the verdict and then answers it on the same report card.

A controller-authored review request exposed a second route to the assigned worker.
With one message already pending for that worker, the notice raised the count to two and main’s acknowledgement left it there.
The old selection let a non-worker author qualify through ordinary assignment even when the notice route was closed.
The [delivery rule](../../../crates/ac-cli/src/journal/spec/Delivery/Recipient.lean) now uses only the main route for notices and excludes landing records from typing.
The [fixture](../../../crates/ac-cli/src/workspace/landing/tests.rs) checks both recipients before and after acknowledgement.

The [manual fixture](../../../crates/ac-cli/src/workspace/landing/manual_review_tests.rs) replaces the review, removes a reply or changes only its text during the final read.
Each change stops before reservation and the unchanged discussion with an explicit pass reaches the pinned merge.
The serial queue and other built-in adapter use the same observation and decision.
The internal reviewer command supplies its own structured verdict and cannot substitute for main.
Custom providers remain responsible for their own protocol.
A live edit after the last read remains outside the atomic GitHub precondition.

## Edited review reproduction

The first implementation at `d6fb6bf` accepted an answer written before the latest review edit.
Given a new finding in an edited review, the author must address it before a successful receipt can reach main.
The cheapest disconfirming check for the ordering assumption was to compare the review update time with the reply creation time on PR 228.
The review was updated at 23:57:09 UTC after a reply at 23:55:54 UTC on December 11, 2026.
The observed new head had no blocker.
This observation establishes edit order only.

The fake GitHub case in `manual_tests.rs` used that order with a replacement blocker and failed at “answer predates latest edit” on the first implementation.
The provider lists comments in creation order even after an edit.
The parser kept only body and author, so an old reply below the review passed the order check.
The receipt kept the comment ID and count, so a different finding in the same comment could also match old evidence.

## Prevention and limits

| Surface | Detection gap | Check |
|---|---|---|
| `landing/external.rs:94` | The fixture only covered order in the list | Preserve timestamps from the API at line 215 and require a later creation time for each answer |
| `landing/manual.rs:48` | A different base could reuse a head review | Match both revisions |
| `landing/manual.rs:64` | Same count and ID could hide new text | The original fix compared the entire digest at line 275. [Receipt refresh](#refreshing-an-edited-review) retains it for audit on clear reviews with an explicit base. |

The edited-review fixture now rejects the earlier answer and a different base, and changed text yields different evidence.
The manual merge fixtures check for zero merge writes on missing approval or review, recovery after a lost reply and a held red main after a green rerun.
The optional automatic adapter shares the timestamp and answer checks.
Receipt matching belongs to the manual report handoff.
The PR author and reviewer can share a login, so the human check of provenance and answer quality remains necessary.
The existing worker lifecycle tests cover prompt delivery, while installation and production merge behavior remain operator checks.

Two independent read-only design reviewers requested explicit worker publication authority, recovery across relief and positive main verification.
Two fresh shipment reviewers of `d6fb6bf` requested the edit and base checks above, directory sync for both holds, modeled question selection, bounded review polling and a replacement worker procedure.
The implementation and guide incorporate these changes.

## Ordinary questions

The independent review on PR 229 found that an answered scheduling question could hold a routine merge.
At `89880a9f`, the workspace adapter passed every commander question about the report to the precedence rule, even when its options had no installation choice.
The existing conflicting-answer fixture used two installation questions and missed this input class.
The smallest check, `ordinary_answer_leaves_routine_and_approved_landing_clear`, failed on the routine case.
The rule now requires the exact install option before replacing a previous decision.
The fixture covers ordinary answers on routine work and after explicit approval.
A separate pending-question check still holds unresolved related work.
The same review prompted a check of the actual merge parents before installation.
The hold survives a mismatch, which an operator must reconcile.

## Verify on an older base

PR 242 reported that “the pre-merge gate can accept Verify from an older base.”
Given an unchanged head, fresh review and green main at B, a PR run on A must stop before any reservation or merge request.
The real run 48908924480 matched the PR when inspected.
The finding concerned another ordering.

The cheapest check for a stable run association failed.
Run 48903070864 finished at 00:10:15 UTC on December 12, 2026 for head `9355203c`.
Its API response later linked PR 229 at `f28a2540` and base `7a7895fb`, committed at 00:10:44 UTC.
Even a matching tree cannot distinguish two base commits with identical contents.
Both independent design reviewers identified this limit of the proposed tree check.

The fake GitHub test at `4a075e4` ran in the worker slot with temporary HOME and PATH restricted to the fixture's shell, dirname and a cat wrapper.
The first harness attempt lacked sh and could not confirm the merge.
With sh present, changing only the run's base to a different full SHA still produced the head-pinned merge request.
The new `unchanged_head_requires_the_base_tested_by_verify` test on the uncorrected gate also returned a merged result.
This reproduced the reported defect without a production merge.

| Surface at 4a075e4 | Detection gap | Prevention |
|---|---|---|
| `manual_tests.rs:121–122` | Even the success fixture omitted the run's base | Supply the base and vary it independently of the head |
| `manual.rs:146–151` | The PR association matched only number, head and branch | Match the full tuple in one entry |
| `manual.rs:269–285` | A green head and green main could describe separate integrations | Require the base observed by the successful Verify job before accepting the tested head |

### Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Require the current tested pair, merge identity and all six merge conditions | Lean [currentTest and manualClear](../../../crates/ac-cli/src/journal/spec/Landing.lean) | Already modeled | Translated rule comparison |
| Route notices only to main and keep landing records out of delivery | Lean selectedFor and noticePending | Modeled recipient selection | Main and worker pending counts before and after acknowledgement |
| Select the newest report-bound main review record, require original and exact evidence, classify its verdict | Lean reviewSlot, reviewCurrent, reviewPassed and reviewBlocked | Modeled alongside manualClear | Translated rules and workspace handoff |
| Collect review and subsequent issue comments, decode the decision and notify main | Handwritten adapter | GitHub pagination, workspace JSON and notice delivery | Changed replies before reservation, main notice and pinned merge fixtures |
| Apply pending questions, decision precedence and approval | Lean blocksLanding, latestDecision and decisionClear | Already modeled | Translated rule comparison |
| Stop before a fifth running comparison, counting completed evidence as no slot | Lean captureRoom | Modeled bound over unfinished comparisons, with directory locking during admission | Translated rule comparison and the four-held-then-fifth capture fixture |
| Build both revisions in the comparison's own clone, then publish the complete comparison | Handwritten capture adapter | Local build products and atomic directory rename | Local two-revision replay with every work slot held |
| Require the observed merged tree to equal the saved tree when a comparison exists | Lean capturedTree | Modeled alongside currentTest | Mismatched tree during recovery and translated rule comparison |
| Require captures for web paths except Markdown and `web/tests/` and require an illustrated decision on a difference | Lean screenPath, screensReady, illustrated and decisionClear | Modeled with the existing question ordering | Translated rule comparison |
| Observe both names across both web trees, the complete PR file list, the Verify merge and tree, and the latest question's image IDs | Handwritten manual adapter | GitHub pagination, step names and workspace wire fields | Documentation, rename, missing evidence, replacement approval and recovery fixtures |
| Build a pair, photograph the same fixture, compare RGB samples, generate difference images and verify their hashes against disk and the question | Handwritten [screen comparison](../../../crates/ac-cli/src/workspace/landing/screens.rs) | Local Git, process, browser, image and filesystem boundaries | Two-width replay, changed pixel, stale receipt, missing and wrong-sized PNGs |
| Read comment order, author, timestamps and body digest | Handwritten review adapter | GitHub supplies comment identities and edits | Edited review and answer fixtures |
| Persist a hold, send a pinned merge and confirm ordered parents | Handwritten manual adapter | Filesystem and remote effects under the single operator assumption | Lost reply, red main and reversed parent fixtures |
| Read the PR association and the successful job's event identity | Handwritten [GitHub adapter](../../../crates/ac-cli/src/workspace/landing/manual.rs) | REST job and step fields are provider observations | Fake GitHub through the merge request boundary |

The [workflow](../../../.github/workflows/verify.yml) names the tree recording step with the event's PR number, base SHA and synthetic merge SHA.
The job supplies its head SHA.
The adapter checks these fields on the selected run without relying on the optional status publication.
The [fixture](../../../crates/ac-cli/src/workspace/landing/manual_tests.rs) holds on a stale or missing association base, a current association with a stale or absent event stamp, a skipped step and a later base change.
Each refusal leaves no reservation or merge request.
The matching case still recovers a lost merge reply.

The adapter checks the review base against the PR and the final PR base against green main.
Post-merge parent checks protect installation separately.
The disabled automatic provider has its own [qualification limits](../../../crates/ac-cli/src/workspace/landing/Provider.md), which main must revisit before enabling it.
This manual check assumes a trusted workflow and a single merger.

## Review during the final refresh

PR 245 found that “the reviewed digest is still sampled before the final PR and workspace reads.”
At `c84c07f4`, `manual.rs:308–313` read a passing receipt and then refreshed the PR and workspace.
The unchanged report still matched that first observation when a reviewer edited the comment during the refresh.
The existing report change fixture at `manual_tests.rs:243–254` varied the report alone.

In the worker slot with a temporary HOME and PATH limited to sh, cat and dirname, `review_edit_during_final_workspace_read_stops_before_reservation` added a blocker during the second workspace read.
The uncorrected gate returned a simulated merged result.
The adapter now reads the receipt again after both refreshes and supplies the match to the existing Lean clearance rule.
The original fixture required zero reservations and merge requests for both a new blocker and a changed clear review.
This narrows the interval for late edits.
Neither the single operator nor the post-merge parent checks can freeze review edits after the last read.
The [operator procedure](../../Landing.md) covers that remaining limit.

## Refreshing an edited review

On [PR 272](https://github.com/spilist/agent-company/pull/272#issuecomment-7643897059) a Ready review with zero blockers was edited after the report.
The review still covered the head and base.
At `c6260f89` the isolated fixture in `manual_tests.rs` changed only the clear review text during the final workspace read.
Requiring a successful merge instead of the old refusal failed with “review evidence matches=false” while every other clearance was true.
The launcher set HOME to `/tmp/home` and PATH to `/guard:/usr/bin:/bin` in the test namespace.

The verifier compared more than the decision required.
The [adapter](../../../crates/ac-cli/src/workspace/landing/manual.rs) at lines 64–68 included a digest of the whole comment in the evidence.
Lines 321–323 compared the complete JSON at the report handoff and again after the last refresh.
The test at lines 184–215 treated the false hold as success.
The missing check was that a wording edit preserves an approved report through both reads.

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Require answer coverage, the tested pair and all six clearances | Existing [Lean rules](../../../crates/ac-cli/src/journal/spec/Landing.lean) | Already modeled | Translated rule comparison |
| Match one worker row to both live receipts | Handwritten Rust adapter | The two serialized formats come from the CLI and journal. The existing Lean manualClear rule requires the match. | Switch legacy rows between reads |
| Allow the terminal SHA256 to differ only on a clear review with an explicit matching base | Handwritten Receipt::matches | This Rust-only change keeps format compatibility in the adapter. A future model could take explicit base presence and finding count as inputs. | Edit before and during landing, vary the base, finding and answer independently |
| Save the final receipt with the reservation | Handwritten Rust adapter | File persistence precedes the remote request | Inspect the saved receipt and the pinned request after a lost reply |

[Review of the first repair](https://github.com/spilist/agent-company/pull/282#issuecomment-7646749595) identified two cases where the digest carried more than wording.
At `5e378098`, lines 330–338 of the adapter discarded the digest for every receipt.
A current review could replace a different base in the report or substitute a finding with the same count and fresh matching answer.
Both inputs produced simulated merges when the isolated fixture required refusal.
Testing only a change of base during landing missed a base that moved before the first read.

New receipts name the base explicitly.
Both live readings must match the same worker receipt.
Only a zero-blocker receipt with that explicit base can survive a digest change.
The old format lacks a separate base, so the adapter reconstructs it with the current digest and requires equality.
Reviews with findings also require an exact match because a finding can span multiple lines.
The [fixtures](../../../crates/ac-cli/src/workspace/landing/manual_review_tests.rs) require zero reservations and merge requests for both counterexamples and for a switch between two legacy receipts.
An unchanged legacy receipt and an unchanged answered review still pass.
The automatic provider shares the answer checks and has no manual receipt comparison.
The [operator procedure](../../Landing.md#decision-and-merge) retains the human check on the substance of each answer.

The fixture observes one pinned merge request, the original report and the final digest in the hold and output after a lost merge reply.
A changed head, base, verdict, comment or blocker count holds before any merge request, including a newly answered blocker during refresh.
Replies predating the edit still fail, and fresh answers cannot authorize a change of finding.
The fixtures establish the manual adapter behavior only.
Production installation and late edits after the last read remain with the operator.

## Large PR file lists

Replaying PR 245 at `eee39c56` through the built CLI with a loopback workspace and isolated HOME and PATH stopped with “landing provider output exceeds limit” before CI validation.
The files endpoint alone returned 105,090 bytes.
At `manual.rs:86–91` the screen check requested full patches, exceeding the 65,536-byte transport bound in `bounded.rs:81`.
The one-file fixture missed the size of real patches.

The GitHub adapter now requests just the current and previous filenames through gh's JSON filter before reading its output.
The same page yielded 1,363 bytes and identical name pairs.
The fixture requires both fields in the request and still detects a rename out of the web tree.
The file count, pagination and output limit remain in force.

The same risk affected confirmation after the merge request.
At `793e5538`, `manual.rs:354` requested the full commit, including patches.
Replaying the 109,919-byte response for trial merge `aaf78514` through `worker merged` in the isolated fixture returned the same error and retained the hold.
The compact Git commit endpoint returned the identical SHA and ordered parents in 2,634 bytes.
Both the first confirmation and recovery use that endpoint.
The fixture requires the Git commit route, and reversed parents still hold installation.

## Upgrade after a lockfile change

After PR 246 the operator saw “Rolldown failed to resolve import mermaid” and the private chain still finished successfully.
I reproduced the missing import with a private HOME and a PATH limited to the Node installation and system tools.
I installed the lockfile from `1cb8e9af` and built the web sources from `0589e87b`.
A fresh npm ci with the latter lockfile then built the static site in a separate directory.
The old installation still lacked Mermaid.
The private chain was inspected only.

At `2b27e44e`, Makefile lines 56–60 built the workspace against existing modules.
The sharing check at lines 79–88 compared tracked lockfiles without checking which one was installed.
A private script printed its failure in a successful shell branch.
The existing upgrade test started with built assets, leaving both dependency preparation and the outer exit status outside its scope.

### Installation rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Refresh pinned tools and build with private locked dependencies | Handwritten Rust preparation | Reads Git, tool versions, installed files and command exits | Changed tool and web pins, live link and stale share fixtures |
| Retain affected units across retries | Handwritten upgrade adapter | Observes and controls systemd and persists the previously active names before stopping them | Failed unit absent from a later active list |
| Confirm the requested revision before announcing installation | Handwritten Rust preparation | Requires successful child exit and an exact filesystem reading | Failed child after switch and successful child with wrong revision |
| Expose the unresolved marker on the board until confirmed recovery | Handwritten snapshot and polling tag | Local file observation remains available across service restarts | Restart, conditional poll, text board and successful retry |

Two design reviewers asked for installed lock evidence, bounded staging, pinned tool checks, saved unit names and a single success announcement.
The [guide](../../Landing.md) covers retained state and recovery.
The process tests run the actual Makefile with disposable commands and exercise the real controller.
The systemd boundary uses a fake service manager.
A live upgrade remains an operator action.

### Controller absent at the first attempt

Review of `94c5bf70` found a second route to false success.
An empty active-unit list and no saved names meant the installer never probed a service.
The test for extension synchronization already supplied that input but inspected only the synchronized files.
Adding a first-attempt refusal assertion failed with “upgrade accepted an empty active unit list” under the isolated Rust test launcher.
The installer now requires the workspace controller before preparing the release and checks every affected unit on each poll.
It verifies the staged and active revision before removing older releases.

## Source inventory after integration

Verify run 48918414634 rejected the integration at `3f742c1` in Makefile line 213.
Merging `83bb4f1` into the head of PR 245 produced the identical tree `ffe9c623`.
With a temporary HOME and PATH limited to /usr/bin and /bin, the checkout's `target/debug/ac docs sources` exited 1 on that tree.
The same three diagnostics appeared locally and on GitHub.

| Surface at that tree | Measurement | Disposition |
|---|---|---|
| `crates/ac-cli/src/docs/sources.rs:72–76,177` | The scanner counts interpreter headers in Rust and skips ordinary Markdown. | Correct rejection of executable fixtures. Editing the guide would leave all three failures. |
| `upgrade_make.rs:8` and `landing/manual_tests.rs:72` | Each wrote scripts from a new header. | Replace both with a [Rust executable](../../../tools/landing-fixture.rs) linked under the command names inside each temporary directory. |
| `upgrade_test.rs:55,86,91,185,326` | Five service stubs exceeded the two recorded at the base. | Move all five to the same executable and remove the retired inventory row. |
| `Makefile:59–91,106–125` | The count at `sources.rs:186` covers a whole Makefile, so review must inspect new control flow inside it. | Move dependency selection and staging to [Rust](../../../tools/prepare.rs). Keep the installation marker before compilation so a compiler failure is visible. |

The previous successful run on `0fa2b741` as base lacked the new source gate.
Testing against the new base exposed a subject defect, with no change needed to the scanner or the Lean allowance.
The local check then measured 164 paths against 165 and `make docs-verify` passed.
The workflow still invokes the same test suites and compiles the standalone tools first.
The remaining legacy Make and workflow migration belongs to the Rust build task.

Both design reviewers required evidence across the compilation boundary.
The isolated upgrade fixture supplies the compiled preparation tool through a compiler double, because the test namespace excludes the host toolchain.
A failed compiler, failed dependency install and wrong requested revision must leave the worker link intact and the upgrade pending without starting the installer.
The controller test reads that condition again after restart.
The positive path checks the installed revision before announcing success.
The real web bootstrap and lock comparison run in the development checkout.
These checks provide no evidence of a production installation.

## Screen comparison

At `c6d08631`, replaying the web names from PRs 272 and 277 through the [manual fixture](../../../crates/ac-cli/src/workspace/landing/manual_screen_tests.rs) produced `decision clear=false` and no merge request in either case.
The same run with a guide outside the web tree reached the simulated merge.
The isolated Rust launcher supplied a private HOME and restricted PATH in the worker slot.

| Surface at that revision | Detection gap | Prevention |
|---|---|---|
| `manual.rs:117–140` | The path prefix included all documentation | Observe both names and keep a code rename in scope even when the destination is Markdown |
| `manual.rs:348–355` | A web path alone became a screen effect | Compare complete paired captures of the verified integration before asking |
| `manual_tests.rs:94` | The success fixture always had a rename out of web and an approval | Exercise documentation and equal images without any question, then a difference with a later unillustrated approval |
| `manual.rs:392–416` | The parents alone could not establish the installed tree | Compare the tree of the actual merge with the photographed Verify tree on both confirmation paths |

The [capture command](../../../crates/ac-cli/src/workspace/landing/screens/capture.rs) builds the first parent and then the two-parent merge in one private clone inside the comparison's staging directory, so it needs no [work slot](<../../../crates/ac-cli/src/slots/Slot Contract.md>).
It runs the existing [look driver](../../../web/playwright.config.ts) against separate copies of one newly seeded workspace with the same sample repository.
The sample covers level zero, a repository, a goal, a post-it, files and links at 390×844 touch and 1280×800.
Missing or malformed images cannot establish equality.
The comparison uses decoded opaque RGB bytes without a tolerance and records each input digest and exact count.
The red markers extend three pixels around changes for visibility.
The count excludes the extra marker area.

On the first replay of PR 277 at `dcf8ee9f`, the phone files drawer differed by 41,620 pixels.
The driver at `look.mjs:151–182` waited for visibility and photographed the drawer while it was moving.
The [drawer](../../../web/src/RepositoryFiles.svelte) animates for 180 ms.
Both product rule reports passed at different offsets.
Applying zero animation and transition duration to both temporary builds and seeding after compilation gave twelve equal pairs.
Adding a single fixed red pixel to the rendered page in a disposable integration produced exactly one changed pixel per image and six difference sheets.
Installed photographs keep their normal behavior.
This measures still images only.
Main must check motion, other states, the rule reports and effects outside the sample separately.
Dynamic content or an unsettled render can still produce a difference.
Inspect the cause before asking and never discard differing pixels.

Both independent design reviewers identified an approval without evidence as a counterexample.
One also identified the recovery tree gap.
The [procedure](../../Landing.md#decision-and-merge) now requires main's private comparison even with an affirmative answer for web code.
Land recomputes the comparison before the final PR, workspace and review reads.
The latest qualifying approval must include every generated sheet by content digest.
An explicit decision, earlier refusal or pending question still binds on equal images.
The hold and successful result carry the comparison through recovery.
This assumes trusted local builds, driver and private evidence under one operator.
The automatic provider remains outside this check and off pending its own qualification.

### Missing rename source

The shipment review of `536d69e3` identified a missing observation.
The GitHub projection in `github.rs:83` omitted status, so a renamed guide without a source name looked like an ordinary guide at `manual.rs:128`.
In the isolated Rust launcher, `renamed_document_with_missing_source_cannot_hide_web_code` returned a simulated merge with no screen evidence on that revision.
The fixture establishes the consequence of an incomplete row only.
No live occurrence was established.
The projection now includes status and requires the source for a rename before classifying either name.

### Shared web inputs

[Review of PR 287](https://github.com/spilist/agent-company/pull/287#issuecomment-7647630331) identified a shipped input outside the original prefix.
The [workspace page](../../../web/src/routes/+page.svelte) imports the [viewport fitter](../../../vendor/overlord/web/src/viewport.ts).
At `fe71675c`, the isolated Rust fixture `vendored_viewport_and_moves_require_a_comparison` reached a simulated merge with no comparison for that file alone.
The prefix check at `manual.rs:133` missed the other source tree, and the existing rename fixture used only a local component.
The same observation now covers both names in the entire vendored web tree, including the theme and shared components.
The fixture requires no reservation for a change or move without photographs and a routine merge for a guide.

## When main is also the reporting worker

A base advance can leave an approved head with a current independent review and an obsolete receipt in the report.
Replacing the report also replaces the subject of the decision.
The [manual procedure](../../Landing.md#decision-and-merge) lets that reporter supply fresh evidence explicitly.
The [receipt adapter](../../../crates/ac-cli/src/workspace/landing/manual_receipt.rs) checks continuity of a clear review.
The existing clearance rule still consumes one review result.
The [boundary fixture](../../../crates/ac-cli/src/workspace/landing/manual_review_tests.rs) first refuses a stale receipt, a different actor, a different report, stale supplemental evidence and a refusal before checking the saved receipt on success.

## Install decision

Every changed screen and every `decision` report used to wait for the commander.
The precedence rule accepted only a commander question, so a routine change with a visible difference needed the commander's answer.
The legacy orchestration had the same cause: a deliberately coarse directory boundary that required operator agreement for any change in its web tree.
Main now [decides routine installations](../../Landing.md#who-decides) on its own question and records its grounds.
It asks the commander only when it judges that it should.
Nothing infers importance from pixel counts or wording.
Changed pixels and a `decision` report still need a recorded choice, but main can make it.

The two design reviewers found four ways around commander decisions:

- main withdrawing a commander question;
- an explicit replacement of an answered `Hold`;
- a commander message outside any question;
- a permanent veto after a single commander question.

Main's corrections on the task added two more constraints:

- An earlier approval of another head must neither carry over nor block main.
- A question withdrawn on an older report, such as the one on PR 371, must not block later reports.

A commander question on the current report that main withdrew now holds a routine landing as well.
Only the commander settles it.
A commander answer other than the exact install option, such as a conditional free-text reply, also counts as a refusal across reports until the commander approves. This keeps conditions from being read by wording.
Authorship comes from the server's write-time record in the comment source. Show projects it as `main_at_write`, and it is never inferred from commission intervals.
The [review decision](#review-meaning) reads the same projection. `landing_review` only marks the record kind.

### Install decision rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Latest decision in asked order, folded separately for the commander and main | Lean `latestDecision` with ordering theorems | — | none beyond the JSON boundary |
| Main's choice needs its own question, both records written as main, grounds and no later commander message | Lean `mainEligible` | — | none beyond the JSON boundary |
| A commander question counts until the commander settles it, on this report or while it is open | Lean `commanderUnsettled` | — | none beyond the JSON boundary |
| Final result: the commander's choice on this report wins. A hold or unsettled question bars main and needs a decision. Pixels, a decision report or any record need an approving choice | Lean `installClear` composing `installDecision` and `decisionClear`, called directly by Rust | — | existing screen fixtures |
| A question for someone else never replaces a commander question | Lean `displacesCommander` with the landing rules | — | process test |
| A commander hold on any report of the task: the latest answered commander install question, judged against its own offered option, folded by `latestDecision` with report and supersession ignored | Handwritten `decision_for` feeding Lean `latestDecision` | Needs each question's own `Install <commit>` option and linked answer from show | install fixtures |
| Settled by the commander: a commander withdrawal, or a commander successor that offers the same report's exact install option when the original was an install question. A commander withdrawal also removes the question from the commander's choice | Lean `carriedBy` and `commanderUnsettled`, fed by `decision_for` | Follows `superseded_by` and `withdrawal.actor` across show rows | install fixtures and process test |
| Quiet window: no commander comment on the task thread after the sequence of main's question comment | Handwritten `decision_for` feeding Lean `mainEligible` | Compares comment sequences in show | install fixtures |
| Read show JSON: linked comments, offered option, images | Handwritten `decision_for` | Parses the workspace wire format | [install fixtures](../../../crates/ac-cli/src/workspace/landing/manual_install_tests.rs) |
| Write-time authorship across relief, replacement refusal | Handwritten store projection and question operation | Process and store boundary | [process test](../../../crates/ac-cli/src/workspace/command_test/install_question.rs) |

Both the manual and queue paths call the same `decision_for` on a fresh view before reservation. The queue calls it again before launching installation.
A choice that stops being clear after the merge leaves the change merged and uninstalled.
