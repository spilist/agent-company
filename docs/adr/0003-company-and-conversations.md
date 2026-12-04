---
schema: ac.document/v1
id: adr-0003
kind: decision
title: Company autonomy and conversations
revision: 1
sources:
  - ../../design/2026-12-04-proposal.md#설계-대화의-합의-기록
decision:
  status: accepted
  decided_on: "2026-12-05"
  discussion_decisions: [4, 5, 7, 10]
  supersedes: []
---

# Company autonomy and conversations

## Context

Company means a military company: 중대, with a commander role and members.
Commander's intent shares purpose, desired outcome, and constraints so members can choose methods within their authority.
Routing every comment through one long-lived agent creates a growing context and coordination bottleneck.

## Decision

Members pull useful work according to shared goals, priority, authority, dependencies, and available resources.
ac admits claims atomically and prevents conflicting ownership; a model need not replan the whole company for each wake.
Temporary conversation owners receive the parent, original messages, relevant accepted decisions and revisions, and delegated authority.
The same conversation stays with its current owner when possible; ownership and knowledge survive replacement of the provider session.

Main is the replaceable commander role for cross-goal conflicts, priorities, and continuing operator conversation.
A stable main parent points to the currently assigned session.
Manual assignment updates the displayed role and agent role context from the same record, and subsequent comments are delivered automatically.
Missing sessions or delivery failures leave messages pending.
Reassignment uses the existing claim/generation contract so a previous owner's late response cannot complete the new owner's work.

Every operator contribution is a message attached to a stable parent, including goal, document section, decision inbox, main, or session.
A title, heading text, or current filter is a presentation choice, not identity.
Original messages, resolutions, and adopted decisions remain distinct.
Closing a conversation can produce a wiki resolution; adoption separately checks authority and relevant base revisions.
Owners may publish knowledge and adopt delegated decisions directly within their existing authority.
Unresolved conflicts and decisions outside that authority go to the appropriate decision maker.
Reopening preserves prior messages and accepted history while permitting a new resolution.

Wiki content uses the common frontmatter contract from [0001](0001-state-ownership.md).
Gardening has exactly this rule:

> 네가 정보 탐색하면서 힘들었다면 다음의 너를 위해 개선.

Progress means contribution to the goal, including investigation, verification, and a justified decision that removes uncertainty.
When no valuable action is available, record the reason and observable condition for resuming, then wait.
Useful outstanding work still requires persistence; the policy does not require a code change from every session.

## Alternatives considered

| Alternative | Why it was not selected |
|---|---|
| Main processes every comment and approves every conclusion | Concentrates context, latency, and routine decisions in one session. |
| Independent agents coordinate only through their private memories | Makes conflicting decisions, handoff, and consumer evidence harder to reconcile. |
| Require every session to leave a change | Rewards activity even when the goal benefits from investigation, deletion, or waiting. |

## Consequences and verification

The company must preserve work, authority, decisions, and original evidence outside any agent's private context.
One conversation's adoption may invalidate another's base revision; retain the latter's proposal and expose the conflict.
Read receipts are not agreement, summaries are not adopted policy, and agent completion is not consumer acceptance.
Exercise main replacement, stale responses, new messages arriving during resolution, and resumption after the owner exits.
Independent review criteria and the detailed pull/admission policy remain to be specified at their actual risk boundaries.
Revisit routing when observed context recovery, conflict frequency, or operator response latency makes it ineffective.
