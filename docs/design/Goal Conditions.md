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
The [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md>) owns what the snapshot gives for each goal and how each word is derived.
Undecided is read apart from the phase, so a question on met work still shows, and a goal with undecided work is never folded among the finished ones.
A question the viewer must answer reads as their decision in place of the phase's words, and the judge is labelled as the judge.

A condition only the commander can judge is a `question` to the commander on that task, and main accepts citing the answer, as the legacy main typed `done` quoting the operator; the page gains no assessment control.
`revise` and `cancel` need only management authority, so an agent can change the judge of a task or drop it; this step adds no guard and makes a dropped task visible in the goal's count.

Removed: the hand-written current and undecided lines in `requirements`, the snapshot's `task_labels` with `phases` in `board/mod.rs`, the row of bare goal links and its styles in `+page.svelte`, and the second copy of the phase words in `Journal.svelte`, which now prints the phase.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A question leaves a task undecided exactly when it is neither answered nor superseded and was asked about the task or names it in `affects` | Lean | | |
| A goal's met and dropped counts; a goal leaves the overview only with an explicit recorded outcome, as [Goal Outcome](<Goal Outcome.md>) supersedes the original automatic closure | Lean | | |
| A goal is untouched when nothing about it is undecided and all its work is ready | Lean | | |
| The words a task is listed with: the viewer's decision first, then undecided before the phase's words | Lean | | |
| Where a task stands in the goal overview (accepted, awaiting its judge, remaining or cancelled), that accepted and cancelled match the met and dropped counts, and that the four counts cover each task once | Lean | | The table is emitted to `web/src/board.generated.ts` and kept current by the generated freshness check; the page looks up the `phase` it already receives, so nothing new is sent, and the goal overview test in `web/tests/first-screen.spec.ts` checks the four counts. |
| A goal leaves the goal overview, and an area lists it among its archived closed goals, only when it is closed and none of its work is undecided | Lean | | The predicate is emitted to `web/src/board.generated.ts` beside the tally table and kept current by the generated freshness check; the goal overview test in `web/tests/first-screen.spec.ts` closes a goal with a question open and answers it, and `web/tests/frame-currency.spec.ts` reads a closed goal awaiting a decision with no goal open. |
| Which product of the company board lists a task, its wait and a decision on it: the product the work runs in, as its own when the goal is that product's and as linked work otherwise, and that exactly one product lists it and linked work never adds a goal there | Lean | | `placeIn` is emitted to `web/src/board.generated.ts`; the server gives a decision on a task the repository its work runs in by the same `repository_of` that gives `GoalWork` its repository, and the page compares it as it compares the work's; inside a product, Decisions and Waiting list rows by the same product (`productOfThread`, `productOfWait`); the company test in `web/tests/repositories.spec.ts` checks overlord work under an ac goal in overlord only, the decision and judge on overlord, and that the accepted rows across products equal the goals' met counts. |
| A product is one line exactly when no goal of its own is in the goal overview, no work runs in it unaccepted and uncancelled, and no decision or wait is placed on it | Lean | | `productLine` is emitted beside `placeIn`; the same test checks the empty product is one line. |
| Which assessment dates an acceptance (one accepting the report the task stands on, while the task is accepted) and the order of a product's accepted work (dated before undated and dated newest first, the first three, twenty more at a time) | Lean | | `datesAcceptance`, `acceptedRanks`, `latestShown` and `moreShown` are emitted beside `placeIn`. |
| Count a waiting row unless the viewer is its next actor and the product already counts that conversation for the viewer | Lean | | `additionalWait` in `Board/Work.lean` feeds the company test in `web/tests/repositories.spec.ts`, including a different judge on a conversation needing the viewer. |
| Comparing two recorded times newer first and displaying counts by session in first-seen order | Handwritten | Comparing ISO strings and rendering session labels are presentation over `waitRole`, `placeIn` and `additionalWait`. | The company test in `web/tests/repositories.spec.ts` at 390 and 1280 px. |
| Every list of a goal starts folded while its undecided tasks, accepted ones included, stay listed in their own place, and its squares are cut to two rows with undecided ones first until its conditions are open | Handwritten | Screen density, not a decision about the work. | The goal overview test in `web/tests/first-screen.spec.ts`. |
| Reading tasks, questions and conversations from the store into those facts, and laying the list out | Handwritten | SQLite rows and the browser are outside the model. | The board process tests in `workspace/command_test/conversation.rs` and one line in `web/tests/frame-currency.spec.ts`. |

The assessment guards are unchanged. [Goal Outcome](<Goal Outcome.md>) later changed `goalClosed` to require an explicit recorded outcome, and no rule goes to TLA+: each reading is a function of one snapshot read in one transaction, and the journal model already checks acceptance against the current revision and report.

## Recommendation

Adopt the first option; main migrates by hand, removing the typed state lines and splitting only the tasks whose judge differs or whose lines have diverged.
The [review](<reviews/Goal Conditions.md>) records what changed from the first draft and after the implementation.

These need the commander.

- Whether revising or cancelling a task whose judge is the commander should need the commander; no guard exists in this step.
- Whether a reading from `observe` should later be shown beside a task, as the legacy showed measures.

The assumption most likely to change the choice is that tasks are split when their lines diverge; reconsider if half-done bundles again read as unstarted.
The request is the task `ws-open-kept-goal-flow-20261209-task`; [Board.lean](../../crates/ac-cli/src/journal/spec/Board.lean) owns the rules this extends.

## Acceptance

On the installed workspace each open goal lists its unfinished tasks with their words and judge, and no state is typed in `requirements`.
Accepting one task of a goal with three shows one of three met; cancelling one shows it dropped. A later change in [Goal Outcome](<Goal Outcome.md>) requires an explicit achieved or stopped outcome before a goal closes.
Rejecting a report and revising a met task each return it to ready, and the revised goal reads open again.
A question asked on a task, or naming it in `affects`, shows it undecided until it is answered or superseded, also when the task is met and its goal closed.
A session's inbox and the whole snapshot give the same goals.
`make verify` passes, and the goals list is readable at 390 pixels.
