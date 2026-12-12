Manual landing uses a single operator and the repository's existing worker and GitHub commands.
The [guide](../../Landing.md) owns the procedure.
The [Lean rules](../../../crates/ac-cli/src/journal/spec/Landing.lean) require distinct blocker coverage, choose the latest applicable decision in workspace order and require all six observed merge conditions.
The GitHub and workspace adapters own the wire formats, effect requests, durable hold and recovery observations.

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
| `landing/manual.rs:64` | Same count and ID could hide new text | Include the body digest and compare the fresh evidence at line 275 |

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
| Count distinct answers and apply pending questions, decision precedence and approval | Lean allAnswered, blocksLanding, latestDecision and decisionClear | Already modeled | Translated rule comparison |
| Observe each page of current and previous names and flag paths under `web/` for decisionClear | Handwritten screen_files in the manual adapter | The repository layout and GitHub rename fields supply a minimum screen signal, supplemented by main's judgment of other effects | Rename out of web and incomplete file list fixtures |
| Read comment order, author, timestamps and body digest | Handwritten review adapter | GitHub supplies comment identities and edits | Edited review and answer fixtures |
| Persist a hold, send a pinned merge and confirm ordered parents | Handwritten manual adapter | Filesystem and remote effects under the single operator assumption | Lost reply, red main and reversed parent fixtures |
| Read the PR association and the successful job's event identity | Handwritten [GitHub adapter](../../../crates/ac-cli/src/workspace/landing/manual.rs) | REST job and step fields are provider observations | Fake GitHub through the merge request boundary |

The [workflow](../../../.github/workflows/verify.yml) names the tree recording step with the event's PR number, base SHA and synthetic merge SHA.
The job supplies its head SHA.
The adapter checks these fields on the selected run without relying on the optional status publication.
The [fixture](../../../crates/ac-cli/src/workspace/landing/manual_tests.rs) holds on a stale or missing association base, a current association with a stale or absent event stamp, a skipped step and a later base change.
Each refusal leaves no reservation or merge request.
The matching case still recovers a lost merge reply.

The review receipt already binds the base, and the final PR read checks it again against green main.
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
The fixture checks both a new blocker and a changed clear review for zero reservations and merge requests.
This narrows the interval for late edits.
Neither the single operator nor the post-merge parent checks can freeze review edits after the last read.
The [operator procedure](../../Landing.md) covers that remaining limit.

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
| Refresh pinned tools and build with private locked dependencies | Handwritten Makefile | Reads Git, tool versions, installed files and command exits | Changed tool and web pins, live link and stale share fixtures |
| Retain affected units across retries | Handwritten upgrade adapter | Observes and controls systemd and persists the previously active names before stopping them | Failed unit absent from a later active list |
| Confirm the requested revision before announcing installation | Handwritten Makefile | Requires successful child exit and an exact filesystem reading | Failed child after switch and successful child with wrong revision |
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
