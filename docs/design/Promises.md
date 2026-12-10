---
profile: design
---

The commander needs to see what agents committed to do, which words caused each commitment, and how each of those words was handled. A conversation comment alone cannot express an open obligation or its deadline.

## Existing practice

The legacy `~/.cache/ceal-orchestration` promise store records source, task, deadline, opening and closure evidence; its timeline design requires opening the promise alongside the reply and exposing overdue work. Its timeline describes promises scattered across asks, jobs and notes, and an unobserved recurring promise. The historical store also includes inferred sources and timestamps and old completion signals that do not establish the promised action. This design takes the immediate explicit record and visible deadlines, without importing those uncertain historical claims or running the legacy system.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Atomic promise comment with small links | Keeps the actual words and author in the existing conversation, adds source and deadline, and resolves with a visible comment. | The conversation already owns comments and authenticated authors. |
| Ordinary comments only | Less storage, but cannot reliably select open commitments or distinguish a deadline from prose. | The legacy timeline documents commitments dispersed in unstructured notes. |
| Separate workflow for every promise | Tasks already support progress and evidence, but creating a task for every brief assurance adds lifecycle and authority that small replies need not have. | Existing work is linked as a possible outcome rather than duplicated. |

## Smaller alternative

A structured comment alone was considered. Without a durable source and resolution link, selecting open and overdue promises depends on guessing from text or overwriting history. The new records hold only those links and the deadline; comments, work and authorship remain existing records.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Participation and ownership of recording and resolution | Lean | | Authenticated request boundary and rejection of a different owner. |
| Commander source, outcome kind, outcome checkability, outcome holds, and resolution state | Lean | | Database boundary verifies source and existing linked records. |
| Promise and resolution written together with their comments | Handwritten | Atomicity belongs to the existing single-writer transaction; Lean does not model database failure. | Request replay and rollback at the workspace boundary. |
| Deadline syntax and reference existence | Handwritten | SQLite and the database contain the actual time and records; the model receives their validity as facts. | Invalid deadline, missing or wrong-thread references. |
| Overdue selection and single overdue alert | Lean | | Browser view with an overdue and a future promise; second write keeps the first notification. |
| Ordering by deadline | Handwritten | Presentation sorts supplied timestamps; it does not decide or persist state. | Browser view with an overdue and a future promise. |
| Rebinding an open promise's outcome | Lean | | Rebind keeps the open state and the first notification, and the next board read rejudges the condition. |
| Closing a bound promise whose outcome is observed exactly matching | Lean | | The close carries the matching record id as evidence and appears among closed promises; a promise bound by the very write that would close it is judged on the next write. |

## Recommendation

Add the explicit links to the existing [workspace](<../../crates/ac-cli/src/workspace/Workspace Contract.md>), not a second copy of task or comment history. Record no outcome for an unlinked commander message rather than guessing a relationship from chronology. A human must assess whether cited evidence actually proves completion and whether a cited response or refusal is adequate.

## Acceptance

An agent sends a promise referencing a commander's message; the commander sees its owner, words, deadline and overdue status on the first page and in the conversation. A resolution records evidence or a reason, and an explicit outcome points to the existing reply or work. Invalid source, second resolution and unauthorized resolution fail without leaving a partial comment.

A promise may bind one observable outcome: `outcome_kind` (`task`, `comment`, or `commit`), `outcome_reference` (the task id, comment id, or commit hash), and for a task also `outcome_phase` (the journal phase that completes it). `checkable` is whether kind, record, and phase can be judged at all; `outcome_holds` is whether the bound record has matched. A condition that cannot be judged or is wrong stays open and the board shows the promise as `확인 불가`. Resolving with evidence for a bound promise requires the evidence to name the bound reference and the outcome to have happened; resolving one promise never resolves another.

When the bound outcome is observed exactly matching (the named task reaches the named phase, the named comment exists, or the named commit has entered the named main branch), ac closes that promise itself and records the matching record id as its evidence on the board's closed promises. This is an evidenced close, not a silent one; a mismatched or unjudgeable condition stays open as `확인 불가`. The human `resolve_promise` path is unchanged. A promise bound or rebound by a write is not closed by that same write, so correcting a condition rejudges it without a silent close; the next write judges the new condition. A commit is judged in the promise's repository checkout (the host's `repositories.json` mapping): the exact match is the commit being an ancestor of `origin/main` (`git merge-base --is-ancestor`). A commit that exists but is not on main stays open and checkable; without the checkout, or when git cannot answer, it stays open as `확인 불가`.

An overdue open promise is notified exactly once: the first write at or after its deadline records `notified_at`, later writes keep it. Its owner can rebind an open promise's outcome; the promise stays open, keeps its first notification, and the next board read rejudges the new condition. A closed promise cannot be rebound.

The [shipment reviews](<reviews/Promises.md>) record findings, scope and dispositions.
