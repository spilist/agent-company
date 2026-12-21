A new decision record used to skip the Rust comparison that reads it.
Only files in the [dedicated review directory](../../Documentation.md#ownership) can now qualify for the shorter verification path.

## Detection gap

The [comparison](../../../crates/ac-cli/src/docs/model_tests.rs) enumerates the decision directory and adds each parsed record to its Rust–Lean corpus.
A search for a particular filename cannot identify this dependency.
The old merge fixture used a hidden name, so it exercised the hidden file rule even when the directory itself was eligible.
With a visible name the old local classifier returned a document set and the merge planner selected the documentation profile.

## Verification boundary

The [classifier](../../../tools/xtask/docscope.rs) now requires a direct child of the review directory before checking for literal references.
The [link catalogue](../../../crates/ac-cli/src/workspace/links.rs) enumerates immediate files in the documentation, decision and design directories and reads skill prompts separately.
Those inputs stay outside the fast path.
Recursive documentation and structural checks still run on review records.
Future directory readers need an ownership review because literal references alone cannot establish independence.

The local Git fixture rejects an ordinary new decision and accepts a pair of Markdown and YAML review records.
The [merge fixture](../../../tools/xtask/ci_tests.rs) requires the full profile for the same decision and the documentation profile for independent review prose.
These checks cover selection, while the hosted runner remains responsible for executing the selected jobs.
