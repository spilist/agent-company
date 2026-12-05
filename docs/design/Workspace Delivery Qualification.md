This record qualifies the local Codex connector against the [delivery contract](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>).
It separates synthetic protocol fixtures, an actual interactive receiver, preserved-store restoration and the pending installed observation.
The [retained evidence index](evidence/2026-12-05-workspace-delivery.json) identifies exact attempts, provider items, immutable transcript snapshot, terminal processes and private artifacts.

## Observed source behavior

The full `make verify` run passed 62 Rust tests, 12 browser scenarios, Lean generation and differential checks, bounded models, document checks and configured lint gates.
Delivery differential checks cover 960 transition inputs and 48 batch-exclusion inputs.
The one-batch TLA model explores 30 states; its three negative variants expose duplicate submission, stale receipt and a delayed old claimant after an inadequately justified retry.
It excludes late-result preservation, which has Lean and direct evaluation coverage.

Actual HTTP and process tests use a synthetic WebSocket provider to exercise concurrent claims, lost claim bodies, native acceptance with a lost response, controller restart, wrong identity, stale routes, new input, separate message acknowledgements and recovery conflicts.
Three isolated Rust mutations independently bypassed uncertainty exclusion, current-route fact assembly and the quiescence assertion.
The positive control passed and each corresponding real-boundary test failed with exit 101.
These failures challenge the adapter's fact assembly rather than only agreement with its generated predicates.

Nose identified one test-family similarity between independent Boolean enumerations for workspace authority and delivery transitions, with zero shared whole source lines.
The narrow [exception](../../nose.ignore.json) retains distinct fact construction to avoid coupling unrelated contracts; it does not suppress production duplication or populate the baseline.

## Actual receiver

An isolated controller sent two separate workspace inputs to actual Codex session `01a24665-5a9a-7ca0-afc1-2728c41e1a33` through the implemented connector.
The same interactive client PID `2421480` and provider PID `2421477` survived both deliveries.
No keyboard action was used to submit either notification, fetch its content or acknowledge it.
Each notification appears once in the provider transcript; each has a distinct native submission ID and authenticated receipt.
The transcript shows separate read-command and acknowledgement-command calls in that order, followed by substantive explanations of receipt semantics and retry evidence.
This is an actual model observation against a qualification store, not a fixture-generated acknowledgement or human acceptance.

The earlier [native probes](evidence/2026-12-05-native-queue.json) observed queued responses while busy and preserved an unsent draft outside the transcript.
A later actual connector probe observed a pending native question, left its workspace input pending and submitted nothing.
A direct native queue call during that question remained queued without answering it, qualifying the preflight/question race at the provider boundary.
These observations do not establish all future provider versions or approval types.

The browser scenario observes pending, uncertain, queued, received, stale and retry-authorized states through the actual controller at 1440px and 390px.
Screenshots show the exact batch, route, provider identity and recovery evidence without horizontal overflow.

## Preservation and restoration

A consistent SQLite backup and copied persistent files from the actual schema-4 store were migrated in isolation to schema 5.
All cells of the 15 existing tables and all 60 copied files remained identical, including five missions, five tasks, 28 journal entries, original comments, grants, reviews, publications and receipts.
Only the three new delivery tables were added.
The unchanged backup was restored and opened successfully using the previous installed release `d97de3df37225f57a866cc56e049666c1b437388`, preserving the same rows and files at schema 4.
Runtime binaries, evidence archives and running native-session sockets are not part of those 60 persistent-data files.
This is a database/file preservation observation, not a power-loss test or reconciliation of work written after cutover.

## Remaining shipment evidence

The source implementation still requires independent shipment review, CI for the candidate revision, a stopped-writer backup at cutover, installed service/readback and two receipts through the installed release.
The registered actual receiver is available for that observation; the production controller has not yet been upgraded at this record's initial revision.
Claude production delivery, SSH, scheduling, stable-main ownership and lifecycle, remote authentication and legacy-trigger retirement remain outside this slice.
No legacy trigger or main assignment is replaced.
