---
status: accepted
decided_on: "2026-12-05"
sources:
  - "[Autonomy and delivery clarifications](<../design/Initial Design Discussion.md#clarifications>)"
  - "[Team-management comparison](<../design/Initial Design Research.md#team-management-and-information>)"
  - "[Terminology and structure review](<../design/Company Terminology.md>)"
  - "[Earlier runtime review](<../design/Initial Design Research.md#live-session-delivery>)"
relations:
  - kind: depends_on
    target: "[State ownership](<State Ownership.md>)"
    scope: durable-context
---

The company uses an intentional military metaphor: the human is the commander, and the replaceable AI main role is the operations officer.
Members choose methods within the commander's intent, pull useful tasks and keep local conversation context; the operations officer coordinates across missions.

The existing orchestration charter and operator requirements supplied the company model.
The [management comparison](<../design/Initial Design Research.md#team-management-and-information>) contributed scoped delegation, shared mental models, and closed-loop communication as hypotheses to test with agents.

## Choice

Use the [company vocabulary](<../Company Vocabulary.yaml>) as the owning source for names, meanings, responsibilities and relations.
Use its mission, task, sortie, report and completion language in product views; stable implementation keys such as `goal`, `work` and `attempt` remain technical identifiers.
The [terminology review](<../design/Company Terminology.md>) explains the existing report's influence and the changes required by our principles.

The human sets intent and reserved decisions; assigning main appoints an operations officer within existing delegated authority.
A task force is a temporary focused assignment, including direct work with the commander, rather than another command tier.
Members, provider sessions, hosts and execution attempts remain distinct.
Roles and context do not grant permission beyond the recorded delegation.

Reports, checkpoints and deployment supply evidence; successful authorized consumer acceptance establishes completion for the applicable revisions.
A merge may be a useful delivery step without proving the mission's outcome.
Investigation, verification and justified waiting remain useful contributions without manufacturing a PR or deployment.

Admit work against shared priorities, authority, dependencies, and resources with atomic ownership claims.
Give conversation owners the original messages, conversation target, relevant decisions and revisions, and delegated authority.
Preserve that context outside any provider session so another session can continue the work.

Keep object identities flat and connect them through explicit relations, following [It is not a tree](https://wiki.g15e.com/pages/It%20is%20not%20a%20tree).
Evidence may support several work items or decisions without duplication or reparenting.
Conversation attachment identifies where a discussion lives; it does not impose a global containment tree.
Use local hierarchies where the domain requires them and derive navigation views from the same objects.

Assign the operations officer to main manually and deliver its comments automatically through a stable target.
Role display and agent context use the same assignment record; absent sessions leave messages pending.
Use claim generations to reject completion from a previous owner after reassignment.

All members use interactive CLI sessions on their hosts by default; eligible idle sessions must receive input and start a new turn without operator input.
Busy, question, draft and unavailable states remain pending unless a qualified provider policy safely handles them, preserving that provider’s turn semantics.

The shared runtime must support Muse Code, OpenCode, Codex, Claude Code and future providers through provider-specific adapters; an authorized actor can also select noninteractive execution.
The [runtime migration draft](<../design/Interactive Runtime Migration.md>) distinguishes the target architecture from qualified provider and transport combinations.
Use existing local or SSH terminal control and provider integration where suitable, preserving the assigned session and its terminal.

CLI is the initial ac interface; MCP is optional and does not own the wake lifecycle.
Ac owns comment delivery, scheduled work, watch events, and their installation and recovery, reusing host facilities for execution.

Keep original messages, resolutions, adopted decisions, and consumer acceptance distinct.
Preserve every operator message verbatim, including brief acknowledgments, with its source and conversational context; interpretation does not rewrite the original.
Owners may publish knowledge and adopt delegated decisions within existing authority, checking relevant base revisions.
Escalate unresolved conflicts and decisions outside that authority; reopening preserves earlier messages and choices.
[Gardening](../Gardening.md) improves information where retrieval was difficult.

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
