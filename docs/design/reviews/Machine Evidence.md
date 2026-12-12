A seat switch and the last tick cannot show which host and CLI delivered work.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#machine-evidence>) defines the evidence available from the board’s left rail.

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
| Opening, switching and dismissing the two displays | [Sidebar](../../../web/src/Sidebar.svelte) and [page](../../../web/src/routes/+page.svelte) | Native popover dismissal, keyboard focus, screen rotation and DOM layout require the [browser](../../../web/tests/frame-currency.spec.ts). The folded phone has one optional selection |
| Labels, existing task navigation and wrapping | [Board table](../../../web/src/Machines.svelte) | Browser layout and navigation need the real DOM |
| Default Go profile and response decoding | [Shared SQLite reader](../../../vendor/overlord/src/quota_collect/go_store.rs), [collector](../../../vendor/overlord/src/quota_collect/go.rs) and [snapshot decoder](../../../crates/ac-cli/src/workspace/worker/rotation.rs) | External schema, SQLite snapshot and API payloads are decoded in Rust for two separately built programs. A conflicting legacy file, missing or malformed meter, mixed limits and changed login exercise this boundary |
| CLI-specific model transport | [Entry adapter](../../../crates/ac-cli/src/workspace/worker/launch.rs) | The provider's interactive options differ by format. Check the actual child environment and arguments |

No new launch authority or reservation transition is introduced.
The rotation cursor continues to use its own current reading.
The board reuses the same quota parser without advancing the cursor.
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
The consumer review led to unknown recognition on stale readings and a distinction between missing and unchecked CLIs.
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

