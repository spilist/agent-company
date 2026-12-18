Independent review of [work slots](<../../../crates/ac-cli/src/slots/Slot Contract.md>) at their shipment boundary.

## Work slots

Two fresh read-only reviewers examined commit `29426f5` inside a claimed slot; the consumer reviewer blocked on two findings and the model reviewer required one repair or a stated assumption.
Fresh-Eye Satisfaction: parent-delegated for both.

The model reviewer ran TLC on a copy of the model and on a copy with an added action; the consumer reviewer ran the built executable against throwaway repositories.

- A claim emptied the slot before it changed the record, so a claim that failed midway left the lapsed holder's token working over emptied content; the model made a claim one step and could not see it. Act Before Ship: the record changes first and a failed preparation frees the slot; the model claims in two steps with failure and disappearance between them, and an action that empties before recording fails it.
- A repository that was moved or deleted made its slot unusable for every later claim. Act Before Ship: a worktree that Git cannot read is recreated, and `--discard` asks Git nothing; a process test moves the repository.
- A lapsed slot that moved to another repository destroyed commits on no branch, and the contract said the reflog kept them. Act Before Ship: a lapsed claim's unreferenced commits are kept under `refs/ac-slot/N`, with a process test, and the contract says what replaces them.
- The holder could not know the deadline that the model says it obeys. Act Before Ship: claim, renew and list return the deadline, and the model checks that a holder's belief is never later than the record.
- Renewing could shorten a claim. Act Before Ship: the renewed deadline is defined in Lean and never earlier.
- No theorem covered a free slot receiving a current token, and the preference of `choose` rested on five examples. Act Before Ship: both are general theorems.
- The model's lapse was written by hand beside the Lean definition. Act Before Ship: the lapse and renewal tables that TLC uses are generated from Lean.
- A theorem's name claimed more than release. Bundle Anyway: renamed.
- `step` was used only to refuse. Bundle Anyway: its result now decides whether the slot stays held.
- A nested repository survived reuse and blocked the next release. Act Before Ship: reuse removes it, with a process test.
- An unfinished rebase or merge survived reuse. Bundle Anyway: reuse removes the unfinished state.
- A lost token blocked a slot until it lapsed. Bundle Anyway: `list` shows the token.
- A damaged record failed every command without naming the file. Bundle Anyway: the message names it and the remedy, and the record is synced before it replaces the old one.
- The same-repository preference, a failed preparation, malformed tokens and the hour limit were untested. Act Before Ship: process tests cover each.
- Development said the slot count bounds working copies under a rule about self-enforced bounds, while ignored files grow per slot. Act Before Ship: both documents say that ignored files are unbounded and how to drop them.
- A helper for TLA+ Booleans was copied a fourth time. Bundle Anyway: the slot model uses the existing one; the remaining copies are part of the follow-up on duplication in the Lean sources.
- The emitted Rust bodies of `choose`, `lapsed`, `renewed` and the range checks are text that only a differential test covers. Valid but Defer: owned by the follow-up that reduces differential tests to one table printer and tries proof of the Rust bodies.
- Owner validity, token parsing and growing the record to the slot count are decided in Rust. Over-Worry: they parse input and hold no rule another component decides.
- A stale index lock fails a claim with Git's own message. Over-Worry: the message is actionable.
- Submodule contents are neither saved nor reset. Valid but Defer: no repository here has one; the help text says submodules are not set up.
- `list` rewrites the record. Over-Worry.

The repairs after the review were not reviewed again.
The deadline, renewal and takeover of a lapsed claim that several of these repairs served were later [removed](<../Slots Less.md>).

## Configured capacity

Can an idle worker take a candidate when the configured limit drops?
With the first of five slots held and the limit lowered to one, `ac workspace look` still reported four openings.
The list keeps the full history so owners can release slots above the limit.
The [claim, seat and CLI](../../../crates/ac-cli/src/slots/mod.rs) now count the same configured positions, including any positions the inventory has yet to create.
The number describes the caller's configuration at the time of the read.
Another process can have a different limit.

The [existing process check](../../../crates/ac-cli/src/workspace/command_test/idle_offer_test.rs) follows one independent task through the reduction to zero openings, restoration to four and a damaged local inventory.
It detects counting the historical tail, withholding every candidate and losing the unknown state.
A separate replay released slot one while two was held, lowered the limit to one and confirmed the second owner stayed visible and could release.
[The proof](../../../crates/ac-cli/src/slots/spec/Slots.lean) relates the vacancy count and the note to the initial choice for any mask.
Changing the cutoff from zero to one fails the proof.
The process check covers the configuration and file reads that supply the mask.
