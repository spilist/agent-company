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
| The sender records every send, capture records the provider's origin, and each source is stored once | A message is a person's when the provider records a person and no send record of ac matches it; text typed through tmux or SSH is excluded because ac wrote down what it typed. Needs every send path of ac to go through one recorder, and a change to how snapshots are stored. | All 64 rows of the main session join to transcript rows whose origin fields separate 28 person messages from 36 notices; at least 7 Codex rows with user provenance are deliveries that only the delivery table identifies. |
| Classify by a list of known prefixes, as the legacy runtime does | No sender change. Every new injector needs a list entry, and a missing entry silently becomes a person's statement. | The legacy side wake is missing from its list and is labelled as the operator. |
| Join captured text to the transcript afterward, with no change at capture or at send | Smallest change to capture. Origin stays unknown until the next hook event, and typed sends remain indistinguishable. | The provider records typed text with human origin whoever typed it. |

## Smaller alternative

Considered: add only a person-only filter to `ac conversations inputs`, computed by joining to the transcript when read.
Dropped because it leaves text that ac typed through a terminal counted as the commander's, leaves the archive stale, and leaves the 899 MB of repeated snapshots.
Its join is kept as the backfill for rows captured before this change.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Origin of a captured input from three facts: the provider records a person, a send record of ac matches, the provider marks the row automated, meta, sidechain or headless; result person, sent by ac, automated or unknown | Lean | | |
| What storing a snapshot does given how the incoming bytes relate to the stored container: equal, extends it, is a prefix of it, or unrelated; every recorded prefix stays readable | Lean | | |
| A send is recorded before it is typed, and a crash between the two leaves a record marked uncertain, never an unrecorded send | TLA+ | | |
| Two imports of the same growing log at once do not lose or duplicate an extension | TLA+ | | |
| How long a send record is kept: until an import has matched it or its session has ended, bounded by count | Lean | | |
| Reading origin fields from Claude Code and Codex rows, including queued messages | Handwritten | The row shapes are provider behavior outside the model. | One real row of each shape in a boundary test. |
| Streaming hash, append and sync of a container, and the migration of existing files | Handwritten | Filesystem effects are outside the model. | A process test that interrupts an append, one for a damaged container, and the migration run on a copy of the real store. |

## Recommendation

Record at the sender and at capture, and store each source once.
Build it in three steps that each leave a usable result: origin with the send record and a person-only read; the single stored copy with migration of the existing store; then import on session start and a backfill from 2026-12-03.
The second step comes before the third because each import today adds a full copy.
The assumption most likely to change this is that every send goes through ac: a session that types into another terminal by hand produces text recorded as a person's, and this design can only make the ac path the easy one.
What stays unknowable is stated as unknown: text injected by another program into a terminal, pasted blocks inside a person's prompt, and anything before the hook existed except through the raw logs.
The commander asked on 2026-12-04 that every original statement be recorded verbatim, and on 2026-12-08 that the sender record what it sends.

## Acceptance

`ac conversations inputs SESSION --origin person` on the main Claude Code session returns its person messages and no task notification.
A message that ac types into an enrolled pane is absent from that read and present as sent by ac.
After migration `sources/` holds about 100 MB and the ten journal source digests still verify.
The archive holds the Claude Code session up to the latest hook event without a manual import.
