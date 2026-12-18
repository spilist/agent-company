A main session needs evidence of progress even when nobody has opened a decision.
The [scheduler](../../../crates/ac-cli/src/workspace/schedule/mod.rs) now registers a goal sample three hours after first startup.
The daily retrospective keeps its own schedule.

## Diagnosis

A due device could record `ok` with no observation of a goal.
The [existing restart fixture](../../../crates/ac-cli/src/workspace/command_test/schedule.rs) demonstrated this with an empty journal.
Its checks covered run identity, completion and the next due time.
There was no producer of a comparison or a notice for old reports.
A schedule entry alone cannot establish that anyone considered an outcome.

## Reading the evidence

In [workspace show](../../../web/Workspace.md), inspect `.schedules[] | select(.device == "goal-premortem") | .premortem`.
The [sample](../../../crates/ac-cli/src/workspace/schedule/premortem.rs) keeps each open goal's accepted count, prior count and latest accepted assessment.
Compare `previous_open` with `open` even if no reports exist.
The task IDs link to the recorded requirements, active owner and any wait report with its resumption condition.
Follow `source` to the original and `latest_acceptance` to the assessment and report evidence.
Main checks product effect and what to do next even when the open set is empty.
A missing baseline is unknown.
A goal also appears on the first sample after closure.
Compare the goal ID with the mission's original and the task ID with its current requirements.
The comparison measures acceptance only.
It cannot establish deployment or product effect.

The first check targets reports awaiting judgment for at least three hours, even when another task progressed.
Two consecutive samples must show the same ready task, revision and generation.
Main gets one pickup check in `checks` once that task has been ready for three hours.
The clock starts at the current revision or at the rejection that returned this generation of the revision to ready.
A late first sample can shorten the time between observations without changing when the task became ready.
An open question pauses the check, and so does a thread hold, which keeps the work out of the pool. Main checks the machine's eligibility and slot holds before intervening.
A take, revision or later generation retires the old notice before delivery. No machine is selected by this check.
A running sortie seen without a report in samples at least three hours apart gets one progress check in `checks`.
Main verifies progress with the owner against the original. The elapsed time alone cannot establish a stall.
A wait, a report or a different sortie retires pending delivery. Compare `previous_open` with `open` to see which transition occurred.
A report starts its own review interval. Only an assessment can establish acceptance.
Each report records the judge, the next check for main and any blocking commander question or explicit installation hold.
The board and the scheduled observation read the same task, latest report, gate and queue snapshot through board::queue_steps, and the same recorded wait through board::recorded_wait, from every question and the task conversation's stored comments. The sample keeps only the status, publication flag and validated revision pair. Once a question is settled, a pending report carries the board’s next check with its final judge. The serial queue fixture compares both views while a report is parked. A saved head and base identify the version to recheck, and an ongoing publication calls for checking CI and external review.
After the queue finishes, main checks the installed result and the judge. An explicit hold takes priority on the board and in the sample. A delayed notice refers main back to the current goal board because the same report may have finished installation since it was sampled.
The sample does not tell main of that finish, because its notice belongs to the report, and `no_repeat` keeps a told report silent. The queue's own [installed-report notice](<../../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md#main-handoff>) carries that change once when main judges the report. While that notice can still reach main, or once main has acknowledged it, a pending premortem notice for the same report is not typed.
A sample cannot authorize a merge, installation or acceptance.
A notice links to a controller comment in the main conversation.
Use its ID in delivery attempts and check the current report before intervening.
A latest main comment provides a lead for inspection.
Neither a comment nor a delivery receipt proves intervention.
Departures distinguish an actual assessment, including rejection, from a report that simply ceased to be current.
The latest comparison is visible until the next sample, with previous samples retained in schedule runs.

## Recovery

The controller commits the sample, notice and next due together.
A missed interval produces one current comparison.
A missing route leaves the report for the next sample.
The [delivery selection](../../../crates/ac-cli/src/workspace/delivery/store/selection.rs) checks the current sortie or report and holds again before claiming a pending notice.
A hold preserves its key and a later report has its own key.
The [schedule model](../../../crates/ac-cli/src/workspace/schedule/spec/Schedule.tla) checks notice identity across distinct runs, route availability, receipts and restarts.
The [progress model](../../../crates/ac-cli/src/workspace/schedule/spec/Progress.tla) covers two observed assignment identities, pauses, replacement, report, restart and claim-time selection; it abstracts the elapsed time and does not establish delivery or intervention.
The [process fixture](../../../crates/ac-cli/src/workspace/command_test/premortem.rs) drives the controller with isolated due times and observes the receiver and assessment separately.

## Installation after a premortem

A receipt for a premortem must never suppress the later request to assess that report.
The two comments have different keys and can belong to different conversations.
A temporary fault in delivery selection excluded an installed report when main had acknowledged its premortem key.
Only the [installation case](../../../crates/ac-cli/src/workspace/command_test/premortem_install.rs) that delivers the premortem before installation timed out waiting for the assessment text.
The case with an untyped premortem passed under the same fault.
Keep both orders and resample after both acknowledgements to check for repeat delivery across restart.
The process fixture already checks that a report keeps its premortem key across installation.
In separate fault runs, removing the assessment acknowledgement on resampling produced two installed notices instead of one, and changing an existing notice key failed the process fixture's identity check.
