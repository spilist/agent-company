---
profile: design
---

ac carries its own terminal layer: a connector process per session that reads a tmux screen, a Codex app-server client, their systemd units, a receipt protocol around them, and a machine file browser.
[Overlord](https://github.com/corca-ai/overlord) already detects agents in tmux panes, reads their state from the providers' own files, types into panes, and serves the live terminal, files and push.
The commander decided on 2026-12-09 that ac uses it: "corca-ai/overlord -> the multiplexer we talked about in the initial plan. We will use this too ... it is the key of our plan. There will be a lot of code to delete inside ours."
The same day they settled that Linux support is added to overlord, that the Codex native queue delivery in ac is removed, and that overlord may be changed: "open the pull request, but use it without waiting for it to be merged".
Earlier direction still binds: the real environment is CLIs open in tmux with messages typed into them, ac records what it sends because logs cannot tell its input from a person's, main's first duty is conversation with the commander, and ac is extremely efficient, less but better.
The statements are in conversation `036fee75-d4c8-4406-a018-c8bf51aee459`, events `d1c25c6a-e668-43b8-866f-2a9d28448465`, `6b74c552-5fb0-43b0-a468-6ab0abdbee09` and `94da8d66-9495-4e92-bf47-6c7471b4b522`.
The consumers are the commander, who gets one place to watch and type into agents, and every session that receives workspace input.
This note fixes the boundary, a smaller delivery, what is deleted and the order of work; it implements nothing, and its [review record](<reviews/Overlord Adoption.md>) holds the findings that reshaped it.

## Existing practice

### ac today

`ac workspace delivery pane` runs once per session under `agent-company-pane@NAME`, classifies a styled `capture-pane`, pastes one line and presses Enter (`crates/ac-cli/src/workspace/delivery/pane.rs`, 456 lines).
`ac workspace delivery watch` does the same through the Codex app-server socket under `agent-company-delivery@SESSION` (`delivery/native.rs`, 145 lines, the only user of `tungstenite`).
Each connector polls every two seconds with its session's credential, and the pane is an operator's assertion.
The typed line carries no message: it names a read command with the receiver's credential path, and the receiver then runs `delivery read` and `delivery received`.
Around that sit six phases, a blocking rule, and a retry that needs manage authority and two recovery assertions ([`Delivery.lean`](../../crates/ac-cli/src/journal/spec/Delivery.lean), [`Delivery.tla`](../../crates/ac-cli/src/journal/spec/Delivery.tla)).
The installed store holds 24 attempts since 2026-12-05: 23 received, 1 stale, none uncertain, none retried.
An unresolved attempt already has two exits without retry: reassignment gives the conversation a new generation (`workspace/threads.rs:129`, `lifecycle.rs:131`), and a separate acknowledgement clears `blocks`.

### Overlord

Read from source and then qualified by hand on this host on 2026-12-09 at `eb7226a` of our branch `ac`; the branch has since moved to `a4156ab`, where the guards belong to each agent's adapter and the request fields are unchanged; one author, MIT, a binary crate with no `[lib]`.

- `GET /api/sessions` returns `host`, `now` and, per pane, `pane`, `agent`, `pid`, `state` (`idle`, `working`, `needs_you`, or `running` when unknown), `state_approx`, `pending_questions`, `latest_request` and `session_id` (`src/daemon/scan.rs:196-246`); the scan is cached 800 ms (`scan.rs:177`), and without `?watcher=1` a read starts quota collection.
- `session_id` for Claude Code is `sessionId` in `~/.claude/sessions/<pid>.json`; a new CLI is listed with it within about two seconds, and it equals the provider session ac registers (`src/file_state/sessions.rs:68-111`).
- For Codex it is the thread id of the rollout the process itself holds open: null until the first turn, only for a CLI started as `codex --no-daemon`, and certain only while the pane title names the thread (`-c 'tui.terminal_title=["spinner","run-state","thread-id"]'`).
- `codex app-server` is not classified as an agent, and the terminal client attached to one holds no rollout, so such a session is never matched.
- Pending questions are tracked for Codex only; for Claude Code a question is `needs_you`.
- `latest_request` is whitespace-collapsed and cut to 240 characters; it shows a typed text's first line about one second after the request, even when the turn ends before `working` is seen, behind about 27 characters of Claude Code's paste wrapper; text starting with an injected-message tag, and a prompt Claude Code queued during a turn, never appear in it (`src/file_state/parse.rs:69-134`).
- `POST /api/keys` takes `pane`, `text` up to 16 KiB, `submit`, `id`, `expect_session_id` and `expect_idle`; it pastes with bracketed paste, sleeps 150 ms and sends Enter, one request at a time, byte-exact up to at least 12 KiB (`src/daemon/input.rs`).
- A guard that fails answers 409 and types nothing, and ac treats any 409 alike; an `id` seen among the last 256 types nothing again, and a POST without `Origin` no longer holds back pushes.
- Access: `Host` must be loopback at the listen port or a `--peer` host, a POST needs an `X-Overlord` header of any value, and a loopback connection is accepted only from the daemon's own OS user or the proxy's with the configured login (`routes.rs:90-110`, `src/daemon/peer.rs`).
  `/api/keys` also runs tmux prefix commands, `/api/terminal-create` opens a shell, and `/api/file` writes.
- It talks only to the default tmux server; there is no socket option (`src/tmux.rs:38-50`).
- Files: the pane gives only the base for relative names, and absolute and `~/` paths anywhere are served and writable; text and source stop at 2 MiB, images and PDF at 16 MiB, HTML at 32 MiB, with no `Range` and no media types; source types on a dot-path outside the pane's directory are refused unless under a directory in `OVERLORD_FILE_ROOTS` (`src/files.rs`).
- The page route is `/t/<host>/<pane number>` (`web/src/route.ts:36-46`), and the page refuses framing.
- Its installer adds a status line to `~/.claude/settings.json` unless `NO_STATUSLINE=1` and names the host by `hostname -s`, which here differs from the tailnet machine name.
- Claude Code records a multi-line paste as `<pasted_content id="…">` around the text, with tabs turned into four spaces.

### This host

Six provider sessions are registered and two resolve under overlord's rules: `claude-agent-company` (pane `%87`) and `codex-worker` (`%261`), both on the default tmux server.
Main, `conversation-main-b`, does not: it is on the tmux socket `agent-company`, its rollout is held by a `codex app-server`, and its terminal client has neither rollout nor thread id.
Nothing in ac creates that socket; operators started those panes with `tmux -L agent-company` and named it in the unit's `AC_PANE`.
The machine has nine accounts, and the tailnet shows eight nodes under two user identities.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| The controller is a loopback HTTP client of the local overlord daemon, and the typed text is the message | One small client replaces both connectors, their units and the receipt protocol; identity comes from the provider's files; a second host costs a URL. Costs a second daemon per host, an API that can change, and an access check overlord lacks. | `ureq` is already a dependency; a request without `Origin` is admitted; `/api/sessions` carries `session_id`. |
| Link overlord as a crate | No daemon and no HTTP. There is no library target, the modules are private to a binary that owns the server, and the commander would still run the daemon for the page. | `Cargo.toml`, `src/main.rs:1-22`. |
| Vendor its detection and tmux modules | No runtime dependency. Copies about 4,400 lines with their tests that ac would then own, against "a greater share of open source". | `src/file_state`, `src/procs.rs`, `src/tmux.rs`, `src/questions.rs` at `e7654c2`. |
| ac keeps driving tmux itself | Nothing to install. Keeps a connector and unit per session, screen-read state for two engines, an asserted pane, and leaves other engines, the terminal page and push to build. | The roadmap lists those as open work. |

## Smaller alternative

Considered: keep `pane.rs` and the receipt protocol, delete only the Codex native connector, and link to overlord for viewing.
That is step 0 below and is done first, since it needs nothing from overlord.
Stopping there was dropped because two programs would judge pane state by different rules, the per-session units and asserted panes stay, and the commander named overlord the key of the plan.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A receiver is `ready` exactly when overlord answered, exactly one pane has the registered provider session as `session_id`, `state` is `idle` and not approximate, no question is pending, and the input box check passes; this replaces the four-valued `Availability` | Lean | | |
| A send is claimed for a conversation that is due and a session that is ready and has no attempt that is unseen and younger than 30 seconds; hold, due, ordering and batch size stay as they are | Lean | | |
| An attempt has two facts, `sent_at` and `seen_at`; phases, `blocks`, `stale`, invalidation, retry and the conflict rule are removed, and the input label becomes unassigned, waiting, sent or seen | Lean | | |
| `sent_at` and the acknowledgement of the batch for that session commit before the request, and no interleaving of a controller stop, a late answer and an observation sends an attempt twice | TLA+ | | |
| Which messages the typed text holds, their order, the byte limit, the fallback line, quoting of bodies and removal of control characters | Handwritten | It is text assembly for a terminal; the model holds only which messages are selected. | Unit tests of the renderer: a body cannot forge a header or end a bracketed paste, and an oversize message becomes the fallback line. |
| `seen_at` is set when a matched pane's `latest_request` names the delivery id | Handwritten | It is a word match on text a provider wrapped; Lean holds which pane counts, and `SourceOrigin.lean` already proves what such a row means. | The mention tests gain overlord's cut form. |
| The HTTP boundary: two requests, strict parsing of the six fields, time limits, that a 409 undoes the record and that any other failure is an unready observation or an unseen attempt | Handwritten | Sockets and time limits are outside the model. | One process test against a stand-in overlord. |

Asking overlord only while input is pending or an attempt is unseen is one `if` in the loop, not a rule.

## Recommendation

Adopt the first option on our branch of overlord, pinned by commit.
The commander confirmed the simplified delivery in this section: the typed text is the message, an attempt has `sent_at` and `seen_at` only, and nothing is resent.

### Boundary

| Responsibility | Owner | What ac reads or sends | Overlord down or late |
|---|---|---|---|
| Panes, agent detection and state, questions, live terminal, typing mechanics, files and editor, push, quotas, multi-host view | overlord | | |
| Conversations and originals, authority, journal, board, duty; hold, due, ordering, batches | ac | nothing | unaffected |
| Whether a receiver can take input now | ac decides, overlord observes | `GET /api/sessions?watcher=1` every two seconds while input is pending or an attempt is in flight: `pane`, `state`, `state_approx`, `pending_questions`, `session_id`, `latest_request` | No answer in 2 s, or a field that does not parse, is not ready; nothing is recorded as sent, and the conversation shows the reason and overlord's own state word. |
| The record of what ac sent | ac | The attempt with `sent_at`, host, pane and provider session, and the acknowledgement of its messages for that session, commit before the request; the typed text names the delivery id | unaffected |
| The send | ac asks, overlord types | `POST /api/keys` with `X-Overlord` and `{"pane","text","submit":true,"id":DELIVERY,"expect_session_id","expect_idle":true}` | A 409 is "not now": the record is removed and the messages stay pending for the next reading. No answer in 10 s or any other error leaves the attempt sent and not seen; it is never sent again. |
| That the provider took it | ac | `latest_request` naming the id sets `seen_at`; the archive attributes a row naming a recorded delivery to ac with or without it | Never seen stays "sent, not seen" on the page, and the sender or a person posts again. |

A controller stop between the record and the request also reads "sent, not seen"; that is the accepted cost of never typing twice.
There is no receipt by the receiver, no `delivery read`, no batch digest and no credential path in a pane.

### The typed text

The first line is the notice `Agent Company delivery` followed by the delivery id, then the conversation's id and kind, and the count of earlier comments with `ac workspace show` as the way to read them.
Then each selected message, oldest first: a header with actor and time, marked automated when its author is not a person or an agent session, and the body with every line quoted so that a body cannot write a header.
Control characters other than newline and tab are removed, so a body cannot end the paste.
No standing instruction and no earlier comments are included.
A batch is the oldest unread messages that fit 12 KiB, at most fifty; a single message over that is replaced by one line naming its id and `ac workspace show`.
The whole row names a recorded delivery, so the archive never reads it as a person's statement, including the commander's own words inside it.

### Integration and identity

The controller holds `AC_OVERLORD=http://127.0.0.1:7378`; without it nothing is sent and pending input says so.
The loop runs inside the controller, so the connector processes, their credentials for sending, the `/delivery` routes and the request replay table have no caller.
A registered session's `provider_session` equals overlord's `session_id`; it is resolved on every observation, so host and pane are never configured, and ac holds nothing about a particular agent CLI.
Registration stays an explicit act under [workspace authority](<Workspace Authority.md>); its env file, unit and pane target disappear.
The relieve skill reads `delivery.receivers` in place of a unit and connector report.
The commander decided that main becomes the Claude Code pane `claude-agent-company` through `relieve`.
`conversation-main-b`, `delivery-codex`, `conversation-main-a` and `main-codex` are retired as receivers: no conversation is routed to them, their units are removed, and they read as unmatched; a Codex receiver is a direct `codex` in a pane on the default tmux server, as `codex-worker` is.
Agent panes run on the default tmux server, which needs no code; the `agent-company` socket goes with the sessions on it.
`/clear` gives Claude Code a new session id under the same process, while `/compact` and resume keep it; after `/clear` the registered session reads unmatched and its input waits until a session is registered with the new id, because ac does not rebind.

### Before overlord types for ac

| Change to overlord | Needed before | Why | Size |
|---|---|---|---|
| Linux support | anything | Pull request #1. | done |
| Connection check: accept a loopback connection only from the daemon's own OS user or the proxy's, and on the proxy's require `Tailscale-User-Login` to equal a configured login | install on this host | Nine accounts share the machine and the tailnet has two user identities; whoever reaches the port types into agents that run without permission prompts, and so runs commands as the commander's OS user. ac does this for its identity route: `owner` reads `/proc/net/tcp` for the socket's user (`crates/ac-cli/src/workspace/server.rs:157-200`, `AC_IDENTITY_PROXY_UID`). | done |
| `expect_session_id` on `/api/keys` | any delivery | A CLI that exits between the observation and the request would have the text pasted into its shell and Enter run it. | done |
| Input box check, under a per-pane lock and not the global one | step 3, since main is a pane a person types in | A draft glued to ac's batch is archived as ac's words, which breaks the recording rule; overlord is not the only typist, because a tmux client bypasses its lock and its page sends each keystroke as its own request. ac's leftover text after a failed Enter reads as a draft until a person clears it, as today. | done, as `expect_idle` |
| A request without `Origin` does not count as a person present | not blocking | Each delivery would otherwise drop the commander's phone pushes for 12 s on that host. | done |

Without the connection check, the [attested commander speech](<Workspace Authority.md>) stops at whoever can reach main's pane, because that design makes the pane the commander's fallback voice.
Dropped from the first draft: a duplicate-id answer and an API version, because ac sends each id once, parses its fields strictly and pins the installed commit.

### Deletion list

Line counts are `wc -l` at `e3a6812`; "exact" rows are whole files or line ranges, "estimate" rows are what remains after a rewrite.

| What goes | Category | Lines | Confidence |
|---|---|---|---|
| `delivery/pane.rs` except `run` and `finish` (lines 36-120, moved beside `watch.rs`); `delivery/native.rs`; `delivery/client.rs` | rust | 371 + 145 + 327 | exact |
| `delivery/store.rs` 495 to about 270: `apply` replay, `transition`, `evidence`, `change`, `read`, `identity`, `unresolved`, replaced by the claim and a renderer; `delivery/types.rs` 105 to about 45; the two routes in `server.rs` | rust | 225 + 60 + 17 | estimate |
| `delivery/pane/tests.rs`; `command_test/delivery.rs` lines 52-551 | rust-test | 64 + 500 | exact |
| `delivery/model_tests.rs` 142 to about 55 | rust-test | 85 | estimate |
| `Delivery.lean` 233 to about 100; `InputVisibility.lean` 45 to about 25; the delivery evaluators in `Main.lean` | lean | 133 + 20 + 45 | estimate |
| `Delivery.tla` 63 to about 30 | tla | 33 | estimate |
| `Delivery.svelte`, `InputStatus.svelte`, `input-status.ts`; `input-status.spec.ts` | web | 38 + 60 | estimate |
| `deploy/agent-company-delivery@.service`, `deploy/agent-company-pane@.service` | deploy | 31 | exact |
| `web/Workspace.md` lines 52-100; `Delivery Contract.md` 104 to about 35 | docs | 49 + 69 | estimate |

Totals: rust −1,145, rust-test −649, lean −198, tla −33, web −98, deploy −31, docs −118, together about −2,270.
Added: client and loop about 110, schema change 15, one process test and renderer tests about 150, docs about 40; net about −1,950.
Generated files shrink by about 440 more (`delivery/generated.rs` 331, `DeliveryRules.tla` 158) and are not counted.
Kept: record before send, hold and due, `mention.rs` with `SourceOrigin.lean`, and `finish` for `watch.rs`.
`upgrade.rs` handles whatever `agent-company-*` units are active and needs no change.

Machine files were step 4 and are deleted with no remnant, measured against `59b990c`: rust −1,378, rust-test −744, lean −177, generated −251, web −314 beside 294 lines of browser tests, and docs −548 with the feature's specification, qualification, reviews and evidence indexes.
No table or stored setting served files, so the schema is unchanged, and `AC_FILES_CONFIG` with its JSON file is simply unread.
The installed store, counted read-only in review, holds 206 references: 130 absolute paths, 29 HTTP(S) and 47 relative or other; 118 of the paths are under the store's `evidence` folder (82 `.json`, 17 `.log`, 15 `.md`, 4 `.png`) and 12 under a checkout.
Overlord addresses a file without a pane as `/f/<host>?file=<absolute path>[&line=N]` (our branch at `b43c92c`, upstream pull request #21), so the page links a reference that is an absolute path, with an optional `:LINE`, to that address in a new tab and leaves every other reference as text.
The controller holds `AC_OVERLORD_PAGE`, the browser origin of overlord's page, and learns the host name from `self` in `GET /api/peers`; without the setting or an answer every path is text, and ac reads nothing else from a path and never looks at the filesystem.
The 99 `.json` and `.log` files on a dot-path open only when `OVERLORD_FILE_ROOTS` in the overlord unit lists the store's `evidence` folder; `Range` and media are lost, and the stored references have none.

### Page

The ac page keeps conversations, boards, conditions and each conversation's delivery line: waiting with overlord's state word, sent, or seen.
Each session gains a link `https://HOST.TAILNET.ts.net:7377/t/<host>/<pane number>`; ac draws no terminal.
The commander uses two origins, ac on 443 and overlord on 7377; this is settled, because overlord's origin can type into agents and ac's page renders text agents wrote.
Links only was reopened by his message `3069c85c` on 2026-12-15: the board now frames overlord's screen for one terminal, `/embed/t/HOST/PANE`, which overlord lets only `OVERLORD_BOARD`'s origin frame, while its other pages keep refusing frames and ac's page still holds no overlord authority ([the terminal inside the page](<../../web/Workspace.md#the-terminal-inside-the-page>)).

### Order of work

| Step | What | Expected lines |
|---|---|---|
| 0 | Now, without overlord: relieve main to the Claude Code pane, then delete `native.rs`, the Codex arms of `client.rs`, its unit, `command_test/delivery.rs` lines 247-446, `tungstenite` and its guide section | about −400 |
| 1 | Delete the never-used retry path: `Retry`, its evidence, the `retryable` phase and the conflict rule, in Rust, Lean, TLA+, page and tests; reassignment and separate acknowledgement remain as exits | about −200 |
| 2 | Connection check, `expect_session_id` and the input box check on our overlord branch, installed with `NO_STATUSLINE=1` and the tailnet machine name, then qualified by hand on a throwaway pane | done on 2026-12-09 |
| 3 | One ac change to the overlord client with the simplified delivery; the pane units are stopped and disabled before the upgrade | about −900 measured |
| 4 | Machine files deleted; a stored absolute path links to overlord | about −4,200 measured |
| 5 | Other hosts through `/api/peers`, only where the connection check is installed | about +30 |

Rollback of steps 0 and 1 is the previous release with its units; step 3 changes the store one-way, so its rollback is the backup taken by the upgrade, which loses what was recorded since, and its soft rollback is unsetting `AC_OVERLORD`.

### Risks and questions

- Overlord is young and has one author; ac pins a commit, parses strictly and treats a parse failure as not ready.
- Our branch drifts if the connection and input box checks are not merged; the cost is a rebase of about 300 lines.
- The controller types for every session, so its fault reaches every registered pane; `expect_session_id` keeps it to those.
- Typed messages put other agents' words in the input box; quoting and the automated mark are what keep them from reading as the commander's.

Questions only the commander can answer:

1. Is every tailnet node and user yours? There are two user identities over eight nodes; the connection check is recommended either way.
2. May overlord's installer edit `~/.claude/settings.json` for its quota status line? The default here is no.

Settled: the typed text is the message, two origins, main as the Claude Code pane, and our branch in corca-ai/overlord pinned by commit.
The assumption most likely to change this choice is that a provider's session id is stable enough to address a session by; if it changes often, ac falls back to an asserted pane, and the deletions still hold.

This design follows [company and conversations](<../adr/Company and Conversations.md>) and replaces the adapter half and the receipt protocol of [workspace delivery](<Workspace Delivery.md>); the [delivery class](<Delivery Class.md>), the [duty run](<Duty Run.md>) and the boundaries of the [interactive runtime migration](<Interactive Runtime Migration.md>) stand.

## Acceptance

After step 3, in `make verify`:

- The differential test compares the generated `ready` and claim rules with the Lean evaluator over every combination of their facts.
- TLC checks the reduced `Delivery.tla`, and variants that send before they record, undo without an answer or share a session must fail.
- Process tests with a stand-in overlord: a pane that is not ready gets no POST; a ready one gets exactly one, carrying `X-Overlord`, the delivery id and the expected session; a refusal leaves the input pending; a failed answer leaves the attempt sent and not seen and a restarted controller sends nothing more; a second batch for the same session waits until the first is seen or 30 seconds pass; a stand-in that does not answer leaves input pending with the reason; one session id on two panes is not ready.
- `git grep -n '"tmux"' crates/ac-cli/src`, `git grep -n tungstenite crates/ac-cli` and `git grep -n 'delivery read' crates web` print nothing, and `ls deploy` shows no pane or delivery unit.
- `git diff --shortstat` of steps 0, 1, 3 and 4 each shows more deletions than insertions.

On the installed host after step 3: `systemctl --user list-units 'agent-company-pane@*' 'agent-company-delivery@*'` lists nothing, a request to overlord's port from another OS user is refused, and one delivery to a throwaway session reads as seen on the page with a link that opens its terminal.
