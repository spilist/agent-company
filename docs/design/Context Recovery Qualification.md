The local Codex recovery hook now preserves submitted inputs and restores bounded, provenance-labeled context after compaction or resume.
The [review record](<reviews/Context Recovery.md>) retains the initial blocks, exact reviewed subjects and bounded follow-up verdicts.

## Actual provider observations

On a separate local Codex thread `01a24ec0-fa13-7280-ac9f-d913333da277`, a submitted marker was followed by manual compaction and a new turn.
The compact-matched `SessionStart` hook completed on the new turn and included that marker in its output.
After stopping the test app-server, resuming the same thread in another app-server and starting a turn, the resume-matched hook also completed with the marker.
The test used temporary per-invocation trust for the candidate hook; it did not modify the user's persisted hook trust.

A separate paginated test thread `01a24ec1-30d6-7520-af39-d5022ac410fe` submitted an old marker, reverted its turn, submitted a replacement and compacted.
The recorded recovery-hook output included the replacement and excluded the old marker.
This is a provider-level prompt-edit observation, not proof that every legacy rollback or ancestor layout is reconstructed.

On a separate Git fixture with intentionally stale source fingerprints, Codex thread `01a24ec6-592f-7e20-b25b-1a23ebe4ea0b` recorded the marker once.
The compact and resume hooks completed, each with the marker and an explicit prior-build label in their output.
A separate stale-input observation recorded the message once and exposed the warning in the hook event; terminal display of that warning was not established.

## State and operational limits

Two simultaneous same-source builds completed and selected one generation; the hook checks the executable digest and source fingerprints in the selected generation.
A fixture without `target/debug/ac` still ran the retained executable; changed source and replaced or missing executables exercised the respective warning boundaries.
The implementation tests also cover changed registered heads, provenance, unmatched historical inputs, bounded tail reads, Unicode/NUL chunk reconstruction and missing stale-protocol support.

A read-only observation of the active `conversation-main-b` inbox found four accepted tasks, eleven received delivery attempts and no pending delivery at that moment.
The workspace service and its two configured Codex delivery services were active; the main connector's last recorded observation was idle.
An idle observation is not evidence of sustained useful work, provider recovery, or completion of the next operational milestone.

The local source excerpts do not establish selected lineage or unfinished responsibility.
The input log has unknown selection, and the workspace and journal remain the owners of current assignments, receipts and task status.
The new project-hook definitions need user trust, and a missing or incompatible verified executable explicitly leaves capture or recovery uncertain.
The separate observations do not establish model comprehension, arbitrary mid-effect failure recovery, provider-wide compatibility, human acceptance or a productivity improvement.
