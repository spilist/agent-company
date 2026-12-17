Two independent contexts reviewed the local Codex delivery implementation before installation.
Both passed source readiness while explicitly leaving CI, cutover and installed receipt observations to the [qualification record](<../Workspace Delivery Qualification.md>).

## Direct-start correction

Fresh-Eye Satisfaction: parent-delegated.
Fresh contexts `/root/direct_start_state` and `/root/direct_start_intent` passed specification `b5130d8a884cbc29daf59228c90a48dc1b2dd2fc` and bounded implementation follow-ups on `d762e70b4782c562759aff4c98edebfbea68fce1`.
The state lens required actual claim-boundary enforcement beyond the four-value Lean proof; the parent treated this as Act Before Ship and the process fixtures now retain nonidle input, require direct-start identity, and preserve uncertainty after rejection or a lost response.
The intent lens requested the stronger criterion of connector delivery with no parent wake or steering after fresh input; the parent classified it Bundle Anyway and updated the owning contract.
Both implementation passes inspected the three correspondence and eight process-test results, and excluded live installed acceptance, provider internals and broader lifecycle claims.
Installed source `ab8e9f6` differs only by moving the new availability test after existing cases, preserving the reviewed runtime and exact prior independent-comparison bodies.
The [qualification record](<../Workspace Delivery Qualification.md#direct-start-correction>) and its retained evidence own the subsequent installed result.
Both bounded outcome follow-ups passed the specific installed criterion at `ab8e9f66b740725f5fc5aafc56b9c50a2ea24716`: fresh input, the same receiver, actual read and acknowledgement, and a useful workspace reply.
The state reviewer independently compared previous delivery records and projected objects, including the unresolved submitted attempt, and requested indexing the retained preservation baselines; the parent classified that addition Bundle Anyway.
The intent reviewer verified all 23 final artifact hashes and resolved the input-creation provenance question from the retained tool record and timestamped connector journal: connector startup preceded the new message, and later parent calls only observed.
The reviewed evidence index has SHA-256 `a0777375feefb173b39c9fa80132f8164040ae4bf354ee157dd678dc679cf45d`.
The state pass excludes a complete SQL-cell audit, while the intent pass excludes detailed preservation-baseline contents; both exclude provider internals, successor takeover, sustained autonomy, SSH integration and human acceptance.

## Reviewed subject

The retrievable subject is commit `ebe3a772fa1d7947c232644ccc1a18750da0701b`, compared with base `622f29a00c8da8b31b5803481dba00b3b7c218e0`.
The choice was whether to ship the implemented notification, read and authenticated receipt boundary for one enrolled, already-running local Codex session.
Claude production delivery, SSH, scheduling, main lifecycle and legacy retirement were excluded.
The earlier [specification review](<Workspace Delivery Specification.md>) retains its original blocks and repaired passes.

Fresh-Eye Satisfaction: parent-delegated.
The parent received and read both complete results.

| Context and lens | Original verdict | Independent evidence and limits |
|---|---|---|
| `/root/delivery_impl_intent`, context `01a24668-32fc-72c2-9427-0859d7f0ac4e`; consumer outcome, setup, browser and evidence precision | pass for source readiness | Verified the retained transcript digest and two separate read/ack sequences; inspected mobile evidence and CLI setup. Exhaustive formal audit, fresh browser execution, migration replay and production installation were unread or unqualified. |
| `/root/delivery_impl_state`, context `01a24668-5f8d-7a31-8cd4-24cb0bc2baa5`; ownership, failure ordering, identity, retry and preservation | pass for source readiness | Independently passed two differential and seven HTTP/process tests; inspected fact-mutation failures; verified transcript identity and all 15 original tables/60 files across schema 4, 5 and restored 4. Full suite/browser/model mutation repetition, old-release startup, CI and production installation were not independently executed. |

Both reviewers accepted the narrow Nose test-family exception because it retains independent construction of unrelated formal fact sets without suppressing production duplication.
Their verdicts establish source readiness for the named scope, not human acceptance or installed delivery.

## Disposition

| Finding | Parent disposition | Result |
|---|---|---|
| Intent F1: the screenshot claim says “exact batch,” while the browser shows its count and digest rather than selected message IDs | Bundle Anyway | Correct the qualification wording to “batch identity.” The read command already exposes the selected messages; expanding the browser disclosure is unnecessary for the stated outcome. |

The wording correction does not change runtime behavior or reopen either source verdict.
Installation and current-revision CI remain separately required observations, not inferred from these passes.

## Observing a refused retry

At `dcf6590e`, [the delivery test](../../../crates/ac-cli/src/workspace/command_test/delivery.rs) failed at line 324 with one attempt where it expected none.
The stand records a post before writing its HTTP response (lines 162–170).
Even after that write, the client can still be between claiming the message and handling the refusal in [the store](../../../crates/ac-cli/src/workspace/delivery/store.rs) (lines 444–464).
Only the [undo transaction](../../../crates/ac-cli/src/workspace/delivery/store/undo.rs) restores acknowledgements and removes the claim together.

Two distinct refused posts establish a retry.
The test must then observe an empty attempts array and check pending input and acknowledgements in that same snapshot.
It uses the existing bounded wait as in the amendment and relief cases.
The successful post follows a committed claim, and the reminder case checks the outgoing request, so neither depends on observing rollback.

In a scratch checkout with a temporary home and a path restricted to Cargo and system tools, delaying the second refusal by 350 ms after releasing the stand lock reproduced the assertion.
The same stimulus passed with the new wait.
Making undo fail after the first refusal and shortening only the scratch rollback watchdog to four seconds produced the expected timeout.
This demonstrates the ordering gap without establishing the precise scheduling of the original failure or any failure on a live pane.
