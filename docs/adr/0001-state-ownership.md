---
status: accepted
decided_on: "2026-12-05"
sources:
  - "[Design discussion](../../design/2026-12-04-proposal.md#decisions)"
---

Markdown owns conversations, knowledge, and decisions; SQLite owns durable execution records.
A single controller accepts company mutations, while machine daemons execute work and report observations.

## Choice

Keep knowledge readable with ordinary filesystem tools and `rg`.
Preserve claims, generations, delivery receipts, pending publication, and uncertain external effects in the execution ledger.
Search indexes are rebuildable; the ledger is not a cache.
[Formal issues and PRs](0004-issue-admission-and-structure.md) remain in GitHub.

Files and SQLite have separate durability boundaries.
Publication must connect content, base revision, adoption, and recovery state; detecting a file edit does not adopt policy.
Use common metadata where a consumer needs it, following the [documentation rules](../metadoc.md) for repository pages.
The runtime publication schema remains an implementation decision.

Support manual restart and consistent backup restoration after stopping the previous writer.
Preserve local artifacts during disconnection and suspend new assignments and unauthorized effects.
Automatic failover follows demonstrated availability needs; controller recovery is separate from [main-session replacement](0003-company-and-conversations.md).

## Alternatives

| Alternative | Reason not selected |
|---|---|
| All state in files | Requires more custom claim, journaling, deduplication, and recovery machinery. |
| All content in a database | Makes direct knowledge access and editing secondary to database access. |
| Replicated controllers initially | Expands replication and fencing obligations before the first usable flow. |

## Consequences

Verify interruption between file publication, ledger commit, and notification without losing acknowledged messages or inventing adoption.
Ownership checks cannot undo external writes; reconcile uncertain [effects](../primitives.yaml) before retrying.
Revisit controller availability when measured downtime or recovery cost prevents the required outcome.
