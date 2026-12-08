Independent review of the [original statements design](<../Original Statements.md>) at its design boundary.

## Original statements

One fresh read-only reviewer examined commit `9ca5303` against the real stores and blocked.
A second reviewer was not used: the other fresh context at this boundary reviewed the [duty run design](<../Duty Run.md>) written in the same change.
Fresh-Eye Satisfaction: parent-delegated.

- A match between a captured message and what ac sent was undefined, and exact text, a digest or a time window cannot work: the provider wraps pasted text, the connector collapses whitespace, and the provider's row precedes the sender's timestamp. Act Before Ship: a match is a row naming the identity of a delivery claimed for its session, at most one row per delivery, with a repeated, foreign or uncertain identity unknown; the separate send record is dropped.
- Unrelated bytes had no outcome, and automatic import would turn today's rejection into a silent stall; each import reads the whole file. Act Before Ship: unrelated bytes open a new container marked as not continuing, the continuity check and its cost are named, and migration keeps originals until every cited digest verifies through the new reader and the previous executable.
- The person-only read was built on the input store, which lacks statements before its hook, joins only by text and is mostly notifications; with it a statement would exist in four places. Act Before Ship: origin is classified on archive events, the read is served from the archive, and the input store is reduced to what recovery needs.
- The placement table omitted rewound branches, compaction summaries, unmarked rows, slash commands and another process resuming a session, and duplicated the existing source-origin model. Act Before Ship: rows added, the existing model is extended, and a resumed session is listed as unknowable.
- What ends a session for retention was unstated. Bundle Anyway: the send record that needed it is gone.
- Acceptance lacked counts and lines for the backfill, a Codex session, the unreferenced files and a rewritten source. Act Before Ship: added with the observed numbers.
- Other machines and legacy-runtime sessions are unobserved. Valid but Defer: stated as outside the result until imported.

The revised design was not reviewed again; its implementation boundary takes two reviewers.
