A task can verify several goal conditions only when its current requirements name each of them.
The [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) defines how a wake handles uncertain coverage.

## False completion

The arrival review on the exhausted-goal path reported that “the invalid-date requirement was never assigned or completed.”
On the merged baseline `37c3b539`, the isolated library test `paraphrasing_one_result_cannot_hide_another` gave `None` for CSV export and date validation after a single paraphrased export task.
This confirmed a subject defect before authority or CLI selection could matter.

At that baseline, `worker/next_create.rs` lines 140–141 treated a task with no matching quote as evidence for every condition of the revision.
Line 113 therefore filtered out both conditions before the board could offer work.
The prior planner-wording test expected this omission, and the wake fixture used an exact quote.
The missing invariant was independent evidence for each condition.
The revised library test requires export verification followed by date validation, and another isolates a shorter sibling, a misleading title and an obsolete requirement.
A copied revision still covers its unchanged requirement across whitespace changes.

## Reopening

Both design reviews flagged receipt reuse after a task changes scope.
The isolated `next_wake` test first observed a null board entry after revising and accepting the earlier task.
Even with projection repaired, the old key at line 225 would still identify the original opening because `store/replay.rs` checks saved receipts before the write guard.
The append-only task count now distinguishes the reopened gap.
The fixture checks a changed key, two concurrent actors, one successful opening and a successful take of the new task.
The write guard also checks for intervening unfinished work.

These tests cover one controller and the isolated cron path with a stand-in CLI.
Text equality cannot establish semantic equivalence, so the member checks prior results before repeating any work.
The two delivered review rounds preceded this repair.
