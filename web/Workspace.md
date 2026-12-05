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

Choose a title, preserve the request in your own words, state the acceptance criteria, and select a named consumer and optional receiver.
The request remains waiting until that session takes it through the CLI.
A delivered report makes assessment available to its named consumer when that actor has assessment authority.
Technical assessment remains distinct from human acceptance.
Comments remain separate from requirement revisions, but new input immediately makes a previously adopted conclusion outdated.
Use **Start a conversation** for a document, mission, session or main role without creating a task.
Use **Delegated authority** to issue source-backed grants or inspect their scope and revocation.

## Use a delegated CLI

Ordinary commands use the same authenticated server as the browser:

```sh
ac workspace apply "$ENDPOINT" "$CREDENTIAL_FILE" request.json
ac workspace show "$ENDPOINT" "$CREDENTIAL_FILE"
ac workspace inbox "$ENDPOINT" "$CREDENTIAL_FILE" main-codex 30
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
The browser distinguishes pending input, provider queue acceptance, receiver acknowledgement, stale routing and uncertainty.
An observed provider question remains pending; the connector never supplies its answer.
Last-observed availability is timestamped and does not prove current liveness.

For restart supervision, install the [delivery user-service template](../deploy/agent-company-delivery@.service) and create a private `~/.config/agent-company/delivery/SESSION.env` containing `AC_WORKSPACE_ENDPOINT`, `AC_SESSION_CREDENTIAL` and `AC_CODEX_ENDPOINT`.
Use the registered session's credential file path, not its contents, and the explicit `unix:///absolute/path` endpoint.
Enable `agent-company-delivery@SESSION.service`; inspect its journal for connector diagnostics.
Stopping this service stops new polling and leaves existing uncertain attempts intact.
Claude, SSH and stable-main lifecycle adapters are not provided by this local connector.

An uncertain send never retries automatically.
Use `ac workspace delivery --help` for read, receipt and deliberate recovery commands.
Recovery requires existing manage authority plus separate evidence of definitive non-submission and retirement of the old sender and in-flight effect.
When those facts cannot be established, retain uncertainty and reconcile a later receiver receipt instead of resending.
The [delivery contract](<../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) owns these boundaries.

## Run behind Tailscale

Run a release binary and its matching built assets outside the development checkout.
The [user-service template](../deploy/agent-company-workspace.service) reads `AC_STORE`, `AC_ASSETS`, `AC_BIND` and `AC_ORIGIN` from `~/.config/agent-company/workspace.env`.
Point its release symlink at a directory containing `ac` and `workspace/`; set `AC_ASSETS` to that release's workspace directory and use a loopback `AC_BIND`.
Set `AC_ORIGIN` to the exact HTTPS origin shown by Tailscale, without a slash or repository path.
Install the template as a user service, reload systemd and enable `agent-company-workspace.service`.

Use [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve) to proxy only the repository path to the loopback service, retaining `/agent-company` on the upstream request:

```sh
tailscale serve --bg --set-path /agent-company http://127.0.0.1:4817/agent-company
```

Verify the resulting URL, asset requests and API calls from a tailnet client; inspect `tailscale serve status --json` to confirm the exact handler.
This deployment uses Serve's tailnet scope, without enabling Funnel.
Do not reset unrelated Serve handlers when deploying or removing this service.
The browser capability remains required in addition to tailnet membership.

## Recovery

A disconnected page shows its last observed state and refreshes on reconnect or return from suspension.
An unconfirmed write remains in the browser's saved submissions; retry sends the same payload and key.
A rejected stale command requires rereading current state and issuing a new intended operation.
A successful replay returns its original receipt, so the subsequent shared snapshot determines the current status.

For a binary upgrade, stop the service, back up the persistent directory and retain the current release.
Start the new binary with its matching assets and verify the original records before admitting new work.
Schema 4 preserves original records while exposing general conversations and delegated authority; schema 5 adds delivery records without rewriting those rows.
Legacy coverage remains unknown and legacy pending publications become superseded; a new evidenced proposal establishes current knowledge.
Rollback requires restoring a consistent previous store and reconciling later work.
To rotate commander access, stop the service, move `commander.key` to a private backup and restart; the controller creates a fresh key.
Session credentials live in `credentials/SESSION.key`; preserve or rotate the intended session file explicitly and bootstrap its replacement with `ac workspace key STORE SESSION`.
Use `journalctl --user -u agent-company-workspace.service` for service diagnostics.

## Implementation

[SvelteKit's static adapter](https://svelte.dev/docs/kit/adapter-static) builds the client and prerendered connection page; Rust serves the assets and API, so a Node server is not needed at runtime.
The Vite configuration owns the `/agent-company` base path and generated script CSP hashes.
The UI polls one consistent projection every three seconds while visible and keeps the request list in stable identity order.
The active selection and open evidence sections survive refresh; pending write payloads and drafts survive reload.
The first workspace targets small records loaded in memory; pagination and event streaming should follow measured need.

The [snapshot journal](Journal.md) and [structure view](Structure.md) remain available as offline projections.
Run `make web-verify` for the Svelte check, all builds and real browser boundaries.

## Publish a conclusion

Choose **Draft conclusion** for a conversation; task conclusions require the accepted result first.
Record why independent critique is or is not selected and identify unresolved input in the conclusion.
Save the proposal, inspect its rendered content and **Exact Markdown & provenance**, then choose **Publish conclusion**.
Publication requires an active scoped grant and the exact current message prefix; accepting a report does not publish knowledge automatically.
Required independent reviews and parent finding dispositions must be recorded before adoption.
**Download Markdown** returns the verified file, which is also directly readable under `STORE/wiki`.
The [wiki contract](<../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>) owns paths, provenance, content checks and recovery.

A lost response retains the identical browser submission for retry.
A pending publication also appears with **Recover publication**, so another browser authenticated as the original publisher can reconcile it after restart.
If input, reviewed evidence, context, authority or previous adoption changed, the old proposal cannot publish; begin a new proposal from the current conversation basis.
Use **Change requirements or assignment** when task criteria change; a new message already invalidates the old conclusion without inventing a task revision.
Historical files remain readable, while missing or externally changed files are marked unverified and their verified download is disabled.
