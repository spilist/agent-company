---
profile: design
---

ac carries its own terminal layer: a connector process per session that reads a tmux screen, a Codex app-server client, their systemd units and a machine file browser.
[Overlord](https://github.com/corca-ai/overlord) already is that layer: one daemon per host that detects agents in tmux panes, reads their state from the providers' own files, types into panes, and serves the live terminal, files and push.
The commander decided on 2026-12-09 that ac uses it: "corca-ai/overlord -> the multiplexer we talked about in the initial plan. We will use this too ... it is the key of our plan. There will be a lot of code to delete inside ours."
The same day they settled three points: Linux support is added to overlord, the Codex native queue delivery in ac is removed, and overlord may be changed, "open the pull request, but use it without waiting for it to be merged".
Earlier standing direction still binds: the real environment is CLIs open in tmux with messages typed into them, ac records what it sends because logs cannot tell its input from a person's, and ac is extremely efficient, less but better.
The original statements are in conversation `036fee75-d4c8-4406-a018-c8bf51aee459`, events `d1c25c6a-e668-43b8-866f-2a9d28448465`, `6b74c552-5fb0-43b0-a468-6ab0abdbee09` and `94da8d66-9495-4e92-bf47-6c7471b4b522`.
The consumers are the commander, who gets one place to watch and type into agents, and every session that receives workspace input.
This note fixes the boundary, the integration, what is deleted and the order of work; it implements nothing.

## Existing practice

### ac today

`ac workspace delivery pane` runs once per session under `agent-company-pane@NAME`, classifies a styled `capture-pane` by prompt glyphs and marker phrases, pastes one line and presses Enter (`crates/ac-cli/src/workspace/delivery/pane.rs`, 456 lines).
`ac workspace delivery watch` does the same through the Codex app-server socket under `agent-company-delivery@SESSION` (`delivery/native.rs`, 145 lines, the only user of `tungstenite`).
Each connector polls the controller every two seconds with its session's credential, whether or not anything is pending.
The pane is an operator assertion: "nothing verifies that the CLI in it is the registered session" ([operations guide](<../../web/Workspace.md#connect-a-cli-open-in-a-terminal>)).
The controller side, which decides what is due, records uncertainty before a send and takes receipts, is generated from [`Delivery.lean`](../../crates/ac-cli/src/journal/spec/Delivery.lean) and checked by [`Delivery.tla`](../../crates/ac-cli/src/journal/spec/Delivery.tla).

### Overlord

Read at `corca-ai/overlord` commit `e7654c2`, eight commits by one author, MIT, a macOS-only binary crate with no library target; nothing was run, and no daemon answers on this host yet.

- `GET /api/sessions` returns `host`, `now` and one entry per pane with `pane`, `agent`, `pid`, `started`, `cwd`, `state` (`idle`, `working`, `needs_you`, or `running` when unknown), `state_approx`, `state_source`, `pending_questions`, `latest_request` and `session_id` (`src/daemon/scan.rs:196-246`).
- `session_id` is the provider's own identity: Claude Code's `sessionId` from `~/.claude/sessions/<pid>.json`, accepted only when pid and process birth time match (`src/file_state/sessions.rs:89-111`), and Codex's thread id from the rollout the process holds open; a Codex pane known only by its title has none (`src/file_state/codex.rs:38-46`).
- `POST /api/keys` takes `pane`, `text`, `submit`, `raw`, `key` and `id`; it pastes with bracketed paste, sleeps 150 ms and sends Enter without looking at the screen (`src/daemon/input.rs:50-66`).
- `id` is remembered in memory for the last 256 requests; a repeat returns `{"ok":true}` without typing and without saying it was a repeat, and the memory is lost when the daemon restarts (`input.rs:81-104`).
- Access: the `Host` header must be in the allowed set, a request with no `Origin` and no `Sec-Fetch-Site` passes, and every POST needs the header `X-Overlord` (`src/daemon/routes.rs:90-110`, `http_util.rs:87-90`).
  The allowed hosts are `127.0.0.1`, `localhost` and `[::1]` at the listen port plus the host part of every `--peer` URL (`src/daemon/mod.rs:63-93`), so a loopback client needs no credential and a peer is reached as `https://NAME.TAILNET.ts.net:7377` with that name as `Host`.
- There is no login; the tailnet is the boundary ([its security policy](https://github.com/corca-ai/overlord/blob/main/SECURITY.md)).
- The page route `/t/<host>/<pane>` opens one terminal (`web/src/route.ts:36-46`).
- Files are scoped to a pane's working directory, served by extension up to 16 MiB with no `Range`, hide dot-paths outside that directory for source types, and can be written (`src/files.rs`, `src/daemon/files_api.rs`).
- Not found in its source: any reading of the input box, so a person's unsent draft is invisible to it; any guard on `/api/keys` by state or session; an API version.

Taken from it: everything on the left of the boundary below.
Not taken: its files as a replacement for ac's machine files until the gaps under [deletion](#deletion-list) are judged.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| The controller is a loopback HTTP client of the local overlord daemon | One small client replaces both connectors and their units, identity comes from the provider's files instead of an operator's assertion, the commander's terminal and ac's typing go through one typist, and a second host costs a URL. Costs a second daemon per host and an API that can change under us. | `ureq` is already a dependency; `check_access` admits a request without `Origin`; `/api/sessions` carries `session_id`. |
| Link overlord as a crate | No daemon to supervise and no HTTP. Overlord has no library target, its modules are private to a binary that owns global state and a `tiny_http` server, and the commander would still run the daemon for the page, so two copies would type into the same panes. | `Cargo.toml` declares no `[lib]`; `src/main.rs` declares every module privately and `src/daemon/mod.rs` builds `Http` around the server. |
| Vendor the detection and tmux modules into ac | No runtime dependency. Copies about 3,200 lines that ac would then own, against "a greater share of open source", and forks from the daemon the commander looks at. | `src/file_state`, `src/procs.rs`, `src/tmux.rs` and `src/questions.rs` are 3,195 lines at `e7654c2`. |
| ac keeps driving tmux itself | Nothing new to install. Keeps a connector and a unit per session, screen-scraped state for two engines only, an asserted pane, and leaves SSH delivery, other engines, the terminal page and push for ac to build. | The roadmap lists SSH delivery, OpenCode and Muse screens and terminal integration as open work. |

## Smaller alternative

Considered: keep `delivery/pane.rs` for typing, delete only the Codex native connector, and link to overlord from the page for viewing.
It deletes 145 lines and one unit and needs no upstream change.
Dropped because two programs would then judge pane state and type into the same input box by different rules, the per-session units and the asserted pane stay, and the commander named overlord the key of the plan and not a viewer beside it.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| The availability of a receiver from what overlord reports: reachable, compatible API version, exactly one pane whose `session_id` and `agent` equal the registered provider session and engine, `state`, `pending_questions` and the input box check; only all-clear is idle, a question or `needs_you` is question, `working` or a draft is busy, everything else unavailable; this replaces the `Availability` a connector reports in `Delivery.lean` | Lean | | |
| The identity guard of `begin` and `submit` is that same match at the moment of the claim, no longer the caller's credential; `receive` keeps the session's credential | Lean | | |
| Overlord is asked only while some routed conversation has unblocked unread input, or a relief or the page asks | Lean | | |
| A receiver runs, for the relief designed on branch `work/relieve`, when the controller's observation within ten seconds shows the session as one matching pane | Lean | | |
| Phases, `blocks`, `due`, `shown`, `note` and the one-shot claim stay as `Delivery.lean` has them | Lean | | |
| Controller stop between the committed claim, the POST and the acceptance observation never produces a second POST; a late acceptance never undoes a receipt; `Delivery.tla` holds this already, with `permit` now the controller's | TLA+ | | |
| Acceptance is observed when `latest_request` of the matched pane starts with the notice and the delivery id | Handwritten | It is a prefix match on text the provider has wrapped and overlord has cut to 240 characters. | The mention tests in `delivery/mention/tests.rs` gain overlord's normalized form. |
| The HTTP boundary: the two requests, their time limits, and mapping a refused, failed or late answer to an observation or an uncertain attempt | Handwritten | The proofs start from declared facts; sockets and time limits are outside the model. | One process test against a stand-in overlord, listed under acceptance. |

## Recommendation

Adopt the first option, with our branch of overlord pinned by commit.

### Boundary

| Responsibility | Owner | What ac reads or sends | Overlord down or late |
|---|---|---|---|
| Panes, agent detection and state, pending questions, live terminal, typing mechanics, files and diff and editor, push, quotas, multi-host view | overlord | | |
| Conversations and preserved originals, authority, journal, board, duty | ac | nothing | unaffected |
| When to deliver: due, holds, ordering, batches | ac | nothing; decided from the store as today | unaffected |
| Whether a receiver can take input now | ac decides, overlord observes | `GET /api/sessions`: `sessions[].pane`, `agent`, `state`, `state_approx`, `pending_questions`, `session_id`; then the input box check proposed below for the one pane | No answer in 2 s is an unavailable observation; nothing is claimed, the input stays pending with that reason, and a standing condition `overlord` turns unknown on the board. |
| The record of what ac sent | ac | The attempt row is written as uncertain, with host, pane, pid and provider session, before any request; the typed line starts with the notice and the delivery id | unaffected; the record precedes the send |
| The send | ac asks, overlord types | `POST /api/keys` with `X-Overlord: 1` and `{"pane","text","submit":true,"id":DELIVERY}` plus the guard proposed below | No answer in 10 s, a dropped connection or any non-refusal error leaves the attempt uncertain and it is never sent again; a 4xx refusal that names its guard is recorded as the problem and is also not sent again. |
| Provider acceptance | ac | `latest_request` of the same pane on later reads of `/api/sessions` | Never observed means the attempt stays uncertain until the receiver's receipt, which already reconciles a lost submission. |
| Receipt | ac | nothing; the receiver runs `ac workspace delivery read` and `received` with its own credential as today | unaffected |
| Who holds main, and that it can hear | ac | the same observation as availability | Relief is refused as today's missing unit would refuse it. |

### Integration

The controller holds one setting, `AC_OVERLORD=http://127.0.0.1:7378`; without it nothing is delivered and pending input says so.
It calls only its local daemon at first.
For another host it calls that host's daemon directly at the URL the local daemon lists in `GET /api/peers`, because overlord has no proxy between daemons and the browser already works that way; that step needs each peer's daemon to be started with its own tailnet name among its `--peer` arguments, which `scripts/install.sh` does for every host in its list.
The loop that claims and sends runs inside the controller, so `poll` and `record` stop being HTTP operations, the per-session connector credential is no longer used for sending, and the reply to a lost claim response has no caller left.

### Session identity

A registered session already stores `provider_session`; overlord reports the same value as `session_id`.
The mapping is that equality plus the engine, resolved on every observation, so host and pane are never configured and may change across restarts.
Zero or several matches are unavailable, with the reason shown.
Registration stays an explicit act, because it creates an identity and a credential under [workspace authority](<Workspace Authority.md>), but its pane step disappears: no env file, no unit, no target.
`ac workspace sessions` may list agents overlord sees that are not registered, with the command that registers each; discovery proposes, a person or an authorized session registers.
A provider that gives a session a new identity leaves its registration unmatched and visible, which is today's rule for an immutable provider identity.
`ac workspace relieve` checks, in place of the units `agent-company-pane@SESSION` and `agent-company-delivery@SESSION` and the connector's report, that the incoming session is observed as one matching pane within ten seconds; its watcher check is unchanged.

### One delivery

1. The store shows unblocked unread input that is due; otherwise overlord is not called.
2. Read `/api/sessions` and match the session; require `idle`, no pending question, and an empty, still input box.
3. Commit the attempt as uncertain with the pane it was matched to.
4. `POST /api/keys` with the delivery id as `id` and the expected session and empty-box guard.
5. On later reads, a `latest_request` that starts with the notice and id records acceptance.
6. The receiver reads the batch and records its receipt, which acknowledges the messages.

What disappears from the model's surroundings: `Availability` as a value a connector reports, the rule that a connector matches its authenticated session, the lost-claim-response replay, and the Codex `turn/start` path with its turn id.
What stays: all six phases and five actions, the blocking and due rules, retry with two assertions, and the bounded model.

### Proposed upstream changes

Each goes to our branch and to a pull request; ac uses the branch.

| Change | Why | Size |
|---|---|---|
| Linux support | Nothing runs here without it. | In progress on `linux-support` by another agent. |
| An input box check: `GET /api/composer?pane=` answering empty, draft, question, busy or unknown from one styled capture read twice, and `guard` on `/api/keys` that repeats it under the input lock, checks `expect_session_id`, refuses a pane in copy mode, and presses Enter only once the text is on the input line | Overlord cannot see a draft and presses Enter blind; ac's qualification found both matter. It moves `classify` and `submit` of `pane.rs` upstream, where every engine's screen is already known. | About 250 lines and the 64-line test moved with it. |
| `/api/keys` answers `"duplicate":true` for a repeated `id` | A repeat is otherwise indistinguishable from a send. | About 5 lines. |
| `api` version number in `/api/sessions` | ac refuses to deliver on a mismatch instead of misreading fields. | About 10 lines. |

Not proposed: a per-delivery acknowledgement, because the transcript prefix and the receiver's receipt cover it; reopen if attempts stay uncertain because a person typed right after a delivery.
Not proposed: authentication in overlord, because every agent on a host runs as the same user and can already run `tmux send-keys`.

### Deletion list

Line counts are `wc -l` at `e3a6812`.

| What goes | Category | Lines |
|---|---|---|
| `delivery/pane.rs` except `run` and `finish` (lines 36-120, moved beside their remaining user `watch.rs`) | rust | 371 |
| `delivery/native.rs`, and `tungstenite` from `Cargo.toml` | rust | 145 |
| `delivery/client.rs` lines 102-162, 164-177, 188-241, 246-277 and the `watch` and `pane` help | rust | 176 |
| `deploy/agent-company-delivery@.service`, `deploy/agent-company-pane@.service` | deploy | 31 |
| `delivery/pane/tests.rs` | rust-test | 64 |
| `command_test/delivery.rs` lines 247-446 (native protocol) and 472-550 (pane through stand-in `ssh` and `tmux`) | rust-test | 279 |
| `web/Workspace.md` lines 52-100, and `Delivery Contract.md` lines 14-25, 48-64 and 98 | docs | 79 |
| `Delivery.lean`, `Delivery.tla` | lean, tla | 0 |

No unit installer exists in ac; `upgrade.rs` stops and starts whatever `agent-company-*` units are active and needs no change.
New code: the overlord client and the controller loop, about 180 lines of Rust; one process test, about 120; the availability rule, about 25 of Lean; about 30 of docs.
Verified totals: rust −692, rust-test −343, deploy −31, docs −79, lean 0, tla 0, web 0; about −1,145 removed and 355 added, net about −790.
The larger gain is work ac no longer has to write: SSH delivery, screens for other engines, the terminal page and push.

Unverified, and not counted: replacing machine files.
Overlord's files need a pane, serve no video or audio and no `Range`, stop at 16 MiB, hide dot-paths such as the store's `evidence` folder for source types, and allow writing; ac's are read-only, rooted at configured exposures and stream with `Range`.
If the commander accepts those differences, these go: `workspace/files/` without tests 1,520 (rust), `files/tests.rs`, `files/model_tests.rs` and `command_test/files_http.rs` 794 (rust-test), `MachineFiles.lean` 209 and its part of `Main.lean` (lean), `FilePane.svelte`, `files.ts` and `FileLink.svelte` 283 with `files.spec.ts` and `files-fixture.ts` 289 (web), and `Files Contract.md` 67 with `web/Workspace.md` lines 200-234 (docs), about 3,200 lines.

### Page

The ac page keeps conversations, boards, conditions, delivery status and the reason input is waiting.
Each session and each attempt gains one link, `https://HOST.TAILNET.ts.net:7377/t/<host>/<pane>`, built from the observed host and pane; ac draws no terminal.
The commander uses two origins on the same machine name, ac on 443 and overlord on 7377.
One origin was considered and dropped: overlord's origin can type into agents, and ac's page renders text written by agents, so the two must not share one.
For the same reason ac's origin is never added to overlord's peers, and overlord refuses to be framed.

### Order of work

1. Linux port first: on this host `overlord scan` lists a Claude Code and a Codex pane, `/api/sessions` gives each a `session_id` equal to the provider's own file, and `state` follows a turn from idle to working and back.
2. Prove the path by hand, with no ac code: read `/api/sessions`, start a throwaway CLI in its own pane, send one line with an `id` through `/api/keys`, and see it in `latest_request`; record it under `docs/design/qualification/`.
3. Add the three upstream changes to our branch, open the pull requests, pin the commit.
4. One ac change: client, controller loop, availability rule, and every verified deletion above; it removes more than it adds.
5. Switch the relief check to the observation.
6. Migrate the installed workspace by the runbook below.
7. Add the terminal links to the page.
8. Decide machine files from the commander's answer, then other hosts through `/api/peers`.

Runbook outline for step 6:

1. Install overlord as a user service listening on `127.0.0.1:7378` and expose it with `tailscale serve --https=7377`.
2. Main is today a Codex app-server session with no pane, so first relieve it to a session open in a tmux pane.
3. List attempts that are uncertain or submitted and resolve or leave each one recorded; none is resent.
4. Stop and disable every `agent-company-delivery@*` and `agent-company-pane@*` unit and confirm none is active, so the old senders are quiet before the new one starts.
5. Upgrade ac with `AC_OVERLORD` set, then deliver one message to a throwaway session and read its receipt.
6. Remove the unit files and the `~/.config/agent-company/delivery/*.env` files.
7. Rollback is the previous release with the units re-enabled; an uncertain attempt is not replayed in either direction.

### Risks

- Overlord is eight commits by one author; the API can change without notice, so ac pins a commit, reads the `api` number, and on a mismatch delivers nothing and says why.
- Our branch can drift from upstream if the input box guard is not merged; the cost is a rebase of about 300 lines at each upgrade.
- Overlord authenticates nobody, and its page can type into and edit files of any pane for anyone on the tailnet; ac's authority is unaffected because it rests on ac's records and credentials, but a tailnet member can act as any agent's keyboard.
- The controller now types for every session, so a controller fault can reach every pane; the guard by expected session narrows it to the registered one.
- A provider session id that changes on clear or resume unregisters a receiver silently for the provider; ac shows it as unmatched.

The assumption most likely to change this choice is that overlord on Linux reports `session_id` and idle for Claude Code and Codex as dependably as it does on macOS; if Codex panes are often known only by title, the mapping falls back to an asserted pane and the identity gain is lost, though the deletions still hold.

This design follows [company and conversations](<../adr/Company and Conversations.md>) and replaces the adapter half of [workspace delivery](<Workspace Delivery.md>); the [delivery class](<Delivery Class.md>), the [duty run](<Duty Run.md>) and the boundaries of the [interactive runtime migration](<Interactive Runtime Migration.md>) stand.

## Acceptance

After step 4, in `make verify`:

- The differential test compares the generated availability rule with the Lean evaluator over every combination of its facts.
- One process test with a stand-in overlord: a draft claims nothing and sends no POST; an idle matched pane gets exactly one POST carrying `X-Overlord` and the delivery id; an answer later than the limit leaves the attempt uncertain and a restarted controller sends nothing more; a stopped stand-in leaves input pending with the reason; the same session id on two panes is unavailable.
- TLC checks `Delivery.tla` unchanged.
- `git grep -n '"tmux"' crates/ac-cli/src` and `git grep -n tungstenite crates/ac-cli` print nothing, and `ls deploy` shows no pane or delivery unit.
- `git diff --shortstat` for that change shows more deletions than insertions.

After step 6, on the installed host: `systemctl --user list-units 'agent-company-pane@*' 'agent-company-delivery@*'` lists nothing, and one delivery to a throwaway session reads as received on the page with a link that opens its terminal.
