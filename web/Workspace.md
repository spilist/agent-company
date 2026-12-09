The live SvelteKit workspace connects the commander and delegated sessions to requests, target conversations, independent evidence, technical assessments and adopted knowledge.
Its [workspace contract](<../crates/ac-cli/src/workspace/Workspace Contract.md>) owns persistence, authority, session pickup and recovery semantics.

## Run locally

Build with the repository's pinned toolchain:

```sh
make workspace-view
make install
ac workspace serve "$STORE" "$PWD/web/dist/workspace" 127.0.0.1:4817 http://127.0.0.1:4817
```

Open `http://127.0.0.1:4817/agent-company/` and enter the value printed by `ac workspace key "$STORE"`.
Register an existing session with the commander credential before routing work to it; an unassigned request can be created first.
The browser keeps the capability for its tab; Disconnect clears it while retaining drafts.
Keep commander and session credentials in private files; do not paste them into requests, issues, source files or URLs.

Write in the persistent **Message** composer, with optional pasted or selected images.
The initial Main whiteboard is available without creating a goal or supplying task metadata.
Select a board's plus button for a new conversation, or open a post-it to continue that thread.
Several conversations can share the same parent; goals, documents, sessions and main each have their own whiteboard.
The Goals line lists goals that still have unfinished work; goals whose every task is accepted or cancelled fold into one count that opens to them.
A bound, authorized, running receiver interprets the preserved conversation into goals and work when needed and records its current understanding on the post-it.
New input visibly ages that interpretation and any prior adopted knowledge.
Changes to linked work or goals also mark an earlier interpretation visibly stale while preserving the original text and actual outcome.
The server reports each conversation's standing, whether its interpretation is still current, and each question's, message's and delivery attempt's reading for the connected identity; the page shows them without deriving them.
**Overview**, **Working** and **Evidence** expose different depths; opening a conversation retains the surrounding board and its arrangement.
**Needs me** and search state their omitted scope.
Completed and cancelled tasks retain their outcome when no conversation receiver is assigned; the post-it footer shows routing separately.
An inline question accepts a choice or written response only against its current subject and intended respondent.
Technical assessment remains distinct from human acceptance.
The company panel shows current main ownership, observed availability and authority; agents administer those records through authenticated commands.

## Use a delegated CLI

Ordinary commands use the same authenticated server as the browser:

```sh
ac workspace apply "$ENDPOINT" "$CREDENTIAL_FILE" request.json
ac workspace show "$ENDPOINT" "$CREDENTIAL_FILE"
ac workspace inbox "$ENDPOINT" "$CREDENTIAL_FILE" main-codex 30
ac workspace describe bind interpret work frame take revise report comment
```

The endpoint includes `/agent-company`; request JSON contains `key` and `command`, without an actor field.
The server derives the actor from the credential.
Use the current thread basis returned by the snapshot when proposing knowledge, and the journal task basis for pickup or reporting.
`workspace admin-apply` and `journal apply` are explicit stopped-controller administration; they cannot substitute for a delegated flow.
A session takes the main role with the `relieve` skill in `.agents/skills/relieve`, which sends `revoke_commission`, `commission`, `bind` and `hold` in order; the [relief design](<../docs/design/Relief.md>) records why it is not one operation.
The [contract](<../crates/ac-cli/src/workspace/Workspace Contract.md>) defines capabilities, original source evidence and operation fields.

## Connect a running Codex session

Register the actual provider UUID and bootstrap its session credential before enrolling a connector.
The provider must already be loaded in a local Codex app-server with an explicit Unix socket.
The connector does not launch or resume it.

```sh
ac workspace delivery watch "$ENDPOINT" "$CREDENTIAL_FILE" unix:///absolute/path/codex.sock
```

Use `--once` for one observation and at most one notification.
The receiver reads the supplied ac command's result, then explicitly runs its `receipt_command` when present.
The browser distinguishes pending input, provider submission acceptance, receiver acknowledgement, stale routing and uncertainty.
The connector starts a turn on an observed idle session; busy, question and unavailable sessions remain pending for later polling.
It never supplies an approval or question answer.
Last-observed availability is timestamped and does not prove current liveness.

