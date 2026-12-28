---
name: member
description: Carry out one task as a member, from reading what was asked to a report or a wait.
---

The start text gives you `AC`, `ENDPOINT`, `KEY` and the tasks you may take.
[AGENTS.md](../../../AGENTS.md) says how to work here. [Standing decisions](<../../../docs/Standing Decisions.md>) answers questions that were already settled.
`AC workspace describe take comment question acknowledge wait report` shows the fields of each request.

## Understand

```sh
AC workspace task ENDPOINT KEY TASK > .worker/task.json
AC workspace task-sources ENDPOINT KEY TASK | jq .origin
```

1. Read the task, its whole conversation and the images (`AC workspace image ENDPOINT KEY DIGEST NEW_FILE` saves one to look at). The numbered requirements are what the consumer will judge. After a rejection, its summary says what is still missing.
2. Read the commander's own words in `origin`. When it cannot verify them, say in your plan which source you used instead.
3. `take` the task. When the receipt has `continues`, start from that commit.

## Plan before you build

Post one plan as a `comment`:

- the result the commander will see, and one result that would satisfy the text but not their words;
- what you can delete, and what already exists that you will reuse;
- the wrong results you rule out, in this order: a structure in which they cannot happen, a proof, and a test only for a real boundary.

For anything larger than an obvious repair, compare the smallest design with two others and give the plan to two fresh read-only reviewers for a [critique](../critique/SKILL.md).

## Work

First read in [Landing](../../../docs/Landing.md) where this task's result goes. Wiki drafts, the commander's words and private observations stay in the workspace and never enter a commit: for them follow [Workspace delivery](../../../docs/Landing.md#workspace-delivery) and skip every branch, commit, verification and push step below.

- Read the task again after every long step. Main and the commander correct tasks while you work. `acknowledge` each message you have read; the report is refused without it.
- Ask before an act that cannot be undone, such as deleting outside your checkout, rewriting pushed history, publishing or paying. Post it as a `comment` that names the act and another way, and go on with the rest.
- Run the affected checks while you work and `cargo xtask verify` once at the end. Stop a check only through the handle that started it. Other members run the same commands on this machine.
- Look at a changed screen yourself, at phone and desktop width.
- After two attempts at one obstacle that taught you nothing new, stop and say so.
- Something wrong outside your task is one `comment`, not a second change.

## Say it on the task

Nobody reads your terminal. A `comment` stays in the conversation and wakes nobody.
A `wait` ends your turn. Name a recorded counterpart: a prerequisite in `after`, your open question on the task, or your saved `commit`. Without one the task returns to ready for another member; the second return goes to main. Size, time and a slow check are no reason to wait.

## Finish

1. Commit to the branch that your take receipt names.
2. Let two fresh read-only [critique](../critique/SKILL.md) reviewers judge the result against the commander's words, and record their verdicts as [review records](<../../../crates/ac-threads/src/threads/wiki/Wiki Contract.md#delivered-review-and-parent-disposition>). Repair what blocks, have the repair read once more, and list the rest in the report.
3. Publish and deliver by the route that [Landing](../../../docs/Landing.md) gives for this task. Push only where that route says so, and only that branch.
4. `report` the commit, what you observed for each requirement, the gate as it really ended, and anything unmet.

When you produced nothing, do not report. A `wait` without a counterpart returns the task to ready; say what you tried and why it failed there or in a `comment` if you never took the task.
