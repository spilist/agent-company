The local recovery hook now preserves inputs submitted to Codex and Claude Code, restores bounded, provenance-labeled context after compaction or resume, and hands the latest session in a checkout to a new session of either CLI.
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

## Cross-provider handoff

On 2026-12-08 the first Claude Code session in this checkout started after a long Codex session with no hook support.
It recovered the pending work only by manually reading the Codex rollout and the input log, which is the cost this change removes.

The following observations used an isolated fixture checkout containing the candidate hook, Claude Code 2.1.337 and Codex CLI 0.174.0, each started in print or exec mode.
Codex ran with saved project trust for the fixture and per-invocation hook trust; it did not use persisted trust of the changed hook definition.

- Claude session `8bc52a65-e9ee-47a6-989b-21c9ece09291` submitted a marker; the log recorded its provider, checkout, transcript path and time.
- A new Claude session then reported that predecessor and its last assistant message, but not the marker input: print-mode prompts carry a local row source, which the first candidate excluded together with local command rows. After the repair, new session `177a23f4-fdc4-4bb0-a48c-171d65b73936` reported the marker from the predecessor's source.
- Resuming the first Claude session produced the resume recovery text. Compacting it produced a compact-matched hook result, and the following turn named the marker from before the compaction boundary.
- New Codex session `01a252c9-2d90-7442-a008-405829042113` reported the earlier Claude session, its marker and paused step, and its own marker prompt was captured as a Codex row for the fixture checkout.
- New Claude session `42383a42-b97f-44ad-9d38-8a8fa4a6ad90` then reported that Codex session as the latest predecessor, with the marker from its input and the content of its last assistant message.

In each case the receiving model described the excerpts as unverified records of earlier work and did not act on them.
These are single observations with small transcripts and model-reported context.
They do not establish an interactive terminal handoff, a rewound Claude conversation in an actual session, Claude transcripts beyond the 8 MiB tail, persisted Codex trust of the changed definition, or that a person found the restored context sufficient.
The fixture also showed the selection limit directly: every headless run became the latest predecessor for the next one.

After the review repairs, a startup event run by hand against the real store in this checkout named the preceding Codex session `01a23be2-ac17-7cf2-8a20-3ef188441a93`.
Its 3,852-character report carried nine source inputs from that session's final turns and its closing assistant message, which is what the first Claude session had assembled by hand.
That run was a direct hook invocation, not a session start by either CLI in this checkout.
The person then trusted the changed Codex hook definition.
Codex exec session `01a252f9-34cc-7c31-8419-e0466caf4202`, started in this checkout with that persisted trust and no bypass, was told not to run commands and reported the running Claude session `036fee75-d4c8-4406-a018-c8bf51aee459`, its four typed inputs and its latest assistant message verbatim; its own prompt was captured as a Codex row for this checkout.
An interactive Codex terminal start, and a person's judgment of the restored context, remain unobserved.

## Predecessor selection and cost

The first reviewer's deferred finding, that headless runs displace the session a person was driving, is repaired by examining each candidate's provider record.
In this checkout's Codex thread state, 729 threads have the terminal client as their source, 36,627 are exec runs and 8,572 are subagents, so capture order alone would rarely name a person's session.
With the repaired hook, a hand-run startup event against the real store offered the running interactive Claude session `036fee75-d4c8-4406-a018-c8bf51aee459` with its two typed inputs and latest closing message, and listed the earlier Codex Main.
The typed input that followed the hook's activation in that session was captured with its checkout, transcript path and time.

One warm-cache measurement on this host, with a debug-profile hook executable, 105 fingerprinted source files and the Main's 130 MiB rollout:

| Invocation | Elapsed | Maximum RSS |
|---|---|---|
| Wrapper verification and an ignored event | 0.15 s | 11 MiB |
| New-session handoff | 0.24–0.25 s | 22 MiB |
| Resume recovery from the 130 MiB rollout, twice | 0.40–0.42 s | 48 MiB |

