---
status: accepted
decided_on: "2026-12-05"
sources:
  - "[Design discussion](../../design/2026-12-04-proposal.md#decisions)"
---

The military-company metaphor follows mission command: members choose methods within commander's intent (purpose, desired outcome, and constraints).
Members pull useful work, conversation owners handle local context, and main coordinates cross-goal conflicts and continuing operator conversation.

## Choice

Admit work against shared priorities, authority, dependencies, and resources with atomic ownership claims.
Give conversation owners the original messages, conversation target, relevant decisions and revisions, and delegated authority.
Preserve that context outside any provider session so another session can continue the work.

Keep object identities flat and connect them through explicit relations, following [It is not a tree](https://wiki.g15e.com/pages/It%20is%20not%20a%20tree).
Evidence may support several work items or decisions without duplication or reparenting.
Conversation attachment identifies where a discussion lives; it does not impose a global containment tree.
Use local hierarchies where the domain requires them and derive navigation views from the same objects.

Assign main manually and deliver its comments automatically through a stable target.
Role display and agent context use the same assignment record; absent sessions leave messages pending.
Use claim generations to reject completion from a previous owner after reassignment.

Main must work with both Codex and Claude Code running as interactive CLI sessions.
All members use real CLI sessions on their hosts; delivery must reach an already-running session and start a new turn without operator input.
Use existing local or SSH terminal control and provider integration where suitable, preserving the assigned session and its terminal.
CLI is the initial ac interface; MCP is optional and does not own the wake lifecycle.
Ac owns comment delivery, scheduled work, watch events, and their installation and recovery, reusing host facilities for execution.

Keep original messages, resolutions, adopted decisions, and consumer acceptance distinct.
Preserve every operator message verbatim, including brief acknowledgments, with its source and conversational context; interpretation does not rewrite the original.
Owners may publish knowledge and adopt delegated decisions within existing authority, checking relevant base revisions.
Escalate unresolved conflicts and decisions outside that authority; reopening preserves earlier messages and choices.
[Gardening](../metadoc.md#gardening) improves information where retrieval was difficult.

Contribution includes investigation, verification, and justified decisions that resolve uncertainty.
Continue valuable work; otherwise record the reason and observable resumption condition and wait.
A session need not manufacture a code change.

## Alternatives

| Alternative | Reason not selected |
|---|---|
| Main handles every comment and approval | Concentrates context and routine decisions in one session. |
| Agents coordinate through private memory | Makes conflicts, handoff, and shared evidence harder to reconcile. |
| Every session must leave a change | Rewards activity even when investigation or waiting better serves the goal. |
| One global containment tree | Forces overlapping work, knowledge, and evidence into a single classification. |

## Consequences

Exercise main replacement, stale responses, new comments during resolution, and resumption after owner exit.
For both engines, observe an event reaching the same live CLI session and starting a turn, including local and remote delivery.
Distinguish persisted input, terminal submission, provider reception, and completed work; sending keys alone proves none of the later states.
Preserve proposals whose base revision has changed and expose the conflict.
Revisit routing when measured context recovery, conflict frequency, or operator response latency makes it ineffective.
