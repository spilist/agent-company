Issue admission checks a Markdown draft before it is written to GitHub.
[Development](../../../../docs/Development.md) owns the commands; the [admission decision](<../../../../docs/adr/Issue Admission and Structure.md>) owns the policy.

## Admission and proof

[Contract.lean](spec/Contract.lean) defines the admission rules and proves that an admitted design includes a proposal, at least two alternatives, comparison evidence, the existing practice, a smaller alternative, and a stated rule placement.
Rule placement is either a table with one row per decision, transition or selection, or the single no-rule line; every row names its rule and lives in Lean, TLA+ or Handwritten, and an admitted Handwritten row states why a model cannot hold it and which test remains.
Positive witnesses establish that complete work and design inputs, with and without rules, are admitted.
[Emit.lean](spec/Emit.lean) derives the Rust checks, repair messages, section names, table columns, the GitHub design template, and the design note template.
The Markdown adapter extracts a leading summary, acceptance, and the design's existing practice, comparison, smaller alternative, rule placement and recommendation from parsed Markdown.
Blank cells, repeated options, duplicate sections, and examples inside code fences cannot stand in for a comparison.
Review must judge the substance, truth, and relevance of the alternatives and evidence.

The proofs cover the declared facts, not the Markdown parser or generator.
The admission rules and their messages are translated from the Lean definitions and compared with them by the domain's single rule comparison.
The facts are Booleans and every combination of them is compared.

## Design notes

`ac docs template design` prints the same structure with `profile: design` frontmatter for a note under `docs/design`, and `ac docs check --profile design` checks every Markdown file directly in that directory.
The contract proves that an admitted note outside the baseline is a marked design with full design admission, and that an admitted baseline entry names an existing unmarked note.
`design-baseline.txt` in the checked directory lists the notes that predate the profile, so they stay untouched while a new unmarked note, a removed entry and a marked entry are rejected.
The check cannot tell a newly added baseline line from an old one; review of that file's diff covers it.
The document adapter lists the directory and reads the baseline; subfolders are not checked.
A note's filename is its title.
