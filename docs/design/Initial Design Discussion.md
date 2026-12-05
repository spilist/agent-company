The design discussion established ac as a software factory and operating system for an agent company acting within shared commander's intent.
This is an English summary, not a verbatim transcript; [accepted decisions](../Decisions.md) govern current architecture and the [roadmap](../Roadmap.md) owns planned work.

## Decisions

The operator selected the recommended direction in ten discussions on December 4 and 5, 2026.
Later corrections below refine those choices rather than starting a separate specification.

| Discussion | Agreed direction | Owning record |
|---|---|---|
| 1 | Markdown for knowledge; SQLite for the durable execution ledger and rebuildable indexes. | [State ownership](<../adr/State Ownership.md>) |
| 2 | Begin with a real executable formal contract and derive code and readable behavior from it. | [Specification origin](<../adr/Specification Origin.md>) |
| 3 | Use one machine, one member, and a small web workspace for an actual ac improvement. | [Early self-development](<../adr/Early Self-Development.md>) |
| 4 | Goal-based pull, temporary conversation ownership, and a replaceable main role. | [Company autonomy](<../adr/Company and Conversations.md>) |
| 5 | Adopt within delegated authority, preserve sources and revisions, and use common wiki metadata. | [Conversations](<../adr/Company and Conversations.md>) |
| 6 | Review source structure and alternatives at design admission rather than imposing uniform length or commit-message gates. | [Admission and structure](<../adr/Issue Admission and Structure.md>) |
| 7 | One controller with manual recovery, plus explicit main assignment and automatic comment delivery. | [State ownership](<../adr/State Ownership.md>) |
| 8 | GitHub owns formal issues and PRs; ac owns company operations and reuses established infrastructure. | [Issue admission](<../adr/Issue Admission and Structure.md>) |
| 9 | Ordered parent boards and progressive detail before a free-placement canvas. | [Shared views](<../adr/Shared Views.md>) |
| 10 | Judge contribution to the goal, including investigation and justified waiting, instead of requiring a change from every session. | [Company autonomy](<../adr/Company and Conversations.md>) |

## Clarifications

The company metaphor means a military company, with a commander and members choosing methods within shared intent.
Its continuity belongs in shared records rather than one agent's memory.

The operator reduced gardening to one rule: if finding information was difficult, improve it for your next visit.
The earlier proposal for obligatory checks on every read was withdrawn.

Generated code has no source-quality length cap.
Authored Lean, TLA+, generators, adapters, and application code remain design-review subjects, but size alone does not fail a gate.
The proposed commit-message alternatives gate moved to design-issue admission through ac CLI.
Alternatives require evidence and substantive review; counting fields cannot judge their quality.

The operator identified intent drift between code, documents, and proofs as a central concern.
Domain meaning is authored first; executable definitions and their properties then become the behavioral source.
Human review compares derived behavior with intent, including allowed behavior and assumptions.

Manual controller recovery and replacement of the main agent session are distinct.
Main has a stable conversation target and a manually assigned session; display and message routing use that same assignment.
The original request explicitly described named tmux sessions, coding-agent CLIs, per-host scheduled work, and SSH/tmux input.
The operator clarified that main must support both Codex and Claude Code and that automatic input must reach an already-running CLI session, including starting a new turn without operator action.
This is retained product scope, not an additional requirement introduced by the later clarification.
The owning [conversation decision](<../adr/Company and Conversations.md>) includes these execution and delivery requirements.

Repository documentation must be self-contained and independent of any particular connected product.
The operator selected the ADR checker as the first Lean/IL/Rust bootstrap and required metadata on ADRs themselves.
Subsequent review removed duplicated per-page IDs, titles, schema markers, and revision counters from repository documentation.
Files identify pages; Git records their history; runtime object identity remains a separate concern.

Machine file browsing includes direct file viewing through browser capabilities, with additional renderers for selected formats.
It is planned work, not a README feature inventory.

The operator required English throughout the repository, filename-based document names, no H1, and a summary as the first paragraph.
[Documentation rules](../Documentation.md) and executable checks carry these requirements forward.

Later review favored flat primitive identities with explicit relations and local hierarchies only where useful.
The operator adopted capabilities over features, orthogonality, composability, and the comparisons in [Less but better](<../Core Operating Principles.md#less-but-better>).
Principles and templates guide initial work; executable gates give repair actions without duplicating checked rules in prose.
Original operator messages, including brief acknowledgments, must remain verbatim and connected to their conversational context.
The operator later selected SQLite as the conversation authority, with provider logs preserved as source snapshots and Markdown generated for reading.
Authored knowledge remains in Markdown; conversation data lives outside the source repository in its original language.

## Scope retained from the initial proposal

The web uses SvelteKit; ac-owned CLI, server, daemon, and operating behavior use Rust.
Suitable external tools may use other languages.
Development tooling and formal methods enter at the first working foundation.

Multi-machine communication uses Tailscale and SSH, with repository slugs under tailnet URLs.
Machine daemons preserve execution and observations; official self-hosted runners share the machines' resource budgets.
Performance includes latency, CPU, memory, disk, tokens, and operator attention.

Terminal rendering and the mobile coding keyboard will reuse an external implementation when available.
They do not block the initial company loop.
Agent CLIs and terminal sessions remain adapters, with availability and capabilities observed on each host.

The [workflow hypotheses](<Company Workflow Hypotheses.md>) describe candidate runtime boundaries, and the [research record](<Initial Design Research.md>) records their basis and limits.
The [workspace concept](<Workspace Concept.html>) is a historical interactive mockup using sample data, not a running company view.
