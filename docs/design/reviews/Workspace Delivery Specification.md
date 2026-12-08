Two independent contexts reviewed the proposed [workspace delivery contract](<../Workspace Delivery.md>) before the Rust adapter was implemented.
Both blocked the initial revision on the same retry assumption; their original verdicts remain recorded below.

## Reviewed subject

The immutable initial subject is commit `fbf604dc342ca56b6d80cf8ea31724bcc20aa32e`.
It contains the design, Lean transition definition, generated Rust and TLA rules, bounded model, generator integration, and initial native observations.
The pending decision was whether these rules correctly connect one persisted workspace input to the same local interactive Codex session and authenticated receipt.
Claude production delivery, SSH, scheduling, main lifecycle, and legacy retirement were excluded.
The absent runtime adapter was expected upcoming work, not a reported regression.

Fresh-Eye Satisfaction: parent-delegated.
The parent received and read both complete results.

| Context | Lens | Original verdict | Unread or unqualified scope |
|---|---|---|---|
| `/root/delivery_spec_intent` | Consumer intent, first use, workflow burden and alternatives | block | External Codex source and original provider transcripts were not independently inspected; native evidence was read from the retained artifact. Actual adapter, UI and migration were not yet implemented. |
| `/root/delivery_spec_state` | State ownership, crash/retry ordering, identity and routing fences, verifier strength | block | Full provider implementation, exhaustive generated Rust audit beyond freshness, actual HTTP/process boundary, browser, migration/restoration and live authenticated receipt. |

The state reviewer confirmed generator freshness and inspected the normal and negative model logs.
The intent reviewer identified the same missing temporal condition and additionally requested independently inspectable native observation evidence.

## Dispositions

| Finding | Parent disposition | Repair and evidence |
|---|---|---|
| DI-1 / DS-1: the model assumes no old send permission remains, but the written and generated retry contracts require only non-submission | Act Before Ship | Add a separate `quiescent` guard alongside `not_submitted`, require two explicit recovery assertions, and pass the old permission into the model predicate. A paused claimant and buffered native request are not retired merely because nothing has appeared yet. |
| DI-2: initial native results lack response and terminal identity evidence | Bundle Anyway | Extend the retained native artifact with sanitized transcript excerpts, provider message identities, transcript/capture references and the unchanged Codex/Claude process identities. Existing observations suffice; the original result is not relabeled as an ac-adapter qualification. |
| Parent P-1: acknowledgement in the same call that fetches content could claim reading before the model receives the result | Act Before Ship | Separate read-only fetch from explicit authenticated acknowledgement after the receiver reads the tool result. Lost reads change nothing; acknowledgement retries are idempotent. This remains a receiver assertion, distinct from comprehension and knowledge incorporation. |

The repaired model retains the original 30-state normal result and adds a third deliberate failure: removing quiescence permits a delayed old claimant and a new claimant to submit the same input.
All three mutants violate the intended duplicate or stale-receipt invariant.
The [native artifact](../evidence/2026-12-05-native-queue.json) preserves the initial probes; the busy probe also shows two ordered responses and an unsent draft retained outside the provider transcript.
These observations do not replace the required HTTP/process, real receiver and installation checks.

## Repair follow-up

The first repair subject was unpublished commit `315a50af62bbd0f78978966d49f7a6272b55a4b1`.
The intent reviewer, context window `01a24641-67c8-7991-80f2-b4bff89653da`, closed the retry, traceability and read-before-ack findings, but delivered another **block** because the Claude excerpts accidentally included unrelated provider request context.
The parent classified this as **Act Before Ship**, removed the request blobs, and replaced the unpublished commit so they would not enter shared Git history.
Only the four probe user/assistant text excerpts and their message identities remain.
The exact old reviewed subject is retained in the private operational evidence directory as `reviewed-inputs/315a50a-specification.tar`, SHA-256 `247c50b9a867f589ad4de5aee01385eabc134d16725975ecb7f513ea6d1d6904`.
That old block remains the verdict on its original subject.

The state reviewer confirmed the quiescence repair and direct evaluation of late submission results.
The retained negative models cover retry and receipt routing; the added late-result preservation cases are covered by Lean and evaluation, not by the bounded model's submitted-only action.
Both reviewers delivered **pass** for the bounded follow-up on `c761f24fcd3ce7d44747b879db69b5434b587891`.
The state reviewer, context window `01a24641-b836-76b1-a8fc-9077ac230337`, confirmed generated freshness, the repaired predicates, a separate 30-state exploration, and the delayed-claimant counterexample when quiescence is ignored.
The intent reviewer confirmed that only four Claude probe text excerpts remain, their identities and references survive, and the old unpublished commit is outside the replacement's ancestry.
The parent received and read both results; their pass applies to this repair boundary, not runtime qualification or human acceptance.

## Claude Code connector

Two fresh read-only reviewers examined commit `2688c91`, the first Claude Code wake connector; both blocked it.
Fresh-Eye Satisfaction: parent-delegated for both; neither started a Claude Code session.

The failure-ordering reviewer ran the built executable against an isolated controller and a stand-in session listing.

- Wrong usage exited with status 2 through the general error path, which would wake a session with no claim. Act Before Ship: every wake outcome, including wrong usage, now sets its own status, and a process test covers it.
- The unreachable-controller test never reached the controller. Act Before Ship: the test supplies a valid event and also covers a missing credential, a busy session and waiter replacement.
- A closed error stream, a late failure building the read command, or a hung listing could leave a claim without a wake or stop polling. Act Before Ship: the command is prepared before the claim, the write cannot fail the exit, and the listing has a ten-second limit and a checked exit status.
- A rejected request looped forever. Act Before Ship: a rejection ends the waiter with status 1.
- The listing match was loose. Act Before Ship: one entry, idle, nothing awaited.
- A lost wake blocks the route with no stated recovery evidence. Bundle Anyway: the contract names the transcript evidence; automatic flagging of an old unacknowledged claim is Valid but Defer until an installed session shows how often it occurs.
- A lost claim response keeps polling under new keys while the committed claim blocks. Valid but Defer: the Codex connector has the same boundary, and the contract already forbids retrying a lost claim.

The intent reviewer followed the operations guide as a new operator and compared the legacy runtime's Claude path.

- The documented hook used shell variables a hook cannot see, omitted the settings wrapper, and did not say how to start, check or stop the connector. Act Before Ship: the guide now has a complete literal block and those steps.
- A single waiter held by a lock made the timeout run from the first waiter, and a turn that ended without a stop event left none. Act Before Ship: the newest waiter replaces older ones and the hook also runs on prompt submission.
- A waiter could outlive its session, and `/clear` silently un-enrolls. Bundle Anyway: a waiter ends when its starting process is gone, and the guide states the identity limit.
- The legacy main was busy for about seventy of ninety-nine relays and needed delivery inside a running turn; about a third of its turns once started for nothing. Valid but Defer: the contract and roadmap name both before scheduled events are routed this way.
- A woken turn that ignores the read command gets no reminder. Valid but Defer with the same condition.

The repairs were verified by the process test, repository verification and three further deliveries to a real background session, without another independent review.
The reviewers did not read the Lean source, the web interface or the native Codex adapter.
