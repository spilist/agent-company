The live SvelteKit workspace lets the commander submit requests, read session reports, discuss work and assess outcomes through the Rust controller.
Its [workspace contract](<../crates/ac-cli/src/workspace/Workspace Contract.md>) owns persistence, authority, session pickup and recovery semantics.

## Run locally

Build with the repository's pinned toolchain:

```sh
make workspace-view
make install
ac workspace serve "$STORE" "$PWD/web/dist/workspace" 127.0.0.1:4817 http://127.0.0.1:4817
```

Open `http://127.0.0.1:4817/agent-company/` and enter the value printed by `ac workspace key "$STORE"`.
Register an existing session before submitting the first request, using the contract's register example.
The browser keeps the capability for its tab; Disconnect clears it while retaining drafts.
Treat the capability as commander access, and do not paste it into an agent request, issue, source file or URL.

Choose a title, preserve the request in your own words, state what you will verify, and select the receiving session.
The request remains waiting until that session takes it through the CLI.
A delivered report makes the review action available; acceptance requires an explicit observation from the commander.
Comments remain separate from requirement revisions, so casual discussion does not silently change an active task's acceptance basis.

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
Schema 2 migration is additive; rollback to a schema-1 binary requires restoring the pre-upgrade store, which would discard later work and must not be done casually.
To rotate browser access, stop the service, move `commander.key` to a private backup and restart; the controller creates a fresh key and old browser credentials cease to work.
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

After accepting a result, choose **Draft conclusion** or review a proposal submitted by the assigned session.
Save the proposal, inspect its rendered content and **Exact Markdown & provenance**, then choose **Publish conclusion**.
Publication is a separate commander decision; accepting a report does not publish knowledge automatically.
**Download Markdown** returns the verified file, which is also directly readable under `STORE/wiki`.
The [wiki contract](<../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>) owns paths, provenance, content checks and recovery.

A lost response retains the identical browser submission for retry.
A pending publication also appears with **Recover publication**, so another authenticated browser can reconcile it after restart.
If another conclusion was adopted or work was reopened, the old proposal cannot publish; begin a new proposal from the current accepted result.
Use **Change requirements or assignment** to reopen the task when new evidence warrants reconsidering its conclusion.
Historical files remain readable, while missing or externally changed files are marked unverified and their verified download is disabled.
