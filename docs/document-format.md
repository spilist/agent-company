---
schema: ac.document/v1
id: document-format
kind: reference
title: Document frontmatter rules
revision: 1
sources:
  - ../crates/ac-cli/src/docs/spec/Rules.lean
---

# Document frontmatter rules

Generated from the Lean rule definitions; regenerate instead of editing this file.
These rules apply to repository documents under `docs/`.
A document begins with YAML between two lines containing `---`.
Use stable IDs, increment revision when an existing document changes, and keep source references.
The checker validates the following metadata predicates, not historical revision increments or the truth of a decision.

| Rule | Applies when | Required action |
|---|---|---|
| `doc.schema` | always | schema에는 다음 값 중 하나를 기록해야 한다: ac.document/v1. |
| `doc.id` | always | id에는 공백이 아닌 문자열을 기록해야 한다. |
| `doc.kind` | always | kind에는 다음 값 중 하나를 기록해야 한다: decision, guide, principle, plan, reference. |
| `doc.title` | always | title에는 공백이 아닌 문자열을 기록해야 한다. |
| `doc.revision` | always | revision에는 1 이상 18446744073709551615 이하의 정수를 기록해야 한다. |
| `doc.sources` | always | sources에는 공백이 아닌 문자열로 된 목록을 기록해야 한다. 최소 항목 수: 0. |
| `decision.status` | kind = decision | decision.status에는 다음 값 중 하나를 기록해야 한다: proposed, accepted, rejected, superseded. |
| `decision.date` | kind = decision; decision.status = accepted | decision.decided_on에는 공백이 아닌 문자열을 기록해야 한다. |
| `decision.supersedes` | kind = decision | decision.supersedes에는 공백이 아닌 문자열로 된 목록을 기록해야 한다. 최소 항목 수: 0. |
| `decision.accepted-sources` | kind = decision; decision.status = accepted | sources에는 공백이 아닌 문자열로 된 목록을 기록해야 한다. 최소 항목 수: 1. |

Unknown fields are currently permitted; aliases and discussion_decisions are optional metadata.
Date values are checked as nonempty text; calendar validity is not yet checked.
The CLI separately checks duplicate IDs across the selected documents and parses YAML.
Reference resolution, authority, body content, and the substance of alternatives remain outside this checker.
An accepted repository ADR records a design decision; it does not perform runtime policy adoption.
See the [verification boundary](../crates/ac-cli/src/docs/README.md) for proofs and remaining trust assumptions.
