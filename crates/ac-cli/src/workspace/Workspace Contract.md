The workspace connects preserved conversations, delegated decisions and named consumer assessment through one authenticated controller.
The [Lean definition](../../../ac-threads/src/threads/spec/Workspace.lean) generates command shapes and authority predicates; the [journal contract](<../../../ac-journal/src/journal/Journal Contract.md>) owns task transitions and the [wiki contract](<../../../ac-threads/src/threads/wiki/Wiki Contract.md>) owns adoption.

## Identity and writer ownership

Ordinary browser and CLI mutations share one HTTP boundary.
`ac workspace apply ENDPOINT CREDENTIAL_FILE REQUEST.json` takes a request key and command.
It derives the actor from the credential and rejects actor fields.
It never falls back to direct database mutation.
`ENDPOINT` ends in `/agent-company` and uses HTTPS or loopback HTTP.
It has no embedded credentials, query or fragment.
The CLI disables redirects and separates unavailability, rejection and uncertain response.

Retry the identical key and payload after uncertainty.
Changed input under an existing key is rejected.
A receipt records historical effect, not new authorization.
`describe [OPERATION...]` is read-only and reports wire names or fields and required authority facts from Lean.
Unknown operations fail, and it grants no authority.

Credentials live in `commander.key`, `administration.key` and `credentials/SESSION.key`, never in request documents, receipts, URLs or server logs.
`administration` passes only register, grant and revoke, unbounded by scope or issuer.
Every request by that key carries `acting`, the represented registered session, and that session's credential in `acting-authorization`; a missing or mismatched name or credential is refused, and the receipt and grant record `acting`.
`apply` reads that credential from a last argument; no other request may carry `acting`.
A reserved name is never a session, holds no capability or commission, cannot act and cannot be named as `acting`.
`controller` stays the server's own post author.

`ac workspace key STORE [SESSION]` bootstraps a private credential without replacement, reading only the session registry, so it runs while the controller runs.
The trusted OS user can defeat isolation, and every session of that user can read every key, so one misread path acts as another session.
Agents use the commander key only to read and for setup; never write words with it.
Write under your own name and cite the preserved statement.
Nothing enforces this.

Every database or publication writer acquires exclusive `controller.lock` before initialization or migration and holds it through mutation and recovery.
Startup and administrative mutation refuse while another writer holds it.
`admin-apply` takes an explicit actor and labels its receipt `local_administration`, not delegated evidence.
`admin-show` is read-only.

`ac workspace upgrade` records private diagnostics in `evidence/perf-series.jsonl` (30 days, 500 lines, flock).
`show` or the text board reports one `perf` line at attention for a confirmed new slowdown and unknown for an unconfirmed, first, stale, unreadable or mismatched one.
The ETag includes it, a measurement failure never fails installation, and board history omits it.

A slowdown is confirmed only when the current release is slower in every pair and above 1.5x in at least two of up to three alternating `admin-show` comparisons.
This holds whatever the ratio of the installed measurements, because those may have been taken under contention.
A current release exceeding the 10 s comparison limit counts as that slow.
A missing or failed comparison leaves it unconfirmed and never fails installation.

A confirmed slowdown after a 100 ms sample opens one task under the performance origin mission with main as consumer and role, keyed `state-build-` plus revision.
One release opens at most one task.
Retries continue until receipt.
A row dropped before acceptance opens nothing, and ac never closes the task, while a later confirmed slowdown opens another.
Set `AC_PERF_ORIGIN` to an existing task ID with a source conversation targeting it.
The settings value follows EnvironmentFile quoting as data, never executed.

An invalid setting is named and the measurement kept, opening no work.
No setting opens no work but still shows the slowdown.
Main rotation follows the new main, and a consumer change needs a task revision.
Unavailable main, credential or creation right retries next tick while keeping the row.
ac does not check that main may also assess the task; without that right someone who holds it must.
A measurement is historical evidence only; the consumer still verifies and assesses.

Local verification time comes from a successful run on the same tree.
CI timing uses a verified pull request whose parents match the installed tree and reserved base/head.

The server binds loopback and serves built assets only under `/agent-company`, binding and checking [workspace clients](../../../ac-worker/src/client.rs) before journal initialization or duties.
Use `127.0.0.1:PORT` or `[::1]:PORT`.
Clients refuse credentials to other aliases, and port zero uses the kernel port for markers, workers and startup.
Browser origin stays independent.
All API reads and writes require a credential.
A supplied browser Origin must equal the configured origin; non-browser clients may omit it, and no CORS access is granted.

With `AC_COMMANDER_LOGIN`, `GET /api/identity` returns the commander credential and is the only route needing no credential.
It answers only a loopback IPv4 connection attributed by the kernel table to proxy user `AC_IDENTITY_PROXY_UID` or root, with exactly one matching `Tailscale-User-Login` and exactly one `X-Forwarded-For` address.
That address is not this machine's own and lies in `100.64.0.0/10` or `fd7a:115c:a1e0::/48`.
Tailscale Serve sets the header and removes a client copy.
Tagged devices, public Funnel and other tailnets or shared users carry no matching value.

Every other local client, including the controller user's own and a page rebound to loopback, is refused whatever header it writes.
A foreign Origin or `Sec-Fetch-Site` other than `same-origin` is refused too.
Serve's behaviour rests on its documentation.

If the socket table cannot be read or shows no single owner, the answer is 503 rather than refusal.
It is unauthenticated and identical whatever login is sent, so the page retries and learns nothing.
The proxy's own connection with the configured login gets it when this machine cannot be asked whether the source is its own.
Another user's connection, this machine's own or out-of-range source, and a foreign page stay refused.
No table gives 404.

The login identifies a tailnet account only from another machine.
Serve attaches the machine owner's login to connections starting on its own machine whichever OS account opened them, and replaces `X-Forwarded-For` with the source.
A source bindable here or a missing, repeated or unreadable one is refused.
The route exists only behind Serve.
A source outside those ranges, such as a local container or VM whose address cannot be bound here, is refused, as is a tailnet using other ranges.

The variable belongs only on an origin serving nothing else.
Another untagged device signed in to that account, and any page on the same HTTPS origin, can obtain the credential.
The identity depends on an agent host never presenting the commander's login.
From each agent host, as its OS user, a header-only request to the identity route must not answer 200, reading only status.

Tagging the host guarantees this by construction, but the node loses user identity.
The commander cannot open the page as themselves there, and user access rules no longer cover it.
The route assumes the proxy keeps replacing `X-Forwarded-For`, measured on one host/version and undocumented, and that an unavailable bind means a foreign address.
Workspace APIs use no ambient cookie.
Requests are bounded, and source text and evidence links are escaped or restricted to HTTP(S).

Browsers keep built scripts and styles [for a year](server/headers.rs) and store no other response.
The [operations guide](../../../../web/Workspace.md) owns startup, exposure and credential recovery.

## Connected conversation over stdio

Configure a trusted local [MCP client](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) to launch `ac workspace mcp ENDPOINT SESSION_CREDENTIAL THREAD` with a private session credential and existing thread ID.
The bridge reads JSON-RPC lines up to 1 MiB, speaks `2025-11-25`, exits on EOF and opens no listening port.
The operator chooses endpoint, session and thread.
It uses the ordinary authenticated HTTP client, rejects commander and administration credentials before sending, reads the snapshot locally and returns only that thread.
Connect it only when it may read the full thread and post as that session.

