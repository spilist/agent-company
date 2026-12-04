---
schema: ac.document/v1
id: adr-0004
kind: decision
title: Issue admission and structural quality
revision: 1
sources:
  - ../../design/2026-12-04-proposal.md#설계-대화의-합의-기록
decision:
  status: accepted
  decided_on: "2026-12-05"
  discussion_decisions: [6, 8]
  supersedes: []
---

# Issue admission and structural quality

## Context

Length is a proxy for maintainability and an especially poor one for mechanically generated artifacts.
Design alternatives belong where a decision is reviewed, and efficient check selection needs clear ownership in the code itself.
ac should reuse established issue and review infrastructure while owning its company-specific contracts.

## Decision

GitHub owns formal mission, design, and defect issues and PRs.
ac owns assignments, execution, conversations, and knowledge.
Formal issue registration and updates go through ac CLI and the same domain admission rules.
A shared adapter coordinates GitHub observation and writes; internal heartbeats and every small activity do not become GitHub comments.

Design-labeled issues must contain a proposal, at least two other alternatives, and comparison evidence before registration.
Applying the label later or editing a registered issue must satisfy the same rule on the resulting issue.
The shared rule is the source for validation, actionable diagnostics using “해야 한다,” and skill guidance.
Review judges the substance of the alternatives; field presence and counts cannot establish that substance.
Follow-up implementation commits refer to the existing decision while its assumptions remain valid.

Colocate authored behavior, specifications, and direct verification by domain.
Select verification through these ownership units and declared dependencies, including generators and their outputs.
Unknown impact broadens verification; accumulating selector exceptions is a signal to repair the structure.
Authored source size prompts design reconsideration, without a uniform length failure threshold.
Mechanically generated code and expanded proof artifacts have no quality length cap; provenance, reproducibility, and build/runtime cost still matter.
LLM-authored code maintained by hand is authored source.

Owned code has no explanatory comments; use structure, names, contract documents, and necessary machine annotations.
Preserve legal notices and upstream attribution.
Reuse proven tools, official SDKs, standard libraries, and operating-system abstractions before adding equivalent ac machinery.

## Alternatives considered

| Alternative | Why it was not selected |
|---|---|
| Enforce length limits or alternatives in every commit message | Rewards arbitrary splitting or repetitive justification instead of examining the design at its decision boundary. |
| Make ac own the entire issue and PR platform | Adds infrastructure beyond its distinct operating responsibilities. |
| Rely on skill instructions alone | Leaves the admission contract unenforced at the actual write boundary. |

## Consequences and open implementation details

GitHub credentials, supported write paths, and handling of out-of-band edits must be designed before claiming CLI-only enforcement.
The CLI cannot by itself prevent every administrator from changing GitHub directly.
An external edit must not silently become an ac-admitted design decision.
The exact issue payload, permission arrangement, and reconciliation policy remain open.
The first local document checker validates repository metadata; it does not yet enforce GitHub issue admission or judge design quality.
Revisit tool and adapter choices when observed API cost, missing capabilities, or maintenance burden warrants it.
