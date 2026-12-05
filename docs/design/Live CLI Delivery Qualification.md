Already-running Codex and Claude Code terminals accepted injected input and completed later turns without operator keyboard input.
SSH delivery reached a remote Claude session, but expired authentication prevented a model response.
This qualification supplies observations for the [delivery work](https://github.com/spilist/agent-company/issues/7); it does not install ac's orchestration runtime.
The local observations support the [live-session delivery choice](<../adr/Company and Conversations.md#choice>){rel="supports" scope="local-live-session-input"}; remote completion and orchestration remain unqualified.

## Observed sessions

The probes ran on December 5, 2026, in new Git directories and dedicated tmux servers.
Codex ran interactively with `--no-daemon --no-alt-screen --disable hooks -s read-only -a never`; Claude ran interactively with `--safe-mode --tools '' --strict-mcp-config --disable-slash-commands` and an explicit session UUID.
The prompts requested unique text markers and no tool use.
The selected models were left unchanged.

| Path | Running CLI | Consumer observation |
|---|---|---|
| Local tmux | Codex 0.174.0 | Two separate idle submissions completed in the same provider session and process; another submission during a running turn became input to that turn. |
| Local tmux | Claude Code 2.1.336 | The initial input and two later inputs each produced the requested response in the same provider session and process; the last input was submitted while the previous response was pending. |
| Existing SSH alias `oc`, remote tmux | Claude Code 2.1.239 | The exact input appeared in the remote provider transcript; the session recorded `Login expired` instead of the requested marker. |
| Existing SSH alias `ceal-mac`, remote tmux | Claude Code 2.1.322 | The CLI opened its composer but was not logged in; no inference was requested. |

The [probe observations](evidence/2026-12-05-live-cli.json) retain message text, timestamps, provider message and session identities, and unchanged pane process IDs.
They contain only probe messages, not complete session context or account details.
All isolated tmux servers were removed after observation; the original provider transcripts and local captures were retained.
No production session, watcher, hook, or service was restarted or migrated.

## Input behavior

Literal `tmux send-keys -l` appends to an existing composer in both engines.
An unsent marker followed by a simulated external message became one combined draft.
Those draft probes were cleared and remained absent from both provider transcripts.
An adapter therefore needs an explicit policy for occupied input; the presence of a prompt glyph does not establish that the composer is available.

A rapid Codex input sequence left Enter as a newline instead of submitting.
The first attempt to clear that multiline probe also left a line behind, producing a duplicated first request in the later transcript.
The evidence retains that malformed request; it is not counted as a successful exact-message delivery.
A later empty-composer probe used a named tmux buffer, `paste-buffer -p`, and a separate Enter, and preserved the two intended messages exactly.
The inspected Codex source at `9f2b87495bf979f6c1953cf00c98143981664914`, in `tui/src/bottom_pane/paste_burst.rs`, explicitly suppresses Enter submission during a paste burst.
A fixed delay or a successful tmux command is not a receipt from the CLI.

For the clean Codex busy probe, both user messages have turn ID `01a243f0-b23d-7df1-85cd-c21029ee47e0`.
The final response contains the second marker; a separate completed turn for each message was not observed.
Claude's busy probe instead recorded the first response before recording the queued second user message and its response.
These observations require engine-specific treatment of active turns; they do not establish a universal queue or exactly-once delivery guarantee.

## Earlier runtime comparison

The [runtime source review](<Initial Design Research.md#live-session-delivery>) identifies the earlier delivery owners.
Its `side_wake.py` path recognizes a Codex-style prompt and selected question strings before sending literal text and Enter.
Applied to the captured occupied Codex composer, those predicates recognize a prompt and no question, although the draft is nonempty.
That prompt expression does not recognize the captured Claude `❯` composer; the separate Claude hook path uses `prompt.submit`.
These findings describe the inspected paths, not the coverage of every installed trigger.

## Next adapter boundary

Before implementation, specify target identity, ownership generation, event identity, and the distinction between pending, submitted, observed, and uncertain delivery.
Prove the selected state rules and derive executable predicates through the existing formal workflow.
Keep a message pending when authentication, target identity, or input availability is unresolved.
Treat a question, an occupied draft, and an active turn as distinct states; do not clear another participant's input or answer a question to make delivery progress.
Reconcile a possible submission against provider evidence before retrying it, including after SSH disconnection or main reassignment.

Successful SSH model responses remain unqualified until an authorized remote CLI has working authentication.
Remote Codex delivery, disconnection during submission, interactive-question races, main reassignment, and trigger/service migration remain in the [roadmap](../Roadmap.md#smallest-company).
The next implementation should connect one real trigger to one receiver and its verified result before expanding the mechanism inventory.
