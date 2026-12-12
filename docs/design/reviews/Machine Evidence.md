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

## Stored OpenCode login

The first survey displayed “Cannot verify CLI profile” for an installed OpenCode 2.5.1 with a Go login.
The cheapest check was to compare the CLI's own provider listing with the survey in the same environment.
The listing showed Go and the local database had an active connection, while the legacy file was absent.
That evidence establishes a stored login.
Provider acceptance and remaining usage require independent observations.

The [worker definition](../../../crates/ac-agents/src/worker.rs) at line 50 names the legacy JSON profile.
The [quota collector](../../../vendor/overlord/src/quota_collect/go.rs) at line 8 reads the same format.
The [account reader](../../../crates/ac-agents/src/account.rs) at line 39 used to treat failure to obtain a quota identity as the only possible observation.
The original inventory test removed the JSON file without a newer database present.
It missed the case where the CLI had migrated and the two readers agreed on an obsolete profile.

The reader now checks the default SQLite store read-only and asks for the active Go count without selecting credential values.
A credential table identifies the newer format.
No row in it supplies a binding for automatic selection or for rechecking a queued launch.
The existing Lean eligibility rule therefore excludes this login even with a positive legacy balance.
The [command fixture](../../../crates/ac-cli/src/workspace/command_test/seat_discovery.rs) exercises list and survey with both stores present, with the old file removed, and with missing, inactive and ambiguous evidence.
The browser fixture checks the separate manual guidance on a fresh peer and its disappearance on expiry.
The login and quota adapters for other CLIs retain their own formats.
Support for other OpenCode store locations and a verified usage adapter require separate provider evidence.

A separate [session observer](../../../vendor/overlord/src/file_state/opencode.rs) also needed a v2 check.
In standalone mode the TUI can delegate the database handle to a direct server child.
A disposable standalone TUI with a loopback fixture returned no session ID when only the TUI's handles were checked.
Following a unique same-executable server child yielded the matching top-level session.
The normal path still uses the TUI's own handle when present.
The [launcher test](../../../crates/ac-cli/src/workspace/worker/launch.rs) checks the corresponding model-free arguments.
These checks cannot establish provider usage or a production task release.

The two integration design reviews required a fresh, expiring cell, a check against mixed profiles, matching launch arguments and a separate operator handoff.
The handoff stays in the workspace with the host-specific preflight and rollback instructions.

## Missing launch evidence

An integration review found that a failed read of confirmed starts could label a local delivery manual.
The [history adapter](../../../crates/ac-cli/src/workspace/worker/machines/history.rs) substituted an empty set and the browser interpreted false as manual.
In an isolated test, replacing the fixture ledger with unreadable bytes changed a confirmed automatic origin to false.
The adapter now preserves a missing observation alongside the unchanged report.
Only the local controller can confirm automatic launches, so remote reports have no local seat-loop record.
The [history test](../../../crates/ac-cli/src/workspace/worker/machines/tests.rs) checks the transition and the browser checks the unknown label.

The [external review](https://github.com/spilist/agent-company/pull/284#issuecomment-7646860081) identified a second case with a readable ledger.
The [resume timer](../../../crates/ac-cli/src/workspace/worker/resume.rs) launches work automatically outside the fresh seat loop.
The board now reports whether a matching seat-loop start exists and avoids inferring a manual launch from its absence.
The [resume fixture](../../../crates/ac-cli/src/workspace/command_test/worker_resume_test.rs) follows a real timer restart through delivery against a readable ledger and checks that the report survives without crediting seat pickup.
