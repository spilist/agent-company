Long-lived sessions require work proportional to new input for ordinary intake and bounded work for ordinary reads.
The [independent review record](<reviews/Conversation Scaling.md>) retains blocked proposals and their dispositions.
The immutable full-snapshot importer measured here did not meet that outcome: it read a complete source into memory, wrote a complete snapshot and, on extension, read the preceding complete snapshot again.
Storage has since moved to [one container per source](<../../crates/ac-cli/src/conversations/Conversation Contract.md#stored-sources>), which writes only new bytes and does not read the stored copy; the whole-source read, decoding and replay described below remain.
The current workspace archive contained 22 distinct snapshots with 921,413,147 aggregate source bytes, 584 events and 5,938 occurrences in one read-only observation on 2026-12-07; these are logical source bytes, not a disk-usage or performance benchmark.
The active Main's preserved source is approximately 78 MiB, already beyond the temporary 8 MiB attestation limit.

The earlier orchestration's `main_codex_turn.py` keeps submitted prompts in a durable, indexed pending queue and retries transfer to its request owner.
That separation is useful here: live input capture, current responsibility and immutable archival evidence have distinct owners and do not require repeatedly rebuilding the full transcript.
Its prefix-based filtering and local identifiers do not establish authenticated human authorship or Codex selected lineage.

## Target

- Commit original input and stable event identities incrementally, with explicit receipt and retry semantics; keep task state and source attribution in their current owners.
- Store immutable source chunks once and associate snapshots with ordered chunk references and exact byte boundaries, preserving each complete original snapshot including an unfinished tail, its separate consumed boundary, edited ancestor boundaries and its existing SHA-256 identity.
- Index event identity, snapshot membership and source byte ranges, and page reads by fixed record, byte and work budgets; missing or oversized data must be reported as unknown rather than omitted silently.
- Provide a chunked exact-object read that can reconstruct an oversized legitimate message without exceeding per-page budgets; an oversized record must not be permanently inaccessible.
- Run initial import, backfill and integrity verification outside the controller's write transaction; only commit an already verified immutable result and current authority basis inside the controller boundary.
- Keep compaction, selected lineage, edited prompts, native notification provenance, human attestation and current Main commission separate. Original bytes and prior accepted facts are never rewritten during migration.
- Reuse the existing input hook, conversation archive and workspace journal; do not create a second authority database or a background process per session.

A prefix's size, inode, modification time or a saved cursor alone cannot prove that earlier bytes are unchanged.
An incremental fast path therefore needs a qualified append-only producer or another authenticated continuity proof; when continuity is unknown, revalidate the needed original bytes or retain an explicit unknown state.
Content-addressed chunks make retained copies and reconstructions verifiable, but do not by themselves prove a mutable provider log has not been rewritten.
Verification of a large previously unseen source may still require one complete streaming pass; it must use bounded memory and must not hold the workspace writer while it runs.

The first consumer-visible result is successful exact-source digest and authenticated attestation for the actual 78 MiB Main snapshot on an isolated copy, including the same preserved event and source identity.
The existing mission and delegation source path independently reads whole history, so the new attestation index does not improve that path; measure and migrate each consumer path separately before claiming general long-session improvement.
Measure peak memory and ordinary controller-write delay during that operation; reject changed, damaged, unavailable or concurrently replaced source data without storing an assertion.
Keep the 8 MiB guard until this path is implemented and passes those checks; a chunk-store redesign alone does not remove the present limitation.
The read-only `source-digest` path now streams large snapshots in bounded memory outside a controller write; it does not itself record an attestation or establish that the source remains unchanged at a later commit.

One local observation used SQLite backups and a source-file copy in an isolated directory, with the current Main's approximately 78 MiB snapshot and exact referenced event.
An optimized build that also compared the original record to the indexed event completed `source-digest` in 0.40 seconds with 8,032 KiB maximum RSS on one warm-cache run; this is an observation, not a cold-cache or sustained benchmark.
Before the exact-record comparison was added, a separate fixture workspace server accepted a registration in 0.01 seconds while the source reader process was still running; this is one concurrency observation, not a general latency bound.
On the isolated archive, a separate session's small import completed in 0.03 seconds while the long reader process was still running, again as one observation rather than a throughput bound.
Changing an earlier byte or appending while a development-build read was running each produced an unavailable result on the copied source.
The command still reads and hashes the entire snapshot on each invocation, and an encoded event over 1 MiB remains unavailable; incremental storage and chunked large-event reads are not implemented.

One warm-cache repeat-import comparison used the same approximately 78 MiB source in a private isolated store, with release binaries built using the same toolchain and dependency lock; the baseline used the preceding full-memory importer and the candidate used streaming archive comparison.
Two ordered baseline runs took 1.16 and 1.24 seconds with 170,464 and 170,568 KiB maximum RSS; the corresponding candidate runs took 1.09 and 1.18 seconds with 90,148 and 90,016 KiB maximum RSS.
The binaries had SHA-256 `a8c7e68ce17af23ef7b5f6f808a42563bd42d1a3cf8179c1221a36627ab92a24` and `893849dd3916de6a58e5a2bc52afe8d8c1d5bb43f305c640014fe0e361773a89` respectively.
The baseline source (`2026-12-08-import-benchmark-baseline.tar.gz`, SHA-256 `c8d339c7d960d6fdccf3d0b24cd3c7d7d3ca975aa2fd7d20b2668bf6a9b8c67b`) and candidate source (`2026-12-08-import-benchmark-candidate.tar.gz`, SHA-256 `348b959c79fcc732f4780132b10fa22e2fa529f05371b1a682e4e1592dc42b6f`) preserve the build inputs; both runs reused one store in baseline-then-candidate order.
These two ordered warm-cache comparisons support a narrower memory observation, not a general latency or cold-cache claim.
The candidate still loads the complete incoming snapshot, writes and fsyncs a complete temporary snapshot, and verifies the previous archive while holding the conversation write transaction.

## Streaming import slice

Stage each provider log into a private named temporary file in the archive directory while incrementally hashing its exact bytes and decoding complete JSONL records.
Read at most the initially observed source length plus one byte and reject growth, truncation or identity change; a continuously appended live source must not hold staging open indefinitely.
Retain an incomplete final record in the staged bytes but exclude it from consumed coverage, just as the current importer does.
Retain record positions, source identity, decoded events and lineage metadata for the existing selection logic; this removes the additional whole-source byte buffer but does not bound memory for decoded event content, record count or one exceptionally large record.
Check both the opened file and named provider path for identity, size and modification state before and after reading, and reject replacement, change or read failure before publishing a receipt.
Keep the canonical provider input path and original rollout filename as `Snapshot.path`, source-head identity and lineage identity; the random staging path is never exposed as source identity.

Keep staged files private, fsync each completed staged file before publishing it with no-overwrite semantics at its existing full-snapshot SHA-256 name, and fsync the source directory and newly created parent entries in order before committing index facts.
Keep a handle to the exact staged inode from parsing and hashing through publication and comparison, verify the published name identifies those bytes or an independently byte-equal existing snapshot, and recheck the identity before committing.
If the owner cannot establish that an uncooperative same-UID writer did not change or replace the relevant file, treat the result as unknown rather than accepting a stale verification.
If that name already exists, compare every original byte of the existing archive and staged file through bounded buffers before discarding the staging file; do not substitute a digest match for exact replay equality.
For an extended source, stream the previously preserved complete snapshot and compare only its previously consumed prefix against the newly published snapshot's consumed coverage, retaining the prior snapshot's full digest check.
Explicitly require the old consumed length not to exceed the new consumed length; an unfinished new tail cannot satisfy a committed-prefix requirement.
The existing controller transaction, replay and head conflict semantics remain unchanged; a pre-commit interruption may leave an unreferenced full snapshot but cannot publish a receipt or advance coverage.
Previously preserved full snapshots are not deleted, and old readers continue to use the same paths and schema.
Bound simultaneously open staging handles and temporary bytes for multi-ancestor imports, with explicit backpressure and a safe way to resume or restart without trusting unverified state.
This is unresolved for a selection whose valid ancestor set exceeds the budget: returning busy and restarting the same batch cannot make progress.
Specify and qualify sequential publication and reopening with revalidation, or another resumable owner protocol, before implementing this slice.
The existing filesystem does not enforce immutability against an uncooperative process with the same OS identity; metadata checks alone cannot prove its absence.
State the enforceable writer boundary and fence older writers, or withhold any guarantee that requires their exclusion; no unimplemented lease may be assumed.
After a crash or `SIGKILL`, cleanup must distinguish inactive staging files and unreferenced published snapshots from active writers and referenced originals; it must never delete an active or referenced object.

Test exact byte reconstruction including an incomplete tail that later completes, a record spanning multiple buffers, source modification and replacement during staging, a damaged or shortened prior snapshot, corrupt existing destination, missing staging file, concurrent identical imports, competing selections and interrupted publication/receipt.
Include a prefix that appears only in an unfinished new tail, and verify it cannot advance committed coverage.
Include repeated identical and conflicting event IDs within one staged source and preserve current insertion, replay-count and rollback behavior.
Race replacement after hashing but before publication and after publication but before commit; test low file-descriptor limits, multiple ancestors, disk-full, killed writers and retry or cleanup while another writer is active.
Inject staging-write, file-fsync and new-directory durability failures before commit; no receipt or source-head advance may be reported.
Include continuous append during staging, message-dense sources, many short messages and one exceptionally large message; measure their peak memory separately from mostly non-message logs.
Retry a staged import and select edited ancestor logs to verify that source-head lookup and rollout identity continue to use the original provider paths.
Compare a representative 78 MiB source under the prior and staged import implementations using the same lockfile and toolchain: peak RSS, elapsed time, bytes read/written, storage, and archive-writer hold time for first import, unchanged replay and append.
Do not claim delta-proportional work or bounded peak memory for all inputs until repeated-append and oversized-record cases demonstrate it; publishing still preserves complete snapshots and the transaction still verifies prior source bytes.

The owner publishes each verified chunk and manifest without overwrite, fsyncs their contents and directory, and binds the verification record to the exact manifest, source digest and byte length before making it visible.
Define which owner prevents later mutation, replacement or deletion throughout validation and commit, including restore and garbage collection; a file name or checksum alone is not an immutability guarantee.
The controller must atomically recheck its current authority and basis, and must only consume verification evidence whose exact source and immutable publication remain valid at that boundary.
If filesystem publication, conversation-index state and controller state cannot be related across their transaction boundaries with those guarantees, report unknown and reject the effect rather than treating an earlier check as current.
The trust boundary remains the local owner; matching process or session identifiers do not attest another process running as the same OS user.
A disposable-file probe on the same filesystem as the current store returned `Operation not supported` for Linux `FS_IOC_ENABLE_VERITY`; kernel-enforced file verity is therefore not assumed for this host.

For the first isolated large-source attestation, qualify a shared archive lease keyed by the exact snapshot digest, acquired before the streaming read and held until the controller transaction commits or rolls back.
Every cooperating source importer, restore and garbage collector must acquire the corresponding exclusive lease before changing that snapshot or its referenced index facts; an unavailable lease fails promptly without an effect.
For operations touching multiple snapshots, acquire their distinct digest leases in a single deterministic order before mutation; unrelated snapshot imports and live prompt capture must not wait on a long verification.
All participants use a stable owner-controlled lock object for each digest and the same canonical store identity; while leases exist, store and lock-object replacement or deletion are forbidden by the store lifecycle.
Acquire archive leases before a controller write transaction; an inverse-order path must fail without waiting, and restore or store replacement must fence existing lease holders.
Store replacement uses a stable lifecycle admission barrier: prevent new lease creation and acquisition, drain all existing holders, replace the store, then reopen admission.
The stream validates the full snapshot digest and exact indexed event membership before the controller's immediate write transaction, retains the opened source identity, and rechecks its opened and named file metadata while holding the lease immediately before commit.
After authentication, check the exact actor and serialized request against an existing receipt before acquiring a lease or reading the archive; if absent, recheck for a same-key replay or conflict inside the committing transaction after verification.
The controller rechecks the authenticated commander and exact event content digest inside the transaction; identical committed requests remain replayable even when the archive or its lease is temporarily unavailable.
Recheck the authenticated credential at commit as well; the supported credential-management boundary must prevent a rotation between that check and commit, otherwise the result is unknown.
Bound concurrent verification work for the same snapshot and return a visible retryable busy result instead of starting redundant full reads.
Also budget verification concurrency and queue length across the store or host, so many different sources cannot starve prompt capture or unrelated import.
Use explicit work/time budgets and resumable verified progress for very large inputs rather than making a size ceiling permanent; budget exhaustion or cancellation means pending/unknown, not missing or invalid data.
Resume a partial verification only when its checkpoint is bound to the exact immutable source object and manifest and that object's immutability is maintained throughout the interruption; otherwise reverify the prefix or retain unknown.
This lease is advisory: an old writer or other same-user process that does not participate is not fenced, and metadata is not cryptographic process attestation.
Do not activate this path for live state until older writers and every other source mutator are demonstrably fenced or migrated; otherwise the previously capped path remains the only supported mutation.

## Migration and qualification

Backfill old snapshots by streaming and verifying each existing digest before recording immutable chunk references, with resumable progress and no deletion of the original.
Recheck the exact source, current commission and authorization at commit, and fence older writers before enabling any new source-admission policy.
Test changed old prefixes, truncation, duplicate and edited events, interrupted import, missing chunks, damaged old snapshots, competing backfills, lost receipts and concurrent ordinary workspace writes.
Include an incomplete trailing record that later completes and an oversized original message reconstructed exactly across pages.
Race replacement, modification, deletion, restore and selection changes after verification and before commit, and interrupt each publication/fsync/commit boundary.
Race two same-key requests and a same-key different actor or input, and retry a committed request after removing the source or holding its lease.
During the 78 MiB verification, observe same-snapshot and unrelated-session imports as well as prompt capture, including retry and eventual progress after the lease is released.
Exercise a credential change during verification, cancellation, repeated concurrent requests, replaced lock objects, restore and process restart, and verify no stale claimant can commit or prevent eventual retry.
Race new lease acquisition immediately before and after store-lifecycle admission closes, and exercise concurrent verification requests for different large snapshots.
Change, replace and delete a source between a saved verification checkpoint and its resume; no old prefix hash may be combined with an unverified new tail.
Compare cold, warm and repeated-append cost using the same representative long source: bytes read and written, retained logical and physical storage, peak memory, controller lock time and end-to-end latency.
Include the actual 78 MiB Main source on an isolated copy and record selected-lineage and internal-notification ambiguity; no new observation automatically authenticates a human.
Retain the old source and state until backup, rollback, prior-binary behavior and safe activation have been demonstrated.

The archives named above by file name and SHA-256 are not tracked in the repository.
Their bytes are kept in the workspace store under `evidence/repository/` and in repository history at commit `e2ca59733622c9b61dd480f772f0a606304be8d1`.
