A resumed or compacted enrolled Codex Main needs preserved conversation context and the current workspace responsibilities owned by the existing controller.
Independent specification reviews blocked the initial proposal; at commit `e2ca59733622c9b61dd480f772f0a606304be8d1` the frozen original is under `docs/design/evidence/` and the verdicts are in `docs/design/reviews/Session Recovery Specification.md`.
This revision separates read-only reconstruction from the supervised first recovery turn and does not claim that either is implemented.

## Source and authority

The existing workspace controller remains the sole owner of sessions, commissions, task bases, delivery attempts and receipts; no second task store is introduced.
A recovery read authenticates through an existing session credential and uses an owner-configured endpoint; a returned actor and registered provider ID guard against accidental misbinding but do not authenticate a process against another process running as the same OS user.
Before naming a current Main, the response checks exactly one active, non-revoked Main commission bound to the authenticated workspace actor, its generation and the registered Codex provider ID.
Duplicate provider registrations, multiple matching Main commissions, replacement, revocation, unreadable state or mismatched identities are explicitly unknown or not current; they never confer authority.
A read snapshot is not authorization for future effects: the existing controller rechecks current authority, generation and task basis at every mutation.

The current session-filtered inbox is not a complete Main-responsibility view.
Recovery must separately expose route, current sortie owner, consumer, current commission and prior enrolled sessions, and include possible predecessor tasks, publications and uncertain delivery attempts without asserting that every historical item belongs to the new owner.
Where linkage is insufficient or pages change during a scan, completeness is unknown rather than zero.
A receipt records reading, not completion or incorporation; an uncertain or submitted delivery, old sortie or external effect remains reconciliation-required.
Neither missing receipt nor reading again permits a new native send, repeated external effect or false completion.
Existing delivery and journal rules continue to require current authority and separate non-submission and quiescence evidence for retry.

## Bounded observation

The existing `workspace show` endpoint materializes the wider journal and comments before filtering, and its client has a 256 MiB snapshot limit; a small client-side display is therefore not a bounded query.
Add a controller-owned, authenticated recovery projection rather than a new data owner.
Each page reads at most a declared fixed number of indexed or rowid-ordered source rows and emits a smaller fixed number of references, with last-examined cursors and explicit more/unknown coverage.
Before deserializing variable-sized documents, enforce explicit per-record and aggregate byte budgets as well as row and output limits; a skipped oversized record advances the last-examined cursor but makes coverage unknown.
The cursor, omission and unknown indicators must fit within the response budget even when a single source record or reference is large.
Separate task, delivery, publication and unread-input scans preserve their distinct identities and status; individual records are read through existing authenticated owners or a bounded exact-object read.
Each page records its observed basis and time; a multi-page scan is not a globally consistent snapshot unless the controller can establish an unchanged relevant revision across the scan.
If that cannot be established, the aggregate stays coverage-unknown even at the end of pagination, and callers re-read current basis before effects.
Missing source, oversized record, invalid cursor, a response over its transport limit, concurrent changes or provider unavailability is visible as unknown, never an empty inbox.

## Native continuation and activation

The active Main uses a non-repository session directory; a checkout project hook is not automatically discovered there.
The hook wrapper resolves its own installed root independently of the provider's current directory.
A locally tested app-server session can receive the hook definitions through `thread/start` or `thread/resume` session configuration; those exact definitions require user trust, and a temporary test trust is not production approval.
Activation preserves every pre-existing effective hook group, model and provider configuration, base and developer instructions, runtime workspace roots, approval reviewer, permissions, working directory and unrelated MCP configuration; if their values or a non-destructive merge cannot be established, activation remains unknown rather than replacing them.
The supervisor distinguishes starting a stopped thread from rejoining an already loaded thread, and does not assume that resume overrides took effect until the loaded thread's hook definitions and trust are observed.
A session-specific configuration may supply a trusted local workspace endpoint, credential file path and registered actor; it never embeds the credential contents.
The real native session ID comes from the hook event; every value passed to a recovery command is shell-quoted, and incomplete configuration is reported as unavailable.
The recovery hook supplies only a read-only pointer and preserved context on compact or resume; it does not acknowledge a message or trigger a turn.

