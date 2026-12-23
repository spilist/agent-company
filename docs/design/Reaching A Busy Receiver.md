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
- Taken: the commander's words enter through a structured call and are never gated on idle; not taken: that queue, whose app-server was deleted when [Overlord](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) took over delivery and is not added again.
- At design time the checkout ran `.codex/context-hook.sh` on `UserPromptSubmit` and `SessionStart` for both agents (`.claude/settings.json`, `.codex/hooks.json`), normalized by `hook` in `crates/ac-agents/src/lib.rs`; it costs about 55 ms per event, and its output envelope is written in core (`conversations/context_hook.rs`).
- Claude Code's hook reference, read on 2026-12-09: `PostToolBatch` runs once after every call of a batch has resolved and before the next model request; `additionalContext` is wrapped in a system reminder at that point, saved in the transcript and replayed on resume, and replaced by a file path and a preview of 2,000 characters above 10,000; `Stop` accepts it and continues, at most eight times in a row; a hook's default time limit is 600 seconds, and a failed or timed-out hook lets the action proceed; it names `PreToolUse` and `PostToolUse` as running inside subagents with `agent_id`, warns that text framed as an out-of-band command may be surfaced instead of used, and documents no way for another process to put a message into an interactive session; Codex's hook page lists `PostToolUse` with `additionalContext` "added as extra developer context" and a `Stop` block that continues; Codex's part was read, not observed.
- Observed on 2026-12-09 on one throwaway Claude Code 2.1.340 session against a scratch controller: with no marker the hook entry took 2.0 ms at the median of 20 runs; a comment posted during a turn of eight tool calls was claimed at the boundary 2.3 seconds later and the answer carried the line it asked for; one posted during a final generation was claimed at the stop, shown as "Stop hook says", and the turn continued; `PostToolBatch` also fired inside a subagent, with `agent_id`, and nothing was delivered there; a subagent's stop arrived as `SubagentStop`, and no `Stop` carrying `agent_id` was seen; the transcript kept each delivery in three or four attachment and request rows.
- That observation had no overlord, so no typed send could race the hook, the page label was not read in a browser, and it ran before the later repairs, which only process tests cover.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| The commander's unread input is returned by the receiver's own hook at its next tool boundary, or at its stop, which then continues | No keystroke and no screen; reaches a session inside a turn; the words are context and not a prompt; costs one hook per tool batch. | The hook reference; the legacy queue was also a call. |
| Type into a working pane under a screen guard | Needs no hook, but a wrong reading presses Enter on a dialog's default. | Rejected by the commander on 2026-12-09. |
| Remote Control | The vendor's own path from a phone or browser, for a person; no program interface is documented. | `/remote-control`. |
| Main only delegates and returns to idle | Stays main's practice, but each subagent report is a turn and nothing enforces a gap. | Main read `working` for 18 minutes while delegating. |

## Smaller alternative

Considered: the stop hook alone, which costs nothing per tool call and would have covered today's short turns back to back; dropped because one turn with many tool calls runs for tens of minutes, and the check that makes the tool-boundary hook cheap is three lines of shell.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Input goes by the hook exactly when its actor is `commander`, its session's adapter reports a character limit, and the moment, a stop or a tool boundary, was not raised by a subagent; all other input is typed to a ready receiver as today | Lean | | |
| A claim is granted when the registered provider session equals the hook's session id, input is unread, and no attempt for that session is unseen and younger than thirty seconds; a stop with a granted claim continues the turn | Lean | | |
| The text is the typed text under the adapter's limit in characters | Lean | | |
| Its first line states a fact: "The commander posted this on the workspace page at TIME, delivery ID" | Handwritten | It is one fixed sentence around two values, with nothing to prove. | The process test compares the whole text. |
| A hook attempt reads "Handed to the agent's hook at TIME", and commander input for a hooked session without a marker reads "Mid-turn channel is off" with the reason | Lean | | |
| The attempt is recorded before the text is answered, two racing claims get it once, and a claim and a typed send to one session never both go | TLA+ | | |
| The hook's output envelope and the event names behind the two moments | Handwritten | They are one CLI's format, so the adapter renders them and core does not. | Adapter unit tests. |
| A main with tool context support receives a reminder when its observed list of owed replies changes and remains nonempty | Lean | | |
| A local file lock protects the last list digest across simultaneous tool hooks | Handwritten | The lock serializes the read and update using the host filesystem. | Competing processes emit one reminder. Lock contention leaves overdue checks intact. |
| The marker `$XDG_RUNTIME_DIR/agent-company/pending/SESSION`, written by the controller alone, which removes only markers naming its own endpoint | Handwritten | It is a file a shell reads before `ac` starts. | Process tests: no marker starts no `ac`, and a marker yields one text. |

