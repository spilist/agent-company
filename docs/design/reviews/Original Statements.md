Independent review of the [statements read](<../../../crates/ac-cli/src/conversations/Conversation Contract.md#statements>) at its design boundary.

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

## Step one shipment

Two fresh read-only reviewers examined commit `68682df`, one the formal model and one the read on real data, and both passed with repairs.
Fresh-Eye Satisfaction: parent-delegated for both.

- That a row naming a delivery is never a person's was proved for a claim and not for a row, and the merge of claims was pinned only for doubt. Act Before Ship: a row claims nothing exactly when every mention is unrecorded, and a row with any other mention is never a person's.
- Positive directions and deviations existed only as definitions. Bundle Anyway: theorems state when a row is sent by ac or automated, that a marked row recording a person is unknown, that a marked row uses up no delivery, that no readable table is uncertain, that an unrecorded mention claims nothing, and the two-row case from an empty start.
- The theorem that origin ignores branch continuation was vacuous, and the real decision is the reader's. Act Before Ship: the theorem and its field are removed and a boundary row on an abandoned branch shows it is returned.
- The placement table omitted the handwritten notification match and same-session comparison, and acceptance named 32 person messages where one of the 32 human-origin rows is a pane delivery. Act Before Ship: the row is added and acceptance says 31.
- The Claude Code import filter drops marked rows before the model, and `citable` and the sender rule are two definitions of a person's message. Valid but Defer: recorded in the conversation contract; steps two and three of the design own them.
- A row naming two deliveries, a second import and a delivery without a provider session were untested. Act Before Ship: boundary tests added.
- Help and contract did not say that text another program types into a terminal is returned as a person's, which in Codex sessions before deliveries existed includes agent briefs. Act Before Ship: both say so.
- The working rule to read original statements did not name the command or that nothing imports automatically. Act Before Ship: the development guide names both.
- A read without a delivery table was silent. Act Before Ship: one line on stderr says so.
- A usage error prints the whole usage block. Over-Worry.
- Pasted blocks inside a person's row are not separable. Valid but Defer: stated as unknowable in the design.

The repairs after the review were not reviewed again.

## Step two shipment

Two fresh read-only reviewers examined commit `f6e4795`, one the formal model and one the migration on real data; the model reviewer blocked and the data reviewer deferred the live drop.
Fresh-Eye Satisfaction: parent-delegated for both.
The data reviewer migrated a copy of the live store, 958,097,119 bytes in 25 files to 116,823,500 bytes in 3 containers, and reproduced 25 of 25 digests with an independent script.
It killed the apply at five points and the drop at three, saw four kinds of damage all caught, saw the previous executable verify 10 of 10 cited sources before the drop and 0 of 10 after, and found the statements output identical before and after.

- An import into a restored older database took the database's next number, truncated an existing container and destroyed the only copy. Act Before Ship: a new container takes a number above every row and file and is created only if absent; a process test reproduces the restore.
- In the same state a log rewritten past the backed-up length overwrote the newer tail. Act Before Ship: the store action takes what the file holds past the recorded length, adopts agreeing bytes and stores differing ones apart, with theorems and a process test.
- The TLA+ model had no restore, no container opening or numbering, and a fixed agreement. Act Before Ship: a restore model with a rewritable log, numbering and a database put back, and the invariant that no recorded prefix is ever overwritten.
- `--check` and `--apply` exited 0 with failed snapshots. Act Before Ship: they exit with status 1.
- A damaged container could not be repaired by the tool while intact originals existed. Act Before Ship: `--apply` rebuilds it from the original that verifies, and the refusal says what works.
- No operator runbook. Act Before Ship: the conversation contract lists the steps and the help points to it.
- The broken model variants were run by hand. Bundle Anyway: each is a config the gate requires TLC to reject, for the container and duty models.
- `holds` was emitted as a literal and its length comparison repeated by hand. Bundle Anyway: it is emitted from the definition and the repeat is removed.
- Errors for a flipped byte and a missing container did not name the file. Bundle Anyway: they name it and the remedy.
- The contract omitted that an extension over a damaged container succeeds, that sources are keyed by path, and that conversation reads never touch containers. Bundle Anyway: stated.
- The design asks for verification through the previous executable before originals go; the command does not invoke it. Valid but Defer: it is an operator step in the runbook.
- The same transcript under another path is stored twice. Valid but Defer: owner step three, which imports by one canonical path.

The repairs after the review were read by the parent and not reviewed again.

## Re-review of the repair

A fresh read-only reviewer examined commit `90dc0f4` and passed it for shipment with repairs.
Fresh-Eye Satisfaction: parent-delegated.

- `--check` did not read a recorded snapshot that no snapshot row, citation or original names. Bundle Anyway: it reads every digest a container row records.
- Rebuild used only the original named by the container's current digest, so extending a damaged container removed the repair path. Bundle Anyway: it uses the longest verifying original of the container's snapshots, chosen in Lean.
- Rebuild rewrites a file that another database generation may have recorded under the same number. Bundle Anyway: the contract states the precondition; a refusal was the larger change.
- The claim that no byte is overwritten covered rebuild, and the contract did not warn that a container under other files may be another generation's only copy. Bundle Anyway: both sentences are corrected.
- Rebuild created its file with the default mode. Bundle Anyway: 0600, as imports do.
- One bad original blocks the adoption of its whole source. Valid but Defer.
- The models are narrower than the claims: `Restore.cfg` with `Max = 2` lets a comparison of only the first byte past the record pass and rejects it only at `Max = 3`, which did not finish in nine minutes and 560 million states; Lean derives `agrees` from file content where the implementation uses the database's digest when the incoming bytes are not shorter; migration, rebuild and container numbering are not modelled in TLA+. Valid but Defer: the [roadmap](../../Roadmap.md) lists it, and no weakened-tail variant was added because it does not fail at the shipped bound.
- The container number overflowed at the largest file name. Bundle Anyway: a checked addition with a named error.
- Extending a container damaged inside its recorded length succeeds. Valid but Defer: stated in the contract.
- The runbook did not name the executables by path, list the cited sources, re-check after the drop or cover orphans. Bundle Anyway: added, and the check report lists each citation.

The repairs after the re-review were read by the parent and not reviewed again.
