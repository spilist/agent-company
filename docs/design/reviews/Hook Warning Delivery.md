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
A main hook starting during a brief replacement should surface an outstanding request when the service returns within 1.6 seconds.

### Reported, not reproduced

Main transcribed these production readings on the task. This review read no operational logs.
The binary was identical before and after #792. This suggests, without showing, that the replacement itself caused the gap.
Main reported a socket observation at 90 ms and a refused connection at 907 ms, and a median of 1.09 seconds over 56 cases.
WAL is a separate matter.
The taken-over commit 83d98f88 framed those cases as service stops timed to the listening message, and also reported one 3.85 second interval and startup recorded before listening; their source was not checked.

### Cause in code

The installer in workspace/upgrade.rs stops the units, copies the store into a backup and only then starts them, so the gap grows with the store.
The controller binds in workspace/server.rs after initializing the store.
The single POST in workspace/client.rs failed on the first refusal.
This discarded the unused part of the read budget.
Only the reply read can be repeated safely, because the controller opens the store read-only for it.
An input claim can have taken effect before its response is lost.
The error marker bounds the cost across sequential tool calls during a persistent outage. Concurrent hooks may both observe an empty marker.
Stop is exempt, so a failed tool call earlier in the same replacement cannot make the final check warn at once.

### Direct observations

The first trial for 83d98f88 used a disposable stand-in that closed the first connection after reading the request; the original hook warned at once and the change delivered the message.
An independent second trial on synthetic records repeated it and is posted with its harness as evidence-trial-ws-proof-hook-gap-1217-1 on the task conversation, with the marker reset check as evidence-reset-ws-proof-hook-gap-1217-1.
It compared main 5521490f, the rebased change c215b7d6 and the final change with the Stop exemption, through the Claude adapter with a temporary HOME, PATH and runtime directory.
The final binary was rebuilt after the last revision of this section, with code unchanged since 335881e4, and matched the tested one byte for byte.

| Stimulus | Main | Final change |
| --- | --- | --- |
| Stop while the socket is absent for 300, 907, 1090 or 1500 ms | Warned in about 20 ms; no request arrived | Blocked Stop with the outstanding message in 675, 1626, 1622 and 1622 ms |
| Socket absent for 1700 or 2500 ms | Warned in about 20 ms | Warned at about 1621 ms |
| First connection closed or reset after the request | Warned | The second read delivered the message in about 675 ms |
| Late accept at 1000 ms, then a stall before headers or inside the body | Warned at once | Timed out at 2045 and 2043 ms |
| A tool call fails across a 2200, 2500 or 3850 ms gap and Stop follows at about 1.7 s | Stop warned in 20 ms, also with c215b7d6 | Delivered in 670 and 1625 ms; warned at 1620 ms for 3850 ms |
| Six sequential hooks with no listener, then recovery | About 20 ms each | Tool calls took 1621 ms once, then about 20 ms; Stop took 1619 ms and warned; after one successful check a tool call bridged a 900 ms gap, reading at 1618 and 1619 ms in two runs |
| Lost claim response, also behind a 700 ms gap | One claim request; behind the gap the reply check failed and no claim was sent | One claim request in both cases |
| HTTP 409 from the reply read or the claim | One request; the warning names HTTP 409 | Same |

The reply check ends about two seconds after it starts, including retries; observed hook time was at most 2047 ms. A following input claim has its own two seconds and is not retried.
The Lean rule bounds the schedule. The deadline and the attempt count rest on the per-attempt timeout in client.rs, which only this disposable trial checked.
Gaps longer than 1.6 seconds still warn at Stop, although the last 400 ms of the budget would allow one more read; the reported 3.85 seconds cannot be bridged within two seconds.
Since the backup copy lengthens the gap as the store grows, reconsider when main finds a material share of replacements above 1.6 seconds.
The options then are a larger read budget only at Stop, or a backup that does not drop the listener, which would serve every client.
The previous process fixture began with a listening server, so it could not show the gap.
Follow-up: main should compare the next live replacement with a continuously available controller.
Post-header failures other than a stall, remote proxies and concurrent marker races remain unqualified.

## Repeated input check timeouts

While the reply check succeeded, “Workspace input check failed. Controller timed out after 2 seconds.” returned after ordinary tool calls.
The input claim was the one failure that [ask](../../../crates/ac-cli/src/workspace/delivery/hook.rs) reported without recording it as a fault, so every slow claim warned again.
Recording it alone would still repeat, because a slow controller answers some claims between timeouts and each success cleared the memory.
A timeout now ends only at a success with no recorded timeout in the preceding ten minutes. Other failures then still ended at the next success, until the one forgetting rule below.
At Stop this failure no longer asks for the continuation described above. The claim may have taken effect, the hook does not send it again, and an extra turn cannot settle it.
The [process test](../../../crates/ac-cli/src/workspace/command_test/hook_input_fault.rs) alternates timeouts and answers, then checks recovery, recurrence, one request per hook and an uninterrupted Stop.
A success within ten minutes of the last sighting is remembered, so a later recurrence after that time is told. The slow read itself is outside this repair.

## One forgetting rule

The same waiting period first applied to timeouts only, so other failures, launcher failures and held routes still warned each time they alternated with a success.
Every kind now shares one rule, which replaces the immediate retelling of a repaired route, marker or stale build.
The Stop limit is not a fault and has no success to wait for, so it remembers the unanswered message IDs and digests it has named.
A notice counts as told only after the process that writes to the CLI has written the answer carrying it, so a failed or killed hook or launcher leaves it for the next one, and two hooks at once may both tell it.
What a check saw is written at check time, and a fault about to be told stays pending, which counts as not told, until that write is acknowledged.
Under the launcher the hook leaves the acknowledgements in a receipt in the runtime directory, which the launcher applies after its own write without changing what was observed.
The reminder of unanswered messages follows the same two steps: the list is noted at check time, and counts as given once acknowledged and while it stays unchanged.
One product choice follows from the quiet time: a fault that clears, returns within ten minutes and then stays is not told again.
If the launcher cannot make a receipt, nothing is acknowledged, so the notice is told again until one can be made.

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Forget a told fault only after it was seen to succeed and was last seen ten minutes ago | [Lean](../../../crates/ac-cli/src/journal/spec/Delivery/Recipient.lean) `faultForgotten` | | |
| Which lines a check observes, refreshes and tells | [memory.rs](../../../crates/ac-cli/src/workspace/delivery/memory.rs) | It rewrites a locked runtime file | Its unit tests and the hook process tests |
| Name the Stop limit once per unanswered message | [fault.rs](../../../crates/ac-cli/src/workspace/delivery/fault.rs) `stop_limit` | It reads and writes the session's count file | The Stop limit process test |

The smaller alternative, one waiting stamp per kind, would never forget a repaired route while another stayed broken.
