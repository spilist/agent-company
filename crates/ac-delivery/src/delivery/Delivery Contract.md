Delivery sends a conversation's unread input once to the pane that runs the assigned session, through the Overlord daemon on the controller's host.
For an idle OpenCode session whose pane advertises `delivery: "prompt"`, Overlord posts the same text as an idempotent queued prompt to that session's private server without typing.
A readable non-standalone process is `none`; failed or incomplete discovery is `unknown`.
All other delivery uses guarded tmux typing.
A missing pane (`unmatched`) is recorded as a receiver observation, and does not by itself report running work as stopped. A session that has authored a comment or held a grant or commission seat, with no live commission holder, active grant (a work grant on an accepted or cancelled task is inactive), live connection or unfinished assigned task (non-task threads alone do not keep it open), records one `unmatched` observation carrying its sorted pending message IDs and digests as `missed` once a second independent host observation after Overlord's 800 ms scan cache confirms the same targets, ended state, and same complete roster without a matching pane or a pane that could be it with an approximate or missing session ID (`unanswered` stays unknown and keeps its host error), then leaves selection without probing or writing a hook marker until its missed messages change or active authority returns; pending rows and acknowledgements remain untouched so no reader is written on its behalf.
The final check of the ended state and pending versions shares the write transaction with the observation.

It also selects answers to questions asked by main for the current main, including a successor, even when another session owns the conversation.
Acknowledgements identify the actual recipient, and reading an answer as a worker leaves the main route independent.
ac uses Overlord so one program judges pane state and ac holds nothing about a particular agent CLI.
The choice must be reopened if provider session ids change often.

