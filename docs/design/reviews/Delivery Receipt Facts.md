The delivery receipt condition now has a Lean fact definition and a generated correspondence check against the real stored-record query.
The [delivery contract](<../../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md#main-handoff>) owns handoff selection; the [verification prompt](<../../Lean and TLA+ Verification Prompt.md#connect-the-proof-to-observed-defects>) names the delivery backlog defect.

## Claim and owner

`crates/ac-cli/src/journal/spec/Delivery/Receipt.lean` defines `StoredReceipt` and `receiptEvidence`.
The list-level theorem `receipt_evidence_iff` says the fact holds exactly when some stored row is received, using the existing `received` definition from `Delivery/Recipient.lean`.
The same file exposes `receiptModule` with generated `Translate.Cases` rows; no production Rust is emitted from it.
The journal spec command `receipt-cases` prints those rows.

`crates/ac-cli/src/workspace/delivery/receipt_facts.rs` is a test-only consumer.
It reads the Lean rows through `test_lean::evaluate_args`, takes suppression directly from the Lean result, and materializes each case into a full-schema in-memory store created by `journal::store::begin`.
The fixture inserts raw `workspace_requests`, `workspace_acknowledgements`, `workspace_deliveries`, tasks, threads, comments, questions and answers over three prior main tenures and a current main.
For every case it runs production `rules`, `prior::refresh` and the `UNREAD` query through `store::receipt_fact_selected_ids`, then checks the actual selected set is empty exactly when Lean says receipt evidence suppresses the candidate.
A single-row case also checks the intended `prior_main.evidence` classification (and absence for ignored rows) so a fixture cannot pass by classifying the wrong kind.

## Generated coverage and mutations

The stored kinds are `ignoredDigest`, `ignoredIdentity`, `ignoredTenure`, `receiverAck`, `acknowledged`, `hook`, `seen` and `sent`; `receiverAck` is route-dependent (rejected by the main-route filter, admitted as an acknowledgement on an off-main answer route).
The list sampler produces 137 lists over eight kinds, and the route Bool gives 274 cases.
The original defect was reproduced and the connected check failed:

| Mutation | Failure observed |
|---|---|
| Remove `AND received(c.route_role IS 'main',p.evidence)` from `selection.rs` | `follows_main=false, rows=["sent"]` expected suppression false but selected set was empty |
| Replace prior `ORDER BY received(route_role IS 'main',kind),sequence` with `ORDER BY sequence` | `follows_main=false, rows=["acknowledged","sent"]` was suppressed |
| Remove the route `CASE ... END` filter in `prior.rs` | single-row main `receiver_ack` was classified `acknowledged` |
| Force observed false in `prior.rs` (`seen_at IS NOT NULL` to `0`) | single-row `seen` was classified `sent` |

Each mutation was restored after observing the failure; the original code passes all 274 cases.

## Proof boundary

Entered the connected check: the list-level receipt fact decision in `receiptEvidence` and `receipt_evidence_iff`, all generated combinations of the eight stored row kinds and both routes, and execution through the real `prior::refresh` plus `UNREAD` selection for the current main.
The raw-row fixture adapter is checked correspondence, not a Lean theorem.
Still outside the proof: SQLite execution and query planner, JSON schema validity and full row identity projection beyond the tested failures, multiple-main tenure ordering and assignment/return generation arithmetic beyond the fixed fixture tenures, notice/review/unread fact computations, real HTTP/overlord delivery, and the displayed `prior_main.evidence` string across equal-received ties (only the suppression Boolean is asserted for multi-row cases).

## Deletion decision

The handwritten process test `delivery_backlog::handoff_counts_an_answer_only_when_main_duty_received_its_current_text` stays unchanged.
Its assertions cover faults the single-tenure generated cases do not: old-main tenure boundaries (hand acknowledgement and seen rows at bind and revoke sequences), route proof for an unlogged old attempt (`old-seen`), assignment moves (`to-a`, `to-c`), a third main with a later unobserved send (`unseen-by-e`), return-to-main generation reset, and the real CLI/server store path.
The generated check's unique fault is exhaustive kind/ignored-kind/order combinations over raw stored records; the retained test's unique faults remain tenure, movement, return and integration ordering, so no assertion was removed.

## Cost

Before the change on HEAD `f17b5708`, the focused translation sample comparison took 9.79 s of test body time (49.71 s including Cargo startup and compile), and the shared `ac-verify` record for that tree was 383015 ms.
After the change, the existing translation comparison remained 9.76 s of test body time and the new receipt correspondence took 2.58 s of test body time (3.14 s including runner).
The full `cargo xtask verify` run on the final committed candidate and the warm Lean build are reported with the task evidence; no production code path was changed.
