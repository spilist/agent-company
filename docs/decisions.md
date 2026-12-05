agent-company coordinates an agent company working within shared commander's intent.
These accepted decisions define its architecture; the [primitives](primitives.yaml) define domain meaning and point to implemented contracts.

| Decision | Choice |
|---|---|
| [State ownership](adr/0001-state-ownership.md) | SQLite conversations and execution records, Markdown knowledge, one controller. |
| [Specification origin](adr/0002-specification-origin.md) | Derive executable behavior and contract documents from a formal definition. |
| [Company and conversations](adr/0003-company-and-conversations.md) | Mission command, connected objects, replaceable commander. |
| [Issue admission and structure](adr/0004-issue-admission-and-structure.md) | Shared admission rules, colocated contracts, existing infrastructure. |
| [Shared views](adr/0005-shared-views.md) | Common evidence through ordered boards and progressive disclosure. |
| [Early self-development](adr/0006-early-self-development.md) | Use the smallest working company to improve itself. |

The [discussion summary](../design/2026-12-04-proposal.md) records the choices and corrections; it is not a verbatim transcript.
The [roadmap](roadmap.md) owns upcoming work; [development](development.md) describes executable tools.
