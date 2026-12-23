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
The [roadmap](Roadmap.md) owns the end picture and mission order; [development](Development.md) describes executable tools.

## Implementation language

Write executable code in Rust, including Rust generated from formal sources.
This covers operating tools, Make recipes, CI steps and one-off scripts.
Two exceptions exist: the shell needed to install ac, and the code Svelte requires.
Source: comment `3489230d-3d7f-4c5b-87aa-d5481890905d`.

The [verification check](Development.md#implementation-language) tracks remaining violations until their removal.
