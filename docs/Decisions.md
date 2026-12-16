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

The commander wrote on 2026-12-12 in the architecture discussion (comment `3489230d-3d7f-4c5b-87aa-d5481890905d`).

> 셸은 ac를 설치하는 그 목적 외에는 있으면 안됨. 나머지는 모두 러스트여야 함. 스벨트 때문에 있어야 하는 거 빼곤 모두 러스트임을 보장해야 함

Write executable code in Rust, including Rust generated from formal sources.
Only shell needed to install ac and code required by Svelte are exceptions.
Make recipes and CI shell steps count as shell under this rule (commander confirmation `44fbe52f-3383-4107-aa7f-0a1c2290cbb8`).
This applies to operating tools, including one-off scripts.
The [verification check](Development.md#implementation-language) tracks remaining violations until their removal.
