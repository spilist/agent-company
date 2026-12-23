The workspace connects preserved conversations, delegated decisions and named consumer assessment through one authenticated controller.
The [Lean definition](../journal/spec/Workspace.lean) generates command shapes and authority predicates; the [journal contract](<../journal/Journal Contract.md>) owns task transitions and the [wiki contract](<wiki/Wiki Contract.md>) owns adoption.

## Identity and writer ownership

Ordinary browser and CLI mutations use the same HTTP boundary.
`ac workspace apply ENDPOINT CREDENTIAL_FILE REQUEST.json` accepts a request key and command; the server derives the actor from the credential and rejects actor fields.
`ENDPOINT` ends in `/agent-company` and uses HTTPS or loopback HTTP, without embedded credentials, query or fragment.
The CLI disables redirects, distinguishes service unavailability, rejection and uncertain response, and never falls back to direct database mutation.
Retry the identical key and typed payload after an uncertain response; changed input with an existing key is rejected.
A completed receipt records a historical effect, not authorization for a new effect.
`describe [OPERATION...]` is a read-only installed command that lists wire names or selected command fields and required authority facts, derived from the same Lean action definition as the executable enum.
Its concise value guidance identifies current snapshot bases, preserved source and receipt identities without requiring a checkout or source-code search.
Unknown operations fail; descriptions neither grant authority nor claim a complete JSON Schema for nested review objects.

The commander credential remains in `commander.key`.
The server also keeps `administration.key`, whose requests are stored under the reserved actor `administration`: it passes register, grant and revoke and no other operation, as [Workspace.lean](../journal/spec/Workspace.lean) proves, so it stores no words, assigns no conversation and issues no commission.
Grant and revoke are not bounded by scope or issuer.
Every request by that key carries `acting`, the registered session on whose behalf it is made, and that session's own credential in the `acting-authorization` header, which `ac workspace apply` reads from a last argument; a request without the name, without its credential or with another session's is refused, no other request may carry `acting`, and the receipt and a grant record it.
A reserved name is never a session, even where an older store holds one registered under it: as an actor it is no participant and holds no capability or commission, and it cannot be named as `acting`.
`controller` stays the server's own name for the posts it writes itself.
`ac workspace key STORE [SESSION]` explicitly bootstraps a private credential for the commander or an already registered session.
Session credentials live in `credentials/SESSION.key`; bootstrap creates files without replacement and only reads the session registry, so it can provision credentials while the controller runs.
Credentials do not appear in request documents, receipts, URLs or server logs.
The trusted filesystem owner can defeat application isolation; this boundary authenticates delegated clients, not hostile processes owned by the same OS user.
Every session of that user can read every key, so one misread path is enough to act as another session.
Agents use the commander key only to read and for setup such as registration, grants and commissions.
Never write a comment, answer or other words with it: write under your own name and cite the preserved statement.
Nothing enforces this.

Every journal/workspace database or publication writer acquires the same exclusive `controller.lock` before initialization or migration.
The controller holds it for its lifetime; `workspace admin-apply` and `journal apply` retain it through their complete mutation and recovery.
Both controller startup and administrative mutation refuse while another writer holds the lock.
`admin-apply STORE REQUEST.json` accepts an explicit actor and labels its receipt `local_administration`; it is not delegated workflow evidence.
`admin-show STORE` remains a read-only local observation.
`ac workspace upgrade` times five consecutive full workspace snapshots after the units come back and appends `{rev, at, ms, build?, local_ms?, ci?}` to `evidence/perf-series.jsonl` (30 days, 500 lines, flock with a stable lock file).
The installer retains the median elapsed time with the diagnostics of that same read.
The board compares adjacent recorded times.
A failed read leaves the attempt pending.
Two isolated delays cannot dominate the median, although sustained contention can still raise it.
Elapsed `ms` covers the same read as `show()` through the return of the view, before dropping it, checking the origin or recording the append time `at`.
The optional private `build` records the approximate start in Unix milliseconds and counts of conversation threads, comments and proposals.
Each [phase](perf/timing.rs) has elapsed and installer thread CPU times in microseconds.
On Linux, `run_queue_us` is the change in reported scheduling delay around the whole read.
Missing clocks are null and a zero counter alone cannot rule out contention.
Older rows and unknown diagnostic shapes remain usable.

| Interval | Work ending at this boundary |
| --- | --- |
| `open` | Database open, start of the read transaction and schema check |
| `inputs` | Shared conditions, occurrences, installed performance, devices and repository registrations |
| `journal` | Interpretations, conversation outline, repository placement and journal projection |
| `board` | Sessions, authority, frames, questions and goals, with the observed conditions and performance |
| `conversations` | Selected threads and their comments |
| `wiki` | Wiki projection |
| `history` | Reply and source history |
| `delivery` | Delivery projection including unread selections, and what stops each piece of work |
| `finish` | Marks, thread status, terminal history, uncovered work and return of the view |

Compare the same phase across samples with similar input counts.
For example, if `build.wall_us.open` grows while `build.thread_cpu_us.open` stays flat, inspect the whole-read `build.run_queue_us` delta and look for blocking during database setup.
If both clocks grow together, check work volume, query cost and CPU sharing.
These signals narrow an investigation without identifying a lock owner or proving a specific source of contention.
The clocks are read separately and each interval discards fractional microseconds.
The wall-clock start and Linux scheduling counters bracket the monotonic measurement only approximately.
Repeating the read after the fact cannot distinguish competing CPU work from a held lock for the original sample.

Before recording an install, the upgrader alternates the previous and current release executables on the same store with `workspace admin-show` for up to three pairs, recording their elapsed times, the one-minute load and CPU count in the private confirmation. It stops as soon as no remaining pair could show the current release clearly slower. A slowdown is confirmed only when the current release is slower in every pair and above 1.5x in at least two of the three, whatever the ratio of the installed measurements, because those may have been taken under contention. A current release that exceeds the 10 s comparison limit counts as that slow. A missing previous release, a failed comparison or a previous release that times out leaves the sample unconfirmed and never fails the install. Pairs that miss a real slowdown are not repeated at the next install.
Board history and ETags omit the private diagnostics. `show()` and the level-0 text board carry one `perf` line (current, previous, ratio), at attention while the newest installed release is confirmed slower than the one before it, whatever became of the task, and unknown for an unconfirmed slowdown, first sample, missing or stale (48h) series, unreadable series or a latest revision other than the installed one.
The ETag includes that status.
A measurement failure is printed and never fails the install.
Each new install has a random attempt ID.
A confirmed slowdown of the installed release, measured after a sample of at least 100 ms, opens one task under the performance origin task's mission, with the bound main as consumer and the main role as route.
The row keeps the origin, and the request key is `state-build-` with the measured revision, so one release opens at most one task however often it is installed. A controller clock reads the series and sends the request again at each tick until the journal holds its receipt, so a crash or a lost reply opens neither a second task nor none.
A row that leaves the series after 30 days or 500 newer lines before its request was accepted opens nothing.
ac adds nothing to that task afterwards: main or its worker judges recovery and closes it by hand. Another release that is confirmed slower than the one before it opens its own task.
Set `AC_PERF_ORIGIN` to an existing task ID in the settings file passed to `ac workspace upgrade`.
The value follows systemd EnvironmentFile quoting and escapes; the upgrade reads it as data and never executes or expands the settings file.
The task must have a source conversation targeting that same task. The upgrade names an invalid setting and retains the measurement, and that sample opens no work; correcting the setting affects later samples only. Without the setting no work opens and the performance line still shows the slowdown.
Rows of older releases carry incident state that is no longer read; it is dropped at the next install and opens nothing.
After main rotation the role follows the new main. Changing the named consumer requires an explicit task revision.
An unavailable main, credentials or right to create work leaves the opening to the next tick while its row is kept and logs a controller error. ac does not check that main may also assess the task; without that right someone who holds it must. A refused opening does not hold back a later opening. An origin that could not be checked at the install because the journal was unreadable is kept and tried the same way.
A measurement supplies historical evidence only. The consumer still verifies and assesses the work.
The most recent twelve samples appear newest first in `perf.history`, even when no sample represents the current install.
Local verification time comes from a successful local run on the same tree, when recorded in the installation checkout.
The optional CI observation comes from the verified pull request when the installed revision has the verified tree and the exact reserved base and head as its two parents.
Queue time runs from workflow creation to the first non-skipped job start, then execution time runs through the last such completion.
Retries, missing times and inconsistent ordering leave CI timing unknown.

The server binds to loopback and serves built assets only under `/agent-company`.
Before initializing the journal or starting duties it binds the listener and checks that [workspace clients](client.rs) can use the resulting HTTP endpoint.
Use `127.0.0.1:PORT` or `[::1]:PORT`.
Other loopback aliases can bind on some systems but clients refuse to send credentials to them.
For port zero the kernel selects the port.
Markers, workers and the startup message use that same local address.
Readiness is announced after building the router.
The configured browser origin stays independent.
All API reads and writes require a credential; a supplied browser Origin must exactly match the configured origin.
Authenticated non-browser clients may omit Origin; the server grants no CORS access.
When `AC_COMMANDER_LOGIN` is set, `GET /api/identity` returns the commander credential and is the one API route that needs no credential.
It answers only a loopback IPv4 connection whose client socket the kernel's table attributes to the proxy's OS user, `AC_IDENTITY_PROXY_UID` or root when unset, carrying exactly one `Tailscale-User-Login` header equal to the configured value and exactly one `X-Forwarded-For` header holding one address that is not this machine's own and lies in a range Tailscale assigns, `100.64.0.0/10` or `fd7a:115c:a1e0::/48`.
Tailscale Serve, running as that user, sets the header from the tailnet identity and removes a copy supplied by the client; a tagged device, a public Funnel request and another tailnet or shared user carry no matching value.
Every other local client, including one owned by the controller's own OS user and a browser page rebound to the loopback port, is refused whatever header it writes; a foreign Origin or a `Sec-Fetch-Site` other than `same-origin` is refused too.
Tailscale Serve's own behaviour, removing a client's header and omitting it for tagged devices and Funnel, rests on its documentation.
A request is answered 503 instead, still without a credential, when the socket table cannot be read or does not show exactly one owner of the connection, so the page asks again rather than taking it as a refusal. That answer is the same whatever login the request carries, so a local client whose socket the table does not list learns nothing about the configured one. The proxy's own connection carrying the configured login gets it too when this machine cannot be asked whether the source is its own. A connection the table shows as another user's, a source that is this machine's own or outside those ranges, and a foreign page stay refused. A host that has no such table answers 404.
The login identifies a tailnet account only on a connection from another machine: Tailscale Serve attaches the machine owner's login to every connection that starts on its own machine, whichever OS account opened it, and sets `X-Forwarded-For` to the connection's source in place of any value the client sent, so a source to which a socket can be bound here, or a missing, repeated or unreadable one, is refused.
The route exists only behind Tailscale Serve, so a source outside those ranges, such as a container or virtual machine on this machine whose address cannot be bound here, is refused, and so is a tailnet that uses other ranges.
Any other untagged device signed in to that account, and any page served from the same HTTPS origin, can obtain the credential, so the variable belongs only on an origin that serves nothing else.
The identity is only as good as the rule that an agent host can never present the commander's login.
From each agent host, as the agent's OS user, a header-only request to the identity route must not answer 200; the check reads the status and never the body.
Tagging the host makes this hold by construction, at the cost that the node loses its user identity: the commander cannot open the page as themselves from that host, and access rules written for their user no longer cover it.
The route assumes the proxy keeps replacing a client's `X-Forwarded-For`, measured on one host and one Tailscale version and not documented, and that a bind failing as unavailable means the address is foreign.
Workspace APIs use no ambient authentication cookie.
Requests are bounded, and source text and evidence links are escaped or restricted to HTTP(S).
Browsers keep the built scripts and styles [for a year](server/headers.rs) and store no other response.
The [operations guide](../../../../web/Workspace.md) owns startup, exposure and credential recovery.

## Connected conversation over stdio

Configure a trusted local [MCP client](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) to launch `ac workspace mcp ENDPOINT SESSION_CREDENTIAL THREAD` with a private session credential file and the ID of one existing thread.
The bridge reads newline-delimited JSON-RPC up to 1 MiB per input line, speaks protocol version `2025-11-25` and exits on EOF.
It opens no listening port.
The operator chooses the endpoint, session and thread at launch.
Every call uses the ordinary authenticated HTTP client and rejects commander and administration credentials before sending them.
The bridge reads the workspace snapshot locally and returns only the selected thread's records.
Connect a client only when it may read the full thread and post as that session.

- `status` reads the thread, with its `derived` work, frames and interpretations.
  `evidence` reads the messages in order with sources, amendments and acknowledgements.
  `decisions` pairs each question with its recorded answer and actor if present.
