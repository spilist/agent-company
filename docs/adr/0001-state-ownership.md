---
schema: ac.document/v1
id: adr-0001
kind: decision
title: State ownership and manual recovery
revision: 1
sources:
  - ../../design/2026-12-04-proposal.md#설계-대화의-합의-기록
decision:
  status: accepted
  decided_on: "2026-12-05"
  discussion_decisions: [1, 7]
  supersedes: []
---

# State ownership and manual recovery

## Context

Knowledge should remain readable and searchable with ordinary filesystem tools.
Concurrent work also needs durable ownership, delivery, and recovery records that Markdown search cannot supply.
The initial multi-machine system must stay understandable and recoverable without first building automatic failover.

## Decision

Markdown is canonical for conversations, knowledge, and decisions.
SQLite is canonical for execution claims, generations, delivery receipts, pending publication, and external-effect recovery.
Search indexes and view caches can be rebuilt; the execution ledger cannot be discarded as a cache.
GitHub owns formal issues and PRs as specified in [0004](0004-issue-admission-and-structure.md).

One Rust controller accepts authoritative company mutations; machine daemons execute and observe work.
Remote hosts do not independently adopt decisions or merge competing copies of the execution ledger.
Loss of controller connectivity stops new assignments and unauthorized effects while existing local artifacts remain available for recovery.

Markdown publication and SQLite updates are separate durability boundaries.
Publication must connect the intended content, its hash, the base and adopted revisions, and recoverable intermediate states.
Direct file editing remains possible; detecting an edit does not itself grant authority or adopt a policy.
Readers may use `rg` and ordinary file tools, while mutations that change accepted operational state check revisions and authority.

Wiki publication uses one versioned YAML frontmatter contract for identity, kind, title, aliases, revision, and sources, with only the necessary fields for each kind.
Exact runtime field types and migration rules will be fixed with the first publication path.

Manual recovery is in the initial scope: restart against preserved state, or restore a consistent backup after stopping the previous writer.
Controller recovery and the manual replacement of the main agent session are separate operations.
Automatic controller failover is deferred.

## Alternatives considered

| Alternative | Why it was not selected |
|---|---|
| All state in Markdown and filesystem locks | Preserves file uniformity but makes ac own more journaling, claim, deduplication, and crash-recovery machinery. |
| Database as the source for all content, Markdown as export | Simplifies some transactions but makes ordinary file editing and knowledge access secondary to the database. |
| Replicated controllers with automatic election from the start | Improves availability while expanding state replication, fencing, and recovery obligations before the first usable flow. |

## Consequences and verification

Backups must preserve the relationship between canonical files and the execution ledger; copying only the search index is insufficient.
The first implementation must exercise interruption between file publication, ledger commit, and notification, and recover without inventing adoption or losing acknowledged messages.
Lease expiry and generation checks protect state acceptance; they do not undo an external write that already happened.
Reuse provider idempotency and reconcile uncertain effects as described by the [primitives](../primitives.yaml).

The exact filesystem layout, SQLite schema, publication protocol, and backup mechanism remain implementation decisions.
Revisit single-controller availability when observed downtime or recovery cost prevents the required product outcome.
