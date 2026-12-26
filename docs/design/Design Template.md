---
profile: design
---

Decision rules belong in Lean and concurrency in TLA+, yet agents kept writing rules by hand in Rust with tests, because nothing at the start of work asks where each rule should live.
The generated [design template](<../../crates/ac-docs/src/issues/Issue Contract.md>) covers GitHub issues only, has no place for that question, and is not used by design notes in this directory.
Authors of designs and their reviewers need one structure that asks the question first and one check that rejects a design without an answer.

## Existing practice

The legacy runtime's growth gate required, for larger changes, a line of the form "Smaller or better alternative tried: X — dropped because Y"; the Smaller alternative section takes that question.
The generated issue design template already derives a template and its admission from one Lean contract; this design extends that contract instead of adding a mechanism.
No existing tool was found that asks where a rule lives; the document rules, the issue contract and the critique skill were read.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Extend the issue design contract and apply the same admission to marked notes | One Lean definition yields the issue template, the note template, the checks and the repair messages; the docs command gains one profile that calls the issue admission. | `Contract.lean` already models design facts and `Emit.lean` already renders the template from them. |
| A second design profile in the document rules | Keeps notes inside the document contract, but its shapes describe decoded YAML only, so body sections and tables would need a second model and a second template. | `Shape` in the document `Contract.lean` has no operation on the Markdown body. |
| Review instructions alone | No code, but the question is asked at review, after the handwritten rule and its tests exist. | The principle already stands in the core operating principles and did not prevent the handwritten rules. |

## Smaller alternative

Considered: adding the two sections to the issue template and the critique skill without any note check.
Dropped because design notes, where most designs are written, would still start from a blank file and nothing would reject a note that omits the table.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A design states its rule placement as a table or as the no-rule line, not both and not neither | Lean | | |
| A rule row names the rule and lives in Lean, TLA+ or Handwritten; a Handwritten row gives its reason and remaining test | Lean | | |
| A design names a smaller alternative and the existing practice | Lean | | |
| A note directly in the design directory is a marked, admitted design or a baseline entry; otherwise it is rejected | Lean | | |
| A baseline entry names an existing unmarked note; a stale entry is rejected | Lean | | |
| Extraction of sections, table cells, the no-rule line, the `profile` marker, the directory listing and the baseline lines into facts | Handwritten | The proofs start from declared facts; Markdown and YAML parsing and the file system are outside the model. | The Markdown boundary test in `issues/tests.rs` and the note command test in `docs/command_test.rs`. |

## Recommendation

Extend the issue contract and require `profile: design` frontmatter on every note directly in `docs/design`, checked by `ac docs check --profile design`.
The notes that existed before this change are named in `docs/design/design-baseline.txt` and stay untouched; an entry that no longer exists or is now marked is rejected, so the list shrinks as notes are removed or adopt the structure.
New qualification records and other records that are not designs go in a subfolder such as `docs/design/qualification/`, so a note directly in the directory is a design.
The gate cannot tell a new baseline line from an old one; an added line is visible in review as a change to that file.
Reconsider the baseline when it is empty: the marker then becomes redundant.

## Acceptance

`ac docs template design` prints a note that fails `ac docs check --profile design` until its sections are filled, and this note passes that check in `make verify`.
A new unmarked note directly in `docs/design` fails that check, as does a baseline entry whose note is gone.
A design issue draft without rule placement or a smaller alternative is rejected by `ac issues check` with a repair message.
