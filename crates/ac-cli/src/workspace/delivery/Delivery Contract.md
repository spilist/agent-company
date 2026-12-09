Delivery types a conversation's unread input, once, into the pane that runs the assigned session, through the overlord daemon on the controller's host.
The [adoption design](<../../../../../docs/design/Overlord Adoption.md>) records the choice and what it replaced; the [Lean definition](../../journal/spec/Delivery.lean) holds the rules, `ac workspace rules` renders them, and the [operations guide](../../../../../web/Workspace.md#deliver-input-through-overlord) owns setup.

## Readiness and selection

The controller holds `AC_OVERLORD`; without it nothing is sent and pending input says so.
Every two seconds, while input is pending or an attempt is in flight, it reads `GET /api/sessions?watcher=1` with a two-second limit and requires `pane`, `state`, `state_approx`, `pending_questions`, `session_id` and `latest_request` of every pane.
A receiver is ready when overlord answered and exactly one pane has the registered provider session as `session_id`, and that pane is not approximate, is `idle` and has no pending question.
Each other case is its own reason, stored once per change with overlord's state word or error and shown beside the pending input: unconfigured, unanswered, unmatched, ambiguous, approximate, busy or question.
The pane and host are never configured, and nothing rebinds a session whose provider session changed.
A conversation is due when the commander or a session of a provider engine wrote any of its unread input, or its oldest unread message is at least as old as its [hold](<../../../../../docs/design/Delivery Class.md>); a conversation without a hold and a stored time that cannot be read are due.
A send needs a ready receiver, a due conversation and no attempt for that session that is unseen and younger than thirty seconds.
Among due conversations those without a hold or with direct input go first, then the one whose unread input is oldest, and one reading sends at most one text to a session.

## The typed text

The first line is `Agent Company delivery` and the delivery id; the second names the conversation, its kind and the number of earlier comments, which the receiver reads with `ac workspace show`.
Each selected message follows, oldest first: a line with its author, time and id, marked automated when its author is neither the commander nor a provider session, then its body with every line quoted.
Control characters other than newline and tab and the Unicode line separators are removed, so a body can neither write a header nor end the paste.
A text holds the oldest unread messages that fit 12288 bytes, at most fifty, and a message that cannot fit alone is replaced by one line naming its id, size and `ac workspace show`.

## Record, send and seen

The attempt, with its pane and provider session, and the acknowledgement of its messages for that session commit before `POST /api/keys`, which carries `X-Overlord`, no `Origin`, the delivery as `id`, `submit`, `expect_session_id` and `expect_idle` under a ten-second limit.
Overlord answers 409 when the pane no longer runs that session, is not idle or holds a draft; only then, and only for the controller run that asked, the attempt and its acknowledgements are removed and the messages are pending again for the next reading.
Any other answer, no answer, and a controller stop after the record leave the attempt sent and not seen, and it is never typed again; its sender or a person posts again.
An attempt is seen when a pane that runs its session, not approximate, shows a `latest_request` containing its id; the receiver acknowledges nothing.
ac holds nothing about a particular agent CLI: detection, state, session ids, the input box and what a provider wraps around a paste are overlord's, and every 409 is treated alike.
The conversation archive attributes a row naming a recorded delivery of its own session to ac whether or not it was seen here.
Typing is not reading, work completion or knowledge incorporation, and a typed text grants no authority.

## Persistence and verification

Schema 12 rebuilds `workspace_deliveries` with `sent_at` and `seen_at` in place of `phase`, `native_id`, `submitted_at`, `received_at`, `problem` and `recovery`.
An earlier attempt keeps its row: `sent_at` is its submission time, or its creation time when it had none, `seen_at` is its receipt time, and its phase, provider submission, problem and recovery are kept under `legacy` in its document.
The connector observations are dropped and their table becomes `workspace_receivers`; `workspace_delivery_requests` keeps the earlier claims and receipts and is no longer read or written.
An earlier build refuses the store, so a rollback needs the backup taken before the upgrade.

Lean proves, as equivalences, when a receiver is ready, when an attempt is in flight, when a session is occupied, when input is sendable, when an attempt is seen, which messages a text selects and when input is due; the rules are translated to Rust and compared with their definitions by the workspace's single rule comparison.
The [bounded model](../../journal/spec/Delivery.tla) checks that no interleaving of a controller stop, a late answer, a refusal and expiry types a message twice, types before the record or leaves two attempts in flight; three broken variants, sending before recording, undoing without an answer and sharing a session, must each fail.
Unit tests cover the renderer and the migration, and [process tests](../command_test/delivery.rs) drive the controller against a stand-in overlord through each waiting reason, a refusal, one send, a restart, expiry, seen, a held batch and a failed request.
No test reaches a real daemon or pane; overlord's own behaviour was qualified by hand, as the adoption design records.
