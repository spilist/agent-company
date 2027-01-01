---
name: member
description: Carry out one task as a member, from reading what was asked to a report or a wait.
---

The start text gives you `AC`, `ENDPOINT`, `KEY` and either an existing sortie or the tasks you may take.
[AGENTS.md](../../../AGENTS.md) says how to work here. [Standing decisions](<../../../docs/Standing Decisions.md>) answers questions that were already settled.
`AC workspace describe take comment question acknowledge wait report` shows the fields of each request.

## Understand

```sh
AC workspace task ENDPOINT KEY TASK > .worker/task.json
AC workspace task-sources ENDPOINT KEY TASK | jq .origin
```

1. Read the task, its whole conversation and the images (`AC workspace image ENDPOINT KEY DIGEST NEW_FILE` saves one to look at). The numbered requirements are what the consumer will judge. After a rejection, its summary says what is still missing.
2. Read the commander's own words in `origin`. When it cannot verify them, say in your plan which source you used instead.
3. If the wake supplied a sortie, confirm it is still current and work only on that sortie without another `take`.
   Otherwise `take` the task.
   On a waiting sortie, compare incoming messages with the latest wait before planning. Check the exact missing checkpoint in this task's authorized repository; require a local branch or checkpoint there, or a successful `git fetch --prune origin` in that repository. Never resume from another repository, a new clone, or a stale remote-tracking ref. If absent locally, fetch from origin and check again before deciding nothing changed.
   If the blocker and evidence are unchanged and no useful work can proceed, acknowledge the versions you read, keep that wait and end the turn without a new comment or wait.
   Follow the saved-commit instructions in the start text or take receipt.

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
- Name unfinished commits on a private local branch before leaving a detached checkout. Record the full commit, uncommitted work, verification status and next action. Check the saved commit locally even if absent on origin. A local branch does not establish off-machine recovery.
- Keep private ancestry out of the public handoff. Use the checkout’s pre-push check with current origin/main and the required settings. A package version alone cannot identify the scanner revision. If the source or inputs are unknown, checks disagree or the hook cannot run, keep the work local. Never bypass the hook. A privacy check alone does not qualify a report.
- Look at a changed screen yourself, at phone and desktop width.
- After two attempts at one obstacle that taught you nothing new, stop and say so.
- Something wrong outside your task is one `comment`, not a second change.

## Say it on the task

Nobody reads your terminal. A `comment` stays in the conversation. A new message or correction from another actor can wake the owner of a waiting task.
A `wait` ends your turn. Name a recorded counterpart: a prerequisite in `after` or an earlier hold, your open question on the task, or your saved `commit`; `uncertain: true` stays with main. Without one the task returns to ready for another member; you cannot retake it until another member takes it or the task is revised (it waits ready on its open route if no other member is available), and the second return goes to main. Size, time and a slow check are no reason to wait.

## Finish

1. Use the handoff branch named in the start text or take receipt.
2. Let two fresh read-only [critique](../critique/SKILL.md) reviewers judge the result against the commander's words, and record their verdicts as [review records](<../../../crates/ac-threads/src/threads/wiki/Wiki Contract.md#delivered-review-and-parent-disposition>). Repair what blocks, have the repair read once more, and list the rest in the report.
3. Publish and deliver by the route that [Landing](../../../docs/Landing.md) gives for this task. Push only where that route says so, and only that branch.
4. `report` the commit, what you observed for each requirement, the gate as it really ended, and anything unmet.

When you produced nothing, do not report. Keep an unchanged wait as described above. For a new blocker send a plain `wait`, or a `comment` if you never took the task, saying what you tried and why it failed; without a recorded counterpart the task returns to ready for another member, and a second return goes to main.