- `status` returns derived work, frames, interpretations and `officer` (null from older controllers). `evidence` returns messages with sources, amendments and acknowledgements. `decisions` pairs questions with recorded answers and actors.
- `officer.left` lists inputs and routine checks on main-routed conversations no main has held at latest text, at most 20 rows plus `more`. Origin is `commander`, `unverified_quote`, `goal_proposal` or `routine`. A former main's acknowledgement counts only in its tenure.
- `latest` shows the newest commander message or relayed quote with source, current text and work phase. `reply` is the first linked main response with current digest, and matching `resolve_reply` sets `settled` with null `reply`.
- Another conversation's `latest` arrives as ids and work phases only. A dedicated connection gets that reduced form for commander and other-chat messages, its own words only when its session relayed them, and no `digest` in `latest` or `left` to prevent guessing hidden text.
- Reading or posting from a connection not bound as main discharges nothing; only ordinary `relieve` holds the seat, preventing two owners or none.
- `record_statement` posts an unverified quote with provider-qualified `conversation`, `event`, `revision` and verbatim `text`; the relay proves no original author or human authority. Preserve source identifiers on retry and advance revision for corrections.
- `propose_goal` proposes `title` and `intent`; `suggest_answer` posts `text` about a `question` in the thread. Both take a stable `key`; only workspace workflow opens work or records answers.
- In write mode the stand-in calls `wake` with `comment`, `digest` and `attempt`.
  Reuse those exact values to open a linked task with `open_work` (add `mission`, `mission_revision`, `title`, `requirements` and `consumer`) or return a result with `hand_over` (add `body`).
  Retry an uncertain call with identical arguments.
  Keep the opening attempt with the task until delivery.
  After an edit, or after an unlock with no task opened, read the current input and call `wake` with a new attempt.
  For an already open task on unchanged input, use its original attempt to deliver the result after an unlock.
- After a member reports, the stand-in calls `assess` with `task`, `report` (the current report ID from `status.derived`), `verdict` (`accept` or `reject`), `summary` and `evidence` rows of `{reference, observation}`. The bridge admits only tasks made by a `work` interpretation from the connected thread, reads the task's current `basis.task.expected` from a task-scoped snapshot, and sends the ordinary `assess` command as the connected session; the client cannot supply `expected`. For `accept`, each numbered `Counterexample:` requirement needs a row whose observation starts `Counterexample: <wrong outcome>` followed on the next line by `Ruled out by <observed result>`; `reject` needs nonblank evidence. The bridge request key includes the derived expected basis, so a retry under unchanged basis replays the stored receipt after restart, while a changed revision or generation is a new request checked against current state instead of a changed-bytes refusal. A changed basis cannot recover the earlier receipt; inspect the task before acting again. Seat, capability, self-report exclusion, latest report and evidence rules remain server-side.
- On a connected task thread, `landing_review` records the officer’s pre-install review decision using `report`, a stable `attempt`, and a JSON `decision` string with the exact `review` evidence, `verdict` (`pass`, `blocker` or `unknown`) and, when required, two distinct `internal_passes` references. Retry with the same attempt; use a new attempt for a correction. Non-officer records are ignored by the queue. It uses the ordinary authenticated comment; queue evidence and officer checks remain authoritative.

Tool arguments are nonblank strings, except `evidence`, a nonempty array of objects with exactly nonblank `reference` and `observation` strings. Writes use the ordinary comment rule and delivery effects.
The bridge derives the request key from thread, tool and source identifiers or supplied key.
Retry identical arguments after uncertainty even across restarts, while changed bytes under that identity are refused.

## Connected conversation over HTTP

A client that can only add a URL and header, such as a Grok Bot custom connector, uses `ac workspace mcp-http ADDRESS TOKEN_FILE ENDPOINT SESSION_CREDENTIAL THREAD read|write`.
HTTP uses the same tools, request keys and credential rules, with optional board selection.
It starts only on loopback with a session credential, existing thread, usable token file and named mode, while the operator's reverse proxy controls access.

- The token is `mcp-` plus 64 hex digits, matching no workspace credential. A missing `TOKEN_FILE` is created owner-only and its path printed, never the token.
It must be a regular file without group or other access, read at each check.
Replacing it changes the token without restart, and removing it refuses new and not-yet-handed requests.
- `Origin` gets `403` with empty body whatever else it carries, because no browser is a client.
- Any other request whose `Authorization: Bearer` differs from the token gets `401` with empty body before path, method, body or other headers. Both hold for well-formed requests while the HTTP layer may answer malformed ones.
- With the token, `MCP-Protocol-Version` gets `400` with empty body unless every value is `2025-11-25`, including `initialize`. Absent is admitted and undecodable or repeated values count present.
  Admitted wrong path gets `404`, wrong method `405`, body over 1 MiB or slower than ten seconds `413` or `408`.
