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
Idle time alone creates no notice.
Each report records the judge, the next check for main and any blocking commander question or explicit installation hold.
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
The [delivery selection](../../../crates/ac-cli/src/workspace/delivery/store/selection.rs) checks the current report and holds again before claiming a pending notice.
A hold preserves its key and a later report has its own key.
The [schedule model](../../../crates/ac-cli/src/workspace/schedule/spec/Schedule.tla) checks notice identity across distinct runs, route availability, receipts and restarts.
The [process fixture](../../../crates/ac-cli/src/workspace/command_test/premortem.rs) drives the controller with isolated due times and observes the receiver and assessment separately.