For restart supervision, install the [delivery user-service template](../deploy/agent-company-delivery@.service) and create a private `~/.config/agent-company/delivery/SESSION.env` containing `AC_WORKSPACE_ENDPOINT`, `AC_SESSION_CREDENTIAL` and `AC_CODEX_ENDPOINT`.
Use the registered session's credential file path, not its contents, and the explicit `unix:///absolute/path` endpoint.
Enable `agent-company-delivery@SESSION.service`; inspect its journal for connector diagnostics.
Stopping this service stops new polling and leaves existing uncertain attempts intact.
SSH delivery remains separate work.

## Connect a CLI open in a terminal

The receiver is the CLI open in a tmux pane on the controller's host.
Register the session and bootstrap its credential as above, find its pane with `tmux list-panes -a -F '#{pane_id} #{session_name}:#{window_index}.#{pane_index} #{pane_current_command}'`, then name it:

```sh
ac workspace delivery pane "$ENDPOINT" "$CREDENTIAL_FILE" %12
```

`--socket NAME` selects a non-default tmux server, and `--once` as the last option performs one observation and at most one submission.
At start the connector resolves the target to that one pane and the program running in it, and refuses a pane that runs a shell.
It follows the pane through window moves and renumbering, and reports it unavailable once the pane closes or runs a different program; restart the connector to enroll a pane again.
The connector reads the pane's screen every two seconds and types only at an empty input prompt on a screen that is still and shows neither work in progress nor a question.
A draft on the input line, a dialog, a running turn, a person scrolling the pane and an unrecognized screen leave the input pending; the connector never clears, answers or edits anything.
The reason input is not being typed is the connector's detail on the workspace page and in `ac workspace show`.
It pastes the one-line notification, presses Enter only once the text is seen on the input line, and records the submission once the text has left it.
Any failure after the claim is recorded as uncertain with the step that was reached and is not typed again; when the text was pasted and Enter was not pressed, the text stays on the input line for a person to submit or clear.
The pane is the operator's assertion: nothing verifies that the CLI in it is the registered session, so a different session started under the same program name in that pane receives the input, and two connectors must not share a pane.
Screens of Codex and Claude Code have been [checked](<../docs/design/Workspace Delivery Qualification.md#terminal-panes>); other engines are refused until theirs are.

To supervise it, install [`agent-company-pane@.service`](../deploy/agent-company-pane@.service) beside the Codex unit, write `AC_WORKSPACE_ENDPOINT`, `AC_SESSION_CREDENTIAL` and `AC_PANE` to `~/.config/agent-company/delivery/NAME.env`, and enable `agent-company-pane@NAME`.
Stop it with `systemctl --user stop agent-company-pane@NAME`; an uncertain attempt stays recorded.

`--ssh HOST` runs the same tmux commands on another host, but no delivery through it has been observed.
The receiver runs the read and receipt commands the notification names, so that host needs `ac` and the credential file at the same paths as the connector's host and must reach the endpoint itself, through HTTPS or a forwarded loopback port.
The connector opens an SSH connection for every read, so configure connection sharing for that host, and under a user service give it a key that needs no agent.

## Show standing conditions

A condition that holds for a while, such as a red main branch or a stalled deployment, belongs above the boards as a current level, not in a conversation.
As the commander, register an identity for the reporter with an engine naming its kind and create its credential with `ac workspace key`.

```json
{"key": "register-host-watch", "command": {"operation": "register", "session": "host-watch", "engine": "watch", "provider_session": "HOST:watch", "label": "Checks on HOST"}}
```

Write the checks for that host in a file.
Each command prints at most one summary line and exits 0 when nothing needs attention, 1 when something does and anything else when it cannot tell; it must only read, and it has ten seconds, after which it and anything it started are ended.
`valid_seconds` is at least twice `every_seconds` plus ten seconds for each check.

```json
{"every_seconds": 60, "valid_seconds": 600, "unknown_seconds": 900, "settle_seconds": 300, "checks": [
  {"subject": "failed units", "owner": "SESSION", "command": ["sh", "-c", "out=$(systemctl --user list-units --failed --no-legend --plain 'myapp-*') || exit 2; [ -z \"$out\" ] || { echo \"$(printf '%s\\n' \"$out\" | grep -c .) failed\"; exit 1; }"]}
]}
```

```sh
ac workspace watch "$ENDPOINT" "$WATCH_CREDENTIAL_FILE" "$CHECKS_FILE"
```

The page shows one Conditions line that counts and names what needs attention and what is unknown, and opens to every row; `ac workspace show` and `inbox` list the same rows under `conditions`.
Keep a summary stable while nothing changes, because every changed summary is a new report and a stored request; the row's `since` already tells how long.
A condition that turns to needs attention, or stays unknown longer than `unknown_seconds`, begins an [occurrence](<../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) that lasts until the condition has been reported fine for `settle_seconds`.
The reporter posts once per occurrence under its own identity, with the check's summary line: to the conversation of the check's optional `owner`, a registered session that is not main and has a conversation whose target is that session, and otherwise to main's conversation.
Open the owner's conversation as the commander with `discuss`, target `{"kind": "session", "id": "SESSION"}` and that session as receiver.
`ac workspace show` names main's conversation as `main_conversation`: the conversation on main that the commander wrote to most recently.
The page says beside each open occurrence who was told and since when: `told` and the owner, `no owner · raised to main`, or `no owner · waiting` when main has no conversation.
A reporter that stays silent longer than `unknown_seconds` past its validity is one outage, and the workspace controller tells main once, under the name `controller`; the outage ends when the reporter has been back for `settle_seconds`.
`ac workspace show` counts the occurrences of the last seven days under `occurrences`; `told_main` plus `untold` is the number nobody owned, and outages are counted apart.
The report itself is delivered to no session.

Before installing a release with occurrences on a workspace that already shows conditions, do two things, because every condition already at attention begins an occurrence and posts at the first report.
Name an `owner` in the checks file for each check that has one, and open that owner's conversation.
Read `main_conversation` from `ac workspace show` and set a [hold](<../docs/design/Delivery Class.md>) on it with the `hold` operation, so that what remains reaches main as one batch and not as a turn each; check it again after the commander writes in another conversation on main, since only the commander's writing moves it.
The legacy loop still wakes main for the same conditions, so these posts are additional until a legacy line is stopped.
If the reporter stops, its rows turn unknown after `valid_seconds` and say when the last report arrived.
To supervise it, install [`agent-company-watch@.service`](../deploy/agent-company-watch@.service), write `AC_WORKSPACE_ENDPOINT`, `AC_SESSION_CREDENTIAL` and `AC_CHECKS` to `~/.config/agent-company/watch/NAME.env`, and start `agent-company-watch@NAME`.
To remove a reporter's rows, stop it and apply `{"key": "clear-host-watch", "command": {"operation": "observe", "valid_seconds": 60, "readings": []}}` with its credential; rows left alone stay listed as unknown.

## Hold automated input

A process registered with an engine outside the providers, such as `systemd`, posts automated input with `comment` like any other identity.
For automated input that may wait, give its conversation a hold with the `hold` operation, such as `{"operation": "hold", "thread": "CONVERSATION", "seconds": 600, "reason": "Informational events may wait"}`.
Automated input then waits until its oldest message is that old and leaves as one batch of at most fifty, while anything a person or an agent writes there is still delivered at once.
Create that conversation with `discuss` on the receiving session, and write its first comment as the standing instruction: every later delivery read shows that comment first, then the batch and a few comments before it.
The conversation's `hold_seconds` in `ac workspace show` confirms the hold, pending input reports `due_at` while it waits on purpose, and the conversation's delivery panel on the page shows the same time.
A hold is at most 86400 seconds, and `seconds` 0 removes it.

## Run behind Tailscale

Run a release binary and its matching built assets outside the development checkout.
The [user-service template](../deploy/agent-company-workspace.service) reads `AC_STORE`, `AC_ASSETS`, `AC_BIND` and `AC_ORIGIN` from `~/.config/agent-company/workspace.env`.
Point its release symlink at a directory containing `ac` and `workspace/`; set `AC_ASSETS` to that release's workspace directory and use a loopback `AC_BIND`.
Set `AC_ORIGIN` to the exact HTTPS origin shown by Tailscale, without a slash or repository path.
Install the template as a user service, reload systemd and enable `agent-company-workspace.service`.
Set `AC_COMMANDER_LOGIN` in the same file to the commander's Tailscale login, exactly as `tailscale status --json` reports it and in the same letter case, to open the page from that account without entering an access key; restart the service afterwards.
The page asks the server on load, after a rejected stored key and when a file view reconnects, and shows the access key form for any other identity, a tagged device or a direct loopback visit.
Disconnect returns to that form, where a session credential can be entered; reloading the page signs the commander in again.
The server gives the credential only to a connection owned by the OS user Tailscale runs as, root unless `AC_IDENTITY_PROXY_UID` names another, so a local process cannot claim a login by writing the header itself.
Use this only where the Tailscale origin serves nothing but the workspace, because another page on the same origin could ask on the commander's behalf.

To install a later revision, run `make upgrade` from a clean checkout of it.
It builds the release and runs `ac workspace upgrade` from the new executable, which stops the active `agent-company-*` user units, copies the store without its write-once evidence and source snapshots to `backups/TIME-before-REVISION`, switches the release, starts the same units and fails if one does not come back within thirty seconds.
It then removes every release except the new one and the one it replaced, and every such backup except the three newest, so repeated upgrades do not grow the disk; after a failure it removes nothing.
To roll back, stop the units, restore the copied entries over the store and point `runtime/current` and `AC_ASSETS` at the release named in the backup's `previous-release`.

Use [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve) to proxy only the repository path to the loopback service, retaining `/agent-company` on the upstream request:

```sh
tailscale serve --bg --set-path /agent-company http://127.0.0.1:4817/agent-company
```

Verify the resulting URL, asset requests and API calls from a tailnet client; inspect `tailscale serve status --json` to confirm the exact handler.
This deployment uses Serve's tailnet scope, without enabling Funnel.
Do not reset unrelated Serve handlers when deploying or removing this service.
Without `AC_COMMANDER_LOGIN`, the browser capability remains required in addition to tailnet membership.

## Recovery

A disconnected page shows its last observed state and refreshes on reconnect or return from suspension.
An unconfirmed write remains in the browser's saved submissions; retry sends the same payload and key.
A rejected stale command requires rereading current state and issuing a new intended operation.
A successful replay returns its original receipt, so the subsequent shared snapshot determines the current status.

For a binary upgrade, stop the service, back up the persistent directory and retain the current release.
Start the new binary with its matching assets and verify the original records before admitting new work.
Schema 4 preserves original records while exposing general conversations and delegated authority; schema 5 adds delivery records, schema 6 permits multiple conversations per parent and adds commissions, interpretations, questions and images; schema 7 permits provider-neutral session identifiers while retaining the existing Codex-only delivery boundary.
Schema 8 adds retained source attestations and schema 9 adds conversation holds; both only add a table.
Schema 6 retains all old conversation identities and routes; it does not infer main routing from a matching session identity.
Legacy coverage remains unknown and legacy pending publications become superseded; a new evidenced proposal establishes current knowledge.
Rollback requires restoring a consistent previous store and reconciling later work.
To rotate commander access, stop the service, move `commander.key` to a private backup and restart; the controller creates a fresh key.
Session credentials live in `credentials/SESSION.key`; preserve or rotate the intended session file explicitly and bootstrap its replacement with `ac workspace key STORE SESSION`.
Use `journalctl --user -u agent-company-workspace.service` for service diagnostics.

## Read machine files

Set `AC_FILES_CONFIG` in the service environment to an owner-maintained JSON file before a controlled restart.
Without it the workspace exposes no filesystem entries.
For example, this configuration exposes a source directory and one report without exposing the report's parent:

```json
{
  "host": "My Linux host",
  "roots": [
    { "id": "source", "label": "Source", "path": "/srv/project" },
    { "id": "report", "label": "Original report", "path": "/srv/results/report.md" }
  ]
}
```

Paths must be absolute, unique and nonoverlapping regular directories or files.
All authenticated workspace actors can read these shared exposures; choose their contents for that audience.
Dot-prefixed entries and symlinks are excluded from reads, and exact-file exposures have no browsable parent.
The current adapter requires Linux `openat2` and `/proc/self/fd`; unsupported confinement fails closed without a pathname fallback.
Changing roots requires restarting the controller, which also expires old file observations and native read sessions.

Open **Work & evidence** and select **Open file** beside an exposed local reference, or use **Files** and the root picker.
The pane supports directories, rendered Markdown and source, code, raster images, browser PDF support, audio/video and byte downloads.
**Back to conversation** restores the original evidence disclosure, position and focus; browser Back traverses the file history.
Changed files require **Load current version**, and offline text is explicitly the last observation.
Version labels describe live observations; only a separately calculated matching content digest establishes an existing digest claim.

Native media and downloads use a scoped Secure cookie backed by an active controller record; credentials never appear in file URLs.
Disconnect closes that record and stops new reads, including later media ranges.
**Remote close unconfirmed** means the controller did not acknowledge closure; reconnect retries those same public IDs before admitting a fresh viewer.
The [machine-file contract](<../crates/ac-cli/src/workspace/files/Files Contract.md>) owns exposure, version, rendering and lifecycle boundaries.
The isolated browser checks use full Chromium (`channel: chromium`) because the default headless shell downloads PDFs instead of displaying them.
Desktop and mobile touch emulation results do not establish physical mobile or installed HTTPS behavior by themselves.

## Implementation

[SvelteKit's static adapter](https://svelte.dev/docs/kit/adapter-static) builds the client and prerendered connection page; Rust serves the assets and API, so a Node server is not needed at runtime.
The Vite configuration owns the `/agent-company` base path and generated script CSP hashes.
The UI polls one consistent projection every three seconds while visible and keeps boards and conversations in stable identity order.
The active selection and open evidence sections survive refresh; pending write payloads and drafts survive reload.
The first workspace targets small records loaded in memory; pagination and event streaming should follow measured need.

The [snapshot journal](Journal.md) and [structure view](Structure.md) remain available as offline projections.
Run `make web-verify` for the Svelte check, all builds and real browser boundaries.

## Publish a conclusion

Open **Knowledge** in a conversation to read adopted Markdown, its sources, review evidence and outstanding input.
Agents prepare and publish conclusions through authenticated `propose`, `review`, `disposition` and `publish` operations; the human need not fill in publication metadata.
Task conclusions require the accepted result first, and the proposal records why independent critique is or is not selected.
Publication requires an active scoped grant and the exact current message prefix; accepting a report does not publish knowledge automatically.
Required independent reviews and parent finding dispositions must be recorded before adoption.
**Download Markdown** returns the verified file, which is also directly readable under `STORE/wiki`.
The [wiki contract](<../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>) owns paths, provenance, content checks and recovery.

A lost response retains the identical browser submission for retry.
A pending publication remains visible in the evidence; an authorized successor can use `reconcile` without the original publisher's credential.
Reconciliation uses the original authority and binding and preserves file bytes; a replaced binding terminates the old attempt without adopting it.
If input, reviewed evidence, context, authority or previous adoption changed, the old proposal cannot publish; begin a new proposal from the current conversation basis.
Agents use `revise` or `assign` when task criteria or ownership change; a new message already invalidates the old conclusion without inventing a task revision.
Historical files remain readable, while missing or externally changed files are marked unverified and their verified download is disabled.

The [input-visibility design](<../docs/design/Input Delivery Visibility.md>) specifies separate evidence-backed status for a conversation input and its linked work.

The [visual language](<../docs/design/Workspace Visual Language.md>) follows the existing orchestration dashboard while retaining whiteboards and conversations.