A separately owned local provider supervisor is required for autonomous continuation when no unread input exists.
It operates only on explicitly enrolled provider sessions within an active Main commission and preserves a durable controller-owned start epoch and attempt before any native `thread/resume` or recovery wake.
A supervisor restart does not invent a new provider start epoch or another wake; the first adoption of an already loaded provider is one recorded epoch.
For each controlled provider start epoch, the controller permits at most one recovery wake after observing the matching provider idle and checking the current commission generation.
The wake uses a stable client message ID, is identified as internal recovery rather than human input, and gives no new authority.
The native provider, hook capture and conversation archive must preserve or reconcile that identity without assuming that every native user-role item came from the human.
The actual Codex `turn/start` path can record its text as native `user` provenance even when a supervisor supplied it; provider-supplied metadata remains preserved as observed, not promoted into proof of a human author.
An inspection of the enrolled Main rollout found connector-generated delivery notifications with native `user` provenance; prefix-based classification is therefore not a safe substitute for identity reconciliation.
Both ordinary connector delivery IDs and recovery-wake IDs participate in attribution; failure to match an internal ID does not prove that an input is human.
The user-prompt hook can run before a `turn/start` response, so the capture starts with unknown origin until the persisted wake identity is matched to the native turn, item and exact content.
Multiple inputs in a turn, absent IDs, mismatched text, delayed responses and ambiguous matches remain unknown; a turn ID or text prefix alone cannot prove attribution.
The captured original is retained, and an attribution observation cannot rewrite it or make an internal wake into human intent.
An internal recovery wake cannot qualify as a human source for a mission, delegation or knowledge decision even if the native record uses role or provenance `user`; this boundary also applies to existing archive and journal source checks.
The current journal source admission checks role rather than a reconciled human-origin assertion, so repairs and migration of every human-source admission path, plus fencing of old writers, are prerequisites before any live recovery wake is enabled.
Existing native user-role records with unproven human authorship remain preserved with unknown human origin; migration must not rewrite them into evidence of human intent.
New human-source admission requires affirmative human attribution or an explicitly authorized attestation; ambiguous and not-yet-correlated records remain unknown while previously accepted facts are preserved without silent reclassification.
Authorized later attribution is a separate retained observation, never a rewrite of the source or retroactive deletion of an accepted mission or decision.
Only the authenticated commander may attest human origin; the retained assertion names the exact source session, event, snapshot, content digest and supporting observation, and is a statement by that credential rather than cryptographic proof of a person.
If a later identity-bound observation contradicts an attestation, preserve both observations and all past facts, surface the contradiction, and fence new effects relying only on that source until separately reauthorized on a noncontradicted basis.
For an existing grant or commission whose authority depends on a source with unknown or contradicted human origin, retain its historical record but quarantine future source-dependent effects until an authorized reassessment establishes a noncontradicted basis; an unrevoked row alone is insufficient.
An independently authenticated commander authorization may supply that new basis only when its own authority and scope are established, with the original source claim and any contradiction still visible.
Before activating this migration, inventory active source-backed grants and commissions by exact source identity and digest, including the current Main binding, and classify the evidence without changing historical records.
Prepare and verify any required commander attestation or independent reauthorization in advance; explicitly expose remaining quarantined responsibilities and the authorized continuation path.
After fencing and draining old writers, compare the inventory and prepared authorizations with the current authority and source revision at the controller transaction boundary; rescan and reclassify every changed or newly active entry, and withhold activation until the inventory is complete and current.
Activation and rollback must fence old writers, preserve all observations and effects, and never reactivate source-dependent effects merely by rolling back the classifier; if a safe transition cannot be established, withhold activation and leave the existing provider state untouched.
The migration covers journal, workspace authority, lifecycle and conversation callers of the shared source-admission path.
The existing delivery state-machine and uncertainty rules are reused or extended for a recovery-wake variant without treating the native user-role wake as human intent or manufacturing an acknowledgement.
A lost claim or native response leaves the attempt uncertain; the supervisor does not resend it.
A controlled `thread/resume` attempt and its recovery-wake attempt are separate retained effects.
No wake is allowed until the preceding resume and any earlier native effect for the same provider have reached a safely reconciled terminal state; a wake is not a permitted substitute for retrying an uncertain resume.
A verified positive native-history match may record acceptance but not reading or completion; absence from bounded history proves nothing.
A new epoch cannot bypass an unresolved earlier recovery wake; contradictory late acceptance remains visible and blocks automatic progression until reconciled.
The existing workspace attention and delivery views expose recovery in progress, unknown submission and reconciliation-required states, including the relevant commission and attempt identity.
Idle provider status is an observation, not completion; a missing or stale observation cannot be shown as a successful recovery.

All binding paths, including a commander-initiated `bind`, participate in the same controller-owned ordering as recovery-wake claims.
The claim transaction commits its old commission generation before native I/O; a competing bind cannot commit while an old claimant or in-flight wake can still submit.
If bind wins first, a later old-generation claim is rejected before native I/O.
Once a claim exists, bind remains blocked until the old sender and in-flight effect are permanently fenced or resolved by the defined reconciliation boundary; an elapsed timeout or empty queue does not establish that fact.
Revocation remains immediate and removes authority, but cannot undo a native effect already in flight; its unresolved attempt remains visible and cannot be used to justify automatic successor progression.
An old wake arriving after revocation has no business authority, and effects outside the controller are not retroactively cancelled by revocation.
Ordinary comment delivery and recovery wakes share one controller-owned per-provider submission lane and fencing rule.
Neither sender may rely solely on an earlier idle observation: after acquiring the lane it rechecks the current binding and provider state, and a previously uncertain native effect blocks both senders until reconciled.
The existing comment and wake identities and outcomes remain separate; holding the lane cannot acknowledge or discard a real comment.
This lane orders ac-controlled senders only; an independent terminal user or external caller can still race the final native observation and submission, and the provider owns that ordering unless a separately verified native exclusion boundary exists.
Automatic recovery wake requires either a verified exclusion held across the idle observation, claim and send that fences every competing sender, or a provider primitive that atomically enforces the required idle precondition against those senders; without either, wake remains disabled.
Before a native claim or send, an unmet gate is visibly withheld and not attempted, so a later verified fence permits reevaluation; only a claim or send whose outcome cannot be established is uncertain and requires reconciliation.

