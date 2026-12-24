Delivery sends a conversation's unread input, once, to the pane that runs the assigned session, through the overlord daemon on the controller's host. For an idle OpenCode session whose pane advertises `delivery: "prompt"` (a readable non-standalone process is `none`; failed or incomplete discovery is `unknown`, not a confirmed unavailable pane), Overlord posts the same text as an idempotent queued prompt to that session's private server without typing into its composer; all other delivery keeps the guarded tmux-typing path. It also selects answers to questions asked by main for the current main, including a successor, even when another session owns the conversation. Acknowledgements identify the actual recipient. Reading an answer as a worker leaves the main route independent.
ac sends through Overlord instead of driving tmux itself, so that one program judges the state of every pane and ac holds nothing about a particular agent CLI.
The assumption most likely to change this choice is that a provider's session id is stable enough to address a session by; if it changes often, this choice must be reopened.
Overlord and ac keep separate browser origins, because Overlord's can type into agents while ac's page renders text that agents wrote; never make ac's origin one that Overlord accepts API requests from.
The controller types for every session, so a fault in it can reach every registered pane; the expected session ID keeps it to those.
The [Lean definition](../../journal/spec/Delivery.lean) holds the rules, `ac workspace rules` renders them, and the [operations guide](../../../../../web/Workspace.md#deliver-input-through-overlord) owns setup.

## Main handoff

On a conversation following main, a change of holder preserves main's own posts and exact receipts as history.
A new holder sees these in the conversation without receiving them again as fresh input.
Explicit session assignments retain per-session delivery, including the independent route for a worker and an answer to main on that worker's conversation.
That answer is asked the same history: one a main wrote, or one main duty already received, is not sent to a later main.
Its question keeps the answer, and a successor reads answered questions and owed replies from the workspace, not from typed text.
A new comment, an amendment without a matching receipt and input posted during a vacancy remain eligible under the usual rules.
A former main that amends its own post on a conversation following main after its relief is still not sent to the successor.

A parked installation request follows the main-only report notice route.
Each pending scan and claim checks the active report, integration, observed base, saved review and current installation choice before including it.
The last fetched main ref bounds local knowledge of the base.
A new remote change that the controller has not observed is outside that bound.
Once the ac queue installs a report that main judges, the next action changes from the queue to main's assessment. The queue records one main-only notice for that change, keyed by task and report, including for a report installed before the notice existed.
Each pending scan and claim includes it only while the report is current and installed, main is its consumer, and the Board's `assessing` holds, so a question or recorded wait still blocks it. The scan builds the Board's own row for the task (`board::work_row`, `GoalWork::hold_report`) and asks it, so the notice reads the same questions, waits and judge as the Board; the row stays unqueued because only installed reports are read (Board `an_installed_report_is_assessed_as_unqueued`). A three-hour premortem notice on the same report names the same action. It is not typed while this notice can still be delivered or after main has acknowledged it.

Automatic delivery skips an unchanged duty post when the matching occurrence has ended and the author matches [duty accounting](../duty/mod.rs).
It also skips a controller verdict when the original take on that task recorded the rejection at the post’s workspace timestamp and the task is currently accepted or cancelled.
Reopening the task restores ordinary selection. Missing evidence, amendments and requests for replies keep ordinary selection too.
A message that is itself a report or wait is typed only while its task still waits for main on it. That means the task is reported or waiting, its latest report is this one and main has not reviewed it.
Once anyone revises, accepts, rejects, cancels or resumes the task, or a newer report or wait replaces this one, the message is moot, whoever did it and in whichever tenure. This also covers automatic steps: a landing repair that reopens the task or restarts its worker, and a take after the prerequisites are accepted.
An edit of the goal's intent reopens every task under it, so a report can lose its place without anyone deciding on it. That report is still typed until the task moves again.
A reviewed report still waits for its assessment, where its stated limits are read. A review the controller records in main's name names no report, so it retires nothing, and neither do main's other comments.
Every other notice only refers to a report. Its work can remain after the report is reviewed, so it keeps its own condition below or in its owner.
None of these exclusions records a read or changes what a worker must acknowledge before reporting.

The [recipient rules](../../journal/spec/Delivery/Recipient.lean) use [binding history](main_history.sql) in request order.
Each read rebuilds that history from its own snapshot, through the operation index the server installs at start, so no earlier read's history is reused.
A reader that only needs who held main fills the bind history alone; the returns and acknowledgements, which are most of the request log, are read only by readers of those.
What a session owes is found from the commander's comments, through the index the server installs for them, and from the peer requests, so the hook's check of one session reads the commander's comments on its own conversations and the peer requests, not the comments of every conversation.
Main's hook always asks the server to claim its input, since a skip from a published negative could hide a commander message committed between the read and the publication; another session's hook reads its own marker first, so a session with no marker starts no request.
The hook remembers a positive answer to the reply-and-resolve capability check under the identity of the `ac` it would start, so the check starts that program once per installed version.
[refresh](store/prior.rs#refresh) likewise collects the retained attempts of former mains again on every pending scan, because a refusal can delete an attempt without appending a workspace request.
For a text still held by a former main, the evidence is either a hand acknowledgement of its exact digest during that tenure or a retained attempt that main duty received.
A legacy hand acknowledgement without a digest cannot establish the text received and leaves the message eligible.
The attempt must carry that message and digest, match the indexed attempt identity, thread, session and generation, and name the registered provider session.
A claim records in its attempt the last sequence of the request log, read inside the claim's transaction.
An attempt that was observed or handed to a hook was received as main when a tenure of its session holds that position, from the bind's own sequence up to but excluding the sequence that ended it, whatever the conversation was assigned to later and also when that session was the conversation's own assignee.
Timestamps are not used as the proof because a clock step would drop a commander message without a trace.
An unobserved attempt, and one recorded before claims carried the position, prove it only by their route.
Each bind or revocation increments the generation on a continuous main route.
Returning a conversation from a worker starts a new route.
An attempt without that proof before that return or across a migrated return with unknown generation cannot suppress input on the new route.
Off a main route an attempt without that proof counts only while the conversation still has the attempt's generation and is not assigned to that session, since only main's routes select a text for a session that is not the assignee.
An unobserved send therefore never outlives a return or a reassignment: the next main is sent its text.
A claim committed just before a relief can be typed just after it; it stays that tenure's receipt.

An uncertain retained attempt blocks automatic retry on the same route even across relief.
On a conversation that does not follow main the page shows no previous receipt, so there an attempt that was neither observed nor handed to a hook leaves the answer eligible for the next main, and a later such attempt does not replace an earlier receipt.
A successful refusal rollback removes the attempt and restores eligibility.
The [history query](store/prior.rs) collects eligible evidence once per pending scan so [selection](store/selection.rs) can look up a message without scanning all attempts to the same recipient.
The page uses that same evidence in `delivery.prior_main` to distinguish a hand acknowledgement, a hook claim, a send without observation and a seen attempt.
The display keeps the original attempt's problem and any outstanding reply separate from those observations.
The incoming session never gains another session's acknowledgement.

A receipt alone leaves [reply obligations](../owed.rs) open.
Main's responses while bound and reasoned resolutions for the exact text count across relief.
An unresolved reply follows the new holder through the reminder, hook and page.
Each explicit peer request names its sender in the hook and idle reminder and stays open until main answers that version or resolves it. A peer request and its answer leave the commander's message pending.
The hook requests peer entries with `peer_replies: true`. Older hooks receive only commander entries because their suggested reply has no target.
Reassigning the conversation moves the commander's reply obligation to its receiver. A peer request stays with the bound main, including its reply route and inbox entry, even if an amendment reopens the request after reassignment. Only resolution of a commander message can count toward wiki completion. Ordinary session comments create no reply obligation.
The hook and reminder use the same list. A request grants no authority and does not cause the controller to type the peer's text into a pane.
The [returning main's brief](../brief.rs) treats a decline after the latest edit as an explicit invalidation.
A reply resolution records why no reply is needed and leaves instruction standing unchanged.

## Readiness and selection

The controller holds `AC_OVERLORD`; without it nothing is delivered and pending input says so.
Every two seconds, while input is pending or an attempt is in flight, it reads `GET /api/sessions?watcher=1` with a two-second limit and requires `pane`, `state`, `state_approx`, `pending_questions`, `session_id` and `latest_request` of every pane.
It also reads `GET /api/peers`, and reads each peer overlord's sessions the same way, so a session on another machine is addressed by overlord's own peer list: input is sent only to the one answering host where exactly one pane runs the session, it waits with the down host named while its host does not answer, and the same session on two hosts reads ambiguous with nothing sent.
A receiver is ready when overlord answered and exactly one pane has the registered provider session as `session_id`, and that pane is not approximate, is `idle` and has no pending question.
Readiness does not check the CLI's login: text typed into a session whose login expired can be marked seen although no model answered.
A session a person interrupted reads as idle, so when the other conditions hold and its input box is clear, waiting input is sent to it and starts a turn.
Input for a session whose name starts with `ar-`, which may be a peer start, is held while the peer ledger exists but cannot be read or is locked. Other sessions never wait for that ledger.
Before the first attempt, a busy peer’s detail can locate the worker using the last observation from the same poll. Only one answering host and one matching, non-approximate pane can yield a location. A silent host remains unknown. This observation grants no permission to type.
Remote busy detail shows only the state words `working` and `needs_you`. An unknown state contributes no text. The location is `Overlord NAME %NUMBER` when the operator’s registered peer name contains only ASCII letters, digits, hyphens and underscores and the pane is `%` followed by one or more ASCII digits. The name is trusted as an identifier. Other names, including addresses with dots, spaces and non-ASCII names, remain routable but show only the allowed state, as do malformed pane IDs. The formatter uses no endpoint URL, screen or credential. Local detail is unchanged.
Each other case is its own reason, stored once per change with overlord's state word or error and shown beside the pending input: unconfigured, unanswered, unmatched, ambiguous, approximate, busy, question, or occupied while an earlier text to that session is in flight.
The Lean `Receiver.action` names the action now needed for each reason and `Receiver.needsAction` marks the states that need a person rather than ordinary waiting (unconfigured, unanswered, unmatched, ambiguous, approximate and question; busy, occupied and ready wait or need none); `delivery.receivers[].action` carries the generated value.
ac decides busy, approximate and question itself before asking, although overlord would refuse them too, so that a receiver that is plainly not ready costs no record and undo at every reading.
Main and the other sessions have independent two-second polling clocks so a slow worker send cannot delay the next main pass.
Both patrols read one [shared selection](store/backlog.rs) of waiting receivers and open sends.
It is taken again when a [stamp](store/backlog.rs#STAMP) of the rows it depends on moves, so commits that carry no input, such as pane observations, do not repeat it.
While input waits, each pass still reads the panes, so a pane that becomes free is typed into without a new selection.
The stamp names the last command other than `observe`, then the rows a controller writes without one: its notices, sends taken and withdrawn, occurrences the clock settles, finished schedule runs, adopted publications, landing progress and checks, and the conversations it opens.
A withdrawn send frees its row for the next one, so the last send is known by its random identity.
It is sampled before the selection reads anything, so a commit in between causes one more selection. A selection whose needed hook marker could not be written is not reused.
The query asks who may receive a message before it asks whether the message is retired, because the first question rejects nearly every old row from its own columns and the second parses requests and task documents.
An index holds each comment's kind and whether main wrote it, so old comments are rejected without parsing their source.
A pass with nothing to change commits nothing, since any commit wakes every patrol.
Each patrol names its thread, so a profile of the server says which one works.
The stamp only decides when to look. The claim selects again inside its own transaction, so a stale selection cannot send a wrong or second text.
Whatever the stamp says, the selection is taken again after 60 seconds, and a patrol that reuses one rests only for the time left on it. A change the stamp cannot see, a held reply route or an unreadable installation base waits at most that long.
Both use the same transactional claim and recheck the bound main on each pass.
The interval starts after each pass finishes, so host reads, a busy receiver, an earlier unobserved attempt or a queue can still increase latency.
Peers are read one after another with no limit on their number, so each silent peer adds up to two seconds to a pass; add a bound before the peer list grows large.
The pane and host are never configured, and nothing rebinds a session whose provider session changed.
A conversation is due when a non-automated author wrote any of its unread input, or its oldest unread message is at least as old as its hold; a conversation without a hold and a stored time that cannot be read are due.
Held input can wait behind steady unheld input.
For reporters' comments, no subject key lets a newer unread message supersede an older one; recheck at the source.
An author is automated when its session's engine is one of ac's own reporter kinds, `watch` and `systemd`; these are ac's names, every other engine is an agent, and no agent is listed anywhere.
Landing decisions and automatic review records have source kind `landing_review`. They stay out of typed delivery, conversation coverage and reply accounting.
An ordinary report card reply remains a message. A review request from the controller uses the main-only report notice route.
Each new pull request comment makes the controller write another request, so only the newest one for the same report and review reference is typed. The reference is the pull request.
Only an unedited pass or blocker by main on that report, with the exact evidence the request names, retires the newest one.
A later verdict never revives an answered notification. A changed or restored discussion after an intervening decision gets a distinct request.
An amended or unknown verdict cannot retire a request. This changes neither acknowledgements nor the latest decision used for merge.

A session whose engine is an agent engine and that was not main at write time is a worker session. A worker session's comment is a conversation record: it is selected for no receiver, pending counts only selected (typed) rows, and direct means a deliverable non-automated row. It stays readable in the conversation (show) and is never typed to main, to a successor worker, or to its author; a returned thread's worker progress is not typed to main either. Journal documents are never typed; report and wait notices (structured source kind `report_notice` or `wait_notice`) are typed once to the current main and counted for main only, never to a successor worker or the author. Open promises and decisions are never typed and never counted; a comment bound to a report follows the same rule, and its anchor is ignored for delivery. What main receives is a report or wait notice through delivery once (task, title, summary/commit/evidence details or reason/resume_when/uncertain/commit, gate status and observation for reports, so that one text suffices to decide), plus typed answers as above; a worker asks through report or wait notice (blocking) or a promise (show only, non-blocking, stating the assumption and continuing). A pending notice waits for the next main and is delivered once globally: once any main has claimed it (attempt recorded, undo on 409 reverses it), no later main retypes it; an acked notice's amendment is not retyped, an unacked notice types once with its latest text.
A [worker limit observation](<../worker/Worker Contract.md#opencode-worker-limits>) is also a wait notice.
Its fixed text describes a past failure while the task stays running.
The latest [idle observation](<../worker/Worker Contract.md#idle-after-taking-work>) can reach main on the same route while its take, assignment and grant remain current.
An open workspace question pauses delivery.
The [goal check](../schedule/premortem.rs) defers its running reminder to an active idle observation and can resume after it clears.
Pending and claim filter only the original observation, preserving edits and ordinary waits.
A send needs a ready receiver, a due conversation and no attempt for that session that is unseen and younger than thirty seconds.
Among due conversations those without a hold or with direct input go first, then the one whose unread input is oldest, and one reading sends at most one text to a session.
Each `delivery.pending` row stays the count and selected commander IDs, and its `messages` list carries every selected row from that same `UNREAD` query: `id`, `actor`, `recorded_at`, the latest `body` and `digest`, and `amended_at` when the latest text is an amendment.
`main_brief.waiting_delivery` carries those same details for the main route in whole and main reads, while another session's narrowed `inbox` keeps only `{thread, session, count}`; `main_brief.main_receiver` carries the main receiver's observation when the same read may show main.
A pane that is not idle but has an open question (a confirmation dialog) reads as `question`, not `busy`, because a person must answer it. A `ready` receiver that refused a message still pending at the same latest digest is `blocked`, and `Receiver.actionFor` names the action for the refusal's own cause, the Lean `Refusal` that the send records in `delivery.receivers[].refusal`. `inputBox` means overlord's own input-box reason, shared through `vendor/overlord/src/daemon/input/refusal.rs`; it covers a draft, a menu or a confirmation, so the person is asked to look at the pane rather than submit. `unreachable` means the send's TCP connection was refused after that host's pane reading answered, and the reason names a peer host. Any other refusal is `other` and shows overlord's reason; an observation stored before the cause was kept also reads as `other` for `action` and `blocked`. The observation's `refusal` and `detail` stay the evidence of the last send until the next observation replaces them; `action` and `blocked` use that cause only while a refused message is still pending at the offered digest, so after a read or an amendment they ask nothing while the old reason is still shown. Only `inputBox` mentions the input box (`input_box_advice_only_when_overlord_reports_the_input_box`). A refusal that only raced a change is read at the next observation as `busy`, `question` or `approximate`, each with its own action. A refusal of a message since delivered, read or amended asks nothing. `delivery.receivers[].blocked` carries `Receiver.blocked`, which `home.stalled.main_receiver` follows.
When pending input for main exists and the receiver is `blocked`, `home.stalled.main_receiver` states the reason, action and pending count for the page first screen, the board and `ac workspace look`; board and first responses leave pending message details out to keep their payload bounded, a task read keeps only each waiting row's thread, session and count, and the main receiver summary does not depend on those detailed bodies.
Manual recovery uses the existing one-message `acknowledge` with the digest of the latest text read: one row leaves pending, corrections stay owed until their latest digest is held, and no bulk acknowledgement or guessed pane input is added.

## The typed text

The first line is `Agent Company delivery` and the delivery id; the second names the conversation, its kind and the number of earlier comments, which the receiver reads with `ac workspace show`.
Each selected message follows, oldest first: a line with its author, time and id, marked automated when its author is, then its body with every line quoted.
Control characters other than newline and tab and the Unicode line separators are removed, so a body can neither write a header nor end the paste.
A text holds the oldest unread messages that fit 12288 bytes, at most fifty, and a message that cannot fit alone is replaced by one line naming its id, size and `ac workspace show`. Its final line gives `ac workspace reply THREAD 'TEXT'` for the same conversation; to ask the commander to decide use `ac workspace ask THREAD 'TEXT'` beside it (ask needs manage); the line is included in the size budget.
A message always leaves with its latest text.
A receiver holds the latest text it was given of each message, so a message its author amended before the receiver was given it leaves once, like any other.
A message amended after the receiver was given an earlier text is unread again and leaves once more, as a correction: its line adds that its author corrected it, when, and that it replaces the text the receiver was given.
Several amendments made before that text leaves are one correction, and an author is never sent a correction of its own message.
Before reporting, a [worker](<../worker/Worker Contract.md#coordinating-active-work>) explicitly acknowledges selected main and commander texts posted or amended after its take on every conversation still assigned to it for that task.
The successful request sequence orders the take and latest text even at identical timestamps. Main authorship belongs to the original post across handoffs.
OpenCode continues to require every selected current text, including earlier history. A worker can still wait without reporting.
[Selection](store/selection.rs) checks the reporting session's successful `acknowledge` requests against each latest digest inside the report transaction.
This uses the same recipient rules as delivery. A provisional attempt can hide pending input until refusal, so neither an attempt nor its observation substitutes for a read.
An intervening post or edit rejects the report and lists the missing messages and conversations to read together. A restart preserves the requests and a successful report replay keeps its original receipt.
The receipt attests to the session's declared reading. It cannot undo earlier action or prove comprehension or that a correction was applied.

A session that acknowledges a message by hand names the digest of the text it read and then holds that text, unless it already holds a later one; a session that was typed the original and acknowledges it after an amendment is therefore still owed the correction, once.
A latest amendment that cannot be read fails the claim; the original is not typed in its place.

## Record, send and seen

The attempt, with its provider session, and the acknowledgement of its messages for that session commit before `POST /api/keys`, which carries `X-Overlord`, no `Origin`, the delivery as `id`, `submit`, `expect_session_id` and `expect_idle` under a ten-second limit. A `delivery: true` marker appears only when the pane advertises the prompt channel; OpenCode then sends an idempotent `msg_...` prompt with `delivery: "queue"`, and only 400/401/403/404/405/409/413 or a pre-send discovery/connection failure is a definite refusal (409 to ac); 408/429, other statuses and post-send transport failures stay uncertain and are never retried. A free-limit continuation may also carry `model:{providerID,id}` and `restore_model:{providerID,id}`; Overlord accepts those fields only with the same guarded prompt delivery, changes the session model first and sends the prompt only after a 2xx model response. A definite model refusal sends no prompt. A definite prompt refusal after a successful switch triggers `restore_model` within the same budget; success is returned as a definite refusal naming both the refused prompt and restored model, while refused or unknown restoration is returned as a non-retrying 409 partial state naming that the paid model may remain active. A prompt-side connection failure after the switch stays uncertain for retry. A Linux daemon advertises `delivery_model:true` and `delivery_restore_model:true` in `/api/capabilities`; an older daemon is not sent either model field.
Overlord answers 409 when it would not type.
ac does not deliver through `muse session-message`: a restarted Muse keeps its UUID, so that send cannot be fenced to one process.
A refused TCP connection also establishes that the request could not reach the listener.
In these two cases the controller run that asked takes back the attempt and its acknowledgements, so the messages are pending again for the next reading.
A refusal takes back only the text its attempt gave: the receiver then holds what that attempt corrected, or nothing for a first text, so the next reading sends it again, a correction as a correction.
If the take-back of a refused attempt itself fails, the attempt stays sent and not seen, the record still names the attempted text as held, and the text is never sent again on its own; the controller records in delivery words that the text was not delivered when the recording write succeeds, and when that write also fails nothing is recorded and the page still reads that attempt as delivered and not yet seen.
Only an amendment with a changed text makes the message outstanding again; a fresh comment is typed alone and names the earlier message as not typed here.
A text the receiver acknowledged by hand stays held through the take-back, the refused text itself included: the take-back reads from the request log the highest text that session acknowledged of each message, so input it confirmed is never typed again.
The ten-second limit is shorter than the thirty seconds an attempt is in flight, so a refusal is read while no other attempt of that session can have been recorded.
The current observation identifies the refused messages and digests, and pending rows list the selected commander comment IDs for each recipient.
A change in receiver state, refusal or refused batch is logged by the workspace service, so the next observation cannot erase the only evidence.
For an unclear input the controller also requests a subsequent ANSI frame from that host and logs only cursor coordinates, prompt class and whether trailing content was empty, dim or plain, or that the sample was unavailable.
That sample may differ from the frame Overlord checked and never authorizes a send.
If main shows no response to a page post and the refusal repeats, match the message ID and digest in the service journal against the workspace attempt and check whether the prompt, cursor or trailing content explains the repeated refusal.
A mismatch on a verified empty frame warrants an Overlord adapter investigation by main.
While a draft sits in the input box this repeats, one record and one removal per reading, which is accepted.
Any other answer, an uncertain transport failure, and a controller stop after the record leave the attempt sent and not seen, with the failure stored on it and shown on the page, and it is never typed again; its sender or a person posts again, and the author of a correction amends once more with a changed text.
The latest attempt of a session is seen when a pane that runs its session, not approximate, shows a `latest_request` containing its id, however late; the receiver acknowledges nothing. For OpenCode, `latest_request` is the latest delivered `session_message` user text, so a queued inbox item cannot mark seen.
Overlord cuts `latest_request` to 240 characters, so the id leads the text; a person who types the id into that pane also marks it seen, which only shortens the thirty seconds and is accepted.
ac holds nothing about a particular agent CLI: detection, state, session ids, the input box and what a provider wraps around a paste are overlord's, and every 409 is treated alike.
The conversation archive attributes a row naming a recorded delivery of its own session to ac whether or not it was seen here.
Typing is not reading, work completion or knowledge incorporation, and a typed text grants no authority.
A Codex terminal with a read-only sandbox blocks the connection that `ac workspace` commands make.
Codex takes Enter inside a rapid paste burst as a newline, so paste through a named tmux buffer with `paste-buffer -p` and send Enter separately.

## The hook channel

Input the commander wrote for a session whose [adapter](<../../conversations/Conversation Contract.md#agent-adapters>) reports a character limit also enters a running turn through that session's own hook, as additional context at its next tool boundary or at its stop, which then continues the turn; nothing is typed for it, and typing into an idle receiver stays as above.
At every reading the controller alone writes `$XDG_RUNTIME_DIR/agent-company/pending/PROVIDER_SESSION`, holding its loopback endpoint and the path of that session's credential, for exactly the sessions with such unread input.
It removes unneeded markers only when both the endpoint and the store's session credential path match.
A marker left by another store on a reused port or by a controller on another port stays until removed by hand.
`ac conversations pending AGENT`, configured for tool boundaries and stop in `.claude/settings.json` and `.codex/hooks.json` under a five-second limit, starts no child unless a marker's name occurs in the event; with one it hands the event to the context hook's verified generation, where `ac` refuses any moment a subagent raised and otherwise, for an adapter with a mid-turn limit, makes one authenticated `POST /api/hook-claims` under a two-second limit.
For reply checks the controller remembers only the last empty answer, keyed by authenticated actor, provider session, peer support and the data version observed before the read. A change, restart or missing version forces a fresh read. Nonempty answers are always read anew for deadlines. Input claims never use this shortcut.
The controller grants a claim, typed or by hook, inside the transaction that records the attempt and its acknowledgements, only to the registered provider session with unread input and no attempt in flight, so two racing hooks get the text once and a hook claim and a typed send to one session never both go.
The text is the typed text of the commander's messages alone under a first line that states who posted it, where and when, within the adapter's limit; the adapter renders it as additional context and never as a decision.
A hook attempt is never watched or marked seen: the page reads "Handed to the agent's hook at" and its time, which means claimed, and if the CLI discards the output the words are lost and still shown as handed.
A controller crash after the record, or an answer slower than the hook's two seconds, also leaves words shown as handed that never arrived.
The words arrive as a system reminder, which a model may weigh below a prompt.
Hook details also reach the CLI's debug log, so the text is no more secret than a typed one.
A session generating without tool calls, or waiting on a subagent or a permission prompt, is reached only afterwards.
`$XDG_RUNTIME_DIR` is readable by the same OS user only, any process of that user can claim, and any holder of the commander key can use this channel.
Only the commander's messages are handed, so other unread rows of that conversation are skipped and typed later, out of order.
Codex waits for idle for ordinary delivery.
Whether a session has the hook is known only from a granted claim: until one is recorded for the session, whose provider session never changes, waiting commander input reads "Mid-turn channel is off: this session's hook has not claimed yet", and without a writable runtime directory it reads "Mid-turn channel is off: the controller has no writable runtime directory".

## Persistence and verification

Schema 12 rebuilds `workspace_deliveries` with `sent_at` and `seen_at` in place of `phase`, `native_id`, `submitted_at`, `received_at`, `problem` and `recovery`.
An earlier attempt keeps its row and document: `sent_at` is its submission time, or its creation time when it had none, and `seen_at` is its receipt time; its phase, provider submission, problem and recovery are dropped and remain in the backup taken before the upgrade.
The connector observations and `workspace_delivery_requests`, the earlier claims and receipts, are dropped, and the observation table becomes `workspace_receivers`.
Schema 12 is one-way: an earlier build refuses the store, and restoring that backup loses what was recorded since; unsetting `AC_OVERLORD` stops all typing without a rollback.

Lean proves, as equivalences, when a receiver is ready, when a session is occupied, when input is sendable, which messages a text selects, which authors are automated, when input is due, when a text is outstanding for a receiver, when it is a correction, what a hand acknowledgement holds and what a refusal takes back, that a refusal within the answer limit finds its attempt in flight, and when the receiver across hosts is ready, waits with the host down, or ambiguous; the rules are translated to Rust and compared with their definitions by the workspace's single rule comparison.
The unread selection is SQL that asks the translated `outstanding` rule for each message through a SQLite function, so the rule has one text.
The [bounded model](../../journal/spec/Delivery.tla) holds, for one session, each message's texts, the text the session is recorded as holding, the texts it read for itself, amendment, hand acknowledgement, the undo that takes a text back, and whether the session's host is up.
It checks that no interleaving of a controller stop, a late answer, a refusal, expiry, an amendment and an acknowledgement types one text of a message twice, types before the record, leaves two attempts in flight, records as held a text that no recorded attempt gave and the session did not read, takes back with a refusal a text acknowledged by hand, or types while the host is down.
Eight broken variants must each fail: sending before recording, undoing without an answer, sharing a session, a hook claim that ignores an attempt in flight, an acknowledgement that records the latest text whatever was read, a refusal that leaves its text held, a refusal that drops a text acknowledged by hand, and typing while the host is down.
The model and its variants run with one message, one amendment, two attempts and two controller runs, the least under which every variant fails, in 7,708 states.
The model takes a refusal to be undone while its attempt is in flight, which the limits above give, and does not hold several sessions, several messages, reassignment or the hold.
Unit tests cover the renderer and the migration, and [process tests](../command_test/delivery.rs) drive the controller against a stand-in overlord through each waiting reason, a refusal, one send, a restart, expiry, seen, a held batch and a failed request, [an amendment](../command_test/amend.rs) before and after its message was given, with a refusal, the author's own message, a hand acknowledgement of an earlier and of the latest text a first text refused while amended in flight, and a refusal of a text the receiver acknowledged by hand meanwhile, and drive the hook entry and the claim through a marker's life, each refusal, two racing hooks and both orders of a hook claim beside a typed send.
A remote test drives the controller against two stand-ins: while the peer does not answer the input waits with the host named and no attempt is recorded, on reconnect one attempt is posted to the peer with its host recorded, the peer's latest request marks it seen, a restart posts nothing again, and the same session on both hosts reads ambiguous with no post.
No test reaches a real daemon or pane; overlord's own behaviour was qualified by hand.
The [main receive process test](../command_test/delivery_pending.rs) keeps an approximate main receiver with controller and report notices plus an amended instruction, checks pending IDs, latest bodies, digests, `amended_at`, `main_brief`, `home`, `look`, board stripping and narrowed worker inbox, then recovers by one-by-one acknowledgements and an exact pane; the [phone/desktop home test](../../../../../web/tests/first-screen.spec.ts) shows the reason, pending count and action wrapping within both widths.

A [reply route](../reply_config.rs) names the controller endpoint and the main credential file.
Under a short directory lock, the exclusive store writer publishes the new route before retiring previous ports for that conversation.
Startup also finishes this cleanup if the current route already exists alongside others.
Removing or replacing a claim requires a regular file named by the digest of its recorded loopback endpoint and an exact session credential path in this store.
If another store used the port and its claim occupies the same name, that claim stays untouched and only that conversation's route is held.
The listener, commands, the pending marker and every other route proceed; the service log names the held conversations when the set changes, and the hook tells main when a held conversation owes a reply.
If the shared route directory cannot be created or read, the command reports the failure before changing the pending marker.
Readers and publishers refuse a conflicting lock.
Automatic selection requires a single regular file in the conversation directory with a name matching the recorded endpoint digest.
The reader refuses a symbolic link in place of the conversation directory or route file.
Explicitly supplying both the endpoint and credential still bypasses discovery.
Power loss, unrelated stale files, hostile runtime edits and concurrent older publishers that ignore these locks remain unverified.

For existing ambiguity, match the controller’s current endpoint and credential path to its active registration.
Only retire a route after confirming that its filename hashes the recorded loopback endpoint and the matching disposable capture directory no longer exists.
Preserve live, unrelated and unverified routes.
Verify the pending marker matches the active main, inspect the hook and test the next genuine reply.

The controller keeps the bound main session's hook marker independent of delivery or reply state and refreshes it before a successful workspace command returns. Before blocking, the hook checks that the `ac` resolved on PATH advertises reply and resolve support (v1); if not, it warns and permits tool use. At Stop it lists outstanding replies and blocks at most three consecutive times for the same list; after that it permits Stop, says so once for each unanswered message ID and digest, and the existing dashboard still shows the replies. A changed list starts a new count, and the limit is said again only when it holds a message not yet named. Peer requests leave tools available for investigation regardless of age. For a commander message at least three minutes old, PreToolUse denies tool calls except a simple `ac workspace reply`, `ask`, `resolve`, or `show` command. The three-minute overdue gate starts no earlier than installation or upgrade, so pre-existing debt has a grace period. PostToolBatch cannot prevent an already completed action. The allowance reads the command as sh, bash and zsh would: quoted text may hold any character, including ; ( ) $ and newlines in single quotes, while any unquoted control operator, redirection, substitution, glob or expansion (including zsh's `=command` at the start of a word), and an unescaped `$` or backtick inside double quotes, refuses it. Both the deny and the Stop block state that form, so a reply's punctuation cannot lock main out of the command that clears its debt. The evidence is bounded: a test runs every command the gate accepts among those made of the fixed prefix `ac workspace reply t` and up to four characters of a 23-character syntax alphabet, plus representative quoted bodies, in sh, bash and, when installed, zsh without startup files, with the shared Rust process fixture standing in for `ac`, and compares the arguments it receives. Options a user's zsh startup files set are not exercised beyond the syntax characters that stay refused unquoted; with zsh's `RC_QUOTES`, two adjacent single quotes inside a single-quoted text become one quote, which changes that text but never ends the quoting. This is a local hook guard, not an authorization boundary: a missing marker, an untrusted or disabled hook, or one killed at its time limit can leave a gap. If a reply check fails, the main hook permits tool use and reports the failure stage or HTTP status without the response body. Each call still checks. With a writable runtime directory the hook keeps per-session fault state in `reply-error` and `reply-fault`, and warns once per new fault and per tool or Stop channel. `reply-hint` and `reply-stop` keep the per-session hint and Stop count. Revoking a session's last authority removes that session's reply state files and its context-fault directory. Failure to claim input is reported separately. A reached limit does not itself send a debt-specific overlord notification; the normal idle transition may produce an overlord notification when enabled.

At Stop, or when the main session has an empty error marker, a lost connection before response headers can resume the read-only reply check within the original request budget.
[The retry rule](../../journal/spec/Delivery/Recipient.lean) excludes input claims and, except at Stop, a session with a remembered failure.
HTTP errors, body errors and timeouts still report immediately.
The next hook always makes a fresh check.
Gaps longer than 1.6 seconds still warn at Stop, although the last 400 ms of the budget would allow one more read.
Post-header failures other than a stall, remote proxies and concurrent marker races remain unqualified.

A main marker requires a reply check even for an adapter without a mid-turn input channel.
Only adapters with a limit request input after that check.
Hook warnings also reach the agent through supported tool context or one Stop continuation when the event explicitly reports stop_hook_active as false.
This includes a matched pending event whose context hook is missing, unverified, stale or fails.
A continuation carries the failure stage and a request to check delivery without resending uncertain work.
The reply limit itself never asks for another continuation.
Each hook fault has per-session change memory, so a persisting fault is told once per channel and a different one is told when it appears. The tool and Stop channels are remembered separately because an agent may hear only one of them.
[One rule](../../journal/spec/Delivery/Recipient.lean) forgets a told fault of any kind, including a launcher failure or stale build: it was seen to succeed and was last seen ten minutes or more ago. The success is remembered, so a fault that comes back ten minutes or more after its last sighting is new even when no check ran in between. A recurrence before that, or a fault with no success since, is the same fault. A different failure is not a success of the first.
A notice counts as told only after the process that writes to the CLI has written the answer carrying it, so a failed or killed hook or launcher leaves it for the next one.
If the launcher cannot make a receipt, nothing is acknowledged, so the notice is told again until one can be made.
A failed input claim is such a fault too. At Stop it reaches only the operator and asks for no continuation, because the claim's outcome is unknown and is never sent again by that hook.
A reply check that times out at a first Stop likewise reaches only the operator and asks for no continuation. A reply list that was read still blocks Stop for its unanswered messages.
Each check sees the whole held list, so a held thread found routed or no longer owed on either channel counts as a success for that thread alone.
No board or captured screen shows the current hook faults; they exist only in the runtime files.
A hook holds that memory's lock from before its first check until it ends, so overlapping hooks read and update it in the order they checked; a hook that finds it held still checks and gates replies but neither tells nor records a fault, and a later hook tells what is still faulty.
A Claude main usually receives a reply-check failure first at PreToolUse, which carries no context, so its model learns of it at the next first Stop.
A failure of a launch hook without a matched pending event, at SessionStart or UserPromptSubmit, or of a pending hook whose event cannot be read, still reaches only the operator.
Context-fault notices are keyed by the hook event's session_id, provider and checkout; a missing session identity is not recorded as told, so it warns each time instead of sharing another session's silence.

Codex uses the same Stop and PreToolUse decisions where its local hook interface supports them.
Before a supported tool call, a trusted Codex hook for the bound main adds a short instruction to read `owed_replies` as main and reply on the workspace page.
It uses [nonblocking additional context](https://developers.openai.com/codex/hooks/) only when the observed list changes and is nonempty, with the existing overdue gate taking precedence.
The instruction contains no message text or identifiers and creates no delivery, acknowledgement or reply.
It cannot wake an idle session.
The hook keeps one record per session: `$XDG_RUNTIME_DIR/agent-company/reply-hint/SESSION`, separate from the Stop counter, holds only the latest digest of conversation IDs, comment IDs and text digests, with a pending mark until the reminder carrying it has been written out.
An edit changes the digest and an empty list resets it.
A competing hook skips the reminder when the file is locked, and a file error can suppress the reminder.
Losing the file can repeat a reminder, and one not yet written out stays pending and is given again.
The [process test](../command_test/hook.rs) covers simultaneous hooks, edits, independent Stop limits, and the overdue gate.
Hosted tools and input to an already running `write_stdin` session are outside PreToolUse coverage.
Codex Stop continues the turn with the reason.
Hook output tests cannot establish trust, installation or receipt in a running CLI.

## Idle main reminder

A reminder yields to any commander message still pending for main when the controller reserves the reminder.
When the current main has unanswered commander messages or explicit peer requests after ordinary delivery, the controller continues observing overlord and sends the conversation IDs and their `ac workspace reply` commands (and, for a decision, `ac workspace ask`) to the one exact, idle, question-free pane. The reminder groups the outstanding comment IDs and digests by conversation. An unchanged group waits 180 seconds between attempts. A change becomes eligible immediately, subject to the shared 30-second in-flight fence. A reminder is bounded to 12,288 bytes, and debts that did not fit remain eligible for a later pass. The store reserves the attempt before sending, including when the response is uncertain, and keeps at most one reservation per conversation. A refusal dates that reservation 30 seconds back, so it holds up no other message and the next attempt follows after 150 seconds. The same `expect_session_id` and `expect_idle` request guards ordinary delivery and the reminder, including overlord's empty-input check. This reminder follows an ended turn; it does not itself prevent the turn from ending.

Muse Code 1.4 documents a [Stop hook](https://meta-models.github.io/muse-code-sdk/1.4/guides/extend/hooks/) that can continue a turn, with a configurable limit on consecutive continuations. OpenCode documents [plugin subscriptions to `session.idle`](https://opencode.ai/docs/build/plugins/migrate-v1/) and other hooks; this observation alone does not establish a blocking Stop hook. These are documented capabilities, not an installed integration or qualification of either CLI.

On 2026-12-10 an isolated overlord, tmux socket and workspace store ran Codex as main with its hooks untrusted. The commander message was manually marked acknowledged in the isolated store to isolate the reminder path. With a human draft in the Codex composer, overlord refused the guarded reminder and the draft remained. After the draft was cleared, Codex received the reminder, read the workspace, and used `ac workspace reply` to record `SECOND_ISOLATED_REPLY_OK`; the authenticated workspace view then showed the reply and no owed replies. The controller used fixture web assets, so this observed the page conversation API rather than browser rendering.
