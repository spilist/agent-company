The [ac queue](../../Landing.md#automatic-queue-handoff) serializes final validation through confirmed installation.
Reports can finish review against an obsolete main. A saved check grants priority only.

## Waiting for decisions

The old seat test counted three delivered commits as installation load even without a handoff.
Both local and peer pickup counted every unassessed result. The supervisor treated a review in progress as the only active owner, so a question on the oldest report kept later PRs from starting.
The original fixture asserted that second publication must wait. That missed the distinction between checking an integration and sending a merge.
The [saved checks](../../../crates/ac-cli/src/workspace/landing/checks.rs) keep the head and screen evidence for a decision until it clears.
The shared store lock covers selection through cleanup. Only final validation takes a durable fence.
A restart resumes the fence owner. A pending Git hold always goes through readback.
Both versions sync the hold before sending a merge. With both filesystem reservations absent, a fence still naming the current report commit can return to checking. A different commit or an orphaned file requires reconciliation.
Parked decisions share one workspace view per pass. Each final validation still reads fresh evidence.
A damaged decision record holds its own report while later candidates proceed.
Changed main invalidates ready snapshots on installation. Final validation also recomputes the integration and checks the exact pair.
An old answer cannot approve a new integration.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>) describes which work defers while the queue drains.

## Publication drift

A report can survive several base changes. The queue tracked its newest attempt and left earlier PRs open.
Counting green runs hid the problem. The first investigation identified the repeated work, yet publishing continued while the fix waited for review in the same queue.

