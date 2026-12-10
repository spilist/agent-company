Delivery types a conversation's unread input, once, into the pane that runs the assigned session, through the overlord daemon on the controller's host. It also selects answers to questions asked by main for the current main, including a successor, even when another session owns the conversation. Acknowledgements are per recipient, so reading an answer in one session does not clear it for another.
The [adoption design](<../../../../../docs/design/Overlord Adoption.md>) records the choice and what it replaced; the [Lean definition](../../journal/spec/Delivery.lean) holds the rules, `ac workspace rules` renders them, and the [operations guide](../../../../../web/Workspace.md#deliver-input-through-overlord) owns setup.

## Readiness and selection

The controller holds `AC_OVERLORD`; without it nothing is delivered and pending input says so.
Every two seconds, while input is pending or an attempt is in flight, it reads `GET /api/sessions?watcher=1` with a two-second limit and requires `pane`, `state`, `state_approx`, `pending_questions`, `session_id` and `latest_request` of every pane.
A receiver is ready when overlord answered and exactly one pane has the registered provider session as `session_id`, and that pane is not approximate, is `idle` and has no pending question.
Each other case is its own reason, stored once per change with overlord's state word or error and shown beside the pending input: unconfigured, unanswered, unmatched, ambiguous, approximate, busy, question, or occupied while an earlier text to that session is in flight.
ac decides busy, approximate and question itself before asking, although overlord would refuse them too, so that a receiver that is plainly not ready costs no record and undo at every reading.
The pane and host are never configured, and nothing rebinds a session whose provider session changed.
A conversation is due when a non-automated author wrote any of its unread input, or its oldest unread message is at least as old as its [hold](<../../../../../docs/design/Delivery Class.md>); a conversation without a hold and a stored time that cannot be read are due.
An author is automated when its session's engine is one of ac's own reporter kinds, `watch` and `systemd`; these are ac's names, every other engine is an agent, and no agent is listed anywhere.
A send needs a ready receiver, a due conversation and no attempt for that session that is unseen and younger than thirty seconds.
Among due conversations those without a hold or with direct input go first, then the one whose unread input is oldest, and one reading sends at most one text to a session.

## The typed text

The first line is `Agent Company delivery` and the delivery id; the second names the conversation, its kind and the number of earlier comments, which the receiver reads with `ac workspace show`.
Each selected message follows, oldest first: a line with its author, time and id, marked automated when its author is, then its body with every line quoted.
Control characters other than newline and tab and the Unicode line separators are removed, so a body can neither write a header nor end the paste.
A text holds the oldest unread messages that fit 12288 bytes, at most fifty, and a message that cannot fit alone is replaced by one line naming its id, size and `ac workspace show`. Its final line gives `ac workspace reply THREAD 'TEXT'` for the same conversation; the line is included in the size budget.
A message always leaves with its latest text.
A receiver holds the latest text it was given of each message, so a message its author amended before the receiver was given it leaves once, like any other.
A message amended after the receiver was given an earlier text is unread again and leaves once more, as a correction: its line adds that its author corrected it, when, and that it replaces the text the receiver was given.
Several amendments made before that text leaves are one correction, and an author is never sent a correction of its own message.
A session that acknowledges a message by hand names the digest of the text it read and then holds that text, unless it already holds a later one; a session that was typed the original and acknowledges it after an amendment is therefore still owed the correction, once.
A latest amendment that cannot be read fails the claim; the original is not typed in its place.

## Record, send and seen

The attempt, with its provider session, and the acknowledgement of its messages for that session commit before `POST /api/keys`, which carries `X-Overlord`, no `Origin`, the delivery as `id`, `submit`, `expect_session_id` and `expect_idle` under a ten-second limit.
Overlord answers 409 when it would not type, whatever its reason; only then, and only for the controller run that asked, the attempt and its acknowledgements are removed and the messages are pending again for the next reading.
A refusal takes back only the text its attempt gave: the receiver then holds what that attempt corrected, or nothing for a first text, so the next reading sends it again, a correction as a correction.
A later text the receiver acknowledged in that moment stays held; an acknowledgement of the refused text itself is dropped with it, which is accepted.
The ten-second limit is shorter than the thirty seconds an attempt is in flight, so a refusal is read while no other attempt of that session can have been recorded.
While a draft sits in the input box this repeats, one record and one removal per reading, which is accepted.
Any other answer, no answer, and a controller stop after the record leave the attempt sent and not seen, with the failure stored on it and shown on the page, and it is never typed again; its sender or a person posts again, and the author of a correction amends once more with a changed text.
The latest attempt of a session is seen when a pane that runs its session, not approximate, shows a `latest_request` containing its id, however late; the receiver acknowledges nothing.
Overlord cuts `latest_request` to 240 characters, so the id leads the text; a person who types the id into that pane also marks it seen, which only shortens the thirty seconds and is accepted.
ac holds nothing about a particular agent CLI: detection, state, session ids, the input box and what a provider wraps around a paste are overlord's, and every 409 is treated alike.
The conversation archive attributes a row naming a recorded delivery of its own session to ac whether or not it was seen here.
Typing is not reading, work completion or knowledge incorporation, and a typed text grants no authority.

## The hook channel

Input the commander wrote for a session whose [adapter](<../../conversations/Conversation Contract.md#agent-adapters>) reports a character limit also enters a running turn through that session's own hook, as additional context at its next tool boundary or at its stop, which then continues the turn; nothing is typed for it, typing into an idle receiver stays as above, and the [design](<../../../../../docs/design/Reaching A Busy Receiver.md>) records the choice, the limits and what was observed.
At every reading the controller alone writes `$XDG_RUNTIME_DIR/agent-company/pending/PROVIDER_SESSION`, holding its loopback endpoint and the path of that session's credential, for exactly the sessions with such unread input, and removes every other marker there that names its own endpoint, so a controller sharing the folder keeps its markers and one left by a controller on another port stays until removed by hand.
`.codex/pending-hook.sh`, set for `PostToolBatch` and `Stop` in `.claude/settings.json` under a five-second limit, starts nothing unless a marker's name occurs in the event; with one it hands the event to the context hook's verified generation, where `ac` refuses any moment a subagent raised and otherwise makes one authenticated `POST /api/hook-claims` under a two-second limit.
The controller grants a claim, typed or by hook, inside the transaction that records the attempt and its acknowledgements, only to the registered provider session with unread input and no attempt in flight, so two racing hooks get the text once and a hook claim and a typed send to one session never both go.
The text is the typed text of the commander's messages alone under a first line that states who posted it, where and when, within the adapter's limit; the adapter renders it as additional context and never as a decision.
A hook attempt is never watched or marked seen: the page reads "Handed to the agent's hook at" and its time, which means claimed, and if the CLI discards the output the words are lost and still shown as handed.
Whether a session has the hook is known only from a granted claim: until one is recorded for the session, whose provider session never changes, waiting commander input reads "Mid-turn channel is off: this session's hook has not claimed yet", and without a writable runtime directory it reads "Mid-turn channel is off: the controller has no writable runtime directory".

## Persistence and verification

Schema 12 rebuilds `workspace_deliveries` with `sent_at` and `seen_at` in place of `phase`, `native_id`, `submitted_at`, `received_at`, `problem` and `recovery`.
An earlier attempt keeps its row and document: `sent_at` is its submission time, or its creation time when it had none, and `seen_at` is its receipt time; its phase, provider submission, problem and recovery are dropped and remain in the backup taken before the upgrade.
The connector observations and `workspace_delivery_requests`, the earlier claims and receipts, are dropped, and the observation table becomes `workspace_receivers`.
Schema 12 is one-way: an earlier build refuses the store, and restoring that backup loses what was recorded since; unsetting `AC_OVERLORD` stops all typing without a rollback.

Lean proves, as equivalences, when a receiver is ready, when a session is occupied, when input is sendable, which messages a text selects, which authors are automated, when input is due, when a text is outstanding for a receiver, when it is a correction, what a hand acknowledgement holds and what a refusal takes back, and that a refusal within the answer limit finds its attempt in flight; the rules are translated to Rust and compared with their definitions by the workspace's single rule comparison.
The unread selection is SQL that asks the translated `outstanding` rule for each message through a SQLite function, so the rule has one text.
The [bounded model](../../journal/spec/Delivery.tla) holds, for one session, each message's texts, the text the session is recorded as holding, the texts it read for itself, amendment, hand acknowledgement and the undo that takes a text back.
It checks that no interleaving of a controller stop, a late answer, a refusal, expiry, an amendment and an acknowledgement types one text of a message twice, types before the record, leaves two attempts in flight, records as held a text that no recorded attempt gave and the session did not read, or takes back with a refusal a text that a hand acknowledgement recorded.
Seven broken variants must each fail: sending before recording, undoing without an answer, sharing a session, a hook claim that ignores an attempt in flight, an acknowledgement that records the latest text whatever was read, a refusal that leaves its text held, and a refusal that restores what its attempt corrected whatever is held by then.
The model and its variants run with one message, one amendment, two attempts and two controller runs, the least under which every variant fails, in 1,876 states.
The model takes a refusal to be undone while its attempt is in flight, which the limits above give, and does not hold several sessions, several messages, reassignment or the hold.
Unit tests cover the renderer and the migration, and [process tests](../command_test/delivery.rs) drive the controller against a stand-in overlord through each waiting reason, a refusal, one send, a restart, expiry, seen, a held batch and a failed request, [an amendment](../command_test/amend.rs) before and after its message was given, with a refusal, the author's own message, a hand acknowledgement of an earlier and of the latest text and the refusal of an original whose amendment was acknowledged by hand while it was in flight, and drive the hook entry and the claim through a marker's life, each refusal, two racing hooks and both orders of a hook claim beside a typed send.
No test reaches a real daemon or pane; overlord's own behaviour was qualified by hand, as the adoption design records.

The controller keeps the bound main session's hook marker independent of delivery or reply state and refreshes it before a successful workspace command returns. Before blocking, the hook checks that the `ac` resolved on PATH advertises reply and resolve support; if not, it warns and permits the action. At Stop it lists outstanding replies and blocks at most three consecutive times for the same list; after that it permits Stop and the existing dashboard still shows the replies. A changed list starts a new count. For a reply at least three minutes old, PreToolUse denies tool calls except a simple `ac workspace reply`, `resolve`, or `show` command. The three-minute overdue gate starts no earlier than installation or upgrade, so pre-existing debt has a grace period. PostToolBatch cannot prevent an already completed action. The command allowance rejects shell control operators and substitutions. This is a local hook guard, not an authorization boundary: a missing marker or untrusted or disabled hook can leave a gap. When the controller or credential cannot be read, the hook warns and permits the action. A reached limit does not itself send a debt-specific overlord notification; the normal idle transition may produce an overlord notification when enabled.

Codex uses the same Stop and PreToolUse decisions where its local hook interface supports them. Its [hook documentation](https://developers.openai.com/codex/hooks/) excludes hosted tools and input to an already running `write_stdin` session from PreToolUse; those paths are not covered. Codex Stop continues the turn with the reason. This repository's settings are source configuration, not installation into an operating session.

## Idle main reminder

When the current main has unanswered commander messages after ordinary delivery, the controller continues observing overlord and sends the conversation IDs and their `ac workspace reply` commands to the one exact, idle, question-free pane. Each unchanged debt waits 180 seconds between attempts; a new or amended debt becomes eligible immediately, subject to the shared 30-second in-flight fence. A reminder is bounded to 12,288 bytes, and debts that did not fit remain eligible for a later pass. The store reserves the attempt before sending, including when the response is uncertain, and keeps at most one reservation per conversation. A 409 refusal removes that reservation. The same `expect_session_id` and `expect_idle` request guards ordinary delivery and the reminder, including overlord's empty-input check. This reminder follows an ended turn; it does not itself prevent the turn from ending.

Muse Code 1.4 documents a [Stop hook](https://meta-models.github.io/muse-code-sdk/1.4/guides/extend/hooks/) that can continue a turn, with a configurable limit on consecutive continuations. OpenCode documents [plugin subscriptions to `session.idle`](https://opencode.ai/docs/build/plugins/migrate-v1/) and other hooks; this observation alone does not establish a blocking Stop hook. These are documented capabilities, not an installed integration or qualification of either CLI.

On 2026-12-10 an isolated overlord, tmux socket and workspace store ran Codex as main with its hooks untrusted. The commander message was manually marked acknowledged in the isolated store to isolate the reminder path. With a human draft in the Codex composer, overlord refused the guarded reminder and the draft remained. After the draft was cleared, Codex received the reminder, read the workspace, and used `ac workspace reply` to record `SECOND_ISOLATED_REPLY_OK`; the authenticated workspace view then showed the reply and no owed replies. The controller used fixture web assets, so this observed the page conversation API rather than browser rendering.
