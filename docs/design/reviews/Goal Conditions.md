Independent review of the [goal conditions](<../../../crates/ac-cli/src/workspace/Workspace Contract.md#conversations-and-work>) design at its design boundary.

## Goal conditions

The review examined commit `800be8e` and returned adopt with changes.
The delegating session relayed the findings and decided each disposition; the author did not see the reviewers' reports, so their number and method are not recorded here.

- One task for each condition multiplies the ceremony: the legacy had 37 conditions over 60 issues with claims for each issue and `done` for each condition, and today's thirteen tasks would gain about 57 operations and 19 conversations. Act Before Ship: a task is the set of conditions that share one judge and one piece of work, split with `work` only when the judge differs or the lines' states diverge; the design states that an unsplit task shows no state for a single line.
- The draft said a task that names the commander cannot be accepted by any agent, yet `revise` and `cancel` need only management authority and can change the consumer or drop the task. Act Before Ship: the claim is removed, a dropped task is counted in the goal's line, and a closed goal reads as met and dropped counts. Valid but Defer: a guard on revising or cancelling such a task, listed for the commander.
- The page had no assessment control and the draft added one. Act Before Ship: none is added; a condition the commander judges is a question to the commander, and main accepts citing the answer.
- A list of every task of every goal is long on a phone. Act Before Ship: met work is counted and not listed, and a goal nobody has begun or questioned is one line.
- The draft did not say that `work` on a closed goal opens it again, and its order of states hid an open question behind met. Act Before Ship: both are stated, and undecided is read apart from the phase.
- The new snapshot field would have shared the name of the top-level `conditions`. Act Before Ship: it is `work`; `task_labels` is removed with its use in `ThreadPane.svelte`, and the second copy of the phase words in `Journal.svelte` is deleted.

## Implementation

The review examined commit `87e80db` and returned merge after fixes; it killed 16 of 16 mutants of the generated board functions and 10 of 13 of the handwritten ones.
The delegating session again relayed the findings and decided each disposition.

- Accepted work with an open question vanished once its goal closed, because the page listed work only for open goals, and 23 of the 24 live goals have one task. Act Before Ship: a goal with undecided work is not folded and lists that work, with a browser assertion.
- Three mutants of `board/mod.rs` survived: a label that ignores the question, a goal untouched whatever was asked, and the title of the first revision. Act Before Ship: one assertion each on existing fixtures.
- "Undecided · Needs consumer assessment · main" read as if main had to act. Act Before Ship: a question the viewer must answer reads "Your decision" in place of the phase's words, reported work reads "Awaiting judgement", and the judge is labelled.
- A theorem restated the definition of an untouched goal, and the design repeated the contract, the code and the first review. Act Before Ship: the theorem and about 35 lines of the design are removed.
- Reading conversations and questions once for an inbox was looked at and left, because narrowing happens inside the query and reading once would add lines.
- An open page from before this revision reads a field that no longer exists. Act Before Ship: the upgrade guide says to reload.
- One full verification failed once with an unavailable service in a delegation process test and did not recur in 20 runs. Valid but Defer: the suspected cause is the test harness choosing a port and releasing it before the server starts.

The repairs after this review were not reviewed again.