- The token is rechecked after body arrival before handoff, with `401` on failure. A call past that check is not recalled by removing the token or stopping entry and makes up to two workspace requests of up to 30 seconds.
- Transport is [Streamable HTTP](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) with JSON and no session: `initialize` answers `2025-11-25` anytime, notifications `202`, other requests stand alone.
It sends no stream or cross-origin headers.
It limits no rate or concurrency and times out no idle/slow connection.
[run](mcp_http.rs#run) has no graceful shutdown, so stopping ends it at once.
Nothing is held between requests and a stalled caller cannot delay stop.
- `read` offers only status, evidence and decisions; write mode adds `record_statement`, `propose_goal`, `suggest_answer`, `wake`, `open_work`, `hand_over`, `landing_review` and `assess`. Commander-only operations remain absent from both modes. Upgrading the bridge adds `assess` and `landing_review` to the expected write list, so `mcp-check` names an older write entry as differing from expected write mode until it is restarted from the installed version.
- HTTP `status` returns thread, work, frames, interpretations, viewer and a short `board`. `{"board":"full"}` gives detailed `look` lines without bodies, endpoint or credential path; dedicated conversations get only suggestion IDs/times, and titles are untrusted.
- The [projection](store/connected.rs) reads one transaction per default HTTP read, targeting at most one second p95 on loopback excluding full board and proxy. The [regression](command_test/mcp_summary.rs) tests current answers while another conversation is unreadable. Upgrade controller before bridge because summary fields are required.
- Each admitted message writes one stderr line with method, tool/protocol and client, plus refusals since the previous admitted message. Token-bearing refusals for `Origin` or protocol write the value quoted and cut to 80 characters or `undecodable`, while refusals without token only count. Arguments, results and token are not written.

The [check](mcp_check.rs#run) takes loopback `ADDRESS` or fixed URL (`https://HOST[:PORT]/mcp`, loopback HTTP only isolated), optional expected mode and session.
It uses the token file without redirects or proxies.
It validates URL targets before reading the token, and rejects userinfo, query, fragment, other paths, non-loopback HTTP and non-HTTPS remotes.
It sends the token only there and never prints it.
It validates initialization, discovery, offered mode tools and, when named, status `viewer` equality (asking to check credential or upgrade controller otherwise).

For direct loopback or loopback HTTP it compares initialization metadata with the local executable device/inode digest and requires the same installed file.
HTTPS or non-loopback leaves executable identity unverified, and mismatch leaves the read unverified without legacy polling.
Only a successful tool result with expected thread, board and viewer confirms.
Refused loopback initialization leaves check unknown while starting, while fixed URL failure is attention.
Auth, discovery, mode, viewer, executable or read failures need attention, and over 16 MiB leaves unverified naming the monitor limit separately.

It proves actual responses for that token, thread, mode and session along its path.
It identifies no remote controller/store, attributes no response if another handler answers, and replaces no client observation.
[Supervision](<../../../../docs/Remote MCP.md#supervise-a-local-mcp-entry>) routes fixed diagnostics through watch and keeps host takeover confirmation separate.
The entry carries its session's role, so a token holder writes as that session whatever role it later receives.
The [operations guide](../../../../web/Workspace.md#remote-conversation-entry) owns exposure and shutdown.

### Dedicated statement relay

Set `AC_MCP_CONVERSATION` to one stable provider-qualified ID distinguishing dedicated bot and chat, with a separate session from main, a main-routed thread and `write` mode.
Restart without it to return to ordinary evidence-only quotes.
Each original message must supply that conversation, `role=user`, stable provider event ID, revision and verbatim text including the opening request.
Keep independent events separate even when text matches, and never substitute forwarded quotations, bot replies, summaries or guessed IDs.

The [bridge](mcp.rs#Bridge::call) checks only declared fields; a token holder can misstate them, and the label stays unverified with no identity or approval.

A conversation and event identify one message and revision is opaque.
Send the first version without `previous_revision`, and an edit with the source's exact predecessor.
Order cannot be inferred from time, labels or call order, and without the link leave the edit unconfirmed.
Missing original, competing edit or mismatched predecessor creates no new reply request.
Identical calls and older retries replay receipts, while a legacy quote replay conflicts without adding or retroactively requesting.

Missing receipt, connection or tool error is unconfirmed: check the original thread before retrying.
`status.statements` explains reply requests and coverage limits; the bridge has no feed of unsent messages and cannot establish completeness.
To answer an edited commander message, use `ac workspace reply --to THREAD COMMENT DIGEST TEXT` with its current entry in `owed_replies`.
Only the assigned session can answer that version. An unversioned direct reply refers to the original wording.
Peer requests reach main through hook and idle reminder, and main answers with `ac workspace reply --to THREAD COMMENT DIGEST TEXT` from `owed_replies`.
Corrections use the author's amendment with predecessor checked after receipt replay.

The hook and reminder carry one request per event with the latest digest, so earlier acknowledgement or answering that digest cannot clear a new request.
Dedicated evidence is scoped to the relaying session, thread and conversation; earlier versions and outcomes stay in the workspace record.

## Tailscale access rules and farm-name MCP

`ac tailscale acl propose ENDPOINT CREDENTIAL_FILE THREAD SOURCE SERVICE PORT` uses the question/answer card and vault.
It reads `TAILSCALE_OAUTH_CLIENT_ID` and `TAILSCALE_OAUTH_CLIENT_SECRET` from vault scope `ac`/`tailscale`.
It exchanges an OAuth token at `/api/v2/oauth/token`, reads `GET /api/v2/tailnet/-/acl` with ETag, and plans one grant `{src:[SOURCE], dst:[SERVICE], ip:["tcp:PORT"]}` under `grants`, preserving every existing key and rule.
`SERVICE` must be `svc:[a-z0-9-]`; host names and IPs are refused before question creation.
The question owns the canonical preview.
`workspace_tailscale_plans` holds only status and attempts, so replacing it cannot replace the approved effect.

The card shows summary and changed lines with `적용` / `나중에`.
The preview digest covers base, desired policy, diff and summary, and a question is refused unless visible body and grounds equal it.
No preview means no application.
Answering or recognizing a choice copies that digest into `tailscale_approval_digest`, which must equal the effect still attached.

After approval the controller GETs policy, recomputes the plan, and POSTs with `If-Match` only if plan digest and displayed text still equal the approved revision.
Any mismatch fails without writing, while a valid plan on another policy revision opens a fresh preview untouched.
The `tailscale` field must name `commander` as respondent and offer that option.

Missing vault credentials open an `Effect::Setup` commander decision.
It shows exact OAuth console scopes (`policy_file` Write, `devices:posture_attributes` Write, `devices:core:read` Read).
It shows the one-line `ac vault set ac tailscale TAILSCALE_OAUTH_CLIENT_ID TAILSCALE_OAUTH_CLIENT_SECRET` command with hidden per-name prompts and no secret arguments, and `했다` / `나중에`.
`했다` with the vault present opens the ACL decision.
A pre-preview `retrying` approval gets one read-only upgrade reconciliation: record `applied` if present, else open a fresh preview without writing.

`ac tailscale service propose ...` opens a board setup decision with exact steps and fixed URL.
It names approved tag identity, same token file contents, session credential, authoritative controller endpoint (HTTPS tailnet address remote, loopback only on controller host), thread and mode.
It also requires a passing candidate loopback check with expected token/thread/mode/session before `tailscale serve --service` advertises.
Approve a pending advertisement afterwards unless auto-approved.
The card uses the [takeover sequence](<../../../../docs/Remote MCP.md#take-over-the-fixed-address-on-another-host>) for verification, rollback and retirement.

Configuration and URL output are not connectivity; one authoritative controller/journal is required.
Copied stores are unsupported, and credential provisioning or rotation is operator/commander work outside agent copying and updates every host and handler.
`ac tailscale url SERVICE PORT TAILNET` derives `https://NAME.TAILNET:PORT/mcp` only from those three values.

The controller tick handles only `pending` / `retrying`, applying only when the answer comment is by `commander` with effective choice exactly `적용`, else moving to `declined` or `cancelled`.
It reads ACL first: present rule becomes `applied`, changed ETag records `conflict` and opens a fresh commander question, matching ETags POST with `If-Match`.
Timeout/5xx retries bounded (`retrying`) reconciled by next GET, 412 re-reads, and definite 4xx records `failed`.
Each transition is one immediate transaction with deterministic keys.

Vault plaintext, OAuth secret and token stay transient in process memory and never enter requests, receipts, questions, comments, diffs, snapshots or logs.
API errors carry sanitized status only.

## Delegation and consumer authority

Only the commander registers provider sessions, issues grants and revokes them.
Registration records a real Codex or Claude provider identity; it does not establish liveness or decision authority.
`commander`, `controller` and `administration` are reserved identities.
A replacement provider gets a new identity.
An explicit commission may allow replacement within a finite enrolled set, created or revoked only by the commander.
`bind` checks expected generation and enrolled successor, records evidence, and reroutes only explicitly main-following conversations.

Every commissioned mutation checks binding, scope, capability and revocation.
Old prepared publications keep their original generation.
A successor reconstructs and reconciles unfinished responsibilities but cannot convert uncertainty into permission to repeat an effect.
Rerouting does not transfer a journal sortie, so it fences the old sortie with an authorized revision then claims freshly.

A grant names issuer, registered session, company or stable-target scope, capabilities, original source and rationale.
Commander `grant` may carry `stand_in` with other capabilities and must use company scope; a main commission still refuses it and a target-scoped stand-in grant is refused. A grant starts locked (`stand_in_unlocked:<grant>` absent or zero). An unrevoked locked `stand_in` grant refuses its session every read and request until unlocked; a revoked grant or a seated main removes only the stand-in effect, while the current main is never barred and ordinary grant authority stays as recorded.
The single unlocked `stand_in` grant is the active officer only while no main is bound. Commander-only `seat_loop` optional fields set `stand_in_wakes` (0 to 1000, default 40) and `stand_in_quiet_minutes` (0 to 1440, default 10), unlock one grant while no main is bound, or lock it. Another unlocked active stand-in grant is refused until the first is locked. A main commission, bind or revocation clears unlocks so a later vacancy needs a fresh commander decision.
The first upgrade to schema 31 closes older unlocks. Recorded replies, grants and limits survive. Only a fresh commander unlock lets that session act, and ordinary restarts preserve the new unlock.
A comparison in the retrospective uses the role recorded when its author wrote or revised that version. A later grant cannot turn an old comment into a decision.
`wake` requires the active stand-in, a current input routed to main (commander, unverified relay quote, goal proposal or routine check), the latest digest, remaining budget for this unlock and elapsed quiet time since the last committed wake. A pickup or assessment notice must still be active at wake and at work creation. If the notice retires after work has already opened, its result can still be handed over.
It stores one claim per thread, comment and digest with its origin.
A duplicate request replays its receipt, and a competing claim fails.
For raw commands, set `wake_key` on the linked `work` or `handed_over` comment to the `key` from the wake receipt.
The server checks the key and rechecks whether someone already handled that input before it spends a claim.
After a change of officer, the active stand-in can still deliver the result of an open task with its original wake key if the input still awaits a reply.
One wake opens at most one task. Main and the commander may link additional work to the same source with separate requests. A work link alone leaves delivery of an open task pending.
The `handed_over` outcome returns the claim origin and settles only the matching message and digest. A quote, proposal or other standalone post by the stand-in leaves that reply pending.
Only the commander can make reserved decisions, and an unverified quote cannot authorize one.

The original source resolves to an exact preserved user event.
Identity and digest are checked, not the semantic scope of the human instruction, and a grant cannot authorize beyond its original meaning.
Target scope uses stable keys like `task:TASK` or `document:LOGICAL_ID`.
Capabilities are `create`, `work`, `manage`, `assess` and `publish` (`ac workspace rules` renders requirements), and assignment grants none.
Execution grants allow atomic pickup of eligible unassigned or actor-routed work, fenced by journal generation and sortie checks.

Management authority allows revision, cancellation, context and routing within scope, and `revise` and `cancel` need only management.
Assessment needs an assessment grant and the current judging seat.
The [journal acceptance rule](<../../../ac-journal/src/journal/Journal Contract.md#consumer-assessment>) checks evidence against current numbered counterexamples.
It refuses a latest report corrected after linked work, covering only messages whose recorded outcome is this task.
Receipts record authority and actor, and requirements and assessments keep consumer provenance.
An authorized technical consumer may assess its own work while independent critique remains another context claim.

### The judging seat

The named consumer holds the judging seat, except a consumer that held main was named as main, so the seat follows the role.
After a main change, current main assesses the standing report on its existing revision from its own observation, without `revise` or release.
Former main no longer judges even with a grant. While no main is bound, the single unlocked `stand_in` grant session holds the former main's seat and may judge reports it did not deliver; otherwise nobody does. A stand-in never judges its own report, and the historical witness is its `stand_in` grant history, kept distinct from real main bindings.
A main inheriting the seat never judges a report it delivered; that needs the commander's revision, and until then views name former main.

A session named as independent judge loses its seat after holding and being relieved from main.
To stay independent, name the commander or a session that never held main.
Naming a former main is allowed because revisions carry the consumer over, and views show the holder at once.
The board, waiting list, pulse, installed-report notice, premortem, retro summary and wiki conclusion name the same seat.
They name former main while vacant without a stand-in (marked former by the pulse), or the active unlocked stand-in while one exists.
The bind history decides, and [Seat.lean](../../../ac-threads/src/threads/spec/Workspace/Seat.lean) holds the rules.

The assessment records the judging session, and usage counts an accepted change judged from the seat.
Only actual human input establishes human acceptance; credential access is not evidence of one.

Registered participants contribute messages, proposals and independent-review records without adopting decisions.
Publication authority, or authorship of the proposal a review was delivered on, permits parent finding dispositions.
Only publication authority adopts knowledge.
Prepared publications keep the original grant, which recovery rechecks, so a replacement grant does not authorize old pending effects.
Revocation prevents future effects without rewriting history.

## Conversations and work

A conversation has a stable ID, typed target, context revision, route generation and optional receiver.
Targets are tasks, missions, documents, sessions or the stable main role.
Several conversations may share one target key, and each `discuss` creates a distinct thread.
Context updates preserve the target key, check the observed revision and append the prior context; there is no filesystem watcher.
Conversations without an explicit receiver follow main.
Session boards address their session, and input stays visibly unassigned when no main is bound.

Routing provenance is separate from session identity; historical routes are never rewritten (legacy handover notes without a recorded route determine their write-time route from history without changing stored routes).

- `open` preserves the exact body and atomically creates mission, task, conversation and receipt. Delegated creation keeps it an assistant message and takes the mission's user source from the grant.
- `discuss` opens a non-task conversation. `comment` and `acknowledge` identify `thread`, and an acknowledgement names the digest its session read. It records receipt of that text only and never lowers what it holds.
- In a main-routed conversation another registered session may set `request_reply: true` on a comment, checked by the [rule](../../../ac-threads/src/threads/spec/Workspace.lean).
- A `handover: true` comment is a standalone note with a nonblank body accepted only from the current main on a main-routed conversation; `main_brief.handover` shows the previous completed tenure's notes to the bound main only, falling back to its last standalone main-authored comment written on a main-routed conversation (`origin: "last"`, by write-time route, excluding explicit `handover: false` and automatic landing comments) when no marked note exists.
- A request stays owed across vacancy, is not owed to a sender that becomes main, and is owed again to another main. [reply obligations](../../../ac-threads/src/threads/owed.rs) name sender `actor` and receiver `session`.
- An MCP quote or goal proposal without `request_reply` is owed the same while main-routed with a non-main author, staying unverified and never becoming a mission or approval.
- Decisions shows a pending session goal proposal once in place of its reply card, its key reproducing the comment ID, adding no commander question and linking to its conversation.
- Main answers with `in_reply_to` and `reply_digest`, or records a reason with `resolve_reply`. Both need the exact pending version, and an amendment reopens the corrected version.

Messages and source digests are immutable and ordered.
Only the author may `amend`, the original stays while `show` exposes latest under `body` and original under `amended`.
Coverage reads latest text, so an amendment stops earlier interpretation or proposal bases, while question currency skips coverage.
`acknowledged_by` names only sessions holding the latest, and the [delivery contract](<../../../ac-delivery/src/delivery/Delivery Contract.md>) governs corrections.

Known limits: `show` cannot read an intermediate text; an amended adopted message keeps `covered`.
Amending back sends a correction equal to what a receiver missed.
A correction's hold counts from original time and hook delivery gives original time.
Amendments are refused when blank, unchanged, or answering a question: the author posts what changed and the asker replaces the question naming it in `supersedes`, then answers it.

A source names a message as first sent or one amendment by id and digest.
A commander amendment is citable person statement, an agent amendment is not, and intent keeps `original` with later `amended`.

Drafts are unsent text in `workspace_drafts` outside the message record: no source, digest, coverage, delivery or request-log entry, so removal leaves no text.
State and `show` expose drafts only to their identity.
Keeping or removing needs the revision read and refuses another identity, ids over 96 bytes and unknown images.

Posting under a draft's id sends it when the command matches the stored one, removing the draft in the same commit.
One identity keeps at most 200 drafts within a message's size, and [Compose.lean](<../../../ac-threads/src/threads/spec/Compose.lean>) holds the rest.
Images are authenticated, content-addressed stored bytes linked to their message and downloadable through `workspace image`.
Optional `image_releases` stores one full Git revision or null per image as client-reported [attachment context](../../../../web/Workspace.md#page-updates), missing revisions staying unknown.

`frame`, `interpret` and `work` record interpretation, links and journal work against the exact basis without erasing history or manufacturing acceptance.
`question` appends a proposal with respondent and alternatives; `answer` binds exact subject and premise and otherwise only records the response.
A question still awaiting an answer is replaced only by a request naming it in `supersedes`; a different question without it is refused, while a stale one is replaced without naming it.

Main sees `main_brief.possible_answers`.
A comment leaves the choice open until main calls `recognize_answer` with `manage`, complete basis, question, comment, source digest and choice.

A notification goes out once per question in the push eviction window; a superseding question is a new decision.
Device and delivery counts establish no receipt on any phone.
Historical totals are not live state.
Browser settings report `registered`, and `registerOnly` checks for an existing choice under the dispatch lock.
Leaving overlord disables ac routing there and must preserve its subscription and notifications; capture failure is isolated and counted.

The bounded outbox of 10,000 evicts oldest.
A send accepted or in flight before a route switch may still arrive; pending handoffs expire after 24 hours.
The push service may accept while its response is lost, so exactly-once delivery cannot be guaranteed, and retry tags are not cross-subscription deduplication.
Uncertainty is recorded before a handoff.
Ambiguous outcomes are not retried automatically, and definite rejections retire.
Only definite no-attempt or rate-limit retries.
A crash after marking uncertainty can lose a notification.

Browser storage loss creates a new identity needing explicit recovery or removal.
An endpoint is not physical device identity across origins, and the overlord enrollment popup on installed iPhone or iPad needs a phone check.

`wip` sets the open-goal limit, commander only, 1 to 100 with reason.
At the limit `open` and new-mission `interpret` are refused and name finished goals lacking only an outcome, while `work` under an existing goal still opens.
`retro` sets KST time and interval 1 to 168 hours, commander only, with reason.
The controller posts one summary per due period carrying unfinished and accepted work until an `improved` or `stopped` claim closes it.

An accepted task stays `효과 미확인` until a later `ac:effect:KIND TASK EVIDENCE` comment on its own or a retro conversation says `improved` or `stopped`.
`recurred` and `not-yet` stay labelled.
Labels are `효과 확인`, `추적 중단`, `재발`, `비교 기회 없음` and `효과 미확인`.
Ordering, formatting and budget are Rust, while `retroAction`, `fewer` and `effectSeen` in [Board/Retro.lean](../../../ac-board/src/board/spec/Board/Retro.lean) prove eligibility and mapping.

No task is created again.
Main chooses follow-up within existing goals, and a commander decision needs a separate question.
A scheduled report changes no question, decision push or schedule.
The [controller](../../../ac-board/src/board/retro.rs#tick) waits for a configured KST time strictly after installation.
At 24 hours it publishes on the first check at or after that time each KST day.
Clock changes cannot reopen a served day.
Other periods use elapsed interval and KST time as lower bounds.

`take`, `report`, `wait`, `assess`, `revise` and `cancel` identify a task and use its observed journal basis.
A `take` after a `reject` delivers it as `verdict` and a `controller` comment unless the latest says the same.
It carries `older_revision` for different requirements or consumer.
`worker start` appends the summary to its prompt.
The comment holds only the first 2,000 characters of the reject's summary, and the take result holds all of it.

A `wait` may carry `worker_limit` or `worker_idle` with the same work grant, assigned session, provider identity, sortie, basis and episode key.
It may also carry `uncertain: true`, empty reason and resume and no commit.
The controller commits the typed notice without changing the journal.
A plain `wait` may name prerequisites in `after`.
Once accepted, the route holder or a session with company `work` grant may take it, moving the route.
An automatic seat can assign the conversation for that exact released wait or the latest report on a ready repair.
This keeps the task revision and any prerequisites intact.
While that assignment is current only its named worker can take the task, with the same report, task basis, effective work grant and route.
A hold or open question prevents pickup.

A task-only grant without the route is refused.
An open question about the wait blocks automatic assignment, pickup and selection by cron.
The board names the next step and actor.
Released waits belong to any member, and open prerequisites to their own task row (reviewer while reported, nobody while ready, worker while running).
Revised, cancelled or missing prerequisites, uncertain waits and waits without `after` belong to main.

A released wait counts as ready, leaves blocked rows, and a premortem raises one nobody takes, counted from release.
While a question about it is open, the old owner's report is refused like a take, and the premortem raises no pickup notice.

A report gate has `status` `pass`, `fail` or `not_run` and nonblank `observation`.
Absent is `not_run`, malformed is refused, waits carry none, and `fail` does not block `assess`.
`look` counts each unfinished task by its newest delivered report.
ac checks only shape, never that the gate ran, so the consumer spot-checks.

A report `commit` must be a full lowercase Git ID resolving in the checkout to the tip of the handoff branch from either the local branch or the origin worker ref.
The branch is `worker/<actor>@<task>`, or `worker/ac-handoff-<digest>` when uppercase, unnameable or over 200 bytes.
An absent task branch falls back to `worker/<actor>`.
It is returned by `take` as `handoff`.

A passing report with commit is refused unrecorded with the take open unless it carries exactly one valid `ac:queue` row or, without one, exactly one `ac:outside-queue` row with nonblank reason.
Both rows are always refused, while a failed gate with `ac:queue` stays accepted for retry.

`show` returns the browser snapshot.
The client reads snapshots up to 256 MiB and other responses up to 16 MiB after decoding.
Larger snapshots are refused, while an oversized write receipt leaves its outcome unknown.
`task` narrows the same transaction to one task and its cited conversations, carries `task`, has its own tag and never mixes transactions.
Its goal row lists only that task's work, its grants and sessions are those its conversations name, and the journal request log is left out; pending delivery and what main has left still count every earlier main.

`select` omits comment bodies.
The client checks selection and owned records before acting, and a malformed wake record makes the selection unreadable.
Only the server sees all grants and holds, and a later take still checks ownership.
Task and look reads retry twice for 30 seconds with jitter on timeout or undecodable body; refusals and oversized answers are not retried, and failures name both attempts.

`GET /api/state` carries an ETag and answers `304` on match.
The tag follows stored changes, reader, selected session, view, cursors, file size/time and controller restart.
A conversation is drawn only when `covers` in [boardScope.ts](../../../../web/src/threads/boardScope.ts) confirms all of it; otherwise [Rest.svelte](../../../../web/src/threads/Rest.svelte) says loading or could not load, never that text is absent.
Only unsettled summaries carry their own words (`text_preview`, `body_preview`, `cut`, `content_omitted`, `html_omitted`), while `labels` names left-out items by ID and title only.

`ac workspace look STORE [OUTDIR]` runs a disposable server with private HOME and runtime directory so the live controller keeps routes and markers.
[`ac workspace copy STORE -- COMMAND`](../../../ac-agents/src/copy.rs) lends a private copy and removes it afterwards; `look` keeps its copy in the same place.
A copy takes only [named databases](../../../ac-agents/src/copy.rs#DATABASES), because the store also holds keys, credentials, push devices and peer settings.
An exclusion list would leak the next secret.

A lock on each copy folder releases however the owner ends.
The next claim removes exactly unowned copies under the reserved prefix and refuses a store inside the copy folder.
The command does not inherit the lock, so one that outlives a killed owner loses the copy instead of keeping it.
Claims serialize on the parent folder lock.
Removal restores access without following links.
A stop-ignoring command is killed after five seconds while a process leaving its group is not stopped but its copy is still removed.
The prefix is reserved: a store someone names that way there by hand is removed like an abandoned copy.

`work_sources` projects each conversation-first `work` interpretation's source thread at coverage, exposing commander events only if count, last identity and complete digest match.
Otherwise it returns `unknown` with no historical messages.
It never claims all relevant input was captured or cited.
Never link a terminal message to work by session, turn, hook prompt ID or time alone.
Several messages can share a turn, a stale process can use the same session, and with Claude Code's hook a message queued during a turn carries the first message's prompt ID.
When the exact message cannot be shown, leave work unlinked, and missing events, ambiguous transcripts and unknown origins read unknown, never commander's.

Before automatic attachment of terminal input, limit who may read it and record who may see each part.
When a worker may not read all, keep it with its owner and show incomplete access, never dropping words and calling delivery complete.
`reach` gives the commander and main [every machine in one reading](<../../../ac-worker/src/worker/Worker Contract.md#every-machine-in-one-reading>).

`task-sources` derives `origin` from the task snapshot by ID and count without bodies.
`words` follows [SourceOrigin.lean](../../../ac-sessions/src/conversations/spec/SourceOrigin.lean): `verified`, `none_in_scope` or `unknown`.
`later` lists subsequent commander messages, amended openings, messages after the covered source, covered amendments after `recorded_at`, referenced conversation messages and `terminal` count with `read` arguments.
It gives `read_unavailable` on unusable arguments and `unknown` when the covered message is invisible.

Conversations carry `status` (`state`, `label`, `needs_me`, `also_needs_me`).
Decisions list waiting questions with question, thread, goal and repository, oldest first, only while unanswered, current, asked of the reader and not on cancelled work.
A stale question reads `question_stale` with `needs_me`, shown as `also_needs_me` to main.
`state` is `your_decision`, `question_stale`, `your_assessment`, `new_input`, `knowledge_stale`, `needs_owner`, `your_attention`, `commander_attention`, `main_to_resolve`, `awaiting`, `conversation` or `work`, with finished work reading `work` before `needs_owner`.
Display words may change while `state`, `mark` and `note` stay stable.

Each conversation has `interpretation` (latest frame and currency) and `derived`.
An interpretation stops being current when the basis changes or a concerned journal entry lands at or after it.

Goals carry `met` and `dropped` work and numbered conditions with `square`: met accepted, dropped cancelled, undecided with an open question, else unmet.
A goal closes only when an `achieved`, `stopped` or `legacy` outcome matches current task ids, revisions and phases.
A revision or new task makes it stale, and `awaiting_outcome` marks open goals whose every item is accepted or cancelled.

`conclude_goal` needs `manage` on `mission:ID`, exact `work_key`, all items accepted or cancelled, nonblank reason and evidence.
`legacy` is migration-only, and all-finished open goals get one premortem notice per `work_key`.
`next` routes one unmet condition.
`take` names the first takeable `selection` row.
An open-prerequisite wait blocks as `waits`; otherwise the first blocked stop reason returns.
Otherwise `uncovered` gives `create`, an empty open goal `open_without_work`, a fresh state-build regression `degradation`, all-finished open goals `awaiting_outcome`, and closed goals `achieved`/`stopped` when unanimous else `closed`.

`uncovered` is the first uncovered condition in mission order the viewer may open.
Its goal has work all accepted or cancelled, no outcome, no undecided work, no unsettled question and no later amendment of the cited message.
[Coverage](../../../ac-worker/src/worker/next_create.rs#coverage) compares whole numbered conditions after whitespace folding and ignoring numbering.
Titles, substrings and adoption prove nothing.
Wake keys recheck coverage, exhaustion and outcome at commit.

`boards` lists open goals, repository areas, the everything-else board and closed goals.
Goal keys are `mission:ID`, area keys `area:REPOSITORY:ID`, conversations stay on goal or everything-else boards, and standing checks belong to the home repository's company area.
Placement needs `manage`, a listed area, nonblank reason and current `previous`.
Moving may edit the display title only with current `mission_revision`; supplying that revision restores the mission title, and omitting both keeps the name.
Unavailable or ambiguous areas show under `no_area` until they return.

`repositories` registers with `manage` and `ac` is schema-created; repository falls back to goal then `ac`, with old records reading `ac` without migration.
Checkout folders come only from `~/.config/agent-company/repositories.json` or `AC_REPOSITORIES`, never the server's location; missing slugs have no documents or areas.
The file browser is commander-only for registered mapped repos.
Linux opens components without symlinks and walks visible paths with `openat` and `O_NOFOLLOW`, refusing on other systems.

Listings cap at 2,000 entries.
Previews need UTF-8 up to 1 MiB, search filters names, documents list from 4096 bytes without following symlinks, and the browser never writes.
`answer` images are preserved with the message.

Each goal's `work` lists tasks with `judge`, `phase` and `label`, `standing`, and `undecided` when an unanswered, unsuperseded question concerns the task.
Requirement lines within one task share its judge and state.
A commander-only condition is a `question` on the task, accepted citing the answer.
`standing` is `Your decision`, else `Awaiting judgement` for reported work after `Undecided` when applicable.
An untouched goal shows only its line; accepted non-undecided work is counted, not listed.

Eligible managed-queue reports show `queueStep` and `queued` until installed or repaired, and the pulse carries the same as `step` with `next: queue`.
The session remains judge, and base comparison grants no merge authority.
Management can still revise or cancel commander-judged work, which shows as dropped.

The board projects `waiting` once, selecting a reported task's judge or a conditional wait's assigned session; missing assignments stay explicit.
The first read carries bounded `home`, latest accepted results and four oldest turns.
Full-board rows name `holder` (`who`, `main`, `former`) or who must answer, absent when unknown.
With no live main, a wait on main names its task conversation's session.
`ac workspace waits` returns brief-order waiting tasks with title and full report.
Mismatch between brief and journal fails the read without changing notices, acknowledgements or assignments.

Questions carry `state` (`answered`, `superseded`, `stale`, `waiting`, `yours`).
Messages carry `mark` (`uncovered`, `recent`, `covered`), and attempts carry `label` and `note`.
Proposals and conclusions carry status as [Delivery.lean](../../../ac-delivery/src/delivery/spec/Delivery.lean) and [Publication.lean](../../../ac-threads/src/threads/spec/Publication.lean) hold.
`conditions` order attention, unknown, fine, then byte-order subject with source ties.
`inbox` filters assignments and waits up to 60 seconds for ready work or unacknowledged input.
Source origin follows [SourceOrigin.lean](../../../ac-sessions/src/conversations/spec/SourceOrigin.lean): no verified observation is unknown, internal observation excludes human eligibility, and conflicts stay visible.
Reading claims no work, wakes no model and proves no provider liveness.

[Delivery](<../../../ac-delivery/src/delivery/Delivery Contract.md>) types unread input through overlord and records it before sending; the browser retains unconfirmed submissions and shows disconnection separately.

### Known limits of the page

- An outdated interpretation still counts in `needs_me` after the commander answers by commenting, because that count reads whom the latest frame asked whether or not it is current.
- Currency compares wall-clock times, so a clock stepped back can make a later entry look earlier. An order that does not depend on the clock needs frames and journal entries to share a sequence.

## Vault settings

The [vault CLI](../../../ac-worker/src/vault/mod.rs) keeps encrypted settings for each repository destination.
At `ac vault set`, wait for the prompt before typing the next value.
If the receipt of an `ac vault set` is lost, run `ac vault list` for that scope before trying again.
An error from `import`, `rotate` or `set` does not prove that nothing changed; run `ac vault list` first.
`import` and `rotate` also fail when only their receipt could not be written, and all three when a storage step after the replacement fails.

## Migration

Stop writers, retain a consistent backup of the complete store and matching release, and qualify migration and restoration on an isolated copy before updating a live controller.
Older binaries reject the upgraded schema; rollback requires restoring a consistent previous store and reconciling any later work.
Do not run old standalone tools on the upgraded store; schema version alone does not fence all old readers or key creation.
Historical heads remain visible but cannot be represented as current evidenced knowledge.

The [migration test](command_test/migration.rs) qualifies migration and restoration from its consistent SQLite backup, including a subsequent evidenced adoption.

## Verification boundary

Lean proves required identity, capability, scope, review and adoption conditions, including positive delegated assessment/publication witnesses.
It does not establish that runtime facts describe the correct credential, grant, source, message prefix or subject.
Differential tests compare generated authority and publication decisions and check review-count boundaries.
The journal model governs task transitions; the publication model and its limits belong to the wiki contract.
Synthetic fixtures do not establish a production human decision or autonomous terminal wake.

The [operating coverage map](<../../../../docs/Operating Coverage.md>) lists the limits of live delivery, main handoff and remote work, and what is still missing.

## Host output

In controller and worker code, raw subprocess output stays on the host that produced it.
No comment, board row, decision or notice carries a child's stdout or stderr or a failure text built from them.
The one declared exception is a watch check, whose single summary line is its published reading.
A check that cannot start or finish is reported in fixed words without its command.

A failure that needs diagnosis becomes a [`HostFailure`](../../../ac-agents/src/host_output.rs) carrying a step named in code, a kind from the installer's closed vocabulary (missing, denied, space, memory, network, other), exit code and host log name.
The log lives in `agent-company/host-output` under an absolute `XDG_STATE_HOME` or `~/.local/state`.

The directory is created 0700 and opened without following a symlink.
The log is written only when that open directory is owned by the user and has no group or other access; otherwise nothing is kept and the text says so.
Each log is written through a 0600 temporary file in that open directory and renamed to a content-derived name, so a repeated failure shares one log.

Only generated log names are listed and the newest two hundred kept; a failure that printed nothing writes none.
The landing runners discard stderr or keep its tail through a `HostFailure`.
A slot's git failure is a `HostFailure`.
The reading for a worker that ended with uncommitted changes gives their count, not a file name.
The [site audit](../host_output/audit_tests.rs) finds each function that reads subprocess output and fails when such a function is new or its code differs from its reviewed entry in `sites.txt`.

The audit covers the reading function, not the data's later path.
It does not see a caller that publishes a value a reviewed function returned, or a read of a host diagnostic file.

## Provider identity

Registered sessions carry a provider kind as an opaque identifier, not an adapter, execution path or authority.
The [provider definition](spec/Provider.lean) generates its syntax predicate, with a proof that agreement on four states and every byte suffices for the UTF-8 fold and length bound.
The commander may register an unknown syntactically valid kind; registration does not enable delivery or prove a provider is running.
Delivery types to whichever pane overlord reports as running the registered provider session; the kind is shown and decides nothing there.

Schema 7 preserves existing session and request rows while preventing older controllers and snapshot readers from opening the upgraded journal.
Older standalone key tooling is not protected by that schema gate.
Rollback to an older release and backup requires preservation and reconciliation of later work.

## Standing conditions

The local installer owns a persistent **Workspace upgrade** condition while `runtime/upgrade-pending` exists or cannot be read, with no interval, expiry or duty occurrence.
The [upgrade procedure](../../../../docs/Landing.md#installation-and-recovery) owns recovery.
The controller also computes one **Terminal server on HOST** condition per machine whose fresh
`worker-local-overlord.json` or `worker-peers-overlord.json` reading differs from that machine's
installed vendor source (`attention`) or is old, refresh-failed, unreadable or expired (`unknown`,
`stale` when expired); matching machines emit no condition. The [Worker Contract](../../../ac-worker/src/worker/Worker Contract.md#terminal-server-source) owns the reading files.
`observe` replaces the authenticated identity's readings.
Only a registered identity reports, so the commander credential cannot, and an identity changes only its own.
A reading is present state replaced by the next report, not [evidence](<../../../../docs/Company Vocabulary.yaml>), which is a retained observation of one revision.

A report carries `valid_seconds` and optional `unknown_seconds` (1 to 86400), at most fifty distinct one-line subjects of at most 120 characters, levels `ok`/`attention`/`unknown`, and summaries of at most 300 characters.
`since` moves only on level change, `observed_at` and summary every report, and absent subjects are removed.

`own_report_sequence` counts the latest committed observe even after retracting all, null before the first.
Optional `edit_reading` names reporter, sequence and present for one subject and applies the rules to the whole set in one transaction, while absence or null is full replacement.

Passing through `unknown` restarts `since`, while a stale row resuming at the same level keeps its earlier time.
Ended occurrences are only counted and reports are never pruned.

A row past validity, with unreadable time or more than two seconds ahead, reads `unknown` with `stale` and `reported` level until a new report.
A report writes no comment, changes no coverage or route, grants no authority, creates no delivery and names no owner or command.

`ac workspace watch ENDPOINT CREDENTIAL_FILE CHECKS.json [--once]` reports exit 0 as `ok`, 1 as `attention`, and other status, failure to start or over ten seconds as `unknown`.
It uses the first non-empty output line cut to the summary limit.

Checks run in an own process group ended at ten seconds with anything holding output, discarding over one mebibyte.
The reporter reports changes, unknown past `unknown_seconds` without a listed occurrence, and early enough for a full round.
Interval is 1 to 3600 seconds and validity at least twice interval plus ten seconds per check.

It validates subjects before its first round, retries reports lost to unreachable or uncertain controllers, and stops on refusal.
Checks are trusted host configuration run with reporter privileges and must only read, with host-specific values in the checks file rather than this repository.

`retract` removes only the reporter's named subjects (at most fifty, one transaction), keeps other readings' times and treats missing subjects as harmless retries.
It ends the occurrence in the settling pass, and removing a silent reporter's last row ends its outage.
Optional `report_sequence` must match the latest committed observe in the removal transaction or the request is refused.
Absence or null is unconditional, and older servers refuse the field so drain old workers first.

`end_reporter` lets a whole-workspace `manage` session end a stopped reporter.
It names `reporter`, latest `observe` `report_sequence` and `observed_at` copied together from one condition in `show`, with a one-line reason saying who decided and where.
One transaction requires matching sequence, at least one reading and that same time everywhere.
It then removes only that reporter's readings and settles it absent, ending occurrences and outage before posts, while other sources keep even identical subjects.

Nothing is inferred from age, name or summary.
A later report stands anew, a refused ending is not stored, and a stored ending replays its receipt.
The request names no conversation, so only a company-scoped `manage` grant or commission passes.
Retracted worker rows stay unknown past validity, old rows clear by manual empty observe, and sweep eligibility requires ending with the emitting claim's stamp.

### Occurrences

An occurrence is one stretch in which a standing condition needs someone; the [design](<../../../../docs/design/Duty Run.md>) records the choice.
[Duty.lean](../../../ac-threads/src/threads/duty/spec/Duty.lean) defines it.
It begins when an unattended condition is at attention or unknown longer than its `unknown_seconds` (900 default).
It ends after `settle_seconds` of fine reports (300 default, 0 to 86400) or when no longer reported.

A silent reporter neither begins nor ends a condition occurrence, and silence does not count toward unknown time, measured from later of `since` and return.
An occurrence beginning at attention keeps the row's `since`.
A reporter outage begins when every report is past validity longer than its `unknown_seconds` and ends after `settle_seconds` back or with no rows.
One outage covers all its conditions, and returning short of settle continues it without a second post.

The controller applies rules in `observe` and once a second.
It skips while data version is unchanged near an age limit or with nothing pending in delivery.
Ages are whole seconds and unreadable times count zero.
Ended occurrences older than 35 days or beyond 2,000 newest are removed.
Summaries lose Unicode format characters and line/paragraph separators at reporter and controller, and subjects containing them are refused.

For a condition occurrence the controller tells nobody.
The `observe` receipt lists open occurrences with key and told state.
For untold or missing-listener ones it adds main, main's conversation and, only for sessions with their own conversation, their IDs and earliest one.
`ac workspace watch` uses that and its checks file.
`owner` counts only if it is registered, is not main and has a conversation whose target is that session and that is still routed to it.
A session without one is treated as gone, because the workspace records no end of a session.
The reporter sends one ordinary comment to that owner, or the occurrence waits on the board unless `"notify_main_if_unowned": true` sends to main while attention or unknown.

An open untold MCP occurrence with a missing listener may get one extra diagnostic per distinct fixed MCP fault, deduplicated by stable key and persisted comment.
Main's conversation is the main-targeted, main-role conversation the commander wrote to most recently, ties by later creation, never moved by others.
The snapshot names it `main_conversation`, and a [hold](<../../../ac-delivery/src/delivery/Delivery Contract.md>) there batches automated outage posts.

The comment states what the condition reads, that it is observation not instruction, and quotes the summary as data.
Its request key is `duty-occurrence-`, the occurrence's number, a hyphen and the author's name, and `duty-` keys are reserved unless the actor's own post key.
An occurrence without destination stays on the board.
HTTP status decides refusal; a continuous reporter drops refusals but keeps uncertain posts with original key and body even if the reply says rejected.

For an outage only the controller speaks.
It posts one comment per outage into main's conversation as `controller`, an unregistrable identity with no credential, in the transaction finding it or the first later one with a main conversation.
It names reporter, last report and condition count with key ending `controller`; an existing other-author key records the outage as waiting and never writes it.
An outage ending before any main conversation is counted only, and a reporter returning before the clock notices is still told because its report settles silence first.

The snapshot puts open occurrences as `occurrence` or outages beside silent reporter rows with `kind`, `cause`, `began_at`, `told` conversation, `placement` (`owner`, `main`, `waiting`) and `state`.
It uses `no owner · raised to main` and `nobody notified · waiting`.
`occurrences` counts last seven days apart from `outages`, with ownerless as `told_main` plus `untold`.

The formal [Duty.tla](../../../ac-threads/src/threads/duty/spec/Duty.tla) and [Outage.tla](../../../ac-threads/src/threads/duty/spec/Outage.tla) models check at most one initial post per occurrence, reordered or lost reports, repeat requests, restarts, and main ending by sequence without removing newer reports.
Fixed follow-ups and partial retract selection are outside them.
The round interval may be one second because rounds report only on change, validity covers two rounds plus ten seconds per check, and checks run serially.

Known open limits: a delayed report follows the late level, possibly ending or falsely opening an occurrence.
Two reporters on one credential overwrite each other.
Any registered identity can comment anywhere under its name; only the current main can mark a `handover` note.

## Upgrade

`ac workspace upgrade STORE SETTINGS_FILE ASSETS_DIR REVISION` installs the running executable and assets as a release and is the tracked way to change the installed revision.
It writes the installed executable's vendor source hash to `overlord-source` only when it stages that release's executable for the terminal-server standing reading; a reused release keeps its own stamp or reads unknown.
In `./install.sh` the context hook build runs alone, because it selects a local generation and may run Cargo cleanup.

It stops the active `agent-company-*` user units before touching the store.
It copies every store entry except `backups`, `runtime`, `evidence` and `sources` to a new backup with the previous release and settings file.
It rewrites `ASSETS` and `AC_ASSETS`, replaces `runtime/current` by rename and starts the same units.
Where [`ac worker install-pi`](<../../../ac-worker/src/worker/Worker Contract.md#pi-and-opengateway>) has left its ownership manifest, the restarted upgrade also refreshes those Pi files, in the Pi directory that command would use in the upgrade's own environment; elsewhere it does nothing.
It runs no `pi`, whose version is checked when a Pi worker starts, and it refuses a held Pi install lock instead of waiting for it.
A locally edited file is kept, and one found before writing starts leaves the others unchanged too.
Any refusal is printed to the install log without failing the upgrade.
A unit that is not active after the waiting period fails the command with the backup and previous release named, and nothing is removed.

After success it keeps this release and the one it replaced, and the three newest backups it made; backups with other names are left alone.
It does not restore: rolling back is a manual restore of the copied entries and of the previous release.