Main owns reconciliation. Check the provider independently of the queue on handoff and after a base change.
One bounded listing of open integration PRs can expose three conditions.
Compare the first parent with the current base, group by the second parent to find repeated source commits, and count integrations with pending CI.
A stale base, repeated source or overlapping CI warrants inspection. A partial listing or missing parent means unknown.
An open count alone cannot distinguish a parked decision from a duplicate.
Route one [standing condition](../../../web/Workspace.md#show-standing-conditions) to the current main for the episode.
Verify receipt on the board and recovery on the next complete reading.

If work is multiplying, pause publication before waiting for a queue repair.
Preserve any merge or installation hold. Match the report, repository, exact head and both parents before retiring an obsolete PR.
Keep the review trail and source branch. Never infer approval from an earlier head.
The queue re-reads the PR before closing to check its state, exact head and main base target; that narrows the stale read window but does not make the closure an atomic conditional request.
After resuming, compare distinct reports integrated and installed with PRs and CI runs per report, and check the oldest waiting report.
A quiet queue that installs nothing still needs attention.

On 2026-12-18 main closed 79 of 80 open integration PRs by hand.
Each had a second parent that was already an ancestor of main, and its task was accepted or cancelled.
The remaining PR carried a commit that never reached main for a task still waiting.
The queue now [retires](../../../crates/ac-cli/src/workspace/landing/retire.rs) such a PR itself, as the [landing guide](../../Landing.md#superseded-integrations) describes.
Closing only what the queue had just merged would have missed a commit that landed through a later repair of the same task, as PR 877 did, and anything a restart skipped.
So every sweep judges each open PR again from Git and the journal and keeps no list of its own.
The publication identity is the receipt: the branch name is a digest of report and base, and the same two parents rebuild the same commit.
The latest report of an unfinished task is never closed before its installation whatever its ancestry, because a closed integration is a terminal hold the queue does not reopen.
A sweep takes at most ten closures while it holds the store lock, and the next pass continues.
The standing-condition form stays quiet for a PR that only waits, since a line for every repair round would repeat the attention this change removes.

## One publication lane

This records why publication was limited. The limit is now [two lanes](#two-publication-lanes).

A merge moves main and invalidates every integration verified against the old base.
Before the lane, a pass started a publication for every report that had no saved check, so four reports opened integration PRs on one base and all four were rebuilt and verified after a single merge.
The #387 to #403 operation shows the shape: four integrations created within nine seconds on `f5ccd4ab`, one merge, then four rebuilds on `3ccddf68` whose report diffs were byte-identical (#388 and #393, #391 and #392), and further waves after each later merge.
The [landing guide](../../Landing.md#automatic-queue-handoff) owns the queue procedure.

`checks::select` records one publication lane in the saved check (`publishing`).
The recorded holder resumes after a restart, and a merge or installation requires the fence owner.
A CI run in flight, a capture, an unknown creation reply, a merge hold and a pending external or main review keep the lane because releasing any of them would let the next report publish on the same base and make the first merge discard the verified pair, which is the cost this change removes.
A failed read of the PR, Verify or review leaves the current publisher in place until it can observe the result.
A report parked on a decision yields the lane, as do confirmed review blockers, conflicts, failed or infra Verify runs, screen failures and final checks that find a changed base or an unmergeable PR.
A run that never appears for a fresh head is indistinguishable from one still starting without the time threshold the requirement forbids; that state keeps the lane and main reconciles it, as it already does for an uncertain merge.
After confirming the run cannot appear and no merge or installation is in flight, main can close the exact unmerged integration PR.
The next lookup checks the repository, branch, base target and head and requires an explicit null merge timestamp before yielding to another report.
An incomplete response, a mismatched head or a lost reply keeps the current publisher. A merge or installation reservation still requires its usual readback.
The queue never reopens the closed PR. Main can reopen it on the same base to resume. A later base creates a different integration if the report remains eligible, so reject the report to retire the work itself.
The fixed batch rotation test missed starvation under continuous arrivals.
With A and B waiting and one arrival after each claim, the old SQLite selector chose A B C D E F G H.
Every arrival had zero attempts, so the old `serialPrefer` displaced every retry of equal priority.
The journal already orders deliveries. Each claim now records the latest journal sequence and its turn in the same writer transaction as publication.
Within that sequence deliveries precede claims, and successive claims rotate in turn order even when the journal stands still.
Reopening SQLite between turns gave A B A C B D A E. A replacement starts at its own delivery.
The bound applies while a report stays eligible and the group keeps getting turns. Ownership, priority and stale decision limits remain separate.

The [five-report experiment](../../../crates/ac-cli/src/workspace/landing/checks_tests.rs) applies the selection code to five routine reports.
Before and after the rotation change each published once, waiting zero through four other publications in order. Publishing every remaining report after each merge would require 5 + 4 + 3 + 2 + 1 = 15 integrations.
These counts describe a model. Wall-clock savings depend on how long each integration waits.

Four reports waiting on an old base gave three outcomes in a separate SQLite experiment.
Leaving all four parked produced no merges. Reopening every stale decision produced ten publications for four merges. Reopening one at a time took four publications for those same merges.
The experiment supplied its own approvals and advanced main after every merge. Its counts depend on that order.
The [Lean rule](../../../crates/ac-cli/src/journal/spec/Landing.lean) `serial_reentry_exactly` covers every combination of clearance, a missing main choice, a moved base and another pending choice.
The model checks interleavings and rejects unbounded re-entry, a permanent stale wait and reused approval. The Git fixture still checks the actual publication order and branch count.

The [server fixture](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) covers a different case.
Two decisions remain open, a third report lands, and the fourth fails its screen comparison.
The fifth can then land before the fourth gets a new head. That extra publication lets other work proceed.
[SerialPublication.tla](<../../../crates/ac-cli/src/journal/spec/SerialPublication.tla>) models two bounded publications, one merge at a time on the main it was checked on, the parked yield and the re-entry of a decision whose base main has passed; each variant violates its invariant, and the model is registered in the journal model list.
A failed final validation drops the previous readiness before the next selection.
An equal-priority candidate already waiting at the claim then outranks the failed attempt. An outstanding merge still owns its fence.
The Rust tests and the server fixture exercise persistence, restart and supersession.
The worker host could not run the full gate: `cargo xtask verify` stops at Isolation on macOS.
The delivered candidate ran `cargo test --lib` (252 passed), `cargo xtask formal`, `cargo xtask freshness`, `cargo xtask model-journal`, the document checks and the raw server fixture; the fixture reached the web-driver wait that also fails on the unmodified baseline, so the Linux full gate and the completed fixture remain for the consumer.

| Surface | Observation | Check |
|---|---|---|
| Supervisor | Two in-flight publications preceded one installation | The lane is one saved flag; the [server fixture](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) checks the exact remote branch count per turn and one publisher through the parked and merge turns |
| Publication | A merge reply in flight did not stop a second publication | `serial::publish` refuses while the Git hold exists and reports the held queue |
| CI | A failed Verify run held the lane open forever | `verify` returns pending, failure or infra; a failure or infra retries with the run identity and releases |
| Review | A missing review released the lane and the next merge discarded it | The review wait is a flight fact; the fixture serves the review only after CI success and checks the lane and branch count |
| Rotation | A damaged or stuck report could hold every later report | Each claim goes behind current waiters. A damaged parked check leaves other reports eligible. |

The first deployment drains the existing open integration PRs once: their saved checks belong to the old rule, and the merge that follows the upgrade deletes them as before.
The lane does not close those PRs. The retirement sweep closes each one once its report's commit is on main.
A report that loses eligibility while publishing (`serial::eligible` stops matching) releases the lane and may leave its integration PR open; the next merge also discards its saved check.
That orphan stays open with its reason in the hold log until its commit lands or the operator closes it.

## Two publication lanes

One lane made every failure a wait for everyone.
Between 2026-12-19 21:36Z and 2026-12-21 21:36Z, 171 integration PRs produced 56 merges, and the 115 others held the lane for 30.1 of 48 hours.
A lane also ignored a blocker main had already recorded until Verify ended.

Three designs were compared by a simulation fed with those measured failure times.
It leaves out main's own delay and an empty queue, so only the ratios mean something.

| Design | Merges per hour | PRs per merge |
|---|---|---|
| One lane | 1.85 | 2.4 |
| One lane, freed on main's blocker | 2.52 | 2.4 |
| Two lanes, freed on main's blocker | 3.16 | 3.9 |
| Three lanes, freed on main's blocker | 3.46 | 5.5 |

Two lanes keep most of the gain. A third adds 9% more merges for 39% more CI and reviews per merge.
Stacking the second integration on the first was rejected: more than half of the first ones fail, and each failure would discard the second.
Both integrations are therefore built on the same current main, and a merge costs at most one rebuilt integration.

The [selector](../../../crates/ac-cli/src/workspace/landing/lanes.rs) resumes every recorded lane and claims free ones up to Lean `serialRoom`.
The merge hold and installation fence are unchanged, so one report merges while the other lane keeps its binding and waits.
GitHub keeps a PR's `base.sha` at its creation value after main moves. The queue's own fetch of main at the start of each publication step is what detects a stranded integration.
A lane gives up an integration only after its Verify run ended or GitHub accepted the cancellation. Runs GitHub is still stopping can briefly exceed two.
A run that is not listed yet, or a rerun the queue requested and GitHub has not shown, keeps the lane, because releasing it would let that run start unowned.
A withdrawn report whose PR creation is unconfirmed is reconciled the same way. A listed PR is recorded as confirmed before its creation file is removed. Without that record, a missing creation file proves that nothing was asked, because the file is written before the request. A request still unseen after half an hour is treated as lost. If its PR appears later, its run is unowned but can never merge. A PR of a withdrawn report that GitHub gave no Verify run for half an hour after its creation is treated as having none.
Main's blocker is read before any failed or cancelled run, so a restart after the cancellation still sends the blocker to repair.
A withdrawn report whose PR creation is unknown now costs its own lane. It used to stop the whole queue.
A stale decision counts as awaiting main's choice while a lane still checks it. Without that, both lanes could re-enter one each.

The [process tests](../../../crates/ac-cli/src/workspace/command_test/serial_queue/lanes.rs) give each integration its own GitHub state and restart the controller between effects.

After installation, compare merged integrations per hour and the run time of failed ones with the 48 hours before 2026-12-21 22:20Z: 167 integrations, 57 merged, 1.19 per hour, 18.7 run hours in the 110 failed ones, median 9.4 minutes.
Read them from the `pull_request` runs of Verify on `ac-report-*` branches, from `created_at` to `updated_at`, matched to merged pull requests by branch.

Known limits:

- A ready integration in one lane can merge while main is deciding on a parked one, which then needs a new integration and choice.
- Screen comparison runs inside the supervisor pass, so a slow build delays both lanes.
- A crash between recording completion and removing the hold files still needs the manual reconciliation in the landing guide.
- A failed Verify keeps its lane for the one automatic rerun, up to half an hour if the rerun never appears. The simulation predates that rerun, so measure its lane time separately.
- Closing a PR before GitHub lists its run frees the lane at once, so that run can start unowned. It can never merge.
- The age of a creation file is its modification time. A time in the future holds the lane until the clock passes it by half an hour.
- When a withdrawn report's commit is reported again on the same base, both PRs share one head. Verification reads only the newest run of that head, so the new report can wait until main moves.
- Main receives more integrations to judge. If its verdicts regularly take longer than Verify, return to `AC_LANDING_LANES=1`.

## Resuming after progress

The [clock](../../../crates/ac-cli/src/workspace/server/clock.rs) sleeps between passes even if the previous pass unlocked its next step.
The [step](../../../crates/ac-cli/src/workspace/landing/step.rs) now signals progress after the transaction commits. A completed install also needs successful hold cleanup.
The clock can make one extra call to the [supervisor](../../../crates/ac-cli/src/workspace/landing/supervisor.rs) before sleeping.
That call takes the lock again, authenticates the current main and repeats selection, including the check for notices due after installation.
It inherits no authority to merge or install. A pending check, an unreadable response and a repeated wait alone produce no signal.
Losing a signal to a restart leaves the normal scan responsible for the saved state.

The [process fixture](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) used to erase publication requests after observing a completed installation.
An immediate next publication could already have appended its request. The fixture reads the request for each turn from the complete sequence and checks its parents.
On Linux the seven-turn case took 205 seconds before this change. With immediate follow-up, both that case and the closed-integration case finished in 180 seconds together.
In a separate run, a temporary trace measured from a committed step or completed cleanup to the next configured call.
All seven changed checks, one screen receipt, three new installation fences and three cleanups had a gap of one to two milliseconds.
Eight pending CI readings and 22 in-flight waits kept gaps of at least two seconds.
These are isolated observations with a simulated provider. They give no bound on a hosted run.

The [screen builder](../../../crates/ac-cli/src/workspace/landing/screens/capture.rs) keeps the comparison checkout on one revision until both Cargo and the workspace build finish.
The two revisions still run in order. Only success on both sides of a build allows copying the executable and assets.
With the same checkout and output paths, fresh Cargo targets and cached packages, a local build took 33.7 seconds concurrently and 42.8 seconds serially.
The executable and all 131 asset hashes matched. An isolated two-process probe required each program to observe the other starting.
The serial implementation timed out. With the new order either command could fail while its sibling finished, and neither failure created a comparison output.

## Evidence

A replay of the two parents of PR #285 with Git merge-tree produced the actual merged tree `84576e34`.
The same operation on `d4f32eac` and `922847d` found three conflicts.
A moved base alone cannot distinguish those outcomes.
The manual verifier correctly refuses an event for an older base.
At the original revision `86ada1f0`, [supervisor](../../../crates/ac-cli/src/workspace/landing/supervisor.rs) iterated every report at line 184.
The [generic provider](../../../crates/ac-cli/src/workspace/landing/github_provider.rs) could start its internal reviewer before publication at line 454, published the report unchanged and looked up workflow conclusions for that tip.
The [concurrent PR fixture](../../../crates/ac-cli/src/workspace/command_test/builtin_github_test.rs) at line 512 expressly expected concurrent PRs.
That contract remains available to other repositories.

| Surface | Missing observation | Check |
|---|---|---|
| Worker handoff | A worker PR already consumed the first review | Explicit queue launch instructions and one public handoff row with passing gate |
| Review | A new integration could inherit approval for the report | Ask for the integrated head even on interaction-only changes |
| Installer | A green push could describe the previous merge | Hold through the exact push, primary checkout, successful unit and installed revision |

The [server fixture](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) uses Git, a local bare repository and six reports forked from the same base. Two decisions stay open as independent routine reports proceed.
The GitHub double loses creation and merge replies.
After restarting the controller, a late blocker and then the old green push leave the hold intact without requesting repair.
The fixture supplies the matching push and checks each installation, the integration parents and the absence of a worker repair.
The older manual report stays out.
GitHub, systemd and build commands are doubles.
Live service qualification remains with main on first use.
An earlier fixture removed the evidence of a merge before installation, correctly leaving it unconfirmed.
A thirty-second polling interval also exceeded the fixture wait across multiple passes.
The supervisor now checks progress at five-second intervals or on workspace changes.
The first suite run exposed two fixture errors.
The test Git wrapper shadowed the upgrade fixture's common-directory response, so it now dispatches on the queue fixture environment.
The simulated unit ran the entire installer inside the launcher's two-second budget and the supervisor observed an unknown unit.
The double now starts the job in its own process group as the service manager does.
The test still requires the new runtime revision.

Running the first activation example in an ordinary Bash shell with a pending merge reached a simulated service restart.
The revised example runs its checks in a subshell.
In a disposable repository a pending merge, red hold, pending installation, dirty checkout, worker branch, different settings path or existing provider each returned failure with unchanged settings and no restart.
A space in either saved path also broke a second Bash shell after a simulated restart.
The block now rejects both paths before writing and the second shell loads the unchanged file.
In the clean case the block requested a restart and the second shell read both exact paths.

## Rule placement

| Rule | Owner | Boundary observation |
|---|---|---|
| Eligible handoff, owner or oldest ready report, load, held attempt and repair | [Landing.lean](../../../crates/ac-cli/src/journal/spec/Landing.lean) | The supervisor reads report order and the gate table under the writer transaction |
| Publication lane, parked yield, rotation by journal sequence and claim order and lane release | [Landing.lean](../../../crates/ac-cli/src/journal/spec/Landing.lean) `serialPrefer`/`serialRelease`, [checks](../../../crates/ac-cli/src/workspace/landing/checks.rs) and [supervisor](../../../crates/ac-cli/src/workspace/landing/supervisor.rs) | The selector reads each position by report key. Claim counts remain diagnostic |
| Immediate follow-up | [Review.lean](../../../crates/ac-cli/src/journal/spec/Landing/Review.lean) `serialRescan` and `serial_rest_iff_unchanged` | Rust observes committed changes and bounds the extra call. The theorem covers the four inputs. |
| At most two publications, a parked report not holding a lane, and a merge only of the integration checked on current main | [Landing.lean](../../../crates/ac-cli/src/journal/spec/Landing.lean) `serialRoom`, [SerialPublication.tla](../../../crates/ac-cli/src/journal/spec/SerialPublication.tla) | The concurrent, stale-ready, parked-lane and stale-merge variants violate BoundedPublication, ParkedNotHolding and MergedOnMain |
| Main's blocker precedes the Verify state, and an abandoned run is stopped before its lane is reused | Handwritten in [manual](../../../crates/ac-cli/src/workspace/landing/manual.rs) and [stale](../../../crates/ac-cli/src/workspace/landing/stale.rs), since GitHub's replies are outside the model | The blocker process test refuses a cancellation, then restarts after one |
| A parked decision waits only on its own base, re-enters for main's missing choice once main moves past it without reusing an approval, and at most one such re-entry awaits a choice per base | [Landing.lean](../../../crates/ac-cli/src/journal/spec/Landing.lean) `serialParked`, [SerialPublication.tla](../../../crates/ac-cli/src/journal/spec/SerialPublication.tla) with four reports, [stale](../../../crates/ac-cli/src/workspace/landing/stale.rs) and [checks](../../../crates/ac-cli/src/workspace/landing/checks.rs) | The reused-approval, unbounded and reentry-race variants violate NoStaleApproval and OneRequeuedAwaiting; StaleHasExit pins the re-entry guard and the server fixture shows the wait end; holds are fixed per behavior; the base relation is local Git ancestry; #587's pre-upgrade check without a receipt still preflights once on the current base before the rule applies |
| Closing a superseded integration PR, and when the sweep may read the provider | [Retire.lean](../../../crates/ac-cli/src/journal/spec/Landing/Retire.lean) `retirement` with `retirement_closes_exactly`, `held_is_never_closed` and `unmerged_is_never_closed`, and `retirementDue` | Identity, ancestry, the queue's hold on the report and the task phase come from Git, the provider listing and the journal in [retire](../../../crates/ac-cli/src/workspace/landing/retire.rs); its test runs one sweep on a real repository against a provider double |
| CI outcome pending, failure or infra | [verify](../../../crates/ac-cli/src/workspace/landing/verify.rs) and Landing.lean `serialAction` | The workflow run, conclusion, run identity and failed job names come from the API, never from message text |
| Only one reservation through installation | [SerialLanding.tla](../../../crates/ac-cli/src/journal/spec/SerialLanding.tla) | The early-reservation variant violates OneTurn |
| Integration identity and conflict | [Git adapter](../../../crates/ac-cli/src/workspace/landing/serial.rs) | Git supplies the merge result and exit status, object IDs and clean checkout |
| Publication and lost responses | [Publisher](../../../crates/ac-cli/src/workspace/landing/github_publish.rs) | The branch and creation marker use a digest of report and base, with a reproducible integration commit |
| Verify, review, approval, pictures and readback | [Manual landing](<Manual Landing.md>) and Landing.lean | The API and filesystem supply exact event, receipt, pixels, parents and tree |
| Installation through restart | [Installer](../../../crates/ac-cli/src/workspace/landing/installer.rs) | The detached unit rechecks the database fence and checkout and the supervisor reads the unit and runtime revision |

The controller is the sole authorized writer to main.
The GitHub merge request pins the head only.
A race with another writer can leave a merge on main that fails readback and requires reconciliation.
Still captures do not exercise interactions.
The worker must classify those effects and main must provide the grounds and decision.

## First automatic comparison

The first web landing exposed a gap between the [screen gate](<Manual Landing.md#screen-comparison>) and its producer.
The queue must use the comparison of the exact verified integration before merging and must keep polling while an approval is missing.
At revision `da50ba72` three observations explained why a routine change still needed attention.

| Surface | Observation and detection gap | Repair and check |
|---|---|---|
| [GitHub double](../../../tools/landing-fixture.rs) lines 49 and 95 | With stdin paused, the PR marker existed at zero bytes and a JSON reader failed. The [queue test](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) at lines 96–98 treated existence as completion. The fixture broke its own invariant. | Stage both PR and merge requests next to their destinations and rename after EOF. A split input probe observed neither marker early in 100 runs per marker and read the full body each time. The test also publishes changing API responses by rename. |
| [Submission](../../../crates/ac-cli/src/workspace/landing/manual.rs) lines 312–323 | The queue passed web changes to a reader that correctly required pictures. Only the worker command produced them. The server fixture used a nonweb path and the manual tests supplied the pictures. | After Verify and Ready review, check the fetched merge, parents and tree before invoking the [shared capture](../../../crates/ac-cli/src/workspace/landing/screens/capture.rs) from the configured checkout. A fresh pass validates the evidence and rechecks authorization. A missing trial can be produced, while a damaged one stays held. |
| [Serial polling](../../../crates/ac-cli/src/workspace/landing/serial.rs) lines 214 and 313 | Both PR and report errors went directly to stderr on every pass. The journal repeated the same missing comparison request and in-progress CI reading. Tests checked presence alone. | The supervisor remembers the last hold for the lifetime of its polling loop and clears it on progress. The fixture observes two failed builds, one diagnostic and a later distinct Verify hold. |

The split input probe used a temporary home and a path containing only the fixture and system tools.
The isolated server test uses the [test launcher](../../../tools/isolated.rs), a local Git origin and synthetic browser output.
A wrong PR merge stops before building.
Failed builds release the slot and staging directory.
An additional probe caught two repeated browser errors on inherited stderr and two repeated installation errors from a late question.
The automatic driver now runs with bounded output and time, and the supervisor reports installation errors through the same hold log.
The fixture counts polls while the question is open and checks that installation waits until withdrawal.
The driver withdraws Verify during capture, and the queue leaves both the reservation and merge request absent.
Restoring Verify lets twelve identical pairs reach the installed revision without a restart.
A separate [submission test](../../../crates/ac-cli/src/workspace/landing/manual_screen_tests.rs) changes a single pixel and requires the illustrated answer for the integration head.
An explicit decision remains binding even without a difference.

A disposable replay of the first web trial with the real capture command and browser produced twelve equal pairs with zero rule failures on both sides.
This checks the producer separately from the server fixture.
The combined live GitHub and service path still needs observation after installation.
Manual submission continues to require operator capture, and other providers keep their own workflow.
The [landing guide](../../Landing.md#hold-or-disable) covers interruption and cleanup.

## Observing unavailable reviews

Under concurrent Linux verification the [built-in provider fixture](../../../crates/ac-cli/src/workspace/command_test/builtin_github_test.rs) failed all three unavailable-review cases.
A six-thread run of the provider cases reproduced the missing external review notice, while the invalid-output case passed alone.
The fixture sampled the conversation once after six seconds, independently of the supervisor's progress.
With the same six threads, the external review notice became visible after 8.88 seconds and all 14 cases passed.
This measures visibility in the fixture, not production latency.

The [supervisor's comment](../../../crates/ac-cli/src/workspace/landing/repair.rs) must reach the report's conversation before the test judges the hold.
The three cases now share the red-main observation loop and its deadline, then check that the report remains delivered and no merge was sent.
A missing notice still fails the test.
The changed-head cases have no required review notice and keep their separate negative check.
The serial queue fixture already waits for the pending review and checks the published branches.

## Repeated clock readings

The [silence interval](../../Landing.md#queue-silence-interval) needs a fresh main decision after every reset.
The first implementation timed the wait with the monotonic clock but identified its start in the receipt by UTC milliseconds alone.
A reset followed by clock rollback could give a later interval the same timestamp on the same boot.
The [collector](../../../crates/ac-cli/src/workspace/landing/absence.rs) then produced identical evidence, so the [verdict check](../../../crates/ac-cli/src/workspace/landing/external.rs) accepted the old decision.

To reproduce, keep the task, PR, revision, boot and UTC start fixed and replace the saved monotonic start with a different elapsed sample.
Before the fix, the [submission fixture](../../../crates/ac-cli/src/workspace/landing/manual_review_tests.rs) returned `ready=true`.
The existing forward clock jump test covered duration alone.
The receipt now includes the monotonic start in its digest, so the same submission requests review.
The merge and installation checks share the collector.
Manual submission uses the external discussion identity and has no timer.
The [serial fixture](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) also injects an inline comment between merge and installation and checks that installation waits for a new judgment.
These tests use local doubles and simulated samples.

## Fixture cost

The [server fixture](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs) is the longest workspace process test.
On one run in the isolated test environment at `3f59ed78` its seven turns took 16.5, 20.1, 50.1, 9.2, 27.5, 12.0 and 42.7 seconds.
Each wait of about six seconds was one pass after the [supervisor](../../../crates/ac-cli/src/workspace/landing/supervisor.rs)'s five-second sleep, and the assertions cost nothing measurable, so only a removed pass shortens the run.
After the three injected read failures of turn 2, the fixture waited for the next reading of Verify in progress before publishing success.
The review wait that follows already needs the same holder to read the Verify success of its own head, and checks the lane and branch count there, so that pass was removed.
That wait now counts a new missing-review line rather than any earlier one.
The earlier turn 2 reading of Verify in progress stays.
Turns 0 and 1 are decisions and later turns publish success within one pass interval, so it is the only routine report seen holding the lane while CI is pending.

The same faults were injected into the production code before and after the change.
Only the fourth row reaches the removed wait; the others show the rest of the fixture still fails at the same point.
The installation judgments of turns 4 and 6 come after turn 2 and are unchanged.

| Fault | Before | After |
|---|---|---|
| A failed GitHub read releases the lane | Fails at a failed read in turn 2 | Same |
| A routine report releases the lane while CI is pending | Fails at the lane check in turn 2 | Same |
| Main's judgment is reused for different evidence | Fails waiting for a new decision notice in turn 0 | Same |
| The holder never proceeds after a failed read in turn 2 | Fails waiting for the resumed reading | Fails waiting for the pending review |
| A parked decision keeps the lane | Fails waiting for the installation notice in turn 0 | Same |

A parked decision gives up the lane in `checks::record`, in `checks::select` and in the step's parked check.
Breaking the step's check alone, or with `checks::record`, left the fixture green before and after, so the last row breaks all three.
In three concurrent before and after runs on a shared host the test took 185.5, 191.6 and 180.7 seconds before and 178.4, 185.8 and 173.9 seconds after.
These are runs in the isolated test environment with simulated GitHub and systemd.

The removed pass repeated a later observation; no proof replaced it.
The Lean theorems hold for all inputs of definitions such as `queueStep` and `serialRelease`; the unproved [translator](../../../crates/ac-cli/spec/Translate.lean) emits their Rust, which is compared with them only on sampled inputs.
[SerialPublication.tla](../../../crates/ac-cli/src/journal/spec/SerialPublication.tla) and [SerialLanding.tla](../../../crates/ac-cli/src/journal/spec/SerialLanding.tla) check bounded models with no correspondence to the code.
The remaining turns observe adapter facts outside both, such as a failed read, the saved lane, Git parents, a capture, a notice delivery and a restart.
