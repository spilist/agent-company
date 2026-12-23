Open one workspace conversation to a hosted client over MCP, keep the entry running, and move it to another host without changing the client's address.

The commander decides whether to open an entry, and its path, mode and session.
The [operations guide](../web/Workspace.md#remote-conversation-entry) owns the token's reach, tagging the client's device, publishing under one machine's name, and closing the entry.
The [workspace contract](<../crates/ac-cli/src/workspace/Workspace Contract.md#connected-conversation-over-http>) owns the protocol and what a check proves.

## Supervise a local MCP entry

On Linux, the [MCP unit](../deploy/agent-company-mcp@.service) runs an entry from the installed release, and each upgrade restarts it.
An entry started by hand can keep running a deleted executable.

1. Run `mkdir -p ~/.config/systemd/user ~/.config/agent-company/mcp` and install the unit in the first.
2. Write `~/.config/agent-company/mcp/NAME.env`, readable only by its owner, with the entry's existing values.
   Use absolute file paths and preserve the existing mode, session and loopback address. Copy `AC_MCP_CONVERSATION` too when the entry sets it.

   ```ini
   AC_MCP_ADDRESS=127.0.0.1:4819
   AC_MCP_TOKEN_FILE=/path/to/token
   AC_WORKSPACE_ENDPOINT=http://127.0.0.1:4817/agent-company
   AC_SESSION_CREDENTIAL=/path/to/session.key
   AC_MCP_THREAD=THREAD
   AC_MCP_MODE=read
   ```

3. With the change approved, stop the old listener, then run `systemctl --user daemon-reload` and `systemctl --user enable --now agent-company-mcp@NAME`.
4. Add this check to the host's [watch configuration](../web/Workspace.md#show-standing-conditions) and restart its watch unit. Name a registered owner with a conversation, or omit `owner` for main.

   ```json
   {"every_seconds":120,"valid_seconds":600,"checks":[
     {"subject":"Local MCP status","owner":"OWNER","notify_main_if_unowned":true,
      "command":["/path/to/runtime/current/ac","workspace","mcp-check","127.0.0.1:4819","/path/to/token","THREAD"]}
   ]}
   ```

5. Run the check after each cutover and confirm the condition returns to OK through the watch settlement interval. A refused connection reads as unknown while the entry starts.
   Each open occurrence posts once, or again for each different known fault found after a missing listener was reported, so use the latest board diagnosis before acting.

| What the check or unit log says | What to do |
|---|---|
| The executable differs | Check the unit's arguments, then have the operator restart only that entry from the current release. |
| Compact status is unavailable | Upgrade the workspace controller, then restart the entry with the same settings. |
| The response exceeds the check's limit | Inspect the response size; the read is unverified. |
| The entry never listens | Read its unit log; it reads the workspace before it listens. |

A local pass proves one read by this host.
Confirm the client separately by asking it for a known current fact from the conversation.
A request log, account setting or Bot-side 404 cannot establish that result.

## Publish a fixed address

A Tailscale Service gives the client `https://ac.TAILNET:10000/mcp`, whichever machine serves it.
The names below are those of [Install](Install.md#names-used-below); `KEY` is main's credential file and `THREAD` the conversation ID.
`ac tailscale url svc:ac 10000 TAILNET` prints the address.

1. Run `ac tailscale service propose ENDPOINT KEY THREAD svc:ac 10000 TAILNET`. It opens a commander decision with the exact setup steps. Choose a conversation without an open decision, because a proposal replaces it.
2. Prepare the serving host as in [the next section](#take-over-the-fixed-address-on-another-host), including its check, before advertising it.
3. Advertise it. Approve the pending host in Tailscale's Services page if the tailnet does not do so itself.

   ```sh
   sudo tailscale serve --bg --service=svc:ac --https=10000 --set-path /mcp http://127.0.0.1:4819/mcp
   ```

4. Once the commander has answered the decision of step 1, run `ac tailscale acl propose ENDPOINT KEY THREAD tag:CLIENT svc:ac 10000` on `MAIN`. Without stored Tailscale credentials it first opens a decision that explains how to create and store them.
   Over ssh, run its `ac vault set ac tailscale TAILSCALE_OAUTH_CLIENT_ID TAILSCALE_OAUTH_CLIENT_SECRET` command with `ssh -t`, so the prompt can hide what you type.
5. The commander reads the policy lines on the decision and applies or postpones them. Existing rules stay, and a policy that changed meanwhile is never overwritten: ac asks again with a new difference.
6. Keep the token private, in a file readable only by its owner. Give the client the address and the header `Authorization: Bearer TOKEN`. From the client, confirm that a missing or wrong token gets `401` and the right one gets a result.

## Take over the fixed address on another host

The new host needs all of these, or it cannot stand in for the old one:

- An approved tag and approval as a service host.
- The same token file contents. A missing file makes `mcp-http` create a different token, and the client gets `401`.
- A credential for the same registered session, and the same thread and mode.
- An `AC_WORKSPACE_ENDPOINT` that reaches the one workspace controller: its HTTPS address, or loopback only on the controller's own host.

The commander or an operator provides the token and credential through an approved secret channel; an agent never copies them.
Do not point two providers at copied stores: writes would split, and the check cannot tell which controller answered.

Start the entry on the new host and check it before advertising it, using the client's expected values.
The entry and this loopback check must run the same file, because another copy of the same version is refused.
Set `AC` to that file:

- With an installed release, `~/.local/share/agent-company/runtime/current/ac`, which the unit runs.
- Otherwise `~/.cargo/bin/ac`. Before starting the unit, write a drop-in that resets `ExecStart=` and repeats the unit's line with `%h/.cargo/bin/ac` as its program.

```sh
"$AC" workspace mcp-check 127.0.0.1:4819 EXPECTED_TOKEN_FILE THREAD MODE EXPECTED_SESSION
```

`MODE` is `read` or `write`.

Pass the expected session for takeover; without it the check does not say which session answers.
After it passes, advertise the host with the `tailscale serve` command above and have it approved if it is pending.
Then take over in this order:

<!-- service-takeover -->
1. On the old host run `sudo tailscale serve drain svc:ac` to stop new connections. Keep the handler, entry and token intact.
2. From a host already authorized for the service, open a fresh connection with `ac workspace mcp-check https://ac.TAILNET:10000/mcp EXPECTED_TOKEN_FILE THREAD read|write EXPECTED_SESSION`. Choose the expected mode. Check that the candidate handled the request if other providers could answer.
3. On failure or uncertainty, restore the old host with `sudo tailscale serve advertise svc:ac`, drain the candidate, repeat the fixed-address check and stop here.
4. Only on confirmed success, wait for existing connections on the old host to finish. If unsure, defer cleanup.
5. On the old host run `sudo tailscale serve clear svc:ac`. Confirm removal in `tailscale serve status` and the Services page. Remove any separate machine-name handler with `sudo tailscale serve --https=10000 --set-path /mcp off`, then stop the old entry and remove its token copy.
<!-- /service-takeover -->

The fixed-address check proves only the path from the host that runs it, not which host served it or whether another client can connect.
When nothing answers, read the serving host's entry log to separate a stopped entry from an unreachable controller, a Serve error or a policy refusal.

To change a token, replace it on every serving host and in the client together.
To go back to an earlier host, check every remaining handler, token copy and entry.
If the controller's own host stops, no other host can provide its journal through this address.
