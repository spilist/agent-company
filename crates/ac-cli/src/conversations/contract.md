Conversation import preserves explicit Codex log snapshots, receives their messages into SQLite, and provides contextual JSON and Markdown views.
[Development](../../../../docs/development.md) owns the commands; [state ownership](../../../../docs/adr/0001-state-ownership.md) distinguishes original conversations from authored knowledge.

## Contract and proof boundary

[Contract.lean](spec/Contract.lean) proves acceptance of new records, idempotent replay, rejection of rewrites, and preservation of existing values.
It also proves that accepted source continuations preserve the consumed prefix and cannot shrink it, while a complete append is accepted.
Its decision table and source-check IL generate the Rust predicates used by [storage](store.rs).

Proofs apply to the declared string and byte-list model.
The emitter, Rust comparisons, source adapter, filesystem, and SQLite transaction machinery remain outside the proof.
Real-boundary tests cover exact content, question context, concurrent import, replay, source rewrites, incomplete records, damaged archives, and transaction rollback.

## Sources and reception

The [adapter](codex.rs) reads a stable snapshot and retains every user-role message, visible assistant message, and supported question-tool call.
Provenance distinguishes operator input, harness context, and unknown attribution; missing attribution does not discard text or grant authority.
Original content blocks and provider payloads are retained without trimming, translation, or merging messages that happen to have the same text.
Other provider records remain in the archived source; external attachments are references, not copied attachment bytes.

Only newline-terminated JSON records advance coverage; an unfinished tail remains visible in the receipt even when its JSON already parses.
Changed consumed prefixes require investigation; malformed complete records fail the import.
Source selection is explicit and reads the full snapshot without a historical cutoff or a guessed session binding.

Snapshot files are published before the transaction; events, occurrences, source heads, and receipts commit together under the [schema](schema.sql).
A failed transaction may leave an unreferenced snapshot, but cannot publish a partial receipt or advance source coverage.
A lost reply does not undo a commit; retrying the same source identities recovers the result without rewriting messages.

## Views and limits

The reader orders events by recorded timestamp and source ingestion order for ties, without inferring reply authority or causality.
Context views report their range and total size; Markdown fences preserve literal content as a reading aid, while JSON retains the original content blocks.
CLI and future MCP adapters share the domain operations rather than implementing their own storage rules.
This bootstrap does not yet provide live capture, remote source discovery, processing assignments, or an MCP server.