## Recommendation

Adopt the first option for the commander's input only: an agent's question or an automated line entering a running turn is the interruption that occupied main, and until [workspace authority](<Workspace Authority.md>) attests the commander's speech any holder of the commander key can use this channel.

1. The adapter contract gains two moments, tool boundary and stop, a subagent flag on the first, and one optional character limit whose absence means no mid-turn channel; the adapter renders the output, additional context at both moments and never a `decision`, so core holds no envelope and names no agent.
2. The hook is a new script that exits when the marker folder is empty, measured at 1.5 ms per run here against about 55 ms once `ac` starts; the store's change counter cannot replace the marker, because the hook must decide without starting `ac`, and a stale marker costs one refused claim per batch.
3. The marker is named by provider session and holds the controller's endpoint and the path of that session's credential; `ac` refuses an event with an agent id at either moment, then makes one authenticated claim, and the controller in one transaction checks the session, records the attempt and answers the text once; the hook never writes the store.
4. The claim is the only record: the page says handed, not seen, and if the CLI discards the output the words are lost and still shown as handed; settings limit the hook to 5 seconds and the claim to 2, and a hook that fails or times out lets the turn proceed without the text.
5. A stop with pending input continues the turn, as decided, since ending and typing re-creates the race with queued reports that caused the defect; each continuation consumes one claim and the CLI caps continuations, so nothing loops.
6. Claude Code has the channel. Codex waits for idle for ordinary delivery. The [reply reminder](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md#the-hook-channel>) uses its existing tool hook and the same list as Stop to point main to the workspace during a turn. Repeating the same pointer on every tool would fill the context of a busy turn. Muse Code's `muse session-message send --target SESSION` is a candidate for a later adapter. OpenCode and agy are unknown.

Limits: the words arrive as a system reminder, which a model may weigh below a prompt; the transcript keeps them, so the archive imports a row that is not a person's and the adapter must not mark it as one, and hook details also reach the CLI's debug log, so the text is no more secret than a typed one; a session generating without tool calls, or waiting on a subagent or a permission prompt, is reached only afterwards; `$XDG_RUNTIME_DIR` is readable by the same OS user only, any process of that user can claim, and when it is unset or the session started outside this checkout's settings the channel is off and the page says so.
Only the commander's messages are handed, so other unread rows of that conversation are skipped and typed later, out of order; a controller crash after the record, or an answer slower than the hook's two seconds, leaves words shown as handed that never arrived.
Claude Code keeps its session status busy after a turn ends while a background subagent or teammate runs, so overlord reported `working` and nothing was typed for two hours on 2026-12-09; the hook does not cover that quiet wait, which has no tool boundary and no stop, and it is being fixed in overlord's Claude adapter, not here.
Estimates: Lean about 20, TLA+ 15, adapter 20, handwritten Rust 70, shell and settings 30, page 2, tests 50, contract 10, and no change to overlord; nothing is left open for the commander.

## Acceptance

On a throwaway Claude Code session started in this checkout, a comment posted by the commander during a turn of several tool calls is in the model's context at the next tool boundary and the model acts on it; one posted during the final generation arrives through the stop.
Nothing is typed, the transcript holds the delivery id once, and with no marker the hook returns in under 5 ms; the same run records whether `PostToolBatch` runs inside a subagent, where it must deliver nothing, and that a subagent's stop arrives as a different event.
