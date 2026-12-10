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
| A waiting generation is eligible once a later authenticated main or commander message exists in the same conversation, and a new worker is not started while its prior worker or its reserved start remains active. | Lean | | |
| A new sortie has a new generation; a stale message, duplicate notification, worker post, or already consumed event cannot authorize another start. | Lean | | |
| Concurrent attempts cannot reserve more than one start for the same generation. | TLA+ | | |
| Reported commit identity, task and generation select one integration attempt; no commit is guessed from prose or the current checkout. | Lean | | |
| A PR may merge only after required CI succeeds on the actual proposed merge result for the still-current base and reported head. Missing, pending or unidentifiable checks are unknown; a changed base or head invalidates the observation. | Lean | | |
| A conflict or observed CI failure for the current report records one repair instruction and reopens that exact report for rework, then drives the same worker-start path. A stale attempt cannot supersede a newer report, take, assessment or revision. | Lean | | |
| At most one merge and its corresponding install are in flight; an interrupted effect is reconciled by observation before repeating it, including a merge whose response was lost. | TLA+ | | |
| Authoritative message ordering, durable compare-and-set records, GitHub calls, actual CI observations, overlord operations and installation. | Handwritten | External systems, time and process failures are outside the model. | Isolated processes with fake GitHub, fake overlord and fake installer exercise retries, base movement, conflicting workers, lost responses and failed installation. |

## Recommendation

Use a durable reconciliation loop whose work is keyed by task, generation and triggering message or report. A worker's own messages and messages preceding its wait are not replies. For workspace-mediated writes, `workspace_requests.sequence` supplies the shared order: the wait journal mutation and its workspace receipt commit together, as do a comment and its receipt. Join each comment ID to its request key, and require the reply receipt sequence to be greater than the exact current wait receipt sequence. A replay has the original sequence. A direct-journal legacy wait or an internally inserted message without a corresponding workspace receipt has no comparable ordering evidence and fails closed. Wall-clock timestamps and the separate journal and comment sequence numbers are not a common order. Serialize the read and reservation, and compare the current wait identity, task revision and generation, and thread generation under the same transaction or an equivalent atomic fence; a reply racing the wait is ordered by the transaction commit, not its timestamp. Reserve a start before calling overlord and reconcile the recorded pane or slot after interruption. Reuse the worker starter without specifying a CLI so its existing rotation applies, and assign a distinct numbered session identity. A new sortie must be admitted by a generation-fenced journal transition rather than bypassing the current owner. Existing `assign` reopens the task by revision and routes it using the main credential; the automation must also fence the specific wait and triggering event so two reconcilers cannot reserve duplicate starts.

The integration adapter must publish the exact reported commit and keep its PR identity. Capture both base and head, obtain the actual merge candidate and its CI results, and check that those identities remain current immediately before the merge. The external merge operation must itself have a conditional fence; a local read followed by an unconditional merge leaves a race. The lane remains occupied through installation and records whether each effect was observed. On timeout, inspect the PR and deployed revision before retrying; an unknown outcome is not a successful effect. Installation targets the merged commit, never merely the reported head. The install adapter executes `make upgrade` only in the configured installation checkout after verifying that checkout is exactly the observed merged commit; this runs outside the worker slot and is exercised only against an isolated installer in tests. Its failure remains visible and holds the lane until reconciled. Main retains assessment authority.

On conflict or failed CI the runner returns a report-scoped repair result to the supervisor; it does not itself assess. Acting with an explicitly configured main credential and its task management authority, the supervisor records one idempotent main-authored instruction keyed to the report and failure attempt. Reopening from `reported` uses a task and thread generation fence plus a comparison with the still-current report identity in the same atomic decision: assignment alone is insufficient because another report can replace the latest report without advancing the task generation. The recorded instruction is the durable trigger for the same numbered worker-start and CLI rotation path as a waiting reply. If the report, task, thread or observed failure is stale, the action is refused and reconciled afresh; it must not reopen accepted work or replace a newer report. A new report is a distinct attempt, not an assessment of the prior report.

The largest assumption is that a production GitHub adapter can observe and conditionally merge the exact CI-tested candidate against the current base; a head-only precondition is insufficient if main can change between inspection and merge. No production provider is supplied or qualified by this design. It must demonstrate the atomic base, head and tested-candidate guarantee, or use a provider-supported merge queue that tests the resulting candidate; otherwise integration remains disabled. The runner invokes only an explicitly configured provider process, whose contract includes report-scoped idempotency and the exact merged revision. Main enabling a qualified operating connection is a separate action after review; tests supply only fake endpoints and installer paths.

## Direct GitHub SHA rounds

Main's recorded decision `comment-auto-resume-sha` replaces the built-in queue adapter with a serialized update-branch and exact-head workflow-run check. Lean selects update, wait, repair, merge or install from the durable round and observed state; the adapter persists update and merge attempts before sending them. A changed base or head invalidates the round. An uncertain effect waits under its fence rather than being repeated. The existing generic atomic provider contract remains available.

This choice does not remove the external base race described above: GitHub's direct merge endpoint compares only the PR head. Nor does a nonempty successful run list prove that every required check was present. Thus the fake process tests demonstrate the requested sequence but cannot establish the original latest-main CI guarantee against concurrent external changes. The built-in adapter remains disabled pending main's operating review.

## Review of SHA adapter

Fresh-Eye Satisfaction: parent-delegated. Two independent reviews of commit `175c735` blocked shipment: the intent review read the task and main's decision, adapter and process tests, and the failure-order review read transport, durable state and supervisor. Neither reviewed all worker-resume or installer internals. Both found that repository-wide run listing could stall busy repositories and a confirmed merge rejection could leave the lane fenced forever. Act Before Ship: query runs by commit, classify confirmed merge rejections separately from uncertain outcomes, and exercise the rejection and changed-head boundaries in process tests. Their original verdicts remain block for that reviewed commit; the subsequent repair requires its own validation. The previously documented external base race and incomplete required-check evidence remain unresolved.

## Acceptance

Separate processes observe wait → main or commander message → one numbered worker start with normal rotation; worker-authored and old messages, concurrent loops and restarts do not duplicate it. A delivered commit produces a fake PR, waits for CI on its current merge candidate, merges one at a time and installs the observed merge. Conflict and failing CI each post one repair instruction and resume the same task. Tests race wait and reply in both orders, include direct-journal waits without receipts, race multiple reconcilers and replay requests, and replace a report before its old failure arrives. They move main during CI and immediately before merge, drop external responses, and leave check state unknown to verify none authorizes an untested merge or reopens newer work. Run `make verify` on the integrated candidate. These tests do not open or merge a real PR and do not install into the operating environment.
