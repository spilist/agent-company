Each fact has one owning source; other pages link to it.
Repository documentation uses awiki's path-based identity and a short summary before any heading.

## Page shape

- Use English throughout the repository, including historical records, examples, diagnostics, and generated output.
- Use the readable page title as its filename, including spaces and title capitalization, such as `Core Operating Principles.md`; omit H1 and redundant title or ID metadata.
- Preserve filenames required by tools, including `README.md`, `AGENTS.md`, and `PULL_REQUEST_TEMPLATE.md`.
- Start with a paragraph that summarizes the subject, then use sentence-case H2 sections where needed.
- Use bullets for independent rules, numbered lists for ordered steps, tables for comparisons, and short paragraphs for connected reasoning.
- Keep each prose sentence on its own source line; use blank lines to separate rendered paragraphs.
- Keep each link beside the explanation that gives it context.

## Ownership

- Keep code contracts, executable prompts, fixtures and their verification beside the implementation that reads them.
- Keep review records for readers under `docs/design/reviews/`; verification treats that directory as prose, not as product or test input.
- Documentation-only verification covers non-hidden Markdown and YAML under `docs/` and `.agents/` plus `AGENTS.md` and `README.md`, only when no non-document tracked file at the changed head or on local `origin/main` contains the changed path; `.github` automation, non-scope Markdown inputs, data files under `docs/` that reference a path, consumer references, generator templates, hidden files and unclear diffs run full verification.
- Say why code is as it is in that contract, not in a comment, and link the sentence to the declaration it explains, as in `[refresh](store/prior.rs#refresh)` or `[token](mcp_http.rs#Entry::token)`; awiki checks that a Rust or TypeScript declaration of that name exists, and reads no line numbers, Svelte or Lean.
- Render generated reference material on demand rather than maintaining a second authored copy.

## Metadata and links

- Ordinary topic pages need no frontmatter; use metadata when a consumer needs it.
- `ac docs check` validates frontmatter when present; `--profile adr` adds required decision metadata.
- A Markdown file directly in `docs/design` is a design: it starts from `ac docs template design`, keeps its `profile: design` frontmatter and passes [design admission](<../crates/ac-cli/src/issues/Issue Contract.md>) under `--profile design`.
- Put new qualification records and other records that are not designs in a subfolder, using `docs/design/qualification/` for qualifications; existing files stay where they are.
- `docs/design/design-baseline.txt` names the notes that predate the design profile, one filename per line; remove a line when its note is removed or adopts the profile, and do not add lines.
- Use the [relation contract](<../crates/ac-cli/src/docs/Relation Contract.md>) for typed frontmatter and rich links; `ac docs graph` checks their shared semantics and `ac docs rules` renders the vocabulary.
- ADRs use YAML for decision state, date, and source links; the [Lean rules](../crates/ac-cli/src/docs/spec/Rules.lean) own the currently checked fields.
- Git records revisions, and paths identify repository pages; runtime object identities and product terminology belong to the [company vocabulary](<Company Vocabulary.yaml>).
- Use relative Markdown links to existing files, including links inside frontmatter.
- Keep evidence bytes in the workspace store's `evidence` folder; a document cites such a file by name and SHA-256 in plain text instead of linking to it.
- Files under `docs` are at most 100 KiB each and never archives; `ac docs check --profile files` enforces both by name and size from the same Lean rules.
- Enclose link destinations containing spaces in angle brackets, as in `[Principles](<Core Operating Principles.md>)`.
- Use `awiki rename -root . -recursive` when moving a page so inbound links follow it.

## Gardening

Follow the [gardening guide](Gardening.md) when retrieval is difficult or a document needs better naming, ownership, or connections.
For ordinary prose edits, run `cargo xtask format-docs` and `cargo xtask docs-verify` during iteration.
When changing executable examples, consumed metadata, formal rules or implementation, also run the affected boundary checks; the final integrated candidate still runs `cargo xtask verify`.
