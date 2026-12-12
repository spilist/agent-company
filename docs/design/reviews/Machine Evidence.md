A seat switch and the last tick cannot show which host and CLI delivered work.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#machine-evidence>) defines the evidence shown in Settings.

## Detection gap

At the original boundary, [the seat status](../../../crates/ac-cli/src/workspace/worker/seat.rs) read the switch and last reason, [registration](../../../crates/ac-cli/src/workspace/worker/pass.rs) preserved the engine but no host, and the journal retained task and sortie identities.
A delivered Codex task could therefore coexist with a board that gave no answer about OpenCode on the same peer.
The switch test covered a settings write.
It could pass before any worker took work.
A change in the observation alone also needs to invalidate [the state tag](../../../crates/ac-cli/src/workspace/store.rs).

The invariant is that a delivery must belong to the observed machine and registered CLI before it appears in that row.
The [seat test](../../../crates/ac-cli/src/workspace/command_test/seat_tick_test.rs) checks that taking the task is insufficient and that delivery changes the row.
Restarting with the saved switch on and a missing key or empty target must retain the report but withdraw the claim of use.
The [browser test](../../../web/tests/seat-loop.spec.ts) uses a temporary store, separate test and real classifications and expiry without another write.
It checks a different CLI, another host, a missing reading, a report with pickup off and the route to the conversation at 390 and 1280 pixels.

## Rule placement

| Rule | Owner | Boundary check |
|---|---|---|
| Age, quota eligibility, attribution, latest real report and pickup | [Lean rotation rules](../../../crates/ac-cli/src/journal/spec/Rotation.lean) | Wrong engine, wait, conflicting host, later test and quota reset |
| Process environment, peer response, file publication and journal decoding | [Rust observation adapter](../../../crates/ac-cli/src/workspace/worker/machines.rs) | OS and database reads supply facts and sort UTC records before the pure rules run. A session index flags distinct host and CLI tuples so the model can reject ambiguous rows |
| Labels, existing task navigation and wrapping | [Settings component](../../../web/src/Machines.svelte) | Browser layout and navigation need the real DOM |

No new launch authority or reservation transition is introduced.
The rotation cursor continues to use its own current reading.
The settings display reuses the same quota parser without advancing the cursor.
The separate token display is account-oriented and cannot certify a worker.
Manual and resumed workers can contribute real reports without proving automatic pickup.
Remote reservation and release remain a controller responsibility before automatic dispatch can span machines.

## Independent critique

Two read-only design reviews blocked treating remote inventory and starts as proof of use.
The consumer review required phone coverage and the state review required exact attribution and separate release evidence.
Both independent shipment reviews of the initial implementation blocked showing use after a controller restart without a key or target.
The restart test reproduced the missing key case.
Both reviews also identified duplicate fit decisions.
The repair uses one eligibility result, checks the serving process and preserves reports when pickup becomes unobserved.
The consumer review led to unknown recognition on stale rows and explicit wording for missing evidence.
The state review led to checks for late registration, confirmation and expiry without writes.
The reviewers inspected the source and screenshots and did not independently run the scenarios.
Live trials and activation still require separate operational evidence.

The [PR review](https://github.com/spilist/agent-company/pull/276#issuecomment-7644250381) identified repeated history decoding on conditional reads.
The adapter now counts the append-only sets of registrations and confirmed starts.
The [tag test](../../../crates/ac-cli/src/workspace/worker/machines/tests.rs) checks that registration and confirmation change the tag while replay and removal of an unconfirmed request preserve it.
