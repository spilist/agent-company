---
profile: design
---

Decision rules belong in Lean and concurrency in TLA+, yet agents kept writing rules by hand in Rust with tests, because nothing at the start of work asks where each rule should live.
The generated [design template](<../../crates/ac-cli/src/issues/Issue Contract.md>) covers GitHub issues only, has no place for that question, and is not used by design notes in this directory.
Authors of designs and their reviewers need one structure that asks the question first and one check that rejects a design without an answer.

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
| A design names a smaller alternative | Lean | | |
| An unmarked note is admitted; a marked note needs design admission | Lean | | |
| Extraction of sections, table cells, the no-rule line and the `profile` marker into facts | Handwritten | The proofs start from declared facts; Markdown and YAML parsing are library behavior outside the model. | The Markdown boundary test in `issues/tests.rs` and the note command test in `docs/command_test.rs`. |

## Recommendation

Extend the issue contract and select notes by `profile: design` frontmatter, checked by `ac docs check --profile design`.
Opt-in selection leaves the existing notes untouched and admits qualification records, reviews and research that are not designs.
The cost is that a new design written without the marker is not rejected by the gate; the critique skill and the pull request template ask for the table to close that gap.
Reconsider if unmarked designs keep appearing; an explicit list of exempt notes would then make the marker mandatory.

## Acceptance

`ac docs template design` prints a note that fails `ac docs check --profile design` until its sections are filled, and this note passes that check in `make verify`.
A design issue draft without rule placement or a smaller alternative is rejected by `ac issues check` with a repair message.
