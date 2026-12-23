Use this prompt when designing a feature, changing a protocol or deciding which tests to delete.
Copy the whole file into a design review and supply the user outcome, the implementation revision and the tests under consideration.

## Start with a claim someone can disprove

Describe what the user must observe and give one failure that could still produce a green build.
Trace the request from input through storage, retries, external effects and the result a second session sees.
Name the component that decides each step and the component that performs it.
State what is unknown and what would resolve it.

Give each rule one executable definition.
Generate the implementation, reference tables and examples from it where practical.
Derive documentation from the same source or link each claim to its precise definition and assumptions.
Keep the human statement of intent independently reviewable so a mistaken rule cannot validate itself.
Make stale generated output fail the build.

## Divide the proof obligations

| Question | Evidence to produce | Limit to state |
| --- | --- | --- |
| Which inputs permit this action? | A Lean 4 definition and an equivalence theorem over all valid inputs | How raw inputs become typed values |
| Which event orders are safe? | A TLA+ initial state, next-state relation and safety invariants | Which crashes, retries and other actors are modeled |
| Who eventually makes progress? | A temporal property with explicit scheduling and environment assumptions | Which runs fairness excludes |
| Does the shipped program follow those rules? | A refinement argument, generated code or a checked correspondence at the adapter | Remaining handwritten translations and runtime assumptions |
| What does the user actually receive? | The smallest real execution that can falsify an uncovered assumption | Platform, revision and observable effect |

A closed inductive type excludes other constructors inside Lean.
Malformed bytes can still reach a decoder.
An unproved proposition remains open.
Report a TLC model check with its constants, bounds, constraints and checked properties.
A successful finite run covers the explored model instance.
State separately which claims have proofs for arbitrary inputs or system sizes.

## Connect the proof to observed defects

