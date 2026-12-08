Two independent reviews blocked the initial session-recovery specification (`2026-12-07-session-recovery-spec-review.tar`), SHA-256 `06b07874f224abd7aabd19b50c8f0e57367f64a80754b95d125b15b913b0f280`.
The original verdicts remain blocks until a retrievable revised specification and bounded follow-up resolve their findings.

| Lens | Finding | Disposition |
|---|---|---|
| Both reviews | Filtering by current session hides predecessor effects, old sorties and tasks where Main is the consumer. | Act Before Ship: define predecessor and consumer coverage, preserve uncertain effects, and mark incomplete coverage unknown. |
| Consumer intent | Resume plus a hook pointer does not start a model turn when no unread batch exists. | Act Before Ship for autonomous recovery: specify the owner, persisted identity and no-duplicate trigger; a next-natural-turn observation alone cannot qualify autonomous recovery. |
| Both reviews | Registered provider identity does not establish current active Main commission or future authority. | Act Before Ship: require visible current binding, generation and revocation, and check current authority and basis for every subsequent effect. |
| State and ordering | No receipt or an unresolved native effect could be mistaken for permission to repeat work. | Act Before Ship: retain reconciliation-required states and test accepted effects followed by lost receipt and restart without repeating the effect. |
| State and ordering | The existing wrapper assumes a Git working directory; an absolute path alone does not fix a non-repository Main session. | Act Before Ship: resolve the root independently, verify actual non-repository hook discovery and trust, and retain activation and rollback evidence. |
| Both reviews | Bounded display after a full workspace snapshot does not bound controller or transport cost. | Act Before Ship for an efficient claim: specify a bounded owner projection or qualify representative history cost and limit failures as unknown. |
| State and identity | Hook JSON and arguments do not authenticate a native process; credentials are sent before a response can verify identity. | Act Before Ship: use owner-controlled endpoints, describe same-user trust honestly, and avoid treating matching identifiers as process attestation. |

The intent reviewer also observed that the live full workspace had 16 delivery attempts while Main's filtered inbox had 11.
The five omitted attempts were four received and one stale, so that observation establishes filtering but does not establish a lost outstanding delivery.
Neither review changed live state or assessed model comprehension, deployed activation or human acceptance.

The intent reviewer also blocked the revised controlled-start subject (`2026-12-07-session-recovery-spec2-review.tar`), SHA-256 `82ccb7e27e6a6aa4adc4f256e81b2df394ab2b06980c872521bb233b3431baa8`.
The revision substantially addressed the original coverage, authority and bounded-query concerns but left an uncertain-resume-before-first-wake ordering, a bind/send race, internal-wake attribution and a human-visible uncertainty check unspecified.
Act Before Ship: retain separate resume and wake attempts, prevent wake while prior effects are unresolved, serialize all bind paths with send claims, preserve provenance as unknown until exact identity and content are reconciled, and expose recovery uncertainty in existing workspace views.
The state follow-up additionally identified an ordinary-comment versus recovery-wake send race and preservation of existing hook and provider configuration.
Act Before Ship: share a controller-owned per-provider lane, retain each independent input, and reject activation when a non-destructive configuration merge cannot be established.

The later state review (`2026-12-07-session-recovery-final-review.tar`), SHA-256 `e7a0005dd8bf273043bff606af5a6f56478444bc6bb15192617c473336583e71`, passed the migration-authority repair for specification work, while deferring implementation and live activation.
Existing grants and commissions with unknown or contradicted sources must be quarantined for future source-dependent effects, without deleting their history.
The intent review found that the actual active Main commission cites a native user-role source, so this migration can affect the running Main unless that exact source and its authority are classified before activation.

