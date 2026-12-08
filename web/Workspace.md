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
A bound, authorized, running receiver interprets the preserved conversation into goals and work when needed and records its current understanding on the post-it.
New input visibly ages that interpretation and any prior adopted knowledge.
Changes to linked work or goals also mark an earlier interpretation visibly stale while preserving the original text and actual outcome.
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

## Connect a running Claude Code session

For a Claude Code session without a reachable tmux pane, a hook inside the session can wake it instead.

This path has been [observed](<../docs/design/Workspace Delivery Qualification.md#claude-code-wake>) only for background sessions on one host against an isolated store.

1. Find the session's UUID as `sessionId` in `claude agents --json`.
2. As the commander, register it with engine `claude` and that UUID as `provider_session`, then create its credential with `ac workspace key STORE SESSION` while the controller is stopped.
3. Add the connector to settings that session loads, such as the checkout's untracked `.claude/settings.local.json`.
4. Send the session one prompt, or restart it, so a hook event starts the first waiter.

A hook does not see shell variables set elsewhere, so write the executable, endpoint and credential path literally:

```json
{
  "hooks": {
    "SessionStart": [{"hooks": [{"type": "command", "command": "/absolute/path/ac workspace delivery wake http://127.0.0.1:4817/agent-company /absolute/store/credentials/SESSION.key", "asyncRewake": true, "timeout": 86400}]}],
    "UserPromptSubmit": [{"hooks": [{"type": "command", "command": "/absolute/path/ac workspace delivery wake http://127.0.0.1:4817/agent-company /absolute/store/credentials/SESSION.key", "asyncRewake": true, "timeout": 86400}]}],
    "Stop": [{"hooks": [{"type": "command", "command": "/absolute/path/ac workspace delivery wake http://127.0.0.1:4817/agent-company /absolute/store/credentials/SESSION.key", "asyncRewake": true, "timeout": 86400}]}]
  }
}
```

In every other session the hook exits without effect.
Each hook event starts a waiter that replaces the previous one, so the timeout runs from the session's latest prompt or turn end; the prompt event keeps a waiter alive through an interrupted or failed turn.
The waiter reads Claude Code's own `claude agents --json` listing and polls the controller every five seconds.
When the session is listed idle with nothing awaited and the controller permits a send, the hook exits with status 2 and the idle session starts a turn with the notification, which Claude Code records as a system notification, not a person's prompt.
A busy session, one waiting on a permission prompt, question or dialog, and one the listing does not show as a single live entry leave the input pending.

The connector is working when the session's connector observation in `ac workspace show` refreshes every few seconds.
A wrong path, an unreachable controller or a credential registered for another session ends the hook with status 1 and a line on the hook's standard output, which Claude Code shows only in its hook diagnostics.
To stop it, remove the hook and end the running `ac workspace delivery wake` process; removing the hook alone leaves the current waiter until its timeout.
`/clear` and a forked session have a new session UUID, which the registered identity does not follow; such a session receives nothing until it is registered itself.
A delivery that was claimed but never acknowledged stays uncertain and blocks later input on that conversation, as for Codex; the session's transcript shows whether a `Stop hook feedback` notification naming that delivery arrived.

A source-backed main commission can enroll a finite set of registered real sessions and let an enrolled successor replace the current binding.
Replacement reroutes main conversations and fences the old generation; it does not transfer a running sortie or resolve an uncertain effect automatically.
The successor reads retained responsibilities, reconciles pending publications against their original authority, and revises unfinished work before claiming a new sortie.
The [conversation contract](<../docs/design/Conversation Workspace Contract.md>) defines those commands and the bounded lifecycle envelope.
The [installed qualification](<../docs/design/Conversation Completion Qualification.md>) records same-task successor takeover and an independently discovered repair under the surviving local main; arbitrary provider restart and sustained operation remain separate scope.

An uncertain send never retries automatically.
Use `ac workspace delivery --help` for read, receipt and deliberate recovery commands.
Recovery requires existing manage authority plus separate evidence of definitive non-submission and retirement of the old sender and in-flight effect.
When those facts cannot be established, retain uncertainty and reconcile a later receiver receipt instead of resending.
The [delivery contract](<../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) owns these boundaries.

## Report failed units to a session

A trigger posts an automated event into a conversation, and the session that conversation is assigned to receives it like any other input.
As the commander, register an identity for the trigger with an engine naming its source and a `provider_session` naming the host and trigger, then create its credential with `ac workspace key STORE SESSION`:

```json
{"key": "register-unit-trigger", "command": {"operation": "register", "session": "unit-trigger", "engine": "systemd", "provider_session": "HOST:failed-units", "label": "Failed units on HOST"}}
```

Open a conversation only for these events and assign it to the session that should respond; its identifier is the `thread` in the receipt and in `ac workspace show`.
Events posted to a working conversation would invalidate open questions and proposals there, and events in an unassigned conversation wait undelivered.

```sh
ac workspace trigger failed-units "$ENDPOINT" "$TRIGGER_CREDENTIAL_FILE" "$CONVERSATION" 'ceal-*'
```

Each failure of a matching systemd user unit becomes one comment with the unit, its result, the time and the `journalctl` command that shows its log.
The same failure is never posted twice, one unit produces at most three reports per hour, and all units together at most ten.
Units already failed at first start are reported once, so clear ones nobody needs with `systemctl --user reset-failed` first.
A unit that systemd keeps restarting never rests in the failed state and is not reported.
To supervise it, install [`agent-company-trigger@.service`](../deploy/agent-company-trigger@.service), write `AC_WORKSPACE_ENDPOINT`, `AC_SESSION_CREDENTIAL`, `AC_CONVERSATION` and `AC_UNITS` to `~/.config/agent-company/trigger/NAME.env`, and start `agent-company-trigger@NAME`.
Stop it with `systemctl --user stop agent-company-trigger@NAME`; its journal holds observation errors and held counts, which reach no conversation.
Every event starts a turn in an idle receiver, so choose patterns for units whose failure is worth one.
For events that may wait, give their conversation a hold with the `hold` operation, such as `{"operation": "hold", "thread": "CONVERSATION", "seconds": 600, "reason": "Informational events may wait"}`.
Automated input then waits until its oldest message is that old and leaves as one batch of at most fifty, while anything a person or an agent writes there is still delivered at once.
Create that conversation with `discuss` on the receiving session, and write its first comment as the standing instruction: every later delivery read shows that comment first, then the batch and a few comments before it.
The conversation's `hold_seconds` in `ac workspace show` confirms the hold, pending input reports `due_at` while it waits on purpose, and the conversation's delivery panel on the page shows the same time.
A hold is at most 86400 seconds, and `seconds` 0 removes it.
Do not assign a held conversation to a session served only by the Claude Code wake hook, which is not polling when a hold ends.
The legacy watch loop still reports failed units to its own main, so the same failure can reach two receivers.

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
