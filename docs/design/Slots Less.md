---
profile: design
---

[Work slots](<../../crates/ac-cli/src/slots/Slot Contract.md>) were built in one day to give each machine a fixed number of reusable working copies, and they grew rules that nobody watches.
A claim carries a deadline in hours, lapses, can be renewed, and can be taken once lapsed, with its uncommitted work saved as a patch and its loose commits under a reference.
On 2026-12-09 a claim lapsed while its work waited for review and nothing noticed, so the deadline exposed the work it was meant to protect.
The commander asked whether the code and rules are needed and whether the work follows less but better.
Agents that claim slots and the session that delegates to them need the same four guarantees from fewer rules: a fixed count, no lost work, no two owners in one tree, and bounded disk.

## Existing practice

The legacy runtime keeps eight worktrees per repository, `orch-1` to `orch-8` under `~/.cache/ceal-orch-worktrees`, and one job holds one for as long as its process runs.
`worktree_slot` in `bin/tool_policy.py`, 35 lines, takes the first slot whose `orch-N.lock` it can lock without waiting and whose tree is clean, checks it out detached at the base and removes untracked files except `node_modules` and `.cache`.
A slot returns when the job's process ends, because the kernel drops the lock; there is no deadline, no renewal and no clock.
A slot whose owner died with uncommitted or untracked files is never taken: it is skipped, reported to main as blocked with its reason, and stays until `release_job_slots` is run for that job, which refuses while the job's unit is active and otherwise commits the work to the job's branch or writes one patch before resetting the tree.
Slot handling there is about 280 lines of `tool_policy.py` and `slot_setup.py`, with about 930 lines of tests.

Taken from it: a claim ends when it is released and not when a clock says so, a held slot is never taken by another claim, and work left in a slot blocks its reuse until someone decides.
Not taken: the lock held by a long-running process, because an `ac slot claim` is a single command run by an agent session that has no process `ac` can observe.

## Rules today

Each current rule is listed with the failure it prevents and the simpler guard, if one exists.

| Rule today | Failure it prevents | Simpler guard |
|---|---|---|
| Fixed count, `AC_SLOT_COUNT` | Working copies growing with the number of tasks | None; kept. |
| Token of slot and generation | An earlier holder releasing a slot that has since been claimed again | None; kept. |
| Release refuses uncommitted changes and commits on no branch without `--discard` | Work lost when the next claim resets the tree | None; kept. |
| Deadline in hours, lapse, `--hours` | A holder that died keeps a slot forever | A claim lasts until released; when no slot is free the refusal names every holder, and anyone can release a holder's token from `list`, which still refuses to drop work. |
| `renew` | A live holder losing its slot to the deadline | No deadline, so nothing to renew. |
| Taking a lapsed claim, `leftover.patch`, `refs/ac-slot/N` | Work lost when a lapsed slot is taken | A held slot is never taken, so no claim meets another's work. |
| Free before lapsed, then same repository first | Taking a lapsed slot while a free one exists; rebuilding caches when two repositories share the slots | The first free slot; only one repository claims slots today. |
| `repository` kept in the record | Stale worktree entries in a repository the slot left | The claim reads the tree's repository from Git; Git prunes stale entries itself. |
| Record before emptying, and freeing the slot when preparation fails | A lapsed holder's token working over an emptied tree | Only free slots are claimed, so the tree is prepared first and recorded on success; a failure records nothing. |
| Size limit at release, `AC_SLOT_MEGABYTES` | Build output growing without bound in each slot | None that keeps caches between claims; kept. |
| Removing unfinished Git operations and nested repositories on reuse | A rebase or nested repository of the earlier holder meeting the next one | None; a forced checkout leaves them. Kept. |
| Scratch folder emptied at release and at claim | Temporary stores outliving their work | None; kept. |

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Claims end at release; a held slot is never taken; anyone may release by token | Removes the clock, renewal, takeover, the patch, the reference and the preference; an abandoned claim is found when a claim is refused, and its work decides whether a person must act. | The legacy ran eight slots per repository this way; today's lapsed claim would have stayed held. |
| Keep deadlines and add a watcher that renews or warns | Keeps every current rule and adds a component that must itself be watched. | The lapse on 2026-12-09 went unnoticed because nothing watched. |
| Record the owner's process and reclaim when it is gone | Matches the legacy lock, but the claimer is a one-shot command and an agent session has no stable process to record. | `ac slot claim` exits before the work starts. |

## Smaller alternative

Considered: always removing ignored files at release, which would remove the size limit and its option.
Dropped because the caches kept between claims are the saving the commander named when asking for slots.

An ordinary build can cross the limit on every release.
The [slot measurements](<reviews/Slot Cache.md>) explain why removing ignored output under the root `target/` first can preserve independent builds within the same limit.

Considered: removing the token and releasing by slot number.
Dropped because a late release from an earlier holder would then free the next holder's slot, and the model shows it.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A claim takes a free slot and never a held one; a release needs the token of the slot's current claim | Lean | | |
| The slot to claim is the first free one | Lean | | |
| Skipping a slot that fails to prepare never chooses a held slot and tries each slot at most once | Lean | | |
| A slot that fails to prepare is skipped for this claim, flagged until the next claim, and tried again by it | Handwritten | Preparation is Git and filesystem work outside the model. | `a_damaged_worktree_or_a_failed_claim_does_not_block_its_slot` in `slots/command_test.rs`. |
| A release drops work only with a discard | Lean | | |
| When to start trimming and when a known remaining size allows trimming to stop | Lean | | |
| A holder keeps its claim and its content until it releases, and a release with an earlier token changes nothing | TLA+ | | |
| Observing uncommitted changes, loose commits, the tree's repository and its size, and cleaning ignored output under the root `target/` before the whole tree | Handwritten | Git and the filesystem are outside the model. | The process tests in `slots/command_test.rs`. |

## Recommendation

Adopt the first option.
`--hours` is removed with the deadline; callers stop passing it at the merge.
`renew` is removed.
A record written by the earlier version is read as it is: its deadlines are ignored, so a claim that had lapsed is simply held until released.
The earlier executable cannot read a record after this one has written it, so the main checkout and the installed `ac` are rebuilt when this merges.
A clean tree does not show that a holder has stopped, since work waiting for review looks the same, so releasing another's claim is confirmed with the holder or its delegator first.

The model assumes that a person releases another holder's claim only after that holder has stopped; nothing in a shared filesystem enforces it.
Reconsider if abandoned claims fill the slots often enough that reading a refusal is a burden, or if a second repository claims slots regularly and loses its caches to the first.

## Acceptance

With every slot held, a claim is refused and names each holder, however long ago they claimed.
A token taken from `list` releases a clean slot and is refused for a slot with uncommitted work unless `--discard` is given.
An earlier token changes nothing after its slot has been claimed again.
A record written by the earlier version, with deadlines in the past, lists its holders as held and a claim does not take them.
`cargo xtask test slots` passes, including a model variant that accepts any token and one that takes a held slot, each rejected by the model.
