Documents tell the next reader what to do now.
Each fact has one owner; other pages link to it.

## Writing

- **Current state only.** Say how it is and why, in the present. Leave out dates, "previously" and "no longer", quotations, commit, pull request and message IDs, machine names, one-off measurements and the story of a repair. Git and the workspace keep history.
- **English only**, including examples, diagnostics and generated output. Replace a quoted instruction with the decision it made, with its scope and exceptions.
- **Short.** One idea per paragraph, at most 80 words. Start with a summary, then lists for rules, numbers for steps, tables for choices and code blocks for commands.
- **Useful.** Keep what a reader needs to act. When you add, replace what it supersedes instead of appending.

A decision may link one public source.
Review and qualification records under `docs/design/` and ADRs may name the revision and date they judged.

## Files

- Name a page by its title, with spaces and capitals, such as `Core Operating Principles.md`. Omit the H1 and repeated title metadata.
- Keep filenames that tools require, such as `README.md` and `AGENTS.md`.
- Use sentence-case H2 sections, and put each prose sentence on its own source line.
- A file under `docs` is at most 100 KiB and never an archive.
- Keep evidence bytes in the workspace store's `evidence` folder, and cite the file name and SHA-256 in plain text.

## Ownership

- Keep contracts, prompts and fixtures beside the code that reads them, and render generated reference on demand.
- Say why code is as it is in its contract, not in a comment. Link the sentence to the declaration, as in `[refresh](store/prior.rs#refresh)`; awiki checks Rust and TypeScript names.
- Terms belong to the [company vocabulary](<Company Vocabulary.yaml>).
- Keep `docs/design/reviews/` for records written for readers. Before adding a generator, test or other executable reader of these records, narrow the [documentation-only scope](<../tools/xtask/Verification Contract.md#documentation-only-scope>) to exclude its inputs, including files discovered by scanning directories.

## Metadata and links

- Link with relative Markdown links to existing files, beside the words that explain them. Put destinations with spaces in angle brackets.
- Move a page with `awiki rename -root . -recursive`, so inbound links follow.
- Ordinary pages need no frontmatter. An ADR carries its state, date and sources, as the [Lean rules](../crates/ac-cli/src/docs/spec/Rules.lean) require.
- Typed relations follow the [relation contract](<../crates/ac-cli/src/docs/Relation Contract.md>); `ac docs graph` checks them.
- A Markdown file directly in `docs/design` is a design. Start it from `ac docs template design` and keep its `profile: design` frontmatter, which [design admission](<../crates/ac-cli/src/issues/Issue Contract.md>) checks.
- Put new records that are not designs in a subfolder, such as `docs/design/qualification/`; existing files stay where they are.
- `docs/design/design-baseline.txt` lists older notes without the profile. Remove a line when its note is removed or adopts the profile, and do not add lines.

## Gardening

Follow the [gardening guide](Gardening.md) when a reader cannot find something.
After editing prose, run:

```sh
cargo xtask format-docs
cargo xtask docs-verify
```

If you also changed an executable example, consumed metadata, a rule or code, run its [affected checks](Development.md#verify-a-change).
