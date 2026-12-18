Two independent reviews blocked reliance on the initial context-recovery hook as a source of current user intent.
The retrievable reviewed subject is the frozen source snapshot (`2026-12-07-context-recovery-reviewed.tar`), SHA-256 `f3266f3328c7aa6f5435bf0fb27068a51466467da7bc7d8d908ab60006973fb9`.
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

Both reviewers subsequently passed the bounded repair in the frozen follow-up (`2026-12-07-context-recovery-followup.tar`), SHA-256 `aa0498b81810381569a465a8d70eac93e323b7ba72e9444038ef9b2a6e543d99`.
The state review did not claim atomicity after the final check, and the intent review conditioned its pass on building and installing the reviewed binary before hook trust.
The intent reviewer also identified stale builds and oversized historical pages as remaining verifier questions.
The later wrapper reports an unavailable or stale binary, and later history commands bound both excerpt pages and individual text chunks; these are changes after the reviewed subject and need their own validation.

Both reviewers then blocked the installation follow-up (`2026-12-07-context-recovery-install-review.tar`), SHA-256 `1049d41c04051679accc66f05140938078b9ba7f6bc11bc93f2fddb852de87d7`.
The intent reviewer replaced its executable in a fixture and observed the wrapper execute that replacement while the source fingerprint still passed.
The state reviewer identified a competing-build ordering that could publish one executable with another generation's source fingerprint.
Act Before Ship: bind the executable digest to the source fingerprint, serialize builds and select an immutable generation with a single atomic pointer; the wrapper retains its selected generation through verification and execution.
The intent reviewer also noted that reconstructing an exceptionally long input through successive character-offset chunks repeatedly scans that input.
Valid but Defer: output is bounded and exact, but the cost is not yet measured at representative prompt sizes; benchmark before introducing a second storage layout.

Both reviewers passed those bounded generation-publication repairs in the retained generation subject (`2026-12-07-context-recovery-generation-review.tar`), SHA-256 `b7b7fbc75d59dbb46c24318d5978ca0682d023c8e27fea85f783a572d7238716`.
The state reviewer noted that two simultaneous same-source builds do not establish every cross-revision or noncooperating-writer ordering.
Both reviewers also identified that source edits make the reviewed wrapper stop capturing prompts until rebuild.
Act Before Ship for continuous development: keep capturing with the last verified executable when only sources are stale and report the stale state.
The first repair withheld recovery output in that condition; the state reviewer found that this leaves automatic compaction during development without model-visible recovery.
The subsequent repair preserves the last verified recovery output, labels its build as stale in model context, and reports the stale state separately.

Both reviewers passed the stale-capture subject (`2026-12-07-context-recovery-stale-capture.tar`), SHA-256 `a515945882e9c1128d140b182e0e84746ece4213140f1baf791f1ae9765104d1`, for its limited prompt-capture boundary.
The state reviewer blocked claiming automatic recovery while that subject withheld stale output.
Both reviewers then passed the compatible-v1 recovery boundary in the stale-recovery subject (`2026-12-07-context-recovery-stale-restore.tar`), SHA-256 `5f5811e09f99f1ff6b832ae2b59acbcbf4fd804ab8edc30125fd2aeb173e0316`.
The intent reviewer requested the supported-version qualification and a missing-protocol fixture; the parent added both without changing the reviewed protocol.
These passes do not establish model comprehension, complete unfinished-work reconstruction, arbitrary interruption recovery or sustained operation.

Both reviewers passed the bounded v2 context aid (`2026-12-07-context-recovery-v2-review.tar`), SHA-256 `5b949f48f0679f91065e33e3527669c11dd75fa46f203688ffa90bc1dcee2d8d`.
It labels native user provenance separately from human authorship and rejects incompatible stale protocol versions.
The wrapper itself resolves its root from its own path; the checkout's hook entry still uses Git and is not qualified for an unrelated or nested repository.

## Cross-provider handoff

Two fresh read-only reviewers examined commit `ce15315`, which generalized the hook to Claude Code and added new-session handoff.
Fresh-Eye Satisfaction: parent-delegated for both; neither ran the test suite, and neither drove an interactive session of either CLI.

The intent and first-use reviewer blocked narrowly: nothing unsafe, but the first real handoff in this checkout delivered only a count of sessions with an unknown checkout, although Codex's thread state records the working directory of those sessions.
Act Before Ship: at a new session, rows without a checkout take it from Codex's thread state; the repaired hook then offered the actual preceding Codex session from the real store.
It also found that the emitted text did not say the predecessor is chosen by capture order, while 13 of the 14 earlier sessions were headless probes.
Act Before Ship: the text now states that limit and points to the listed earlier sessions; preferring a person-driven session is Valid but Defer, because Codex exposes no such signal at capture and the roadmap owns predecessor selection.
Bundle Anyway: the directive to use the predecessor now applies when the request continues earlier work, which also covers a deliberate clear and an old predecessor.
Valid but Defer: an interactive round trip in this checkout, including persisted Codex trust of the changed definition, needs the person at both terminals; the roadmap names it as the next observation.
The reviewer did not read the earlier review history, the Codex origin classifier, or the state and failure orderings.

