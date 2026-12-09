---
profile: design
---

A goal on the board says only whether it is closed, and a task says only its phase, so a half-done task reads the same as one nobody started.
On 2026-12-09 the commander delegated acceptance of tasks to main on the condition that completion conditions are set properly, as the legacy orchestration did, that the board shows them, and that unclear ones are decided together.
To meet that today, main types a numbered list into each task's `requirements` and adds hand-written lines for the current state and for what is undecided.
The commander reading the board on a phone and the agents that accept work need each condition's state to follow from records, with no new kind of record unless one is shown to be missing.

## Existing practice

The legacy runtime kept goals in `state/focus.json`: each goal has a title, `why`, `end_state` and a list of `conditions`.
A condition there is an `id`, one line of `text`, the `issues` that carry its work, a free-text `check` saying what to look at, and `from`, the operator statement it came from.
Main marked a condition met by typing `done` with `at` and `evidence`, and `focus` in `bin/radiator_source.py` refused to publish the file when either was missing.
Nothing set `done` automatically: `condition_facts` and `goal_lines` in `bin/radiator_text.py` derived only the surrounding facts, namely how many of its issues are closed, a hold line from the first open issue, and "issues all closed, awaiting main's confirmation" when the work had ended without a judgement.
A condition could name a `measure`, and five ids in `bin/goal_measures.py`, such as `ci-wall`, were read from GitHub every round and drawn beside the condition with their window and sample count, or as `unavailable` with the reason.
The board, `/srv/ceal-ro/radiator.txt`, printed per goal one line per condition: `[x]` or `[ ]`, the id, the text, the issues, the progress, and the evidence when done.
`goal_pick.py` started a session from open issues and goals, `goal_claim.py` kept one claim file per issue, and `goal_watch.py` ended a session once its `done.md` existed; that file is a landing sheet about the change, not a judgement of a condition.

Taken from it: a condition is one line plus what to look at, its work is linked and not nested, met is a recorded judgement with evidence and never a side effect of work ending, and work that ended without a judgement is its own visible state.
Also taken: the legacy had 37 conditions over 60 issues, with claims for each issue and `done` for each condition, so work and conditions were never one to one.
Not taken: a second file beside the work records, typed by hand, because here the task already holds a judge, evidence, a verdict and history.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| A task holds the conditions that share one judge and one piece of work; its state is read from its phase and its open questions | No new record or operation; the numbered lines stay in `requirements`; costs the state of each line inside a task that was not split. | `work` already adds a task to an existing mission with its own conversation, and `goalClosed` already closes a goal from its tasks. |
| One task for each condition | Gives each line a state, but every line then needs its own claim, report, assessment and conversation. | For the thirteen tasks opened on 2026-12-09 it would add about 57 operations and 19 conversations. |
| A list of conditions on the task revision, with evidence and verdicts that name a condition | Keeps one task for each delegation, but each condition then needs its own judge, verdict and reopening inside the task, which is the task record again one level down. | The live task for the page style has one line an agent may judge and one only the commander may; one consumer cannot hold both. |
| A goal file with conditions, as the legacy had | Known to work, but adds a record nobody else writes and leaves met as a typed field. | The legacy needed a publisher check of about 20 lines only to keep the typed file well formed. |

## Smaller alternative

Considered: changing only the page so that each goal lists its tasks' `requirements` text.
Dropped because the state would still be the hand-written lines, which is what the commander asked to stop.
Also considered and dropped: marking work met from a standing reading with no judgement, because a reading is a present level and not evidence, and the legacy drew measures beside conditions without ever letting them set `done`.

## Mechanism

A goal is a mission, and its completion conditions are the numbered lines in the `requirements` of its tasks.
A task is the set of conditions that share one judge and one piece of work: its `title` names them, its `requirements` list them with how each is judged, and its `consumer` is the judge.
Main splits a task with `work` only when the judge differs or the lines' states have diverged, and `work` on a closed goal opens it again, because the new task is not finished.
The cost is stated plainly: inside a task that was not split, the board shows no state for a single line.

| Shown | Derived from |
|---|---|
| met | phase accepted; counted for the goal and not listed |
| dropped | phase cancelled; counted for the goal |
| the phase's existing words and the judge | any other phase |
| undecided, before those words | a question that is not answered or superseded was asked in the task's conversation or names the task in its existing `affects` |

