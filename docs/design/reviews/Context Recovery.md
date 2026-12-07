Two independent reviews blocked reliance on the initial context-recovery hook as a source of current user intent.
The retrievable reviewed subject is [the frozen source snapshot](../evidence/2026-12-07-context-recovery-reviewed.tar), SHA-256 `f3266f3328c7aa6f5435bf0fb27068a51466467da7bc7d8d908ab60006973fb9`.
These original verdicts remain blocks; the changes below are parent dispositions, not a replacement review.

| Reviewer and lens | Original finding | Parent disposition |
|---|---|---|
| `/root/continuity_intent`, consumer intent; `/root/continuity_state`, storage and ordering | Captured input excluded by a prompt edit was reintroduced as an active instruction. | Act Before Ship: do not inject unmatched captured text; disclose uncertain membership and provide paginated read-only inspection. |
| Both reviews | User-role source records with harness or mixed provenance were labeled as operator speech. | Act Before Ship: reuse the existing provenance classifier, omit harness and mixed excerpts, and label unknown provenance without granting authority. |
| `/root/continuity_state` | The active source or its file identity could change during recovery. | Act Before Ship: check the source head before and after reading and compare opened and named file identity and metadata; a failed check reports unavailable rather than publishing that snapshot. |
| `/root/continuity_intent` | The last 12 inputs do not establish which older work is unfinished. | Valid but Defer: disclose the bound, preserve the entire input log in paginated reads, and use existing workspace and journal responsibilities for actual open-work reconstruction. This hook alone cannot qualify sustained operation. |
| `/root/continuity_intent` | Resume had no recovery hook; a clean checkout or `cargo clean` could remove the executable. | Act Before Ship: include resume and retain a separately installed hook binary under `.tools/bin`, refreshed by bootstrap and verification. A clean checkout still requires bootstrap and Codex hook trust. |

The original separate-session test observed manual compaction complete and the compact-matched hook run before the next model request; its marker was present in the hook output.
The initial test incorrectly waited for that hook before starting the next model request and reported a timeout as a compaction failure.
Neither observation establishes source-lineage membership, model comprehension, restored work status, sustained operation or production acceptance.

Both reviewers subsequently passed the bounded repair in [the frozen follow-up](../evidence/2026-12-07-context-recovery-followup.tar), SHA-256 `aa0498b81810381569a465a8d70eac93e323b7ba72e9444038ef9b2a6e543d99`.
The state review did not claim atomicity after the final check, and the intent review conditioned its pass on building and installing the reviewed binary before hook trust.
The intent reviewer also identified stale builds and oversized historical pages as remaining verifier questions.
The later wrapper reports an unavailable or stale binary, and later history commands bound both excerpt pages and individual text chunks; these are changes after the reviewed subject and need their own validation.

Both reviewers then blocked [the installation follow-up](../evidence/2026-12-07-context-recovery-install-review.tar), SHA-256 `1049d41c04051679accc66f05140938078b9ba7f6bc11bc93f2fddb852de87d7`.
The intent reviewer replaced its executable in a fixture and observed the wrapper execute that replacement while the source fingerprint still passed.
The state reviewer identified a competing-build ordering that could publish one executable with another generation's source fingerprint.
Act Before Ship: bind the executable digest to the source fingerprint, serialize builds and select an immutable generation with a single atomic pointer; the wrapper retains its selected generation through verification and execution.
The intent reviewer also noted that reconstructing an exceptionally long input through successive character-offset chunks repeatedly scans that input.
Valid but Defer: output is bounded and exact, but the cost is not yet measured at representative prompt sizes; benchmark before introducing a second storage layout.

Both reviewers passed those bounded generation-publication repairs in [the retained generation subject](../evidence/2026-12-07-context-recovery-generation-review.tar), SHA-256 `b7b7fbc75d59dbb46c24318d5978ca0682d023c8e27fea85f783a572d7238716`.
The state reviewer noted that two simultaneous same-source builds do not establish every cross-revision or noncooperating-writer ordering.
Both reviewers also identified that source edits make the reviewed wrapper stop capturing prompts until rebuild.
Act Before Ship for continuous development: keep capturing with the last verified executable when only sources are stale and report the stale state.
The first repair withheld recovery output in that condition; the state reviewer found that this leaves automatic compaction during development without model-visible recovery.
The subsequent repair preserves the last verified recovery output, labels its build as stale in model context, and reports the stale state separately.

Both reviewers passed [the stale-capture subject](../evidence/2026-12-07-context-recovery-stale-capture.tar), SHA-256 `a515945882e9c1128d140b182e0e84746ece4213140f1baf791f1ae9765104d1`, for its limited prompt-capture boundary.
The state reviewer blocked claiming automatic recovery while that subject withheld stale output.
Both reviewers then passed the compatible-v1 recovery boundary in [the stale-recovery subject](../evidence/2026-12-07-context-recovery-stale-restore.tar), SHA-256 `5f5811e09f99f1ff6b832ae2b59acbcbf4fd804ab8edc30125fd2aeb173e0316`.
The intent reviewer requested the supported-version qualification and a missing-protocol fixture; the parent added both without changing the reviewed protocol.
These passes do not establish model comprehension, complete unfinished-work reconstruction, arbitrary interruption recovery or sustained operation.

Both reviewers passed [the bounded v2 context aid](../evidence/2026-12-07-context-recovery-v2-review.tar), SHA-256 `5b949f48f0679f91065e33e3527669c11dd75fa46f203688ffa90bc1dcee2d8d`.
It labels native user provenance separately from human authorship and rejects incompatible stale protocol versions.
The wrapper itself resolves its root from its own path; the checkout's hook entry still uses Git and is not qualified for an unrelated or nested repository.
