A consumer could accept a delivered report after checking a true but irrelevant property.
The repair uses the existing completion condition and assessment evidence to keep the wrong outcome visible from planning through acceptance.

## Diagnosis

At `d4f32eac`, the plan in `.agents/skills/member/SKILL.md:38` asked for completion by condition, but a condition could omit the behavior to preserve.
The opening instruction in `.agents/skills/critique/SKILL.md:12` allowed the proposal to frame the review before the reviewer identified what could go wrong.
Even if the reviewer caught the gap, the [journal](../../../crates/ac-cli/src/journal/operations.rs) checked only nonblank evidence at lines 14–18 and 60–66.
[Accept and reject](../../../crates/ac-cli/src/journal/spec/Contract.lean) required the same facts at lines 28–29.
The authenticated [workspace](../../../crates/ac-cli/src/workspace/operations.rs) forwards both to that journal at lines 358–376.

The smallest disconfirming check was the original identity and revision fixture in [journal-command](../../../crates/ac-cli/src/journal/command_test.rs).
Running it through `make rust-test TEST_ARGS='--test journal-command'` with the test name filter reproduced acceptance using the report's generic evidence without naming an excluded outcome.
The [launcher](../../../tools/isolated.rs) supplies private HOME `/tmp/home` and PATH `/guard:/usr/bin:/bin`.
The missing invariant was coverage of the current counterexample before acceptance.
Rejection and waiting intentionally need no disproof.
Existing accepted records and receipt replay carry historical judgments.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Accept needs at least one disproof and coverage of every named counterexample | [Lean](../../../crates/ac-cli/src/journal/spec/Contract.lean) | | |
| Read numbered conditions and evidence lines and reject empty or placeholder names | [Rust adapter](../../../crates/ac-cli/src/journal/operations.rs) | The wire representation and whitespace are outside the transition model. | Journal and workspace command fixtures |

Design review blocked a wording-only check because evidence could address a different outcome.
The generated comparison exceeded its row limit when it paired every fact assignment with every counter value.
Separating the first missing guard from the refusal preserves the Lean equivalence proof and checks each function exhaustively over its samples.

The [assessment](<../../../crates/ac-cli/src/journal/Journal Contract.md#consumer-assessment>) now matches the current numbered condition.
Unmarked tasks still need a named disproof, with the consumer responsible for matching it to the request.

## Replay

The synthetic inputs in `acceptance_must_answer_the_current_counterexample` separate the first human stop from the executable refusal.

| Task | First stop | Plausible check that misses it | Observation needed |
|---|---|---|---|
| Faster mobile input | Plan preserves the web keyboard | Time the device keyboard | Compose on the existing web keyboard before a reply |
| Expanded client support | Revisit the plan when scope changes | Start a stand-in on one host | Observe real pickup for the additional client on a suitable host |
| Rust backend | Design review follows child processes | Build the parent binary | Observe the extension running without a foreign runtime |
| Shared quota display | Design comparison starts with reuse | Compare totals from a second renderer | Trace both views to the shared component |

For each case, the journal refused generic evidence, an unrelated disproof and an empty explanation without changing the reported task or history.
It accepted the corrected report with matching evidence.
Independent shipment review found that indentation could hide a numbered condition.
Indenting the second line let the unrelated mobile assessment reach `accepted` because the board parser treated the task as unmarked.
The shared parser now strips leading whitespace before reading the number, and the replay retains that input.
External review found that a numbered marker with the outcome wrapped onto another line reached ready with an empty name that no disproof could match.
The write boundary now rejects that input and the literal placeholder before work starts.
These are assessment replays with synthetic observations.
Reviewers must still check the observations themselves, including whether a reused component obstructs another action in its actual layout.