Undecided does not depend on the phase, so a question on met work still shows and that task is listed again.
An accepted task is met work, so nothing is copied, and the goal closes by the existing rule; a closed goal reads as so many met and so many dropped, never as plainly closed.
A rejection returns the task to ready with the report and the assessment still readable; `revise` rewrites it and reopens it even when it was met, which reopens the goal; `revise_mission` reopens all of them.
An answer does not change a task: main revises it citing the answer, and it stops being undecided when the question is answered or superseded.

Only the named consumer with an assessment grant can accept, which is the existing rule, so delegated acceptance covers the tasks that name the agent.
A condition only the commander can judge is a `question` to the commander on that task, and main accepts citing the answer, as the legacy main typed `done` quoting the operator; the page gains no assessment control.
`revise` and `cancel` need only management authority, so an agent can change the judge of a task or drop it; this step adds no guard and makes a dropped task visible in the goal's count.

Each of the snapshot's `goals` gains `met`, `dropped`, `untouched` and `work`, the list of its tasks with judge, phase, words and `undecided`; the name avoids the top-level `conditions`, which are standing readings.
A goal nobody has begun or questioned is one line, and so is all met work.

```text
Goals
-----------------------------------
Fewer tests            1 of 3 met >
  No per-domain model tests
    In progress . kept-fewer-tests
  Test volume target
    Undecided . Ready for pickup
-----------------------------------
Page style             1 of 2 met >
  Readable on the phone
    Undecided . In progress . main
-----------------------------------
Comments zero          0 of 2 met >
-----------------------------------
 11 finished or cancelled
```

Removed: the hand-written current and undecided lines in `requirements`, the snapshot's `task_labels` with `phases` in `board/mod.rs`, the row of bare goal links and its styles in `+page.svelte`, and the second copy of the phase words in `Journal.svelte`, which now prints the phase.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A question leaves a task undecided exactly when it is neither answered nor superseded and was asked about the task or names it in `affects` | Lean | | |
| A goal's met and dropped counts, and that it is closed exactly when they account for all of its work | Lean | | |
| A goal is untouched exactly when nothing about it is undecided and all its work is ready | Lean | | |
| The words a task is listed with | Lean | | |
| Reading tasks, questions and conversations from the store into those facts, and laying the list out | Handwritten | SQLite rows and the browser are outside the model. | The board process tests in `workspace/command_test/conversation.rs` and one line in `web/tests/frame-currency.spec.ts`. |

The existing `goalClosed` and assessment guards are unchanged, and no rule goes to TLA+: each reading is a function of one snapshot read in one transaction, and the journal model already checks acceptance against the current revision and report.

## Recommendation

Adopt the first option; main migrates by hand, removing the typed state lines and splitting only the tasks whose judge differs or whose lines have diverged.
Lines added and deleted as built: Lean 56 and 0, handwritten Rust 51 and 15, web 41 and 7, tests 27 and 8, contract text 5 and 1, with 45 generated; about 143 net, with no new table, operation or schema version.
The [review](<reviews/Goal Conditions.md>) records what changed from the first draft.

These need the commander.

- Whether revising or cancelling a task whose judge is the commander should need the commander; no guard exists in this step.
- Whether a reading from `observe` should later be shown beside a task, as the legacy showed measures.

The assumption most likely to change the choice is that tasks are split when their lines diverge; reconsider if half-done bundles again read as unstarted.
The request is the task `ws-open-kept-goal-flow-20261209-task`; the [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md>) and [Board.lean](../../crates/ac-cli/src/journal/spec/Board.lean) own the rules this extends.

## Acceptance

On the installed workspace each open goal lists its unfinished tasks with their words and judge, and no state is typed in `requirements`.
Accepting one task of a goal with three shows one of three met, and the goal closes only at the last; cancelling one shows it dropped.
Rejecting a report and revising a met task each return it to ready, and the revised goal reads open again.
A question asked on a task, or naming it in `affects`, shows it undecided until it is answered or superseded, also when the task is met.
A session's inbox and the whole snapshot give the same goals.
`make verify` passes, and the goals list is readable at 390 pixels.
