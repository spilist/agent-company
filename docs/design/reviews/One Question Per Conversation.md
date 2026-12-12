The daily retrospective still asked the commander to decide after he had answered the follow-up.
This diagnosis records the failure at `912ad931` and the [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) now covering it.

## Evidence

The commander's workspace message beginning `ff8fe247` asked whether two decisions were open in the conversation.
The cheapest disconfirmer was the authenticated question list.
The controller's goals question still read waiting while the later question had a recorded answer.
On the seat-loop task, both commander comments beginning `9c51a854` and `ecb2fc29` followed the question and had been acknowledged, yet the question still waited.
This ruled out a missing message as the explanation for the continuing decision.

In the worker slot a temporary HOME under `.worker`, PATH `/usr/bin:/bin`, an empty AC_OVERLORD and a disposable database isolated the probe.
Two different questions in one conversation followed by an answer to the second reproduced the first failure.
The original binary's authenticated commander `workspace show` returned the first question as the sole decision.
Serving the same records with the repair returned an empty list, with the first superseded and the second answered.
The browser tests separately exercise new writes at 390 and 1280 pixels.

## Cause and prevention

At the base revision, `retro.rs:458–484` opened a controller question, `ask_command.rs:39–48` targeted only stale or mending questions, and `conversation.rs:202–266` treated a different ask as independent.
The read at `conversation.rs:20–39` required an explicit replacement link, so answering the second left the first eligible.
The contract allowed this and the board correctly rendered both rows.
One question per conversation must hold at the server even after answering its successor.

| Surface | Gap | Observation that catches it |
|---|---|---|
| `command_test/retro.rs:126` | Only two automatic periods | Ask a follow-up on the controller conversation and answer it |
| `command_test/decisions.rs:38` | An opinion leaves the choice open but main had no review step | Check main's inbox for both acknowledged comments on delegated work |
| `board/mod.rs:332` | Hiding duplicate cards alone leaves old answers possible | Try an old answer and open its link after replacement |
| `retro_questions.rs:14` | Checking only answer and successor misses withdrawal | Withdraw during redo and advance the schedule |

The command tests cover the same failure at direct writes, legacy reads, delegated inboxes and scheduled decisions.
Goal conditions and push capture share the board state.
The meaning of an opinion remains a human judgment, so the signal is a review suggestion.
Answering a specific question, recording an outcome for a comment and acknowledging receipt remain separate actions.
The repair warrants independent review of the transaction and the phone display.
Live installation and cleanup belong to main.
