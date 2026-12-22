A positive judge result could be suppressed for “Please transfer the project from Bob to Alice” when the only open card requested the opposite transfer and its grounds exceeded 400 bytes. Given that card and an incomplete judge input, Stop must block the reversed instruction. The reported Stop integration test reproduced the failure before repair: the output had no `decision: block` despite a 0.99 mock result.

The judge is the producer of the positive signal. The final consumer in `delivery/action.rs` suppressed it when `all_covered` returned true on incomplete input. That path used `matches_view`, whose unordered token set treats reversed participants as identical. The missing invariant was that a heuristic candidate ranking cannot itself establish action coverage. `all_covered` now requires whole body or step text equality after case and whitespace normalization, and the outage fallback uses the same stricter coverage. The integration test exercises the signal through Stop, while the existing matching-card test checks a positive result for the same text. This is textual correspondence, not a proof of semantic equivalence; paraphrases can cause conservative blocks and a misleading or contradictory card can still defeat textual correspondence.

Detection gap: previous incomplete-board tests used unrelated cards, not the same words with reversed roles. The new Stop test reproduces the reported case; the outage test checks reversed roles and quoted or negated context. Same layer: the outage path shared the heuristic and is repaired. Abstraction above: the Stop hook consumes the result and is exercised in the integration test. Specialization below: token overlap remains a ranking heuristic, not a coverage proof. Mental-model siblings: arbitrary semantic equivalence remains unproven; the remote judge and text correspondence do not prove intent for contradictory cards. This is an intentional limit rather than a claim of general semantic verification. The repair merits independent critique; the two design reviewers identified substring and outage risks. Delivered-result review remains subject to the two-round cap for this task.

The [landing review lens](<../../../crates/ac-cli/src/workspace/landing/Landing Review Lens.md>) defines the consumer-boundary checks used for this repair.

## Repeated Stop with no decision

With three prior blocks for an uncovered action, the fourth Claude Stop returned only “Stop limit reached.” The mock had supplied 0.9. The hook counted failed attempts and converted the fourth positive verdict into a warning. Its regression test expected that warning, so it certified the loss. A second path in the controller skipped judgment while replies were due. The reply budget could then release the same action. The missing invariant was that a known uncovered action must reach the provider as a block regardless of either retry count.

The controller checks actions even during reply debt, and a required action is never turned into a warning by a retry count.

## A block that could not be cleared

On Claude, rewording or withdrawing a request did not clear the block. The CLI records the hook's answer as a user row with `isMeta`, the adapter dropped that row as text no person wrote, and the turn reader joined the rejected text to every retry. Codex marks its row with harness provenance and lost it the same way. Both row shapes were read from real transcripts, and `action_turn.rs` replays them through the installed hook command.

The adapters now attach the hook's answer to the assistant text that follows it. The reader starts again only after this check's own answer: a Stop sent back because the controller timed out has not judged the request, so its text is kept. The retry count and the fixed withdrawal sentence are gone. The hook remembers which text was rejected, which bounds repeated requests without blocking new text.

These tests exercise hook output with a mock judge. They do not establish live classifier accuracy or that a disabled or timed-out hook runs.
