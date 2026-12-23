---
status: accepted
decided_on: "2026-12-05"
sources:
  - "[Conversation-state clarification](<../design/Initial Design Discussion.md#clarifications>)"
  - "[Conversation intake review](<../design/Initial Design Research.md#conversation-intake>)"
---

SQLite owns verbatim conversations and durable execution records; Markdown owns authored knowledge and decisions.
A single controller accepts company mutations, while machine daemons execute work and report observations.

The operator selected SQLite for original conversations after reviewing the earlier file-oriented proposal.
The [intake review](<../design/Initial Design Research.md#conversation-intake>) supplied the concrete replay, source-preservation, and uncertain-receipt boundaries.

## Choice

Keep knowledge readable with ordinary filesystem tools and `rg`.
Store original messages and their reception records in one SQLite transaction, preserving source identity and conversational context.
Keep imported provider logs as immutable source snapshots; render conversation Markdown on demand as a disposable view.
Original language and whitespace belong to the source; the repository's English-only rule does not alter external conversation data.

Preserve claims, generations, delivery receipts, pending publication, and uncertain external effects in the execution ledger.
Search indexes are rebuildable; the ledger is not a cache.
[Formal issues and PRs](<Issue Admission and Structure.md>) remain in GitHub.

Files and SQLite have separate durability boundaries.
Publication must connect content, base revision, adoption, and recovery state; detecting a file edit does not adopt policy.
Use common metadata where a consumer needs it, following the [documentation rules](../Documentation.md) for repository pages.
The runtime publication schema remains an implementation decision.

Support manual restart and consistent backup restoration after stopping the previous writer.
Preserve local artifacts during disconnection and suspend new assignments and unauthorized effects.
Git push and filesystem synchronization do not serve as a multi-host ownership protocol.
Automatic failover follows demonstrated availability needs; controller recovery is separate from [main-session replacement](<Company and Conversations.md>).

## Alternatives

| Alternative | Reason not selected |
|---|---|
| All state in files | Requires more custom claim, journaling, deduplication, and recovery machinery. |
| All content in a database | Makes direct knowledge access and editing secondary to database access. |
| Replicated controllers initially | Expands replication and fencing obligations before the first usable flow. |

## Consequences

Verify interruption between source preservation, commit, and notification without losing acknowledged messages or inventing adoption.
Include the database and archived source snapshots in backups; retry after a lost receipt with the same identities.
Ownership checks cannot undo external writes; reconcile uncertain [effects](<../Company Vocabulary.yaml>) before retrying.
Revisit controller availability when measured downtime or recovery cost prevents the required outcome.
