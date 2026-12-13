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

## Consumer evidence

Run `cargo xtask rust-test --test workspace-command quota_boundary` after the formal build.
The [local fixture](../../../crates/ac-cli/src/workspace/command_test/open_code_entry.rs) and [peer fixture](../../../crates/ac-cli/src/workspace/command_test/peer_routes.rs) check the recorded selection separately from the child.
They cover an initial outage followed by recovery, an entry outage, another account, a response delayed across reset and an unchanged reading aging past twenty minutes.
Both model fields stay pinned to the free model. Only the healthy control also enables Go.
These checks stop at spawn. Named starts bypass automatic rotation and the installed plugin owns later exhaustion.
No live model, remote machine or installation was exercised.