Every prompt pays the first row, because the wrapper re-hashes the sources before each run; it now hashes the executable once per generation, which took 20 prompt events against scratch state from about 175 ms to about 52 ms each.
The retained hook generations had reached 27 directories and 630 MiB within two days of source edits; builds keep three generations and the thirty newest links to retired ones, because the earlier seven-day rule never fired while each build re-dated every link, and one build over a copy of 104 such links removed 74.
These are single observations, not cold-cache or sustained measurements, and say nothing about provider-side cost of the added context.

The archive's Claude Code adapter imported this checkout's first Claude session transcript, 1,741,049 bytes, into an isolated store in 0.22 seconds with 19 MiB maximum RSS.
Its view held the two typed prompts with user origin and the assistant's visible messages, each with its transcript row identity and snapshot digest; a compacted print-mode fixture session imported with unknown-origin prompts.
The live store was not written.

The running interactive Claude session loaded the new project hooks without a restart, and Claude Code then submitted two subagent task notifications through the prompt hook.
They were captured as inputs of that session; recovery excludes such rows from source excerpts, so they appear only in the unmatched count and the input log.

## State and operational limits

Two simultaneous same-source builds completed and selected one generation; the hook checks the executable digest and source fingerprints in the selected generation.
A fixture without `target/debug/ac` still ran the retained executable; changed source and replaced or missing executables exercised the respective warning boundaries.
The implementation tests also cover changed registered heads, provenance, unmatched historical inputs, bounded tail reads, Unicode/NUL chunk reconstruction and missing stale-protocol support.

A read-only observation of the active `conversation-main-b` inbox found four accepted tasks, eleven received delivery attempts and no pending delivery at that moment.
The workspace service and its two configured Codex delivery services were active; the main connector's last recorded observation was idle.
An idle observation is not evidence of sustained useful work, provider recovery, or completion of the next operational milestone.

The local source excerpts do not establish selected lineage or unfinished responsibility.
Sessions captured before the provider columns existed take their checkout from Codex's thread state at the next new session; one whose thread cannot be read stays unknown and is counted, not offered.
The input log has unknown selection, and the workspace and journal remain the owners of current assignments, receipts and task status.
The new project-hook definitions need user trust, and a missing or incompatible verified executable explicitly leaves capture or recovery uncertain.
The separate observations do not establish model comprehension, arbitrary mid-effect failure recovery, provider-wide compatibility, human acceptance or a productivity improvement.

## Earlier claims after compaction

The recovery text used to carry only the last assistant message, so an experiment claimed earlier in the same window was invisible and could be proposed again as new.
Compact and resume starts now add, from the same 8 MiB window, up to five earlier assistant messages that use a whole-word result marker (verified, observed, measured, passed, failed, tested, ran, result, or a Korean equivalent), the newest matches when more exist, each labelled as a claim that is neither verified nor evidence, within 1,600 characters in total.
Matching is by wording, so a plan that says "result" can still be selected and displace an older real claim; it is a heuristic, not a judgment of what was done.
The text states the number of assistant messages in the window, how many claims were left out for size, and that anything older than the window is not visible.
A claiming message that looks as if it holds a credential is counted and never printed, because a pattern list cannot redact unknown formats; the check misses shapes it does not know and withholds some harmless messages. It covers only this section: the last reply and the input excerpts printed before it keep their earlier, unscreened behavior.
Command heads and tool output are not printed.
Results left only in tool output, reruns and a changed baseline are not recoverable from this source: Codex main runs most commands inside `exec` code cells (320 of 335 calls in one rollout), so a command list would look complete for Claude and be empty for Codex. The text says so and points to the task's reports and comments for evidence, scope and owner, which this hook does not duplicate.
Nothing here removes repetition across successive compactions; each recovery re-emits the same claims, at a cost of roughly 650 characters in one observed run of the built hook on a 3,200-character text, which is a single unrepeated measurement.
Unit tests cover selection after later narration, credential shapes and lookalikes, the size cap and one end-to-end compact start; a fresh reader given that one real text separated claims from evidence and named the next check, and a person's judgment of sufficiency is unobserved.