Checking the active marker alone corrected recognition while still excluding every database login from automatic work.
The cheapest disconfirming observation was a single active key entry in the default store and a documented [Go usage endpoint](https://opencode.ai/docs/console/go/#usage) for that key type.
The [v2 table](https://github.com/anomalyco/opencode/blob/v2.5.1/packages/core/src/credential/sql.ts) and [value schema](https://github.com/anomalyco/opencode/blob/v2.5.1/packages/schema/src/credential.ts) identify the current format.
The two consumers now compile the same reader and take an active key from one SQLite snapshot.
The [command fixture](../../../crates/ac-cli/src/workspace/command_test/seat_discovery.rs) checks profile discovery with a different legacy identity, absence, invalid values and ambiguous active entries.
The [daemon-to-selector fixture](../../../crates/ac-cli/src/workspace/command_test/go_profiles.rs) migrates from a legacy profile to the database alongside a different Pi account.
It checks exhaustion, failed refresh with retained windows, removal and a changed login between selection and entry.
Independent review identified a positive rolling meter without weekly or monthly data.
The fixture reached checkout selection with that response.
The daemon and the worker now require the same complete set of Go meters so a partial response or an older cache cannot qualify.
These checks use disposable keys and a simulated usage response.
The other CLI adapters keep their own provider formats.

The interactive command also rejected the old model argument with “Unrecognized flag: --model in command opencode”.
The [v2 command declarations](https://github.com/anomalyco/opencode/blob/v2.5.1/packages/cli/src/commands/commands.ts) distinguish the default interface from subcommands.
An isolated Linux 2.5.1 process with a disposable home and no external network selected the requested Go model using process-local configuration.
With a synthetic pane listing, the daemon reported the same session ID as the CLI database.
A successful response from a production account and subsequent slot release require separate trials.

A separate [session observer](../../../vendor/overlord/src/file_state/opencode.rs) also needed a v2 check.
In standalone mode the TUI can delegate the database handle to a direct server child.
A disposable standalone TUI with a loopback fixture returned no session ID when only the TUI's handles were checked.
Following a unique same-executable server child yielded the matching top-level session.
The normal path still uses the TUI's own handle when present.
The [launcher test](../../../crates/ac-cli/src/workspace/worker/launch.rs) checks the corresponding model-free arguments.
These checks cannot establish provider usage or a production task release.

The two integration design reviews required a fresh, expiring cell, a check against mixed profiles, matching launch arguments and a separate operator handoff.
The handoff stays in the workspace with the host-specific preflight and rollback instructions.

## First use

The previous Settings list met the per-CLI assertions while making the last real report hard to find.
The list generated a row even for an unknown observation, and the test opened Settings before checking any result.
The revised browser check starts at level zero, taps Machines once and checks a compact table with three machines at both widths.
A test-only delivery shows no real date.
On expiry a previous report keeps its date but loses readiness, and a different CLI with no history becomes blank.
The first-use review required that distinction before any detail view.
The provider review also required change-at-entry and mixed-window checks and an observable interactive start.
These observations establish the display and local launch boundary.
They do not establish that a remote controller has started work.

## On-demand display

A folded machine summary still occupied the board on every visit.
The earlier test required it there and never checked the closed board.
Separately, expanding the sidebar mounted the quota bar unconditionally above both lists.
The quota test explicitly required that behavior.
In a commander fixture at 390 and 1280 pixels, selecting Terminals without asking for Tokens displayed quota rows above the terminal tree.

The rail now owns both controls.
The [browser checks](../../../web/tests/frame-currency.spec.ts) require both tables to stay hidden through expansion and entry to Terminals, then exercise switching, resizing and Escape.
The [machine fixture](../../../web/tests/seat-loop.spec.ts) also checks one-tap access without a quota connection, absence from the main content and dismissal on opening a report.
Two independent design reviews identified those transitions and the need to preserve the underlying conversation.
The folded phone keeps the existing in-flow display so opening a table leaves the composer reachable.
An always-floating panel would cover that input.
The expanded menu and desktop instead reuse the native quota popover pattern.
The controls change visibility only.
Survey collection, account refresh and seat settings remain independent of the selected display.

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

## Selected rail label

Selecting Terminals left only “erminals” legible.
In the merged build at `a67b9534`, the [rail](../../../web/src/Sidebar.svelte) centered a bold, letter-spaced label over a three-pixel inset stripe (lines 188–191).
The label started 0.44 pixels outside its button at 390 pixels and 0.25 outside at 1280.
Removing the stripe alone left the same overflow.
Removing bold alone left less than three pixels on the left at both widths.
The Chromium probe used a temporary home and a path limited to the web tools, Node and system binaries in a work slot.

The [phone fit test](../../../web/tests/first-screen.spec.ts) at line 289 checks unselected controls without an Overlord connection and permits one pixel of overflow on the right.
The [disclosure test](../../../web/tests/frame-currency.spec.ts) at line 168 already selected Terminals at both widths but checked the list and panels alone.
After the fonts load, the selected text must clear the stripe and stay inside its button.
Checking that geometry failed at both widths before the change.
Normal tracking and regular weight for pressed controls put the text 3 and 3.63 pixels inside the button, leaving a gap beside the two-pixel stripe.
The other visible labels also fit, including Machines and Tokens, whose expanded state keeps its emphasis.
The existing rail widths, scrolling, button targets and panel behavior are unchanged.

## Availability during a refresh

The phone selection must clear when its button leaves the rail.
At `2dbcb438` the [page](../../../web/src/routes/+page.svelte) kept its inline selection at line 324 even when a replacement workspace snapshot removed the selected control.
The sidebar gated the buttons on available data but rendered the inline row from the selection alone.
In a 390-pixel Chromium fixture with a temporary home and restricted path, removing Overlord left the quota rows visible and removing machine readings left the table shell.
Escape dismissed both.
The expanded layout already removes the native popover with its control.
The earlier disclosure test switched layouts with the same data throughout.
The [refresh test](../../../web/tests/frame-currency.spec.ts) now removes and restores each control while its panel is open.
Clearing the selection when the control disappears keeps the panel closed on return until another tap.
This exercises replacement snapshots, independent of whether a running server changes configuration.

## Selection follows the visible cell

A service lookup failure can be the last observation keeping a CLI row visible.
At `e6179ffd`, [Machines](../../../web/src/Machines.svelte) filtered those rows at lines 17–19 but resolved the selected CLI against the full host inventory at line 22.
A missing profile was enough to render details at lines 92–100.
Replacing the selected service failure with ordinary missing profiles on every host removed the row but left “CLI missing from PATH” visible.
Restoring the failure reopened the selection without a tap.
The Chromium fixture reproduced both results at 390 and 1280 pixels in a work slot with a temporary home and PATH limited to system binaries.

The [browser test](../../../web/tests/seat-loop.spec.ts) at line 196 checked only for the departing button.
It now checks for a departing explanation and an unselected button on return.
The [survey](../../../crates/ac-cli/src/workspace/worker/machines.rs) still owns the reading and its expiry.
The browser resolves the selection through the same row and cell predicates as the table.
A host heading also loses selection when its host disappears.
A stale reading with a report retains its cell, updates the selected reason and keeps the report date.
The rail already clears an unavailable panel, and the account quota display has no selected cell.

The same fixture previously measured a 76-pixel row for a service warning beside 45-pixel rows.
Independent design review identified both the selection and row height gaps.
The browser checks equal heights with and without report dates, and a touch target of at least 44 pixels.
The [atlas](../../../web/src/routes/design/+page.svelte) renders the production table with four states for visual review.

## Icons on the served page

At `544c2370` Chromium showed the CLI names but empty icon slots in both Machines and its atlas specimen.
The [shared icon](../../../vendor/overlord/web/src/AgentIcon.svelte) at lines 2–6 imported small SVG files as URLs.
The build inlined them as data URLs, which the [workspace image policy](../../../crates/ac-cli/src/workspace/server.rs) at line 283 excludes.
A browser fixture serving the build directly showed all icons.
The isolated workspace server instead produced image policy errors at both widths, including in Tokens on the earlier build.

A visibility assertion on the icon container still passed because its mask had dimensions.
The [browser check](../../../web/tests/seat-loop.spec.ts) now decodes the actual mask URL from the served table.
The [build](../../../web/vite.config.ts) emits the icons as same-origin assets so Machines, Tokens and the atlas can use the same marks under the existing policy.
The comparison uses disposable workspace servers with synthetic readings.