The state and failure-ordering reviewer passed, after exercising the candidate and two retained earlier generations against a throwaway store: in-place upgrade, 60 concurrent mixed writers per round, the compaction boundary walk and reads of a transcript under append all held.
Its findings and dispositions:

- A hook error on Codex still blocked the prompt, on a surface this change widened. Act Before Ship: both providers now report the failure and let the input proceed, and an upgraded store is opened without a write transaction.
- Claude rows carrying subagent task notifications were emitted as source inputs. Act Before Ship: rows whose prompt source is the system are excluded.
- The fullest handoff exceeded 10,000 characters, which Claude Code may replace with a file preview. Act Before Ship: shorter excerpts, with a test bounding the fullest case below 9,000 characters.
- A stored source path was opened without checking its type, and one malformed line discarded the whole tail. Bundle Anyway: only a regular file is read and unparseable lines are skipped.
- The unknown-checkout line never disappeared. Act Before Ship: it appears only when no predecessor is found.
- A stale checkout whose last build speaks protocol 2 stops Codex capture until rebuilt. Over-Worry: the wrapper already reports it with the rebuild command, and a second protocol path would need its own qualification.
- An observed path is printed without escaping. Over-Worry: the path comes from the provider's own state.

That reviewer did not read the document changes, real Codex rollouts, or a rewound Claude transcript; the rewind path rests on its unit test.
The repairs were not sent for another review: each follows the reviewer's stated smallest change and is covered by the hook tests and repository verification.

After the person trusted the changed Codex definition, the deferred predecessor finding was reopened on new evidence: Codex's thread state does record whether a thread came from the terminal client, exec or a subagent.
The hook now prefers the latest session whose provider records interactive use and states the rule it applied; this follow-up, the observed source length and the generation retention bound were verified by tests and the real store, without another independent review.

## Predecessor selection and Claude archive

Two further fresh read-only reviewers examined commits `97b9fd4` and `a9cd7d6`.
Fresh-Eye Satisfaction: parent-delegated for both.

The selection reviewer passed `97b9fd4` after re-implementing the classifier over about 19,700 real Claude transcripts and exercising the deletion line in a fixture.

- Two long interactive transcripts were classed unknown because only notifications followed the last prompt within the tail. Act Before Ship: a terminal entry point or human-origin row anywhere in the tail now shows interactive use, and a changed read is retried once.
- Deletion could remove the generation selected until that build. Act Before Ship: the predecessor is kept, only directories are matched, and a failed removal no longer fails the build.
- The test lacked a Claude interactive case. Bundle Anyway: added. A committed test of the deletion line is Valid but Defer, since the build script needs a compiler run; it was exercised by hand in dated fixtures.
- An interactive session older than 12 captured sessions is not found, and the worst start cost was 1.30 s. Valid but Defer: the text states the bound; revisit when a real checkout shows it.
- A Codex terminal thread can be driven by automation. Over-Worry for now: the contract and emitted text already say the record is not proof of a person.

The evidence reviewer blocked `a9cd7d6` after running the adapter on a real 1.39 GB transcript: 186 rows written by older CLI versions without any marker were received as citable user events.

- Act Before Ship: the adapter and the hook's reader now receive only rows marked as submitted prompts, so two human-origin command rows without the mark are also left in the source.
  Reversed on 2026-12-18 for those rows alone: every user row with its own human origin and no prompt source in the local logs, three in all, is a skill a person invoked by slash command, so that origin now counts as the mark; built-in command rows carry no origin and stay unread.
- The test encoded the gap. Act Before Ship: it now holds unmarked interrupt and command rows and asserts journal citation.
- Unknown-origin prompts were admissible as a person's source. Act Before Ship for Claude Code events: journal admission requires user origin for them; the Codex migration remains with the session-recovery design.
- The attestation path cannot read a Claude snapshot. Valid but Defer: it fails closed, and the contract states it.
- Synthetic API-error rows were received as assistant messages. Bundle Anyway: excluded.
- Codex error text changed without a test. Over-Worry: nothing matches the old text.

That reviewer did not read the store internals, lineage, views or the older half of the transcripts; image and mixed tool-result rows were absent from its sample.
The repairs were verified by tests and repository verification, without another independent review.

The archives named above by file name and SHA-256 are not tracked in the repository.
Their bytes are kept in the workspace store under `evidence/repository/` and in repository history at commit `e2ca59733622c9b61dd480f772f0a606304be8d1`.
