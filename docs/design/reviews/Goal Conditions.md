Independent review of the [goal conditions design](<../Goal Conditions.md>) at its design boundary.

## Goal conditions

The review examined commit `800be8e` and returned adopt with changes.
The delegating session relayed the findings and decided each disposition; the author did not see the reviewers' reports, so their number and method are not recorded here.

- One task for each condition multiplies the ceremony: the legacy had 37 conditions over 60 issues with claims for each issue and `done` for each condition, and today's thirteen tasks would gain about 57 operations and 19 conversations. Act Before Ship: a task is the set of conditions that share one judge and one piece of work, split with `work` only when the judge differs or the lines' states diverge; the design states that an unsplit task shows no state for a single line.
- The draft said a task that names the commander cannot be accepted by any agent, yet `revise` and `cancel` need only management authority and can change the consumer or drop the task. Act Before Ship: the claim is removed, a dropped task is counted in the goal's line, and a closed goal reads as met and dropped counts. Valid but Defer: a guard on revising or cancelling such a task, listed for the commander.
- The page had no assessment control and the draft added one. Act Before Ship: none is added; a condition the commander judges is a question to the commander, and main accepts citing the answer.
- A list of every task of every goal is long on a phone. Act Before Ship: met work is counted and not listed, and a goal nobody has begun or questioned is one line.
- The draft did not say that `work` on a closed goal opens it again, and its order of states hid an open question behind met. Act Before Ship: both are stated, and undecided is read apart from the phase.
- The new snapshot field would have shared the name of the top-level `conditions`. Act Before Ship: it is `work`; `task_labels` is removed with its use in `ThreadPane.svelte`, and the second copy of the phase words in `Journal.svelte` is deleted.

The implementation that followed these dispositions was not reviewed again.
The first draft estimated about 145 net lines and the dispositions about 80; the change as built is about 143, because the proofs and the list component took more than estimated.