The [later specification-origin choice](<adr/Specification Origin.md#intermediate-language>) makes a one-way readable IL the target source of human-judged claims.
Today the [Lean-to-Rust translator](<design/Proofs Replace Tests.md>) and its sample comparison exist; the new IL and its generated Lean, TLA+ and Rust are not yet established.
Do not confuse a theorem about a Boolean decision with proof that SQL, an adapter or an event sequence supplies truthful inputs.
A theorem also proves a wrongly defined rule: `receipt_evidence_iff` still holds if `StoredReceipt.evidence` misclassifies a stored kind, and changing both `eligible` and its theorem to the equality threshold below would still prove that wrong rule.
Independent intent review, changed-row inspection and a real boundary observation, not the theorem alone, reject such a rule.
For each claim name the running check or explicitly say it does not yet exist, and retain tests for uncovered boundaries.

The delivered receipt example shows the current generation boundary.
[Receipt.lean](../crates/ac-cli/src/journal/spec/Delivery/Receipt.lean) generates only finite sample rows through `receipt-cases`; `received`, `main_route`, `incoming`, `same_route`, `prior_evidence` and `as_main` are translated into production Rust and registered as SQLite functions, while the list-level receipt SQL in `selection.rs` and `prior.rs` is handwritten and checked for correspondence.
[Recipient.lean](../crates/ac-cli/src/journal/spec/Delivery/Recipient.lean) defines those leaf predicates and [Delivery.lean](../crates/ac-cli/src/journal/spec/Delivery.lean) emits them.
The theorem covers arbitrary lists of the modeled kind, whereas the connected check observes production SQL in a real in-memory SQLite fixture over a finite List-sampler domain, not equivalence for arbitrary lists or real SQLite/query-planner and delivery behavior beyond those samples.
[Delivery Receipt Facts](<design/reviews/Delivery Receipt Facts.md>) owns the current sample counts, mutations, proof boundary and measurements.

The following historical defects are qualification targets.
A row whose detection is delivered names its observed check; for every other row, reintroduce the original defect and observe the named check fail before claiming coverage, preserving the relevant real boundary until that connection is established.

| Defect | Detection and smallest observation | Remaining gap or present gap |
| --- | --- | --- |
| Delivery backlog: SQL omits receipt evidence | Delivered: [Delivery Receipt Facts](<design/reviews/Delivery Receipt Facts.md>) records the connected stored-record SQL correspondence and the reproduced mutations, including removal of the receipt check. | The Boolean rule still assumes its input facts, and the connected check is a finite List-sampler correspondence rather than equivalence for arbitrary lists or real execution; [Delivery Receipt Facts](<design/reviews/Delivery Receipt Facts.md>) owns the current proof boundary and remaining measurements. |
| MCP token recheck omitted | Model revalidation, wait and execution order in TLA+; inject revocation between steps and observe rejection. | Model-to-adapter ordering is not yet established. |
| Stopped machine fails to refresh the panel | Model progress with explicit fairness and environment assumptions; inject a stopped peer and observe the progress check fail. | Progress and the real adapter connection need qualification. |
| Judge seat rule expresses the wrong intent | Compare generated sample rows before and after; a person sees the changed Korean row and catches the wrong seat. | `ac workspace rule-evidence` builds the changed-row table and fails when the judge-seat rows do not fit one phone screen; a decision table still needs human intent judgment rather than a theorem of itself. |
| Slash-row decoder encounters a changed external log format | Use representative real log samples including the changed format; reintroduce the decoder defect and observe the corpus check fail. | No real sample corpus exists yet, and such a corpus cannot prove all future formats. |
| Peer tick uses an external script with wrong path and key | Bring the script into the repository and exercise path and key behavior, including the original failure. | The script remains outside the repository with no in-repo path and key check; moving code alone does not verify behavior. |

## Connect one step across both models and the program

Write down a mapping from concrete records to abstract state, including version, owner, time unit and request identity.
For every legal initial record show that its image satisfies Init.
For each implementation step show that its image takes an allowed Next step or leaves the abstract state unchanged.
Explain why invisible steps cannot continue forever when claiming progress.
Check that every external action the implementation can emit has the same precondition and effect in the model.
Split a write and a remote call wherever a crash can separate them.

Use the same transition definition to generate both sides when possible.
Otherwise compare enabled actions and resulting states over a shared finite domain and record the remaining proof gap.
Test a deliberately changed guard in one consumer to make sure the comparison detects drift.

## Make time, resources and external failures explicit

Write an assume-guarantee contract for each boundary.
Quantify over every trace allowed by the assumptions.
Include delayed, duplicated, reordered and lost replies, restarts and storage failures.
State the safety property that survives an outage and the extra assumption needed to resume.

- **Time.** Identify the clock, observation interval, reset event and deadline.
  Eventual scheduling alone gives no numerical deadline.
  If eligibility starts at T, observations are at most P apart and processing takes at most C, show why the response occurs by T + P + C while eligibility persists.
  Include queueing in the bound or expose it as unbounded.
- **Resources.** Define a cost function over input size, live entries and retries.
  Prove bounds on steps, peak live bytes or calls, including cleanup.
  Separate amortized cost from worst-case latency.
  Claim worst-case execution time (WCET) only with a justified machine and scheduling model.
- **Encoding.** Prove `decode (encode x) = some x` for valid values.
  Specify how to handle malformed, oversized and older inputs.
  If canonical bytes matter, prove the reverse direction on accepted canonical encodings.
- **Effects.** After a lost reply, distinguish unknown completion from confirmed failure.
  Require a durable idempotency key honored by the receiver or reconcile the effect before retrying.
  If neither is possible, stop and name the evidence needed to resume.

List the trusted computing base (TCB) for each claim.
Inspect Lean theorem dependencies with `#print axioms`, reject `sorry` and explain each accepted axiom.
Identify where the kernel, generators, compiler, runtime, foreign calls, OS, storage or hardware enter the argument.
Keep an independent check at each material gap.
A measured latency can refute a proposed bound but cannot establish a universal one.

## Try to break the argument

Suppose a fallback becomes eligible after twenty minutes of uninterrupted silence on the same version.
Let `empty` mean that all required reads succeeded and returned no discussion throughout the interval.
A failed read breaks the evidence for silence.

Proving that approval requires sufficient elapsed time and showing that exactly twenty minutes works still permits a faulty equality check.
It rejects the first observation one millisecond late.
Require both directions of the rule.

```lean
def eligible (same empty : Bool) (ms : Nat) : Bool :=
  same && empty && decide (ms ≥ 1200000)

theorem eligible_iff (same empty : Bool) (ms : Nat) :
    eligible same empty ms = true ↔
      same = true ∧ empty = true ∧ ms ≥ 1200000 := by
  simp [eligible, and_assoc]

#print axioms eligible_iff
```

Change the implementation threshold to equality and verify that the proof fails.
Then let the TLA+ environment replace the version, lose a reply or insert a comment between reads.
Check that the observation window resets and that a stable eligible request can progress.
If observations are intermittent, explain how an intervening edit is detected or narrow the guarantee to observed silence.
Keep a real adapter check that a failed read cannot become an empty result.
The Boolean theorem assumes its inputs are truthful.

## Apply the connection to another product

Use one Jangpyo transition and one visible screen side effect whose wrong result would still pass a green build.
For example, after inserting a slide after a stable slide reference, the active slide becomes the inserted slide and its preview or notes render that slide once without retaining old or removed images.
Write the intended outcome and the wrong screen outcome before choosing a mechanism.

1. Write the user-visible rule and one wrong result in plain language, and have the product owner review them independently of the model.
2. Define the transition's stored facts and decision rule once in Lean: the stored fact kinds and their evidence mapping, the decision as an iff theorem, and the `Translate.Cases` rows. Have a person inspect the changed readable rows against the intent; a proof of a misdefined mapping still passes.
3. Keep list aggregation, SQL, DOM updates, focus and other screen side effects handwritten, and connect them with a test-only consumer: materialize raw stored state and a minimal screen fixture, run the production query or handler, and observe both the selected state and the visible screen effect, for example with Playwright at phone and desktop widths, against the generated rows. If the translator emits leaf predicates, state that boundary explicitly.
   The screen check asserts the visible active slide identity and that the preview shows the inserted slide exactly once with no removed image; a screenshot alone is not the assertion.
4. Reintroduce one named fault in each layer: a wrong evidence mapping, an omitted SQL or route filter, and a missing or duplicated screen effect. Require the connected check to fail at the exact sample row or screen observation before restoring the code; a check that still passes under one of these faults has not connected that layer. A theorem that passes only because definition and theorem changed together is still a wrong rule caught only by intent review and changed-row inspection.

Record what remains unmeasured, such as the real browser engine, real screen or OS, arbitrary input lists, timing bounds and external effects.
Keep only the smallest real execution that exposes each remaining boundary.

## Decide what to delete

For each test, name the fault it catches and the exact theorem, model property or boundary observation that would catch the same fault after deletion.
Remove duplicated examples when the stronger claim covers their domain, the implementation is connected to that claim and the replacement detects the fault.
When generation moves fixture construction across the language boundary, have an independent review compare the inputs to each compiled function; a generated test can otherwise stop calling one unnoticed.
Keep the smallest witness for any remaining gap, including a mismatch between intent and specification.
Run the fault against the reduced suite and restore coverage if it escapes.
Reopen the decision when the rule, translation, environment or shipped revision changes.

### Generated Rust examples

Search test bodies for `generated::` and imports of emitted functions.
For each literal assertion, check that the theorem states the intended result independently and the spec executable’s `cases` includes those arguments.
Check that `check-generated` enforces freshness and the Rust comparison runs those rows.
Delete only the covered assertions. Keep the test when it also checks how inputs are obtained or results are used.

For example, `journalspec cases` feeds `workspace::every_translated_rule_matches_its_lean_definition_on_every_sample`.
These checks replace the following examples.

| Removed assertion | Lean guarantee and generated rule | Boundary still exercised |
| --- | --- | --- |
| Gate result and both queue modes | `serial_entry_iff` covers `landing::serial_entry` for every mode. Samples include passing and failing gates for routine and decision. | `command_test/serial_queue.rs` submits a report with the macOS scope and drives installation. |
| Queue step present or absent | `queue_step_exactly_while_pending` covers `board::queue_step`. All 128 Boolean inputs are compared. | The same queue fixture observes the board while reports wait. |
| Load at 2000 and 2001 | `load_admits_iff` covers `worker::load_admits`. Samples include the threshold and its successor. | `normalized_load_is_admitted_only_when_fresh_and_within_twice_cpus` keeps parsing, normalization and clock checks. |

## Return a decision another engineer can audit

- **Outcome and revision** — What must the user see, and which build was checked?
- **Claim and owner** — Where is the rule defined, and which artifacts consume it?
- **Evidence** — Which theorems, model bounds, assumptions, commands and real observations support the claim?
- **Counterexample** — Which mutation or event ordering failed, and what detected it?
- **Deletion** — Which checks disappeared, which remain and what fault would escape without each one?
- **Cost** — Compare elapsed time, machine work, handwritten lines, false alarms and missed faults on the same workload.
- **Open boundary** — What remains unknown, who can act and what observation allows progress?
