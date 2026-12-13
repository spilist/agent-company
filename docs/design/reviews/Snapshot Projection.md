A release target refresh must read the complete [workspace snapshot](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) before emitting a request.
A successful state response alone cannot establish that the formatted document fits the CLI input budget.

## Reproduction and cause

With a temporary home and a synthetic target, the original CLI returned the prior version for a small document and reported `Workspace snapshot exceeds 16 MiB` after adding 18 million spaces.
The [projection reader](../../../crates/ac-cli/src/workspace/vault/mod.rs) buffered stdin up to an independent ceiling before deserialization.
Unrelated history and formatting counted against it even though only repository records are needed.
The HTTP state reader has a separate wire budget, and the secret import and verification paths intentionally keep their smaller input limit.
No change to those readers or to target selection is needed.

## Consumer checks

The [release fixture](../../../crates/ac-cli/src/workspace/command_test/releases.rs) previously retried only a small compact document.
Repeating the request with a large ignored field and pretty formatting produced identical bytes.
Removing the closing brace or appending a second document failed without emitting a request.

A separate synthetic pipe check filled the formatted input budget with whitespace before the final brace.
The exact boundary preserved the target version.
Moving the brace one byte later or appending a space or a non-whitespace byte produced the size diagnostic and empty stdout.
The reader still retains repository records in memory and does not guarantee that every possible formatting of a state response fits.
