---
status: accepted
decided_on: "2026-12-05"
sources:
  - "[View decision](<../design/Initial Design Discussion.md#decisions>)"
  - "[Information-design research](<../design/Initial Design Research.md#team-management-and-information>)"
  - "[Browser constraints](<../design/Initial Design Research.md#network-and-browser-constraints>)"
relations:
  - kind: depends_on
    target: "[Company and conversations](<Company and Conversations.md>)"
    scope: durable-context
---

Humans and agents use the same identities, revisions, and evidence through views suited to each reader.
The initial dashboard uses ordered boards and progressive disclosure to make goals and needed decisions understandable on desktop and mobile.

The [information-design comparison](<../design/Initial Design Research.md#team-management-and-information>) applies Engelbart's viewspecs to shared sources, Few's dashboard guidance to goal-first overviews, and Tufte's comparable displays to consistent boards.
The ordered-board starting point remains an operator-selected design hypothesis, to be checked through actual reading and navigation.

## Choice

Use the [company vocabulary](<../Company Vocabulary.yaml>) for visible role and workflow names.
**Organisation** in [Links](../../web/src/Company.svelte) names each role of the vocabulary, links its definition and shows who holds it now and what they are doing, from the records the board already sends; a role without a record says so.
The vocabulary supplies `ac company describe`, which keeps the relationships and selected views.
Until 2026-12-24 an offline page drew the authored model apart from any live roster. The commander then asked that the screen be meaningful, and a diagram that named nobody answered no question.

Place current goals and shared commitments above conversation boards.
Use progressive disclosure from overview to judgment to evidence, preserving reading position and exposing material conflicts immediately.
The inbox, boards, and thread/wiki modes project the same records; new messages do not unexpectedly reorder the workspace.

Show who must decide, why it matters, and what work the answer unblocks.
Keep read, answered, summarized, adopted, executed, and accepted states distinct.
Expose omissions in partial results and distinguish observed resource usage from stale or unavailable data.

Use SvelteKit behind a tailnet URL with a repository base path covering assets, APIs, callbacks, and worker scope.
The daemon owns execution and log continuity; mobile workers are not assumed to run permanently.
The [roadmap](../Roadmap.md) owns file browsing and terminal work.

## Alternatives

| Alternative | Reason not selected initially |
|---|---|
| Free-placement canvas | Adds spatial arrangement and mobile interaction work before validating the information flow. |
| Terminal wall as the primary view | Shows activity without directly organizing goals, decisions, and consumer evidence. |

## Consequences

Use a real conversation to verify that a reader can identify the needed decision and reach its evidence without losing position.
Verify base-path behavior and return from disconnected or suspended pages.
Add a free canvas only when observed work shows value beyond ordered views.
