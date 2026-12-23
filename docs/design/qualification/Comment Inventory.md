This page records how to read the remaining explanatory-comment scope and which owned area is next, so a passing new-comment gate does not hide the work that remains.
The [document contract](<../../../crates/ac-cli/src/docs/Document Contract.md>) owns the comment check and its machine-annotation exceptions, and the [structure decision](<../../adr/Issue Admission and Structure.md>) owns the zero-comment rule.

## Reading the remaining scope

Run `ac docs check --profile files --lengths docs` from the repository root.
The `comments:` line reports the remaining `rust`, `rust-doc` and `web` comment lines and the number of files still holding them, with the command that lists each remaining `path<TAB>kind<TAB>count` row.
Run `ac docs check --profile files --lengths --comments docs` for those rows; do not copy hand-written totals here because the check owns the current count.
The [document contract](<../../../crates/ac-cli/src/docs/Document Contract.md>) owns how the check selects its base locally and in CI; unchanged files are not refused for their old comments, and any change to a file may remove or move comment lines but may not add or reword one.

## Next owned area

The next owned area to reduce is `crates/ac-cli/src/workspace/command_test/delivery_history.rs`, a test-only owner with 33 remaining comment lines in the previous inventory; re-run the listing command and recheck ownership and live branch overlap before editing, then remove its comments through the same contract-and-code-reference transfer.
The reduction commit that removes an area names where each removed comment's knowledge moved, updates this page with the next area, and leaves the total lower than the parent commit.
