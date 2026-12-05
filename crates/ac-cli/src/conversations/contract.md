Conversation import preserves explicit Codex log snapshots, receives their messages into SQLite, and provides contextual JSON and Markdown views.
[Development](../../../../docs/development.md) owns the commands; [state ownership](../../../../docs/adr/0001-state-ownership.md) distinguishes original conversations from authored knowledge.

## Contract and proof boundary

[Contract.lean](spec/Contract.lean) proves acceptance of new records, idempotent replay, rejection of rewrites, and preservation of existing values.
It also proves that accepted source continuations preserve the consumed prefix and cannot shrink it, while a complete append is accepted.
Selection proofs exclude records beyond a retained boundary, preserve the selected originals, and reject a stale head change while allowing exact replay.
The decision tables and boundary-check IL generate the Rust predicates used by [storage](store.rs) and [lineage resolution](lineage.rs).

Proofs apply to the declared string, byte-list, and ordinal models.
The emitter, Rust comparisons, source adapter, lineage traversal, filesystem, and SQLite transaction machinery remain outside the proof.
Real-boundary tests cover exact content, question context, concurrent import and head selection, nested edits, malformed lineage, replay, source rewrites, incomplete records, damaged archives, schema migration, and transaction rollback.

## Sources and reception

The [adapter](codex.rs) reads a stable snapshot and retains every user-role message, visible assistant message, and supported question-tool call.
Provenance distinguishes operator input, harness context, and unknown attribution; missing attribution does not discard text or grant authority.
Original content blocks and provider payloads are retained without trimming, translation, or merging messages that happen to have the same text.
Other provider records remain in the archived source; external attachments are references, not copied attachment bytes.

Only newline-terminated JSON records advance coverage; an unfinished tail remains visible in the receipt even when its JSON already parses.
Changed consumed prefixes require investigation; malformed complete records fail the import.
Source selection is explicit and preserves each full snapshot, including history excluded from the selected conversation.

Snapshot files are published before the transaction; events, occurrences, source heads, and receipts commit together under the [schema](schema.sql).
A failed transaction may leave an unreferenced snapshot, but cannot publish a partial receipt or advance source coverage.
A lost reply does not undo a commit; retrying the same source identities recovers the result without rewriting messages.

## Codex prompt edits

Paginated Codex history preserves earlier rollouts and writes a replacement rollout when editing a previous prompt.
The thread identity stays stable; the replacement filename carries a different physical rollout identity.
Its `session_meta.history_base.thread_id` names an ancestor rollout, and `end_ordinal_exclusive` and `end_byte_offset` bound the retained prefix.
The ancestor's excluded request and replies remain historical evidence; new messages retain their own provider IDs.
This records a conversation branch boundary, not a claim that arbitrary individual messages supersede one another.

`select-codex` imports a specified head and all supplied ancestors, resolves their retained ranges, and commits the [selection](selection.sql) with those imports.
It checks continuous ordinals, matching byte boundaries, unambiguous ancestor identities, and cycles.
The expected head comes from the previous receipt or view; use `none` for an initial selection.
An exact replay leaves the selection unchanged, while a competing change from an old head is rejected.
Selecting a source is explicit: callers should obtain the active path from Codex's thread state, rather than choose a file by timestamp or import order.
Selection is a snapshot of that source, not a claim that it remains Codex's live head indefinitely.

## Views and limits

The [reader](reader.rs) presents selected events in lineage order and reads the head and its membership from one SQLite transaction.
The history view retains all imported events in timestamp order, using ingestion order for ties, and marks each event's membership in the selected snapshot.
Before any head has been selected, the default view is explicitly marked `archive` and membership is unknown.
Importing additional archives does not silently change a selected head.
Existing message references remain `(session, event ID)`; use the history reader to inspect a message excluded from the selected view.
Context views report their range and total size; Markdown fences preserve literal content as a reading aid, while JSON retains the original content blocks.
CLI and future MCP adapters share the domain operations rather than implementing their own storage rules.
Selection currently supports uncompressed paginated sources for edits within one thread, with recognizable original rollout filenames.
Foreign-thread ancestry, legacy rollback interpretation, compressed logs, live capture, source discovery, processing assignments, and MCP remain outside this adapter.
