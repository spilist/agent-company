---
profile: design
---

On 2026-12-09 the commander wrote a comment for main on the workspace page at 13:16:27Z and it was not typed for more than 18 minutes, because ac types only into a receiver that overlord reports `idle` and main read `working` throughout, handling subagent reports and for a while showing a subagent's permission dialog.
Main's first duty is conversation with the commander ([roadmap](../Roadmap.md), direction of 2026-12-08), so the rule reaches main least when it is busiest; the commander named this case that day (conversation `036fee75-d4c8-4406-a018-c8bf51aee459`, event `5564450f-31ea-4a6f-bb42-0b968204837f`).
An earlier revision typed into a working pane under a screen reading; the commander judged that wrong, because a misread dialog means Enter approves a command, and it is dropped: typing stays as it is, into an idle receiver with a clear input.
The consumers are the commander, who must reach a session inside its turn, and a receiver whose open prompt no delivery may touch.

## Existing practice

- The legacy page separated writing a comment from sending it (`analyze/report_comment_delivery.py:19-30`, `analyze/report_comments.py:306-321` under `~/.cache/ceal-orchestration`), and a sent comment went onto main's Codex queue at once by the protocol call `thread/queue/add`, mid-turn or not, with no keystroke (`bin/main_codex.py:178-204`, `bin/main_codex_stdio_worker.py:33`).
- Automated lines waited, 600 seconds unless urgent (`bin/main_watch_delivery.py:73`), and terminal typing was one fixed pointer line refused at a question (`bin/side_wake.py:117-124`).
- Taken: the commander's words enter through a structured call and are never gated on idle; not taken: that queue, whose app-server was deleted on 2026-12-09 by [overlord adoption](<Overlord Adoption.md>) and is not added again.
- This checkout already runs `.codex/context-hook.sh` on `UserPromptSubmit` and `SessionStart` for both agents (`.claude/settings.json`, `.codex/hooks.json`), normalized by `hook` in `crates/ac-agents/src/lib.rs` into the moments prompt, start, resume, clear, compact and other; it costs about 55 ms per event.
- Claude Code's hook reference, read on 2026-12-09: `PostToolBatch` runs once after every call of a batch has resolved and before the next model request; `additionalContext` is wrapped in a system reminder at that point, is no chat message, and is cut to a file path and a preview above 10,000 characters; a `Stop` hook returning `{"decision":"block","reason"}` continues the turn, at most eight times in a row; `PermissionRequest` runs when a permission prompt is about to be shown; hooks also run inside subagents, with `agent_id`; that reference documents no way for another process to put a message into an interactive session, and does not say whether a subagent's approval shown in the lead session runs `PermissionRequest`.
- Codex's hook page lists `PostToolUse` with `additionalContext` "added as extra developer context" and a `Stop` block that continues with `reason` as a prompt; this was read, not observed on the installed version.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| The commander's unread input is returned by the receiver's own hook at its next tool boundary, or at its stop, which then continues | No keystroke and no screen; reaches a session inside a turn; the words are context and not a prompt; costs one hook per tool batch. | The hook reference; the legacy queue was also a call. |
| Type into a working pane under a screen guard | Needs no hook, but a wrong reading presses Enter on a dialog's default. | Rejected by the commander on 2026-12-09. |
| Remote Control | The vendor's own path from a phone or browser, for a person; no program interface is documented. | `/remote-control`. |
| Main only delegates and returns to idle | Stays main's practice, but each subagent report is a turn and nothing enforces a gap. | Main read `working` for 18 minutes while delegating. |

## Smaller alternative

Considered: the stop hook alone, which costs nothing per tool call and would have covered today's case of short turns back to back; dropped because one turn with many tool calls runs for tens of minutes, and the check that makes the tool-boundary hook cheap is three lines of shell.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Input goes by the hook exactly when its actor is `commander`, its session's adapter reports a mid-turn channel, and the moment is a tool boundary or a stop of the main thread, not of a subagent; all other input, and all input to other agents, is typed to a ready receiver as today | Lean | | |
| A hook claim needs what a send needs except readiness: unread input and no attempt for that session unseen and younger than thirty seconds; a stop with such input continues the turn | Lean | | |
| The text is the typed text, with a first line saying the commander is speaking now, held under the smaller of 12288 bytes and the adapter's limit | Lean | | |
| The page's reason for a hooked session comes from its last moment: in a turn since TIME, waiting for a permission decision, or stopped | Lean | | |
| The attempt is recorded before the hook prints, and a hook claim and a typed send to one session never both go | TLA+ | | |
| The marker: `$XDG_RUNTIME_DIR/agent-company/pending/SESSION` exists while the commander's input is unread for that hooked session; the controller alone writes and removes it and empties the folder when it starts | Handwritten | It is a file read by a shell before `ac` starts. | A process test that a hook without a marker starts no `ac`, and one that a marker yields exactly one text. |

## Recommendation

Adopt the first option for the commander's input only: an agent's question or an automated line entering a running turn is the interruption that occupied main, and until [workspace authority](<Workspace Authority.md>) attests the commander's speech any holder of the commander key can use this channel.

1. The adapter contract gains three moments, tool boundary, stop and permission request, each with whether a subagent raised it, and the adapter says whether it has a mid-turn channel and its text limit; core names no agent.
2. The hook is a new script: it looks for any file in the marker folder and exits when there is none, measured at 1.5 ms per run on this host against about 55 ms once `ac` starts, which happens only while some session has the commander's input pending.
3. `ac` then asks the controller, which records the attempt and answers the text; seen is set when the hook has written it, which shows that ac handed it to the agent's hook and does not show that the agent kept it, since a timeout or the limit can drop it, nor that the model weighed it.
4. Hook moments replace overlord's `working` and `needs_you` in deciding and explaining the commander's delivery; overlord still shows panes and types into idle ones, and stays free of agent hooks by its own principle.
5. Claude Code has the channel; Codex waits for idle until its hook output is observed on the installed version; Muse Code's `muse session-message send --target SESSION` is a candidate for a later adapter; opencode and agy are unknown.

Limits: the words arrive as a system reminder, which a model may weigh below a prompt, and never as a person's row in the transcript, so ac's delivery record is their archive; a session generating without tool calls, or waiting on a subagent or a permission prompt, is reached only afterwards; a session started outside this checkout's settings has no hook and waits for idle.
Estimates: Lean about 35, TLA+ 15, adapter 30, handwritten Rust 70, shell and settings 30, page 8, process tests 80, contract 10, and no change to overlord; least certain is how the hook's `ac` proves its session to the controller.
Open for the commander: whether a stop with pending input continues the turn, as recommended, or lets it end so that the text is typed as a real prompt, which a queued subagent report can beat.

## Acceptance

On a throwaway Claude Code session started in this checkout, a comment posted by the commander during a turn of several tool calls is in the model's context at the next tool boundary and the model acts on it; one posted during the final generation arrives through the stop.
Nothing is typed in either case, the transcript holds the delivery id once, a subagent's tool boundary delivers nothing, and with no marker the hook returns in under 5 ms.
