---
schema: ac.document/v1
id: architecture-decisions
kind: guide
title: Accepted architecture decisions
revision: 1
sources:
  - ../../design/2026-12-04-proposal.md#설계-대화의-합의-기록
---

# Accepted architecture decisions

The operator completed ten design decisions on 2026-12-04 and 2026-12-05.
Six ADRs group the connected decisions; acceptance applies to their stated direction, while each ADR names implementation details still to resolve.
The [conversation record](../../design/2026-12-04-proposal.md#설계-대화의-합의-기록) preserves the sequence and subsequent corrections.

| ADR | Accepted direction | Conversation decisions |
|---|---|---|
| [0001 — State ownership and recovery](0001-state-ownership.md) | Markdown knowledge, durable SQLite execution ledger, one controller, manual recovery | 1, 7 |
| [0002 — Specification as the behavioral source](0002-specification-origin.md) | Authored domain meaning, executable formal definition, derived documents and code | 2 and its supplements |
| [0003 — Company autonomy and conversations](0003-company-and-conversations.md) | Goal-based pull, scoped conversation ownership, delegated decisions, replaceable main | 4, 5, 10 |
| [0004 — Issue admission and structural quality](0004-issue-admission-and-structure.md) | GitHub issues through ac CLI, shared design rules, colocation and reuse | 6, 8 |
| [0005 — Shared views and dashboard](0005-shared-views.md) | Ordered parent boards with overview, judgment, and evidence levels | 9 |
| [0006 — Early self-development](0006-early-self-development.md) | Development foundation, one real formal contract, then the smallest usable company | 3 |

The [primitives](../primitives.yaml) define domain meaning and relationships without pretending that implementation or proof bindings exist.
The [roadmap](../development-roadmap.md) connects these choices to the next executable results.
Future decision changes retain their reason, evidence, consequences, and relation to the decision they replace.
These repository documents record accepted design; they are not records of a runtime decision-adoption transaction.
