The operator saw “Workspace input check failed. Controller returned HTTP 409.” after an ordinary reply.
The live controller had a main marker for reply checks even with zero debts.
In the original [hook](../../../crates/ac-cli/src/workspace/delivery/hook.rs), mark (122) kept that marker.
After an empty Stop check (390), ask (435) also requested input.
The controller's hand (144) rejected a session without a mid-turn input channel.
The marker proves a need to check replies. Only the adapter can establish input capability.

| Detection surface | Gap | Prevention |
| --- | --- | --- |
| [Process test](../../../crates/ac-cli/src/workspace/command_test/hook.rs) at 302 | Checked only a tool call after answering | Exercise Stop against the same isolated controller |
| Hook at 288 | Only the operator received systemMessage | Give the agent a sanitized diagnostic at a supported boundary |
| [Launcher](../../../crates/ac-cli/src/conversations/launcher.rs) at 228 | Failure before starting the executable bypassed the hook | Use the same adapter for a matched pending event |

On a first Stop with a failed check, the agent must learn which check failed before it can finish.
A continued Stop must let it finish even during the same outage.
The normal debt limit remains independent.
No terminal text is treated as a command.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Request input by hook only for an adapter with a mid-turn limit | [Lean](../../../crates/ac-cli/src/journal/spec/Delivery.lean) `hooked` with the author assumed to be the commander, since the hook cannot know it and the controller's claim decides the rest | | |
| Continue Stop once, only for a non-subagent event whose stop_hook_active is explicitly false | [Adapter](../../../crates/ac-agents/src/lib.rs) `hook_warning` | It renders each CLI's hook protocol from a wire field. It restates Lean `momentary` for the subagent instead of adding a predicate and a parameter for one condition | Stop false, then true, in the process test's Codex case; the hook entry case; no decision for a missing field in every Claude warning case. The subagent guard, reachable only from the launcher, is untested |
| Add the diagnostic as context only at PostToolBatch or at a PreToolUse with tool context | Adapter `hook_warning` | The output shape is each CLI's hook protocol; the capability is the same pre_tool_context that Lean trackReplies receives | PreToolUse context in the process test's Codex case; no context at a Claude PreToolUse warning. PostToolBatch context is untested |

The smaller alternative, skipping the input claim alone, removed the 409 but left real failures visible only to the operator.

The existing process case reproduced the exact 409 before the change.
All six hook cases passed afterwards, including the independent channel that accepts input.
A separate disposable Codex CLI 0.177.4 trial used a loopback model stub and a missing fixture credential.
The first model request lacked the diagnostic. The next contained it.
The CLI set stop_hook_active to false then true and exited after two responses.
This checks delivery to the model boundary. It cannot certify reasoning, live installation or a disabled hook.
The main owner should separately qualify launch failures without a matched event and startup recovery.

Private evidence in self409.JqR6, by SHA-256

- before — 06e77b94fdc4c2549ab9ee30a1a42ff68de4b2c83816ab1865621579c376f481
- after3 — c8a5d948c2452f8872b161043f91d1cefd66765cc87a9fba30b7ed8bc8b5e3be
- cli-out — 0ff3d50af7602abdb584e3d473a7e4ceaca056469ef950dd530156ae0c0c91e4

## Controller replacement

“Reply check skipped. Controller request failed.” occurred when the running controller stopped for installation.
A main hook starting during a brief replacement should surface an outstanding request when the service returns within the read budget.
In 56 service stops over a day, the median interval to the listening message was about 1.09 seconds, with one interval of 3.85 seconds.
The service manager recorded startup before the socket listened.
Even the malformed request control reset during replacement, distinguishing this gap from database contention.

The installer stops the units in workspace/upgrade.rs before taking a consistent backup.
The controller binds in workspace/server.rs after initializing the store.
The single POST in workspace/client.rs failed on the first refusal.
This discarded the unused part of the read budget.
Only the reply read can be repeated safely. An input claim can have taken effect before its response is lost.
The existing error marker bounds the cost across sequential calls during a persistent outage. Concurrent hooks may both observe an empty marker.

A disposable controller stand-in closed the first connection after reading the request.
The client saw unexpected EOF. The original hook warned immediately.
With the generated rule the second read delivered the actual outstanding message at Stop in 673 ms.
A listener absent for 1260 ms returned a valid response in 1621 ms.
A disconnected claim reached the server once, as did an HTTP 409 read.
A server that accepted late and stalled exhausted the original budget, with 2046 ms total process time.
A repeated failure took 20 ms. This is a deadline on scheduling reads, not a bound on process runtime.

The previous process fixture began with a listening server. Disconnecting it before the first response exposes the gap.
Keep independent review of the transport and the executable proof boundary.
Follow-up: main should compare the next live replacement with a continuously available controller.
Post-header failures, remote proxies and concurrent marker races remain unqualified.

Private evidence in the workspace store, by SHA-256:

- gap-before 35883c092ea3f35f07b5b219e067f595c1fe911a7245f71fe309ac81df87ff75
- gap-after 1c00ce8d86cc8b406d01e90ea852c40bb832562797787368203345167ac05cbf
- gap-effects faf8219dbbc77a5a017f8643238db3e15e466ef8236f3527673aa379f18097d0
