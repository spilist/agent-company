agent-company coordinates an agent company working within shared commander's intent.
These accepted decisions define its architecture; the [primitives](<Company Vocabulary.yaml>) define domain meaning and point to implemented contracts.

An architecture decision record preserves a significant choice, the conditions behind it, alternatives, and consequences for future readers.
[Michael Nygard's introduction](https://www.cognitect.com/blog/2011/11/15/documenting-architecture-decisions) explains this practice; a later decision can build on or supersede an earlier one while preserving its history.
Smaller operating answers that workers would otherwise stop to ask are kept as [standing decisions](<Standing Decisions.md>).

| Decision | Choice |
|---|---|
| [State ownership](<adr/State Ownership.md>) | SQLite conversations and execution records, Markdown knowledge, one controller. |
| [Specification origin](<adr/Specification Origin.md>) | Derive executable behavior and contract documents from a formal definition. |
| [Company and conversations](<adr/Company and Conversations.md>) | Human commander, replaceable operations officer, connected objects. |
| [Issue admission and structure](<adr/Issue Admission and Structure.md>) | Shared admission rules, colocated contracts, existing infrastructure. |
| [Shared views](<adr/Shared Views.md>) | Common evidence through ordered boards and progressive disclosure. |
| [Early self-development](<adr/Early Self-Development.md>) | Use the smallest working company to improve itself. |

The [discussion summary](<design/Initial Design Discussion.md>) records the choices and corrections; it is not a verbatim transcript.
Each decision links its specific basis; typed relationships in frontmatter connect decisions, while claim-level evidence can use rich links under the [relation contract](<../crates/ac-cli/src/docs/Relation Contract.md>).
Use `ac docs graph --json docs` for the derived relationships and their originating declarations.
The [roadmap](Roadmap.md) owns upcoming work; [development](Development.md) describes executable tools.
