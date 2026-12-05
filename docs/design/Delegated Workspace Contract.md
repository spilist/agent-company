The workspace restores delegated action and conversation-based knowledge through one authenticated server boundary, while retaining explicit local administration and historical evidence.
This implements the [intent-restoration proposal](<Intent Restoration.md>) and the [company decision](<../adr/Company and Conversations.md>); it does not migrate live wake services or claim a new trust boundary between processes owned by the same operating-system user.

## Identity and single writer

Ordinary workspace mutation uses HTTP from both the browser and CLI.
The server derives the actor from the access credential and rejects actor fields in the request body.
The CLI takes an endpoint and credential file, sends the same request key on retries, disables redirects and never falls back to direct database writes.
It reports unavailable service and uncertain response separately from rejection.

The existing commander key remains valid; each registered session can receive its own private credential through an explicit local bootstrap command.
Credential material stays in private files and out of URLs, request receipts and logs.
The filesystem owner remains trusted; possession of its files can defeat application-level isolation and is not the delegated-client security claim.

One controller holds a store lock for its lifetime.
Explicit `admin-apply` and the administrative journal writer refuse to mutate a store while that controller is running.
Stopped-server administration can prepare or repair the store, and is labeled as such; it cannot be counted as an authenticated delegated workflow observation.
Read-only snapshots remain available for administration without pretending to start or wake a provider session.

## Delegation

Only the authenticated commander issues or revokes a grant.
A grant identifies its issuer, registered session, company-wide or stable-target scope, allowed capabilities, preserved original source and rationale.
The source must resolve to a preserved user message; recording a grant does not authorize acts beyond that message's actual meaning.
The application checks the structured grant, while interpretation of scope remains subject to the original intent and independent review.

Capabilities are starting work/conversations, executing work, managing assignments and requirements, assessing results, and publishing knowledge.
Registration proves identity only; a route assignment does not itself grant decision authority.
Registered participants may contribute comments and proposals without adopting decisions.
An execution grant permits atomic pickup of eligible unassigned work or work already routed to that session, preserving the journal's generation checks.
Management grants permit reassignment, revision and cancellation within scope.
Assessment requires both an assessment grant and the current task's named consumer; the resulting record distinguishes technical assessment from human acceptance.
Knowledge adoption requires a publication grant and the exact proposal basis.

The prepared publication persists the original authority reference.
Recovery acts for the original publisher and rechecks that same grant inside the adoption transaction; a replacement grant does not silently authorize replay of an old pending effect.
Revocation prevents future actions and pending adoption, but does not rewrite the authority that existed for an already completed historical adoption.

## Conversations and original input

A thread has a stable ID, typed target and optional route to a registered session.
Targets include tasks, missions, documents, sessions and the stable main role.
Task and mission targets reference existing journal objects; session targets reference the registry.
Document targets preserve a stable logical ID, source reference, observed version and optional quoted anchor.
Updating that context is explicit, revision-checked and historical; it does not imply that the server has an automatic filesystem watcher.
Main-target comments can remain visibly unassigned until a main-role receiver is implemented.

Task creation remains a convenience operation that opens its thread and preserves the original request in the same transaction.
A standalone conversation can yield knowledge without creating a task or claiming completion.
The shared snapshot includes existing journal work even when it has no registered route; filtering for a receiver never hides it from the company view.

Messages are immutable and ordered.
A derived coverage value contains the last included message ID and a digest of the entire ordered prefix, including message source digests.
The caller explicitly submits the coverage it considered; the server must not advance it to newer input on the caller's behalf.
Considering the prefix does not mean accepting every suggestion: the conclusion states remaining uncertainty and rejected suggestions.
Acknowledgement is receipt evidence only.

## Proposals, critique and adoption

A proposal freezes its content, coverage, target-context revision, previous adoption and, for task conclusions, the accepted task/report basis.
Its author records whether the judgment requires independent critique and why; routine summaries are not forced through a new review ceremony.
The UI distinguishes critique not selected, incomplete critique, a delivered verdict, parent disposition and consumer assessment.

A review record names the exact proposal, content digest, coverage and context revision, the independent context and lens, source evidence, original verdict, completeness, unread scope and findings.
The authenticated recorder can preserve an external native-agent result, explicitly identifying that provenance rather than pretending the reviewer is a registered live CLI member.
The server verifies subject binding and structured completeness; it does not claim to prove that a model read the material or cryptographically attest an external reviewer.
The parent dispositions every finding using the critique skill's four bins, preserving the delivered verdict.
Unavailable or incomplete review never satisfies required critique; unresolved Act Before Ship findings remain blocking.
When selected, two distinct independent contexts and perspectives are the default; one is an explicit reasoned exception.
Changing content or any reviewed basis creates a different subject and cannot reuse the old review as current evidence.

Publication checks target/task currentness, complete conversation coverage, review readiness, previous adoption and authority before preparation and again during recovery.
It preserves conflicting files and interrupted attempts using the existing publication owner.
New input after successful adoption makes the displayed conclusion outdated while retaining the historical adoption and its original evidence.
The browser shows which messages follow the covered prefix.

## Migration

Schema 3 original messages, source records, digests, journal documents, receipts and existing publication documents remain byte-for-byte preserved.
Existing task IDs become stable conversation identities; previously unexposed journal tasks gain an unassigned view, not a fabricated grant.
Old proposals/publications lack coverage evidence and remain explicitly unknown; pending old publications cannot be automatically adopted.
The migration does not infer grants, review results or human acceptance from role names, assignment, accepted status or old technical reports.
Retain a consistent backup and qualify recovery on an isolated schema-3 copy before updating the live controller.

## Verification scope

Prove the declared action and adoption requirements in Lean before implementing the adapters; derive predicates and rule documentation from that source.
Extend the order-sensitive model with message arrival and grant revocation, keeping historical adoption evidence distinct from current view status.
The bounded publication model has one target, two publishers, one revision change, one appended message and one replacement proposal per publisher; legacy coverage uses an unknown sentinel.
It models required review and original-authority revocation, with file creation separated from adoption to cover interruption; it does not establish fairness, filesystem correctness or external-review truth.
Model `ReplaceDraft` represents a new immutable proposal subject, not an in-place update to stored content.
Exercise a deliberately removed model guard and a deliberately incorrect Rust fact assembly separately.

Cross the real HTTP/CLI boundary for identity spoofing, missing and revoked grants, stale bases, changed review subjects, concurrent pickup and stopped-server behavior.
Cross file creation and database adoption with interruption, then append input or revoke the original grant before replay.
Verify exact preservation of a schema-3 fixture with both completed and pending publications.
Use the browser to observe a formerly current conclusion become outdated after input arrives.

For the real consumer flow, issue the initial source-backed grants and then use no commander writes or administrative bypass to execute, technically assess and publish an ac improvement.
Also adopt a document discussion without creating or accepting a task.
Independent code/spec reviews and the resulting technical acceptance are evidence; only actual human input can establish human acceptance.
