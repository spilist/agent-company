---
profile: design
---

The commander's statements are the source of intent, yet no single store holds them and reading them back is costly enough that agents work from summaries.
The input store starts on 2026-12-07 and mixes automated notices with a person's words: in the main Claude Code session 36 of 64 rows, 93.5% of the bytes, are task notifications.
The [conversation archive](<../../crates/ac-cli/src/conversations/Conversation Contract.md>) was last imported by hand on 2026-12-06, holds no Claude Code session, and its importer drops messages a person sent while a turn was running.
Each import stores a whole copy of a growing log: 23 of 24 files under `sources/`, 899 MB, are prefixes of the newest, and 100 MB is unique.
The commander needs every original statement kept once, verbatim, and readable alone; agents need that read to be cheaper than a summary.

## Existing practice

The legacy runtime reads both providers' logs incrementally in `bin/session_read.py` and classifies rows in `bin/session_turn_parse.py`.
It takes a Claude Code `attachment` row of type `queued_command` as a person's message when `origin.kind` is `human`, which is the row shape the importer here drops.
Its submit hook records a person's prompt at submission from the origin and meta flags, where the hook here stores only the text.
It pins a log by device, inode and a prefix hash and reports a rewritten log as unknown instead of mixing histories; the archive here already verifies that a continued source preserves its prefix.
It sends Codex input with a client message identity and confirms delivery by that identity.
Taken from it: the queued-message rule, capture of origin at submission, delivery matched by identity, and unknown for a source that no longer matches.

Not taken: it separates system text from a person's by a list of prefixes, and its own design note says a prefix cannot prove the origin of an unlisted injection.
The one message it types into a terminal with tmux is not recorded and is classified as the operator.
It does not handle rewound branches or subagent rows, and its event store and wake log have no bound.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Classify origin on archived events, match what ac sent by the delivery identity it already puts in the text, and store each source once | A message is a person's when the provider records a person and no delivery claimed for that session is named in it. The read is served from the archive, so the input store stops being a fourth copy. Needs the Claude Code adapter to read queued messages, a change to how snapshots are stored, and import without a person. | The pane delivery `delivery-dd74dc…` sits in the main transcript as typed human input, wrapped by the provider and with whitespace collapsed, and precedes the delivery table's submission time; its identity is in the text and the delivery table already holds identity and session. All six Codex pane deliveries resolve the same way. |
| Classify by a list of known prefixes, as the legacy runtime does | No dependence on a delivery record. Every new injector needs a list entry, and a missing entry silently becomes a person's statement. | The legacy side wake is missing from its list and is labelled as the operator. |
| Match what ac sent by exact text or digest in a separate send record | Works for any send path. Fails on the observed paths: the provider wraps pasted text and the connector collapses whitespace, and the provider's row can precede the sender's own timestamp. | The wrapped row is 1,039 characters against 973 for the same notice elsewhere. |

## Smaller alternative

Considered: add only a person-only filter to `ac conversations inputs`, computed by joining the input store to the transcript when read.
Dropped because the input store lacks every statement before its hook existed, joins only by text, is 94% notifications by bytes and keeps growing, and because it leaves the archive stale and the 899 MB of repeated snapshots.
Its join is kept once, to check the backfill against the rows the input store does hold.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Origin of an archived user event, extending the existing source-origin model: the provider records a person; the row names a delivery claimed for its session; the provider marks it automated, meta, a compaction summary, sidechain or headless; a row with none of these marks is unknown; result person, sent by ac, automated or unknown | Lean | | |
| A delivery identity counts for at most one row; a second row naming it, a row naming a delivery of another session, and a row naming an uncertain delivery are unknown, never a person's | Lean | | |
| A statement on a rewound branch is still a statement: origin does not depend on whether its branch was continued | Lean | | |
| What storing a snapshot does given how the incoming bytes relate to the stored container: equal refers to it, an extension extends it, a prefix refers to it, unrelated bytes open a new container marked as not continuing the earlier one; every recorded prefix stays readable | Lean | | |
| Two imports of the same growing log at once do not lose or duplicate an extension | TLA+ | | |
| Which rows the input store keeps once the archive serves reads: only what recovery needs, bounded by count per session | Lean | | |
| Reading origin fields from Claude Code and Codex rows, including queued messages, compaction summaries and slash commands | Handwritten | The row shapes are provider behavior outside the model. | One real row of each shape in a boundary test. |
| Whether a row names a delivery, by the notification words followed by an identity, and whether that delivery's recorded provider session equals the row's session, in `workspace/delivery/mention.rs` | Handwritten | The notification text and the stored delivery document are formats outside the model; the model receives only named, recorded and same-session facts. | A boundary test on the text ac actually sends, wrapped and with collapsed whitespace, and one on the delivery table with a foreign, an uncertain, an absent and an ownerless delivery. |
| Continuity check, streaming hash, append and sync of a container, and the migration of existing files | Handwritten | Filesystem effects are outside the model. | A process test that interrupts an append, one for a damaged container, one for a rewritten source, and the migration run on a copy of the real store. |

## Recommendation

Classify in the archive, match by delivery identity, and store each source once.
Every send that ac makes today goes through a delivery, which already records its identity, session and outcome and puts the identity in the text, so no second send record is added; a send path without a delivery is not allowed to exist, and a future one must create a delivery.
Build it in three steps that each leave a usable result.
First the Claude Code adapter reads queued messages and the origin rule classifies archive events, with `ac conversations statements` reading a person's messages from the archive.
Second the single stored copy: a container per source, snapshots as lengths into it, one reader that both the archive and the journal use, and a migration that keeps the original files until every snapshot digest and every digest the journal cites verifies through the new reader and through the previous executable.
Third, import of the session's own log on session start, incremental from the stored length, and a backfill from 2026-12-03; then the input store keeps only what recovery needs.
The second step comes before the third because each import today adds a full copy, and the continuity check reads only the bytes past the stored length plus a hash of the stored prefix kept from the previous import.
The assumption most likely to change this is that every send goes through a delivery: a session that types into another terminal by hand produces text recorded as a person's, and this design can only make the ac path the easy one.
What stays unknowable is stated as unknown: text injected by another program into a terminal or by `claude --resume SESSION PROMPT`, pasted blocks inside a person's prompt, and sessions on other machines or of the legacy runtime until they are imported.
The commander asked on 2026-12-04 that every original statement be recorded verbatim, and on 2026-12-08 that the sender record what it sends.
The [review](<reviews/Original Statements.md>) of the first version blocked on the undefined match and the wrong store and records each disposition.

## Acceptance

`ac conversations statements STORE SESSION` on the main Claude Code session returns the 31 person messages that its transcript held at review, both queued ones included, plus later ones, and no delivery or task notification.
The transcript held 32 rows the provider records as a person's; one of them is the pane delivery, which is why the count is 31 and not the 32 first written here.
A message that ac types into an enrolled pane is absent from that read and present as sent by ac.
After migration `sources/` holds 100,589,344 bytes plus sources imported since, the ten journal source digests verify, and the two files without a snapshot row are accounted for.
A copy of a source rewritten in the middle opens a new container and is reported as not continuing the earlier one.
The archive holds the Claude Code session up to the latest hook event without a manual import, a Codex session from 2026-12-03, and statements from before 2026-12-07.
