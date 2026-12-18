The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-opencode-model-pair>) permits a verified free route even when the quota service is unavailable.
Only a listed Go model with current credit for the bound account may reach the worker as a fallback.

## Reproduction

At `4d8734aa`, the review of [PR 374](https://github.com/spilist/agent-company/pull/374) identified two defects in the start path.
The isolated process tests used temporary homes, a fixture CLI on the sandbox PATH and a loopback daemon.
The first peer fixture reported a shell in the parent of the expected tree. Correcting that directory let the positive control launch.

| Finding | Observation before repair | Detection gap and change |
|---|---|---|
| Disconnected quota service | The peer failed with `io: Peer disconnected`. The local loop had opened no window after 60 seconds. | The empty array in `rotation_tests.rs` bypassed transport. Drop the connection only for the quota request. |
| Expired permission | The peer child still received both providers after loss of the feed or replacement of the account. | The saved flag in `peer_start.rs` only proves selection. Run enter and inspect the child environment after the feed changes. |

## Cause and scope

At that revision, `worker/machines.rs:83` allowed the survey to continue without quota data.
In contrast, `worker/rotation.rs:132` propagated the request error and lines 331–333 required an array before the free admission rule ran.
Survey and selection now interpret both failures as missing evidence. Other CLIs still require positive observations.
The idle refresh in `worker/usage.rs` only stimulates collection and grants no permission.

In `worker/rotation.rs:178–199` the original observation survived a potentially slow model listing as a Boolean.
Then `worker/launch.rs:127` constructed the final configuration before the login check in `worker/mod.rs:295`.
Both local and peer starts use this entry point.
The repair retains the listing result as an upper bound and reads the same daemon again before login verification.
It checks the account, provider and clock when constructing the child environment.
The independent design review required this order because a reset can pass during the request itself.

## What the proof covers

The [local start](../../../crates/ac-cli/src/workspace/worker/mod.rs) and [peer reservation](../../../crates/ac-cli/src/workspace/worker/machines/peer.rs) supply different skip lists and write separate records.
Both use [selection](../../../crates/ac-cli/src/workspace/worker/rotation.rs), the [window handoff](../../../crates/ac-cli/src/workspace/worker/window.rs) and the same [entry check](../../../crates/ac-cli/src/workspace/worker/launch.rs).
Both save the bound account, listing result and, when Go is eligible, the daemon address.
No earlier quota timestamp or window reaches the entry check.

[`entry_fallback_iff`](../../../crates/ac-cli/src/journal/spec/Rotation.lean) composes both calls to `goFallback` with `reading_fresh_iff`.
Reversing the listing condition still satisfied the previous implication at `3f59ed78` but fails the equivalence.
The [translation check](../../../crates/ac-cli/src/workspace/mod.rs) compares the generated predicates with Lean on every Boolean combination and sampled timestamps.
The proof assumes the adapter found the right account, decoded every window and supplied the time after the response.

## Consumer evidence

Run `cargo xtask rust-test -p ac-cli --lib --test workspace-command -- quota_boundary open_code_go_is_discovered_and_entered_from_the_seat_tick a_free_route_starts_while_go_is_exhausted only_the_same_model_pair` after the formal build.
The [seat](../../../crates/ac-cli/src/workspace/command_test/open_code_entry.rs) and [peer](../../../crates/ac-cli/src/workspace/command_test/peer_routes.rs) fixtures check the saved permission and the [child's actual configuration](../../../crates/ac-cli/src/workspace/command_test/seat_discovery.rs).
Both model fields stay pinned to the free model.

| Fault injected | Smallest distinguishing observation |
|---|---|
| Grant permission during an initial outage or omit the daemon address on just one host | Each host needs its own outage followed by recovery and its own healthy launch. Only the affected host fails. |
| Trust the stored permission without current credit | A dropped connection at local entry and a peer response for another account each leave only the free provider. |
| Advance the selection clock by a minute or reject the last minute of a valid reading | The peer age case must still record permission when only ten seconds of freshness remain. Starting with a new reading missed both faults. |
| Ignore age or reset, or read the clock before requesting quota | Two peer replies cross separate limits in flight. One sets only the reset in seconds. The other reaches exactly twenty minutes of age at the next whole second. Both return after that instant, since the age limit includes equality. |
| Force either provider list or put the paid model in either pinned field | The actual children expose each change, so the pair test no longer repeats the provider lists. |

The four duplicate launches covered those same entry failures on the other host.
The age case controls the two readings separately, so the initial ten seconds of validity need no fixed wait.
Revisit that split if the hosts acquire separate checks or the record starts carrying the earlier reading.

The [pair test](../../../crates/ac-cli/src/workspace/worker/launch.rs) still checks both serialized model names against `opencode/deepseek-v4.1-flash-free` in both modes.
The child fixtures use `opencode/custom-free`.
Hardcoding that short name, dropping a version dot or replacing everything after the first hyphen with `free` each passed the child tests and failed the independent check of the versioned name.

## A fresh reading with no credit

At `3f59ed78`, replacing the positive check in `Pair::entry_config` with `.is_some()` passed the quota tests and the exhausted seat test.
That seat starts exhausted, so it skips the second request.
A [fresh observation](../../../crates/ac-cli/src/workspace/worker/rotation.rs) can be present with `positive = false`.
In a temporary peer trial the five-hour window alone fell to zero after listing.
The fault gave the child both providers, while the original code gave it only the free provider.

The [rotation test](../../../crates/ac-cli/src/workspace/worker/rotation_tests.rs) now passes its existing positive and exhausted readings to `Pair::entry_config` after a positive selection.
It catches the same fault without another reservation.
The positive control also catches a fixture whose account no longer matches.

## Login replacement during the request

At `3f59ed78`, moving login verification before the request in `worker/mod.rs:298–309` passed all eleven quota tests and the healthy local control.
Changing a response ID leaves the login intact.
The [database fixture](../../../crates/ac-cli/src/workspace/command_test/seat_discovery.rs) changes the key before entry, so either ordering can reject that change.
The [binding](../../../crates/ac-agents/src/account.rs) reads the login during verification and later supplies the selected home to the child.
The peer fixture now replaces the synthetic login while returning positive credit for the original account.
The same mutation let the child record both providers.
In the correct order the mismatch leaves no entry marker or child output, and restoring the login permits the original worker to enter.

The quota clock is sampled when constructing the child environment.
A peer then checks the [network](../../../crates/ac-cli/src/workspace/worker/machines/network.rs), which can wait up to three seconds for a macOS path snapshot.
The tests inspect the configuration received at startup and cannot guarantee continuous credit or identity through that interval.
Named starts bypass automatic rotation and the installed plugin owns later exhaustion.
No live model, remote machine or installation was exercised.
