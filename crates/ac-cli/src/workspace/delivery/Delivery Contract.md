Delivery sends a conversation's unread input once to the pane that runs the assigned session, through the Overlord daemon on the controller's host.
For an idle OpenCode session whose pane advertises `delivery: "prompt"` (a readable non-standalone process is `none`; failed or incomplete discovery is `unknown`), Overlord posts the same text as an idempotent queued prompt to that session's private server without typing; all other delivery uses guarded tmux typing.

It also selects answers to questions asked by main for the current main, including a successor, even when another session owns the conversation; acknowledgements identify the actual recipient, and reading an answer as a worker leaves the main route independent.
ac uses Overlord so one program judges pane state and ac holds nothing about a particular agent CLI; the choice must be reopened if provider session ids change often.

Overlord and ac keep separate browser origins, because Overlord can type into agents while ac renders agent text; never make ac's origin one Overlord accepts API requests from.
The controller types for every session, so a fault can reach every pane; the expected session ID limits it to those.
The [Lean definition](../../journal/spec/Delivery.lean) holds the rules, `ac workspace rules` renders them, and the [operations guide](../../../../../web/Workspace.md#deliver-input-through-overlord) owns setup.

## Main handoff

A change of main holder preserves main's own posts and exact receipts as history, and a new holder sees them without fresh delivery.
Explicit assignments keep per-session delivery, including an independent worker route and an answer to main there; an answer a main wrote or main duty already received is not sent to a later main, and its question keeps the answer while a successor reads answered questions and owed replies from the workspace.

New comments, amendments without matching receipts and input posted during vacancy stay eligible; a former main amending its own post after relief is not sent to the successor.

A parked installation request follows the main-only report notice route.
Each pending scan and claim checks active report, integration, observed base, saved review and current installation choice; the last fetched main ref bounds local knowledge, so a new remote change unobserved by the controller is outside it.
Once the ac queue installs a report main judges, the next action changes from queue to main's assessment, and the queue records one main-only notice keyed by task and report.

The notice is included only while report is current and installed, main is its consumer and the Board's `assessing` holds, so a question or recorded wait blocks it; the scan uses the Board's own row, and a three-hour premortem notice names the same action while not typed while this notice is deliverable or acknowledged.

The [recipient rules](../../journal/spec/Delivery/Recipient.lean) use [binding history](main_history.sql) in request order rebuilt each read.

## Readiness and selection

Remote busy detail shows only `working` or `needs_you`, and `Overlord NAME %NUMBER` only for ASCII identifier names and numeric pane ids; other names stay routable but show only state, with no URL, screen or credential.

## The typed text

The first line is `Agent Company delivery` and delivery id; the second names conversation, kind and earlier comment count, which the receiver reads with `ac workspace show`.
Each selected message follows oldest first with author, time and id, marked automated when author is, then body with every line quoted.
Control characters other than newline and tab and Unicode line separators are removed so a body cannot write a header or end the paste.

A text holds the oldest unread messages fitting 12288 bytes and at most fifty; a message too large alone is replaced by a line naming its id, size and `ac workspace show`.
Its final line gives `ac workspace reply THREAD 'TEXT'` and `ac workspace ask THREAD 'TEXT'` (ask needs manage), inside the size budget.

A message leaves with its latest text; a receiver holds the latest text given, so an amendment before delivery leaves once, while an amendment after giving an earlier text leaves once more as a correction naming when and what it replaces; several amendments before delivery are one correction, and an author never receives a correction of its own message.
Before reporting, a [worker](<../worker/Worker Contract.md#coordinating-active-work>) explicitly acknowledges selected main and commander texts posted or amended after its take on every still-assigned conversation for that task.

The successful request sequence orders take and latest text even at identical timestamps; main authorship belongs to the original post across handoffs.
OpenCode requires every selected current text including history, and a worker can wait without reporting.
[Selection](store/selection.rs) checks the reporting session's successful acknowledgements against each latest digest inside the report transaction using the same recipient rules.
A provisional attempt can hide pending input until refusal, so neither attempt nor observation substitutes for a read.

An intervening post or edit rejects the report and lists missing messages and conversations to read together; restart preserves requests and a successful replay keeps its receipt, which attests only declared reading, not comprehension or earlier action.
A hand acknowledgement names the digest read and holds that text unless later is already held; one typed the original and acknowledging after an amendment is still owed the correction once.

A latest amendment that cannot be read fails the claim; the original is not typed in its place.

## Record, send and seen

The attempt with provider session and acknowledgement commit before `POST /api/keys`, carrying `X-Overlord`, no `Origin`, `id`, `submit`, `expect_session_id` and `expect_idle` under a ten-second limit.
`delivery: true` appears only when the pane advertises the prompt channel; OpenCode then sends an idempotent `msg_...` prompt with `delivery: "queue"`, and only 400/401/403/404/405/409/413 or pre-send discovery/connection failure is a definite refusal (409 to ac); 408/429, other statuses and post-send transport failures stay uncertain and are never retried.

Optional `model` and `restore_model` fields apply only with guarded prompt delivery: the model switches first and the prompt sends only after 2xx; a definite model refusal sends no prompt, and a definite prompt refusal after switch triggers restore within budget, returning a definite refusal naming both or a non-retrying 409 partial state naming paid-model risk; a prompt-side connection failure after switch stays uncertain.
A 409 means Overlord would not type.

ac does not deliver through `muse session-message`: a restarted Muse keeps its UUID, so that send cannot fence one process.
A refused TCP connection establishes the request could not reach the listener; in these cases the controller takes back the attempt and acknowledgements, making messages pending again.
A refusal takes back only the text its attempt gave, so the next reading sends it again, a correction as a correction.

If take-back fails, the attempt stays sent and not seen, the record names attempted text as held, and text is never sent again on its own; the controller records not-delivered when its write succeeds, and if that also fails the page still reads delivered and not seen.
Only a changed amendment makes a message outstanding again; a fresh comment types alone naming the earlier message as not typed here.

A hand-acknowledged text stays held through take-back, including a refused text, because take-back reads the highest text that session acknowledged, so confirmed input is never sent again.
The ten-second limit is shorter than the thirty-second in-flight window, so refusal is read with no other attempt of that session recordable.
The current observation identifies refused messages and digests, and pending rows list selected commander IDs per recipient.
Receiver state, refusal or refused-batch changes are logged so the next observation cannot erase the only evidence.

For unclear input the controller requests a later ANSI frame and logs only cursor coordinates, prompt class and trailing content state; that sample may differ from the checked frame and never authorizes a send.
If refusal repeats with no response, match message ID and digest in the service log against the attempt and check prompt, cursor or trailing content; a mismatch on a verified empty frame warrants an Overlord adapter investigation by main.

A draft in the input box repeats one record and one removal per reading, which is accepted.
Any other answer, uncertain transport failure or controller stop after record leaves the attempt sent and not seen with failure stored and shown, never typed again; its sender or a person posts again, and a correction author amends with changed text.
The latest attempt is seen when a non-approximate pane running its session shows a `latest_request` containing its id, however late; the receiver acknowledges nothing.

For OpenCode `latest_request` is the latest delivered user text, so a queued inbox item cannot mark seen.
Overlord cuts `latest_request` to 240 characters, so id leads text; a person typing the id into that pane also marks it seen, which only shortens thirty seconds and is accepted.
ac holds nothing about a particular CLI: detection, state, session ids, input box and paste wrapping belong to Overlord, and every 409 is treated alike.

The conversation archive attributes a row naming a recorded delivery of its own session to ac whether or not seen here.
Typing is not reading, completion or knowledge incorporation, and a typed text grants no authority.
A Codex terminal with a read-only sandbox blocks `ac workspace` connections.
Codex takes Enter inside a rapid paste burst as newline, so paste through a named tmux buffer with `paste-buffer -p` and send Enter separately.

## The hook channel

Input the commander wrote for a session whose [adapter](<../../conversations/Conversation Contract.md#agent-adapters>) reports a character limit also enters a running turn through that session's hook as additional context at its next tool boundary or stop, which then continues; nothing is typed for it, and idle delivery stays as above.
At every reading the controller alone writes `$XDG_RUNTIME_DIR/agent-company/pending/PROVIDER_SESSION`, holding loopback endpoint and session credential path, for sessions with such unread input.

It removes unneeded markers only when both endpoint and stored credential path match; a marker left by another store on a reused port or another port stays until removed by hand.

`ac conversations pending AGENT`, configured for tool boundaries and stop under five seconds, starts no child unless a marker name occurs in the event; with one it hands the event to the context hook's verified generation, where `ac` refuses any moment a subagent raised and otherwise makes one authenticated `POST /api/hook-claims` under two seconds for an adapter with mid-turn limit.

For reply checks the controller remembers only the last empty answer keyed by authenticated actor, provider session, peer support and data version; a change, restart or missing version forces a fresh read, nonempty answers are always freshly read, and input claims never use the shortcut.
A claim is granted inside the transaction recording attempt and acknowledgements, only to the registered provider session with unread input and no attempt in flight, so racing hooks get text once and hook and typed send never both go.

The hook text is the typed text of commander messages alone under a first line stating who posted it, where and when, within adapter limit, rendered as additional context and never as a decision.
A hook attempt is never watched or marked seen: the page reads "Handed to the agent's hook at", and if the CLI discards output or a crash or slow answer loses it, words are still shown as handed.

The words arrive as a system reminder a model may weigh below a prompt, and hook details reach the CLI debug log, so the text is no more secret than a typed one.
A session without tool calls or waiting on a subagent or permission prompt is reached afterwards.
`$XDG_RUNTIME_DIR` is readable by the same OS user only, any process of that user can claim, and any commander-key holder can use this channel.

Only commander messages are handed, so other unread rows skip and type later out of order; Codex waits for idle for ordinary delivery.
A session has a hook only once a claim is recorded for its never-changing provider session; before then waiting commander input reads "Mid-turn channel is off: this session's hook has not claimed yet", and without a writable runtime directory it reads "Mid-turn channel is off: the controller has no writable runtime directory".

## Persistence and verification

Schema 12 is one-way: earlier builds refuse the store and restoring the backup loses later records; unsetting `AC_OVERLORD` stops typing without rollback.

Under a short directory lock the exclusive store writer publishes the new route before retiring previous ports, and startup finishes cleanup if the current route already exists.
Removing or replacing a claim requires a regular file named by the digest of its recorded loopback endpoint and an exact session credential path; another store's same-named claim stays untouched and only that conversation route is held.

If the shared route directory cannot be created or read, the command reports failure before changing the pending marker; readers and publishers refuse conflicting locks.
Automatic selection needs a single regular file named by the recorded endpoint digest, and readers refuse symbolic links there; explicit endpoint and credential still bypass discovery.
Power loss, stale files, hostile runtime edits and concurrent older publishers ignoring locks remain unverified.

For existing ambiguity match current endpoint and credential path to active registration; retire only after confirming the filename hashes the loopback endpoint and matching disposable capture directory is gone, preserving live, unrelated and unverified routes; verify the pending marker, inspect the hook and test the next genuine reply.

The controller keeps bound main's hook marker independent of delivery or reply state and refreshes it before a successful workspace command returns.
Before blocking, the hook checks PATH `ac` advertises reply and resolve support (v1), otherwise warns and permits tool use.

At Stop it lists outstanding replies and blocks at most three consecutive times for the same list; after that it permits Stop, says so once per unanswered message ID and digest, and the dashboard still shows replies; a changed list starts a new count and the limit is said again only for a new message, while peer requests leave tools available regardless of age.

For a commander message at least three minutes old, PreToolUse denies tool calls except simple `ac workspace reply`, `ask`, `resolve` or `show`; the overdue gate starts no earlier than installation or upgrade, and PostToolBatch cannot prevent completed action.

The allowance reads commands as sh, bash and zsh would: single-quoted text may hold any character including `; ( ) $` and newlines, while an unquoted control operator, redirection, substitution, glob or expansion (including zsh `=command` at word start), an unescaped `$` or backtick in double quotes, or a second form refuses it.
Deny and Stop both state that form so punctuation cannot lock main out of clearing it.

This is a local hook guard, not an authorization boundary: a missing marker, untrusted or disabled hook, or one killed at its limit can leave a gap.
If reply check fails the hook permits tool use and reports failure stage or HTTP status without response body, and each call still checks.
Post-header failures other than stalls, remote proxies and concurrent marker races remain unqualified.

Codex uses the same Stop and PreToolUse decisions where its interface supports them; a trusted main hook before a supported tool call adds a short instruction to read `owed_replies` as main and reply on the workspace page.
It uses [nonblocking additional context](https://developers.openai.com/codex/hooks/) only when the list changes and is nonempty, with the overdue gate first; the instruction has no message text or identifiers, creates no delivery, acknowledgement or reply, and cannot wake an idle session.

## Idle main reminder

A reminder yields to any commander message still pending for main when the controller reserves it.
When current main has unanswered commander messages or explicit peer requests after ordinary delivery, the controller continues observing Overlord and sends conversation IDs and `ac workspace reply` commands (and `ask` for a decision) to the one exact, idle, question-free pane.

It groups outstanding IDs and digests by conversation; unchanged groups wait 180 seconds, a change is eligible immediately subject to the shared 30-second in-flight fence, and the reminder is bounded to 12,288 bytes with unfitted debts remaining eligible.
The store reserves the attempt before sending even on uncertain response, keeping at most one reservation per conversation; a refusal dates it 30 seconds back so it holds up no other message and the next attempt follows after 150 seconds.

The same `expect_session_id` and `expect_idle` guards ordinary delivery and the reminder including Overlord's empty-input check; the reminder follows an ended turn and does not itself prevent ending.

Muse Code 1.4 documents a [Stop hook](https://meta-models.github.io/muse-code-sdk/1.4/guides/extend/hooks/) that can continue a turn with a configurable consecutive-continuation limit; OpenCode documents [plugin subscriptions to `session.idle`](https://opencode.ai/docs/build/plugins/migrate-v1/) and other hooks, which alone does not establish a blocking Stop hook; neither is an installed integration or qualification.
