Conversation import preserves explicit Codex log and Claude Code transcript snapshots, receives their messages into SQLite, and provides contextual JSON and Markdown views.
[Development](../../../../docs/Development.md) owns the commands; [state ownership](<../../../../docs/adr/State Ownership.md>) distinguishes original conversations from authored knowledge.

## Contract and proof boundary

[Contract.lean](spec/Contract.lean) proves acceptance of new records, idempotent replay, rejection of rewrites, and preservation of existing values.
[Containers.lean](spec/Containers.lean) proves the store action for source bytes and that every recorded snapshot stays readable with its digest; [stored sources](#stored-sources) states it.
Selection proofs exclude records beyond a retained boundary, preserve the selected originals, and reject a stale head change while allowing exact replay.
The decision tables and boundary-check IL generate the Rust predicates used by [storage](store.rs) and [lineage resolution](lineage.rs).

Proofs apply to the declared string, byte-list, and ordinal models.
The emitter, Rust comparisons, source adapter, lineage traversal, filesystem, and SQLite transaction machinery remain outside the proof.
Real-boundary tests cover exact content, question context, concurrent import and head selection, nested edits, malformed lineage, replay, source rewrites, incomplete records, damaged containers, an import and a migration killed before their commit, schema migration, and transaction rollback.

## Agent adapters

Every agent CLI is read through one contract, the `Agent` trait of the [adapter crate](../../../ac-agents/src/lib.rs), and the archive reaches an adapter only through that crate's registry, keyed by the engine name given to `import AGENT` and `select AGENT`.
The crate exposes the trait, the registry and the record types and keeps each adapter module private, so this crate does not compile when it names one.
A [word check](../testing/agent_words.rs) in `cargo xtask verify` is the second guard: it fails when a registry name appears, in any letter case, in a file of this crate, `web/src` or `deploy` that is neither Markdown nor a Rust test file, which is a file or folder named `tests` or `testing` or with a `test_` prefix or a `_test` or `_tests` suffix.
It permanently allows three persisted names, each only as that phrase in its own file: the input log's file name `codex-inputs.sqlite3` and that log's column default `DEFAULT 'codex'` in the hook, and the engine recorded in the frozen `schema3.json` fixture; it fails when one of them no longer occurs.
A test file may name an agent as data, namely the `AGENT` argument, a fixture row or path and text the hook prints, and no test decides what to assert by comparing an agent's name.
Help text takes the agents' names from the registry, and the earlier command names are read as `import-AGENT` and `select-AGENT`.
[snapshot.rs](snapshot.rs) keeps the bytes, digest, offsets, coverage and the changed-while-reading check.
`decode` receives one complete source record and answers the session when the record names it, the event with the provider's content and record preserved, and the record's ordinal and rollback mark.
`lineage` answers one fact per file, its rollout identity and history base, and an adapter whose sources record no lineage answers that selection is unsupported.
`owns` says whether a stored row is the adapter's own, and `marks` reads the origin fields of a provider row, stored or just read, without decoding an event from it.
`unarchived_receipt_rows` lists the rows of a raw source log that the adapter does not decode as messages but that may account for a prompt receipt, and `command_surface` gives the typed form of a structured command; both answer nothing by default, see [Statements](#statements).
Every import records its adapter's registry name in the nullable `agent` column of `snapshots`, and an import of bytes that were recorded without one fills it in.
The first import by a binary that knows the column adds it to an existing store, and the schema version stays, because a binary refuses every version it does not know.
An older binary therefore reads and writes such a store as before: it ignores the column, and the snapshots it records have no adapter.
A stored row is read with the adapter recorded on the snapshot that is cited for it, and the registry functions `marks`, `citable` and `record` ask that adapter alone; `statements` cites no snapshot, so it reads a row through each snapshot that holds it and takes the first reading by an adapter that owns the row, and an import under another name cannot change what an earlier snapshot says.
The recorded name comes from the import command's argument, is never overwritten once recorded, and grants nothing by itself: the adapter's own `owns` still decides from the row's shape, so a row it does not own has no marks and is never a person's source, whatever its snapshot records, and a name that is no adapter reads nothing.
The one effect is that a Claude Code record its adapter owns is read back exactly by `record`, so [intent admission](../journal/intent.rs) can verify it as a journal source, which the choice by row shape refuses.
Without a recorded adapter they decide by row shape, exactly as the readers did before they moved.
`marks` then asks the adapters in order which one owns the row: the Claude Code adapter owns a row with a `uuid` and a `sessionId`, and the Codex adapter owns a message or tool-call payload with an `id`; `citable` holds the journal's source rule; `record` then decodes an exact source record with the Codex adapter alone.
A row that no adapter owns has no marks, so its sender is unknown, and it is never a person's source; a native workspace comment is not an adapter's row and keeps its own role check in the journal.
Only adapters compiled into ac exist, so every record of a person comes from one, and [SourceOrigin.lean](<../journal/spec/SourceOrigin.lean>) still decides what the marks mean.
The crate's `hook` function, one implementation for every compiled-in adapter, turns what a CLI's hook passed into one event: its moment (prompt, start, resume, clear or compact), the session, the CLI's turn identity when it has one, the prompt of a prompt moment, and the transcript path when the CLI supplies it; a session start from any other source is reported as such and changes nothing, and anything else the CLI reports is no event.
Two more moments, a tool boundary and a stop, carry whether a subagent raised them and serve the [hook channel](<../workspace/delivery/Delivery Contract.md#the-hook-channel>); an adapter's optional `limit` is the characters of context its CLI accepts inside a running turn, absent when it has no such channel, and its `render` writes the hook output for its CLI from a message and a context, so core holds no output envelope.
`locate` answers what the adapter knows of a session, each part optional: the path of its append-only file, the checkout it ran in, and whether its agent records interactive use, headless use or neither; the adapter reads its own home from its own variables in the environment it is handed as plain data, so the caller supplies no agent's home.
A missing answer means unknown and records nothing, and the pushed event carries neither kind nor checkout: the [context hook](#context-hook-recovery) never asks the kind of the session that pushed it, the earlier rows it asks about were stored without one, and the checkout of the pushing session is the working directory that the entry script gives the hook process.
`turns` answers the shown messages of the selected branch among the records it is given, oldest first, each with user, unknown or assistant origin, through the same classifier as `decode` but without the identity and time that only an archived event needs, so the hook shows a row exactly when an import would archive it; with them it answers the session's kind when the records show one.
A noninteractive run and external adapters are later steps of the [extension structure](<../../../../docs/design/Extension Structure.md>).

## Sources and reception

The [Codex adapter](../../../ac-agents/src/codex.rs) decodes each record of a stable snapshot, and the archive retains every user-role message, visible assistant message, and supported question-tool call.
Provenance distinguishes operator input, harness context, and unknown attribution; missing attribution does not discard text or grant authority.
Original content blocks and provider payloads are retained without trimming, translation, or merging messages that happen to have the same text.
Other provider records remain in the archived source; external attachments are references, not copied attachment bytes.

The [Claude Code adapter](../../../ac-agents/src/claude.rs) reads a transcript through the same snapshot, digest, prefix and replay rules, with the row `uuid` as event identity and `sessionId` as the single session identity.
It receives main-thread rows the CLI marks as submitted prompts, assistant rows that contain visible text without their thinking blocks, and `AskUserQuestion` calls; each event retains its complete original row.
A prompt whose row records a human origin has user origin; a prompt submitted through the SDK or print mode is unknown.
It also receives a prompt a person sent while a turn ran, which the CLI writes as an `attachment` row of type `queued_command` in `prompt` mode; queued task notifications are not received.
The attachment's own `uuid` and timestamp identify the event, so rows imported before this rule keep their identities and encodings.
Tool-result rows, sidechain rows, synthetic API-error rows and every user row without a prompt mark are not received and remain only in the archived source.
Some CLI versions write command, interrupt, teammate and compaction rows with no marker at all, so the adapter requires the mark instead of excluding known CLI-written kinds.
Journal admission cites a Claude Code event as a person's source only when its origin is user; Codex events keep the role-only rule until their origin migration.
That origin is the provider's record, not proof of a person: `claude --resume SESSION PROMPT` run by another process under a terminal was [observed](<../../../../docs/design/Workspace Delivery Qualification.md#claude-code-wake>) to record a human-origin queued prompt.
The exact-record attestation path reads only Codex snapshots and rejects a Claude Code source.
`import claude` does not select among rewound branches, so views of a Claude session are marked `archive` with unknown membership.

Only newline-terminated JSON records advance coverage; an unfinished tail remains visible in the receipt even when its JSON already parses.
Malformed complete records fail the import; a source whose earlier bytes changed is stored apart, as [stored sources](#stored-sources) describes.
Source selection is explicit and preserves each full snapshot, including history excluded from the selected conversation.

Source bytes, events, occurrences, source heads, and receipts commit together under the [schema](schema.sql) and the [container tables](containers.sql).
On Linux a stored file is opened nonblocking and special files are rejected; on other platforms the caller must supply a regular file.
The backward-compatible [occurrence index](occurrence_lookup.sql) resolves a particular event and snapshot without scanning all snapshots containing that event; it is built by import without changing the schema version.
The [long-session scaling target](<../../../../docs/design/Conversation Scaling.md>) covers the remaining whole-source read, decoding and replay of each import.
A failed transaction may leave bytes past a container's recorded length, but cannot publish a partial receipt or advance source coverage.
A lost reply does not undo a commit; retrying the same source identities recovers the result without rewriting messages.

## Stored sources

Each source log is stored once, as a container file `sources/N.container` that imports only append to.
A snapshot is a row naming a container and a length, and its identity stays the SHA-256 of those first bytes, so every digest recorded before containers existed still names the same bytes.
`open_snapshot` in [sources.rs](sources.rs) is the one reader: it streams exactly that length through a fixed buffer and fails unless the bytes have the digest.
The migration report and the [journal](<../journal/Journal Contract.md>)'s source verification read snapshots only through it; besides it, only the store action and the migration touch files under `sources`.
A snapshot that is not yet in a container is read by the same reader from its original `sources/DIGEST.jsonl` file, so a store is readable before, during and after migration.

The store action is decided by `storeAction` in [Containers.lean](spec/Containers.lean) from six facts, and the generated function is the only place that decides it.
A digest that is already recorded stores nothing.
Bytes equal to what the database recorded for the container of their source refer to it, longer bytes that agree with it are appended, and shorter bytes that agree with it refer to it by length.
Bytes that do not agree with it are never refused and never appended: they open a new container that records the earlier one in `apart_from`, the receipt says `apart`, and the command says so on stderr.
A source without an earlier container opens its first one.
The container of a source is the one that holds the snapshot its last import recorded.
The sixth fact is what the container file holds past the recorded length, as `pastOf` classifies it.
Bytes there that agree with the incoming ones are adopted and only the rest is appended; bytes that differ are left alone and the incoming bytes are stored apart; a file shorter than its record is damaged and the import fails naming it.
A new container takes a number above every container row and every container file and is created only if no file has that name, so no existing file is ever truncated or reused.

The proofs are about byte lists, files that may be longer than what a database recorded, and an arbitrary digest function.
`container_keeps_its_bytes` states that no action changes a byte that any container file holds, whatever length the database names for it.
`every_recorded_prefix_stays_readable` therefore holds for any readable record, of this database or of another one beside the same files, after any sequence of store actions with any targets and recorded lengths; `every_record_stays_recorded` keeps the rows.
`stored_snapshot_reads_back` states that a new snapshot reads back exactly the incoming bytes and never a mixture, `unrelated_source_opens_a_marked_container` that unrelated bytes leave the earlier file as it was and are marked, and `differing_tail_is_stored_apart` the same for a source that continues the record beside a file holding other bytes past it.
`agreeing_tail_joins` and `adopted_tail_reads_the_source` cover adopted bytes, and `continued_source_preserves_prefix`, `extended_container_is_the_source` and `complete_append_is_accepted` cover extension.
`action_depends_on_order`, `past_depends_on_order` and `holds_depends_on_order` justify generating each table from one pair of lengths per order.
[Containers.tla](spec/Containers.tla) checks two importers of one growing log with a vanishing importer and power loss at every step, using the generated tables.
Its invariants are `RecordedSnapshotReadable`, `NoLostExtension`, `NoDuplicatedExtension` and `CommittedIsDurable`.
[Restore.tla](spec/Restore.tla) checks a log that grows or is rewritten, container numbering, an import that commits or vanishes, and a database put back to any earlier state while the files stay.
Its invariants are `NoRecordedPrefixOverwritten`, over every snapshot any database state ever recorded, and `RestoredDatabaseReadable`.
Each broken variant is a config that the gate requires TLC to reject with the invariant it names.
`Containers-Unlocked` loses an extension without the write lock, `Containers-AppendAtEnd` duplicates bytes after a crash, and `Containers-CommitBeforeSync` commits what power loss destroys.
`Restore-ReusedNumber` numbers a container from the database alone and replaces a file, and `Restore-OverwrittenTail` writes at the recorded length without looking past it.
The implementation takes the lock as SQLite's immediate transaction, writes each byte at its own offset, syncs the file and then commits the rows; the models take that commit as atomic and durable.

An import decides whether a source continues its container without reading the container.
It keeps the container's length and the SHA-256 of that length from the previous import, hashes the same length of the incoming source, and compares the two digests.
The cost is one pass over the source in memory and a write of only the bytes past the recorded length; the container is read only when the incoming bytes are shorter than it, and then only for their length.
Equal digests prove, as far as SHA-256 does, that the source still starts with the bytes that were stored.
They do not prove that the container file still holds those bytes: damage inside the recorded length is found when a snapshot is read, and by `ac conversations migrate-sources STORE --check`, which reads every snapshot back.
An import does refuse to use a container file that is shorter than its record.
An extension of a container damaged inside its recorded length succeeds and records a snapshot that will never verify.
Conversation reads, `show` and `history`, are served from the database and never touch a container, so container damage surfaces only through `--check` or a source verification. `statements` first catches up from every source log the local prompt hook recorded for the session, using the same import path and receipts; that optional import may write containers, then the read is served from the database.
A failed read names the container file and the remedy.
No cheaper check is used, because a file's size, inode and modification time cannot show that earlier bytes are unchanged.
The adapter still reads and decodes the whole source and replays every event on each import; only storage is proportional to the new bytes.
A rewrite that changes a received event under the same identity is still rejected as an event conflict, and that import records nothing.

With this the archive's disk use is bounded by one copy of each provider log, plus one more copy for each time a log was rewritten, plus rows.
Sources are keyed by path, so the same log imported from another path is stored again in full.
Bytes past a recorded length, left by a killed import, are adopted by the next import of that source when they agree with it.
An import that fails removes the container files it created; one that is killed leaves its file without a row, which is never reused and is listed by `--check` under other files, so each kill while a container is opened can leave one copy until a person removes it.
A `.container` file listed there may instead be the only copy of what another generation of the database recorded, so remove one only when no backup or later copy of the database can exist that names it.
A database restored from an earlier backup beside newer containers still reads its snapshots, because a container only grows.
Imports into it are safe: a new source takes a number above the files it does not know, a source that still continues a newer file adopts its bytes, and one that does not is stored apart, so the snapshots of the newer database stay readable if it is put back.

`ac conversations migrate-sources STORE` moves a store written before containers.
Without an option or with `--check` it writes nothing and reports the original files, the containers, each snapshot and each digest cited anywhere in `STORE/journal.sqlite3` as read through the reader, original files that no snapshot row names, files it does not know, and the bytes that removing the originals would free.
`--check` and `--apply` exit with status 1 when a snapshot or citation fails to verify or a migration step fails.
`--apply` stores each source's original files in import order with the same store action, one source per transaction, after checking each file against the digest in its name.
`--check` also reads every digest a container row records, in `stored`, so a file that no snapshot row names is verified too.
`--apply` then rewrites the first bytes of any container that no longer verifies from the longest original file of that container's snapshots that still verifies, as `rebuildFrom` chooses; `rebuild_uses_a_verifying_original` and `rebuild_uses_the_longest_verifying_original` state the choice.
Bytes past that original stay as they are, and when the container still does not verify the report says so and that `sources` must be restored from a copy.
This is the one place recorded bytes are written again, and the claim that no byte is overwritten with different bytes is about the store action on containers this database recorded.
Rebuild takes the file under a container's number to be the one this database recorded: it writes bytes that have a digest this database recorded for that number and does not check what another database generation recorded there, which the numbering makes the same file unless files were removed or replaced by hand.
The container it compares a file with is the one holding that source's nearest already stored snapshot.
An original file that no snapshot row names is kept too: it refers to the first container that already holds it, as `holds` decides, or opens its own.
Originals stay in place, a file that fails its check is reported and left alone, and running `--apply` again continues an interrupted run.
An import into a store that still has originals first stores the earlier snapshots of that one source the same way.
`--drop-originals` removes the original files, and only when every snapshot, every cited digest and every original file has just been read back from a container.
It is the only step the tool cannot undo.
An executable from before containers reads a migrated store as before while the originals exist, because it ignores the two new tables and the container files, and the schema version is unchanged.
After the originals are removed it still reads conversations, but it can no longer verify a journal source or continue an import of a source that grew, and an import of an unchanged source writes a whole original file again.

To migrate a store that units serve, in this order, where PREVIOUS is the executable the units run, `STORE/runtime/current/ac`, and NEW is the build of this checkout before it is installed, `target/release/ac` or `target/debug/ac`; an `ac` on `PATH` may be older than both and lack `source-digest`:

1. Stop the running `agent-company-*` user units; they run PREVIOUS and write the store.
2. Copy both databases and `sources` to another place once.
3. Run `NEW conversations migrate-sources STORE --check` and then `--apply`, and read both reports; status 1 means something failed.
4. For each entry of `citations` in the report, run `PREVIOUS workspace source-digest STORE SESSION EVENT SNAPSHOT` with its three values; the migration does not call PREVIOUS itself.
5. Install the new build with `./install.sh`.
6. Run `ac conversations migrate-sources STORE --drop-originals` with the installed build.
7. Run `--check` again; it must exit 0 with every count verified from containers.
8. Read `other_files`: leave a `.container` listed there in place unless the copy from step 2 and every other copy of the database are known not to name it.

Before step 6, going back is reinstalling the previous build: it ignores containers.
After it, PREVIOUS reads conversations but verifies no cited source, and going back needs the copy from step 2.
Containers are in no automatic backup: the upgrade backup covers the databases only, and the provider's own log is the only other copy for as long as the provider keeps it.

## Codex prompt edits

Paginated Codex history preserves earlier rollouts and writes a replacement rollout when editing a previous prompt.
The thread identity stays stable; the replacement filename carries a different physical rollout identity.
Its `session_meta.history_base.thread_id` names an ancestor rollout, and `end_ordinal_exclusive` and `end_byte_offset` bound the retained prefix.
The ancestor's excluded request and replies remain historical evidence; new messages retain their own provider IDs.
This records a conversation branch boundary, not a claim that arbitrary individual messages supersede one another.

`select codex` imports a specified head and all supplied ancestors, resolves their retained ranges, and commits the [selection](selection.sql) with those imports.
It checks continuous ordinals, matching byte boundaries, unambiguous ancestor identities, and cycles.
The expected head comes from the previous receipt or view; use `none` for an initial selection.
An exact replay leaves the selection unchanged, while a competing change from an old head is rejected.
Selecting a source is explicit: callers should obtain the active path from Codex's thread state, rather than choose a file by timestamp or import order.
Selection is a snapshot of that source, not a claim that it remains Codex's live head indefinitely.

## Statements

`ac conversations statements STORE SESSION` prints the messages of a session that a person sent, in archive order, each with its time, event identity and full original text.
Before reading, [read_verified](statements/fresh.rs#read_verified) imports each distinct provider and source log recorded by the local prompt hook for SESSION, even after a same-length or shorter rewrite.
It reads the archive, observes the hook again and verifies the source stamp, snapshot agent, consumed length and current head.
Earlier archived statements remain readable when catch-up fails.

`--status` prints a JSON object with `session`, `statements` and `freshness`.
Plain output and the `--json` statement array keep their existing shapes.
Freshness includes `read_through`, `captured_later`, `captures`, `sources`, `deliveries_read` and `unread`.
When hook observations are available, [captures](statements/fresh/reconcile.rs#Captures) counts uniquely matched receipts by sender (`person`, `sent_by_ac`, `automated`) and lists `unmatched_ids` for local inspection with `ac conversations input SESSION ID`.
These counts describe correspondence with the archive even when a partial source or another coverage gap prevents a current reading.
Diagnostics contain no prompt text.

Some receipts never become archived messages: the Claude adapter keeps neither background-task notifications, meta rows nor a prompt pulled back from the queue.
The provider adapter owns these record shapes: `unarchived_receipt_rows` lists the rows of a source log that it does not decode as messages, skipping sidechains, with their marks, and `command_surface` gives the typed form of a structured command.
The Claude adapter times a queued attachment by the `remove` operation that absorbed it into a running turn.
It lists a queued prompt as withdrawn only when the very next queue operation after its enqueue is a `popAll` of exactly that content, and no later undecoded row delivers that text.
Adapters of other providers list nothing.
[evidence](statements/fresh/evidence.rs) attributes each delivered row with the same generated origin rule as archived rows.
Only an `Automated` result counts. Rows with no positive mark, or with conflicting marks, are not evidence.
[account](statements/fresh/reconcile.rs#account) pairs each receipt still unmatched after alignment with these records of its own source.
Pairs are formed one to one in source order, by complete text, within 60 seconds of the receipt, and never with a row the archive already holds.
A record stamped in a second before the source's first receipt cannot account for one, since capture may have started after it.
It must also be stamped strictly after every earlier matched event, compared at the provider's full precision, and no later than the next matched event or its receipt.
A tie or an uncertain order stays unmatched.
`captures.unarchived` lists each pair as `{id, evidence}`, where evidence is `automated:<mark>` (an origin kind, `meta` or `system`) or `withdrawn`.
A withdrawn receipt is also named on stderr, because the agent never received it.
Every other receipt stays in `unmatched_ids`, as do receipts of other providers.

Hook invocation and provider timestamping can occur in either order.
For each provider and source path, [alignment](statements/fresh/reconcile.rs#align) compares receipt order with archive order in both directions.
Both scans must identify the same event with complete text and a known sender.
A structured command, read through the adapter's `command_surface`, must reproduce the command name and arguments, including corrections.
Each event can account for only one receipt across sources.
Both sides must have dates and their matched time spans must overlap, since an entirely earlier or later sequence could be a separate use of the same words.
Only unique matches within 25 seconds contribute to those spans for the same provider and path.
A receipt later than the last such archived event remains unmatched until the archive catches up, even if earlier pairs overlap.
An isolated match therefore requires a common second.
An automated or withdrawn record cannot resolve a disputed match outside those spans.

`captured_later` is zero only for a stable readable hook with at least one receipt, all sources present and verified, no recorded gaps, the delivery table read and every receipt accounted for.
Otherwise it is null, `unread` gives the reason and stderr carries a coverage warning.
The origin rule extends [SourceOrigin.lean](<../journal/spec/SourceOrigin.lean>) and its generated functions make every decision; [statements.rs](statements.rs) only asks the registry for each row's marks and calls them, while [fresh.rs](statements/fresh.rs) only catches up sources and reports freshness without deciding origin.
A message is a person's when its provider row records a person, carries no provider mark and names no delivery.
The provider marks are automated origin, meta, compaction summary, sidechain and headless; a marked row is automated, or unknown when it also records a person.
A row with no person record and no mark is unknown.
A row names a delivery when its text holds the notification words followed by an identity; the match ignores how whitespace was wrapped or collapsed.
A named delivery recorded for the same provider session makes the row sent by ac, for the first unmarked row naming it only; the record is written before the text is typed, so the row itself shows that the provider took it.
A second row naming that delivery, a delivery of another session, and any named delivery when no delivery table can be read make the row unknown, never a person's.
An identity that the delivery table does not hold does not change the row.
Origin does not depend on whether a rewound branch was continued: the read takes every archived version and the model receives nothing about continuation.
The proofs state that a person's statement needs the recorded person and nothing else, that a row naming any delivery the table holds or a row without a person record is never a person's, when a row is sent by ac or automated, that a delivery already counted is never sent or a person's again, and that a marked row uses up no delivery.
That the read covers rewound branches is the reader's behavior, not a proof; a boundary row on an abandoned branch tests it.
The delivery table is read through one [workspace function](../workspace/delivery/mention.rs), from `STORE` or from `--deliveries WORKSPACE_STORE`.
`--sender person|sent-by-ac|automated|unknown` selects another class, and `--json` prints an array of `time`, `event` and `text`.
The field reads, the notification match, the SQL and the composition order remain outside the proof; a boundary test holds one real row of each shape.
Codex events are attributed from the provenance kept at import, and rows the adapters do not receive, such as compaction summaries and command rows without a person's origin, are not read.
A skill invoked by a slash command in Claude Code is received as a person's statement, with its text as the CLI wrote it (`<command-name>`, `<command-args>`), when the row carries its own human origin; versions that write no origin on that row leave it unread, as they do every built-in command row seen.
The read covers the archive after the prompt-hook-recorded sources are caught up; coverage that cannot be verified is reported unknown, not as no speech.
When no delivery table was read the command says so in one line on stderr.
The provider's record of a person is not proof of one: text that another program types into a terminal is recorded as a person's and returned as a person's.
In Codex sessions from before deliveries existed this includes agent briefs; five such rows were seen in one Codex log, repeated across sibling sessions.
The Claude Code import filter drops meta, compaction summary, sidechain, unmarked command and notification rows before the model sees them, so those marks do not fire on archived Claude Code events and `--sender automated` shows no task notification; steps two and three of the [design](<../../../../docs/design/Original Statements.md>) own changing that.
Until the shared reader of step two, `citable` in the adapter crate and this sender rule are two definitions of a person's message.

## Views and limits

The [reader](reader.rs) presents selected events in lineage order and reads the head and its membership from one SQLite transaction.
The history view orders all imported events by [RFC 3339 instant](reader.rs#instant), including fractional seconds and UTC offsets, using ingestion order for ties.
Undated events precede dated events and cannot verify a receipt.
Each event retains its membership in the selected snapshot.
Before any head has been selected, the default view is explicitly marked `archive` and membership is unknown.
Importing additional archives does not silently change a selected head.
Existing message references remain `(session, event ID)`; use the history reader to inspect a message excluded from the selected view.
Context views report their range and total size; Markdown fences preserve literal content as a reading aid, while JSON retains the original content blocks.
CLI and future MCP adapters share the domain operations rather than implementing their own storage rules.
Selection currently supports uncompressed paginated sources for edits within one thread, with recognizable original rollout filenames.
Foreign-thread ancestry, legacy rollback interpretation, compressed logs, Claude Code branch selection and subagent transcripts, live capture, source discovery, processing assignments, and MCP remain outside these adapters.

## Finding corrections across sessions

The [context hook](#context-hook-recovery) captures prompt submissions independently of the availability of the session responsible for the work.
On a prompt log that predates goal labels, `recent` reads the original rows without changing the log.
It returns null for repeat counts and recent gaps because that version did not record them.
From anywhere in the checkout, run `ac conversations recent [BEFORE_ID]` to see the latest local submissions in that checkout, including side sessions with no assigned goal.
Capture and lookup share the nearest enclosing directory with a `.git` file or directory, keeping linked worktrees separate even when one sits inside another.
Outside Git the direct hook and reader keep the working directory as the scope.
The [worktree test record](<../../../../docs/design/reviews/Prompt Checkout.md>) describes the regression and the limits for older captures.
To connect several checkouts to the same goal, launch each client with the same `AC_CONTEXT_GOAL` value and run `ac conversations goal GOAL [BEFORE_ID]` from any checkout sharing that local state.
This label is an exact match supplied by the caller and confers no authority.
At startup or clear, a labeled session receives the count and lookup command for that label in place of the default checkout predecessor's excerpts.
Use a distinct label for unrelated goals.
A rebuilt hook upgrades the input log on first use and leaves older rows unlabeled.

The [local reader](context_hook/recent.rs) returns ten excerpts in reverse capture order, the provider, session, turn, source path when available, and the next older page's exclusive `next_before` cursor.
Use `ac conversations input SESSION ID` for the original text and `ac conversations inputs SESSION` for the order of all receipts.
New submissions with the same nonempty turn, provider, session, checkout, goal, source and exact text increment the first copy's visible repeat count through a reference recorded in the same SQLite insert.
This keeps a late replay from displacing a correction in these views.
A deliberate identical submission can look like a replay, so the raw log retains every receipt.
Without a turn ID each submission remains visible separately.
Read the originals and check selected lineage before interpreting intent.

A missing prompt on a recognized submission with a session ID leaves the latest failure time per provider, session, checkout and goal in the local database.
Each page reports up to ten recent such gaps in scope.
Missing hook calls, unavailable storage, disconnected clients and history before activation remain unknown.
The index reads only the local prompt log, which can include automated input.
It neither retrieves assistant replies nor attests to authorship, approval, delivery, reading or execution.
The [process tests](command_test/recent.rs) exercise the hook and reader with separate sessions, scoped and unscoped inputs, a late replay, an incomplete submission and a new correction during pagination.

## Context hook recovery

The optional `context-hook AGENT` records submitted prompt text from any CLI with a compiled-in [adapter](#agent-adapters) in one separate local SQLite input log, including multiple submissions with the same turn ID.
The hook keeps the input log, the bounded read of a source, the comparison of at most 12 inputs, the choice of a predecessor and the printed text, and it reaches an agent only through the crate's `hook` and the adapter's `locate` and `turns`.
Each new row also records its provider, the checkout the hook ran in, the provider transcript path when the event supplies one, and the capture time.
The log keeps its original `codex-inputs.sqlite3` name and columns so hook generations built before this change keep writing to it; their rows are Codex inputs with an unknown checkout, source and time.
At a new session, such rows take their checkout from the working directory in Codex's thread state when it can be read; otherwise they stay unknown.
This log is a recovery aid; it does not import or select a conversation snapshot and is not a complete conversation archive.
After compaction or resume, the hook reads at most the last 8 MiB of the session's provider source and labels user or unknown provenance.
It reports the source path and its length when read; event-level identity and digests remain with the archive imports.
The hook locates the source before and after the read and refuses it when the path or the file changed in between.
The Codex adapter resolves the active rollout from the thread state and excludes harness and mixed-provenance text, the harness context blocks and analysis-channel messages.
The Claude Code adapter takes the event's transcript and follows parent links back from the last main-thread record, so rewound branches, sidechains, meta rows, compaction summaries, API error rows and every row without a submitted-prompt mark are excluded, and a prompt queued while a turn ran is included; the mark is a prompt source other than `system` or, on a row without one, the row's own human origin, which a slash-invoked skill carries; ancestry that leaves the inspected tail is not followed.
Only a Claude row whose recorded origin is human is labeled as native user provenance; a prompt submitted through the SDK or print mode is labeled unknown.
When an unlabeled session starts or is cleared, the hook instead reports one other session captured in the same checkout, from either provider, using the same bounded source read, and lists up to three more by identity, kind when examined, input count and age.
It examines at most the 12 most recently captured sessions from the newest, stopping at the first whose provider records interactive use: a Codex thread whose source is the terminal client, or a Claude transcript whose inspected tail holds a human-origin row or a terminal entry point.
Codex exec and subagent threads, and Claude transcripts with only other prompts, are headless; any other or unreadable source is unknown.
Without an interactive session it offers the latest unknown one, then the latest of any kind, and the emitted text states which rule applied.
The provider's record is an observation of how a session was started, not proof that a person wrote its inputs or that it is the session the person means.
That report includes the previous source's last assistant message as an unverified claim and presents everything as earlier work rather than instructions for the new session.
The fullest report stays below Claude Code's 10,000-character hook context limit.
When no predecessor is found, sessions still without a checkout are counted as unknown, not treated as absent.
Only a regular file is read as a source, and lines that are not JSON are skipped.
A hook failure in either CLI is reported without blocking the prompt; Claude Code would discard a prompt whose hook exits with status 2.
Captured inputs that cannot be matched to user-provenance source excerpts are counted, not injected as instructions; prompt edits can exclude earlier inputs without changing the session ID.
The output identifies the source and bounded coverage, or reports that the source could not be read; older messages, retained ancestors and selected membership require separate inspection.
`ac conversations inputs SESSION [AFTER_ID]` reads the separate input log as bounded excerpt pages with stable row IDs and unknown selection, without inferring authority or completion.
`ac conversations input SESSION ID [OFFSET]` retrieves original text in bounded character-offset chunks, preserving even long entries without hiding a page cursor.
The hook does not determine whether an input was answered or whether a task is complete.
The stale-build fallback checks its explicit hook protocol version before using an older executable; changes incompatible with its capture or recovery safety require a new accepted protocol version.
The [independent review record](<../../../../docs/design/reviews/Context Recovery.md>) preserves the original blocked subject and bounded follow-up.
The [qualification record](<../../../../docs/design/Context Recovery Qualification.md>) distinguishes actual compact, resume, prompt-edit and cross-provider new-session observations from remaining sustained-operation work.

### Hook builds

[build](launcher.rs#build) serializes builds with a lock and selects each new one atomically under `.tools/context-generations`.
It keeps the three newest builds, replaces older ones with links to the selected build so that a path a session cites keeps running, and keeps at most thirty links.
It cleans the crate's output first when `target/debug` exceeds 6 GiB.

The launcher verifies the selected executable before running it.
It hashes the executable or the sources again only when their file stamps change.
A linked worktree without its own build may use the primary checkout's verified one; a broken local selection needs a rebuild.
