Documents tell the next reader what to do now.
Each fact has one owner; other pages link to it.

## Writing

- **Current state only.** Say how it is and why, in the present. Leave out dates, "previously" and "no longer", and the story of a change. Git and the workspace keep history.
- **English only**, including historical records, examples, diagnostics and generated output. Replace a quoted instruction with the decision it made, with its scope and exceptions.
- **Short paragraphs.** Start with a paragraph that summarizes the subject. Use bullets for independent rules, numbered lists for ordered steps, tables for comparisons, and short paragraphs for connected reasoning.

Review and qualification records under `docs/design/` and ADRs may name the revision and date they judged, and every source.

## Files

- Use the readable page title as its filename, including spaces and title capitalization, such as `Core Operating Principles.md`; omit H1 and redundant title or ID metadata.
- Keep filenames that tools require, such as `README.md` and `AGENTS.md`.
- Use sentence-case H2 sections.
- Keep each prose sentence on its own source line; use blank lines to separate rendered paragraphs.
- A file under `docs` is at most 100 KiB and never an archive.
- Keep evidence bytes in the workspace store's `evidence` folder, and cite the file name and SHA-256 in plain text.

## Ownership

- Keep code contracts, executable prompts, fixtures and their verification beside the implementation that reads them.
- Render generated reference on demand.
- Say why code is as it is in that contract, not in a comment, and link the sentence to the declaration it explains, as in `[refresh](store/prior.rs#refresh)` or `[token](mcp_http.rs#Entry::token)`; awiki checks that a Rust or TypeScript declaration of that name exists, and reads no line numbers, Svelte or Lean.
- Git records revisions, and paths identify repository pages; runtime object identities and product terminology belong to the [company vocabulary](<Company Vocabulary.yaml>).
- Keep `docs/design/reviews/` for records written for readers. Before adding a generator, test or other executable reader of these records, narrow the [documentation-only scope](<../tools/xtask/Verification Contract.md#documentation-only-scope>) to exclude its inputs, including files discovered by scanning directories.

## Metadata and links

- Link with relative Markdown links to existing files, beside the words that explain them. Put destinations with spaces in angle brackets.
- Move a page with `.tools/bin/awiki rename -root . -recursive`, so inbound links follow.
- Ordinary topic pages need no frontmatter; use metadata when a consumer needs it.
  An ADR carries its state, date and sources, as the [Lean rules](../crates/ac-docs/src/docs/spec/Rules.lean) require.
- Typed relations follow the [relation contract](<../crates/ac-docs/src/docs/Relation Contract.md>); `ac docs graph` checks them.
- A Markdown file directly in `docs/design` is a design. Start it from `ac docs template design` and keep its `profile: design` frontmatter, which [design admission](<../crates/ac-docs/src/issues/Issue Contract.md>) checks.
- Put new qualification records and other records that are not designs in a subfolder, using `docs/design/qualification/` for qualifications; existing files stay where they are.
- `docs/design/design-baseline.txt` lists older notes without the profile. Remove a line when its note is removed or adopts the profile, and do not add lines.

## Gardening

Follow the [gardening guide](Gardening.md) when retrieval is difficult or a document needs better naming, ownership, or connections.
After editing prose, run:

```sh
cargo xtask format-docs
cargo xtask docs-verify
```

If you also changed an executable example, consumed metadata, a rule or code, run its [affected checks](Development.md#verify-a-change).