The transition review (`2026-12-07-session-recovery-transition-review.tar`), SHA-256 `d80ac7182874d12a9b3d1798dcbc3c81fa60a4413dd9b5704a5d5ade0073acca`, blocked an inventory-to-fence race and identified inconsistent exclusion versus atomic-idle alternatives.
Act Before Ship: revalidate against current authority and source revisions after fencing and draining old writers, classify changed or new entries, and withhold activation until current; specify and test the two sufficient native ordering alternatives consistently.
The state reviewer passed the narrowly scoped inventory-race repair and the intent reviewer passed the exclusion-alternative repair in the follow-up subject (`2026-12-07-session-recovery-transition-v2.tar`), SHA-256 `69de72c8570192195d78e1517f9b73c9d4d69f8837608768cd7e2ac504ecf982`.
These are specification reviews, not production approval or evidence that the provider supports automatic wake.

Two independent reviewers blocked the initial source-attestation implementation (`2026-12-07-source-attestation-review.tar.gz`, SHA-256 `2e6c0f0bd6f1286a80953f92cdc03bad9ced2e62e6c021c0f6c25b26fcc4328f`), whose uncompressed archive SHA-256 is `de4cb292ac1ba1a497fa8f87bcb41dd5a404f9b4a1455ae3774528fd0573a068`.
They found unbounded whole-history work inside the controller write transaction, missing authenticated observation retrieval, and insufficient native archive tests.
One read-only observation against the actual Main's 78 MiB preserved snapshot took 3.86 seconds and 99,672 KiB maximum RSS for the original implementation; it is one measurement, not a benchmark.
Act Before Ship: replace whole-history reads with bounded source and event work, expose exact-ID evidence to the authenticated commander, and test a real imported Codex source.

Both reviewers blocked the first repair (`2026-12-07-source-attestation-v2.tar.gz`, SHA-256 `fd8b7f764ee3c556907ec4bab7ceef7ddb4f69c69df5faf7207fa8586a6daa57`), uncompressed SHA-256 `ce3322a38bfc3e83bf7fe8f460cc1f24130f4d9b4d6fe700926f66c27c563e33`, because an event repeated across arbitrarily many snapshots could still cause an unbounded occurrence scan.
They passed the narrowly scoped bounded-occurrence repair (`2026-12-07-source-attestation-v3.tar.gz`, SHA-256 `8fd0c21509b0d71c81b892ac255027912abe02fe700666c0fff7f0e8513bff8a`), uncompressed SHA-256 `80003f636871b2de1c3afe7dda44ac6836529444b044a8ebd28a3e83c24a175f`, under the ordinary indexed schema, while noting that the test is sequential and that strict work bounds require forcing the index.
Act Before Ship: force the existing index and fail if it is unavailable; retain unknown when the source is beyond the first 33 occurrences.
The 8 MiB snapshot limit intentionally rejects the actual Main source; a bounded-memory large-source verifier, migration and rollback qualification, source enforcement and live activation remain required.
Both follow-up reviewers passed the forced-index repair in v4 (`2026-12-07-source-attestation-v4.tar.gz`, SHA-256 `758df7e8a5a5412d31a10769544c270d82599d3ed2c2ea09215bcc77dd11a6e2`), uncompressed SHA-256 `4c24e258a9ea5a8cc84a86f7fafa00bca1929e149b7229f02f0808e27e840b07`, for normally imported archives, while noting that SQLite could materialize malformed oversized values while measuring them.
Act Before Ship: use `octet_length` on stored text, retain the candidate-size cap and exercise a malformed oversized candidate.
Both reviewers passed that narrow repair in v5 (`2026-12-07-source-attestation-v5.tar.gz`, SHA-256 `496a2793323b1d942971d7e2e4b85624399667180fb68474011ff79f9b156756`), uncompressed SHA-256 `19ecd6e9fcb5f56c525ea7776887f2ea759ceb0a75c37df597bd82e5d8734110`; its fixture establishes behavior rather than a measured peak-memory bound.

The archives named above by file name and SHA-256 are not tracked in the repository.
Their bytes are kept in the workspace store under `evidence/repository/` and in repository history at commit `e2ca59733622c9b61dd480f772f0a606304be8d1`.
