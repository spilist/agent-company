---
profile: design
---

A waiting worker currently ends and main must start another after answering. A delivered report then waits for a person to open a pull request, watch CI, merge and install. The task `ws-work-auto-resume-merge-20261210` asks ac to resume the same work on new main or commander input and to carry a reported commit through a serialized integration, while leaving assessment to main. This proposal keeps the integration disabled for production until main reviews it; its executable acceptance uses a fake GitHub and an isolated installer.

## Existing practice

The [worker contract](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) records each worker start, uses the machine's quota-based CLI rotation when no agent is specified, and `pass` follows it to exit and slot release. The task journal fences changes by revision and generation; `take` currently admits only ready work. Waiting and reported work retain their sortie and cannot simply be taken by another worker.

Read-only inspection of `~/.cache/ceal-orchestration/bin/goal_watch.py`, `goal_pick.py`, `pr_ci.py`, `gh_reads.py` and `pr-review.py` found that the legacy watcher exits and closes completed sessions and records idle commits; it does not itself resume a waiting task on a conversation message. Its CI code binds observations to a head and distinguishes pending, failure and conflict; the review code compares merge trees with main. The [operating coverage](<../Operating Coverage.md>) records that current ac shipment and deployment are manual, and complete current-revision observation remains unqualified. Reuse worker start and its rotation, journal tokens, and the distinction between observed failure and unknown; do not carry the legacy watcher's unbounded launch behavior into this path.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Durable, fenced reconciliation of task events and one integration lane | Resumes after a reply and recovers across process restarts; requires durable attempt identities and observation of the exact tested base and head. | Existing journal generations and worker start records already establish fencing and identity. |
| Main manually starts workers and merges | Minimal machinery, but each answer and each CI interval blocks on main. | This is the current worker contract and operating coverage. |
| Poll and launch on every waiting task or green PR | Smaller initial controller, but repeats workers on old messages and can merge a changed, untested result. | The legacy worker design records repeated untakeable starts and current-head CI matters. |

## Smaller alternative

Only restarting on a new reply was considered. It does not remove the repeated CI and conflict handoff named in the task; retain it as an independently observable part of the same reconciliation, not as the acceptance of the whole task.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A waiting generation is eligible once a later message by the current main or commander exists, and a new worker is not started while its prior worker or its reserved start remains active. | Lean | | |
| A new sortie has a new generation; a stale message, duplicate notification, worker post, or already consumed event cannot authorize another start. | Lean | | |
| Concurrent attempts cannot reserve more than one start for the same generation. | TLA+ | | |
| Reported commit identity, task and generation select one integration attempt; no commit is guessed from prose or the current checkout. | Lean | | |
| A PR may merge only after required CI succeeds on the actual proposed merge result for the still-current base and reported head. Missing, pending or unidentifiable checks are unknown; a changed base or head invalidates the observation. | Lean | | |
| A conflict or observed CI failure records one repair instruction for that attempt and drives the same restart path. A new report creates a new attempt; it does not assess the old one. | Lean | | |
| At most one merge and its corresponding install are in flight; an interrupted effect is reconciled by observation before repeating it, including a merge whose response was lost. | TLA+ | | |
| Authoritative message ordering, durable compare-and-set records, GitHub calls, actual CI observations, overlord operations and installation. | Handwritten | External systems, time and process failures are outside the model. | Isolated processes with fake GitHub, fake overlord and fake installer exercise retries, base movement, conflicting workers, lost responses and failed installation. |

## Recommendation

Use a durable reconciliation loop whose work is keyed by task, generation and triggering message or report. The event cursor must refer to ordering in the task conversation, not the wall clock; a worker's own messages and messages preceding its wait are not replies. Reserve a start before calling overlord and reconcile the recorded pane or slot after interruption. Reuse the worker starter without specifying a CLI so its existing rotation applies, and assign a distinct numbered session identity. A new sortie must be admitted by a generation-fenced journal transition rather than bypassing the current owner.

The integration adapter must publish the exact reported commit and keep its PR identity. Capture both base and head, obtain the actual merge candidate and its CI results, and check that those identities remain current immediately before the merge. The external merge operation must itself have a conditional fence; a local read followed by an unconditional merge leaves a race. The lane remains occupied through installation and records whether each effect was observed. On timeout, inspect the PR and deployed revision before retrying; an unknown outcome is not a successful effect. Installation targets the merged commit, never merely the reported head. Main retains assessment authority.

The largest assumption is that the GitHub adapter can observe and conditionally merge the exact CI-tested candidate against the current base; a head-only precondition is insufficient if main can change between inspection and merge. If that guarantee is unavailable, the integration must wait or use a provider-supported merge queue that tests the resulting candidate. A human enabling the operating connection is a separate action after review; tests supply only fake endpoints and installer paths.

## Acceptance

Separate processes observe wait → main or commander message → one numbered worker start with normal rotation; worker-authored and old messages, concurrent loops and restarts do not duplicate it. A delivered commit produces a fake PR, waits for CI on its current merge candidate, merges one at a time and installs the observed merge. Conflict and failing CI each post one repair instruction and resume the same task. Tests move main during CI and immediately before merge, drop external responses, and leave check state unknown to verify none authorizes an untested merge. Run `make verify` on the integrated candidate. These tests do not open or merge a real PR and do not install into the operating environment.
