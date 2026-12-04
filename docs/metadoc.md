Each fact has one owning source; other pages link to it.
Repository documentation uses awiki's path-based identity and a short summary before any heading.

## Page shape

Use English throughout the repository, including historical records, examples, diagnostics, and generated output.
The filename names the page: omit H1 and redundant title or ID metadata.
Start with a paragraph that summarizes the subject, then use sentence-case H2 sections where needed.
Keep each prose sentence on its own source line and each link beside its explanation.

## Ownership

README points to AGENTS; AGENTS is a short index.
Keep setup and commands in [development](development.md), future work in the [roadmap](roadmap.md), and choices with their reasons in [ADRs](decisions.md).
Keep code contracts and their verification beside the implementation.
The files under `design/` summarize discussion and research; accepted decisions supersede their proposals.
Generated reference material is rendered on demand rather than committed as another document to maintain.

## Metadata and links

Ordinary topic pages need no frontmatter; use metadata only when a consumer needs it.
ADRs use YAML for decision state, date, and source links; the [Lean rules](../crates/ac-cli/src/docs/spec/Rules.lean) own the checked fields.
Git records revisions, and paths identify repository pages; runtime object identities are a separate [domain contract](primitives.yaml).
Use relative Markdown links to existing files, including links inside frontmatter.
Use `awiki rename -root . -recursive` when moving a page so inbound links follow it.

## Gardening

If finding information was difficult, improve it for your next visit.
Run `make format-docs` and `make verify` after changes; awiki checks summaries, links, and graph connectivity.
