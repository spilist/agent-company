The old worker exit tests could pass even with an early warning after recovery, a duplicate initial publication or an unsafe release.
These are gaps reproduced by injecting faults into the [local worker](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#exit-warnings>).

## What escaped

Run `cargo xtask rust-test --test workspace-command worker_exit_test` on the unmodified code, then with each fault separately.
The launcher supplies a temporary home and PATH `/guard:/usr/bin:/bin`.
The fixture supplies a simulated pane service and a real workspace with its own SQLite database.
At `3f59ed78` the original six tests passed with each of the four changes below.

| Fault | Why the original check missed it | Observation that distinguishes it |
|---|---|---|
| Keep the counter on success (`reclaim.rs:444`) | A successful exit cleared the visible row. The recurrence test at `worker_exit_test.rs:380–385` ignored both early results and saw a warning on its third attempt either way. | The counter must disappear with the row. Two fresh attempts must be silent even for the same reason. |
| Publish the initial exit warning twice under different request keys (`reclaim.rs:45–60,185`) | A later reading replaces the same subject. Checking for a positive request count at `worker_exit_test.rs:321–349` and then no growth on repeat allowed two initial commits. | Each third refusal adds exactly one request. A fresh repeat adds zero and an aged reading gets one refresh. |
| Publish the initial live warning twice | The same projection hid a second observe at `worker_exit_test.rs:479–498`. | The request count must grow by exactly one across the first hold and stay there on the second. |
| Use the original pane list for release (`pass.rs:23,291–321`) | A foreign agent was visible from the start in both tests at `worker_exit_test.rs:266–275,479–480`. A stale read and a fresh read agreed. | An empty initial list changes before the release check. Both the first and repeated hold must preserve the record, credential and grant. Only removing the foreign pane permits release. |

## Why the remaining checks run

The first three gaps were missing assertions on a durable effect.
The last was a missing order of observations.
The [publisher](../../../crates/ac-cli/src/workspace/worker/reclaim.rs) builds a new request key for each call.
Two edits using one snapshot can reach the server. Once one commits, its report version prevents the other from committing.
The [freshness check](../../../crates/ac-cli/src/workspace/worker/fresh.rs) covers the age and content of that view.
The command tests count committed observe and retract requests by the starter to catch a second publication.

The [Lean step](../../../crates/ac-cli/src/journal/spec/Worker.lean) decides whether to restart, advance or warn from the decoded reason and count.
The [workspace comparison](../../../crates/ac-cli/src/workspace/mod.rs) checks the emitted Rust on samples including absent data and both ends of the stored range.
Its proof cannot tell whether the next process reads a file left over from an earlier attempt, whether an authenticated observe committed twice, or which listing was used.
The [command tests](../../../crates/ac-cli/src/workspace/command_test/worker_exit_test.rs) therefore keep the following independent observations.

- A reported worker refuses an exit, recovers, encounters the same problem, changes reasons twice and resumes work.
  Success after one refusal checks cleanup even without a visible warning.
  The fixture removes only the successful exit mark to let the simulated session try again.
- A reported worker reaches release while a different agent enters the slot.
  A separate listener prevents the workspace poller from consuming the change intended for the releasing pass.
- A registered worker that never took the task closes with no report.
  This checks how the task and pane observations reach the initial standing decision.

The fixture starts the simulated agent as soon as the pane service receives the launch request.
Waiting for the starter to return before simulating entry used up its entire observation interval on every fixture.
The [shared worker test](../../../crates/ac-cli/src/workspace/command_test/worker.rs) still exercises the startup and guarded exit commands.

## Cost and detection

The third refusal, recurrence, throttling and return to work now share one reported worker.
The two live-slot checks now use one worker through both holds and release.
The fixture ages the observation directly in its temporary database.
Each pass runs the real CLI against its files and workspace.

With the same 15 faults injected separately, the original suite caught 11 and the revised suite caught all 15.
Both caught early, late and third-only warnings, a reason carried across a change, a fresh rewrite, a missing refresh, a stale warning after a return to work, a missing exit mark, a failed retry before the warning, a failed exit without a report and an unconditional release.
The four additional detections are listed above.
With counter deletion disabled and the new file assertion temporarily omitted, even the first refusal after recovery returned `look` instead of `exit`.

A separate decoder probe supplied the exact refusal reason stored by the CLI and a counter at `u64::MAX`.
The old debug build failed with `attempt to add with overflow`.
The new pass kept that count and showed the warning.
Both adapters restarted at one for truncated JSON, invalid UTF-8, a negative count, a missing reason or a string count.

Across three serial runs of the compiled command tests on the same Linux host, the median fell from 70.8 to 13.8 seconds.
An additional run counting CLI executions in the isolation launcher recorded 156 before and 92 after, including 44 and 30 passes respectively.
The cost includes worker entry and shutdown and excludes compilation.
The elapsed times describe this fixture and machine.

## A delayed clear after slot reuse

On `82627e2a` pausing a sweep immediately before its POST let another holder replace an ended warning for slot 2 generation 1 with the same subject in generation 2.
Resuming removed the new warning while an unrelated reading survived.
Rechecking the inventory before sending still left the entire transport interval exposed.
Guarding the write kept the complete new condition and refused the old sequence in the same experiment.

A second overlap on `476e173e` delayed a working pass after it read slot 1 generation 1.
Releasing and claiming that slot again let generation 2 reach three refusals before resuming the old pass.
The warning survived the old pass, but its counter disappeared and a fourth identical refusal cleared the warning.
Checking the token under the slot lock during counter changes preserved the warning and the fourth pass returned `look`.
The working pass checks the full marker even with no counter. Dropping this check passed all sixteen earlier tests and failed the revised recovery case on another inventory.
A live slot record from before inventory IDs receives an ID on first use under that lock. A missing file remains a read failure.

Running cleanup only at the end of resume lost the first new warning beside 49 ordinary readings and one ended warning.
Using resume's first snapshot before the pass retained the new warning and all 49 others, with four state requests in that one-worker tick, down from five.

### A late exit reply

On `e0c2677d` a successful exit reply could still mark a replacement worker as finished.
In an isolated CLI run, a second listener held the first claim's exit response while the same slot, name and pane were reused.
The replacement reached three refusals. After the held success the next pass removed its warning and attempted to close the pane.
The fixture rejected the first close key. A separate run changed the worker name and let the old child finish, leaving status `7` on the new claim.

Validating the claim under the slot lock when writing the marks prevented both outcomes.
The fourth refusal kept the warning, returned `look` and sent no close key. A subsequent genuine exit still succeeded.
The [slot reuse check](../../../crates/ac-cli/src/workspace/command_test/worker_exit_test.rs) holds a real reply, keeps the new holder's refusal count and lets the old child finish after a different worker claims the path.
Removing the claim check from the counter removal, from every guarded write or from the exit mark alone fails it.
This protects the local records written by the upgraded process. It cannot order two replies within the same claim or make a pane operation atomic with a local read.

### A late warning

The slot lock protects a local write. A warning can still cross a handover after the lock is released.
On `6a6e8b42` an isolated worker pass paused after validating claim 1.1, either before the second board read or just before posting.
Claim 1.2 then reached three refusals under the same worker name. In both runs the old pass changed its warning back to 1.1 and advanced the report from 11 to 12.

With a single subject and the version from the pass's first read, both runs kept 1.2 at report 11.
The controller takes other subjects from the transaction. This lets a pass retract an obsolete warning and publish another without restoring the first.
The first writer can still win while a replacement has yet to publish. A conflicting edit waits for a later pass. Slot changes and controller commits have no shared transaction.

### Reading the viewer's last report

On `68d2ab06` the [snapshot](../../../crates/ac-cli/src/workspace/store.rs) began looking up the viewer's last report even when no readings remained.
SQLite chose the operation index for the [sequence query](../../../crates/ac-cli/src/workspace/readings.rs).
For a viewer who had never reported, finding no match meant reading every other reporter's observations.
The existing checks had short histories, and the [installation timer](../../../crates/ac-cli/src/workspace/perf/timing.rs) reads without a viewer.

In an isolated store, one reporter had a single current reading and 60,000 observation requests with distinct keys.
Across seven CLI reads per build, a second session with no reports saw median times of 89 ms before the viewer lookup, 224 ms with it and 102 ms using the existing index on reporter and sequence.
The latest reporter's medians were 104, 99 and 103 ms respectively.
These are local debug measurements under the isolation launcher.

The lookup uses the same maximum committed observation sequence for snapshots, edits, retractions and ending a reporter.
After the last retraction the reporter still saw sequence 60002 and the second session saw an explicit null.
With the index removed from a stopped fixture, local administration could still read and edit the surviving subject and reject a stale edit.
Restarting the server restored the index and preserved the sequence.

### Rule placement

- [Worker.lean](../../../crates/ac-cli/src/journal/spec/Worker.lean) emits `claimEnded` and `exitRefusal`. A legal release or next claim preserves an ended stamp. Actual inventory identity, generation updates and report ownership cross the filesystem and HTTP boundaries.
- [Workspace.lean](../../../crates/ac-cli/src/journal/spec/Workspace.lean) emits the guards for retraction, ending a reporter and editing one subject. For any lists of subjects and removals, [edit_after_retractions](../../../crates/ac-cli/src/journal/spec/Workspace/Requests.lean) characterizes the edits that survive. The CLI checks reject an edit of removed A, edit B on that same report, keep C and replay the receipt. A delayed copy of the real renewal with a fresh key exercises version mismatch alone. The proof assumes the snapshot and writer supply the correct facts.
- [Outage.tla](../../../crates/ac-cli/src/workspace/duty/spec/Outage.tla) checks `LaterReportKept` for a reporter ending. A delayed sweep shares the read, replacement and version check. The model abstracts all rows together and does not check which subjects a partial retract selects.
- Run `cargo xtask rust-test --test workspace-command -- worker_ended_test worker_exit_test worker_roots_test`. The late-observe check resubmits the real command with a fresh key after an identical report. The recovery check restores a warning after its counter is gone. Removing the version comparison and gating recovery on the counter each let the corresponding defect through on the old checks. Both changes fail the revised checks.
