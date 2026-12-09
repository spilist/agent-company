Issue admission checks a Markdown draft before creating or updating a GitHub issue, and preserves write intent and receipts outside the source repository.
[Development](../../../../docs/Development.md) owns the commands; the [admission decision](<../../../../docs/adr/Issue Admission and Structure.md>) owns the policy.

## Admission and proof

[Contract.lean](spec/Contract.lean) defines the admission rules and proves that an admitted design includes a proposal, at least two alternatives, comparison evidence, the existing practice, a smaller alternative, and a stated rule placement.
Rule placement is either a table with one row per decision, transition or selection, or the single no-rule line; every row names its rule and lives in Lean, TLA+ or Handwritten, and an admitted Handwritten row states why a model cannot hold it and which test remains.
Positive witnesses establish that complete work and design inputs, with and without rules, are admitted.
[Emit.lean](spec/Emit.lean) derives the Rust checks, repair messages, section names, table columns, the GitHub design template, and the design note template.
The Markdown adapter extracts a leading summary, acceptance, and the design's existing practice, comparison, smaller alternative, rule placement and recommendation from parsed Markdown.
Blank cells, repeated options, duplicate sections, and examples inside code fences cannot stand in for a comparison.
Review must judge the substance, truth, and relevance of the alternatives and evidence.

The proofs cover the declared facts, not the Markdown parser, generator, GitHub service, or SQLite implementation.
The admission rules and their messages are translated from the Lean definitions and compared with them by the domain's single rule comparison.
The facts are sampled at all false, all true and every combination of two of them from either, since their full product is too large.

## Design notes

`ac docs template design` prints the same structure with `profile: design` frontmatter for a note under `docs/design`, and `ac docs check --profile design` checks every Markdown file directly in that directory.
The contract proves that an admitted note outside the baseline is a marked design with full design admission, and that an admitted baseline entry names an existing unmarked note.
`design-baseline.txt` in the checked directory lists the notes that predate the profile, so they stay untouched while a new unmarked note, a removed entry and a marked entry are rejected.
The check cannot tell a newly added baseline line from an old one; review of that file's diff covers it.
The document adapter lists the directory and reads the baseline; subfolders are not checked.
A note's filename is its title.

## Writes and recovery

The draft's key identifies one requested write in one repository; different content requires a new key.
The journal commits the full request before invoking the installed GitHub CLI, and stores a receipt only for a matching result.
A committed receipt is replayed without another provider write.
An unresolved attempt remains unknown even if the process failed before sending; no automatic retry assumes that GitHub received nothing.
Inspect GitHub and reconcile the exact issue number; its title, labels, body, and write marker must match the recorded request.
If no matching effect can be established, retain the unresolved record and investigate before authorizing a new write key.

Updates require the fingerprint from a preceding inspection and submit the complete resulting title, body, and labels through the same admission check.
An unresolved ac update prevents another ac update to that issue.
The provider read and write are separate operations: this bootstrap does not provide atomic compare-and-swap against external GitHub writers.
The receipt records the provider response, not perpetual validity or consumer acceptance.
External edits and credentials are outside this adapter's enforcement; it does not establish repository-wide CLI-only admission.

Keep the issue journal with the conversation store when backing up ac state.
GitHub credentials remain owned by `gh`; ac stores no tokens.
