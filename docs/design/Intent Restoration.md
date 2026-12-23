Restore delegated decisions, conversations beyond tasks, and independent judgment before extending the workspace with unrelated features.
This is the implementation proposal for the commander's December 5 audit follow-up, not a declaration that the whole rebuild is complete.
The [accepted company decision](<../adr/Company and Conversations.md>) remains the authority for the intended behavior.

## Observed failure

At revision `53487f4dddfdde41063edf53627820ab6e86a0d0`, the workspace requires the commander to assign, assess and publish; conversations attach only to tasks, and knowledge publication requires task acceptance.
A comment received after a proposal does not invalidate that proposal or its displayed currentness.
The local journal contains real self-development work, but the workspace filters out tasks without a native workspace assignment.
Independent critiques were absent from the recent design, implementation and shipment boundaries.
The [operating coverage page](<../Operating Coverage.md>) separates what ac owns from what is left elsewhere on purpose or still missing.

## Change and sequence

1. Establish the coverage map, a portable critique instruction and revision-bound review records, and qualify the missing development tools against this repository.
2. Restore a single workspace mutation boundary, scoped delegation and conversations attached to stable targets; preserve existing records and distinguish task completion from knowledge adoption.
3. Track the exact messages considered by a conclusion and invalidate its currency when later input arrives; exercise this on a real improvement through the workspace with an independent reviewer and a named technical consumer.

Each meaningful boundary has its own review; small repairs within that boundary do not need repeated ceremonies.
The first code slice may address a smaller demonstrated failure before the broader authority migration when doing so reduces migration risk.

## Proposed contract

The Rust server owns workspace mutations for both the browser and the CLI.
The server derives the actor from a credential; request JSON cannot elevate it.
Local bootstrap and recovery are explicit filesystem-owner operations and do not masquerade as runtime delegated requests.
The existing trusted journal CLI remains an administrative interface whose scope is stated, not a remote agent API.

A delegation records issuer, actor, target scope, permitted operations and source evidence.
Only the commander creates or revokes delegations in this first implementation; receiving a task or registering a session grants no new decision authority.
An owner may select and claim eligible work, revise its plan, propose knowledge and adopt decisions only where an active grant permits that operation.
An explicitly granted technical consumer may assess work through the authenticated workspace API; a consumer label alone grants no authority.
Assessment records that authority and the named consumer and remains distinct from independent review and human acceptance.
Revocation and relevant revision changes are checked again at adoption, including recovery after interruption.
No old record is migrated into a new delegation without explicit evidence.

A conversation has an immutable identity and a typed target: mission, task, document, session or the stable main role.
Document targets retain the source reference and reviewed revision or anchor; a changed file does not silently move the conversation to different text.
Assignment routes the conversation but does not change its identity or imply that a session is alive.
Existing task comments migrate without changing their original content or source digests.
Legacy proposals and publications have unknown conversation coverage; migration preserves them and their files without assigning a fabricated cutoff or automatically adopting pending publications.
An owner must create a new evidenced proposal to establish current knowledge under the repaired contract.
Main-role delivery and automatic wake remain separate runtime work; a conversation may remain visibly unassigned.

A conclusion identifies the conversation and exact last included message, its content digest, relevant object revisions and previous adoption.
Its coverage means the entire immutable message prefix through that message was considered, not that every suggestion was accepted; unresolved matters and rejected suggestions remain explicit in the conclusion.
Acknowledging receipt does not mean a message was incorporated into a conclusion.
Publication validates the same conversation basis inside the adoption transaction; a new message makes an old conclusion visibly outdated and prevents new adoption of an obsolete proposal.
Reconciliation after an interrupted file write repeats that check.
The prepared publication persists the original authority reference and complete adoption basis; recovery acts for the original publisher and revalidates that authority inside the adoption transaction.
An already completed receipt describes a historical effect; it does not authorize a new pending effect after revocation.
Task-linked conclusions retain task/report checks; a document or mission discussion can yield knowledge without inventing a completed task.
The author and adopter may coincide within an explicit grant; independent critique must identify a different context and cannot be inferred from an actor label.
Independent review binds to the immutable proposal content digest, conversation prefix, relevant object revisions and reviewer context; changing any of those inputs requires a new review subject.
The delivered verdict, completeness and parent disposition remain distinct records; disposition cannot rewrite the verdict or turn unavailable observation into approval.

The workspace includes existing journal work and exposes original messages, review results, disposition, technical acceptance and unresolved input in the same view.
No consumer acceptance is attributed to the human unless the human actually supplied it.

## Alternatives

| Option | Benefit | Cost and failure mode | Evidence |
|---|---|---|---|
| Preserve commander-only task workflow | Smallest code change | Retains the observed divergence and makes routine judgment depend on the operator | Current workspace guards and audit reproduction |
| Add unrestricted agent actions | Removes the bottleneck quickly | Session identity becomes implicit authority; no revocation or scope boundary | Conflicts with the accepted company decision |
| Explicit grants and target conversations | Matches delegated ownership and preserves source context | Requires migration and tests at authentication, adoption and recovery boundaries | Accepted decisions plus current publication recovery structure |

Choose explicit grants and target conversations, implemented in bounded slices using the current journal and publication owners.
The [delegated workspace contract](<Delegated Workspace Contract.md>) specifies the pending authentication, migration and adoption boundary.
Do not introduce a second task ledger or a general workflow engine.

## Verification scope decision

The claim is that authorized owners can advance work and publish a current conclusion from preserved conversation evidence without routine commander intervention.
Consumer closure is one real ac improvement received through the workspace, handled under recorded authority, independently reviewed, technically assessed and published with its message coverage visible.
After the initial grants, that flow must reach assessment and publication without another commander write or administrative journal bypass.
Also positively demonstrate a document or mission conversation yielding adopted knowledge without creating or accepting a task, then append input and observe its outdated status in the browser.
Minimum proof includes Lean rules and generated predicates before Rust implementation; the order-sensitive publication model; migration preservation; actor spoofing and revoked-grant rejection; new-comment races before prepare and before adoption; stale review rejection; actual HTTP/CLI and browser observations.
Use deliberate guard removal to establish that the model or boundary check can detect the claimed forbidden state.
Mutate a Rust fact-assembly check as well as a model guard so agreement between an incomplete model and generated predicates cannot hide a missing input.
Existing checks cover unchanged behavior; broad load testing, provider wake, remote credential provisioning and automatic legacy cutover are outside this claim.
An unavailable reviewer or truncated observation is unknown, not approval; a failing checker is investigated before weakening its contract.

## Deliberately not doing

Do not restore blanket line limits, mandatory changes from every session, or alternatives on every commit; those were rejected in the original discussion.
Do not create one skill per workflow phase or copy Ceal-specific runner code into the common harness.
Do not assert that CI, a proof, a review receipt, or a merge establishes consumer acceptance.
Do not modify the running legacy orchestration system or retire its triggers as part of this repair.
The broader migration inventory retains the outstanding runtime, product-adapter, restore and feedback responsibilities.