The supervisor must prove the old sender and any in-flight native effect are fenced before authorized replacement or retry.
Providers started or resumed outside its controlled lifecycle have unknown epoch until explicitly adopted with evidence; no PID, elapsed timeout or empty queue alone proves a safe repeat.
The initial implementation need not automatically recover from every arbitrary crash: unresolved boundaries remain visibly unknown, with a concrete authorized reconciliation path.
It must not retire the existing provider, connector or old service during fixture verification.

## Acceptance and controls

At the authenticated HTTP boundary, test active, replaced and revoked Main bindings, duplicate provider IDs, a task awaiting Main as consumer while routed elsewhere, and old-owner running sorties and uncertain effects across A-to-B rebinding.
Test non-submission, native acceptance followed by lost response, delayed old acceptance after attempted recovery, and absent history without a duplicate native wake or repeated business effect.
Force a bind between the old sender's idle observation and native submission; the shared controller ordering must reject or fence one side, and a late old sender must not acquire current authority.
Exercise both orders in which the ordinary connector and the recovery supervisor observe idle before either claims the shared lane; neither may overlap or duplicate a native turn or lose the comment.
Start a real external human turn between the supervisor's last idle observation and its proposed wake; without verified exclusion or an atomic idle precondition, the supervisor must not send automatically or claim that the provider was still idle.
Test verified exclusion and a suitable atomic-idle primitive as separate sufficient alternatives, and verify wake is withheld when neither exists.
Lose a resume response before an otherwise eligible first wake, deliver the late resume result and race an independently started provider; no wake begins while the prior effect remains unresolved.
Exercise revocation with an in-flight wake separately and retain its unresolved outcome.
Observe a real internal recovery wake through the provider, user-prompt hook, captured input and archive; until exact identity and content reconciliation succeeds it must not be presented as a human instruction.
Include an ordinary connector notification as a negative human-source control, an actually human-origin positive witness and delayed identity correlation.
Create a source-backed mission from an authorized attestation, then supply a contradictory internal-wake identity observation; preserve historical facts while rejecting new effects until separately reauthorized.
Migrate an existing unrevoked source-backed grant and commission with unknown origin, attempt a new effect, then correlate the source to an internal notification; neither unknown nor contradicted origin permits a source-dependent new effect, and prior records remain intact.
Before any live migration, exercise inventory and classification for the actual active Main commission's exact source and digest, verify its authorized continuation or visible quarantine, and demonstrate activation and rollback without reopening previously fenced effects.
Race a grant or Main rebind between the initial inventory and the old-writer fence; activation must observe and classify the new current basis before permitting effects.
Test controller restart, source mutation between bounded pages and more records than every scan limit; output distinguishes omissions and unknown completeness, with representative large-history cost and transport-limit observations.
Include an oversized record followed by a valid record, plus the aggregate response-size boundary, and verify the valid record remains reachable without presenting the oversized one as absent.
For an external-fence precondition that is initially unmet, verify that later establishing the fence allows one first wake without manual reconciliation; a crash or lost response after claim remains uncertain.
Verify the existing workspace view on desktop and mobile shows in-progress and unknown recovery distinctly from idle, received, completed and human-accepted states.
Test `SessionStart` compact and resume from an actual non-repository Codex session using the same event configuration and hook trust mechanism intended for installation.
Include an independently observable pre-existing hook and verify that it, model/provider settings, base/developer instructions, workspace roots, approval reviewer, permissions and unrelated configuration remain intact after setup and resume; test rejoining an already loaded thread separately.
Then, in an isolated enrolled workspace with an already-running task and no unread user message, record the actual enforceable native exclusion or atomic-idle evidence, restart the supervised provider, observe at most one internal recovery turn and its read-only recovery call, and verify the same task's correct authority and basis without a new operator dispatch.
If the provider cannot establish that precondition, record automatic-wake continuation as unobserved; an unfenced synthetic wake cannot satisfy this acceptance condition.
A separate changed-input and stale-connection case must not duplicate an uncertain effect or claim completion.
Count native starts, model turns, source rows examined, response bytes, elapsed time, idle polling and retained storage; one controlled observation is not sustained-operation or human-acceptance proof.
The live Main and its pending effects remain untouched until installation, exact hooks, independent review, activation, consumer observation and rollback are separately qualified.
