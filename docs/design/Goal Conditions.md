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
Not taken: a second file beside the work records, typed by hand, because here the task already holds every field a condition had.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| A condition is a task of the goal; its state is read from the task's phase and its open questions | No new record or operation; a judge, evidence, a verdict, history and reopening already exist for each condition; costs one claim, report and assessment for each condition instead of each bundle. | `work` already adds a task to an existing mission with its own conversation, and `goalClosed` already closes a goal from its tasks. |
| A list of conditions on the task revision, with evidence and verdicts that name a condition | Keeps one task for each delegation, but each condition then needs its own judge, verdict and reopening inside the task, which is the task record again one level down. | The live task for the page style has one condition an agent may judge and one only the commander may; one consumer cannot hold both. |
| A goal file with conditions, as the legacy had | Known to work, but adds a record nobody else writes and leaves met as a typed field. | The legacy needed a publisher check of about 20 lines only to keep the typed file well formed. |

## Smaller alternative

Considered: changing only the page so that each goal lists its tasks' `requirements` text.
Dropped because the state would still be the hand-written lines, which is what the commander asked to stop.
Also considered and dropped: marking a condition met from a standing reading with no judgement, because a reading is a present level and not evidence, and the legacy drew measures beside conditions without ever letting them set `done`.

## Mechanism

A goal is a mission and each of its completion conditions is one task, added with `work`.
The task's `title` is the condition's one line, its `requirements` say how it is judged, and its `consumer` is who judges.
The three ways of judging are the same record: an observation command is named in `requirements` and its output is the report's evidence, evidence in a report is the default, and a human judgement names the commander as consumer.
A question belongs to a condition when it was asked in that task's conversation or names the task in its existing `affects`.

The state is derived, first match first.

| State | Derived from |
|---|---|
| met | phase accepted |
| dropped | phase cancelled |
| undecided | a question that belongs to it is `waiting`, `yours` or `stale` |
| to judge | phase reported; the board names the consumer |
| in progress | phase running or waiting |
| not started | phase ready |

An accepted task is a met condition, so nothing is copied, and the goal closes by the existing rule once every condition is met or dropped.
A rejection returns the condition to not started with the report and the assessment still readable; `revise` rewrites the condition and reopens it even when it was met, which reopens the goal; `revise_mission` reopens all of them.
An answer does not change a condition: main revises it citing the answer, and the state leaves undecided when the question is answered or superseded.

Only the named consumer with an assessment grant can accept, which is the existing rule, so delegated acceptance covers the conditions that name the agent.
A condition that names the commander cannot be accepted by any agent, and it already reads as `your_assessment` to the commander once reported.
The page has no way to assess today, so it gains one control on such a conversation: accept or send back, with one line that becomes the assessment's summary and evidence.

The snapshot's `goals` gain `conditions`, each with the task, its title, its judge, its state and the words to show, and the page prints them without deciding anything.

```text
Goals                        2 open
-----------------------------------
Fewer tests                 1/3 met
 [x] One shared translator
 [~] No per-domain model tests
     in progress . kept-fewer-tests
 [?] Test volume target
     your decision >
-----------------------------------
Page style                  1/2 met
 [x] Style is on the live page
 [!] Readable on the phone
     to judge . commander
```

Removed: the hand-written current and undecided lines in `requirements`, the snapshot's `task_labels` with `phases` in `board/mod.rs`, and the row of bare goal links in `+page.svelte`.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A condition's state from its phase and whether a question is open on it, in the order of the table above | Lean | | |
| Which questions belong to a condition: asked in its conversation or naming it in `affects`, and not answered or superseded | Lean | | |
| The words shown for each state, and the count of met conditions for each goal | Lean | | |
| A goal closes when it has conditions and each is met or dropped | Lean | | |
| Only the named consumer accepts, so a condition naming the commander needs the commander | Lean | | |
| Reading tasks, questions and conversations from the store into those facts, and the page's control that sends `assess` | Handwritten | SQLite rows and the browser are outside the model. | One process test in `workspace/command_test` and one browser check at 390 pixels. |

The fourth and fifth rows are the existing `goalClosed` and assessment guards, unchanged, and no rule goes to TLA+: a state is a function of one snapshot read in one transaction, and the journal model already checks acceptance against the current revision and report.

## Recommendation

Adopt the first option; main migrates by hand: each unfinished bundled task is revised into its first condition and one `work` adds each further condition; the three bundles already accepted stay as single met conditions.
Estimated lines, added and deleted: Lean 35 and 0, handwritten Rust 30 and 12, web 60 and 12, tests 35 and 0, contract text 8 and 2, with about 40 generated; about 145 net, because a derived state and an assessment control did not exist, with no new table, operation or schema version.

These need the commander.

- Whether an agent with management authority may reword or drop a condition that names the commander; proposed: yes for now, shown as dropped, with a guard added the first time one is dropped unasked.
- Whether to judge by tapping accept on the page, as proposed, or only by answering a question that main then cites.
- Whether the thirteen tasks opened on 2026-12-09 stay thirteen goals, as proposed, or one goal whose conditions are the items, which loses the state of each numbered line.
- Whether a reading from `observe` should later be shown beside a condition, as the legacy showed measures; not in this step.

The assumption most likely to change the choice is that one claim, report and assessment for each condition stays cheap for agents; reconsider if conditions are bundled again to avoid it.
The request is the task `ws-open-kept-goal-flow-20261209-task`; the [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md>) and [Board.lean](../../crates/ac-cli/src/journal/spec/Board.lean) own the rules this extends.

## Acceptance

On the installed workspace the kept goals list their conditions, and each state matches the task's phase and open questions with no state typed in `requirements`.
Accepting one condition of a goal with three shows one of three met, and the goal closes only at the last.
Rejecting a report and revising a met condition each return it to not started, and the revised goal reads open again.
A question asked on a condition shows it undecided until it is answered or superseded.
An agent holding an assessment grant is refused on a condition that names the commander, and the commander accepts it from a phone.
`make verify` passes, including a variant of the state rule that puts a reported phase before an open question, which a proof rejects.