Overlord and ac keep separate browser origins, because Overlord can type into agents while ac renders agent text.
Never make ac's origin one Overlord accepts API requests from.
The controller types for every session, so a fault can reach every pane; the expected session ID limits it to those.
The [Lean definition](spec/Delivery.lean) holds the rules, `ac workspace rules` renders them, and the [operations guide](../../../../web/Workspace.md#deliver-input-through-overlord) owns setup.

## Main handoff

A change of main holder preserves main's own posts and exact receipts as history, and a new holder sees them without fresh delivery.
Explicit assignments keep per-session delivery, including an independent worker route and an answer to main there.
An answer a main wrote or main duty already received is not sent to a later main.
Its question keeps the answer while a successor reads answered questions and owed replies from the workspace.

New comments, amendments without matching receipts and input posted during vacancy stay eligible.
A former main amending its own post after relief is not sent to the successor.
Timestamps are not used as the proof because a clock step would drop a commander message without a trace.

A parked installation request follows the main-only report notice route.
Each pending scan and claim checks active report, integration, observed base, saved review and current installation choice.
The last fetched main ref bounds local knowledge, so a new remote change unobserved by the controller is outside it.
Once the ac queue installs a report main judges, the next action changes from queue to main's assessment.
The queue records one main-only notice keyed by task and report.
A later complete controller request replaces the previous discussion on the same task, report, pull request, head and base.
Across integrations, delivery retires a request only when its confirmed `landing_publication_bindings` row has a known order and another confirmed publication for the same report has a later order.
A repeated lookup keeps the previous order until its own attempt succeeds.
Missing or unordered bindings cannot prove a change of integration.
Amended and malformed requests stay outside both replacement rules.
The notice scan returns retired review request IDs separately from the live notice allowance, and claim recomputes that set in its transaction, so an integration change between a pending read and send drops only the old request while report, wait and correction notices remain.

The notice is included only while report is current and installed, main is its consumer and the Board's `assessing` holds, so a question or recorded wait blocks it.
The scan uses the Board's own row, and a three-hour premortem notice names the same action but is not typed while this notice is deliverable or acknowledged.

The [recipient rules](spec/Delivery/Recipient.lean) use [binding history](../../../ac-threads/src/threads/main_history.sql) in request order rebuilt each read.
Main's hook always asks the server to claim its input.
A skip from a published negative could hide a commander message committed between the read and the publication.
Another session's hook reads its own marker first, so a session with no marker starts no request.

## Readiness and selection

Remote busy detail shows only `working` or `needs_you`, and `Overlord NAME %NUMBER` only for ASCII identifier names and numeric pane ids.
Other names stay routable but show only state, with no URL, screen or credential.
Peers are read one after another with no limit on their number, so each silent peer adds up to two seconds to a pass.
Add a bound before the peer list grows large.

## The typed text

The first line is `Agent Company delivery` and delivery id.
The second names conversation, kind and earlier comment count, which the receiver reads with `ac workspace show`.
Each selected message follows oldest first with author, time and id, marked automated when author is, then body with every line quoted.
Control characters other than newline and tab and Unicode line separators are removed so a body cannot write a header or end the paste.

A text holds the oldest unread messages fitting 12288 bytes and at most fifty.
A message too large alone is replaced by a line naming its id, size and `ac workspace show`.
Its final line gives `ac workspace reply THREAD 'TEXT'` and `ac workspace ask THREAD 'TEXT'` (ask needs manage), inside the size budget.

A message leaves with its latest text.
A receiver holds the latest text given, so an amendment before delivery leaves once.
An amendment after giving an earlier text leaves once more as a correction naming when and what it replaces.
Several amendments before delivery are one correction, and an author never receives a correction of its own message.
Before reporting, a [worker](<../../../ac-worker/src/worker/Worker Contract.md#coordinating-active-work>) explicitly acknowledges selected main and commander texts posted or amended after its take on every still-assigned conversation for that task.

The successful request sequence orders take and latest text even at identical timestamps.
Main authorship belongs to the original post across handoffs.
OpenCode requires every selected current text including history, and a worker can wait without reporting.
[Selection](store/selection.rs) checks the reporting session's successful acknowledgements against each latest digest inside the report transaction using the same recipient rules.
A provisional attempt can hide pending input until refusal, so neither attempt nor observation substitutes for a read.

An intervening post or edit rejects the report and lists missing messages and conversations to read together.
Restart preserves requests and a successful replay keeps its receipt, which attests only declared reading, not comprehension or earlier action.
A hand acknowledgement names the digest read and holds that text unless later is already held.
One typed the original and acknowledging after an amendment is still owed the correction once.

A latest amendment that cannot be read fails the claim; the original is not typed in its place.

## Record, send and seen

The attempt with provider session and acknowledgement commit before `POST /api/keys`, carrying `X-Overlord`, no `Origin`, `id`, `submit`, `expect_session_id` and `expect_idle` under a ten-second limit.
`delivery: true` appears only when the pane advertises the prompt channel.
OpenCode then sends an idempotent `msg_...` prompt with `delivery: "queue"`.
Only 400/401/403/404/405/409/413 or pre-send discovery/connection failure is a definite refusal (409 to ac).
408/429, other statuses and post-send transport failures stay uncertain and are never retried.

Optional `model` and `restore_model` fields apply only with guarded prompt delivery.
The model switches first and the prompt sends only after 2xx.
A definite model refusal sends no prompt.
A definite prompt refusal after switch triggers restore within budget, returning a definite refusal naming both or a non-retrying 409 partial state naming paid-model risk.
A prompt-side connection failure after switch stays uncertain.
A 409 means Overlord would not type.

ac does not deliver through `muse session-message`: a restarted Muse keeps its UUID, so that send cannot fence one process.
A refused TCP connection establishes the request could not reach the listener.
In these cases the controller takes back the attempt and acknowledgements, making messages pending again.
A refusal takes back only the text its attempt gave, so the next reading sends it again, a correction as a correction.

If take-back fails, the attempt stays sent and not seen, the record names attempted text as held, and text is never sent again on its own.
The controller records not-delivered when its write succeeds, and if that also fails the page still reads delivered and not seen.
Only a changed amendment makes a message outstanding again; a fresh comment types alone naming the earlier message as not typed here.

A hand-acknowledged text stays held through take-back, including a refused text, because take-back reads the highest text that session acknowledged, so confirmed input is never sent again.
The ten-second limit is shorter than the thirty-second in-flight window, so refusal is read with no other attempt of that session recordable.
The current observation identifies refused messages and digests, and pending rows list selected commander IDs per recipient.
Receiver state, refusal or refused-batch changes are logged so the next observation cannot erase the only evidence.

For unclear input the controller requests a later ANSI frame and logs only cursor coordinates, prompt class and trailing content state.
That sample may differ from the checked frame and never authorizes a send.
If refusal repeats with no response, match message ID and digest in the service log against the attempt and check prompt, cursor or trailing content.
A mismatch on a verified empty frame warrants an Overlord adapter investigation by main.

A draft in the input box repeats one record and one removal per reading, which is accepted.
Any other answer, uncertain transport failure or controller stop after record leaves the attempt sent and not seen with failure stored and shown, never typed again.
Its sender or a person posts again, and a correction author amends with changed text.
The latest attempt is seen when a non-approximate pane running its session shows a `latest_request` containing its id, however late.
The receiver acknowledges nothing.

For OpenCode `latest_request` is the latest delivered `session_message` user text, so a queued inbox item cannot mark seen.
Overlord cuts `latest_request` to 240 characters, so id leads text.
A person typing the id into that pane also marks it seen, which only shortens thirty seconds and is accepted.
ac holds nothing about a particular CLI: detection, state, session ids, input box and paste wrapping belong to Overlord, and every 409 is treated alike.

The conversation archive attributes a row naming a recorded delivery of its own session to ac whether or not seen here.
Typing is not reading, completion or knowledge incorporation, and a typed text grants no authority.
A Codex terminal with a read-only sandbox blocks `ac workspace` connections.
Codex takes Enter inside a rapid paste burst as newline, so paste through a named tmux buffer with `paste-buffer -p` and send Enter separately.

## The hook channel

Input the commander wrote for a session whose [adapter](<../../../ac-sessions/src/conversations/Conversation Contract.md#agent-adapters>) reports a character limit also enters a running turn through that session's hook as additional context at its next tool boundary or stop, which then continues.
Nothing is typed for it, and idle delivery stays as above.
At every reading the controller alone writes `$XDG_RUNTIME_DIR/agent-company/pending/PROVIDER_SESSION`, holding loopback endpoint and session credential path, for sessions with such unread input.

It removes unneeded markers only when both endpoint and stored credential path match.
A marker left by another store on a reused port or another port stays until removed by hand.

`ac conversations pending AGENT`, configured for tool boundaries and stop under five seconds, starts no child unless a marker name occurs in the event.
With one it hands the event to the context hook's verified generation.
There `ac` refuses any moment a subagent raised and otherwise makes one authenticated `POST /api/hook-claims` under two seconds for an adapter with mid-turn limit.

For reply checks the controller remembers only the last empty answer keyed by authenticated actor, provider session, peer support and data version.
A change, restart or missing version forces a fresh read, nonempty answers are always freshly read, and input claims never use the shortcut.
A claim is granted inside the transaction recording attempt and acknowledgements, only to the registered provider session with unread input and no attempt in flight.
The [server](../../../ac-cli/src/workspace/server.rs) must pass the notice rules and the retired-worker check, and both run inside that transaction.
Delivery owns the temporary tables its selection reads; the caller returns only the IDs of controller notices still awaiting action and names every table that answer depends on, so a changed input ends the reuse of an earlier selection.
Racing hooks get text once and hook and typed send never both go.

The hook text is the typed text of commander messages alone under a first line stating who posted it, where and when, within adapter limit.
It is rendered as additional context and never as a decision.
A hook attempt is never watched or marked seen: the page reads "Handed to the agent's hook at".
If the CLI discards output or a crash or slow answer loses it, words are still shown as handed.

The words arrive as a system reminder a model may weigh below a prompt.
Hook details reach the CLI debug log, so the text is no more secret than a typed one.
A session without tool calls or waiting on a subagent or permission prompt is reached afterwards.
`$XDG_RUNTIME_DIR` is readable by the same OS user only, any process of that user can claim, and any commander-key holder can use this channel.

Only commander messages are handed, so other unread rows skip and type later out of order; Codex waits for idle for ordinary delivery.
A session has a hook only once a claim is recorded for its never-changing provider session.
Before then waiting commander input reads "Mid-turn channel is off: this session's hook has not claimed yet".
Without a writable runtime directory it reads "Mid-turn channel is off: the controller has no writable runtime directory".

## Persistence and verification

Schema 12 is one-way: earlier builds refuse the store and restoring the backup loses later records.
Unsetting `AC_OVERLORD` stops typing without rollback.

Under a short directory lock the exclusive store writer publishes the new route before retiring previous ports, and startup finishes cleanup if the current route already exists.
Removing or replacing a claim requires a regular file named by the digest of its recorded loopback endpoint and an exact session credential path.
Another store's same-named claim stays untouched and only that conversation route is held.

If the shared route directory cannot be created or read, the command reports failure before changing the pending marker.
Readers and publishers refuse conflicting locks.
Automatic selection needs a single regular file named by the recorded endpoint digest, and readers refuse symbolic links there.
Explicit endpoint and credential still bypass discovery.
Power loss, stale files, hostile runtime edits and concurrent older publishers ignoring locks remain unverified.

For existing ambiguity match current endpoint and credential path to active registration.
Retire only after confirming the filename hashes the loopback endpoint and matching disposable capture directory is gone, preserving live, unrelated and unverified routes.
Verify the pending marker, inspect the hook and test the next genuine reply.

The controller keeps bound main's hook marker independent of delivery or reply state and refreshes it before a successful workspace command returns.
Before blocking, the hook checks PATH `ac` advertises reply and resolve support (v1), otherwise warns and permits tool use.

At Stop it lists outstanding replies and blocks at most three consecutive times for the same list.
After that it permits Stop, says so once per unanswered message ID and digest, and the dashboard still shows replies.
A changed list starts a new count and the limit is said again only for a new message, while peer requests leave tools available regardless of age.

For a commander message at least three minutes old, PreToolUse denies tool calls except simple `ac workspace reply`, `ask`, `resolve` or `show`.
The overdue gate starts no earlier than installation or upgrade, and PostToolBatch cannot prevent completed action.
Hosted tools and input to an already running `write_stdin` session are outside PreToolUse coverage.
Codex Stop continues the turn with the reason.

The allowance reads commands as sh, bash and zsh would.
Single-quoted text may hold any character including `; ( ) $` and newlines.
An unquoted control operator, redirection, substitution, glob or expansion (including zsh `=command` at word start), an unescaped `$` or backtick in double quotes, or a second form refuses it.
Deny and Stop both state that form so punctuation cannot lock main out of clearing it.

This is a local hook guard, not an authorization boundary: a missing marker, untrusted or disabled hook, or one killed at its limit can leave a gap.
If reply check fails the hook permits tool use and reports failure stage or HTTP status without response body, and each call still checks.
A Claude main usually receives a reply-check failure first at PreToolUse, which carries no context, so its model learns of it at the next first Stop.
Post-header failures other than stalls, remote proxies and concurrent marker races remain unqualified.

The tool and Stop channels are remembered separately because an agent may hear only one of them.
Hook output tests cannot establish trust, installation or receipt in a running CLI.

Codex uses the same Stop and PreToolUse decisions where its interface supports them.
A trusted main hook before a supported tool call adds a short instruction to read `owed_replies` as main and reply on the workspace page.
It uses [nonblocking additional context](https://developers.openai.com/codex/hooks/) only when the list changes and is nonempty, with the overdue gate first.
The instruction has no message text or identifiers, creates no delivery, acknowledgement or reply, and cannot wake an idle session.

## Idle main reminder

A reminder yields to any commander message still pending for main when the controller reserves it.
When current main has unanswered commander messages or explicit peer requests after ordinary delivery, the controller continues observing Overlord.
It sends conversation IDs and `ac workspace reply` commands (and `ask` for a decision) to the one exact, idle, question-free pane that an ordinary delivery would type into, on whichever machine holds it.

It groups outstanding IDs and digests by conversation.
Unchanged groups wait 180 seconds, and a change is eligible immediately subject to the shared 30-second in-flight fence.
The reminder is bounded to 12,288 bytes with unfitted debts remaining eligible.
The store reserves the attempt before sending even on uncertain response, keeping at most one reservation per conversation.
A refusal dates it 30 seconds back so it holds up no other message, and the next attempt follows after 150 seconds.

The same `expect_session_id` and `expect_idle` guards ordinary delivery and the reminder including Overlord's empty-input check.
The reminder follows an ended turn and does not itself prevent ending.
It names no delivery, so a message that holds the reminder and nothing else is read as sent by ac, and one with added words stays the person's.

## Terminal words

What each main heard in its terminal while it held the role is copied, with the closing replies, into its own conversation (`terminal-word-*`) as an ordinary commander message and answer.
A reply to an utterance already stored before this change stays in that utterance's existing conversation (`terminal-thread-*`).
A tenure is read until a day after it ended, because its last words can arrive after the role moved; words said before or after a tenure are not copied.
Words that no reply follows are delivered to the next main; what follows is decided by when it was said, never by when it was copied.
The server copies them on its own two-second pass, adding only what the conversation lacks; a screen read neither writes them nor waits for the log.
A large log that grew is read whole again only when its new part holds a person's words or a finished answer, or is too long to look through; until then its state reads unverified.
A reply answers the message whose turn it closed; an earlier utterance in the same session that a later terminal reply follows is also cleared from unanswered delivery and Recent, without showing the later reply as its own answer.
The words reached main as they were typed, so they start acknowledged, owe no web reply and are left out of the brief and the home's open requests.
Main promises against one by naming its comment from `ac workspace show`.
An answer copied this way starts read, because the commander saw it in the terminal.

A conversation without a task is finished when it has no owed reply, open question or open promise; terminal words count as owed until someone replies after them.
Recent folds a finished conversation once its answers are read, and an answered terminal utterance folds the same way; an unanswered one stays open.
A per-utterance terminal thread (`terminal-word-*`) is omitted from the `other` whiteboard (and from scoped `other` reads) unless selected, assigned to a goal, or holding an open question, raised frame, publication or attention mark.
Older utterances stored together in `terminal-thread-*` remain readable without migration and stay grouped in Recent while that conversation has more than one message.
Recent reads the newest 50 terminal words apart from the newest 50 written on the page.

### A connected terminal

The commander can connect one session they opened by hand to a conversation that main holds, and nothing else connects one.
Connecting registers the session when needed and assigns it the conversation; the server marks that receipt `origin: connect`.
The connection lasts from that receipt to the next assignment or return of the same conversation in the request log.
While it lasts, no session of the same provider session takes a second conversation, a grant or a main commission until the commander disconnects it; one rule refuses that inside the transaction of every command and tells the board why a terminal cannot connect.
The same pass copies what the commander typed in that terminal and the closing answers, only when both were said inside the connection, whoever holds the conversation when the pass runs; so words from a gap or an answer finished after disconnecting are never copied, and a restart loses nothing.

The connected session is typed commander text whose latest version nobody had read, and everything written or amended after connecting.
Its typed text asks for an answer in the terminal; the pass finds that answer by the delivery id the text names and stores it with the version of each message it answers, so a later amendment is typed and answered again.
The mid-turn hook is handed nothing for it, neither a marker nor a claim, because text handed over by a hook leaves no turn whose answer could be found.
Typing into it and moving its conversation exclude each other, so nothing is typed after a disconnect has answered; every other delivery and route change goes on meanwhile.
The claim reads the connection in its own transaction and leaves the text for a later round when a move is waiting; a move carries the generation its caller read, so it cannot miss a connection made before that reading.

After a disconnect main receives the versions nobody answered; copied words owe no web reply and stay out of the brief and the home.
When the session ends, the connection stays and nothing is typed until that session runs again or the commander disconnects.
Request keys that start with `terminal-` are refused, because that prefix marks a copy.

Muse Code 1.4 documents a [Stop hook](https://meta-models.github.io/muse-code-sdk/1.4/guides/extend/hooks/) that can continue a turn with a configurable consecutive-continuation limit.
OpenCode documents [plugin subscriptions to `session.idle`](https://opencode.ai/docs/build/plugins/migrate-v1/) and other hooks, which alone does not establish a blocking Stop hook; neither is an installed integration or qualification.
