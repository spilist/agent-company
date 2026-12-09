---
profile: design
---

On 2026-12-09 the commander wrote a comment for main on the workspace page at 13:16:27Z and it was not typed for more than 18 minutes, because ac types only into a receiver that overlord reports `idle` and main read `working` throughout: it kept handling subagent reports and for a while showed a subagent's permission dialog, while the page read "Waiting: the receiver is not idle".
Main's first duty is conversation with the commander ([roadmap](../Roadmap.md), direction of 2026-12-08), so the rule reaches main least when it is busiest; the commander named this case that day, comments arriving while main was busy with cron jobs or other sessions' messages (conversation `036fee75-d4c8-4406-a018-c8bf51aee459`, event `5564450f-31ea-4a6f-bb42-0b968204837f`).
The consumers are the commander, who must reach a session within a minute, and a receiver whose open prompt must never be answered by a delivery; this note changes one sending rule and asks one guard of overlord; it implements nothing.

## Existing practice

- The legacy page, read only under `~/.cache/ceal-orchestration`, separated writing a comment from sending it, and only a comment with `sent` set entered the outbox (`analyze/report_comment_delivery.py:19-30`, `analyze/report_comments.py:306-321`).
- A sent comment went onto main's Codex queue at once with `thread/queue/add`, whether or not a turn was running, and never through the watch batch (`bin/main_codex.py:178-204`, called with `queued=True` at `bin/main_codex_stdio_worker.py:33`; `bin/main_watch_delivery.py:38`); acceptance was read afterwards from the turn history by its id (`bin/main_codex.py:113-138`).
- Automated lines went at once when urgent and otherwise after 600 seconds of quiet (`bin/main_watch_delivery.py:73`).
- For terminal sessions `bin/side_wake.py` typed whenever the last 14 rows showed a composer and no question (lines 12-13 and 117-124); `WORKING` on line 14 is defined and never checked, so a working session was typed into and a question refused.

What the tuning concluded: the commander's sent words are never gated on idle, automated input is what waits, and only a question on screen stops typing; all three are taken.
Not taken: the Codex queue, removed with the app-server by the commander's decision in [overlord adoption](<Overlord Adoption.md>), and a worker per owed comment that fell back to main (`bin/thread_watch.py:23-58`), which the commander weighed on 2026-12-08 and set aside for main answering.

Overlord, as qualified by hand in that design: a paste into a working Claude Code is queued by the CLI, absorbed into the running turn and never shown in `latest_request`; in Codex it steers the turn; at a question or approval it is the answer; onto a draft it is joined; `expect_idle` refuses everything but an idle agent with a clear input (`src/daemon/input.rs:59-102`), and `input_clear` is the adapter's reading of the screen, false at a menu or dialog (`src/file_state/input_box.rs:83`).

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| A person's unread input that has waited 30 seconds is typed into a working receiver under a guard that needs no question and a clear input | The commander reaches a busy session in about half a minute; the words join the running turn, as when the commander types in the pane; such a text is not confirmed by `latest_request`. | Legacy queue and `side_wake.py`; the qualification above. |
| No mechanism: main delegates, returns to idle and never runs a long turn | Still the first remedy and costs nothing, but nothing enforces it and every subagent report is a turn. | Today's main delegated all work and read `working` for 18 minutes. |
| A separate run answers the comment | Main stays free, but the answerer lacks the commander's earlier threads. | The commander on 2026-12-08: unsure that "anyone can answer" is best; main's role is the conversation. |
| The adapter reports whether its agent queues or steers, and a steering agent waits for idle | One more reported fact and a Codex main as unreachable as today. | Both agents take the text into the running turn; the commander's own typing does the same. |

## Smaller alternative

Considered: sending a person's input with `expect_session_id` alone, which needs no overlord change; dropped because today's permission dialog was reported `working`, so only the screen reading keeps Enter from answering it or a draft from being joined.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| `receiver` gains `working` for one certain pane whose state is `working`, with no question and no attempt in flight; every other state that is not idle stays `busy` | Lean | | |
| `sendable known owed pressing`: owed, and ready, or working and pressing; pressing is unread input in that conversation written by a person, an author without a session engine, at least 30 seconds ago | Lean | | |
| The guard ac sends is `expect_idle` to a ready receiver and `expect_clear` to a working one, and the attempt records which | Lean | | |
| Labels: "Waiting: the receiver is working; your message is typed into its turn at TIME" and, for an attempt typed that way and unseen, "Typed into the running turn" | Lean | | |
| `expect_clear` in overlord: exact session, state `idle` or `working`, no pending question, `input_clear` true, and a second screen reading between the paste and Enter | Handwritten | It is overlord's code, and reading a provider's screen is the adapter's. | Overlord's unit tests and the observation below. |

## Recommendation

Adopt the first option, with the second as main's standing practice in the relieve skill.

1. Only a person's input is typed into a working receiver; an agent's direct question and automated input wait for idle, since other sessions' messages are what occupied main; an agent that takes no typed input while working reports `input_clear` false or absent and is refused, so ac holds no agent name and no capability flag; Codex steering is accepted for the commander's own words.
2. A text typed into a running turn is marked seen only if `latest_request` ever names it, and otherwise it reads "Typed into the running turn" and main's reply is the confirmation, as text left in the box makes every later send refuse with "input is not clear"; one text per session per 30 seconds holds, `seen` is unchanged, and later comments leave together in the next text.
3. The wait before the fallback is 30 seconds, the existing in-flight constant; a receiver that turns idle sooner gets the text as its own turn.
4. ac raises no push for the commander's own message and marks no pane; a question that blocks typing is overlord's own push, and the dialog that read `working` today is reported upstream as an adapter defect.

Upstream: one pull request to corca-ai/overlord, "Let /api/keys type into a working agent whose input is clear", adding `expect_clear`, about 60 lines and 50 of tests; ac sends `{"expect_session_id", "expect_clear": true}`, and the estimates for ac are Lean about 25, handwritten Rust about 30, page about 8, process tests about 50, contract about 6; no schema change, since the attempt's document holds the guard.
The second screen reading narrows and does not close the moment in which a dialog appears before Enter; reconsider if one is ever answered, or if main still reads working for minutes once it delegates.
Open for the commander: whether an agent's direct question may also be typed into a working main (recommended: no), and whether the wait should be zero as in the legacy queue (recommended: 30 seconds).

## Acceptance

On a throwaway Claude Code pane and a throwaway Codex pane, each running a long turn, a comment written by a person on the page is typed between 30 and 35 seconds later and the agent's next output takes it into account.
With a permission dialog, a question, a slash menu and a draft on screen in turn, nothing is typed, the page names the reason, and the prompt is unanswered; an agent's comment and a `watch` event to the same working pane are typed only after the turn ends.
