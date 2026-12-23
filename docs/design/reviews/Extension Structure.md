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
- Six inventory items were missing, and the engine allow-list's dependency on Overlord taking over delivery was not stated. Bundle Anyway: added.
- `AC_EXTENSIONS` would not be visible to a hook that the CLI starts. Bundle Anyway: the enable list is a file every `ac` process reads.
- A notifier that wakes ac, and confinement of external `locate` and `decode`. Valid but Defer: until polling is measured to cost and until an external adapter exists.

## Step 1

One reviewer examined commit `bff979e` of the first migration step and accepted it after two fixes; the operations officer decided the dispositions.
The reviewer rebuilt the base and the head and ran 18 import and select steps, adversarial transcripts included; every dump and output was identical, and naming an adapter module from core failed to compile.

- The context hook took Codex marks through event decoding, so a row without an identity or a timestamp lost its harness exclusion, and a hook fixture had been edited to hide it. Act Before Ship: marks are read from the raw row and the fixture is restored to the base.
- A row that no adapter owns fell to the Codex role-only rule and was accepted as a person's source, on the base as well. Act Before Ship, in its own commit: the Codex adapter owns only its own payload kinds with an identity, and an unowned row has no marks and is never a source.
- The decoded marks, the adapter's source label, the list of names and a 51-line golden test were more than the step needed. Act Before Ship: removed, and two existing import tests assert the digest of the stored rows.
- `locate` could not take a provider home from core without core naming an agent. Valid but Defer: step 2, where the adapter reads its own home from its own environment.
- A stored row carries no adapter. Valid but Defer: step 2 adds a nullable `agent` column on `snapshots` without a schema version, before step 3 stores external rows.
- Removing the old command names waits for the commander. Bundle Anyway: the removal is a branch stacked on this one, and this one keeps the names as aliases.
- Hook generations built before the move list deleted files. Bundle Anyway: the development guide says they report stale until rebuilt.

## Step 2

Two independent reviewers examined commit `8512041` of the second migration step and both accepted it after named fixes; the operations officer decided the dispositions.
They ran the hook 228 times with each binary, a real 25 MB Claude Code transcript and a real Codex rollout included, and only the error line for an unknown agent name differed; old and new binaries read and wrote one store in both directions, and ownership held in every recorded and unrecorded case tried.

- An event's adapter was the greatest name recorded on any snapshot holding it, so a crafted file imported under another name took a person's row out of `statements` and refused it as a source through its legitimate snapshot. Act Before Ship: a row is read with the adapter of the cited snapshot, `statements` reads it through each snapshot that holds it, and the reviewer's case is a test.
- Six security rules had no test that failed when the rule was removed: a recorded agent is never overwritten, both journal paths consult the recorded agent, a source needs the user role, a session identity mismatch is refused, and an unknown recorded name decodes nothing. Act Before Ship: one test each.
- The Codex adapter's `locate` was not shown to ignore a path that core supplies or to read its home only from its own variables. Act Before Ship: tested; the fallback to the home folder stays, because that is where the CLI keeps its state when its own variable is unset.
- Nothing ties a row that records a human origin to a real person beyond the imported file's own claims, so a crafted file imported under an adapter's name can source a grant or a main commission through local administration. Valid but Defer: this limit predates the step, which does not widen it, and [attested speech](<../Workspace Authority.md>) closes it.
- The step kept four rules of the hook's earlier readers that differ from the archive, which left two meanings of what was said. Act Before Ship: the legacy runtime's own hook showed a queued human prompt as a user turn and had no rule for API error rows, analysis messages or sidechain rows, so the hook now shows a row exactly when an import would archive it, and the development guide states the four changes.
- `hook` was a trait method with one shared implementation. Act Before Ship: it is a function of the adapter crate.
- The Codex session kind was reported to wait up to five seconds on a busy database where the base had no wait. Withdrawn: the database library's default five-second wait was already in force on the base, so the step keeps exactly that wait.
- The word check skipped every path containing `test` and allowed a persisted phrase in any file whose name ended alike. Act Before Ship: only named test files are skipped, a phrase is allowed only in its own file, and a test asserts both.
- An adapter test repeated what a test through the real store pins. Act Before Ship: removed.
- The note's call table described the design, not the contract as built, and `checkout` and `session_kind` cannot be asked of an external adapter. Act Before Ship: the table is updated, and the first commit of step 3 folds both into optional answers of `locate` and `turns`.
