Independent review of the [extension structure](<../Extension Structure.md>) design before any implementation.

## Extension structure

Two fresh reviewers examined commit `1683717`; both accepted it with changes.
Fresh-Eye Satisfaction: both reviews were run by independent agents spawned by main, given the note and not main's conclusions, one on facts and one on architecture.
The operations officer decided the dispositions below and the author revised the note to them; the author saw the dispositions and not the reviewers' full reports.

- The note had no stated principles, so each choice argued for itself. Act Before Ship: seven principles open the note and the boundary table is placed by the sixth.
- An external adapter could report a row as a person's, which would let an installed script speak as the commander. Act Before Ship: only an adapter compiled into ac yields a person's row, an unknown row kind never does, and the consequence for a CLI in which the commander speaks is stated.
- An adapter's own session id was trusted. Act Before Ship: core supplies session and adapter id from registration, and a mismatch is unavailable.
- `read` gave the adapter the file, offsets and coverage, which the archive's snapshot, digest and changed-while-reading rules own. Act Before Ship: it became `decode`, a pure decoder of one record, and the listed source ranges were read to confirm that every stored field is produced as today.
- The hook event lacked the session kind and the checkout that the handoff uses, and nothing said who verifies the adapter. Act Before Ship: both fields are in the event, and the built-in and external verification paths are stated.
- `run` let the adapter decide its own confinement and carried aliases, cost, a tool list and a schema with no consumer. Act Before Ship: core starts it inside the duty run's unit, model and effort are inputs, the rest is dropped until the duty run's step two, and the process group, one call at a time and scratch size are limited.
- `locate` and `decode` by an external adapter are not confined. Bundle Anyway: the note says what that leaves open.
- The shared manifest was claimed for every agent, but overlord refuses a built-in id for an external package, `kind` is single-valued and its id rule is narrower than ac's. Act Before Ship: the claim covers external agents only, ac reads overlord's installed folder and keeps only its own enable list, and the Lean manifest rule is replaced by strict parsing.
- A word check with a shrinking baseline was the only enforcement. Act Before Ship: a separate crate makes naming an adapter a build error, and the word check is a second guard that lands when it passes clean, with three permanent entries for persisted names.
- Nobody owned starting or resuming an agent in a pane, and six everyday cases were not placed. Bundle Anyway: one row and three case rows are in the boundary table.
- What is deliberately not an extension point was one sentence. Bundle Anyway: five lines, each with its reason.
- `locate` was designed around `muse export`, which writes one replaced document. Bundle Anyway: the session file is named instead and its format is marked unknown; `muse sessions` giving no pid, pane or working directory is stated.
- Six inventory items were missing, and the engine allow-list's dependency on the adoption's step 3 was not stated. Bundle Anyway: added.
- `AC_EXTENSIONS` would not be visible to a hook that the CLI starts. Bundle Anyway: the enable list is a file every `ac` process reads.
- A notifier that wakes ac, and confinement of external `locate` and `decode`. Valid but Defer: until polling is measured to cost and until an external adapter exists.