- `status` also carries `officer`, the operations-officer seat as [one projection](officer.rs#project) gives it to `main_brief.officer`, the full status and the connected summary, and it is the same fact whether or not anyone holds the seat.
  `state` is `seated` while a main is bound and `vacant` otherwise.
  `left` lists inputs and routine checks on a conversation routed to main that no main has held at its latest text, once per comment and in order, each with its `origin`: `commander` for the commander's own message, `unverified_quote` for a `record_statement` relay, which no one has proved, `goal_proposal` for a valid `propose_goal`, and `routine` for a retro, a live premortem or a live assessment notice.
  `left` holds at most 20 rows and `more` counts the others: commander rows are kept first, then relayed quotes and proposals, then routine checks, the newest first within each.
  A relayed quote is found by its `record_statement` key or its reply request, not by scanning message text.
  A correction replaces a row's digest and never adds one.
  A main's hand acknowledgement, delivery evidence, linked reply or `resolve_reply` for the latest text removes it, and a later correction opens it again once.
  A former main's acknowledgement counts only when it was made in its own tenure.
  It is filled whether the seat is vacant or held: a bound main that is closed or stalled leaves its unheld inputs listed here, and `waiting_delivery` counts what delivery has not yet typed to it.
  It does not re-derive delivery's retirement of stale notices, so a stale retro can stay listed after delivery drops it.
  [`latest`](officer.rs#project) shows the newest commander message or relayed quote with its original `source`, current text and the work opened from its conversation with its phase.
  `reply` identifies the first main response linked by an answered or declined outcome to that request and its current digest.
  A separate outcome must also be recorded by a main.
  A legacy link without a reply digest applies only to the unamended original.
  The server captures a promise's source digest at write time, so it cannot establish which revision the author read.
  A main's `resolve_reply` for the current digest sets `settled` and leaves `reply` null.
  Without a matching link or resolution, `reply` stays null and `settled` stays false even when a later message clears a legacy reply reminder.
  Another conversation's `latest` reaches the bridge as ids and work phases only, never its words, reply or titles.
  A dedicated connection gets the same reduced `latest` for a commander message or another chat's quote on its own thread, and its own words only when its own session relayed them.
  It gets no `digest` in `latest` or `left`, because a short hidden text could be guessed from one; its tools take none, and `evidence` still carries those of its own messages.
  Its `status` still shows main's own frames and interpretations of the shared thread.
  An `officer` that an older controller does not send stays null, which means unknown.
  Reading, replying through `record_statement` or posting from a connection that is not bound as main discharges nothing: the seat is held only through the ordinary `relieve` binding, so responsibility cannot become two or none.
  A routine check outside those three kinds stays on the board and in delivery.
  The [command test](command_test/officer.rs) checks vacancy, a relayed quote, a correction, a hold, a revoke and a reopening against a disposable store; the [bridge test](command_test/mcp.rs) checks that another conversation's words stay out.
  A live Grok Bot round trip has not been observed; the [roadmap](../../../../docs/Roadmap.md) still lists it as outstanding.
- `record_statement` posts a session comment labeled as an unverified quote with the supplied provider-qualified `conversation`, `event`, `revision` and verbatim `text`.
  The relay cannot prove who typed the original or establish human authority.
  Preserve the source identifiers on retry and advance the revision for a correction.
- `propose_goal` posts a proposed `title` and `intent` for review.
  `suggest_answer` posts `text` about a `question` in this thread.
  Both take a stable `key`.
  Only the existing workspace workflow opens work or records a respondent's answer.

All arguments are nonblank strings.
Writes use the ordinary comment rule, including its delivery effects.
The bridge derives the request key from the thread, tool and source identifiers or supplied key.
Retry identical arguments after an uncertain outcome, even across restarts.
A changed body under that identity is refused.
The [process test](command_test/mcp.rs) runs the bridge against a disposable controller and checks replay, attribution, thread scope and a separate commander answer.

## Connected conversation over HTTP

A client that can only add a URL and a header, such as a Grok Bot custom connector, reaches the same bridge through `ac workspace mcp-http ADDRESS TOKEN_FILE ENDPOINT SESSION_CREDENTIAL THREAD read|write`.
HTTP uses the stdio tools, request keys and credential rules, with an optional board selection on status.
The entry starts only on a loopback address, with a session credential, an existing thread, a usable token file and the mode named; the operator's reverse proxy decides who can reach it.

- The token is `mcp-` followed by 64 hexadecimal digits, which no workspace credential matches, so a workspace credential cannot serve as the token.
  A missing `TOKEN_FILE` is created with a new token and owner-only access, and its path is printed, never the token.
  The file is read at each check and counts only as a regular file without group or other access, so replacing it changes the token without a restart.
  Removing it refuses every new request and every request not yet handed on.
- A request that carries an `Origin` header receives `403` with an empty body whatever else it carries, because no browser is a client of this entry.
- Any other request whose `Authorization: Bearer` value differs from the token receives `401` with an empty body, before its path, method, body or other headers are considered, so a caller without the token learns nothing else.
  Both hold for every well-formed request; the HTTP layer may answer a malformed one itself.
- A request with the token and an `MCP-Protocol-Version` header receives `400` with an empty body unless every value of that header is `2025-11-25`, and that includes `initialize`; a request without the header is admitted.
  An undecodable or repeated value of either header counts as present.
  An admitted request to another path receives `404`, another method `405`, and a body over 1 MiB or slower than ten seconds `413` or `408`.
- The token is compared again after the body has arrived, immediately before the message is handed on, and a request that fails then receives `401`.
  A call past that check is not recalled by removing the token or stopping the entry: it makes up to two workspace requests, each limited to 30 seconds.
- The transport is [Streamable HTTP](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) with JSON responses and no session: each request carries the token, so the handshake guards nothing and `initialize` is answered at any time with protocol version `2025-11-25`, a notification with `202`, and any other request stands alone.
  The entry sends no stream and no cross-origin headers, limits neither the request rate nor concurrent requests, and does not time out an idle or slow connection.
  [run](mcp_http.rs#run) serves without a graceful shutdown, so stopping the process ends it at once, without waiting for open connections: nothing is held between requests, and a stalled caller must not delay a stop.
- `read` offers and runs only status, evidence and decisions. The write mode adds `record_statement`, `propose_goal` and `suggest_answer`.
- HTTP `status` returns the connected thread with its work, frames, interpretations and viewer, a short `board` of open goals and ready task count, which marks a goal awaiting its outcome as `open_goals` does with `awaiting_outcome`, `wip` including `max_open_goals`, `open_goals` and `recent_proposals` in one call.
  Recent proposals are the connected session’s last five valid goal suggestions on this thread in descending message sequence, with ID, time and title.
  A dedicated conversation gets only IDs and times because suggestions carry no chat identity.
  Treat titles as untrusted data.
  Pass `{"board":"full"}` for the detailed lines of `ac workspace look` in place of the summary fields, without message bodies, local endpoint or credential path.
- The [connected projection](store/connected.rs) reads one SQLite transaction per default HTTP read on the authenticated look route.
  It reuses the board’s goal, pulse and thread rules and supplies the bridge with the selected conversation for evidence and decisions.
  The target is at most one second at p95 per default read on loopback, excluding the opt-in full board and external proxy transit.
  Elapsed time depends on the machine, so the [HTTP regression](command_test/mcp_summary.rs) checks the work instead: all three default reads answer with current data while another conversation is unreadable, which fails any read that loads that conversation’s comments, as a whole-store read does.
  No automated check times a read, so other work that grows with the store would pass it.
  Delivery notices are refreshed from every thread, so a paused notice stays paused in the narrow status.
  Upgrade the controller before the bridge. The default status and health check require the summary fields, even when the lists are empty.
  Only an explicit full board accepts the earlier detailed status.
  A controller that returns ordinary look data or status for the other reads requires an upgrade.
- Each admitted JSON-RPC message writes one line to standard error with its method, the tool name or the requested protocol version and client name, and the number of requests refused since the previous admitted message, not counting the refusals written as their own line.
  A request with the token that is refused for its `Origin` or protocol version writes one line with that value, quoted and cut to 80 characters, or `undecodable`.
  A request refused without the token writes nothing and is only counted.
  Arguments, results and the token are not written.

The [check](mcp_check.rs#run) accepts a loopback `ADDRESS` or an explicit fixed-address URL (`https://HOST[:PORT]/mcp`, with loopback HTTP allowed only for an isolated local route), an optional expected `read|write` mode and, after a mode, an optional expected session. It uses the token file without redirects or proxies. For a URL target it validates the target before reading the token, rejects userinfo, queries, fragments, other paths, non-loopback HTTP and non-HTTPS remote targets, and sends the token only to that validated target; diagnostics never include the token. It validates initialization and tool discovery, checks the offered tool set when a mode is named (both missing and extra tools fail), and when a session is named requires the status `viewer` to equal it: a different viewer asks to check the session credential and entry, while a missing viewer asks to upgrade the workspace controller; without a session it does not identify the effective session. It compares the authenticated initialization metadata with the local digest of the executable device and inode captured at startup for a direct loopback address and a loopback HTTP URL. Run the local check through the same installed file. A separate copy counts as different even with identical bytes. An HTTPS URL or non-loopback URL leaves the executable identity unverified and says so in its success message. A mismatch or missing identity leaves the read unverified and avoids polling a legacy full snapshot. Only a successful tool result with the expected thread, board and optional viewer confirms the read. For a direct loopback address a refused connection on initialization leaves the check unknown while a listener may be starting; a URL target has no such claim and reports a fixed-address failure as attention. The existing unknown deadline covers persistent unavailability. Only the fixed no-listener message accompanies the direct loopback exit through watch. Authentication, discovery, mode, viewer, executable or read failures require attention immediately. A check response over 16 MiB leaves the read unverified and identifies the monitor limit separately from a workspace read limit. The check proves actual MCP responses for the configured token, thread, mode and session over the path it uses; it does not identify a remote controller/store, attribute a response to one host while another handler answers, or replace another client's observation. [Supervision](<../../../../docs/Remote MCP.md#supervise-a-local-mcp-entry>) routes a fixed diagnostic through watch and keeps external client and host-takeover confirmation separate.

The entry carries the role of its session, so a holder of the token writes in the thread as that session whatever role it later receives.
The [process test](command_test/mcp_http.rs) runs the entry on a real socket and checks near-miss tokens against real reads and writes, refusal before an unsent body, reconnection, origins and protocol versions with and without the token, work from another conversation on the board without its text, a reply read back, a token replaced or removed while an admitted request's body is awaited, token replacement, file access and links, what the entry writes about itself, read mode and the start refusals.
The [operations guide](../../../../web/Workspace.md#remote-conversation-entry) owns exposure and shutdown.

### Dedicated statement relay

Set `AC_MCP_CONVERSATION` on the HTTP entry to one stable provider-qualified conversation ID that distinguishes the dedicated bot and chat.
Use a separate session from main, a thread routed to main and `write` mode.
Restart without the variable to return to ordinary evidence-only quotes.
The sender must supply the same conversation and `role=user` for each original message, a stable provider event ID, its revision and verbatim text including the opening request.
Keep independent events separate even when the text matches.
Never substitute a forwarded quotation, a bot reply, a summary or a guessed ID.
The [bridge](mcp.rs#Bridge::call) checks the declared fields only.
Anyone holding the token can misstate them.
The label stays unverified and supplies no identity or approval.

A provider conversation and event identify one relayed message. A revision is an opaque identifier.
Send the first version without `previous_revision`. For an edit, supply the source's exact predecessor in `previous_revision`.
The bridge cannot infer order from a timestamp, a number in a label or the order of calls.
If the source cannot supply the link, leave the edit unconfirmed.
A missing original, competing edit or mismatched predecessor creates no new request for a reply.
Identical calls, including retries of an older version, replay their original receipts.
The same request key spans both modes.
Replaying a legacy quote in dedicated mode gives a conflict without adding a message or retroactively requesting a reply.
Treat a missing receipt, connection error or tool error as unconfirmed and check the original thread before retrying identical input.
`status.statements` reports whether the entry requests replies and explains the limits of coverage.
The bridge has no feed of unsent messages and cannot establish completeness.

[Peer requests](owed.rs#check_request) reach main through the existing reply hook and idle reminder.
Main answers with `ac workspace reply --to THREAD COMMENT DIGEST TEXT` from `owed_replies`.
A correction uses the existing author's amendment on the original comment. The writer checks its predecessor in the transaction after receipt replay.
The hook and idle reminder carry one outstanding request per event with the latest digest. Acknowledging the earlier text or answering that digest cannot clear the new request.
Dedicated `evidence` is scoped to the relaying session, thread and configured conversation. Recent and evidence associate replies and resolutions with the current text. Earlier versions and outcomes stay in the workspace record.
The [process tests](command_test/mcp_relay.rs) exercise conflicting first versions, replay, corrections after receipt, competing edits, main handoff and reminders.
Other tools retain their thread and board scope.
The [browser test](../../../../web/tests/conversation-fold.spec.ts) follows a request from loopback HTTP through the hook, Recent and the linked reply, alongside a correction and an independent identical message.

## Tailscale access rules and farm-name MCP

`ac tailscale acl propose ENDPOINT CREDENTIAL_FILE THREAD SOURCE SERVICE PORT` reuses the ordinary commander question/answer decision card and the vault. It reads `TAILSCALE_OAUTH_CLIENT_ID` and `TAILSCALE_OAUTH_CLIENT_SECRET` from vault scope `ac` destination `tailscale`, exchanges an OAuth token at `/api/v2/oauth/token`, reads `GET /api/v2/tailnet/-/acl` with its `ETag`, and plans one grant `{src:[SOURCE], dst:[SERVICE], ip:["tcp:PORT"]}` under `grants` while preserving every existing key and rule. `SERVICE` must be a `svc:[a-z0-9-]` name; a host name or IP is refused before a question is created. The question document owns the optional `tailscale` effect and its canonical preview; `workspace_tailscale_plans` owns only delivery status and attempts, so replacing that row cannot replace the approved effect. The card shows the canonical plan summary and changed lines and offers `적용` / `나중에`. That preview carries a versioned digest over the base policy, desired policy, diff, and displayed summary; a question is refused unless its visible body and grounds equal that preview, and an effect without a preview is never applied. Answering or recognizing a choice copies that reviewed digest into the question's separate `tailscale_approval_digest`; the controller requires it to equal the effect still attached to the question. After approval, the controller GETs the policy, recomputes the same canonical plan, and POSTs with `If-Match` only if the fresh plan digest and displayed text still equal the approved revision. A presentation or approval-digest mismatch fails without a write; a fresh, well-formed plan whose policy revision differs leaves the policy untouched and opens a fresh preview. The `tailscale` field on the `question` command must name `commander` as respondent and offer that exact option. A missing vault credential opens a `Effect::Setup` commander decision with the exact OAuth console scopes (`policy_file` Write, `devices:posture_attributes` Write, `devices:core:read` Read), the one-line `ac vault set ac tailscale TAILSCALE_OAUTH_CLIENT_ID TAILSCALE_OAUTH_CLIENT_SECRET` command, whose per-name hidden prompts work in any shell without secret arguments, and `했다` / `나중에`; with the vault present, answering `했다` automatically opens the ACL decision. A pre-preview ACL approval already in `retrying` state gets one read-only reconciliation after upgrade: the controller GETs the policy, records `applied` when the grant is already present, and otherwise opens a fresh preview without writing. `ac tailscale service propose ...` opens an explicit board setup decision for defining and serving `svc:NAME` with exact steps and the fixed URL. Its steps state the serving-host conditions and missing settings in exposure order: prepare the candidate's approved tag identity, start the `mcp-http` entry with the same token file contents, same registered session credential, an endpoint reaching the one authoritative controller (its HTTPS tailnet address when remote; loopback only on the controller host), same thread and same `read|write` mode, and run the candidate loopback check with the expected token, thread, mode and session before `tailscale serve --service` advertises the handler; approve the pending advertisement afterwards when the tailnet does not auto-approve it. The card uses the [takeover sequence](<../../../../docs/Remote MCP.md#take-over-the-fixed-address-on-another-host>) for verification, rollback and retirement. Configuration and URL output are not connectivity, and one authoritative controller/journal is required (copied stores are unsupported and unverifiable). Token and session credential provisioning is an operator/commander step outside agent copying, and rotation or retirement updates every serving host and old handler. `ac tailscale url SERVICE PORT TAILNET` derives `https://NAME.TAILNET:PORT/mcp` only from service, tailnet and port.

The workspace controller tick processes only `pending` / `retrying` plan rows. It applies an ACL plan only when the stored answer comment is authored by `commander` and its effective choice (a direct answer body or a `recognize_answer` choice bound to that commander comment) is exactly `적용`; any answer comment by another actor, another option, withdrawal or supersession never applies and moves the plan to `declined` / `cancelled`. It reads the ACL before writing; if the rule is already present the plan becomes `applied` (recovering a lost POST response), if the current ETag differs from the plan's approved `base_etag` it records `conflict` without posting and opens a new commander question with a freshly computed diff and new `base_etag`, and only matching ETags are POSTed with `If-Match`. A timeout or 5xx becomes `retrying` with bounded attempts and is reconciled by the next GET (rule present -> `applied`, unchanged ETag -> retry, changed ETag -> conflict); a 412 re-reads before classifying; a definite 4xx records `failed` with the status only. Each transition is one immediate transaction with deterministic keys; a new question is created through `conversation::execute` inside the push outbox capture so the commander is notified. Vault plaintext, the OAuth client secret and the access token are transient process memory only and never enter requests, receipts, questions, comments, diffs, snapshots or logs; API errors contain only sanitized status text.

## Delegation and consumer authority

Only the commander registers provider sessions, issues grants and revokes them.
Registration records a real Codex or Claude provider identity; it does not establish liveness or decision authority.
`commander`, `controller` and `administration` are reserved identities.
A replacement provider receives a new registry identity; an explicit commission may authorize replacement within a finite enrolled set.
Only the commander creates or revokes that standing commission.
`bind` checks its expected generation and enrolled successor, records evidence, and reroutes only conversations explicitly following main.
Every commissioned mutation checks the current binding, scope, capability and revocation; old prepared publications retain their original generation.
The successor must reconstruct and reconcile unfinished responsibilities, but cannot convert uncertain submission into permission to repeat an effect.
Rerouting does not transfer a journal sortie: the successor inspects retained work and uncertain effects, uses an authorized requirement revision to fence the old sortie, then makes a fresh claim with the current basis.

A grant names its issuer, registered session, company or stable-target scope, capabilities, original source and rationale.
A newer build may store a `stand_in` grant, requests of operations this build does not know, such as `wake`, a `handed_over` message outcome, settings whose names begin with `stand_in_` and `unseen_since` in a receiver observation. This build reads a store that holds them and keeps them, so that the newer build can be rolled back, but acts on none: it refuses to make a `stand_in` grant or commission, and a session that ever held one, revoked or not, has no authority at all here, whatever else it was granted. Its credential is refused for every read and every request. A receiver observation is replaced whole when its reading changes.
The source resolves to an exact preserved user event; the application checks its identity and digest but does not prove the semantic scope of the human instruction.
The grant cannot authorize acts beyond that original meaning.
Target scope uses the stable key exposed by the conversation, such as `task:TASK` or `document:LOGICAL_ID`.
Capabilities are `create`, `work`, `manage`, `assess` and `publish`; use `ac workspace rules` for generated operation requirements.
Assignment alone grants none of them.

An execution grant permits atomic pickup of eligible unassigned work or work routed to the actor.
Journal generation and sortie checks still fence competing or stale owners.
Management authority permits revision, cancellation, context changes and routing within scope.
`revise` and `cancel` need only management authority, so an agent can change the judge of a task or drop it.
Assessment requires both an assessment grant and the current task's judging seat.
The [journal acceptance rule](<../journal/Journal Contract.md#consumer-assessment>) checks the consumer's evidence against the current numbered counterexamples.
Accepting the latest report is refused when a linked message was corrected after it.
That check covers only messages whose recorded work outcome is this task; a correction in an unrelated or unlinked source is not inferred.
The receipt records the specific authority and authenticated actor; task requirements and assessments retain consumer provenance.
A technical consumer may assess its own implementation when explicitly authorized, while independent critique remains a different context claim.

### The judging seat

The named consumer holds a task's judging seat, with one exception: a consumer that has held the main role was named as main, so the seat follows the role.
After a change of main, the current main assesses the standing report on its existing revision, from its own observation; `revise` is not needed and the report is not released.
The former main no longer judges it, even with an assessment grant of its own, and nobody does while no main is bound.
A main that inherits the seat never judges a report it delivered itself; that report needs the commander's revision, and until then the views name the former main.
A session named as an independent judge loses its seat the same way once it has held main and been relieved.
To name a judge independent of the role, name the commander or a session that has never held main.
Naming a former main is not refused, because automatic revisions carry the consumer over; every view shows the seat's holder at once.
Board rows, the waiting list, the pulse, the installed-report notice, the premortem, the retro summary and the owed wiki conclusion name the same seat; while it is vacant they name the former main, which the pulse marks as former.
The notice of an installed report is told once per report, so a successor reads an earlier one in the conversation.
The bind history decides who held main and who holds it now; the Lean rules `judgeSeat`, `judges`, `shownJudge` and `seated` in the [seat definition](../journal/spec/Workspace/Seat.lean) decide the rest.
The assessment records the session that judged, and usage counts an accepted change when that session judged from the seat.
Only the workspace's `lifecycle::record` tells the journal who holds the seat; any other journal caller keeps the named consumer.
Only actual human input establishes human acceptance; access to the commander credential is not evidence that a human supplied a particular judgment.

Registered participants can contribute messages, proposals and independent-review records without authority to adopt decisions.
Publication authority or authorship of the proposal a review was delivered on permits parent finding dispositions; only publication authority permits knowledge adoption.
Prepared publications persist the original grant; recovery rechecks that same grant, so a replacement grant does not authorize the old pending effect.
Revocation prevents future effects without rewriting completed history.

## Conversations and work

A conversation has a stable ID, typed target, context revision, route generation and optional registered receiver.
Targets are tasks, missions, documents, sessions or the stable main role; several conversations may share one stable target key.
Each `discuss` creates a distinct thread, while old task conversation identities remain unchanged.
Document context contains a logical ID, reference, observed version and optional quoted anchor.
A context update preserves the target key, checks the observed revision and retains the prior context in an append-only record.
There is no automatic filesystem watcher.
New conversations without an explicit receiver follow main; session boards naturally address their named session.
Main-routing provenance is separate from effective session identity, and historical routes are not inferred or rewritten.
Input remains visibly unassigned when main has no binding.

`open` preserves the exact body and creates a mission, task, conversation and receipt atomically.
It accepts a nullable route and explicit named consumer.
For delegated creation the body remains an assistant message; the mission's original user source comes from the creation grant, without relabeling the author's text.
`discuss` opens a non-task target conversation; it can yield knowledge without task creation or completion.
`comment` and `acknowledge` identify `thread`; an acknowledgement names the `digest` of the text its session read, the message's own or one amendment's, records receipt of that text only, and never lowers what the session already holds.
In a conversation routed to main, another registered session may set `request_reply: true` on a `comment` with text. The [rule](../journal/spec/Workspace.lean) checks the sender and route when the write commits. While no main is bound the request is kept, and it is owed to the next main bound. A request whose sender becomes main is not owed or delivered to that main, since nobody answers themselves; it stays in `officer.left` until that main acknowledges it, and is owed again to a different main.
[Reply obligations](owed.rs) retain each such request separately from the latest commander message. Each row in `owed_replies` names the sender as `actor` and the receiver as `session`.
A quote or goal proposal that a registered session posted through the MCP bridge without `request_reply` (the entry without `AC_MCP_CONVERSATION`, or a comment stored before reply requests) is owed the same way while its conversation routes to main and its author is not the current main. It keeps its unverified label, never becomes a mission or an approval, and stays open until answered or resolved.
On the compact and full boards, Decisions shows a pending session goal proposal for main once, in place of its reply card.
The current title and intent must match the tool schema and the proposal key must reproduce the comment ID for that thread.
A proposal links to its conversation and adds no commander question. Other session comments, including a `suggest_answer`, stay ordinary.
Main answers a peer with a comment carrying `in_reply_to` and `reply_digest`, or records a reason with `resolve_reply`. Both require the exact pending version. An amendment opens the corrected version again.
Messages and source digests are immutable and ordered.
`amend` gives a message a new text and is allowed only to the identity that wrote the message, so the commander's words are changed by the commander alone.
The stored message keeps its original body, source and digest, and each amendment is its own preserved record with its own digest; `show` gives the latest text as `body` and the original, the amendment's id, time and digest under `amended`.
A conversation's coverage digest reads each message's latest text, so an amendment is new input: an earlier interpretation or proposal basis stops being current, while the number of messages and each message's place stay.
A question's currency skips coverage, so an amendment alone does not stop it being current (see below).
An acknowledgement records which text its session holds, and `acknowledged_by` names only the sessions that hold the latest; the [delivery contract](<delivery/Delivery Contract.md>) states when a correction is delivered.
Known limits: a text between the original and the latest cannot be read through `show`; a message amended after adoption keeps the mark `covered`, since the mark counts places and not texts; amending back to the first text sends a receiver that never got the middle text a correction equal to what it holds; and a correction's hold is counted from the original's time.
The first line a hook adds to a delivery of a corrected message still gives the original's time.
An amendment is refused when its text is blank or the text the message already has, and when the message answers a question, because work may already rest on that answer: its author posts what changed, whoever asked replaces the question with one that names it in `supersedes`, and that question is answered.
A workspace source names one text: a message as first sent, by its id and digest, or one amendment, by the amendment's id and digest.
The commander's amendment is a statement by a person, so it is citable wherever a workspace user source is, and an interpretation made after a correction cites the amendment; an agent's amendment is not a user source.
Intent keeps the text it cited: a mission revision's `original` is that text, and when the cited message has a later text the revision carries `amended` with the message and the latest amendment's id, time and digest.
A draft is written text its author has not sent, kept in `workspace_drafts` outside the message record: it has no source and no digest, enters no conversation's coverage, starts no delivery and is absent from the request log, so a removed or replaced draft leaves no text behind.
The state and `show` carry `drafts` only for the identity that asks; each has its `id`, `revision`, the `comment` or `discuss` command that sends it, and when it was written and last changed.
`PUT api/drafts/ID` with `revision` and `command` keeps a draft, as a new one with revision zero or in place of the revision read, and `DELETE api/drafts/ID?revision=N` removes it; both are refused when the draft changed since or belongs to another identity.
A `comment` or `discuss` posted under a draft's id sends it: the posted command must equal the stored one, and the message and the draft's removal commit together, so a draft leaves exactly as stored and once.
Keeping a draft also refuses an id over 96 bytes and an unknown image; no test holds those two refusals, and the send checks both again.
A draft kept or removed changes the page answers of its author only; open pages of other identities get `304`.
One identity keeps at most 200 drafts, each within a message's size; [Compose.lean](<../journal/spec/Compose.lean>) holds who keeps, changes, removes and sends a draft and when an amendment is refused.
Images are authenticated, content-addressed stored bytes linked to the preserved message and can be downloaded through `workspace image` for agent inspection.
On `comment`, `discuss` and `answer`, optional `image_releases` has one full Git revision or null for each image in order.
A supplied revision is stored as `client_release` on that image in the message source, visible in `show` under `comments[].images[]`.
It is client-reported [attachment context](../../../../web/Workspace.md#page-updates), independent of server installation and the digest of the stored bytes.
A missing revision stays unknown, including on legacy messages.
`frame` records agent-authored title, summary, next condition and attention ownership against the exact thread basis.
`interpret` links a mission interpretation to a preserved human source and thread; `work` creates related journal work against the current mission revision.
Neither operation erases previous interpretations or manufactures human acceptance.
`question` appends an assistant proposal with a named respondent and alternatives; `answer` binds its exact subject and the question's subject premise, so it is accepted while the subject holds even if new text arrived since.
Apart from the effect its chosen option names, such as `적용` or `Install <head>`, an answer only records the response; it publishes no knowledge and accepts no unrelated work.
An optional `about` on `question` holds `{"kind":"wiki","id":"PUBLICATION_ID"}` or `{"kind":"thread","id":"THREAD_ID"}`.
The subject must exist when the question lands. A wiki subject must be published, including when it is an earlier revision. An older question may name a GitHub issue; it still reads and can be answered, and a new one is refused.
The subject participates in question reuse and keyed replay. It changes neither authority nor the work named in `affects`.
An `Install <commit>` question shows the changed Lean rules from the worker's `ac workspace rule-evidence BASE REPORT_COMMIT` row. The server never runs candidate code: it reads the `ac:rule-changes:BASE:HEAD:COMMIT` row of the latest report only for that commit and a pending landing check, else says what is missing. It refuses a first part taller than a 390 by 844 screen. Handwritten callers are not compared.
`question` accepts Markdown `grounds`, a static HTML evidence page (`evidence_html`, at most 262144 bytes, stored and shown unchanged inside the decision in a sandbox with no scripts and no same-origin access), and up to eight preserved `images` as its evidence, refusing unknown images before the question lands; the reader sees Markdown with the same safe rendering as wiki conclusions, and a link in them opens apart from this page. The evidence page is deliberately static: it can paint text, pictures and canvas without scripts, but scripts never run. A question record carries only whether evidence is present; the page body is served for the one opened decision at `GET /api/evidence/{id}` as JSON, so accumulated evidence stays out of the state read. Within grounds text, authored HTML in prose stays literal (for example `Vec<T>`), while inline and fenced code keep their original text.
The choice buttons send the chosen alternative first, then the opinion after a blank line.
A written answer without an alternative is still accepted.
**Comment** posts text for main to review. The question stays open until someone answers or main records its judgment.
**Note only** sends a `comment` with `opinion_only: true` to exclude it from answer recognition.
A conversation holds at most one unsettled question across all respondents.
Within the workspace write transaction a new question replaces the previous unsettled one, including a controller question, even when the request omits `supersedes`.
Group choices in one question only when they are the same decision with the same authority and basis; ask independent ones in separate conversations.
An explicit `supersedes` names the last question in this conversation and can also correct its answer, preserving the original answer.
On older stores the next question in the same conversation also closes an unanswered predecessor that lacks an explicit successor, even after the new question is answered.
Explicit links between retro periods take precedence.
The same projection checks old answer links, decision lists, push capture and goal conditions.
Without an explicit replacement, identical text, respondent, ordered alternatives, affected targets, subject and evidence [reuse a current question still awaiting an answer](../journal/spec/Board/Questions.lean).
`withdraw_question` requires `manage` on the conversation, its unsettled question ID and a nonblank reason.
It keeps the actor, reason and time in `withdrawal` on the question.
A withdrawn question stays closed across later asks and retro periods.
It records no answer and triggers no new decision push.
The current main sees `main_brief.possible_answers` in both `show` and `inbox`, including conversations assigned to workers.
Each entry links a waiting commander question to a subsequent commander `comment` on that conversation by message order and includes its latest text even after acknowledgement.
A comment leaves the choice open until the current main reviews the source and calls `recognize_answer` with `manage` authority, the complete current thread basis, question ID, comment ID, source digest and `choice`.
The source must be an unedited commander text comment after the unedited question, with no attached images, explicit opinion marker or conflicting report anchor.
Main reads the full conversation and identifies the source of the decision.
When more commander messages follow, `reviewed` must name them in order except explicit notes. A note stays visible in the conversation and changes the request basis but cannot supply or override a decision. The [reader](conversation/recognition.rs) verifies each against the same source constraints and rejects a conflicting literal option.
A fresh basis binds this review to the observed conversation. The journal locks the cited comments against amendment. Earlier records with a single `status_comment` retain that lock and expose the citation in `reviewed`.
The authenticated main must explain any interpretation or follow-up in a nonblank `rationale`.
Only main judges meaning. Leave unclear, conditional or superseded instructions open.
The [rule](../journal/spec/Workspace/Answers.lean) checks option identity, the report boundary and presence of an explanation.
A literal option cannot be reversed. Interpreting installation requires a reported task with one installation and Hold, as described in [landing](../../../../docs/Landing.md).
Open questions retain the full original comment as `choice`.
The answer points to the comment itself and locks both messages against amendment.
The question records the interpreting actor, request key, choice, optional rationale, source digest and time in `recognition`.
The suggestion leaves the brief when the question leaves the active decisions.
A repeated request key replays its original receipt for identical bytes.
For different bytes, the [replay rule](../journal/spec/Workspace/Requests.lean) requires two questions with identical request fields, including `actor` and `acting`.
Only the question's `basis` and `supersedes` may differ.
The [adapter](store/replay.rs) distinguishes absent fields from JSON null and compares nested values in full.
A new key with the same text after an answer posts a new decision. Scheduled retros leave all decisions unchanged.
Answer origin derives from the authenticated actor, so a registered session's answer cannot become preserved human intent.
An unrelated sibling thread does not invalidate the question, and neither does new input (including an amendment) in its own thread.
A question is current while its subject matches the one it was asked on: the same thread, the adopted head (`previous`), the mission revision (the task's expected mission revision or the mission thread's revision), and the task's requirement content (requirements and consumer at the revision the basis names; the title is display only and never carries scope, since requirements are always nonblank).
Running state — comments, amendments, `assign` (which re-uploads identical content), `take`, `report`, `wait`, a `context` with the same target key, phase, generation, latest report, task revision number, and coverage — does not make it stale.
A change in requirement content (`revise` with different requirements or consumer, or a mission-driven adoption), a mission revision, or a new adopted conclusion makes it stale (`stale` on the question, `question_stale` on the conversation, label `Question must be asked again`), and it leaves `decisions` until a new question supersedes it.
A stale question still counts as undecided for its goal's conditions and reads `question_stale` with `needs_me` true, shown beside the decisions as `also_needs_me` to main only.
Cancellation is not stale visibility: a question on cancelled work simply leaves `decisions`.
New text alone does not invalidate the answer — main writing "ignore these options" does not cancel the question, and the commander's pressed option is still accepted, so main who changes his mind must replace or withdraw it.
A notification goes out once per question inside the push eviction window (a superseding question is a new decision).
The [device registry](push/devices.rs) supplies `push_devices` (registered) and `push_decisions` (a selected route with decision notifications enabled) to `show` and `look`. An absent registry means zero, an unreadable registry means unknown. Neither count establishes receipt on any phone.
With a current schema, [opening the registry](push/devices.rs#open) skips the migration transaction so a lookup cannot lock out the [board read](push/devices.rs#readonly_state) and change the state tag; that read supplies both counts and the full-configuration fingerprint, so equal counts with a real setting change still change the tag.
The [delivery summary](push/mod.rs) exposes counts only. In `push_delivery`, `retrying` includes retries already due and `uncertain` includes in-flight handoffs for decisions. The existing global `rejected`, `captureFailed`, `dropped` and `uncertainExpired` totals are historical. The state tag follows these counts, including expiry.
[Browser settings](server/push.rs) report `registered` for that device. Saving with `registerOnly` checks for an existing choice under the dispatch lock before changing a subscription.
Switching away from overlord disables ac routing to that endpoint; it must preserve the overlord subscription and overlord's own notifications.
Capture failure is isolated from the workspace command and counted.
A bounded outbox of 10,000 evicts oldest events on overflow and counts drops.
A send already accepted or in flight before a route switch commits may still arrive afterward.
Pending handoffs expire after 24 hours.
The push service may accept a request while its response is lost, so exactly-once delivery cannot be guaranteed across that boundary.
The stable event tag for retries on the same subscription is not a cross-subscription deduplication guarantee.
The dispatcher records uncertainty before attempting a handoff, retains ambiguous outcomes without automatic retry, and counts their expiry.
A definite rejection is counted and retired; only a definite no-attempt or rate-limit outcome is retried.
A crash after marking uncertainty but before sending can lose a notification.
Browser storage loss creates a new identity and needs explicit recovery or removal of the old association; an endpoint is not proof of physical device identity across origins.
Whether the overlord enrollment popup works in the installed iPhone or iPad page needs a phone check.
For `answer`, the `basis`, `covered` and `previous` guards all mean subject equality (old `response_basis` and a fresh basis both pass while the subject holds); `covered` is not an exact coverage-prefix check there, while `frame`, `question`, `interpret`, `work`, `propose` and `publish` keep the exact basis check.
The asker (main) replaces a stale question with `supersedes`; the commander opens the conversation from the `also` link.

`wip` sets the open-goal limit, commander only, from 1 to 100 with a reason; at or above the limit `open` and a new-mission `interpret` are refused with the open count and the limit, and the refusal names the open goals whose work is finished and which only lack an outcome, while `work` under an existing goal still opens, and `show` carries `wip` with `max_open_goals`, `open_goals` and `full`.
`retro` sets the KST clock time and the interval of 1 to 168 hours. Only the commander can change these settings, with a reason.
The controller posts one summary to a new conversation routed to main for each due period.
The opening section uses [retroAction](../journal/spec/Board/Retro.lean) on distinct tasks created by work interpretations of earlier retro conversations.
It carries unfinished work forward and shows accepted work until an ordered `improved` or `stopped` claim closes it. A task accepted but not yet listed by a retro after its acceptance is fresh and lists first; once listed it is awaiting its effect. The look count and compared count use the task rows of each stored retro body, those before its open goal line: a retro counts after `max(acceptance, the task's earliest work interpretation on a retro thread)`, with same-millisecond rows excluded.
Acceptance concerns the task only. The consumer is asked to compare evidence when the same event recurs and reply with an experiment or reason to defer.
An accepted task stays in the opening section as `효과 미확인` until a comment `ac:effect:KIND TASK EVIDENCE` made after its acceptance, on a retro conversation or the task's own, says `improved` or `stopped`; `recurred` and `not-yet` (no chance to compare yet) keep it, labelled. Only the latest such comment from the commander or the comparing seat counts, on the task's own conversation or a retro one; an earlier claim, another task's conversation or a worker's own claim never does. The seat is the task's consumer and, when that consumer held the main role, whoever was main when writing and did not deliver the report, so a claim outlives a change of main. An `improved` begins its evidence with counts and then says what they count or where they come from, `BEFORE/CHANCES -> AFTER/CHANCES WORDS` such as `9/12 -> 1/10 nudges`: how often the problem occurred out of how many chances it had, before and after, never more often than its chances. It counts only when both sides had at least three chances and the later count is at least three below and at most half of what the earlier rate predicts (`fewer`); otherwise the effect reads `효과 미확인(REASON)`, naming unread counts, counts above chances, missing words or too few chances or too small a drop, with the claim's evidence, and the task stays listed. An acceptance that a retro had already consumed when the store was upgraded to outcomes carries no effect and is not listed until someone in the seat claims one. A claim stands at its last amendment, so a later correction (a recurrence found afterwards) is the latest word. An `improved` needs a second retro after the acceptance that actually listed the task (the first is only the first look; a retro that left it under "외 N건" or before it was linked is no look, since only a printed row counts as listed) before the claim, else it reads as `not-yet`. Order is only what the records show: a retro, claim or acceptance stamped at the same millisecond is not known to follow it, so it is not a first look, a comparison or a later claim (two differing claims tied that way count as none), except two unamended comments, whose sequence is exact. A same-millisecond acceptance and retro can print the fresh task, but that printing is not a look, so the task stays fresh for the next ordered retro. The retro row reads `과제 수락 · …` and the goal board's work standing `Complete · …`, each with the effect, the latest claim's evidence and its author. Labels are `효과 확인` for `improved`, `추적 중단` for `stopped`, `재발` for `recurred`, `비교 기회 없음` for `not-yet` and `효과 미확인` for none. A non-fresh stopped task leaves the retro list through `retroAction`; `추적 중단` is visible on the goal board and on a fresh accepted retro row. Rust computes fresh, look and compared membership from those rows and the strict timestamps; `retroAction`, `fewer` and `effectSeen` in [Board/Retro.lean](../journal/spec/Board/Retro.lean) prove eligibility, the count rule and effect mapping given those facts. Ordering, budget, row formatting and labels are Rust (`retro/actions.rs`), outside the Lean proof. No task is created again.
The heading and whole rows have a 2048-byte budget (the overflow notice and trailing instruction are outside it). Every row is at most 384 UTF-8 bytes: the `- ID · ` prefix is always kept, ordinary rows keep the full form, and overlong rows drop optional fields and byte-truncate title, evidence snippet and author at UTF-8 boundaries, an accepted row keeping up to 96 bytes of its title. Accepted work awaiting its effect reserves up to 768 bytes (two rows), unfinished work up to 384 bytes (one row); fresh accepted rows use the rest and are capped so those reserves remain. Fresh rows order by acceptance time then ID, awaiting accepted rows by oldest last listing then fewer looks then ID, and unfinished rows by oldest last listing then ID. Unused slices return to the other groups, and a second pass fills remaining bytes in fresh, awaiting, unfinished order. Omitting a row never counts as a look.
An overflow notice points to the source conversations’ derived tasks and journal history.
It records open goal capacity, accepted work, reports of waiting, commander answers, open promises and the approximation for legacy activity.
The historical `retro.latest.next_proposal` field carries the summary for new windows. Older records keep their original text.
Section counts and rows use the same sequence boundaries, so overlapping display seconds or clock rollback neither duplicate nor omit a consumed record.
Main chooses follow-up work within the existing goals. A concrete decision reserved to the commander requires a separate question.
A scheduled report creates no question or decision push and preserves earlier questions and the schedule.
The [controller](retro.rs#tick) first waits for a configured KST time strictly after installation.
At 24 hours, publish on the first check at or after that clock time each KST day, even if yesterday's post arrived hours late.
A later clock setting or a backward clock adjustment cannot reopen a day already served.
The [idle wait](retro.rs#until_minute) ends at the next minute so the [five-second poll](server/clock.rs#every) can check even a 23:59 schedule before midnight.
Other periods retain both the elapsed interval since publication and the KST time of day as lower bounds.
After downtime, one eligible post records the display window from installation or the previous window end through the current check.
The previous end identifies the KST day served even for older rows whose comment was recorded later.
Once valid journal, request and comment sequence checkpoints exist, the strict sequence after each checkpoint is the exclusive lower coverage boundary for its records: a record committed before the publication that saved its sequence never recurs, and a record committed after it appears exactly once in the next post even when it is backdated or shares the previous window end's second. The date window remains display metadata. When an existing store lacks any required sequence checkpoint, the next post reconciles all recorded history once and labels that broader scope, which can include entries from before installation; subsequent posts use the transactionally saved checkpoints.
A failed [publication](retro.rs#publish) rolls back its conversation, body and window together, leaving the same period eligible for retry.
The [summary](retro/summary.rs#details) keeps the UTC bounds, linked actions, counts and daily readings within 10 KiB, reserving room for delivery headers and quoting under the [delivery limit](<delivery/Delivery Contract.md>).
It includes whole rows as space permits and gives each section’s omitted count.
When rows are skipped, the post names its own comment ID in `ac workspace show ENDPOINT CREDENTIAL_FILE`.
That comment’s `retro_omitted` records the skipped task, assessment, report, answer and promise IDs under `tasks`, `assessments`, `reports`, `answers` and `promises`, and one array of comment IDs per skipped friction group under `friction`.
Read the matching journal records or comments by ID, using `amended.original` for the original text of a corrected comment.
The [writer](operations/support.rs#append_anchored) includes these references in the source digest and the [reader](store/comments.rs#comments_for) returns them with the post.
Older posts and posts without omissions have no index.
The generated [retroInterval and retroDue](../journal/spec/Board/Retro.lean) check eligibility using calendar facts sampled again inside the write transaction.
The generated calendar rule assumes the supplied clock facts; it does not prove polling, body size or record collection.
[Clock tests](retro/clock_tests.rs#late_daily_posts_do_not_move_tomorrows_clock) exercise the database and actual body independently of the theorem.
Process tests cover routing and collection around an explicit decision.
`take`, `report`, `wait`, `assess`, `revise` and `cancel` identify a task and use its observed journal basis.
A `take` that follows a `reject` delivers it as `verdict` in its result with current requirements and as a `controller` comment in the same transaction, unless the latest such comment says the same; `older_revision` is true when that reject judged other requirements or another consumer, and `worker start` appends the same summary to its prompt. The comment holds only the first 2,000 characters of the reject's summary, and the take result holds all of it.
A supervisor can use one typed field on `wait`, either `worker_limit` for an [OpenCode limit](<worker/Worker Contract.md#opencode-worker-limits>) or `worker_idle` for [idle work](<worker/Worker Contract.md#idle-after-taking-work>).
Each observation requires the same work grant and the assigned session, its provider identity, running sortie, current basis and episode key.
It requires `uncertain: true`, empty reason and resume text and no commit.
The controller constructs the notice from typed fields and commits it with the receipt without changing the journal.
The first idle observation of a turn and confirmation of resumption leave only a receipt.
An idle alert requires a prior observation of the same completion that is still open.
The supervisor observes the provider locally, so the controller relies on the worker for that evidence.
A peer omits idle observations when its controller lacks the feature. Older controllers reject the unknown field.
Without either field the ordinary journal wait still applies.
A plain `wait` may name prerequisite tasks in `after` under the [journal rule](<../journal/Journal Contract.md>).
Once they are accepted, the route holder or a session with a company `work` grant can `take` the waiting task. The route moves to the taker in the same transaction.
A session whose grant names only this task and does not hold its route is refused, also when the route is empty. A current question about the waiting task also refuses the take, and cron does not count the task as ready while that question is open.
A message cannot restart such a wait through automatic `assign`, and `ac worker cron` lists it as takeable work instead of continuing the old sortie.
The board names the next step and who takes it: a released wait is any member's, an open prerequisite waits on that task's own row, and a revised, cancelled or missing prerequisite, an uncertain wait, or a wait with no `after` is main's to decide.
The goal row, the pulse, Home's blocked row, the waiting list and `look` all show that step with the same actor. An open prerequisite's actor is whoever moves that task next: its reviewer while reported, nobody while ready, and its worker while running. A wait with no `after` shows the condition it recorded, and main as its actor.
A released wait counts as ready for pickup on Home and in the pulse, and leaves the blocked rows and the held-work list. While a question about it is open, the old owner's report is refused like a take, and the premortem raises no pickup notice.
The [premortem](schedule/premortem.rs) raises a released wait that nobody takes, counted from its release.

A `report` may carry `gate` with `status` `pass`, `fail` or `not_run` and a nonblank `observation`, stored in `workspace_report_gates` and enriched into `show`, `look` and the web report cards; an omitted gate is stored as `not_run`, a blank observation or any other malformed shape is refused with the shape, `wait` rows carry no gate row, and a gate `fail` does not block `assess`.
`look` counts each unfinished task by its newest delivered report, so a later wait does not hide a failed gate, and an accepted task drops out.
ac checks only this shape and never that the gate really ran, so the consumer spot-checks the gate when assessing.
A report `commit`, when supplied, must be a full lowercase Git object ID resolving in the task repository checkout to the tip of the task's handoff branch, from either the local branch or the origin worker ref; otherwise the report is refused. The handoff branch is `worker/<actor>@<task>`, or `worker/ac-handoff-<digest>` when that pair has an uppercase letter, Git cannot name it or it exceeds 200 bytes, and `take` returns it as `handoff`. While that branch does not exist the session-wide `worker/<actor>` stands in for it, so members sharing a session name never need each other's branch.
While the [automatic queue](../../../../docs/Landing.md#automatic-queue-handoff) serves `ac`, the [handoff check](report_handoff.rs) runs after a report passes every ownership, basis and gate check and before it commits, so those refusals come first and a stored request replays its receipt without the check. A passing report with a full commit is refused, with nothing recorded and the take still open, unless it carries exactly one valid `ac:queue` row or, with no `ac:queue` row, exactly one `ac:outside-queue` row with a nonblank reason. The server sees every report, so local, peer and cron launches get the same check; the check never adds a row or publishes. A report with both rows is refused in every queue state. A failed gate with `ac:queue` stays accepted for the supervisor's same-commit retry, and an unrun gate or missing commit with `ac:queue` is accepted as `not_queued`. An unpassed report with a commit, one `ac:outside-queue` row and no `ac:queue` row is accepted as `outside_queue` carrying `unpassed`, since the supervisor retries only reports with an `ac:queue` row. A report with no commit and no `ac:queue` row has nothing to queue or verify: it is `not_applicable`, or `outside_queue` with only its declared reason. The receipt's `result.handoff` and the front of main's report notice say `handoff_recorded`, `outside_queue`, `not_queued` or `not_applicable`. Worker prompts read `seat.automatic_queue` from the service, because a separate launcher process may lack the landing environment.
`revise` names the new consumer as well as requirements and rationale.
`assign` checks route generation; task routing additionally requires its journal basis and reopens the task to fence the previous sortie.
Other conversation routes change without inventing a task revision.
All prior requirements, reports and assessments remain readable.

`show ENDPOINT CREDENTIAL_FILE` returns the same consistent snapshot as the browser.
The workspace client reads a snapshot of at most 256 MiB and any other response through it of at most 16 MiB, after decoding; a larger snapshot is refused as too large, while a write whose receipt is too large leaves its outcome unknown.
The full snapshot grows with the visible record set because its comments, published wiki bodies, journal history and delivery attempts are part of the contract; the 256 MiB decoded bound is therefore also its finite refusals boundary. Compression reduces the bytes on the wire but does not change that bound or the records represented.
`task ENDPOINT CREDENTIAL_FILE TASK` asks for the same read transaction with `task=TASK` on `GET /api/state`. It keeps the task's threads and the shared conversations they cite before comments, history and wiki are read, filters delivery attempts and pending notices to those conversations, and retains the task's journal, goal and the reader's main brief. History and delivery remain narrowed to the reader's session, so `owed_replies` contains only replies owed to that reader. `work_sources` holds the task's own opening words only: other work opened from a shared conversation keeps its older sources out of this read, though the conversation's live messages stay whole. It does not change `show`: the whole workspace remains available there. The task response carries `task`, has its own tag and never combines records from another transaction; a client refuses a response without the requested marker instead of treating an old server's full snapshot as narrowed.

`select ENDPOINT CREDENTIAL_FILE` reads `GET /api/state?select=true` in one read transaction without comment bodies. `selection` holds one row per unfinished task from [selection](worker/selection.rs): `candidate`, `rank` and `ground` (`commander` when the commander spoke on its conversation after its latest report and the latest change of its requirements or consumer, `recovery` after a report or rejection, `goal`, `other`), `since`, `route` as `take` judges it for this reader (`open`, `mine`, `main`, `assigned`, or `unregistered`; the store keeps no session liveness, so a closed window reads as `assigned`), whether this reader's `work` authority covers the task as `take` finds it (`no_work_grant` otherwise), the goal with its remaining condition count, report and rejection IDs, and `blocked` codes with a short detail; takeable rows come first, then rank, oldest wait and task id. While more than two landings wait, takeable `ac` work without a commander word or a report or rejection comes after every other takeable row and says so in `last`. `rest` names why nothing is takeable and the open observations only main may take. `uncovered` is the goal condition this reader may open, as in the full view. `actor`, `threads` and `journal.tasks` carry only this reader's own task routes and their sorties, and `unread` names, by their latest text, the messages anyone but this reader has sent since the take of a task now in a prose wait and this reader has not acknowledged. A wait [released](worker/selection.rs#rows) by its accepted prerequisites is a row this reader can take with a company `work` grant or its route; while a slot or peer reservation still names it, it is blocked as `start_held` like ready work. The look and full views carry the same rows for a Company member, a view narrowed to a session or a task and the page's board omit them, and all limit `idle_offer` candidates to takeable rows. A cron wake receives the same rows in [its wake read](<worker/Worker Contract.md>). The [client](next_work.rs#select_call) checks the selection array and owned records before acting on either, including after a route return.
Each candidate must be ready or a released wait, with no blockers, a route its phase allows and consistent goal and priority fields.
The owned slice must tie each active task to its latest sortie and list the unread messages of each waiting task.
A malformed wake record makes the whole selection unreadable.
Only the server sees all grants and holds, and a later take still has to check current ownership.
The task and look reads use two bounded attempts of 30 seconds, with a short jittered pause between them, when a read times out or its body cannot be decoded. A successful retry adds `read.attempts` and `read.failures`, and the text look prints the recovered read; an explicit refusal or a response over the size limit is not retried, and two failures name both attempts instead of leaving the worker without an observable failure. `task-sources` carries the same `read` field when its task read recovered.
`GET /api/state?workers=true` is the read of worker supervision: the resume tick and its sweep, `worker pass`, reclaim, the trust question, worker start, and host registration, trust and finish.
A loop that repeats asks for its own rows beside `workers=true`: `rows=resume` for [the resume tick](worker/resume.rs) (work that waits or is reported, the work such a wait names, and the readings about workers), `rows=readings` for the sweep, and `worker=NAME&work=ID` for `pass`, reclaim, free-limit recovery and the trust question (that worker's session, grants, conversations, sorties and readings, and the task or conversation asked about). [Each row](store/workers_view.rs) is the whole read's own row, the parts keep their names, and a part no such loop decides on is empty; a server that does not know these names answers with every row.
Such an answer is [kept until the store changes](server/share.rs), and at most a minute, because the loops ask every two seconds and only `stale` moves by itself, while no loop trusts a reading past half its time.
The resume tick itself rests until something it decides on changes, and at most a minute:

| What it decides on | What ends the rest |
| --- | --- |
| Main, tasks, messages, sessions and readings in the store | the store's data version, looked at every two seconds |
| Held slots, each worker's record, start attempts and retries, peer reservations, the pickup policy, marks of readings still to be cleared | [their content](worker/holdings.rs), looked at every two seconds; a claim, release or worker start in the server itself is told [at once](../slots/mod.rs) |
| Answered tasks whose saved commit is looked for again after 30 seconds | the nearest of those times |
| Panes, the change in a followed worker's slot, a holder that blocks a restart, a task reserved for a peer, a reading about a worker, load that forbids starts | nothing tells of these, so while one of them matters the tick looks again after two seconds |
| Main's credential file | a missing one is an error, and an error is tried again after two seconds |

These are read before each pass, so a change during one is looked at again.
The seat loop writes its own notes into the start ledger every two seconds, so the ledger's rows are compared, not the time of its file.

The `workers=true` answer is built from the store the way `seat=true` and the queue's decision view are, and never from the snapshot, so it reads no comment, wiki body, history or delivery row and its cost follows the tasks, conversations, sessions, grants and conditions, not the record count.
It returns `view: "workers"`, `schema`, `actor`, `own_report_sequence`, `journal.tasks`, `journal.missions`, `sessions`, `grants`, `threads`, `questions`, `conditions` and `seat.automatic_queue`, each equal to the snapshot's own rows for the same viewer; a test compares them field by field and fixes the key set, so a field added or dropped is a decision.
`pass` finds the limit notices of its task by reading the store for ids of the form `worker-limit-*` on that conversation.
A server that predates the read ignores the query and answers with the whole snapshot, which holds every field; the client notes that once per process.
`show ENDPOINT CREDENTIAL_FILE --omit SECTIONS` asks for the whole snapshot without the named top-level sections (`journal`, `actor`, `schema` and `omitted` cannot be named); the answer lists the sections it left out as `omitted`, a refusal for size names the option, and beside any other selection (`task`, `seat`, `workers` or a view header) the option is refused, not ignored. An omitted read has its own entity tag.
It is the way to read on when the whole snapshot passes its bound, and nothing else changes.
The manual `land` command still reads the whole snapshot.
The `workers` view still grows with the tasks' own records and with each thread's coverage read.
A request body is capped at 256 KiB, so one comment with its amendment is at most about 512 KiB.
One read transaction builds the complete thread list once. A session inbox shows its assigned threads and filters `owed_replies` by receiver. Main retains its peer requests even when another session owns the thread. Delivery selection, main instructions, main waiting deliveries and board decisions use the complete list. Open work and waiting tasks follow the visible journal.
That selection is made once for every receiver; a session's rows and main's waiting deliveries are taken from it.
No thread list or prepared unread query survives the read. A later request observes changes in assignment, acknowledgements and amendments.
`workspace ask` reads `GET /api/question-context?thread=ID` before sending and to check the returned question for staleness.
One authenticated read returns the thread basis and the latest question's ID and viewer state, both null before the first question.
An earlier unanswered, unwithdrawn question has a successor, so only the latest can be stale.
The write checks the basis again.
`GET /api/state` carries an `ETag` and answers `304` without the snapshot when `If-None-Match` names it; except for `AC-View: stats` and the [page answers](server/views/content.rs#Ready) below, the tag changes with any stored change, a reading turning stale, an occurrence leaving the seven-day count, a published file's or an area catalogue's size or modification time, the reader, the selected session, the requested view and a controller restart.
Every read that no view keeps, which is a task, a session, a status, `look` and the whole snapshot, is built under [a turn](server/share.rs).
A turn is one build at a time for the same reader, view and selection, and takes one of the [four turns](server/views/keep.rs#next_turn) that the `first` and `board` builds take as well. All members together hold at most one per eight CPUs, up to two, so the commander, main and the page always have two turns that members cannot fill. The commander's `first` has a turn of its own besides, and a build that has waited 30 seconds may take one of three late turns, so at most eight builds run at once.
A build serves every request that arrived before it began, and only those: a later request gets a later build even under an equal tag, because some inputs, such as fetched refs, are outside the tag. A failure goes to the same requests.
Reads of different tasks that wait together share one read transaction, whose thread list and delivery selection are made once.
A request whose client leaves while waiting starts no build, and one already running keeps its turn until it ends. No request is refused for being late in the queue, and no answer is kept once its readers have gone.
The tag check, `AC-View: stats`, `seat=true` and `workers=true` take no turn.
The web board requests `AC-View: board` to omit audit entries and read only mission IDs and revision titles from the journal alongside complete tasks. Without that header the full journal remains available.
Every board read of the page sends `AC-Refresh: 1` with `AC-View: board`, the first one and its three-second polls alike. The controller answers with `screen: true` and a narrow screen projection built without the whole snapshot. The response includes opening and latest ordinary messages, the latest commander message and the latest message of anyone else for each conversation, every answer to a question, publication summaries with the open conversation's proposals, reviews and rendered text, short summary rows for unselected tasks and journal missions, and the same derived rows. It omits the audit trail. A conversation whose work is done keeps its row, its opening, latest and latest commander messages, and its published proposals; its other messages and proposals come with `AC-Thread`. To the commander, a screen answer without a scope also holds every message the commander wrote, as a preview, and says so with `own_messages`, except while the selected conversation still arrives in parts (`screen_pending`); Recent and the recovery of a lost send conclude only from that that a message is absent. A request without `AC-Refresh` keeps the complete board, which only a page opened before this rule and measurements still read. Every conversation row carries `latest_sequence`, the sequence of its newest stored message of any kind, because a controller's notice moves no coverage digest. The page keeps both values for every conversation whose messages it has read completely; a conversation whose digest or sequence has moved since, or that holds a message only as a preview, is held in part. A view that draws a text the page does not hold [asks for that conversation](../../../../web/src/wants.svelte.ts), and each poll then fills one of those, the selected conversation first. No view fills the rest of the board. A published page is asked for only while its row is [on the screen](../../../../web/src/wants.svelte.ts), so folded publications and the reader of another document read no conversation for them. Search asks `GET /api/find?text=…`, one text per line, which [reads every message the reader may see](store/find.rs) and answers the first matching message of each conversation with the words around the match; landing review records are left out. **Linked from** adds `links=all`, or `links=pages` for a repository file: every message as it now reads, the grounds of questions and every published page that contains one of the texts exactly, with the words around each mention, which the page then checks as it checks any link. It asks again when a conversation changes. Until it answers both say that they still search, and when it cannot, that only what is loaded here was searched. A refresh reads a published page's file only for the open conversation, so an empty decision list without the page's text leaves the list already held.

For the open conversation the browser sends `AC-Thread`, the latest known comment sequence in `AC-After`, and the last received amendment sequence in `AC-After-Amendment` (zero initially). These sequences are independent. The server returns a contiguous prefix of new comments in sequence order and a contiguous prefix of corrections in latest-amendment sequence order, each with its full body, under one shared 1 MiB body budget (a first answer without a cursor takes the newest messages first); a non-empty stream that fits no row in the remaining budget still delivers its first whole row, and the conversation's newest row is always delivered full as context outside both cursors, so a new message never waits behind an older backlog and the latest message is not skipped. Bodies of the open conversation are never truncated previews, and neither are the grounds of its settled decisions, the decisions on its published pages or its own task's reports. A goal or main conversation holds every report of the work it links, the newest whole within 64 KiB together with the assessment that judged it; an older one, and its assessment, carries `cut: true` with its first 200 characters, and the page links to that task's own conversation, where it is whole. `comment_cursors` advances only to the last contiguous fully delivered new comment and `amendment_cursors` only to the last contiguous fully delivered correction; rows intentionally hidden by controller-notice policy count as delivered for contiguity, and `screen_pending` is true while any new row or correction remains undelivered. A receipt, an interpretation or an adoption moves neither cursor, so every refresh with `AC-Thread` also carries `message_state` for that whole conversation, by message ID and without bodies: `readers` lists the messages whose latest text each session holds, and `uncovered` and `recent` the messages with those marks. The lists are complete, so a message they do not name has no receipt or is covered. The browser applies them to every row it holds; a closed conversation is corrected when it is opened. A field left out of a row was not sent and `null` means there is none: a publication outside the open conversation omits `html` and `decisions`, and the page keeps what it held or shows that it is loading. Closed previews carry `preview: true`, truncate bodies longer than 512 characters, emit no cursor map and cannot advance either cursor. Screen previews mark shortened historical question bodies/grounds and decision bodies with `body_preview`, `grounds_preview`, `question_body_preview` or `answer_body_preview`; current waiting/yours/stale questions keep full grounds and HTML, and a settled question of the open conversation or a message waiting for a reply stays whole up to 8,192 characters. Selected proposal content or HTML over 64 KiB is omitted with `content_omitted` or `html_omitted`, and the browser keeps previously held full text for a same-digest row instead of replacing it with shortened preview text. Corrections keep the comment's identity and position. The complete board supplies `amendment_cursors` and `comment_cursors` as decimal strings by conversation from visible messages. Only full messages in the requested conversation can advance either cursor on a refresh. The browser merges rows by identity, keeps `preview` until a full selected row or a same-digest full body replaces it, refuses edit and save while a row is a preview or its digest changes, sends `expected_digest` with an amendment, merges both cursors by maximum and applies the response tag only after a successful merge. The tag includes the viewer, refresh mode, selected conversation and both cursors.
`ac workspace look` requests `AC-View: look`. The controller builds the complete view from one transaction and then sends only the task rows, thread statuses, decisions and questions, goals, waiting rows, conditions, idle offers, main identity and possible answers, push status, performance and seat fields that the level-0 text reads. It omits the comment, wiki, delivery-body and audit fields with the same value and tag discipline as the other state views; the human board keeps its existing meaning and the full records remain in `show`.
The statistics in the board change with time as well as with the store: an open wait grows and a closed one leaves the seven-day window. While Links is shown the page also requests `AC-View: stats`, which answers only `{stats}` read from the journal, the conversations, their questions and the seat record. Its tag is the controller start, the reader and the current sixty-second interval (`AC_STATS_REFRESH_SECONDS` overrides it for tests). Within one interval it answers `304` without reading the store; the board carries statistics too, but they do not change its tag, and the page draws whichever statistics were observed later.
The `first` and `board` views without a selected session, task or status are [kept built](server/views.rs#read), one entry per reader and view; the credential is still checked on every request.
Each read checks the entry's tag against the store and builds only when it has changed; terminal logs, which only the full board shows, do not change the tag of `first`, `look` and scoped reads. A body made more than a minute ago is made again even when the store has not changed, because it also shows values that no store change names.
The `ETag` of `first`, `board` and scoped answers comes from their [content](server/views/content.rs#Ready), not from the store: it is a digest of the packed answer, the controller start, the reader, the view with its scope, conversation and cursors, and the number of writes this reader has made. A stored change that this answer does not show, such as a repeated status report or a message in another goal, is answered `304`. The reader's own writes count because a draft written and removed again returns the content to what it was while the page still shows the draft. These answers leave out values that move with the clock or with a repeated report and that no page shows: `observed_at` of a condition that is not stale, `report_sequence`, the `age_seconds` of a goal's check, and the observation times of `journal` and `idle_offer` with `idle_seconds`; `look` and `show` keep them.
`stats` is the only field that is sent and not counted. Its waits grow with every second, so counting it would make every answer new. The board's copy can therefore be old: Links, the only screen that draws it, reads `AC-View: stats` at once and every three seconds, and says so after two failed reads in a row. Any other field that moves is either removed from the answer or counted: an uncounted field that a person sees would stay old on an open page. The build runs outside the request, readers share it, and it goes on when a reader leaves, so a browser that gives up finds the answer at its next read.
Every such answer names its exact body in the response header `AC-Base`, which differs from the `ETag` because `stats` changes the body and not the tag. A page sends the name of the last one it received in `AC-Base`. When that is one of the [last sixteen answers](server/views/change.rs) and went to the same reader, the controller sends `{"change": …}` in place of the whole answer, whenever it is smaller: `v` a new value, `o` the changed keys and `d` the removed ones of an object, `a` a list as runs `[start, length]` of the old rows and changed rows, where `i` names the old row a change is laid over. The page rebuilds the exact answer from it before it merges anything, so an absent key keeps its meaning. The base is the received answer, not what the page draws, and a stale answer is a base like any other. A base unknown for this reader, and a page that sends none, gets the whole answer.
With `AC-Scope: recent` the controller [cuts](server/views/recent.rs) the same kept answer to what **Recent** draws: whole rows of the conversations that hold a message of the reader or a relay, their names, questions, outcomes and speakers, and the terminal statements. It carries no `scope`, and other fields are absent, not empty. The page draws only **Recent** from it and names it in `AC-Base`, so the rest of the board follows as a change and no row is sent twice.
When that takes longer than 100 ms, `first` and `board` answer with the entry as it stands and mark it `AC-Stale: 1`. A reader that sends any `If-None-Match` already shows something, so it waits up to eight seconds, within the ten a page waits without a byte, for a build that covers its read. While a page polls an entry, the first change after three quiet seconds also [starts its build](server/views/keep.rs#follow) before the next poll. `look` is never kept, since its text counts the time.
These answers are never given: one checked before the reader's own latest answered write, whatever request made it (`GET` excepted), or up to ten seconds after a write that never got its answer; to the commander, one checked before the latest notification was sent; to any reader's page load, a `board` whose build began before a page was last [opened](server/headers.rs#page) at an address, or before the reader's kept `first` last changed, so the page never acts once on an older board, though opening an address builds nothing by itself; a held one after a later build failed, until a build succeeds, or while a build has run for 30 seconds, so the trouble is seen; and one unconfirmed for ten minutes.
Only a build that [covers more](server/views.rs#run) than the entry already has is kept. An entry runs one build at a time, and a second only when the first began before its reader's write, tagged read or page load. A build that has run for 30 seconds does not count, up to four at once. An older build never replaces a newer answer.
At most 128 entries and 128 MiB stay without a reader, the least recently read leaving first. A body over 8 MiB is [compressed](server/views/pack.rs) at a fast level, since the whole board otherwise spends seconds there; smaller ones keep the usual level. Level 2 packs that board to 27 MB, where level 1 leaves 34 MB for half a second less. A reader that takes no gzip gets the [plain bytes](server/views/respond.rs#respond), which the compression layer then codes or refuses as for every other read. `AC_VIEW_WAIT_MS` overrides the 100 ms for tests, whose servers otherwise wait for the build.
The controller also [refreshes](server/views/keep.rs#keep_open) the commander's `first` and `board` at start and then every minute, or every ten times the last refresh's duration if that is longer, and starts at once for a notification, so the first answer after a long absence may be that old and the next read replaces it.
A phone opened at the company's root first requests `AC-View: first`: the viewer's decisions, the boards and only the rows they name, cut from the board view of the same read, with `view: "first"` and the count of the viewer's drafts in `written`.
A scoped board read, described below, is kept in the same way, one entry per reader, board, open conversation and cursors, under the same rules for body age, opened addresses, the kept `first` and tagged reads; only the build ahead of the next poll leaves it out. The page reads again at once after an `AC-Stale` answer, then each second until one is current; a first view not confirmed within one second says `Updating…`.
A browser read that sends `AC-Wait: bounded` with `AC-View: first` or `board` and finds no held answer waits at most three seconds for the build; when the build is slower it is answered `503` with `{"building": true}`, `Retry-After: 1` and `Cache-Control: no-store`, and the build keeps running so a later read shares it. The page keeps what it shows, counts that answer as neither a lost connection nor a refusal, shows no access-key form while it waits and reads again after the `Retry-After` delay. Any other `503` stays a failure, and reads without the header, such as `ac workspace look`, wait for the build as before.
A phone reads one board at a time. Opening a goal, a board or a conversation, or arriving at an address that names a board, requests `AC-View: board` with `AC-Refresh: 1` and `AC-Scope` set to that board's key, plus `AC-Thread` for the conversation to draw. The answer is the screen projection narrowed to the conversations that board lists and the selected one, with `scope` naming the board. Conversations that need the viewer or carry an unanswered decision keep their rows, and other boards list only those, so badges, counts and decision cards stay whole, and each kept row brings its frame and its first and last messages. Goals of other boards carry only the work linked to the selected conversation, so an empty `work` there does not mean that the goal has none. A task that is neither the selected conversation's own nor linked to it keeps only its latest revision and assessment, its latest report and the five newest reports of its goal, each kept report marked `cut`, so its report list is not its full history. A relayed message outside the selected conversation comes without `relay`, which only Recent reads, from the unscoped board. Unanswered decisions are kept wherever they are, with the questions they replace. Messages waiting for a reply are kept for that board's conversations, with every goal proposal; `owed_replies_elsewhere` counts the others, which are left out. Within the board, a folded task conversation keeps its first and latest ordinary messages and latest commander message, delivery keeps each receiver's latest attempt and the attempts that carried a shown message, accepted or cancelled work keeps the first 160 characters of each condition with `text_preview`, settled decisions leave out their bases and rendered HTML, and sessions are limited to those the answer names. The selected conversation and its task keep everything. A scoped answer carries no `stats`, no `terminal` and an empty `grants`; `drafts` stays as the screen carries it and `delivery.prior_main` covers the conversations whose rows it read. A cached answer served while its own rebuild for a newer journal revision is still running carries `AC-Stale: 1`; the page takes no drafts from it, so an answer built before a save or removal never takes the draft back or returns it. Every refresh is kept in the view cache per reader, board, conversation and both cursors, which are also in the tag and `Vary`, so a conversation read on a phone gets the same bounded wait. All kept views share a limit of four builds at one time, and every board or first view is built in such a turn whatever else the request selects. A build that must run again gives its turn to the queue first. Readers join a build that is still waiting for its turn. The first view has one turn of its own, and builds that wait 30 seconds share three more, so at most eight run at once; while all of them hang, views with a kept answer still serve it. A waiting build gives its place back when nobody has asked for it for 15 seconds, which lets a reader told to come back keep its place. The page treats scoped data as one board only. Its polls ask for the same board. Returning to the company or going up from a goal, closing a conversation opened from the first view, or going back to the root draws the first view again, without the access-key form while it is read, and drops a board read still on its way, whose late answer is not applied. Until that read is confirmed, the view leaves out the decisions the board read no longer held, and after one second it says `Updating…`. The repository files panel reads its own address and is offered on scoped data too. A navigation that the held board already covers drops any other board still on its way. Search, Recent, Links, settings, a repository page, decision history, the reader and recovery request the unscoped screen and run only once that answer arrives; a saved submission kept while the page holds scoped data is handled on the board, not as first-view recovery. A conversation outside the board reads its own board first. A server that answers a scoped read with the complete board is taken as complete.

Board reads import terminal logs within [shared limits](store/terminal_refresh.rs): each conditional or snapshot pass inspects at most 1 MiB of logs inline and waits at most 250 ms in total for queued imports, which finish in the background. A retry waits ten seconds from the end of the previous attempt and is queued by the first poll after that, so even a small new statement just after a slow import can be missing for several polls.

The first view, also when it is read for one session, and a scoped board take only [the rows that decide them](store/reach.rs) and never build the whole state. Work outside the board comes from `workspace_briefs`, each task and goal without its long texts, which [triggers](store/briefs.rs) write with the row they shorten and every start fills again. The table carries no schema number, so an earlier binary still opens the store; that is safe only because every brief is derived from its row and a start can fill it again. Original data always takes a numbered migration. [A comparison](server/compare_tests.rs) builds the same answers from every row after each kind of change.

These rules keep a narrow answer equal to the whole one:

- A selection may take a row too many, never one too few. The same projection and cuts as for the whole board then decide what is shown.
- Another board's conversation stays for four reasons: a question that is open or outdated, an interpretation raised to the commander, a report to judge, and a goal proposed to main. `Reach::threads` must find the rows of each. A new reason in `scope_value` needs its rows there as well.
- Home and the machines name work and conversations outside the board, so both are read once before the conversations are chosen. The first view of one session reads them among that session's own work.
- A stop is told only while a message waits for the worker, in whichever conversation. [Delivery](delivery/store/only.rs) therefore adds every conversation of a stopped worker, and takes all of them when main is the one stopped or out of reach.
- A brief keeps the whole text of the report its task still stands on, because boards quote it.
- `delivery.prior_main` and the attempts, receivers and sessions that only its rows name are left out for messages the answer does not show. Nothing else may differ but the clock.
- `workspace_commander_comments_read` holds the same columns as `workspace_comment_reading`. With fewer, SQLite would choose the larger index and read every author. `workspace_commander_comments` stays for one release, because the previous binary names it when an installation compares the two.
- A report card reads the reviews in every conversation of its task, so the open task and each linked one bring all of theirs.

A scoped or refreshed answer holds all of one conversation at most, so the page asks one question before it draws a conversation, a decision, a proposal or its reviews: `covers` in [boardScope.ts](../../../../web/src/boardScope.ts), whether the held answers have all of it. When they do not, [Rest.svelte](../../../../web/src/Rest.svelte) stands where the text would be and says that the rest is loading, or that it could not be loaded; the view then never says that messages, an answer or a page are absent. Text left out without a mark is covered by the same question. A proposal row sent without its reviews keeps `reviews_digest`, the digest of them; when it differs from the one the page holds, the page drops its reviews and the conversation counts as not all here. A settled question past 8 KB stays shortened in its own row, so its text is drawn from its message. Only summaries that a complete conversation does not settle carry their own words: `text_preview` on a condition, `body_preview` on a waiting reply, `cut` on a report or assessment of another task, and `content_omitted` and `html_omitted` on a large proposal, which is read when opened.

`labels` names what a scoped answer leaves out: `threads` with ID, title, board and task, and `tasks` with ID, mission and title, where `open` marks a task whose conversation has the same ID. A label is only a name: opening one reads its board. Views that reach past one board (documents, search, Recent, Links, decision history and usage) read the unscoped screen when they open on a scoped one.
The rows are the questions of each decision with what it replaced and what replaced it, the conversations of the decisions, those needing the viewer and those of the machines' last work, task and mission titles, goal titles and states, and the sessions, frame titles, first messages and published page titles that name them.
The first view also carries `home`, a bounded projection of open promises (`id`, `thread`, `actor`, `body`, `deadline`, `overdue`), per-goal summaries and `blocked`/`waiting` rows, stalled facts (missing live main, WIP full, attention/unknown standing checks and their area board) and `installed`; a running task is `stopped` for a terminal question or a missing pane only while a message waits for its worker, because only then does a tick read that pane, and only from a reading this controller run made, and for an idle or limit notice only while that notice is the latest episode; an Overlord that did not answer makes it `unknown`, not stopped; `seat.failing` is present when the last pickup pass ended in an error; no closed promises, evidence, outcomes or comment history are copied. The same `home` rows are in the full view; the look projection removes every promise `body`, and those rows are the only source of `ac workspace look`'s promise, goal, blocked and stalled lines. The page keeps this view apart from the board and draws the request field, decisions, their grounds read in place, open promises, blocked/stalled facts, goal progress and the menu from it. `requests` lists open conversations without a task whose latest commander message has no later message from main, no recorded outcome and no later interpretation. A new request is written and sent from this view; conversations, goals and any other address read the board, and so does recovering a saved submission, written drafts or kept text, with the reason shown. A decision opened in place there stays with the reader when the board replaces the view, whatever started the board read: its conversation opens at the last such question once the board arrives on the boards view, unless the reader used a control outside the decisions meanwhile (a notice such as Reconnect does not count), went back, wrote or sent, or changed identity, and never over an open menu on a phone, a panel, a terminal or settings; using a control in another open decision makes that one the last, reading a decision in place supersedes an action queued earlier, and a control outside a decision drops the answer it queued; a first view read again ends any recovery notice; [Compose.lean](../journal/spec/Compose.lean) decides when the first view is read and that a late one never replaces the board, and that a board answer read across this page's own draft change takes neither its drafts nor its tag and is read again.
On a commander view without a session, each `home.goals[].check` reads the last goal-premortem sample against the work now, and the goal-premortem `schedules[].premortem` sample uses the same commander-without-session gate; other viewers omit both. The sample stores one observation of each open task, built for no viewer by [observed.rs](schedule/observed.rs): phase, revision, generation, route, owner, sortie, judge, report, the row's standing and next step, the report's saved queue evidence and the reviewer who may assess it now. The check rebuilds that observation from the same read and counts a task as covered only while the two are equal. Each sampled item that is not covered carries `changed`, and the page shows its sampled `next` as past advice until the next sample. A key that an older sample lacks is compared with that sample's report-row evidence. A missing reviewer is read as present unless the report now has none. Any other missing key reads changed. A failed scheduled sample records a finished run with a failure result; until a later sample completes, every goal check reads `uncertain` with no previous sample time or items, the goal-premortem schedule view reads `uncertain` with its failure result, and the page says the last check failed or was unfinished.
A snapshot is compressed once as gzip for every reader that accepts it, at the level its size gets on the board; the compression layer still serves a reader that accepts only zstd.
The size budget judges the compressed body actually delivered, gzip or zstd; measuring never changes the negotiated encoding, and an uncompressed response is not judged for size.
For completed commander `first` and whole `board` responses, whether built for the request or served from a held answer, the controller observes its own request-to-response-header time, state construction time, the serialized body length and the actual encoded body length. It does not construct another snapshot for measurement. A reader that leaves before the answer after more than the 300 ms budget is counted the same way as a `building` answer, with the time it waited. A 304, incomplete body, unmeasurable length or `AC-Refresh` read, which carries part of the board, is not a sample, and neither is a `first` read with `If-None-Match`: that page already shows the home and waits for a fresh build by design. A `building` answer counts toward latency only, as a read whose view was not ready in that time. These server times do not include network transit to the reader. Recording is asynchronous and bounded; it cannot fail the response. `GET /api/response-performance` returns only the budget state and staleness, independently of the snapshot ETag, for the collapsed board panel's poll; `GET /api/response-performance/trend` adds the latest 180 daily rows and is read when the panel is opened. Both are commander-only. The board and standing-condition projection show that state for the first-view 300 ms server-headers-ready time and the first- and board-view 1,000,000-byte budgets on the compressed body. A bounded daily history keeps the latest sample per view and encoding, up to 540 rows. Up to 60 recent observations are kept per view and encoding, so frequent reads in another view or encoding cannot evict the observations a budget compares. Two observations at least ten seconds apart and at most 48 hours apart confirm a half-budget warning, an over-budget state or recovery below half-budget; an over-budget state becomes a warning once every compared reading is within the budget. Each size budget uses the latest gzip or zstd reading and the latest earlier one at least ten seconds older. Latency checks that cross-encoding pair and the latest spaced pair within each encoding read within the last 24 hours of the newest first-view reading, so a healthy read in another encoding cannot hide a slow pair or clear it while that encoding is still read, and an encoding no longer read cannot hold an old alarm; an over-budget pair takes precedence, a warning pair prevents a healthy pair from clearing, and every compared pair must be healthy to recover. A pair that disagrees keeps the current state. To display “Within budget”, all three metrics must also have confirmed health within the last 48 hours. Each confirmation is dated by the newer member of its own qualifying pair. A missing, expired or future confirmation leaves health unconfirmed, including after a restart. Latency is assessed for all encodings; the size budget uses compressed responses only. Missing or stale readings do not clear an existing warning or abnormal state, and stale data is marked. A different reader, scoped request, 304, uncompressed response or different view cannot clear a size breach. An unreadable record is unknown, not healthy.
The standing-condition projection adds this check only while it is warning, abnormal or unreadable; a confirmed recovery removes it. The dedicated board display also shows healthy and unconfirmed readings.
The CLI requests gzip on snapshot reads, including session views, and also accepts a plain response.
The uncompressed and compressed responses share a tag and answer a matching conditional request with `304`.
A `304` carries `Vary: AC-View`, and a reader whose only `Accept-Encoding` is `identity;q=0` is answered `406`.
The controller uses SQLite WAL on local storage so a long board read can coexist with a commit and a new hook read.
One connection used only for observation supplies PRAGMA data_version for the lifetime of the controller. Failed observations force full reads and maintenance passes.
Stop the controller before replacing the store. Preserve the WAL with its database for recovery. Live screen capture uses SQLite backup to include committed frames.
It includes existing journal tasks even if no workspace route was recorded.
The snapshot is read for the credential's identity, and the page renders what it says without deciding it again; [Board.lean](<../journal/spec/Board.lean>) holds the rules.
`inbox` narrows the journal it returns to the session's conversations, but every reading below is taken from the whole journal first, so `show` and `inbox` agree for the same identity.

`ac workspace look STORE [OUTDIR]` runs an installed server against a disposable store.
The live controller must still be the only owner of its reply routes and pending markers after that server exits, so the disposable server gets a private HOME and runtime directory.

[`ac workspace copy STORE -- COMMAND`](copy.rs) lends a command a private copy of a store and removes it when the command ends; `look STORE` keeps its copy in the same place.
A copy takes the [named databases](copy.rs#DATABASES) only: the store also holds keys, session credentials, push devices and peer settings, and a list of exclusions would let the next secret through.
Each owner holds a file lock on its copy's folder, which the kernel releases however the owner ends, so the [next claim](copy.rs#Scratch::claim) removes exactly the copies without an owner. It looks only at folders carrying the copies' own name prefix and refuses a store inside the copies' folder, so it leaves other folders there alone. The prefix is reserved: a store someone names that way there by hand is removed like an abandoned copy. The command does not inherit the lock, so one that outlives a killed owner loses the copy instead of keeping it.
Claims take turns on the parent folder's lock, so a new folder is never seen before it is locked.
Removal first restores access to the copy's folders without following links, so a command that made its copy read-only leaves nothing behind.
A command that ignores a stop signal is killed after five seconds. A process that leaves its process group is not stopped, but its copy is still removed.

`work_sources` projects each visible conversation-first `work` interpretation's (in a task read, only that task's own) source thread at its saved coverage basis: it proposes message versions by recorded time, and exposes commander events only if the message count, last identity and complete coverage digest match.
A missing or malformed basis, changed bytes, a same-time ambiguity that does not match the digest, or an amended commander message whose original has non-text content gives `unknown` with no historical messages; the original attachment remains on its conversation.
This is the conversation recorded by `work`, not a claim that all relevant input was captured or that delegated `open` cites its request; current and later conversation messages remain separate.
Never link a terminal message to work by session, turn, hook prompt ID or time alone: several messages can share a turn, a stale process can use the same session, and with Claude Code's hook a message queued during a turn carries the first message's prompt ID.
When the exact message cannot be shown, leave the work unlinked. A missing event, an ambiguous or incomplete transcript and an unknown origin read as unknown, never as the commander's.
Before earlier terminal input is attached to work automatically, limit who may read it and record who may view each part, because it can hold private or unrelated words.
When a worker may not read all of it, keep it with its owner and show the access as incomplete.
Never drop words and call the delivery complete.
`reach ENDPOINT CREDENTIAL_FILE [HOST]` gives the commander and the current main [every machine in one reading](<worker/Worker Contract.md#every-machine-in-one-reading>).
`task-sources ENDPOINT CREDENTIAL_FILE TASK` derives the worker's `origin` from the task-selected snapshot on every outcome, naming records by ID and count without copying bodies.
Its `kind` is `work` when a `work` interpretation names the task, `commander_open` when the commander wrote the task's first revision and `delegated_open` otherwise; `words` follows [SourceOrigin.lean](<../journal/spec/SourceOrigin.lean>) `originWords`: `verified` with at least one recovered commander message, `none_in_scope` for a verified scope without one, and `unknown` for an unlinked, unverified or missing source, so a delegated `open` or an absent projection never reads as zero.
`scope` gives the covered message count, the commander's count and the rest, which are citations, peer requests or notices; `mission_source` is the authority the mission cites, `requirements_by` the actor of the revision that last changed the requirements, and `missing` one sentence per unknown.
`later` lists, under `task_threads`, commander messages on every conversation about the task after its opening and an opening amended after creation, commander messages after the covered last message of the source conversation with unknown relevance, those covered messages amended strictly after the work's `recorded_at` (equal times stay in the scope as `work_sources` takes them), a referenced conversation's current commander messages, and `terminal`: the count of the opener's captured inputs since the task opened, of unknown authorship, with `read`, the two arguments of `ac conversations inputs` (the provider session and the cursor) that page them, while the caller keeps that verb fixed. `read` is offered only when each passes whole as one process argument: a provider ID that is empty, holds a NUL byte or exceeds 4096 bytes, or a negative cursor, gives `read_unavailable` instead, and the counts and every other field stand. When the covered last message is not visible, what followed is `unknown`.
The opener is the actor of the `work` interpretation when one names the task, never that conversation's current route, which is whoever holds the task now; for an `open` it is the first registered commenter on the task's conversation, else that conversation's route. Every outcome has one shape: an opener without a provider session, an unrecorded opening time or an unreadable input store leaves only `nearest_captured_input` and `later.terminal` `unknown` with a `cause`, and `work_source` is the entry the `origin` verdict was judged on, null for an `open`.
Each conversation carries its `status`: a `state`, a `label`, whether it `needs_me` and whether it `also_needs_me`, which is needing the reader without holding a question for them.
`decisions` lists the questions that wait for the reader, each with its `question`, its `thread` and the `goal` it belongs to: the mission its conversation is about, or the mission of the task it is about, and otherwise null, and its `repository`: the one the task runs in for a question about a task, otherwise that of its goal, so a decision stands with the product its work runs in as the task does.
A question is listed exactly while it is unanswered, not superseded, current (subject unchanged, see above), asked of the reader and not in the conversation of cancelled work, in the order the questions were asked, so the one that has waited longest is first.
A conversation holds a decision when one of the listed questions is in it, and its `needs_me` and `status` read that.
A conversation with a stale question reads `question_stale` with `needs_me` true and is listed beside the decisions as `also_needs_me` to main only.
Lean proves that what needs the reader is such a conversation or one that `also_needs_me`, never both.
`state` is one of `your_decision`, `question_stale`, `your_assessment`, `new_input`, `knowledge_stale`, `needs_owner`, `your_attention`, `commander_attention`, `main_to_resolve`, `awaiting`, `conversation` or `work`, decided in that order of precedence except that finished work reads as `work` before `needs_owner`. A reported task's stale question reads `question_stale` before `your_assessment`, so the commander is told to fix the question before judging the report.
Every `label` and `status` word here is display wording and may change; `state`, `mark` and `note` are the stable keys.
Each conversation also carries its `interpretation`: the latest `frame` and whether it is still `current`.
Each conversation carries `derived` when `work` made tasks from it, so its participants find who took that work and what came back without a message in the conversation.
The tasks are those Lean `named` gives over the `work` interpretations alone; `concerned` is not used, since it widens to every task of a named goal and would show a sibling task this conversation never produced, and a task that only references the conversation is not listed either.
Each entry gives the task's `title` and current `revision`, its `interpretation` with who made it, when, and `read_up_to`, the conversation's extent then, which is not the message the work came from: no record links a peer's message to the work made after it.
`phase`, `label`, `standing`, `since`, `why` and `accepted` are copied from the task's row under its goal in the same snapshot.
`take` is the task's last sortie, by its owner, with the revision it was taken against, and `result` the last report or wait with its outcome, commit, gate status, resume condition and the consumer's last verdict on it; `current` says whether each is still the task's own, since rework, a revision, a reassignment, cancellation or a changed goal ends both without erasing them, while acceptance keeps both; `result` names the `sortie` it came from.
The phone's first view leaves `derived` out of its conversation rows.
A narrowed session view takes the tasks, takes and results from the whole journal, so an entry can name a task its own journal leaves out, while the copied standing is the one that view computes for the task's goal row, which the view may not list, so a hold decided in a conversation outside the view is not reflected there.
An interpretation stops being current when the conversation's basis changes or a journal entry about what it concerns is recorded at or after it; a time that cannot be read never establishes currency.
It concerns its conversation's target, its links and the goals and work that conversation was interpreted into, with each such task's mission and each such mission's tasks.
`goals` lists each mission with how much of its work is `met`, accepted by its consumer, and how much `dropped`, cancelled; each piece of work lists its `conditions`, the numbered lines of its task's requirements, or its title when it has none, each with a `square` that is its task's state: met when accepted, dropped when cancelled, undecided while a question leaves it open, and otherwise unmet. A goal is closed only while a recorded outcome (`achieved` or `stopped`, or `legacy` for a goal already closed before outcomes were recorded) applies to the current set of task ids, revisions and phases (Lean `goalClosed` and `workFinished`); otherwise it remains open, and a task revision or new task makes an earlier recorded outcome stale. `outcome` names the applied closed outcome and is absent on remaining goals; `awaiting_outcome` is true on an open goal with at least one work item when every item is accepted or cancelled, so the consumer sees that a recorded goal outcome is still needed. `conclude_goal` records an outcome with `mission`, current `mission_revision`, the goal's current `work_key` (a digest of its task ids, revisions and phases), `outcome` (`achieved` or `stopped`), nonblank `reason` and evidence; it needs `manage` on `mission:ID`, every current work item accepted or cancelled, and an exact `work_key` match so a judgement cannot bind work added or changed after it was read, and it supersedes the prior active outcome. `legacy` is refused as a recorded request and exists only for migration rows. The schema 29 migration records `legacy` for each goal that had nonempty all-finished work at upgrade without rewriting mission or task documents; the premortem includes a newly recorded intentional outcome once using the durable outcome sequence cursor, not wall time. For an open goal whose work is all finished, the premortem tells main once per `work_key`, with the `conclude_goal` request to fill in; the notice stops waiting for delivery once the goal closes or its work changes.
`next` is the same-transaction route for one unmet condition: open goals are read in mission order and their unfinished work by task id; the first unmet/undecided condition line is the task-level label, and the generated pulse decides `take`, `assess`, `resume` or `work`, with `assess` naming the reviewer the goal's pulse uses for that task. A `take` always names the first takeable row of the shared `selection`, so the board and the cron wake pick the same task, a released wait included; a wait on an open prerequisite is blocked as `waits` because that task has its own row; with no takeable row ready work blocks as `not_takeable` with its codes. A hold, queue, unanswered approval question, missing reviewer, or a worker-limit wait blocks that candidate and the next candidate is checked; if all are blocked the first blocked `stop` reason is returned. Otherwise the viewer's `uncovered` condition gives `create`; an open goal with no work gives `open_without_work`; a fresh state-build regression (`level` attention, not stale) gives `degradation`; an open goal whose work is all finished gives `awaiting_outcome`; closed goals give `achieved` or `stopped` when every recorded outcome is that one, otherwise `closed`, with accepted/dropped counts; otherwise `next` is absent. Each row carries `action`, `mission`, `task`, `title`, `condition`, `phase`, `actor`, `why` and `reason` as applicable.
`uncovered` is the first condition, in mission order, of a goal whose work is exhausted that no task covers and that the viewer may open (`create` on the goal and on the target of the goal's interpretation thread). A goal qualifies once it has work, all of it is accepted or cancelled and nobody recorded it `achieved` or `stopped`, with no undecided work, no unsettled question on the goal (withdrawn and superseded ones are settled) and no later amendment of the message its latest revision cites; a goal without work or with open work stays main's to plan.
[Coverage](worker/next_create.rs#coverage) compares each whole numbered goal condition with whole numbered conditions in the latest task requirements, folding whitespace and ignoring numbering.
Titles, substrings and revision adoption alone give no evidence of coverage.
A paraphrase may describe a completed result, so the wake asks the member to check earlier results first and complete only the missing work.
Coverage reads every task before a session view narrows them, and the row is dropped when the view drops its goal. It carries the goal's interpretation `thread` and its current `basis`, the goal `title`, the `consumer` (the live main, else the commander), the goal's `repository` and a request `key` fixed by goal, revision, task count and condition, which is everything a `work` request needs; a goal without an interpretation thread is skipped.
Each successful opening adds a task to the journal, so a later revision that removes that condition from the task leaves a fresh key for the reopened gap.
For wake keys (`next-` and 48 hexadecimal digits), [open_once](worker/next_create.rs#open_once) rechecks coverage, exhaustion and the recorded outcome at commit because a competing planner can open work without changing the source thread basis or goal revision.
`boards` lists the whiteboards in the order they are drawn, open goals, the areas of every repository, the board for everything else, then closed goals, each with its `repository` (none for the board for everything else), the conversations on it, the goals whose area it is and the standing checks that belong to it, and counts under `no_area` the goals and conversations that have no area.
A goal's key is `mission:ID` and an area's `area:REPOSITORY:ID`, so two repositories may name the same area and no key is a repository's slug.
A conversation stays on its goal's whiteboard or on the board for everything else. The standing checks belong to the home repository's area of the company's work.
The commander or bound main with `manage` uses [place_goal](repositories/placement.rs) with `mission`, an `area` ID listed exactly once in that goal's repository, a nonblank `reason` and `previous` set to the current placement's request key or null for the first placement.
To change just the board name, repeat the listed area and include the current journal `mission_revision` and a nonblank `display_title`.
Supply the current revision alone to restore the mission title. Omit both fields to keep the name when moving between areas.
The last explicit edit supplies `goals[].title` only for that revision. A mission revision restores the new mission title.
The journal retains the original words, mission titles and work history. Placement changes leave task expectations and acceptance intact.
The latest successful request supplies `goals[].area` with `id`, `key`, `actor` and `reason`. If its catalogue entry becomes unavailable or ambiguous, the record remains and the goal and its conversations count under `no_area` until the entry returns or the placement changes.
`repositories` lists each registered repository with its `slug`, `remote`, the registering `actor` and `reason`, whether this host maps it to a `checkout` that exists and the `areas` that checkout's `docs/Areas.yaml` names; the `repository` operation, which needs `manage` and so is the commander's or main's, registers one, and `ac` is registered by the schema upgrade that adds the table.
A goal and a task each carry the `repository` they belong to, a goal's or task's own, else its goal's, else `ac`, so a record made before repositories existed reads as `ac` and no row was migrated; `decisions` name the repository of their goal, none for a question about main, a session or a document.
`links` lists the main addresses that exist: the whiteboards, the sample page, each repository's documents with its `repository`, and the wiki publications, each with one line of what it is.
Which folder holds a repository's checkout is the host's own fact: `~/.config/agent-company/repositories.json`, or the file `AC_REPOSITORIES` names, maps slugs to absolute paths, a slug it does not map or maps to no folder lists no documents and no areas, and nothing reads the server's own location or the directory it runs in.
The first segment of a page address is a registered repository, a board key of the earlier shape (it holds a colon, or is `other`), or neither; the rules are in [Repository.lean](<../journal/spec/Repository.lean>).
The repository file browser is available only to the authenticated commander and only for a registered repository with a mapped checkout.
On Linux, it opens each component of the configured absolute checkout without following links, then walks visible relative components with `openat` and `O_NOFOLLOW`; it never follows symbolic links or reads hidden components, and on other systems it refuses access.
Directory listings return at most 2,000 visible regular files or directories, and text previews require UTF-8 and are limited to 1 MiB; search filters names in the current directory.
The browser exposes no write operations.
A document is listed from the first 4096 bytes of a regular file, and a symbolic link, to a file or to a folder, is never followed.
An `answer` may carry preserved `images`, kept with its message as a comment's are.
Each goal's `work` lists its tasks with the `judge`, the holder of its [judging seat](#the-judging-seat) now (`accepted.by` names who judged), the `phase` with its `label`, the `standing` words the goal list shows and whether it is `undecided`: a question that is neither answered nor superseded was asked in a conversation about that task or names it in `affects`, whatever the task's phase.
A task holds the completion conditions that share one judge and one piece of work, so the lines inside its requirements have no state of their own; `work` adds a task when a judge or a state differs, and adding one to a closed goal opens it again.
A condition only the commander can judge is a `question` to the commander on that task, and main accepts citing the answer.
A goal is `untouched` while all its work is ready and none is undecided, and the page then shows only its line; accepted work is counted and not listed unless it is undecided.
`standing` is `Your decision` when such a question is the viewer's to answer; otherwise it is the phase's words, `Awaiting judgement` for reported work, after `Undecided` when any such question is open.
For an eligible ac report in the managed queue with no open question, `queueStep` supplies the next check in `standing` and marks `queued` until installation or a repair request retires that report.
The goal pulse carries the same check as `step` with `next` set to `queue`. The session remains the judge. While queued, being the judge alone does not make the conversation need the viewer. The base comparison uses the installed revision and conveys no merge authority.
The page folds closed goals into one count except those with undecided work, which stay listed.
Nothing stops a holder of management authority from revising or cancelling work whose judge is the commander, so such work shows as dropped instead of vanishing.
The [board](board/waiting.rs) projects `waiting` once for the page and the text view.
[Board work](../journal/spec/Board/Work.lean) selects a reported task's judge or the assigned session of a conditional wait for an open goal outside Decisions.
The projection joins visible conversations to their tasks by ID and keeps missing assignments explicit. The first read carries the bounded `home` projection and each goal’s latest accepted result and up to four of its oldest turns; the home card shows the summary by default and folds those turns behind Work details. Where that goal is visible, Waiting omits rows already shown there (`pulsed`).
The brief's `waiting_tasks` retains its journal phase meaning.
`ac workspace waits ENDPOINT CREDENTIAL_FILE` reads one authenticated `show` snapshot and returns those tasks in brief order with their latest title and full wait report.
The report's `summary` gives the reason and `resume_when` gives the observable condition, including for an uncertain outcome.
A mismatch between the brief and journal fails the read. No notice, acknowledgement or assignment changes.

Each question carries its `state` for the viewer: `answered`, `superseded`, `stale`, `waiting` or `yours`.
Each message carries its `mark`: `uncovered` when the adopted knowledge has not read it, else `recent` when the latest interpretation has not, else `covered`.
Each delivery attempt carries its `label` and a `note` of `paused`, `unread`, `read`, `acknowledged` or `none`; [Delivery.lean](<../journal/spec/Delivery.lean>) holds the attempt's reading.
Each proposal carries its `status` and `critique_status`, and each adopted conclusion its `status`; [Publication.lean](<../journal/spec/Publication.lean>) holds them.
`conditions` are listed with what needs attention first, then unknown, then fine; within a level they follow the byte order of the subject, and equal subjects keep source order.
`admin-show` has no viewer, so nothing in it is the reader's.
`inbox ENDPOINT CREDENTIAL_FILE SESSION [WAIT_SECONDS]` filters assignments and waits up to 60 seconds for ready work or unacknowledged input from another actor.
The source-origin decisions are translated from [SourceOrigin.lean](<../journal/spec/SourceOrigin.lean>) and compared with it by the workspace's single rule comparison: no verified observations means unknown, an internal observation excludes human-source eligibility, and contradictory human and internal observations remain visible as conflict.
The same model attributes archived user events for the [conversation statements read](<../conversations/Conversation Contract.md#statements>), which reads the delivery table through one function and may write only through the existing conversation import path to catch up the prompt-hook-recorded sources before reading; it reports unknown coverage when that catch-up or attribution cannot be verified.
Its inputs must be independently validated and bound to the exact source identity and content; neither native `user` role nor the absence of a match establishes a human observation.
Reading it does not claim work, wake a model or establish that a provider is online.
[Delivery](<delivery/Delivery Contract.md>) types unread input into the pane that runs the assigned session, through overlord, and records it before it is sent.
The browser retains immutable unconfirmed submissions for retry and shows disconnection separately from its last observation.

### Known limits of the page

- An outdated interpretation still counts in `needs_me` after the commander answers by commenting, because that count reads whom the latest frame asked whether or not it is current.
- Currency compares wall-clock times, so a clock stepped back can make a later entry look earlier. An order that does not depend on the clock needs frames and journal entries to share a sequence.

## Vault settings

The [vault CLI](vault/mod.rs) keeps encrypted settings for each repository destination.
At `ac vault set`, wait for the prompt before typing the next value.
If the receipt of an `ac vault set` is lost, run `ac vault list` for that scope before trying again.
An error from `import`, `rotate` or `set` does not prove that nothing changed; run `ac vault list` first.
`import` and `rotate` also fail when only their receipt could not be written, and all three when a storage step after the replacement fails.

## Migration

Schema 4 preserves schema-3 original message/source bytes, digests, journal documents, receipts and proposal/publication documents.
Schema 5 adds delivery records and connector observations without changing existing rows.
Schema 6 rebuilds the thread foreign-key graph without the old target uniqueness restriction, preserves all old columns and rows, and adds explicit main routing, commissions, frames, interpretation links, questions and images.
Old conversations receive no inferred standing authority or role route.
Existing task IDs become conversation identities; journal-only tasks become visibly unassigned.
No grant, review, human acceptance or message cutoff is inferred from older records.
Legacy proposal and publication coverage remains explicitly unknown.
Migration resolves legacy pending attempts to terminal `superseded` with an unknown-coverage explanation, preserving their original document, receipt and file bytes so a new evidenced proposal can proceed.
Historical heads remain visible but cannot be represented as current evidenced knowledge.

Stop writers, retain a consistent backup of the complete store and matching release, and qualify migration and restoration on an isolated copy before updating a live controller.
Schema 12 reduces a delivery attempt to when it was sent and seen, as the [delivery contract](<delivery/Delivery Contract.md>) states.
Schema 13 adds the `workspace_amendments` table and, to each acknowledgement, the amendment it holds; every existing acknowledgement holds the original text.
Schema 14 adds the empty `workspace_drafts` table and changes no stored row.
Schema 18 adds the `workspace_settings` table with the default open-goal limit of 5.
Schema 21 added the `workspace_terminal_openings` table; nothing reads or writes it any more.
Schema 22 adds promise outcome columns to `workspace_promises`: `outcome_kind`, `outcome_reference`, and `outcome_phase` bind a promise to one existing record (`task`, `comment`, or `commit`), and `notified_at` records the single overdue notification; a rebind keeps the original notification. When a bound outcome is observed exactly matching, the next write closes that promise with the matching record id as evidence and a resolution comment; the write that binds or rebinds a promise does not close it. Schema 22 also adds the `workspace_retros` table and the default retro schedule of 09:00(KST) every 24 hours, and changes no stored row.
Schema 28 added the `workspace_issue_watches` table; nothing reads or writes it any more.
Schema 29 adds the `mission_outcomes` table, records `legacy` for each goal the earlier rule had closed, and keeps the last retro's journal position as `retro_effect_sequence`.
Older binaries reject the upgraded schema; rollback requires restoring a consistent previous store and reconciling any later work.
Do not run old standalone tools on the upgraded store; schema version alone does not fence all old readers or key creation.
The [schema-3 fixture](fixtures/schema3.json) was produced by revision `53487f4`; it contains an adopted publication, an interrupted publication with a file, and journal work without a route.
The [migration test](command_test/migration.rs) qualifies both migration and restoration from its consistent SQLite backup, including a subsequent evidenced adoption.

## Verification boundary

Lean proves required identity, capability, scope, review and adoption conditions, including positive delegated assessment/publication witnesses.
It does not establish that runtime facts describe the correct credential, grant, source, message prefix or subject.
Differential tests compare generated authority across each fact and pair, exhaustively compare grant/review Boolean predicates and publication decisions, and check review-count boundaries.
The journal model governs task transitions; the publication model and its limits belong to the wiki contract.

[HTTP/CLI process tests](command_test.rs) cover identity spoofing, scoped and revoked grants, competing pickup, stale bases, rollback, receipt replay, interrupted publication, writer acquisition in both orders, and stopped-server behavior.
[Delegation observations](command_test/delegation.rs) positively reach technical assessment and adoption after initial grants and adopt a document without a task.
[Draft observations](command_test/drafts.rs) keep, change, remove and send a draft, refuse another identity, a stale revision, a spent id and the two-hundred-and-first draft, and compare the message record before and after; [intent observations](command_test/intent.rs) cite an amendment, read the mark on earlier intent and refuse an amended answer.
They reject duplicate review contexts, insufficient perspectives, unexplained exceptions, unresolved findings and reuse across changed coverage or context.
[Browser observations](../../../../web/tests/workspace.spec.ts) exercise original text, drafts, independent evidence, authenticated adoption, mobile layout and visible invalidation after new input.
Synthetic fixtures do not establish a production human decision or autonomous terminal wake.
The [operating coverage map](<../../../../docs/Operating Coverage.md>) lists the limits of live delivery, main handoff and remote work, and what is still missing.

## Host output

In controller and worker code, raw subprocess output stays on the host that produced it. No comment, board row, decision or notice carries a child's stdout or stderr or a failure text built from them. The one declared exception is a watch check, whose single summary line is its published reading; a check that cannot start or finish is reported in fixed words without its command.
A failure that needs diagnosis becomes a [`HostFailure`](../host_output.rs). It carries a step named in code, a kind from the installer's closed vocabulary (missing, denied, space, memory, network, other), the exit code and the name of a host log.
The log lives in `agent-company/host-output` under an absolute `XDG_STATE_HOME` or `~/.local/state`. The directory is created 0700 and opened without following a symlink, and the log is written only when that open directory is owned by the user and has no group or other access. Otherwise nothing is kept and the text says so.
Each log is written through a 0600 temporary file in that open directory and renamed to a name derived from its content, so a repeated failure shares the same text and keeps one log. Through the same open directory, only generated log names are listed and the newest two hundred kept, and a failure that printed nothing writes none.
The landing runners discard stderr or keep its tail through a `HostFailure`, as failed screen builds and captures do, and [runner tests](runner_output_tests.rs) require every runner that `landing/bounded.rs` defines to fail with no child output in its error. The cases are a child that prints a token and exits nonzero, times out, floods past 64 KiB or cannot start. A slot's git failure is a `HostFailure`, its git runs under the C locale, and the reading for a worker that ended with uncommitted changes gives their count, not a file name.
The [site audit](../host_output/audit_tests.rs) lexes every source file of both crates and finds each function that reads subprocess output: `.output()`, `.wait_with_output()`, a `stdout` or `stderr` field, or anything raw that `landing/bounded.rs` shares. It fails when such a function is new or its code differs from its [reviewed entry](../host_output/sites.txt), which holds a digest of the function and says where the output goes. The failure prints the entry to record after the review; comments and formatting do not change it.
The audit covers the reading function, not the data's later path. It does not see a caller that publishes a value a reviewed function returned, or a read of a host diagnostic file.

## Provider identity

Registered sessions carry a provider kind as an opaque identifier, not an adapter, execution path or authority.
The [provider definition](../journal/spec/Provider.lean) generates its syntax predicate, with a proof that agreement on four states and every byte suffices for the UTF-8 fold and length bound.
A generated test compares the compiled step with direct Lean results and probes the unproved Rust wrapper. Registration exercises the CLI boundary.
The commander may register an unknown syntactically valid kind; registration does not enable delivery or prove a provider is running.
Delivery types to whichever pane overlord reports as running the registered provider session; the kind is shown and decides nothing there.
Schema 7 preserves existing session and request rows while preventing older controllers and snapshot readers from opening the upgraded journal; older standalone key tooling is not protected by that schema gate.
Rollback to an older release and backup requires preservation and reconciliation of later work.

## Standing conditions

The local installer owns a persistent **Workspace upgrade** condition while `runtime/upgrade-pending` exists or cannot be read.
The snapshot and its polling tag read that file directly, including after a restart.
This condition has no reporting interval, expiry or duty occurrence.
The [upgrade procedure](../../../../docs/Landing.md#installation-and-recovery) owns its recovery.

`observe` replaces the authenticated identity's set of standing readings.
A reading is not [evidence](<../../../../docs/Company Vocabulary.yaml>): evidence is a retained observation of one revision that supports a claim, while a reading is the present state of a subject and is replaced by the next report.
It requires a registered identity, so the commander credential cannot report, and an identity can change only the readings stored under its own name.
A report carries `valid_seconds` from 1 to 86400, optionally `unknown_seconds` from 1 to 86400, and at most fifty readings, each with a distinct one-line `subject` of at most 120 characters, a `level` of `ok`, `attention` or `unknown`, and a one-line `summary` of at most 300 characters that may be empty.
The controller keeps one row per source and subject: `since` moves only when the level changes, `observed_at` and the summary move with every report, and a subject absent from a report is removed.
The snapshot lists every row under `conditions` with the reporting identity as `session`. The viewer's `own_report_sequence` counts the latest committed observe even after all its rows are retracted and is null before the first report. An optional `edit_reading` object takes `reporter`, that value as `report_sequence` (required even when null) and `present`, whether the viewer reported the single supplied subject. The controller checks the identity, sequence and membership in one transaction. It rebuilds the report with the other surviving subjects at their reported levels and applies the same limit, timing and settlement rules to the entire set. A missing or null object keeps full replacement.
`since` is when the row's present level began, so a level that passes through `unknown`, as after one check timeout, starts again, and a row that went stale and resumed at the same level keeps its earlier time.
No view shows how long a condition was red last week; ended occurrences are only counted.
Every report is stored as a request, and nothing prunes them.
A row whose last report is older than its validity, or whose time cannot be read or lies more than two seconds ahead, is listed with level `unknown`, `stale` true and its last reported level under `reported`; Lean proves that such a reading is not fresh and stays so until a new report.
A report writes no comment, changes no conversation's coverage or route, grants no authority and creates no delivery; it names no owner and carries no command.
Schema 10 adds the table; an earlier build refuses the store, so a rollback needs the backup taken before the upgrade.

`ac workspace watch ENDPOINT CREDENTIAL_FILE CHECKS.json [--once]` is the reporter.
It runs each check's command and reports exit status 0 as `ok`, 1 as `attention`, and any other status, a command that cannot start and one that runs longer than ten seconds as `unknown`; the first non-empty output line, cut to the summary limit, is the summary.
A check runs in its own process group, which is ended at the ten-second limit together with anything it left holding its output, and output beyond a mebibyte is discarded.
It reports when a level or summary changes, when a check has stayed unknown past `unknown_seconds` and the controller has listed no occurrence for it, again early enough for a full round to finish inside the validity, and requires an interval of 1 to 3600 seconds and the validity to be at least twice the interval plus ten seconds for each check.
It checks the subjects against the report rule before its first round, retries a report lost to an unreachable or uncertain controller, and ends when the controller refuses one.
The checks are trusted host configuration run with the reporter's own privileges and must only read.
What is specific to a product or a host, such as which repository's main branch or which deployment, lives in the checks file and not in this repository.
Its [process tests](command_test.rs) cover replacement of a set, an unchanged `since`, silence turning readings unknown, refusal of the commander and of malformed reports, the mapping of exit statuses, a summary cut at the limit and a helper left holding a check's output; a unit test covers a late, a future and an unreadable report time.

`retract` removes the reporting identity's named subjects and nothing else: at most fifty distinct one-line subjects like a report, each removed in the same transaction, while every other reading keeps its `since`, `observed_at` and time settings. It needs a registered identity like `observe`, and a subject that is not reported removes nothing, so a retry is harmless. A retracted reading ends its occurrence in the same settling pass, and removing every row of a silent reporter ends its outage the same way, without the reporter having to come back. Unlike `observe` it never refreshes the rows it keeps, so a reporter that went quiet stays shown as quiet. Worker cleanup supplies the optional `report_sequence` of the observed report. The controller checks it against the latest committed observe in the removal transaction, even when all values are identical. A mismatch refuses the whole request before settling. Omitting the field or passing null retains the original unconditional operation. Schema stays 26. Older servers refuse the added field. Drain old worker passes before relying on the guard, since older clients can still send unconditional requests.

`end_reporter` ends a reporter that stopped, on the word of a registered session holding `manage` for the whole workspace, because a stopped reporter can no longer retract its own readings and nobody may report in its name.
It names the `reporter`, the `report_sequence` and `observed_at` copied together from one of its conditions in `show`, and a one-line `reason` that says who decided and where.
The sequence is the latest committed `observe` request number for that reporter, including reports saved before upgrade.
Even identical reports in one millisecond have distinct numbers. Replaying a request or retracting some subjects leaves the remaining subjects on the same report.
In one transaction the controller requires a matching sequence, at least one reading and the given time on every reading. Missing evidence or a mismatch leaves everything unchanged.
It then removes only that reporter's readings and settles the reporter as absent. This ends its open occurrences and outage before any further post about them. Other sources keep even identically named subjects.
Nothing is inferred from age, name or summary: a reporter that is silent and not named keeps its readings, its outage and its post.
The ending does not settle before it removes, so a silence that passed its stated time after the controller last looked begins no outage and leaves no record beyond the request; an outage already recorded ends whether or not main was told of it, and nothing more is posted.
The receipt lists the removed subjects and the occurrences the ending closed; the reporter's own reports and the ending stay in the request record, which nothing prunes, and the ended outage stays counted and is kept under the rule for ended occurrences, since the ending prunes nothing.
A later report from that reporter is a new report and stands as any other.
A refused ending is not stored, so the same key retried after a new report is refused again, while a stored ending replays its receipt and removes nothing more.
The request names no conversation, so only a company-scoped `manage` grant or commission passes. Schema stays 26; an older server refuses the operation, so an ending waits until the store's server is upgraded.
Until a worker's rows are retracted they follow the ordinary rule above and stay listed as `unknown` once their validity passes; rows from before this rule are cleared by their reporter's manual empty observe. A worker row is only eligible for the sweep once it ends with its emitting claim's stamp; a stamp-less row is never swept in either direction of the upgrade.

### Occurrences

An occurrence is one stretch in which a standing condition needs someone; the [design](<../../../../docs/design/Duty Run.md>) records the choice, and this is its first step, without a provider run.
[Duty.lean](duty/spec/Duty.lean) defines it: an occurrence begins when a condition without one is seen at attention, or has stayed unknown longer than the `unknown_seconds` its reporter stated, 900 when it stated none.
It ends when the condition has been reported fine for the reporter's `settle_seconds`, 300 when it stated none and 0 to 86400, or is no longer reported.
A row whose reporter went quiet neither begins nor ends a condition's occurrence, and the time it was silent does not count toward the stated unknown time: unknown is measured from the later of the row's `since` and the reporter's return.
Lean proves that a passage through unknown and a flap to fine shorter than the settle time end nothing, that settled fine and absence do end an occurrence, that without a settled report of fine any order of levels begins at most one, that posts never exceed occurrences however sights and the reporter's acts interleave, that a second act with the same owner or a repeated sight changes nothing, and that a session that is main, gone, unknown or unnamed owns nothing.
An occurrence that begins at attention begins at the row's `since`, so a condition that was already at attention when the record was introduced keeps its real start.

A reporter's outage is an occurrence of the reporter itself: it begins when every report it made has been past its validity for longer than its `unknown_seconds`, and ends when the reporter has been back for its `settle_seconds` or has no rows left.
One outage covers all of that reporter's conditions, and Lean proves that silence shorter than the stated time begins none, that an open outage begins no second, and that a reporter back for less than the settle time keeps its outage, so going down again is the same outage and no second post.

The controller applies these rules to a source's rows inside each `observe`, before and after it stores the report, and once a second to every row from its own clock.
It skips that pass and the delivery pass while the observed data version is unchanged: the first until two seconds before an age can next cross a stated limit, the second while no input waits and no delivery is unseen.
Ages are whole seconds from the stored times: fine from `since`, reported unknown from the later of `since` and the return, silence from the end of the validity of the last report, and a return from the first report after silence; a time that cannot be read is age zero.
Schema 11 adds `unknown_seconds`, `settle_seconds` and the time of the last return to the readings and the `workspace_occurrences` table, in which one index allows one open occurrence per source, kind and subject and another one outage per source and last report.
Beginning an occurrence removes ended ones that the Lean rule does not keep: those that began more than 35 days ago or lie beyond the 2,000 newest, and Lean proves that nothing older or further back is kept.

A summary loses Unicode format characters and line and paragraph separators where the reporter reads it and again where the controller stores it, and a subject that contains one is refused; Lean holds the list of ranges.

For a condition's occurrence the controller tells nobody.
The `observe` receipt lists the reporter's open occurrences under `occurrences.open` with each one's request key and whether it was told. When an occurrence is untold or was told with the missing-listener diagnosis, it also gives registered sessions, the main session, main's conversation and each session's earliest conversation of its own.
`ac workspace watch` decides from that and from its local checks file, where a check may name an `owner` session.
The owner counts only if it is registered, is not main and has a conversation whose target is that session and that is still routed to it; a session without one is treated as gone, because the workspace records no end of a session.
The reporter sends one ordinary `comment` under its own identity to the owner's conversation.
Without an eligible owner the occurrence waits on the board by default.
A check with `"notify_main_if_unowned": true` instead sends that comment to main's conversation if its current reading is at attention or unknown.
Each report considers open, untold occurrences, and a told MCP occurrence that began with a missing listener may receive one additional diagnostic for each distinct fixed MCP fault. A stable follow-up key and the persisted comment prevent repeating that follow-up across restarts.
Main's conversation is the one whose target is main, that follows the main role and that the commander wrote to most recently, the later-created first among equals; nobody else's comment moves it.
The snapshot names it as `main_conversation`, and a [hold](<delivery/Delivery Contract.md>) there batches outage posts because their author is an automated source.
The comment says what the condition reads at that moment, that it is an observation and not an instruction, and then the check's summary line quoted as data.
Its request key is `duty-occurrence-`, the occurrence's number, a hyphen and the author's name, so a retry, a restarted reporter and a restarted controller replay one stored request and never post twice.
Request keys that begin with `duty-` are reserved: the controller refuses one unless it is the actor's own post key, and Lean proves that an actor may use its own, cannot use another author's, the controller's included, and is not restricted outside the prefix.
The key check covers neither the conversation nor whether the occurrence is open.
An occurrence without a destination stays on the board. The HTTP status determines refusal. A continuous reporter drops a refused post and keeps an uncertain post with its original key and body even when the response text says “rejected”.

For an outage only the controller can speak.
It writes one comment per outage into main's conversation as `controller`, an identity no session can register and no credential carries, in the transaction that finds the outage or the first later one in which main has a conversation.
The comment names the reporter, its last report and the number of its conditions, and its key ends in `controller`, so it is written once.
If a comment by another author already has that key, as one stored before keys were reserved could, the outage is recorded, shown as waiting and never written, and neither the clock nor the reporter's next report fails.
An outage that ends before main has any conversation is recorded and counted and never told.
A reporter that returns after the stated time before the clock noticed is still told of, because its report settles the silence before it is stored.

The snapshot puts the open occurrence beside its condition as `occurrence`, or the open outage beside each row of a silent reporter, with `kind`, `cause`, `began_at`, the conversation it was `told` in, a `placement` of `owner`, `main` or `waiting`, and `state`, the words the page shows.
Lean decides the placement from whether the post exists and whether it is in a conversation whose target is main, and gives the words: `told` and the owner's label, `no owner · raised to main`, `nobody notified · waiting`, and the same two for a silent reporter.
`occurrences` in `ac workspace show` counts the conditions' occurrences that began in the last seven days as `began`, `told_owner`, `told_main`, `untold` and `open`, and outages apart as `outages` and `outages_told`.
The ownerless count that gates the design's second step is `told_main` plus `untold`; an occurrence that ended before its reporter could post counts as untold whoever its check names, and one that began earlier than the seven days is not counted however long it stays open.

[Duty.tla](duty/spec/Duty.tla) checks one condition against the [rule tables generated from Lean](duty/spec/generated/DutyRules.tla) with reports applied in any order or lost, requests delivered again, and the reporter and the controller restarted.
The formal model covers at most one initial post per occurrence; the later fixed MCP diagnostics following a missing listener is outside that model and relies on the persistent follow-up key and integration tests. There is no post without an occurrence, no new occurrence before the previous one was reported fine for the settle time or dropped, and nothing open once settled fine or absence was applied.
Each `Duty-FAULT.cfg` beside [Duty.cfg](duty/spec/Duty.cfg) sets `Fault`, and the gate requires the check it names to fail: `fresh_key`, a new request key for each attempt, and `volatile_keys`, a controller that forgets applied keys when it restarts, fail the first; `unknown_ends` and `flap_ends`, unknown or unsettled fine ending an occurrence, fail the third; `never_ends` fails the last.
In this model the request key alone carries the once-only checks: a reporter that asks again for an occurrence already told still passes, and the Lean rule for telling is what forbids that.
[Outage.tla](duty/spec/Outage.tla) checks one reporter that goes quiet, returns and settles, with the controller's clock before or after the return and every step taken from the generated table.
There is one post per outage, none for silence that ended before the stated time, every silence that lasted is seen and told once the reporter is back, a new outage needs the one before it to have ended with the reporter settled, and nothing stays open once the controller has seen the reporter back and settled.
There `brief_begins`, an outage for any silence, `unkeyed`, a post whenever an outage is open, `return_first`, a returning report stored before the silence is settled, `unsettled_ends`, a return that ends the outage at once, and `never_ends` each fail one of the five; the model assumes that main has a conversation.
The same model lets main read the sequence of the reporter's last report and end it later, with returns and reports in between: an ending never removes a report newer than the one it named and leaves no outage open, and `unversioned`, an ending that ignores the named sequence, fails the first, and `end_unsettled`, an ending that removes the readings without settling, fails the second.
The model abstracts all rows together and does not check which subjects a partial retract selects.

The interval between rounds may be one second.
That is safe because a round reports only when a level or summary changed, the validity must still cover two rounds and ten seconds for each check, and checks run one after another, so a short interval adds runs of the checks and no stored requests.

These limits are known and not closed.
A delayed report applied after a newer one makes the controller follow the late level, which can end an occurrence or open one false untold occurrence until the next round.
Two reporters on one credential replace each other's sets, so each round ends the other's occurrences and posts again.
Any registered identity may comment in any conversation, so the reporter's credential can post anywhere under the reporter's name.

`cargo xtask test workspace/duty` checks the proofs, models, [generated tables and Rust](duty/spec/Main.lean), and compiled rules against Lean samples, including a [separate comparison](duty/generated.rs) for keys and hidden characters.
`outage_telling_uses_the_ownerless_fallback` lets [Outage.tla](duty/spec/Outage.tla) use the generated `Tell` table for `tellOutage` on every combination of open and told, assuming the controller reads both flags correctly from storage.
SQL execution is not formally linked to the Outage model, so its integration assertions remain necessary.
[Process tests](command_test/duty.rs) check the first post to an eligible owner before renewal can mask a miss, follow a waiting occurrence through assignment, flaps and recurrence, and count deliveries of opted-in checks and outages to main's pane after restart.
The stopped `watch` test charges the simulated fresh interval to the alert deadline, while one direct test lets two subjects expire on the real clock to check routing, reserved keys, interrupted recovery and the difference between silence and dropping an active subject.
A second direct test applies a return before the next clock tick to check that the transaction announces overdue silence before replacing the reading and restarts the condition's unknown interval.
[A third](command_test/reporter_end.rs) ends one silent reporter by the sequence and time of its last report beside a reporter with the same subjects and a silent one nobody named, then a second whose outage main was already told: the ending is refused without company `manage`, for another time, for a reporter with no readings and for a reason of two lines; it leaves the other reporters' rows and outages as they were, posts nothing about the ended outage when main's conversation appears later while the others are told once, ends the told outage without another post, and after a later report from the ended reporter a replay of the ending removes nothing and a new ending with the old sequence is refused even when both reports have the same time, also after a restarted controller.

## Upgrade

`ac workspace upgrade STORE SETTINGS_FILE ASSETS_DIR REVISION` installs the running executable and the assets as a release and is the tracked way to change the installed revision.
In `./install.sh` the context hook build runs alone, because it selects a local generation and may run Cargo cleanup.
It stops the active `agent-company-*` user units before touching the store, copies every store entry except `backups`, `runtime`, `evidence` and `sources` to a new backup with the previous release and the settings file, rewrites `ASSETS` and `AC_ASSETS`, replaces `runtime/current` by rename and starts the same units.
A unit that is not active after the waiting period fails the command with the backup and previous release named, and nothing is removed.
After success it keeps this release and the one it replaced, and the three newest backups it made; backups with other names are left alone.
It does not restore: rolling back is a manual restore of the copied entries and of the previous release.
Its [process test](command_test.rs) drives it with a stand-in `systemctl`: order of stop and start, a unit that needs one restart cycle, the copied and uncopied entries, the rewritten settings, the kept releases and backups, and a unit that stays down.
